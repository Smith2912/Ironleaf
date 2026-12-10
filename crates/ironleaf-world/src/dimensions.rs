//! Multi-dimension world manager (`Overworld`, `Nether`, `End`) owning independent
//! `ChunkStore`s, `VanillaChunkGenerator`s, biome section grids, chunk status tracking,
//! `3x3` cross-chunk lighting, `block_updates` wiring, and `WorldAccess`/`BiomeLookup`/`LightLookup`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, VecDeque};

use ironleaf_model::{
    BiomeId, BiomeLookup, BlockEntityRecord, BlockPos, BlockState, ChunkPos, DimensionGeometry,
    DimensionId, LightLookup, VanillaBlockState, WorldAccess, WorldError, blocks,
};

use crate::block_updates::{UpdateSummary, propagate_neighbor_updates_in_store};
use crate::chunk_light::ChunkLightData;
use crate::normal_block_interpolation::NORMAL_BLOCK_COUNT;
use crate::vanilla_biomes::BIOME_PLAINS;
use crate::vanilla_generator::{
    ChunkStatus, GeneratedChunk, GeneratorError, VanillaChunkGenerator, find_dry_spawn_column,
    vanilla_light_props,
};
use crate::vanilla_router::quart_from_block;
use crate::vanilla_structures::{PlacedLootChestMeta, PlacedSpawnerMeta};
use crate::{BlockWorld, ChunkStore, SnapshotError};

pub const MAX_PENDING_TICKS: usize = 65_536;

// ---------------------------------------------------------------------------
// Errors & Outcomes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DimensionError {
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

pub struct DimensionState {
    dimension: DimensionId,
    geometry: DimensionGeometry,
    max_chunks: usize,
    store: ChunkStore,
    generator: VanillaChunkGenerator,
    chunk_lru: VecDeque<ChunkPos>,
    chunk_status: BTreeMap<ChunkPos, ChunkStatus>,
    biome_grids: BTreeMap<ChunkPos, VanillaBiomeGrid>,
    light_chunks: BTreeMap<ChunkPos, ChunkLightData>,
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
        let store = ChunkStore::new_with_geometry(
            geometry,
            BlockState(0),
            capped_chunks,
            NORMAL_BLOCK_COUNT,
        );
        let generator = VanillaChunkGenerator::new(dimension, seed)?;
        let spawn_pos = match dimension {
            DimensionId::Overworld => find_dry_spawn_column(seed),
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
            generator,
            chunk_lru: VecDeque::new(),
            chunk_status: BTreeMap::new(),
            biome_grids: BTreeMap::new(),
            light_chunks: BTreeMap::new(),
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
        &mut self.store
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
        self.biome_grids.get(&chunk)
    }

    #[inline]
    pub fn light_data(&self, chunk: ChunkPos) -> Option<&ChunkLightData> {
        self.light_chunks.get(&chunk)
    }

    #[inline]
    pub fn block_entity(&self, pos: BlockPos) -> Option<&BlockEntityRecord> {
        self.block_entities.get(&pos)
    }

    pub fn chunk_block_entities(&self, chunk: ChunkPos) -> Vec<&BlockEntityRecord> {
        self.block_entities
            .iter()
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
        let store = &self.store;
        self.chunk_status.retain(|cp, _| store.is_loaded(*cp));
        self.biome_grids.retain(|cp, _| store.is_loaded(*cp));
        self.light_chunks.retain(|cp, _| store.is_loaded(*cp));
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

    pub fn ensure_chunk_to_status(
        &mut self,
        chunk: ChunkPos,
        target: ChunkStatus,
    ) -> Result<ChunkStatus, DimensionError> {
        let current = self.chunk_status(chunk);
        if self.store.is_loaded(chunk) && current >= target {
            return Ok(current);
        }
        // Generate up to `Features` when `target >= Light` so we skip the redundant isolated
        // single-chunk light pass and compute 3x3 cross-chunk light once on installation.
        let gen_target = if target >= ChunkStatus::Light {
            ChunkStatus::Features
        } else {
            target
        };
        let mut generated = self.generator.generate_chunk_to_status(chunk, gen_target)?;
        generated.status = target;
        self.install_generated_chunk(generated)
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
        let mut generated = self.generator.generate_chunk_to_status(chunk, gen_target)?;
        generated.status = target;
        let status = self.install_generated_chunk_inner(generated, false)?;
        Ok((status, true))
    }

    pub fn ensure_chunk(&mut self, chunk: ChunkPos) -> Result<ChunkStatus, DimensionError> {
        self.ensure_chunk_to_status(chunk, ChunkStatus::Full)
    }

    pub fn install_generated_chunk(
        &mut self,
        generated: GeneratedChunk,
    ) -> Result<ChunkStatus, DimensionError> {
        self.install_generated_chunk_inner(generated, true)
    }

    fn install_generated_chunk_inner(
        &mut self,
        generated: GeneratedChunk,
        relight_now: bool,
    ) -> Result<ChunkStatus, DimensionError> {
        let pos = generated.position;
        let status = generated.status;

        // Evict stale companion maps if store was unloaded directly, then evict LRU chunk if full.
        self.prune_unloaded_companion_maps();
        if !self.store.is_loaded(pos) {
            while self.store.loaded_chunks() >= self.max_chunks {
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

        self.store.restore_chunk(&generated.snapshot)?;
        self.chunk_lru.retain(|&c| c != pos);
        self.chunk_lru.push_back(pos);
        self.chunk_status.insert(pos, status);
        self.biome_grids.insert(
            pos,
            VanillaBiomeGrid::from_sections(generated.geometry, generated.biome_sections),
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
            let has_loaded_neighbor = (-1_i32..=1).any(|dz| {
                (-1_i32..=1).any(|dx| {
                    (dx != 0 || dz != 0)
                        && self.store.is_loaded(ChunkPos {
                            x: pos.x + dx,
                            z: pos.z + dz,
                        })
                })
            });
            if !has_loaded_neighbor
                && let Some(light) = generated.light
                && (self.dimension.has_skylight() || light.sky_y_mask() == 0)
            {
                self.light_chunks.insert(pos, light);
            } else {
                // Recompute 3x3 cross-chunk lighting for the new chunk and any loaded neighbors
                // so sky/block light propagates across shared borders.
                for dz in -1_i32..=1 {
                    for dx in -1_i32..=1 {
                        let npos = ChunkPos {
                            x: pos.x + dx,
                            z: pos.z + dz,
                        };
                        if self.store.is_loaded(npos) {
                            let _ = self.recompute_light_with_neighbors(npos);
                        }
                    }
                }
            }
        }
        Ok(status)
    }

    pub fn recompute_light_with_neighbors(&mut self, chunk: ChunkPos) -> Option<&ChunkLightData> {
        let light = ChunkLightData::compute_with_neighbors_for_sky(
            &self.store,
            chunk,
            self.dimension.has_skylight(),
            vanilla_light_props,
        )?;
        self.light_chunks.insert(chunk, light);
        self.light_chunks.get(&chunk)
    }

    pub fn unload_chunk(&mut self, chunk: ChunkPos) -> bool {
        let existed = self.store.unload_chunk(chunk);
        self.chunk_lru.retain(|&c| c != chunk);
        self.chunk_status.remove(&chunk);
        self.biome_grids.remove(&chunk);
        self.light_chunks.remove(&chunk);
        self.clear_chunk_metadata(chunk);
        self.prune_unloaded_companion_maps();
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
        Ok(prev)
    }

    fn collect_dirty_light_chunks_for_pos(p: BlockPos, dirty_chunks: &mut Vec<ChunkPos>) {
        let cp = ChunkPos {
            x: p.x >> 4,
            z: p.z >> 4,
        };
        let lx = p.x.rem_euclid(16);
        let lz = p.z.rem_euclid(16);
        for dz in -1_i32..=1 {
            let dist_z = match dz {
                -1 => lz + 1,
                0 => 0,
                _ => 16 - lz,
            };
            for dx in -1_i32..=1 {
                let dist_x = match dx {
                    -1 => lx + 1,
                    0 => 0,
                    _ => 16 - lx,
                };
                if dist_x + dist_z <= 15 {
                    let cand = ChunkPos {
                        x: cp.x + dx,
                        z: cp.z + dz,
                    };
                    if !dirty_chunks.contains(&cand) {
                        dirty_chunks.push(cand);
                    }
                }
            }
        }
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
        }
        for &fpos in &updates.falling_triggers {
            let _ = self.enqueue_block_tick(fpos, 2, 0);
        }
        for &fpos in &updates.fluid_ticks {
            let _ = self.enqueue_fluid_update([fpos.x, fpos.y, fpos.z]);
        }

        // Refresh 3x3 cross-chunk light for all chunks within 15-block light reach.
        let mut dirty_chunks = Vec::<ChunkPos>::new();
        Self::collect_dirty_light_chunks_for_pos(pos, &mut dirty_chunks);
        for (mpos, _, _) in &updates.mutated {
            Self::collect_dirty_light_chunks_for_pos(*mpos, &mut dirty_chunks);
        }

        let mut relit_chunks = Vec::new();
        for cp in dirty_chunks {
            if self.store.is_loaded(cp) && self.recompute_light_with_neighbors(cp).is_some() {
                relit_chunks.push(cp);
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

        let mut to_relight = Vec::new();
        for pos in newly_generated {
            for dz in -1_i32..=1 {
                for dx in -1_i32..=1 {
                    let npos = ChunkPos {
                        x: pos.x + dx,
                        z: pos.z + dz,
                    };
                    if state.store.is_loaded(npos) && !to_relight.contains(&npos) {
                        to_relight.push(npos);
                    }
                }
            }
        }
        for cp in to_relight {
            let _ = state.recompute_light_with_neighbors(cp);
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
    fn dimension_world_mut_set_block_dispatches_updates_clears_stale_bes_and_enforces_zero_sky()
    -> Result<(), DimensionError> {
        let mut mgr = DimensionManager::new(777, 16)?;
        mgr.ensure_chunk(DimensionId::Overworld, ChunkPos { x: 0, z: 0 })?;
        mgr.ensure_chunk(DimensionId::Nether, ChunkPos { x: 0, z: 0 })?;
        mgr.ensure_chunk(DimensionId::End, ChunkPos { x: 0, z: 0 })?;

        // Nether & End must never receive sky_light = 15.
        assert_eq!(
            mgr.read_view(DimensionId::Nether)
                .sky_light(BlockPos { x: 8, y: 200, z: 8 }),
            0
        );
        assert_eq!(
            mgr.read_view(DimensionId::End)
                .sky_light(BlockPos { x: 8, y: 200, z: 8 }),
            0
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
}
