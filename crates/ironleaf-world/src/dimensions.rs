//! Multi-dimension world manager (`Overworld`, `Nether`, `End`) owning independent
//! `ChunkStore`s, `VanillaChunkGenerator`s, biome section grids, chunk status tracking,
//! `3x3` cross-chunk lighting, `block_updates` wiring, and `WorldAccess`/`BiomeLookup`/`LightLookup`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use ironleaf_model::{
    BiomeId, BiomeLookup, BlockEntityRecord, BlockPos, BlockState, ChunkPos, DimensionGeometry,
    DimensionId, LightLookup, VanillaBlockState, WorldAccess, WorldError, blocks,
};

use crate::block_updates::{UpdateSummary, propagate_neighbor_updates_in_store};
use crate::chunk_light::{
    ChunkLightData, ChunkLightEngine, PreparedLight, vanilla_light_shape_props,
};
use crate::normal_block_interpolation::NORMAL_BLOCK_COUNT;
use crate::vanilla_biomes::BIOME_PLAINS;
use crate::vanilla_generator::{
    ChunkStatus, GeneratedChunk, GeneratorError, StreamedChunk, VanillaChunkGenerator,
    dry_spawn_with_generator,
};
use crate::vanilla_router::quart_from_block;
use crate::vanilla_structures::{PlacedLootChestMeta, PlacedSpawnerMeta};
use crate::{BlockWorld, ChunkStore, SnapshotError};

mod resources;
mod terrain_worker;
pub use resources::{MAX_VIEW_WORKERS, TerrainCapacity};
use terrain_worker::TerrainWorker;

pub const MAX_PENDING_TICKS: usize = 65_536;

// ---------------------------------------------------------------------------
// Errors & Outcomes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DimensionError {
    TerrainWorker,
    Generator(GeneratorError),
    World(WorldError),
    Snapshot(SnapshotError),
}

impl From<GeneratorError> for DimensionError {
    fn from(v: GeneratorError) -> Self {
        Self::Generator(v)
    }
}

impl From<WorldError> for DimensionError {
    fn from(v: WorldError) -> Self {
        Self::World(v)
    }
}

impl From<SnapshotError> for DimensionError {
    fn from(v: SnapshotError) -> Self {
        Self::Snapshot(v)
    }
}

impl std::fmt::Display for DimensionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for DimensionError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockEditOutcome {
    pub previous: VanillaBlockState,
    pub updates: UpdateSummary,
    pub relit_chunks: Vec<ChunkPos>,
}

// ---------------------------------------------------------------------------
// Per-Chunk Biome Grid
// ---------------------------------------------------------------------------

/// Cached 4x4x4 quart biome sections for one generated chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VanillaBiomeGrid {
    pub geometry: DimensionGeometry,
    pub sections: Vec<[i32; 64]>,
}

impl VanillaBiomeGrid {
    pub fn from_sections(geometry: DimensionGeometry, sections: Vec<[i32; 64]>) -> Self {
        Self { geometry, sections }
    }

    pub fn biome_at_local(&self, local_x: i32, world_y: i32, local_z: i32) -> BiomeId {
        let max_y_excl = self.geometry.min_y + i32::from(self.geometry.height);
        let clamped_y = world_y.clamp(self.geometry.min_y, max_y_excl - 1);
        let Some((sec_idx, ly)) = self.geometry.section_coords(clamped_y) else {
            return BIOME_PLAINS;
        };
        let Some(sec) = self.sections.get(sec_idx) else {
            return BIOME_PLAINS;
        };
        let qx = (local_x.clamp(0, 15) >> 2) as usize;
        let qy = ly.clamp(0, 15) >> 2;
        let qz = (local_z.clamp(0, 15) >> 2) as usize;
        let idx = (qy << 4) | (qz << 2) | qx;
        let raw = sec[idx];
        u16::try_from(raw).map(BiomeId).unwrap_or(BIOME_PLAINS)
    }
}

// ---------------------------------------------------------------------------
// DimensionState
// ---------------------------------------------------------------------------

fn terrain_store(geometry: DimensionGeometry, capacity: usize) -> ChunkStore {
    ChunkStore::new_with_geometry(geometry, BlockState(0), capacity, NORMAL_BLOCK_COUNT)
}

/// Internal generation packs the dense columns once. Metadata installation
/// and edit replay always use the live world on the owning thread.
struct PendingTerrain {
    generated: StreamedChunk,
    source: TerrainSource,
    light: Option<PreparedLight>,
}

enum TerrainSource {
    Staged(ChunkStore),
    Snapshot(crate::ChunkSnapshot),
}

impl PendingTerrain {
    fn stage(generated: StreamedChunk, mut staged: ChunkStore) -> Result<Self, DimensionError> {
        #[cfg(test)]
        let _stage = crate::vanilla_generator::profile::Stage::start(8);
        staged.stage_terrain(generated.position, &generated.blocks_y_fast)?;
        Ok(Self {
            generated,
            source: TerrainSource::Staged(staged),
            light: None,
        })
    }
}

impl From<GeneratedChunk> for PendingTerrain {
    fn from(generated: GeneratedChunk) -> Self {
        let (generated, snapshot) = StreamedChunk::split(generated);
        Self {
            generated,
            source: TerrainSource::Snapshot(snapshot),
            light: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChunkPriority {
    Viewer,
    SpawnOnly,
}

struct DistantTerrain {
    worker: TerrainWorker,
    generator: VanillaChunkGenerator,
}

pub struct DimensionState {
    dimension: DimensionId,
    geometry: DimensionGeometry,
    max_chunks: usize,
    store: ChunkStore,
    store_exposed: bool,
    generator: VanillaChunkGenerator,
    terrain_worker: Option<TerrainWorker>,
    view_origins: Vec<ChunkPos>,
    split_halo: Option<u32>,
    max_workers: usize,
    additional: [Option<Box<DistantTerrain>>; MAX_VIEW_WORKERS - 1],
    next_worker: usize,
    // At most one staged chunk per dimension. No speculative light is
    // published to snapshots or the wire while its queues are active.
    stream_light: Option<ChunkPos>,
    prepared_light: Option<PreparedLight>,
    #[cfg(test)]
    prepared_count: usize,
    #[cfg(test)]
    light_timings: [std::time::Duration; 5],
    chunk_lru: VecDeque<ChunkPos>,
    // None until the host starts publishing viewer windows. An explicitly
    // empty window has no ticking mobs, even if cached chunks remain.
    simulation_chunks: Option<BTreeMap<ChunkPos, ChunkPriority>>,
    chunk_status: BTreeMap<ChunkPos, ChunkStatus>,
    biome_grids: BTreeMap<ChunkPos, Arc<VanillaBiomeGrid>>,
    light_chunks: BTreeMap<ChunkPos, Arc<ChunkLightData>>,
    light_engine: ChunkLightEngine,
    block_entities: BTreeMap<BlockPos, BlockEntityRecord>,
    loot_chests: BTreeMap<BlockPos, PlacedLootChestMeta>,
    spawners: BTreeMap<BlockPos, PlacedSpawnerMeta>,
    pending_fluid_updates: Vec<[i32; 3]>,
    scheduled_block_ticks: Vec<(BlockPos, u32, i8)>,
    scheduled_fluid_ticks: Vec<(BlockPos, u32, i8)>,
    spawn_pos: BlockPos,
}

impl DimensionState {
    pub fn new(
        dimension: DimensionId,
        seed: i64,
        max_chunks: usize,
    ) -> Result<Self, DimensionError> {
        let geometry = dimension.geometry();
        let capped_chunks = max_chunks.max(1);
        let store = terrain_store(geometry, capped_chunks);
        let generator = VanillaChunkGenerator::new(dimension, seed)?;
        let spawn_pos = match dimension {
            DimensionId::Overworld => dry_spawn_with_generator(generator.without_cache()),
            DimensionId::Nether => BlockPos { x: 0, y: 64, z: 0 },
            DimensionId::End => BlockPos {
                x: 100,
                y: 49,
                z: 0,
            },
        };
        Ok(Self {
            dimension,
            geometry,
            max_chunks: capped_chunks,
            store,
            store_exposed: false,
            generator,
            terrain_worker: None,
            view_origins: Vec::new(),
            split_halo: None,
            max_workers: if dimension == DimensionId::Overworld {
                TerrainCapacity::detect().view_workers
            } else {
                2
            },
            additional: std::array::from_fn(|_| None),
            next_worker: 0,
            stream_light: None,
            prepared_light: None,
            #[cfg(test)]
            prepared_count: 0,
            #[cfg(test)]
            light_timings: Default::default(),
            chunk_lru: VecDeque::new(),
            simulation_chunks: None,
            chunk_status: BTreeMap::new(),
            biome_grids: BTreeMap::new(),
            light_chunks: BTreeMap::new(),
            light_engine: ChunkLightEngine::new(geometry, dimension.has_skylight()),
            block_entities: BTreeMap::new(),
            loot_chests: BTreeMap::new(),
            spawners: BTreeMap::new(),
            pending_fluid_updates: Vec::new(),
            scheduled_block_ticks: Vec::new(),
            scheduled_fluid_ticks: Vec::new(),
            spawn_pos,
        })
    }

    #[inline]
    pub const fn dimension(&self) -> DimensionId {
        self.dimension
    }

    #[inline]
    pub const fn geometry(&self) -> DimensionGeometry {
        self.geometry
    }

    #[inline]
    pub fn store(&self) -> &ChunkStore {
        &self.store
    }

    #[inline]
    pub fn store_mut(&mut self) -> &mut ChunkStore {
        // External callers can unload chunks behind the companion maps.
        self.store_exposed = true;
        &mut self.store
    }

    pub fn is_mob_ticking(&self, pos: BlockPos) -> bool {
        let chunk = crate::chunk_position(pos);
        self.geometry.contains_y(pos.y)
            && self.store.is_loaded(chunk)
            && self
                .simulation_chunks
                .as_ref()
                .is_none_or(|chunks| chunks.get(&chunk) == Some(&ChunkPriority::Viewer))
    }

    /// Count the union of lit, simulated 17x17 spawning windows once,
    /// without constructing a set per viewer or counting distant cached land.
    pub fn spawning_chunks(&self, centers: &[ChunkPos]) -> usize {
        if centers.is_empty() {
            return 0;
        }
        self.light_chunks
            .keys()
            .filter(|p| {
                centers
                    .iter()
                    .any(|c| p.x.abs_diff(c.x).max(p.z.abs_diff(c.z)) <= 8)
                    && self.store.is_loaded(**p)
                    && self
                        .simulation_chunks
                        .as_ref()
                        .is_none_or(|chunks| chunks.get(*p) == Some(&ChunkPriority::Viewer))
            })
            .count()
    }

    /// Budget even completely disjoint player squares. Leave space for a
    /// 5x5 spawn halo and two cold join/respawn batches (including light).
    pub fn simulation_radius(&self, viewers: usize, view_radius: u32) -> u32 {
        let slots = self.max_chunks.saturating_sub(75) / viewers.max(1);
        (1..=view_radius.min(10))
            .rev()
            .find(|r| (2 * r + 1).pow(2) as usize <= slots)
            .unwrap_or(0)
    }

    /// Small standalone callers can request only footing protection.
    pub fn prioritize_visible_chunks(&mut self, centers: &[ChunkPos], view_radius: u32) {
        let radius = u32::from(centers.len() <= self.max_chunks.saturating_sub(9) / 9);
        self.prioritize_simulation_chunks(centers, view_radius, radius, None);
    }

    /// Protect the entire simulation area on every insert, including
    /// chunks still being generated. Outer view data remains disposable.
    /// Return cold positions for nonblocking preparation by the host.
    pub fn prioritize_simulation_chunks(
        &mut self,
        centers: &[ChunkPos],
        view_radius: u32,
        simulation_radius: u32,
        spawn: Option<ChunkPos>,
    ) -> Vec<ChunkPos> {
        self.split_halo = None;
        // Only split disjoint lighting footprints. Keep nearby viewers on
        // the same generator so they share decoration and carving work.
        let halo = view_radius.saturating_add(1);
        self.view_origins.clear();
        if self.dimension == DimensionId::Overworld {
            for &center in centers {
                if self.view_origins.iter().all(|p| {
                    p.x.abs_diff(center.x).max(p.z.abs_diff(center.z)) > halo.saturating_mul(2)
                }) {
                    self.view_origins.push(center);
                    if self.view_origins.len() == self.max_workers {
                        break;
                    }
                }
            }
        }
        let chunks = self.simulation_chunks.get_or_insert_with(BTreeMap::new);
        chunks.clear();
        let mut missing = Vec::new();
        let radius = simulation_radius.min(10) as i32;
        // Insert viewers first. A spawn halo keeps terrain resident but
        // never overrides an overlapping viewer or wakes a herd by itself.
        for (center, r, priority) in centers
            .iter()
            .map(|c| (*c, radius, ChunkPriority::Viewer))
            .chain(spawn.map(|c| (c, 2, ChunkPriority::SpawnOnly)))
        {
            for dz in -r..=r {
                for dx in -r..=r {
                    let pos = ChunkPos {
                        x: center.x.saturating_add(dx),
                        z: center.z.saturating_add(dz),
                    };
                    if chunks.len() < self.max_chunks.saturating_sub(1)
                        && let std::collections::btree_map::Entry::Vacant(entry) = chunks.entry(pos)
                    {
                        entry.insert(priority);
                        if !self.store.is_loaded(pos) {
                            missing.push(pos);
                        }
                    }
                }
            }
        }
        if centers.is_empty() {
            return missing;
        }
        let outer = view_radius.saturating_add(2);
        self.chunk_lru.make_contiguous().sort_by_cached_key(|p| {
            let distance = centers
                .iter()
                .map(|c| c.x.abs_diff(p.x).max(c.z.abs_diff(p.z)))
                .min()
                .unwrap_or(outer);
            outer.saturating_sub(distance)
        });
        missing.sort_by_cached_key(|p| {
            centers
                .iter()
                .map(|c| c.x.abs_diff(p.x).max(c.z.abs_diff(p.z)))
                .min()
                .unwrap_or(outer)
        });
        missing
    }

    #[inline]
    pub fn generator(&self) -> &VanillaChunkGenerator {
        &self.generator
    }

    #[inline]
    pub fn generator_mut(&mut self) -> &mut VanillaChunkGenerator {
        &mut self.generator
    }

    #[inline]
    pub fn spawn_pos(&self) -> BlockPos {
        self.spawn_pos
    }

    #[inline]
    pub fn set_spawn_pos(&mut self, spawn_pos: BlockPos) {
        self.spawn_pos = spawn_pos;
    }

    #[inline]
    pub fn chunk_status(&self, chunk: ChunkPos) -> ChunkStatus {
        self.chunk_status
            .get(&chunk)
            .copied()
            .unwrap_or(ChunkStatus::Empty)
    }

    #[inline]
    pub fn biome_grid(&self, chunk: ChunkPos) -> Option<&VanillaBiomeGrid> {
        self.biome_grids.get(&chunk).map(Arc::as_ref)
    }

    #[inline]
    pub fn light_data(&self, chunk: ChunkPos) -> Option<&ChunkLightData> {
        self.light_chunks.get(&chunk).map(Arc::as_ref)
    }

    /// Share the tick's immutable input instead of cloning the same light
    /// layers and biome sections for each overlapping simulation window.
    pub fn light_snapshot(&self, chunk: ChunkPos) -> Option<Arc<ChunkLightData>> {
        self.light_chunks.get(&chunk).cloned()
    }

    pub fn biome_snapshot(&self, chunk: ChunkPos) -> Option<Arc<VanillaBiomeGrid>> {
        self.biome_grids.get(&chunk).cloned()
    }

    #[inline]
    pub fn light_engine(&self) -> &ChunkLightEngine {
        &self.light_engine
    }

    #[inline]
    pub fn light_engine_mut(&mut self) -> &mut ChunkLightEngine {
        &mut self.light_engine
    }

    #[inline]
    pub fn block_entity(&self, pos: BlockPos) -> Option<&BlockEntityRecord> {
        self.block_entities.get(&pos)
    }

    pub fn chunk_block_entities(&self, chunk: ChunkPos) -> Vec<&BlockEntityRecord> {
        let first = BlockPos {
            x: chunk.x.saturating_mul(16),
            y: i32::MIN,
            z: i32::MIN,
        };
        let last = BlockPos {
            x: first.x.saturating_add(15),
            y: i32::MAX,
            z: i32::MAX,
        };
        self.block_entities
            .range(first..=last)
            .filter(|(pos, _)| (pos.x >> 4) == chunk.x && (pos.z >> 4) == chunk.z)
            .map(|(_, rec)| rec)
            .collect()
    }

    #[inline]
    pub fn loot_chest_meta(&self, pos: BlockPos) -> Option<&PlacedLootChestMeta> {
        self.loot_chests.get(&pos)
    }

    #[inline]
    pub fn spawner_meta(&self, pos: BlockPos) -> Option<&PlacedSpawnerMeta> {
        self.spawners.get(&pos)
    }

    #[inline]
    pub fn pending_fluid_updates(&self) -> &[[i32; 3]] {
        &self.pending_fluid_updates
    }

    #[inline]
    pub fn scheduled_block_ticks(&self) -> &[(BlockPos, u32, i8)] {
        &self.scheduled_block_ticks
    }

    #[inline]
    pub fn scheduled_fluid_ticks(&self) -> &[(BlockPos, u32, i8)] {
        &self.scheduled_fluid_ticks
    }

    pub fn enqueue_fluid_update(&mut self, pos: [i32; 3]) -> bool {
        if self.pending_fluid_updates.len() >= MAX_PENDING_TICKS {
            return false;
        }
        self.pending_fluid_updates.push(pos);
        true
    }

    pub fn enqueue_block_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) -> bool {
        if self.scheduled_block_ticks.len() >= MAX_PENDING_TICKS {
            return false;
        }
        self.scheduled_block_ticks.push((pos, delay, priority));
        true
    }

    pub fn enqueue_fluid_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) -> bool {
        if self.scheduled_fluid_ticks.len() >= MAX_PENDING_TICKS {
            return false;
        }
        self.scheduled_fluid_ticks.push((pos, delay, priority));
        true
    }

    pub fn drain_pending_fluid_updates(&mut self) -> Vec<[i32; 3]> {
        core::mem::take(&mut self.pending_fluid_updates)
    }

    pub fn drain_scheduled_block_ticks(&mut self) -> Vec<(BlockPos, u32, i8)> {
        core::mem::take(&mut self.scheduled_block_ticks)
    }

    pub fn drain_scheduled_fluid_ticks(&mut self) -> Vec<(BlockPos, u32, i8)> {
        core::mem::take(&mut self.scheduled_fluid_ticks)
    }

    pub fn prune_unloaded_companion_maps(&mut self) {
        self.store_exposed = false;
        let store = &self.store;
        self.chunk_status.retain(|cp, _| store.is_loaded(*cp));
        self.biome_grids.retain(|cp, _| store.is_loaded(*cp));
        self.light_chunks.retain(|cp, _| store.is_loaded(*cp));
        self.light_engine.retain_chunks(|cp| store.is_loaded(cp));
        self.block_entities.retain(|p, _| {
            store.is_loaded(ChunkPos {
                x: p.x >> 4,
                z: p.z >> 4,
            })
        });
        self.loot_chests.retain(|p, _| {
            store.is_loaded(ChunkPos {
                x: p.x >> 4,
                z: p.z >> 4,
            })
        });
        self.spawners.retain(|p, _| {
            store.is_loaded(ChunkPos {
                x: p.x >> 4,
                z: p.z >> 4,
            })
        });
        self.chunk_lru.retain(|cp| store.is_loaded(*cp));
    }

    /// Use a bounded grid of workers for a large single Overworld view.
    /// Leave room for the full lighting border and the same
    /// spawn and arrival reserves as simulation_radius. Reset on every move.
    pub fn split_single_view(&mut self, center: ChunkPos, radius: u32) -> bool {
        self.split_halo = None;
        if self.dimension != DimensionId::Overworld
            || self.view_origins.len() > 1
            || !(8..=12).contains(&radius)
            || self.max_chunks < (2 * radius + 3).pow(2) as usize + 75
        {
            return false;
        }
        if self.max_workers > 2 {
            self.generator.share_view_grid();
        } else {
            self.generator.share_view_border(center.x | 1);
        }
        self.view_origins.clear();
        self.view_origins.push(center);
        self.split_halo = Some(radius + 1);
        true
    }

    /// Only prefetch disjoint views when every halo and the join reserves
    /// fit at once. A crowded world can still request individual chunks.
    pub fn split_disjoint_views(&mut self, centers: &[ChunkPos], radius: u32) -> bool {
        self.split_halo = None;
        if !(8..=12).contains(&radius)
            || !(2..=self.max_workers).contains(&centers.len())
            || centers != self.view_origins.as_slice()
            || self.max_chunks < (2 * radius + 3).pow(2) as usize * centers.len() + 75
        {
            return false;
        }
        let halo = radius + 1;
        for (i, c) in centers.iter().enumerate() {
            if centers[..i]
                .iter()
                .any(|p| p.x.abs_diff(c.x).max(p.z.abs_diff(c.z)) <= 2 * halo)
            {
                return false;
            }
        }
        self.split_halo = Some(halo);
        true
    }

    /// Interleave worker IDs across distant views. Each view gets at
    /// least one worker, then divides its own square among any spare ones.
    pub fn terrain_worker_index(&self, pos: ChunkPos) -> usize {
        let origins = &self.view_origins;
        let (index, center) = match origins.as_slice() {
            [] => return 0,
            [only] => (0, *only),
            many => many
                .iter()
                .copied()
                .enumerate()
                .min_by_key(|(_, p)| p.x.abs_diff(pos.x).max(p.z.abs_diff(pos.z)))
                .unwrap_or((0, many[0])),
        };
        let Some(halo) = self.split_halo else {
            return index;
        };
        let workers = 1 + (self.max_workers - index - 1) / origins.len();
        index + origins.len() * Self::grid_lane(pos, center, halo, workers)
    }

    fn grid_lane(pos: ChunkPos, center: ChunkPos, halo: u32, workers: usize) -> usize {
        if workers == 2 {
            return usize::from(pos.x < (center.x | 1));
        }
        // Align cuts inside a 2x2 source group. Both sides already need one
        // neighboring source. An outside cut would repeat its other column.
        // Feature groups start at even X and odd Z, including below zero.
        let (nx, nz) = match workers {
            3 | 5 => (workers, 1),
            4 => (2, 2),
            6 => (3, 2),
            8 => (4, 2),
            9 => (3, 3),
            10 => (5, 2),
            _ => return 0,
        };
        let band = |v: i32, c: i32, count: usize, parity: i64| {
            let start = i64::from(c) - i64::from(halo);
            (1..count)
                .filter(|&i| {
                    let cut = start + i64::from(2 * halo + 1) * i as i64 / count as i64;
                    i64::from(v) >= cut + ((cut ^ parity) & 1)
                })
                .count()
        };
        let col = band(pos.x, center.x, nx, 1);
        let row = band(pos.z, center.z, nz, 0);
        row * nx + nx - 1 - col
    }

    pub const fn terrain_worker_limit(&self) -> usize {
        self.max_workers
    }

    fn terrain_pending(&self, pos: ChunkPos) -> bool {
        self.terrain_worker
            .as_ref()
            .is_some_and(|w| w.contains(pos))
            || self
                .additional
                .iter()
                .flatten()
                .any(|d| d.worker.contains(pos))
    }

    fn in_split_view(&self, pos: ChunkPos) -> bool {
        self.split_halo.is_some_and(|halo| {
            self.view_origins
                .iter()
                .any(|p| pos.x.abs_diff(p.x).max(pos.z.abs_diff(p.z)) <= halo)
        })
    }

    /// Only centers in the current view with a settled 3×3 halo can be
    /// encoded speculatively. Each install can expose at most nine.
    pub fn ready_stream_centers(&self, finished: ChunkPos) -> impl Iterator<Item = ChunkPos> + '_ {
        let neighborhood = |p: ChunkPos| {
            (-1..=1).flat_map(move |dz| {
                (-1..=1).map(move |dx| ChunkPos {
                    x: p.x.saturating_add(dx),
                    z: p.z.saturating_add(dz),
                })
            })
        };
        neighborhood(finished).filter(move |&p| {
            self.stream_light.is_none()
                && self.split_halo.is_some_and(|halo| {
                    self.view_origins
                        .iter()
                        .any(|c| p.x.abs_diff(c.x).max(p.z.abs_diff(c.z)) < halo)
                })
                && neighborhood(p).all(|q| self.store.is_loaded(q) && self.light_data(q).is_some())
        })
    }

    /// Prefetch only from an already planned view queue. A refill must
    /// match every outstanding position in order.
    pub fn request_view_chunks(
        &mut self,
        queue: &VecDeque<ChunkPos>,
    ) -> Result<(), DimensionError> {
        let Some(&pos) = queue.front() else {
            return Ok(());
        };
        if self.split_halo.is_none() {
            return self.request_chunk(pos);
        }
        let lane = self.terrain_worker_index(pos);
        let worker = if lane == 0 {
            self.terrain_worker.as_ref()
        } else {
            self.additional[lane - 1].as_ref().map(|d| &d.worker)
        };
        let busy = worker.filter(|w| w.pending.is_some());
        let skip = if let Some(worker) = busy {
            if !self.in_split_view(pos) {
                return Ok(());
            }
            let Some(count) = worker.refill_after(queue) else {
                return Ok(());
            };
            count
        } else {
            if self.terrain_pending(pos) {
                return Ok(());
            }
            1
        };
        if self.store.is_loaded(pos) {
            return Ok(());
        }
        let mut tail = VecDeque::new();
        for &next in queue.iter().take(terrain_worker::MAX_BATCH).skip(skip) {
            if self.terrain_worker_index(next) != lane || !self.in_split_view(next) {
                break;
            }
            if next != pos
                && !tail.contains(&next)
                && !self.store.is_loaded(next)
                && !self.terrain_pending(next)
            {
                tail.push_back(next);
            }
        }
        if busy.is_none() {
            return self.request_terrain(pos, tail);
        }
        let worker = if lane == 0 {
            self.terrain_worker.as_mut()
        } else {
            self.additional[lane - 1].as_mut().map(|d| &mut d.worker)
        };
        if let Some(worker) = worker {
            worker.extend_view(tail);
        }
        Ok(())
    }

    /// An individual request never adds speculative work.
    pub fn request_chunk(&mut self, pos: ChunkPos) -> Result<(), DimensionError> {
        if self.store.is_loaded(pos) || self.terrain_pending(pos) {
            return Ok(());
        }
        self.request_terrain(pos, VecDeque::new())
    }

    fn request_terrain(
        &mut self,
        pos: ChunkPos,
        tail: VecDeque<ChunkPos>,
    ) -> Result<(), DimensionError> {
        let lane = self.terrain_worker_index(pos);
        // Preserve hot join data before the primary swaps out its generator.
        // Larger grids start additional workers only when sent actual work.
        let single = self.split_halo.is_some() && self.view_origins.len() == 1;
        if self.max_workers == 2 && single && self.additional[0].is_none() {
            self.additional[0] = Some(Box::new(DistantTerrain {
                worker: TerrainWorker::new(&self.generator, self.max_workers)?,
                generator: self.generator.fork_view(),
            }));
        }
        if lane != 0 {
            let slot = &mut self.additional[lane - 1];
            if slot.is_none() {
                let generator = if single {
                    self.generator.fork_view()
                } else {
                    self.generator.without_cache()
                };
                *slot = Some(Box::new(DistantTerrain {
                    worker: TerrainWorker::new(&generator, self.max_workers)?,
                    generator,
                }));
            }
            let d = slot.as_mut().ok_or(DimensionError::TerrainWorker)?;
            return d.worker.request(&mut d.generator, pos, tail);
        }
        if self.terrain_worker.is_none() {
            self.terrain_worker = Some(TerrainWorker::new(&self.generator, self.max_workers)?);
        }
        if let Some(worker) = &mut self.terrain_worker {
            worker.request(&mut self.generator, pos, tail)?;
        }
        Ok(())
    }

    pub fn pending_stream_light(&self) -> Option<ChunkPos> {
        self.stream_light
    }

    /// Advance one lighting slice or commit one terrain snapshot. The caller
    /// replays saved edits immediately on Some, before light seeding and
    /// before any reader can observe the new terrain.
    pub fn poll_chunk(&mut self) -> Result<Option<ChunkPos>, DimensionError> {
        if let Some(pos) = self.stream_light {
            let prepared = self.prepared_light.take();
            if !self.store.is_loaded(pos) {
                self.stream_light = None;
                return Ok(None);
            }
            #[cfg(test)]
            let mut stage = std::time::Instant::now();
            if prepared.is_some_and(|light| light.install(&mut self.light_engine, &self.store, pos))
            {
                #[cfg(test)]
                {
                    self.prepared_count += 1;
                    self.light_timings[0] += stage.elapsed();
                    stage = std::time::Instant::now();
                }
            } else if !self.light_engine.has_chunk(pos) {
                self.light_engine
                    .initialize_chunk(&self.store, pos, &vanilla_light_shape_props);
                #[cfg(test)]
                {
                    self.light_timings[0] += stage.elapsed();
                    stage = std::time::Instant::now();
                }
                self.light_engine.propagate_light_sources(
                    &self.store,
                    pos,
                    &vanilla_light_shape_props,
                );
                #[cfg(test)]
                {
                    self.light_timings[1] += stage.elapsed();
                    stage = std::time::Instant::now();
                }
                self.light_engine.seed_stream_sky(&self.store, pos);
                #[cfg(test)]
                {
                    self.light_timings[2] += stage.elapsed();
                    stage = std::time::Instant::now();
                }
            }
            let affected = self.light_engine.advance_stream_light(&self.store, 8192);
            #[cfg(test)]
            {
                self.light_timings[3] += stage.elapsed();
                stage = std::time::Instant::now();
            }
            if let Some(affected) = affected {
                self.publish_light(pos, affected);
                #[cfg(test)]
                {
                    self.light_timings[4] += stage.elapsed();
                }
                self.stream_light = None;
            }
            return Ok(None);
        }
        let Some(mut chunk) = self.next_ready_terrain()? else {
            return Ok(None);
        };
        let pos = chunk.generated.position;
        if self.store.is_loaded(pos) {
            return Ok(None);
        }
        chunk.generated.status = ChunkStatus::Full;
        let prepared = chunk.light.take();
        self.install_generated_chunk_inner(chunk, false)?;
        self.prepared_light = prepared;
        self.stream_light = Some(pos);
        Ok(Some(pos))
    }

    // Advance fairly across all created workers, including jobs finishing
    // after a view change. Never wait on a slower worker during a poll.
    fn next_ready_terrain(&mut self) -> Result<Option<PendingTerrain>, DimensionError> {
        for offset in 0..self.max_workers {
            let lane = (self.next_worker + offset) % self.max_workers;
            let (worker, generator) = if lane == 0 {
                let Some(worker) = &mut self.terrain_worker else {
                    continue;
                };
                (worker, &mut self.generator)
            } else {
                let Some(d) = &mut self.additional[lane - 1] else {
                    continue;
                };
                (&mut d.worker, &mut d.generator)
            };
            let lookahead = worker.lookahead;
            if let Some(ready) = worker.receive(generator, false)? {
                // After a teleport, never evict current terrain to install
                // speculative results from the former view.
                if lookahead && !self.in_split_view(ready.generated.position) {
                    continue;
                }
                self.next_worker = (lane + 1) % self.max_workers;
                return Ok(Some(ready));
            }
        }
        Ok(None)
    }

    // Reuse an exact in-flight result from any worker. A synchronous
    // request for another area must not drain the distant viewer's job.
    fn generate_now(
        &mut self,
        pos: ChunkPos,
        target: ChunkStatus,
    ) -> Result<PendingTerrain, DimensionError> {
        for d in self.additional.iter_mut().flatten() {
            if let Some(ready) = d.worker.claim(&mut d.generator, pos)?
                && target == ChunkStatus::Features
            {
                return Ok(ready);
            }
        }
        if let Some(worker) = &mut self.terrain_worker
            && let Some(ready) = worker.claim(&mut self.generator, pos)?
            && target == ChunkStatus::Features
        {
            return Ok(ready);
        }
        if target == ChunkStatus::Features {
            let generated = self.generator.generate_streamed_chunk(pos, None)?;
            return PendingTerrain::stage(generated, terrain_store(self.geometry, 1));
        }
        Ok(self.generator.generate_chunk_to_status(pos, target)?.into())
    }

    pub fn ensure_chunk_to_status(
        &mut self,
        chunk: ChunkPos,
        target: ChunkStatus,
    ) -> Result<ChunkStatus, DimensionError> {
        let current = self.chunk_status(chunk);
        if self.store.is_loaded(chunk) && current >= target {
            if self.stream_light == Some(chunk) && target >= ChunkStatus::Light {
                self.finish_stream_light();
            }
            return Ok(current);
        }
        // Generate up to `Features` when `target >= Light` so we skip the redundant isolated
        // single-chunk light pass and compute 3x3 cross-chunk light once on installation.
        let gen_target = if target >= ChunkStatus::Light {
            ChunkStatus::Features
        } else {
            target
        };
        let mut pending = self.generate_now(chunk, gen_target)?;
        pending.generated.status = target;
        self.install_generated_chunk_inner(pending, true)
    }

    fn ensure_chunk_deferred_light(
        &mut self,
        chunk: ChunkPos,
        target: ChunkStatus,
    ) -> Result<(ChunkStatus, bool), DimensionError> {
        let current = self.chunk_status(chunk);
        if self.store.is_loaded(chunk) && current >= target {
            return Ok((current, false));
        }
        let gen_target = if target >= ChunkStatus::Light {
            ChunkStatus::Features
        } else {
            target
        };
        let mut pending = self.generate_now(chunk, gen_target)?;
        pending.generated.status = target;
        let status = self.install_generated_chunk_inner(pending, false)?;
        Ok((status, true))
    }

    pub fn ensure_chunk(&mut self, chunk: ChunkPos) -> Result<ChunkStatus, DimensionError> {
        self.ensure_chunk_to_status(chunk, ChunkStatus::Full)
    }

    pub fn install_generated_chunk(
        &mut self,
        generated: GeneratedChunk,
    ) -> Result<ChunkStatus, DimensionError> {
        self.install_generated_chunk_inner(generated.into(), true)
    }

    fn install_generated_chunk_inner(
        &mut self,
        PendingTerrain {
            generated, source, ..
        }: PendingTerrain,
        relight_now: bool,
    ) -> Result<ChunkStatus, DimensionError> {
        self.finish_stream_light();
        let pos = generated.position;
        let status = generated.status;

        // Normal installation and eviction maintain the maps incrementally.
        // Avoid a full scan of every loaded chunk on every streamed insert.
        if self.store_exposed {
            self.prune_unloaded_companion_maps();
        }
        if !self.store.is_loaded(pos) {
            while self.store.loaded_chunks() >= self.max_chunks {
                // Simultaneous joins can fill the cache after the last
                // priority refresh. Move protected entries to the back once
                // instead of walking the same prefix for every insertion.
                if let Some(count) = self.chunk_lru.iter().position(|p| {
                    self.simulation_chunks
                        .as_ref()
                        .is_none_or(|chunks| !chunks.contains_key(p))
                }) {
                    self.chunk_lru.rotate_left(count);
                }
                let victim = self
                    .chunk_lru
                    .pop_front()
                    .or_else(|| self.chunk_status.keys().next().copied());
                let Some(evict_pos) = victim else {
                    break;
                };
                self.unload_chunk(evict_pos);
            }
        }

        // Keep snapshot validation for external inputs, partial stages and
        // callers that replaced the store while a job was in flight.
        match source {
            TerrainSource::Snapshot(snapshot) => self.store.restore_chunk(&snapshot)?,
            TerrainSource::Staged(staged) => {
                if !self.store.adopt_staged_chunk(staged, pos) {
                    self.store.restore_chunk(&generated.snapshot())?;
                }
            }
        }
        self.chunk_lru.retain(|&c| c != pos);
        self.chunk_lru.push_back(pos);
        self.chunk_status.insert(pos, status);
        self.biome_grids.insert(
            pos,
            Arc::new(VanillaBiomeGrid::from_sections(
                generated.geometry,
                generated.biome_sections,
            )),
        );

        // Replace block entities and structure metadata within this chunk before inserting new ones.
        self.clear_chunk_metadata(pos);
        for rec in generated.block_entities {
            self.block_entities.insert(rec.pos, rec);
        }
        for chest in generated.loot_chests {
            let bpos = BlockPos {
                x: chest.pos[0],
                y: chest.pos[1],
                z: chest.pos[2],
            };
            self.loot_chests.insert(bpos, chest);
        }
        for spawner in generated.spawners {
            let bpos = BlockPos {
                x: spawner.pos[0],
                y: spawner.pos[1],
                z: spawner.pos[2],
            };
            self.spawners.insert(bpos, spawner);
        }
        let avail = MAX_PENDING_TICKS.saturating_sub(self.pending_fluid_updates.len());
        self.pending_fluid_updates
            .extend(generated.fluid_updates.into_iter().take(avail));

        if relight_now && status >= ChunkStatus::Light {
            if self.light_engine.has_chunk(pos) {
                self.light_engine.unload_chunk(pos);
            }
            let affected =
                self.light_engine
                    .load_chunk(&self.store, pos, vanilla_light_shape_props);
            self.publish_light(pos, affected);
        }
        Ok(status)
    }

    // Explicit synchronous callers such as world edits must see all earlier
    // changes, including cross-border light. No worker holds a stale copy.
    fn finish_stream_light(&mut self) {
        if let Some(pos) = self.stream_light.take() {
            self.prepared_light = None;
            self.relight_now(pos);
        }
    }

    pub fn recompute_light_with_neighbors(&mut self, chunk: ChunkPos) -> Option<&ChunkLightData> {
        self.finish_stream_light();
        self.relight_now(chunk)
    }

    fn relight_now(&mut self, chunk: ChunkPos) -> Option<&ChunkLightData> {
        if !self.store.is_loaded(chunk) {
            return None;
        }
        let affected = if !self.light_engine.has_chunk(chunk) {
            self.light_engine
                .load_chunk(&self.store, chunk, vanilla_light_shape_props)
        } else if self.light_engine.has_light_work() {
            self.light_engine
                .run_light_updates(&self.store, vanilla_light_shape_props)
        } else {
            Vec::new()
        };
        self.publish_light(chunk, affected);
        self.light_chunks.get(&chunk).map(Arc::as_ref)
    }

    fn publish_light(&mut self, chunk: ChunkPos, affected: Vec<ChunkPos>) {
        for cp in affected {
            if self.store.is_loaded(cp)
                && let Some(light) = self.light_engine.export_chunk_light(cp)
            {
                self.light_chunks.insert(cp, Arc::new(light));
            }
        }
        if !self.light_chunks.contains_key(&chunk)
            && let Some(light) = self.light_engine.export_chunk_light(chunk)
        {
            self.light_chunks.insert(chunk, Arc::new(light));
        }
    }

    pub fn unload_chunk(&mut self, chunk: ChunkPos) -> bool {
        self.finish_stream_light();
        let existed = self.store.unload_chunk(chunk);
        self.chunk_lru.retain(|&c| c != chunk);
        self.chunk_status.remove(&chunk);
        self.biome_grids.remove(&chunk);
        self.light_chunks.remove(&chunk);
        self.light_engine.unload_chunk(chunk);
        self.clear_chunk_metadata(chunk);
        if self.store_exposed {
            self.prune_unloaded_companion_maps();
        }
        existed
    }

    fn clear_chunk_metadata(&mut self, chunk: ChunkPos) {
        self.block_entities
            .retain(|p, _| (p.x >> 4) != chunk.x || (p.z >> 4) != chunk.z);
        self.loot_chests
            .retain(|p, _| (p.x >> 4) != chunk.x || (p.z >> 4) != chunk.z);
        self.spawners
            .retain(|p, _| (p.x >> 4) != chunk.x || (p.z >> 4) != chunk.z);
    }

    fn clear_block_metadata_if_block_changed(
        &mut self,
        pos: BlockPos,
        prev: VanillaBlockState,
        next: VanillaBlockState,
    ) {
        let block_changed = match (blocks::state_to_block(prev), blocks::state_to_block(next)) {
            (Some(a), Some(b)) => a != b,
            _ => prev.0 != next.0,
        };
        if block_changed {
            self.block_entities.remove(&pos);
            self.loot_chests.remove(&pos);
            self.spawners.remove(&pos);
        }
    }

    pub fn set_block_raw(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError> {
        let prev = VanillaBlockState(self.store.set_block(pos, BlockState(state.0))?.0);
        self.clear_block_metadata_if_block_changed(pos, prev, state);
        self.light_engine
            .on_block_changed(&self.store, pos, vanilla_light_shape_props);
        Ok(prev)
    }

    pub fn set_block_with_updates(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<BlockEditOutcome, WorldError> {
        let previous = self.set_block_raw(pos, state)?;
        let updates = propagate_neighbor_updates_in_store(&mut self.store, pos, false);

        for &(mpos, mprev, mnext) in &updates.mutated {
            self.clear_block_metadata_if_block_changed(mpos, mprev, mnext);
            self.light_engine
                .on_block_changed(&self.store, mpos, vanilla_light_shape_props);
        }
        for &(p, delay) in &updates.block_ticks {
            let _ = self.enqueue_block_tick(p, delay, 0);
        }
        for &fpos in &updates.falling_triggers {
            let _ = self.enqueue_block_tick(fpos, 2, 0);
        }
        for &fpos in &updates.fluid_ticks {
            let _ = self.enqueue_fluid_update([fpos.x, fpos.y, fpos.z]);
        }

        // Ensure any chunk loaded directly into `store_mut` (bypassing `install_generated_chunk`)
        // is initialized in `light_engine` before running incremental updates.
        let mut relit_chunks = Vec::new();
        let origin_cp = ChunkPos {
            x: pos.x >> 4,
            z: pos.z >> 4,
        };
        if self.store.is_loaded(origin_cp) && !self.light_engine.has_chunk(origin_cp) {
            for cp in
                self.light_engine
                    .load_chunk(&self.store, origin_cp, vanilla_light_shape_props)
            {
                if self.store.is_loaded(cp) && !relit_chunks.contains(&cp) {
                    relit_chunks.push(cp);
                }
            }
        }
        for &(mpos, _, _) in &updates.mutated {
            let mcp = ChunkPos {
                x: mpos.x >> 4,
                z: mpos.z >> 4,
            };
            if self.store.is_loaded(mcp) && !self.light_engine.has_chunk(mcp) {
                for cp in self
                    .light_engine
                    .load_chunk(&self.store, mcp, vanilla_light_shape_props)
                {
                    if self.store.is_loaded(cp) && !relit_chunks.contains(&cp) {
                        relit_chunks.push(cp);
                    }
                }
            }
        }

        for cp in self
            .light_engine
            .run_light_updates(&self.store, vanilla_light_shape_props)
        {
            if self.store.is_loaded(cp) && !relit_chunks.contains(&cp) {
                relit_chunks.push(cp);
            }
        }

        for &cp in &relit_chunks {
            if let Some(light) = self.light_engine.export_chunk_light(cp) {
                self.light_chunks.insert(cp, Arc::new(light));
            }
        }

        Ok(BlockEditOutcome {
            previous,
            updates,
            relit_chunks,
        })
    }
}

impl BiomeLookup for DimensionState {
    fn biome_at(&self, pos: BlockPos) -> Option<BiomeId> {
        let chunk = ChunkPos {
            x: pos.x >> 4,
            z: pos.z >> 4,
        };
        if let Some(grid) = self.biome_grids.get(&chunk) {
            return Some(grid.biome_at_local(pos.x.rem_euclid(16), pos.y, pos.z.rem_euclid(16)));
        }
        Some(self.generator.biome_at_quart(
            quart_from_block(pos.x),
            quart_from_block(pos.y),
            quart_from_block(pos.z),
        ))
    }
}

impl LightLookup for DimensionState {
    fn sky_light(&self, pos: BlockPos) -> u8 {
        let chunk = ChunkPos {
            x: pos.x >> 4,
            z: pos.z >> 4,
        };
        let Some(light) = self.light_chunks.get(&chunk) else {
            return 0;
        };
        light.sky_light(
            pos.x.rem_euclid(16) as u8,
            pos.y,
            pos.z.rem_euclid(16) as u8,
        )
    }

    fn block_light(&self, pos: BlockPos) -> u8 {
        let chunk = ChunkPos {
            x: pos.x >> 4,
            z: pos.z >> 4,
        };
        let Some(light) = self.light_chunks.get(&chunk) else {
            return 0;
        };
        light.block_light(
            pos.x.rem_euclid(16) as u8,
            pos.y,
            pos.z.rem_euclid(16) as u8,
        )
    }
}

// ---------------------------------------------------------------------------
// DimensionManager & WorldAccess Views
// ---------------------------------------------------------------------------

pub struct DimensionManager {
    seed: i64,
    world_tick: u64,
    day_time: u64,
    is_raining: bool,
    is_thundering: bool,
    sky_darkness: u8,
    overworld: DimensionState,
    nether: DimensionState,
    end: DimensionState,
}

impl DimensionManager {
    pub fn new(seed: i64, max_chunks_per_dimension: usize) -> Result<Self, DimensionError> {
        Ok(Self {
            seed,
            world_tick: 0,
            day_time: 1_000,
            is_raining: false,
            is_thundering: false,
            sky_darkness: 0,
            overworld: DimensionState::new(DimensionId::Overworld, seed, max_chunks_per_dimension)?,
            nether: DimensionState::new(DimensionId::Nether, seed, max_chunks_per_dimension)?,
            end: DimensionState::new(DimensionId::End, seed, max_chunks_per_dimension)?,
        })
    }

    #[inline]
    pub const fn seed(&self) -> i64 {
        self.seed
    }

    #[inline]
    pub const fn world_tick(&self) -> u64 {
        self.world_tick
    }

    #[inline]
    pub const fn day_time(&self) -> u64 {
        self.day_time
    }

    pub fn advance_time(&mut self, ticks: u64) {
        self.world_tick = self.world_tick.wrapping_add(ticks);
        self.day_time = (self.day_time + ticks) % 24_000;
    }

    pub fn set_weather(&mut self, is_raining: bool, is_thundering: bool, sky_darkness: u8) {
        self.is_raining = is_raining;
        self.is_thundering = is_thundering;
        self.sky_darkness = sky_darkness;
    }

    #[inline]
    pub fn dimension(&self, dim: DimensionId) -> &DimensionState {
        match dim {
            DimensionId::Overworld => &self.overworld,
            DimensionId::Nether => &self.nether,
            DimensionId::End => &self.end,
        }
    }

    #[inline]
    pub fn dimension_mut(&mut self, dim: DimensionId) -> &mut DimensionState {
        match dim {
            DimensionId::Overworld => &mut self.overworld,
            DimensionId::Nether => &mut self.nether,
            DimensionId::End => &mut self.end,
        }
    }

    #[inline]
    pub fn store(&self, dim: DimensionId) -> &ChunkStore {
        self.dimension(dim).store()
    }

    #[inline]
    pub fn store_mut(&mut self, dim: DimensionId) -> &mut ChunkStore {
        self.dimension_mut(dim).store_mut()
    }

    #[inline]
    pub fn chunk_status(&self, dim: DimensionId, chunk: ChunkPos) -> ChunkStatus {
        self.dimension(dim).chunk_status(chunk)
    }

    pub fn ensure_chunk(
        &mut self,
        dim: DimensionId,
        chunk: ChunkPos,
    ) -> Result<ChunkStatus, DimensionError> {
        self.dimension_mut(dim).ensure_chunk(chunk)
    }

    pub fn ensure_chunk_to_status(
        &mut self,
        dim: DimensionId,
        chunk: ChunkPos,
        status: ChunkStatus,
    ) -> Result<ChunkStatus, DimensionError> {
        self.dimension_mut(dim)
            .ensure_chunk_to_status(chunk, status)
    }

    /// Generates a bounded `(2 * radius + 1)^2` chunk area to `Full` and computes `3x3` border
    /// lighting once per chunk after all chunks in the area are resident.
    pub fn generate_area(
        &mut self,
        dim: DimensionId,
        center: ChunkPos,
        radius: i32,
    ) -> Result<usize, DimensionError> {
        let r = radius.max(0);
        let state = self.dimension_mut(dim);
        state.finish_stream_light();
        let mut count = 0_usize;
        let mut newly_generated = Vec::new();
        for dz in -r..=r {
            for dx in -r..=r {
                let pos = ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                };
                let (_, generated) = state.ensure_chunk_deferred_light(pos, ChunkStatus::Full)?;
                if generated {
                    newly_generated.push(pos);
                }
                count += 1;
            }
        }

        for &pos in &newly_generated {
            if state.light_engine.has_chunk(pos) {
                state.light_engine.unload_chunk(pos);
            }
            state
                .light_engine
                .initialize_chunk(&state.store, pos, &vanilla_light_shape_props);
        }
        for &pos in &newly_generated {
            state.light_engine.propagate_light_sources(
                &state.store,
                pos,
                &vanilla_light_shape_props,
            );
        }
        let affected = state
            .light_engine
            .run_light_updates(&state.store, vanilla_light_shape_props);
        for cp in affected.into_iter().chain(newly_generated) {
            if state.store.is_loaded(cp)
                && let Some(light) = state.light_engine.export_chunk_light(cp)
            {
                state.light_chunks.insert(cp, Arc::new(light));
            }
        }
        Ok(count)
    }

    pub fn unload_chunk(&mut self, dim: DimensionId, chunk: ChunkPos) -> bool {
        self.dimension_mut(dim).unload_chunk(chunk)
    }

    pub fn set_block_with_updates(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<BlockEditOutcome, WorldError> {
        self.dimension_mut(dim).set_block_with_updates(pos, state)
    }

    pub fn read_view(&self, dim: DimensionId) -> DimensionWorldView<'_> {
        DimensionWorldView {
            state: self.dimension(dim),
        }
    }

    pub fn world(&mut self, dim: DimensionId) -> DimensionWorldMut<'_> {
        let world_tick = self.world_tick;
        let day_time = self.day_time;
        let is_raining = self.is_raining;
        let is_thundering = self.is_thundering;
        let sky_darkness = self.sky_darkness;
        let state = match dim {
            DimensionId::Overworld => &mut self.overworld,
            DimensionId::Nether => &mut self.nether,
            DimensionId::End => &mut self.end,
        };
        DimensionWorldMut {
            state,
            world_tick,
            day_time,
            is_raining,
            is_thundering,
            sky_darkness,
        }
    }
}

pub struct DimensionWorldView<'a> {
    state: &'a DimensionState,
}

impl DimensionWorldView<'_> {
    #[inline]
    pub fn state(&self) -> &DimensionState {
        self.state
    }
}

impl BiomeLookup for DimensionWorldView<'_> {
    fn biome_at(&self, pos: BlockPos) -> Option<BiomeId> {
        self.state.biome_at(pos)
    }
}

impl LightLookup for DimensionWorldView<'_> {
    fn sky_light(&self, pos: BlockPos) -> u8 {
        self.state.sky_light(pos)
    }

    fn block_light(&self, pos: BlockPos) -> u8 {
        self.state.block_light(pos)
    }
}

pub struct DimensionWorldMut<'a> {
    state: &'a mut DimensionState,
    world_tick: u64,
    day_time: u64,
    is_raining: bool,
    is_thundering: bool,
    sky_darkness: u8,
}

impl DimensionWorldMut<'_> {
    #[inline]
    pub fn state(&self) -> &DimensionState {
        self.state
    }
}

impl WorldAccess for DimensionWorldMut<'_> {
    fn is_mob_ticking(&self, pos: BlockPos) -> bool {
        self.state.is_mob_ticking(pos)
    }

    fn dimension(&self) -> DimensionId {
        self.state.dimension
    }

    fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
        self.state.store.block(pos).map(|b| VanillaBlockState(b.0))
    }

    fn set_block(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError> {
        self.state
            .set_block_with_updates(pos, state)
            .map(|outcome| outcome.previous)
    }

    fn get_block_entity(&self, pos: BlockPos) -> Option<&BlockEntityRecord> {
        self.state.block_entities.get(&pos)
    }

    fn set_block_entity(&mut self, record: BlockEntityRecord) -> Result<(), WorldError> {
        let cp = ChunkPos {
            x: record.pos.x >> 4,
            z: record.pos.z >> 4,
        };
        if !self.state.store.is_loaded(cp) {
            return Err(WorldError::Unavailable);
        }
        self.state.block_entities.insert(record.pos, record);
        Ok(())
    }

    fn remove_block_entity(&mut self, pos: BlockPos) -> Option<BlockEntityRecord> {
        self.state.block_entities.remove(&pos)
    }

    fn schedule_block_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        let _ = self.state.enqueue_block_tick(pos, delay, priority);
    }

    fn schedule_fluid_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        let _ = self.state.enqueue_fluid_tick(pos, delay, priority);
    }

    fn world_tick(&self) -> u64 {
        self.world_tick
    }

    fn day_time(&self) -> u64 {
        self.day_time
    }

    fn is_raining(&self) -> bool {
        self.is_raining
    }

    fn is_thundering(&self) -> bool {
        self.is_thundering
    }

    fn sky_darkness(&self) -> u8 {
        self.sky_darkness
    }

    fn spawn_pos(&self) -> BlockPos {
        self.state.spawn_pos
    }
}

impl BiomeLookup for DimensionWorldMut<'_> {
    fn biome_at(&self, pos: BlockPos) -> Option<BiomeId> {
        self.state.biome_at(pos)
    }
}

impl LightLookup for DimensionWorldMut<'_> {
    fn sky_light(&self, pos: BlockPos) -> u8 {
        self.state.sky_light(pos)
    }

    fn block_light(&self, pos: BlockPos) -> u8 {
        self.state.block_light(pos)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use ironleaf_model::blocks;

    use super::*;
    use crate::vanilla_biomes::{BIOME_END_HIGHLANDS, BIOME_NETHER_WASTES};

    #[test]
    #[ignore = "compare all 729 installed chunks with two and ten terrain workers"]
    fn profile_unexplored_workers() -> Result<(), DimensionError> {
        let expected = profile_batch(2)?;
        assert_eq!(profile_batch(10)?, expected);
        Ok(())
    }

    fn profile_batch(workers: usize) -> Result<u64, DimensionError> {
        use std::hash::{DefaultHasher, Hasher};
        let center = ChunkPos { x: 412, z: -300 };
        let mut state = DimensionState::new(DimensionId::Overworld, 0, 1024)?;
        state.max_workers = workers;
        assert!(state.split_single_view(center, 12));
        let mut chunks = Vec::new();
        for z in center.z - 12..=center.z + 12 {
            for x in center.x - 12..=center.x + 12 {
                chunks.push(ChunkPos { x, z });
            }
        }
        chunks.sort_unstable_by_key(|pos| {
            let x = i64::from(pos.x) - i64::from(center.x);
            let z = i64::from(pos.z) - i64::from(center.z);
            let r = x.abs().max(z.abs());
            if r <= 3 {
                return (0, x * x + z * z, x, z);
            }
            let (side, along) = if z == -r {
                (0, x)
            } else if x == r {
                (1, z)
            } else if z == r {
                (2, -x)
            } else {
                (3, -z)
            };
            ((r - 1) / 3, side, along, r)
        });
        let mut queues = vec![VecDeque::new(); state.terrain_worker_limit()];
        let mut seen = [[false; 27]; 27];
        for p in chunks {
            for z in p.z - 1..=p.z + 1 {
                for x in p.x - 1..=p.x + 1 {
                    let col = (x - center.x + 13) as usize;
                    let row = (z - center.z + 13) as usize;
                    if !std::mem::replace(&mut seen[row][col], true) {
                        let pos = ChunkPos { x, z };
                        queues[state.terrain_worker_index(pos)].push_back(pos);
                    }
                }
            }
        }
        let start = std::time::Instant::now();
        let mut owner = std::time::Duration::ZERO;
        let mut done = 0;
        let mut order = Vec::with_capacity(729);
        while done < 729 || state.pending_stream_light().is_some() {
            assert!(start.elapsed().as_secs() < 120);
            let poll = std::time::Instant::now();
            for queue in &mut queues {
                while let Some(&pos) = queue.front() {
                    if !state.store().is_loaded(pos) {
                        state.request_view_chunks(queue)?;
                        break;
                    }
                    queue.pop_front();
                }
            }
            let lighting = state.pending_stream_light().is_some();
            if let Some(pos) = state.poll_chunk()? {
                order.push(pos);
                done += 1;
            } else if !lighting {
                owner += poll.elapsed();
                std::thread::sleep(std::time::Duration::from_micros(100));
                continue;
            }
            owner += poll.elapsed();
        }
        eprintln!(
            "worker count={workers} wall={:?} owner={owner:?} light_init_seed_sky_run_export={:?}",
            start.elapsed(),
            state.light_timings
        );
        crate::vanilla_generator::profile::report();
        if workers > 2 {
            assert!(state.prepared_count > 600);
            check_streamed_lighting(&state, &order);
        }
        let mut hash = DefaultHasher::new();
        assert_eq!(state.biome_grids.len(), 729);
        for (&pos, grid) in &state.biome_grids {
            for &biome in grid.sections.iter().flatten() {
                hash.write_i32(biome);
            }
            let snapshot = state
                .store()
                .snapshot_chunk(pos)
                .ok_or(DimensionError::TerrainWorker)?;
            for (cell, block) in snapshot.entries {
                hash.write_u8(cell.x);
                hash.write_i32(cell.y);
                hash.write_u8(cell.z);
                hash.write_u64(block.0 as u64);
            }
        }
        eprintln!("installed digest={:x}", hash.finish());
        Ok(hash.finish())
    }

    // Replay the actual worker arrival order with the previous live solver
    // after the clock stops. No future neighbor is visible to the reference.
    fn check_streamed_lighting(state: &DimensionState, order: &[ChunkPos]) {
        let mut store = terrain_store(state.geometry, order.len());
        let mut reference = ChunkLightEngine::new(state.geometry, true);
        for &pos in order {
            assert!(store.share_loaded_chunk(state.store(), pos));
            reference.initialize_chunk(&store, pos, &vanilla_light_shape_props);
            reference.propagate_light_sources(&store, pos, &vanilla_light_shape_props);
            reference.seed_stream_sky(&store, pos);
            reference.run_light_updates(&store, vanilla_light_shape_props);
        }
        for &pos in order {
            assert_eq!(
                reference.sky_sources(pos),
                state.light_engine.sky_sources(pos),
                "sky sources {pos:?}"
            );
            let expected = reference.export_chunk_light(pos);
            assert!(expected.is_some());
            assert!(
                expected.as_ref() == state.light_data(pos),
                "wire light {pos:?}"
            );
            assert!(
                expected == state.light_engine.export_chunk_light(pos),
                "light {pos:?}"
            );
        }
        eprintln!(
            "checked light on {} columns, {} prepared",
            order.len(),
            state.prepared_count
        );
    }

    #[test]
    fn synchronous_columns_match_sparse_snapshots() -> Result<(), DimensionError> {
        let pos = ChunkPos { x: -3, z: 7 };
        for dimension in [
            DimensionId::Overworld,
            DimensionId::Nether,
            DimensionId::End,
        ] {
            let mut state = DimensionState::new(dimension, 42, 2)?;
            let pending = state.generate_now(pos, ChunkStatus::Features)?;
            assert!(matches!(&pending.source, TerrainSource::Staged(_)));
            let expected = pending.generated.snapshot();
            state.install_generated_chunk_inner(pending, false)?;
            assert_eq!(state.store().snapshot_chunk(pos), Some(expected));
        }
        Ok(())
    }

    #[test]
    fn staged_columns_recheck_the_live_store_before_transfer() -> Result<(), DimensionError> {
        let at = ChunkPos { x: 0, z: 0 };
        let other = ChunkPos { x: 1, z: 0 };
        let cell = BlockPos { x: 2, y: 72, z: 8 };
        let mut source = terrain_store(DimensionGeometry::OVERWORLD, 1);
        source.load_chunk(at)?;
        source.set_block(cell, BlockState(3))?;
        let mut dest = terrain_store(DimensionGeometry::OVERWORLD, 1);
        assert!(!dest.share_loaded_chunk(&source, other));
        assert!(!dest.adopt_staged_chunk(source.clone(), other));
        assert_eq!(dest.loaded_chunks(), 0);
        dest.load_chunk(other)?;
        assert!(!dest.share_loaded_chunk(&source, at));
        assert!(!dest.adopt_staged_chunk(source.clone(), at));
        assert!(dest.is_loaded(other));
        for mut incompatible in [
            ChunkStore::new(BlockState(0), 1, 0),
            ChunkStore::new(BlockState(1), 1, NORMAL_BLOCK_COUNT),
            terrain_store(DimensionId::Nether.geometry(), 1),
        ] {
            assert!(!incompatible.share_loaded_chunk(&source, at));
            assert!(!incompatible.adopt_staged_chunk(source.clone(), at));
            assert_eq!(incompatible.loaded_chunks(), 0);
        }
        dest.unload_chunk(other);
        assert!(dest.share_loaded_chunk(&source, at));
        assert!(Arc::ptr_eq(&source.chunks[&at], &dest.chunks[&at]));
        assert!(!dest.share_loaded_chunk(&source, at));
        assert!(dest.adopt_staged_chunk(source.clone(), at));
        assert!(Arc::ptr_eq(&source.chunks[&at], &dest.chunks[&at]));
        dest.set_block(cell, BlockState(5))?;
        assert_eq!(source.block(cell)?, BlockState(3));
        assert_eq!(dest.block(cell)?, BlockState(5));
        Ok(())
    }

    #[test]
    fn synchronous_load_reuses_the_waiting_terrain_job() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::Overworld, 0, 1)?;
        let at = ChunkPos { x: 3, z: 5 };
        state.request_chunk(at)?;
        state.request_chunk(ChunkPos { x: 4, z: 5 })?;
        let mut pending = state.generate_now(at, ChunkStatus::Features)?;
        let TerrainSource::Staged(staged) = &pending.source else {
            return Err(DimensionError::TerrainWorker);
        };
        let blocks = Arc::clone(&staged.chunks[&at]);
        assert_eq!(staged.loaded_chunks(), 1);
        assert!(!state.store().is_loaded(at));
        assert!(state.light_data(at).is_none());
        pending.generated.status = ChunkStatus::Full;
        state.install_generated_chunk_inner(pending, true)?;
        assert!(Arc::ptr_eq(&blocks, &state.store().chunks[&at]));
        assert!(state.light_data(at).is_some());
        assert!(state.poll_chunk()?.is_none());
        assert_eq!(state.store().loaded_chunks(), 1);
        Ok(())
    }

    #[test]
    fn dimension_manager_owns_independent_overworld_nether_end_stores() -> Result<(), DimensionError>
    {
        let mut mgr = DimensionManager::new(12345, 32)?;
        assert_eq!(
            mgr.dimension(DimensionId::Overworld).geometry(),
            DimensionGeometry::OVERWORLD
        );
        assert_eq!(
            mgr.dimension(DimensionId::Nether).geometry(),
            DimensionGeometry::NETHER
        );
        assert_eq!(
            mgr.dimension(DimensionId::End).geometry(),
            DimensionGeometry::END
        );

        let origin = ChunkPos { x: 0, z: 0 };
        assert_eq!(
            mgr.ensure_chunk(DimensionId::Overworld, origin)?,
            ChunkStatus::Full
        );
        assert_eq!(
            mgr.ensure_chunk(DimensionId::Nether, origin)?,
            ChunkStatus::Full
        );
        assert_eq!(
            mgr.ensure_chunk(DimensionId::End, origin)?,
            ChunkStatus::Full
        );

        assert_eq!(mgr.store(DimensionId::Overworld).loaded_chunks(), 1);
        assert_eq!(mgr.store(DimensionId::Nether).loaded_chunks(), 1);
        assert_eq!(mgr.store(DimensionId::End).loaded_chunks(), 1);

        let nether_biome =
            mgr.read_view(DimensionId::Nether)
                .biome_at(BlockPos { x: 8, y: 64, z: 8 });
        assert!(nether_biome.is_some());
        let end_biome = mgr
            .read_view(DimensionId::End)
            .biome_at(BlockPos { x: 8, y: 64, z: 8 });
        assert!(end_biome.is_some());
        let _ = (BIOME_NETHER_WASTES, BIOME_END_HIGHLANDS);
        Ok(())
    }

    #[test]
    fn cross_chunk_lighting_and_block_updates_work_across_borders() -> Result<(), DimensionError> {
        let mut mgr = DimensionManager::new(99, 16)?;
        let loaded = mgr.generate_area(DimensionId::Overworld, ChunkPos { x: 0, z: 0 }, 0)?;
        assert_eq!(loaded, 1);
        mgr.ensure_chunk(DimensionId::Overworld, ChunkPos { x: 1, z: 0 })?;

        let stone =
            blocks::default_state_by_name("minecraft:stone").unwrap_or(VanillaBlockState(1));
        let torch =
            blocks::default_state_by_name("minecraft:torch").unwrap_or(VanillaBlockState(1));
        mgr.set_block_with_updates(
            DimensionId::Overworld,
            BlockPos {
                x: 15,
                y: 119,
                z: 8,
            },
            stone,
        )?;
        mgr.set_block_with_updates(
            DimensionId::Overworld,
            BlockPos {
                x: 14,
                y: 119,
                z: 8,
            },
            stone,
        )?;

        let border_pos = BlockPos {
            x: 15,
            y: 120,
            z: 8,
        };
        let outcome = mgr.set_block_with_updates(DimensionId::Overworld, border_pos, torch)?;
        assert!(outcome.relit_chunks.contains(&ChunkPos { x: 0, z: 0 }));
        assert!(outcome.relit_chunks.contains(&ChunkPos { x: 1, z: 0 }));

        let neighbor_view = mgr.read_view(DimensionId::Overworld);
        let neighbor_light = neighbor_view.block_light(BlockPos {
            x: 16,
            y: 120,
            z: 8,
        });
        assert!(
            neighbor_light >= 12,
            "torch at x=15 should propagate block light across border to x=16, got {neighbor_light}"
        );

        // Remove border torch and place interior torch within 15-block reach (x=14 -> lx=14):
        // must also relight neighbor chunk (1,0).
        mgr.set_block_with_updates(DimensionId::Overworld, border_pos, VanillaBlockState::AIR)?;
        let interior_pos = BlockPos {
            x: 14,
            y: 120,
            z: 8,
        };
        let outcome2 = mgr.set_block_with_updates(DimensionId::Overworld, interior_pos, torch)?;
        assert!(outcome2.relit_chunks.contains(&ChunkPos { x: 1, z: 0 }));
        let world_light = mgr.read_view(DimensionId::Overworld).block_light(BlockPos {
            x: 16,
            y: 120,
            z: 8,
        });
        assert!(
            world_light >= 12,
            "torch at x=14 should keep x=16 lit in neighbor chunk, got {world_light}"
        );
        Ok(())
    }

    #[test]
    fn simultaneous_distant_views_keep_footing_until_logout() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::End, 55, 27)?;
        let left = ChunkPos { x: -100, z: -200 };
        let right = ChunkPos { x: 100, z: 200 };
        let mut sample = state
            .generator_mut()
            .generate_chunk_to_status(left, ChunkStatus::Features)?;
        let mut install = |state: &mut DimensionState, p| {
            sample.position = p;
            sample.snapshot.position = p;
            state.install_generated_chunk(sample.clone())
        };
        state.prioritize_visible_chunks(&[left, right], 12);
        let mut footing = Vec::new();
        for c in [left, right] {
            for x in c.x - 1..=c.x + 1 {
                for z in c.z - 1..=c.z + 1 {
                    let p = ChunkPos { x, z };
                    install(&mut state, p)?;
                    footing.push(p);
                }
            }
        }
        for x in 0..80 {
            let remote = ChunkPos { x, z: 0 };
            install(&mut state, remote)?;
            assert!(state.store().is_loaded(remote));
            assert!(footing.iter().all(|p| state.store().is_loaded(*p)));
        }
        assert_eq!(state.store().loaded_chunks(), 27);
        state.prioritize_visible_chunks(&[left], 12);
        for x in 80..110 {
            install(&mut state, ChunkPos { x, z: 0 })?;
        }
        assert!(state.store().is_loaded(left));
        assert!(!state.store().is_loaded(right));
        state.prioritize_visible_chunks(&[], 12);
        for x in 110..140 {
            install(&mut state, ChunkPos { x, z: 0 })?;
        }
        assert!(!state.store().is_loaded(left));
        assert_eq!(state.store().loaded_chunks(), 27);
        Ok(())
    }

    #[test]
    fn moving_views_keep_nearby_chunks_and_prune_external_unloads() -> Result<(), DimensionError> {
        let mut state = DimensionState::new(DimensionId::End, 55, 4)?;
        let at = |x| ChunkPos { x, z: 0 };
        for x in [0, 8, 3, 11] {
            state.ensure_chunk(at(x))?;
        }
        state.prioritize_visible_chunks(&[at(0), at(8)], 2);
        state.ensure_chunk(at(1))?;
        state.ensure_chunk(at(7))?;
        for x in [0, 1, 7, 8] {
            assert!(state.store().is_loaded(at(x)));
            assert!(state.light_data(at(x)).is_some());
        }
        assert_eq!(state.spawning_chunks(&[at(0), at(8)]), 2);
        state.prioritize_visible_chunks(&[at(1)], 2);
        assert_eq!(state.spawning_chunks(&[at(1)]), 1);
        state.ensure_chunk(at(2))?;
        assert!(!state.store().is_loaded(at(8)));
        assert!(state.store_mut().unload_chunk(at(7)));
        state.ensure_chunk(at(3))?;
        assert!(!state.chunk_lru.contains(&at(7)));
        assert!(state.biome_grid(at(7)).is_none());
        assert!(state.light_data(at(7)).is_none());
        assert_eq!(state.store().loaded_chunks(), 4);
        Ok(())
    }

    #[test]
    fn tick_queues_are_capped_and_companion_maps_evict_with_max_chunks()
    -> Result<(), DimensionError> {
        let mut mgr = DimensionManager::new(55, 2)?;
        mgr.ensure_chunk(DimensionId::End, ChunkPos { x: 0, z: 0 })?;
        mgr.ensure_chunk(DimensionId::End, ChunkPos { x: 1, z: 0 })?;
        mgr.ensure_chunk(DimensionId::End, ChunkPos { x: 2, z: 0 })?;

        let end_state = mgr.dimension(DimensionId::End);
        assert_eq!(end_state.store().loaded_chunks(), 2);
        assert_eq!(end_state.biome_grids.len(), 2);
        assert_eq!(end_state.light_chunks.len(), 2);
        assert_eq!(end_state.chunk_status.len(), 2);
        assert!(end_state.biome_grid(ChunkPos { x: 0, z: 0 }).is_none());

        {
            let mut world = mgr.world(DimensionId::End);
            for i in 0..(MAX_PENDING_TICKS + 128) {
                world.schedule_block_tick(
                    BlockPos {
                        x: i as i32,
                        y: 64,
                        z: 0,
                    },
                    1,
                    0,
                );
                world.schedule_fluid_tick(
                    BlockPos {
                        x: i as i32,
                        y: 64,
                        z: 1,
                    },
                    2,
                    0,
                );
            }
        }
        let end_mut = mgr.dimension_mut(DimensionId::End);
        assert_eq!(end_mut.scheduled_block_ticks().len(), MAX_PENDING_TICKS);
        assert_eq!(end_mut.scheduled_fluid_ticks().len(), MAX_PENDING_TICKS);
        assert_eq!(
            end_mut.drain_scheduled_block_ticks().len(),
            MAX_PENDING_TICKS
        );
        assert_eq!(
            end_mut.drain_scheduled_fluid_ticks().len(),
            MAX_PENDING_TICKS
        );
        assert!(end_mut.scheduled_block_ticks().is_empty());
        assert!(end_mut.scheduled_fluid_ticks().is_empty());
        Ok(())
    }

    #[test]
    fn dimension_world_mut_set_block_dispatches_updates_clears_stale_bes_and_checks_dimension_sky()
    -> Result<(), DimensionError> {
        let mut mgr = DimensionManager::new(777, 16)?;
        mgr.ensure_chunk(DimensionId::Overworld, ChunkPos { x: 0, z: 0 })?;
        mgr.ensure_chunk(DimensionId::Nether, ChunkPos { x: 0, z: 0 })?;
        mgr.ensure_chunk(DimensionId::End, ChunkPos { x: 0, z: 0 })?;

        // The End has direct skylight above the island. The Nether has none.
        assert_eq!(
            mgr.read_view(DimensionId::Nether)
                .sky_light(BlockPos { x: 8, y: 200, z: 8 }),
            0
        );
        assert_eq!(
            mgr.read_view(DimensionId::End)
                .sky_light(BlockPos { x: 8, y: 200, z: 8 }),
            15
        );

        let chest = blocks::default_state_by_name("chest").unwrap_or(VanillaBlockState(1));
        let stone = blocks::default_state_by_name("stone").unwrap_or(VanillaBlockState(1));
        let chest_be_type = blocks::block_entity_type_from_name("chest")
            .unwrap_or(ironleaf_model::BlockEntityTypeId(0));
        let p1 = BlockPos { x: 4, y: 120, z: 4 };
        let p2 = BlockPos { x: 5, y: 120, z: 4 };

        {
            let mut world = mgr.world(DimensionId::Overworld);
            world.set_block(p1, chest)?;
            world.set_block_entity(BlockEntityRecord {
                pos: p1,
                be_type: chest_be_type,
                nbt_payload: vec![1, 2, 3],
            })?;
            // Placing second chest dispatches neighbor updates and keeps p1's block entity!
            world.set_block(p2, chest)?;
            assert_eq!(
                blocks::get_property(world.get_block(p1)?, "type"),
                Some("left")
            );
            assert_eq!(
                blocks::get_property(world.get_block(p2)?, "type"),
                Some("right")
            );
            assert!(world.get_block_entity(p1).is_some());

            // Replacing p1 with a different block clears stale block entity and reverts p2 to single.
            world.set_block(p1, stone)?;
            assert!(world.get_block_entity(p1).is_none());
            assert_eq!(
                blocks::get_property(world.get_block(p2)?, "type"),
                Some("single")
            );
        }
        Ok(())
    }

    #[test]
    fn dimension_manager_incremental_light_engine_updates_sky_and_slab_occlusion()
    -> Result<(), DimensionError> {
        let mut mgr = DimensionManager::new(123, 16)?;
        mgr.generate_area(DimensionId::Overworld, ChunkPos { x: 0, z: 0 }, 0)?;
        mgr.ensure_chunk(DimensionId::Overworld, ChunkPos { x: 1, z: 0 })?;

        let stone =
            blocks::default_state_by_name("minecraft:stone").unwrap_or(VanillaBlockState(1));
        let oak_slab =
            blocks::default_state_by_name("minecraft:oak_slab").unwrap_or(VanillaBlockState(1));
        let bottom_slab = blocks::with_property(oak_slab, "type", "bottom")
            .and_then(|s| blocks::with_property(s, "waterlogged", "false"))
            .unwrap_or(oak_slab);
        let top_slab = blocks::with_property(oak_slab, "type", "top")
            .and_then(|s| blocks::with_property(s, "waterlogged", "false"))
            .unwrap_or(oak_slab);

        // Build an enclosed dark stone chamber across x=14..=18, y=200..=204, z=7..=9
        // well above terrain so skylight must be blocked by roof.
        for x in 14..=18 {
            for z in 7..=9 {
                for y in 200..=204 {
                    if y == 200 || y == 204 || x == 14 || x == 18 || z == 7 || z == 9 {
                        mgr.set_block_with_updates(
                            DimensionId::Overworld,
                            BlockPos { x, y, z },
                            stone,
                        )?;
                    }
                }
            }
        }
        assert_eq!(
            mgr.read_view(DimensionId::Overworld).sky_light(BlockPos {
                x: 16,
                y: 202,
                z: 8
            }),
            0
        );

        // Punch roof at (15, 204, 8) -> skylight streams down and crosses border into (16, 202, 8)!
        let hole = BlockPos {
            x: 15,
            y: 204,
            z: 8,
        };
        let open_outcome =
            mgr.set_block_with_updates(DimensionId::Overworld, hole, VanillaBlockState::AIR)?;
        assert!(open_outcome.relit_chunks.contains(&ChunkPos { x: 0, z: 0 }));
        assert!(open_outcome.relit_chunks.contains(&ChunkPos { x: 1, z: 0 }));
        assert_eq!(
            mgr.read_view(DimensionId::Overworld).sky_light(BlockPos {
                x: 15,
                y: 202,
                z: 8
            }),
            15
        );
        assert_eq!(
            mgr.read_view(DimensionId::Overworld).sky_light(BlockPos {
                x: 16,
                y: 202,
                z: 8
            }),
            14
        );

        // Place bottom slab at (15, 204, 8) -> blocks downward sky to (15, 202, 8) (only 0 since surrounded)!
        mgr.set_block_with_updates(DimensionId::Overworld, hole, bottom_slab)?;
        assert_eq!(
            mgr.read_view(DimensionId::Overworld).sky_light(BlockPos {
                x: 15,
                y: 204,
                z: 8
            }),
            15
        );
        assert_eq!(
            mgr.read_view(DimensionId::Overworld).sky_light(BlockPos {
                x: 15,
                y: 202,
                z: 8
            }),
            0
        );
        assert_eq!(
            mgr.read_view(DimensionId::Overworld).sky_light(BlockPos {
                x: 16,
                y: 202,
                z: 8
            }),
            0
        );

        // Test opposing slab joint across chunk border:
        // torch at (14, 202, 8) is blocked by stone at x=14? First clear interior x=15..17 and
        // place torch at (15, 202, 8) -> Wait: place opposing slabs at x=15 (bottom) and x=16 (top)
        // with stone blocking y=201 and y=203 at x=15..16, and torch at (15, 202, 8)? No, torch at (15,202,8)
        // would replace bottom_slab; open x=13..18 with torch at (14, 202, 8), bottom_slab at (15, 202, 8),
        // top_slab at (16, 202, 8), stone above/below at x=15,16!
        mgr.set_block_with_updates(DimensionId::Overworld, hole, stone)?;
        for x in 13..=17 {
            for y in 201..=203 {
                mgr.set_block_with_updates(
                    DimensionId::Overworld,
                    BlockPos { x, y, z: 8 },
                    VanillaBlockState::AIR,
                )?;
            }
        }
        mgr.set_block_with_updates(
            DimensionId::Overworld,
            BlockPos {
                x: 13,
                y: 202,
                z: 8,
            },
            stone,
        )?;
        for y in [201, 203] {
            for x in [15, 16] {
                mgr.set_block_with_updates(DimensionId::Overworld, BlockPos { x, y, z: 8 }, stone)?;
            }
        }
        let torch =
            blocks::default_state_by_name("minecraft:torch").unwrap_or(VanillaBlockState(1));
        mgr.set_block_with_updates(
            DimensionId::Overworld,
            BlockPos {
                x: 15,
                y: 202,
                z: 8,
            },
            bottom_slab,
        )?;
        mgr.set_block_with_updates(
            DimensionId::Overworld,
            BlockPos {
                x: 16,
                y: 202,
                z: 8,
            },
            top_slab,
        )?;
        mgr.set_block_with_updates(
            DimensionId::Overworld,
            BlockPos {
                x: 14,
                y: 202,
                z: 8,
            },
            torch,
        )?;
        let view = mgr.read_view(DimensionId::Overworld);
        assert_eq!(
            view.block_light(BlockPos {
                x: 14,
                y: 202,
                z: 8
            }),
            14
        );
        assert_eq!(
            view.block_light(BlockPos {
                x: 15,
                y: 202,
                z: 8
            }),
            13
        );
        assert_eq!(
            view.block_light(BlockPos {
                x: 16,
                y: 202,
                z: 8
            }),
            0
        );
        assert_eq!(
            view.block_light(BlockPos {
                x: 17,
                y: 202,
                z: 8
            }),
            0
        );
        Ok(())
    }
}
