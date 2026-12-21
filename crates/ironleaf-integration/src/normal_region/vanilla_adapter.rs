//! Integration adapter bridging `VanillaChunkGenerator` and `DimensionManager` to
//! `ChunkEditor::new_vanilla_streaming_with_geometry`, `stage_vanilla_chunk_compressed`,
//! `VanillaProjectionMap::identity()`, `BlockEntityRecord`s, and `3x3` neighbor light updates.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use ironleaf_model::{
    BlockEntityRecord, BlockPos, ChunkPos, DimensionGeometry, DimensionId, VanillaBlockState,
    WorldError,
};
use ironleaf_wire::frame::FrameLimits;
use ironleaf_world::ChunkSnapshot;
use ironleaf_world::chunk_light::{ChunkLightData, vanilla_light_shape_props};
use ironleaf_world::dimensions::{DimensionError, DimensionManager, DimensionState};
use ironleaf_world::vanilla_generator::{GeneratedChunk, GeneratorError, VanillaChunkGenerator};
use ironleaf_world::vanilla_structures::{PlacedLootChestMeta, PlacedSpawnerMeta};

use crate::edit_owner::{ChunkEditor, EditError, affected_light_chunks_for_edit};
use crate::loading_chunk::{
    CandidateChunkError, MAXIMUM_VANILLA_CHUNK_BYTES, render_vanilla_editor_chunk,
    stage_loaded_chunk_compressed, stage_vanilla_chunk_compressed,
};
use crate::section_projection::VanillaProjectionMap;

mod preparation;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum VanillaAdapterError {
    Generator(GeneratorError),
    Dimension(DimensionError),
    Edit(EditError),
    Candidate(CandidateChunkError),
    World(WorldError),
    MissingChunkBiomes(ChunkPos),
}

impl From<GeneratorError> for VanillaAdapterError {
    fn from(v: GeneratorError) -> Self {
        Self::Generator(v)
    }
}

impl From<DimensionError> for VanillaAdapterError {
    fn from(v: DimensionError) -> Self {
        Self::Dimension(v)
    }
}

impl From<EditError> for VanillaAdapterError {
    fn from(v: EditError) -> Self {
        Self::Edit(v)
    }
}

impl From<CandidateChunkError> for VanillaAdapterError {
    fn from(v: CandidateChunkError) -> Self {
        Self::Candidate(v)
    }
}

impl From<WorldError> for VanillaAdapterError {
    fn from(v: WorldError) -> Self {
        Self::World(v)
    }
}

impl std::fmt::Display for VanillaAdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for VanillaAdapterError {}

// ---------------------------------------------------------------------------
// Default Frame Limits Helper
// ---------------------------------------------------------------------------

#[inline]
pub const fn default_vanilla_frame_limits() -> FrameLimits {
    FrameLimits {
        maximum_body_bytes: MAXIMUM_VANILLA_CHUNK_BYTES,
        maximum_length_prefix_bytes: 5,
    }
}

// ---------------------------------------------------------------------------
// Streaming Window Adapter
// ---------------------------------------------------------------------------

// Bound retained wire data per dimension to 64 MiB. Oversized frames can
// still be sent, but should not displace the whole view or exhaust memory.
const MAX_CACHED_BYTES: usize = 64 * 1024 * 1024;
const MAX_CACHED_FRAME_BYTES: usize = 64 * 1024;

struct CachedFrame {
    bytes: Arc<[u8]>,
    light: Weak<ChunkLightData>,
    source: preparation::Source,
    prepared: bool,
    limits: FrameLimits,
}

type FrameKey = (ChunkPos, usize, usize);

// Keep at most one frame per key and at most one resident view budget of
// insertions. Invalidation removes the bytes immediately. Each FIFO ticket
// identifies its insertion, so an old ticket cannot evict a newer edit.
// Even on wrap, at most 4096 consecutive serials can coexist.
struct FrameCache {
    entries: BTreeMap<FrameKey, (u64, CachedFrame)>,
    order: std::collections::VecDeque<(FrameKey, u64)>,
    serial: u64,
    bytes: usize,
    limit: usize,
}

impl FrameCache {
    fn new() -> Self {
        let capacity = ironleaf_world::dimensions::TerrainCapacity::detect();
        Self {
            entries: BTreeMap::new(),
            order: std::collections::VecDeque::new(),
            serial: 0,
            bytes: 0,
            limit: capacity.chunks_per_dimension.clamp(1024, 4096),
        }
    }

    fn get(&self, key: &FrameKey) -> Option<&CachedFrame> {
        self.entries.get(key).map(|(_, frame)| frame)
    }

    fn remove(&mut self, key: &FrameKey) {
        if let Some((_, frame)) = self.entries.remove(key) {
            self.bytes -= frame.bytes.len();
        }
    }

    fn insert(&mut self, key: FrameKey, frame: CachedFrame) {
        self.remove(&key);
        let size = frame.bytes.len();
        if size > MAX_CACHED_FRAME_BYTES {
            return;
        }
        while self.order.len() >= self.limit || self.bytes + size > MAX_CACHED_BYTES {
            let Some((old, serial)) = self.order.pop_front() else {
                return;
            };
            if self.entries.get(&old).is_some_and(|e| e.0 == serial) {
                self.remove(&old);
            }
        }
        self.bytes += size;
        self.serial = self.serial.wrapping_add(1);
        self.order.push_back((key, self.serial));
        self.entries.insert(key, (self.serial, frame));
    }

    fn retain(&mut self, keep: impl Fn(ChunkPos) -> bool) {
        self.entries.retain(|(cp, _, _), (_, frame)| {
            if keep(*cp) {
                return true;
            }
            self.bytes -= frame.bytes.len();
            false
        });
    }

    fn invalidate(&mut self, chunk: ChunkPos) {
        // A newly installed chunk usually has no cached packet. Search
        // just its contiguous key range instead of walking the entire view.
        let range = (chunk, 0, 0)..=(chunk, usize::MAX, usize::MAX);
        while let Some((&key, _)) = self.entries.range(range.clone()).next() {
            self.remove(&key);
        }
    }
}

pub struct VanillaStreamingAdapter {
    generator: VanillaChunkGenerator,
    editor: ChunkEditor,
    projection: VanillaProjectionMap,
    biome_sections: BTreeMap<ChunkPos, Vec<[i32; 64]>>,
    loot_chests: BTreeMap<BlockPos, PlacedLootChestMeta>,
    spawners: BTreeMap<BlockPos, PlacedSpawnerMeta>,
    outer_frame_cache: FrameCache,
    preparation: preparation::Frames,
    center: ChunkPos,
    radius: i32,
}

impl VanillaStreamingAdapter {
    /// Generates a `(2 * radius + 1) x (2 * radius + 1)` window around `center`
    /// using `VanillaChunkGenerator` and mounts it into `ChunkEditor::new_vanilla_streaming_with_geometry`.
    pub fn new(
        dimension: DimensionId,
        seed: i64,
        center: ChunkPos,
        radius: i32,
    ) -> Result<Self, VanillaAdapterError> {
        let mut generator = VanillaChunkGenerator::new(dimension, seed)?;
        Self::from_generator(&mut generator, center, radius).map(|mut adapter| {
            adapter.generator = generator;
            adapter
        })
    }

    fn from_generator(
        generator: &mut VanillaChunkGenerator,
        center: ChunkPos,
        radius: i32,
    ) -> Result<Self, VanillaAdapterError> {
        if radius < 0 {
            return Err(VanillaAdapterError::Edit(EditError::InvalidRegion));
        }
        let side = (radius * 2 + 1) as usize;
        let mut snapshots = Vec::with_capacity(side * side);
        let mut biome_sections = BTreeMap::new();
        let mut block_entities = Vec::new();
        let mut loot_chests = BTreeMap::new();
        let mut spawners = BTreeMap::new();

        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let pos = ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                };
                let generated = generator.generate_chunk(pos)?;
                collect_generated_chunk_data(
                    generated,
                    &mut snapshots,
                    &mut biome_sections,
                    &mut block_entities,
                    &mut loot_chests,
                    &mut spawners,
                );
            }
        }

        let geometry = generator.geometry();
        let mut editor =
            ChunkEditor::new_vanilla_streaming_with_geometry(geometry, center, radius, snapshots)?;
        for rec in block_entities {
            editor.set_block_entity(rec)?;
        }

        Ok(Self {
            generator: VanillaChunkGenerator::new(generator.dimension(), generator.seed())?,
            editor,
            projection: VanillaProjectionMap::identity(),
            biome_sections,
            loot_chests,
            spawners,
            outer_frame_cache: FrameCache::new(),
            preparation: preparation::Frames::default(),
            center,
            radius,
        })
    }

    /// Generate the initial window in the dimension manager, share its
    /// packed sections with the editor and copy biome and entity metadata.
    pub fn from_dimension_manager(
        mgr: &mut DimensionManager,
        dimension: DimensionId,
        center: ChunkPos,
        radius: i32,
    ) -> Result<Self, VanillaAdapterError> {
        let (_, capacity) = crate::edit_owner::streaming_window_bounds(center, radius)?;
        if capacity > mgr.store(dimension).chunk_capacity() {
            return Err(WorldError::Unavailable.into());
        }
        mgr.generate_area(dimension, center, radius)?;
        let dim_state = mgr.dimension(dimension);
        if dim_state.geometry() != dim_state.store().geometry() {
            return Err(EditError::InvalidRegion.into());
        }
        let mut editor =
            ChunkEditor::from_loaded_vanilla_window(dim_state.store(), center, radius)?;
        let mut biome_sections = BTreeMap::new();
        let mut block_entities = Vec::new();
        let mut loot_chests = BTreeMap::new();
        let mut spawners = BTreeMap::new();

        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let pos = ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                };
                let grid = dim_state
                    .biome_grid(pos)
                    .ok_or(VanillaAdapterError::MissingChunkBiomes(pos))?;
                biome_sections.insert(pos, grid.sections.clone());
                for rec in dim_state.chunk_block_entities(pos) {
                    block_entities.push(rec.clone());
                    if let Some(meta) = dim_state.loot_chest_meta(rec.pos) {
                        loot_chests.insert(rec.pos, meta.clone());
                    }
                    if let Some(meta) = dim_state.spawner_meta(rec.pos) {
                        spawners.insert(rec.pos, meta.clone());
                    }
                }
            }
        }

        for rec in block_entities {
            editor.set_block_entity(rec)?;
        }

        let generator = dim_state.generator().without_cache();
        Ok(Self {
            generator,
            editor,
            projection: VanillaProjectionMap::identity(),
            biome_sections,
            loot_chests,
            spawners,
            outer_frame_cache: FrameCache::new(),
            preparation: preparation::Frames::default(),
            center,
            radius,
        })
    }

    #[inline]
    pub const fn dimension(&self) -> DimensionId {
        self.generator.dimension()
    }

    #[inline]
    pub fn geometry(&self) -> DimensionGeometry {
        self.editor.geometry()
    }

    #[inline]
    pub const fn center(&self) -> ChunkPos {
        self.center
    }

    #[inline]
    pub const fn radius(&self) -> i32 {
        self.radius
    }

    #[inline]
    pub const fn projection(&self) -> &VanillaProjectionMap {
        &self.projection
    }

    #[inline]
    pub fn editor(&self) -> &ChunkEditor {
        &self.editor
    }

    #[inline]
    pub fn editor_mut(&mut self) -> &mut ChunkEditor {
        &mut self.editor
    }

    #[inline]
    pub fn generator(&self) -> &VanillaChunkGenerator {
        &self.generator
    }

    #[inline]
    pub fn biome_sections(&self, chunk: ChunkPos) -> Option<&[[i32; 64]]> {
        self.biome_sections.get(&chunk).map(Vec::as_slice)
    }

    #[inline]
    pub fn loot_chest_meta(&self, pos: BlockPos) -> Option<&PlacedLootChestMeta> {
        self.loot_chests.get(&pos)
    }

    #[inline]
    pub fn spawner_meta(&self, pos: BlockPos) -> Option<&PlacedSpawnerMeta> {
        self.spawners.get(&pos)
    }

    /// Renders raw MC 26.3 `0x2e` chunk payload (with 3x3 cross-chunk light & block entities).
    pub fn render_chunk(
        &self,
        position: ChunkPos,
        maximum_output_bytes: usize,
    ) -> Result<Arc<[u8]>, VanillaAdapterError> {
        let biomes = self
            .biome_sections
            .get(&position)
            .ok_or(VanillaAdapterError::MissingChunkBiomes(position))?;
        Ok(render_vanilla_editor_chunk(
            &self.editor,
            position,
            biomes,
            maximum_output_bytes,
        )?)
    }

    /// Stages and compresses a chunk packet ready for MC 26.3 wire transmission.
    pub fn stage_chunk_compressed(
        &self,
        position: ChunkPos,
        maximum_output_bytes: usize,
        threshold: usize,
        frame_limits: FrameLimits,
    ) -> Result<Arc<[u8]>, VanillaAdapterError> {
        let biomes = self
            .biome_sections
            .get(&position)
            .ok_or(VanillaAdapterError::MissingChunkBiomes(position))?;
        Ok(stage_vanilla_chunk_compressed(
            &self.editor,
            position,
            biomes,
            maximum_output_bytes,
            threshold,
            frame_limits,
        )?)
    }

    /// Stages and compresses a chunk packet ready for MC 26.3 wire transmission,
    /// using the same live sections and neighbor-aware light on both sides
    /// of the editor boundary. The editor has its own standalone API.
    pub fn stage_dimension_chunk_compressed(
        &mut self,
        dim_state: &DimensionState,
        runtime_block_entities: &BTreeMap<BlockPos, BlockEntityRecord>,
        position: ChunkPos,
        maximum_output_bytes: usize,
        threshold: usize,
        frame_limits: FrameLimits,
    ) -> Result<Arc<[u8]>, VanillaAdapterError> {
        self.collect_prepared();
        let cache_key = (position, threshold, maximum_output_bytes);
        let light = dim_state
            .light_snapshot(position)
            .ok_or(WorldError::Unavailable)?;
        // Installing a neighbor may propagate light here without a direct
        // block edit. Reuse frames only for the same immutable light data.
        let version = Arc::downgrade(&light);
        if let Some(cached) = self.outer_frame_cache.get(&cache_key)
            && cached.light.ptr_eq(&version)
            && cached
                .source
                .matches(dim_state, runtime_block_entities, position)
            && cached.limits.maximum_body_bytes == frame_limits.maximum_body_bytes
            && cached.limits.maximum_length_prefix_bytes == frame_limits.maximum_length_prefix_bytes
        {
            if cached.prepared {
                self.preparation.hits = self.preparation.hits.saturating_add(1);
            }
            return Ok(Arc::clone(&cached.bytes));
        }
        let biomes = dim_state
            .biome_snapshot(position)
            .ok_or(VanillaAdapterError::MissingChunkBiomes(position))?;
        let mut merged_be_map: BTreeMap<BlockPos, BlockEntityRecord> = BTreeMap::new();
        for rec in dim_state.chunk_block_entities(position) {
            merged_be_map.insert(rec.pos, rec.clone());
        }
        for (&bpos, rec) in preparation::records_in_chunk(runtime_block_entities, position) {
            merged_be_map.insert(bpos, rec.clone());
        }
        let merged_bes: Vec<BlockEntityRecord> = merged_be_map.into_values().collect();

        let framed = stage_loaded_chunk_compressed(
            dim_state.store(),
            position,
            dim_state.geometry(),
            &light,
            &biomes.sections,
            &merged_bes,
            maximum_output_bytes,
            threshold,
            frame_limits,
        )?;
        let arc: Arc<[u8]> = Arc::from(framed);
        // A block edit need not change the light. Pin the same identities
        // on synchronous and worker-generated frames. Independently mutable
        // block-entity payloads have no equivalent version and bypass reuse.
        if arc.len() <= MAX_CACHED_FRAME_BYTES
            && merged_bes.is_empty()
            && let Some(column) = dim_state.store().chunk_version(position)
        {
            self.outer_frame_cache.insert(
                cache_key,
                CachedFrame {
                    bytes: Arc::clone(&arc),
                    light: version,
                    source: preparation::Source {
                        column,
                        biomes: Arc::downgrade(&biomes),
                    },
                    prepared: false,
                    limits: frame_limits,
                },
            );
        } else {
            self.outer_frame_cache.remove(&cache_key);
        }
        Ok(arc)
    }

    pub fn invalidate_outer_chunk_cache(&mut self, chunk: ChunkPos) {
        self.outer_frame_cache.invalidate(chunk);
    }

    /// Atomically shifts the `(2 * radius + 1) x (2 * radius + 1)` streaming window to `new_center`,
    /// generating entering chunks, unloading leaving chunks, and keeping biome & block entity metadata synchronized.
    pub fn shift_window(
        &mut self,
        new_center: ChunkPos,
    ) -> Result<(u64, u64), VanillaAdapterError> {
        if new_center == self.center {
            return Ok((0, 0));
        }
        let radius_u32 = self.radius as u32;
        let in_new = |pos: ChunkPos| {
            new_center.x.abs_diff(pos.x) <= radius_u32 && new_center.z.abs_diff(pos.z) <= radius_u32
        };

        let mut leaving = Vec::new();
        for dz in -self.radius..=self.radius {
            for dx in -self.radius..=self.radius {
                let pos = ChunkPos {
                    x: self.center.x + dx,
                    z: self.center.z + dz,
                };
                if !in_new(pos) {
                    leaving.push(pos);
                }
            }
        }

        let mut entering_snapshots = Vec::with_capacity(leaving.len());
        let mut new_biomes = BTreeMap::new();
        let mut new_block_entities = Vec::new();
        let mut new_loot = BTreeMap::new();
        let mut new_spawners = BTreeMap::new();

        for dz in -self.radius..=self.radius {
            for dx in -self.radius..=self.radius {
                let pos = ChunkPos {
                    x: new_center.x + dx,
                    z: new_center.z + dz,
                };
                if !self.editor.contains_chunk(pos) {
                    let generated = self.generator.generate_chunk(pos)?;
                    collect_generated_chunk_data(
                        generated,
                        &mut entering_snapshots,
                        &mut new_biomes,
                        &mut new_block_entities,
                        &mut new_loot,
                        &mut new_spawners,
                    );
                }
            }
        }

        let counts =
            self.editor
                .shift_streaming_window(new_center, &leaving, entering_snapshots)?;

        for pos in &leaving {
            self.biome_sections.remove(pos);
            self.loot_chests
                .retain(|p, _| (p.x >> 4) != pos.x || (p.z >> 4) != pos.z);
            self.spawners
                .retain(|p, _| (p.x >> 4) != pos.x || (p.z >> 4) != pos.z);
        }
        self.biome_sections.extend(new_biomes);
        self.loot_chests.extend(new_loot);
        self.spawners.extend(new_spawners);
        for rec in new_block_entities {
            self.editor.set_block_entity(rec)?;
        }
        self.outer_frame_cache
            .retain(|cp| !self.editor.contains_chunk(cp));
        self.center = new_center;
        Ok(counts)
    }

    /// Merges streaming block deltas onto existing `persisted_deltas` (sorted, deduplicated,
    /// non-zero generation) and returns resident chunks whose 3x3 lighting is affected.
    pub fn apply_streaming_deltas(
        &mut self,
        deltas: &[(BlockPos, VanillaBlockState)],
        generation: u64,
    ) -> Result<Vec<ChunkPos>, VanillaAdapterError> {
        self.editor
            .merge_vanilla_streaming_deltas(deltas, generation.max(1))?;
        let mut affected = Vec::new();
        for &(pos, _) in deltas {
            for chunk in affected_light_chunks_for_edit(pos) {
                self.invalidate_outer_chunk_cache(chunk);
                if self.editor.contains_chunk(chunk) && !affected.contains(&chunk) {
                    affected.push(chunk);
                }
            }
        }
        Ok(affected)
    }

    /// Computes `3x3` shape-aware neighbor-aware chunk lighting via `ChunkEditor`.
    pub fn chunk_light_with_neighbors(&self, chunk: ChunkPos) -> Option<Arc<ChunkLightData>> {
        self.editor
            .chunk_light_with_neighbors_with_shapes(chunk, vanilla_light_shape_props)
    }

    pub fn affected_resident_light_chunks(&self, pos: BlockPos) -> Vec<ChunkPos> {
        self.editor.affected_resident_light_chunks(pos)
    }
}

fn collect_generated_chunk_data(
    generated: GeneratedChunk,
    snapshots: &mut Vec<ChunkSnapshot>,
    biome_sections: &mut BTreeMap<ChunkPos, Vec<[i32; 64]>>,
    block_entities: &mut Vec<BlockEntityRecord>,
    loot_chests: &mut BTreeMap<BlockPos, PlacedLootChestMeta>,
    spawners: &mut BTreeMap<BlockPos, PlacedSpawnerMeta>,
) {
    let pos = generated.position;
    snapshots.push(generated.snapshot);
    biome_sections.insert(pos, generated.biome_sections);
    block_entities.extend(generated.block_entities);
    for chest in generated.loot_chests {
        let bpos = BlockPos {
            x: chest.pos[0],
            y: chest.pos[1],
            z: chest.pos[2],
        };
        loot_chests.insert(bpos, chest);
    }
    for spawner in generated.spawners {
        let bpos = BlockPos {
            x: spawner.pos[0],
            y: spawner.pos[1],
            z: spawner.pos[2],
        };
        spawners.insert(bpos, spawner);
    }
}

// ---------------------------------------------------------------------------
// Standalone Staging Helper
// ---------------------------------------------------------------------------

pub fn stage_generated_chunk_compressed(
    editor: &ChunkEditor,
    position: ChunkPos,
    biome_sections: &[[i32; 64]],
    maximum_output_bytes: usize,
    threshold: usize,
    frame_limits: FrameLimits,
) -> Result<Arc<[u8]>, CandidateChunkError> {
    stage_vanilla_chunk_compressed(
        editor,
        position,
        biome_sections,
        maximum_output_bytes,
        threshold,
        frame_limits,
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use ironleaf_model::blocks;
    use ironleaf_wire::frame::decode_compressed;

    use super::*;

    #[test]
    fn streams_overworld_nether_end_chunks_and_identity_projection()
    -> Result<(), VanillaAdapterError> {
        let limits = default_vanilla_frame_limits();
        for dim in [
            DimensionId::Overworld,
            DimensionId::Nether,
            DimensionId::End,
        ] {
            let center = ChunkPos { x: 0, z: 0 };
            let adapter = VanillaStreamingAdapter::new(dim, 2026, center, 1)?;
            assert!(adapter.projection().is_identity());
            assert_eq!(adapter.geometry(), dim.geometry());

            let framed =
                adapter.stage_chunk_compressed(center, MAXIMUM_VANILLA_CHUNK_BYTES, 256, limits)?;
            let decoded = decode_compressed(&framed, 256, limits)
                .map_err(CandidateChunkError::Wire)?
                .ok_or(VanillaAdapterError::MissingChunkBiomes(center))?;
            assert_eq!(decoded.id, 0x2e);
            assert!(!decoded.payload.is_empty());

            let light = adapter.chunk_light_with_neighbors(center);
            assert!(light.is_some());
        }
        Ok(())
    }

    #[test]
    fn from_dimension_manager_bridges_shift_and_neighbor_light_updates()
    -> Result<(), VanillaAdapterError> {
        let mut mgr = DimensionManager::new(777, 32)?;
        let center = ChunkPos { x: 0, z: 0 };
        let mut adapter = VanillaStreamingAdapter::from_dimension_manager(
            &mut mgr,
            DimensionId::Overworld,
            center,
            1,
        )?;

        let torch =
            blocks::default_state_by_name("minecraft:torch").unwrap_or(VanillaBlockState(1));
        let border_pos = BlockPos {
            x: 15,
            y: 120,
            z: 8,
        };
        let affected = adapter.apply_streaming_deltas(&[(border_pos, torch)], 1)?;
        assert!(affected.contains(&ChunkPos { x: 0, z: 0 }));
        assert!(affected.contains(&ChunkPos { x: 1, z: 0 }));

        let neighbor_light = adapter
            .chunk_light_with_neighbors(ChunkPos { x: 1, z: 0 })
            .ok_or(VanillaAdapterError::MissingChunkBiomes(ChunkPos {
                x: 1,
                z: 0,
            }))?;
        let blk_light = neighbor_light.block_light(0, 120, 8);
        assert!(
            blk_light >= 12,
            "border torch should light neighbor chunk cell (0,120,8), got {blk_light}"
        );

        let (_removed, _added) = adapter.shift_window(ChunkPos { x: 1, z: 0 })?;
        assert!(adapter.editor().contains_chunk(ChunkPos { x: 2, z: 0 }));
        assert!(!adapter.editor().contains_chunk(ChunkPos { x: -1, z: 0 }));
        Ok(())
    }

    #[test]
    fn chunk_light_with_neighbors_uses_voxel_shape_six_face_occlusion()
    -> Result<(), VanillaAdapterError> {
        let mut mgr = DimensionManager::new(777, 32)?;
        let center = ChunkPos { x: 0, z: 0 };
        let mut adapter = VanillaStreamingAdapter::from_dimension_manager(
            &mut mgr,
            DimensionId::Overworld,
            center,
            1,
        )?;

        let air = VanillaBlockState::AIR;
        let stone =
            blocks::default_state_by_name("minecraft:stone").unwrap_or(VanillaBlockState(1));
        let torch =
            blocks::default_state_by_name("minecraft:torch").unwrap_or(VanillaBlockState(1));
        let slab_base =
            blocks::default_state_by_name("minecraft:oak_slab").unwrap_or(VanillaBlockState(1));
        let slab_bottom = blocks::with_property(slab_base, "type", "bottom").unwrap_or(slab_base);
        let slab_top = blocks::with_property(slab_base, "type", "top").unwrap_or(slab_base);

        // Sealed stone chamber at y=200..=204, x=4..=11, z=6..=10 with a divider at x=7..=8.
        let mut deltas = Vec::new();
        for x in 4..=11 {
            for y in 200..=204 {
                for z in 6..=10 {
                    let wall = x == 4
                        || x == 11
                        || y == 200
                        || y == 204
                        || z == 6
                        || z == 10
                        || x == 7
                        || x == 8;
                    deltas.push((BlockPos { x, y, z }, if wall { stone } else { air }));
                }
            }
        }
        // Only the horizontal aperture at y=202, z=8 connects the torch side (x<=6) to x>=9.
        // Opposing bottom_slab(x=7) -> top_slab(x=8) covers the full 16px joint vertically -> 0 light leaks.
        deltas.push((BlockPos { x: 5, y: 202, z: 8 }, torch));
        deltas.push((BlockPos { x: 7, y: 202, z: 8 }, slab_bottom));
        deltas.push((BlockPos { x: 8, y: 202, z: 8 }, slab_top));
        adapter.apply_streaming_deltas(&deltas, 1)?;

        let occluded = adapter
            .chunk_light_with_neighbors(center)
            .ok_or(VanillaAdapterError::MissingChunkBiomes(center))?;
        let occluded_east = occluded.block_light(9, 202, 8);
        assert_eq!(
            occluded_east, 0,
            "opposing bottom+top slab joint must completely occlude horizontal block light"
        );

        // Switching x=8 to bottom_slab opens the upper half across the joint -> block light propagates through.
        adapter.apply_streaming_deltas(&[(BlockPos { x: 8, y: 202, z: 8 }, slab_bottom)], 2)?;
        let open_light = adapter
            .chunk_light_with_neighbors(center)
            .ok_or(VanillaAdapterError::MissingChunkBiomes(center))?;
        let open_east = open_light.block_light(9, 202, 8);
        assert!(
            open_east >= 8,
            "aligned bottom+bottom slabs must let horizontal block light through, got {open_east}"
        );
        Ok(())
    }
}
