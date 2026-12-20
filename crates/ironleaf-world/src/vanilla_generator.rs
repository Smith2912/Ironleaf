//! Clean-room MC 26.3 (`70d65961` / `2b0e90a6`) full chunk generation pipeline:
//! `Empty -> StructureStarts -> StructureReferences -> Biomes -> Noise -> Surface -> Carvers -> Features -> Light -> Full`
//! supporting Overworld (`-64..320`), Nether (`0..256`, terrain `0..128` + air-padded `128..256`),
//! and End (`0..256`, terrain `0..128` + air-padded `128..256`), with bounded `8`-chunk structure/carver
//! read horizon and `3x3` staged decoration window (zero cascading chunkgen).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use ironleaf_model::{
    BiomeId, BlockEntityRecord, BlockEntityTypeId, BlockPos, BlockState, ChunkPos,
    DimensionGeometry, DimensionId, VanillaBlockState, blocks,
};

use crate::chunk_light::{BlockLightProps, ChunkLightData, vanilla_light_shape_props};
use crate::vanilla_biomes::{
    BIOME_COLD_OCEAN, BIOME_DEEP_COLD_OCEAN, BIOME_DEEP_FROZEN_OCEAN, BIOME_DEEP_LUKEWARM_OCEAN,
    BIOME_DEEP_OCEAN, BIOME_FROZEN_OCEAN, BIOME_FROZEN_RIVER, BIOME_LUKEWARM_OCEAN, BIOME_OCEAN,
    BIOME_PLAINS, BIOME_RIVER, BIOME_WARM_OCEAN, BiomeManager, ClimateColumn, ClimateMatch,
    ClimateTargetPoint, VanillaBiomeSource,
};
use crate::vanilla_carvers::{
    CarvingCache, CarvingContext, CarvingMask, apply_carving_mask_with_gradient, biome_carvers,
};
use crate::vanilla_density::{
    DensityError, DensityFieldHook, DensityGraphId, DensityVolume, SamplerContext,
};
use crate::vanilla_features::{
    FeatureError, FeatureEvalContext, HeightmapType, PlacedEntityMeta, StagedChunkRegion,
    apply_biome_decoration_with_structures,
};
use crate::vanilla_noise_defs::{NoiseBuildError, VanillaRandomState};
use crate::vanilla_router::{
    BLOCK_AIR, BLOCK_END_STONE, BLOCK_NETHERRACK, BLOCK_STONE, NoiseSettingsPreset,
    VanillaNoiseRouter, quart_from_block, quart_to_block,
};
use crate::vanilla_structures::{
    Beardifier, BoundingBox, PlacedBlockEntityMeta, PlacedLootChestMeta, PlacedSpawnerMeta,
    StructurePlanner, StructureStart,
};
use crate::vanilla_surface_rules::{
    NamedMaterialRuleId, SurfaceGenerationContext, SurfaceRuleError, SurfaceSystem,
};
use crate::{ChunkSnapshot, LocalBlockPos};

mod decoration;
mod overlap;
pub(crate) use decoration::{CarveWorker, Prepared};
use decoration::{Composed, DecorationCache};

/// Checkpoint marker for immutable source decoration. Older checkpoints
/// store only deltas, which must be replayed after composing terrain.
pub const DECORATION_VERSION: &[u8; 4] = b"ILG1";

pub(crate) const MAX_STREAM_BATCH: usize = 18;
const MAX_PROTO_CACHE_CHUNKS: usize = 128;
// A radius-12 view plus lighting and decoration needs up to 31x31
// chunks. Keep a small uncompressed working set of carved terrain.
// Bounded source decorations are independent of both terrain caches.
const MAX_PACKED_CHUNKS: usize = 1024;
const MAX_PACKED_RUNS: usize = (48 * 1024 * 1024) / size_of::<(VanillaBlockState, u32)>();

#[derive(Default)]
struct PackedProtos {
    chunks: BTreeMap<ChunkPos, PackedProto>,
    order: VecDeque<ChunkPos>,
    runs: usize,
}

type PackedRuns = Box<[(VanillaBlockState, u32)]>;
// One optional copy per active immutable proto or outstanding terrain
// plan (128 + 36 per worker), capped at 32 KiB each. Move it into the
// existing 48 MiB packed cache on eviction rather than scanning twice.
const MAX_HOT_RUNS: usize = 4096;

struct PackedProto {
    metadata: ProtoChunkData,
    columns: PackedRuns,
}

impl PackedProtos {
    // Uniform lanes let LLVM compare an entire span at once. Split
    // mixed lanes in scalar order so even runs crossing a column or a
    // lane boundary use exactly one entry in the existing byte budget.
    fn encode(blocks: &[VanillaBlockState]) -> PackedRuns {
        let Some(&first) = blocks.first() else {
            return Box::default();
        };
        let mut runs = Vec::with_capacity(1024);
        let mut state = first;
        let mut count = 0_u32;
        let (lanes, tail) = blocks.as_chunks::<16>();
        for lane in lanes {
            if *lane == [state; 16] {
                count += 16;
                continue;
            }
            for &next in lane {
                if next != state {
                    runs.push((state, count));
                    state = next;
                    count = 0;
                }
                count += 1;
            }
        }
        for &next in tail {
            if next != state {
                runs.push((state, count));
                state = next;
                count = 0;
            }
            count += 1;
        }
        runs.push((state, count));
        runs.into_boxed_slice()
    }

    fn insert(&mut self, pos: ChunkPos, data: Arc<ProtoChunkData>) {
        #[cfg(test)]
        let time_pack = std::time::Instant::now();
        // Y is the fast axis, so even a dense chunk has long runs of air,
        // rock and water. Structure starts can be reproduced by the bounded
        // planner if that source ever needs to be decorated again.
        let (metadata, columns) = match Arc::try_unwrap(data) {
            Ok(mut owned) => {
                let columns = owned
                    .packed
                    .take()
                    .unwrap_or_else(|| Self::encode(&owned.blocks_y_fast));
                owned.structure_starts = None;
                owned.blocks_y_fast = Vec::new();
                (owned, columns)
            }
            Err(shared) => (
                ProtoChunkData {
                    blocks_y_fast: Vec::new(),
                    packed: None,
                    structure_starts: None,
                    occupied: shared.occupied,
                    biomes_quart: shared.biomes_quart.clone(),
                    biome_sections: shared.biome_sections.clone(),
                    surface_biome: shared.surface_biome,
                    fluid_updates: shared.fluid_updates.clone(),
                },
                shared
                    .packed
                    .clone()
                    .unwrap_or_else(|| Self::encode(&shared.blocks_y_fast)),
            ),
        };
        while self.chunks.len() >= MAX_PACKED_CHUNKS || self.runs + columns.len() > MAX_PACKED_RUNS
        {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(proto) = self.chunks.remove(&old) {
                self.runs -= proto.columns.len();
            }
        }
        self.runs += columns.len();
        self.order.push_back(pos);
        self.chunks.insert(pos, PackedProto { metadata, columns });
        #[cfg(test)]
        crate::vanilla_generator::record(10, time_pack);
    }

    fn take(&mut self, pos: ChunkPos, height: usize) -> Option<ProtoChunkData> {
        let PackedProto {
            mut metadata,
            columns,
        } = self.chunks.remove(&pos)?;
        #[cfg(test)]
        let time_unpack = std::time::Instant::now();
        self.order.retain(|&p| p != pos);
        self.runs -= columns.len();
        let mut blocks = Vec::with_capacity(256 * height);
        for &(state, len) in &columns {
            blocks.resize(blocks.len() + len as usize, state);
        }
        debug_assert_eq!(blocks.len(), 256 * height);
        metadata.blocks_y_fast = blocks;
        metadata.packed = (columns.len() <= MAX_HOT_RUNS).then_some(columns);
        #[cfg(test)]
        crate::vanilla_generator::record(11, time_unpack);
        Some(metadata)
    }
}

// ---------------------------------------------------------------------------
// ChunkStatus & Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ChunkStatus {
    Empty = 0,
    StructureStarts = 1,
    StructureReferences = 2,
    Biomes = 3,
    Noise = 4,
    Surface = 5,
    Carvers = 6,
    Features = 7,
    Light = 8,
    Full = 9,
}

impl ChunkStatus {
    pub const ALL: [Self; 10] = [
        Self::Empty,
        Self::StructureStarts,
        Self::StructureReferences,
        Self::Biomes,
        Self::Noise,
        Self::Surface,
        Self::Carvers,
        Self::Features,
        Self::Light,
        Self::Full,
    ];

    #[inline]
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Empty => Some(Self::StructureStarts),
            Self::StructureStarts => Some(Self::StructureReferences),
            Self::StructureReferences => Some(Self::Biomes),
            Self::Biomes => Some(Self::Noise),
            Self::Noise => Some(Self::Surface),
            Self::Surface => Some(Self::Carvers),
            Self::Carvers => Some(Self::Features),
            Self::Features => Some(Self::Light),
            Self::Light => Some(Self::Full),
            Self::Full => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneratorError {
    Density(DensityError),
    NoiseBuild(NoiseBuildError),
    Surface(SurfaceRuleError),
    Feature(FeatureError),
    UnsupportedBiomeConfig,
    TerrainHelperStopped,
    LightSnapshot(crate::SnapshotError),
    MissingLightChunk(ChunkPos),
}

impl From<DensityError> for GeneratorError {
    fn from(v: DensityError) -> Self {
        Self::Density(v)
    }
}

impl From<NoiseBuildError> for GeneratorError {
    fn from(v: NoiseBuildError) -> Self {
        Self::NoiseBuild(v)
    }
}

impl From<SurfaceRuleError> for GeneratorError {
    fn from(v: SurfaceRuleError) -> Self {
        Self::Surface(v)
    }
}

impl From<FeatureError> for GeneratorError {
    fn from(v: FeatureError) -> Self {
        Self::Feature(v)
    }
}

impl std::fmt::Display for GeneratorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for GeneratorError {}

// ---------------------------------------------------------------------------
// Generated Chunk Output Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ProtoChunkData {
    blocks_y_fast: Vec<VanillaBlockState>,
    packed: Option<PackedRuns>,
    occupied: usize,
    biomes_quart: Vec<BiomeId>,
    biome_sections: Vec<[i32; 64]>,
    surface_biome: BiomeId,
    structure_starts: Option<Vec<StructureStart>>,
    fluid_updates: Vec<[i32; 3]>,
}

/// The terrain worker moves this dense representation straight into section
/// packing. Only the public generation API needs an editable sparse snapshot.
pub(crate) struct StreamedChunk {
    pub(crate) position: ChunkPos,
    pub(crate) geometry: DimensionGeometry,
    pub(crate) status: ChunkStatus,
    pub(crate) blocks_y_fast: Vec<VanillaBlockState>,
    pub(crate) biome_sections: Vec<[i32; 64]>,
    pub(crate) block_entities: Vec<BlockEntityRecord>,
    pub(crate) loot_chests: Vec<PlacedLootChestMeta>,
    pub(crate) spawners: Vec<PlacedSpawnerMeta>,
    pub(crate) entities: Vec<PlacedEntityMeta>,
    pub(crate) fluid_updates: Vec<[i32; 3]>,
}

impl StreamedChunk {
    pub(crate) fn snapshot(&self) -> ChunkSnapshot {
        build_snapshot(self.position, self.geometry, &self.blocks_y_fast)
    }

    pub(crate) fn split(generated: GeneratedChunk) -> (Self, ChunkSnapshot) {
        let terrain = Self {
            position: generated.position,
            geometry: generated.geometry,
            status: generated.status,
            blocks_y_fast: generated.blocks_y_fast,
            biome_sections: generated.biome_sections,
            block_entities: generated.block_entities,
            loot_chests: generated.loot_chests,
            spawners: generated.spawners,
            entities: generated.entities,
            fluid_updates: generated.fluid_updates,
        };
        (terrain, generated.snapshot)
    }

    fn into_generated(self, dimension: DimensionId) -> GeneratedChunk {
        GeneratedChunk {
            snapshot: self.snapshot(),
            dimension,
            position: self.position,
            geometry: self.geometry,
            status: self.status,
            blocks_y_fast: self.blocks_y_fast,
            biome_sections: self.biome_sections,
            block_entities: self.block_entities,
            loot_chests: self.loot_chests,
            spawners: self.spawners,
            entities: self.entities,
            fluid_updates: self.fluid_updates,
            light: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GeneratedChunk {
    pub position: ChunkPos,
    pub dimension: DimensionId,
    pub geometry: DimensionGeometry,
    pub status: ChunkStatus,
    /// Full-height Y-fast blocks (`16 * 16 * geometry.height`, air-padded above `128` for Nether/End).
    pub blocks_y_fast: Vec<VanillaBlockState>,
    /// 4x4x4 biome IDs per section (`[i32; 64]` x `geometry.section_count`) ready for wire encoding.
    pub biome_sections: Vec<[i32; 64]>,
    /// `ChunkSnapshot` with canonical `VanillaBlockState` IDs wrapped in `BlockState`.
    pub snapshot: ChunkSnapshot,
    pub block_entities: Vec<BlockEntityRecord>,
    pub loot_chests: Vec<PlacedLootChestMeta>,
    pub spawners: Vec<PlacedSpawnerMeta>,
    pub entities: Vec<PlacedEntityMeta>,
    pub fluid_updates: Vec<[i32; 3]>,
    pub light: Option<ChunkLightData>,
}

// ---------------------------------------------------------------------------
// VanillaChunkGenerator
// ---------------------------------------------------------------------------

pub struct VanillaChunkGenerator {
    dimension: DimensionId,
    preset: NoiseSettingsPreset,
    seed: i64,
    geometry: DimensionGeometry,
    gen_min_y: i32,
    gen_height: usize,
    sea_level: i32,
    surface_rule: NamedMaterialRuleId,
    router: Arc<VanillaNoiseRouter>,
    biome_source: VanillaBiomeSource,
    surface_system: Arc<SurfaceSystem>,
    structure_planner: StructurePlanner,
    feature_eval: FeatureEvalContext,
    // Adjacent 17x17 windows reuse stateless climate matches. Resolve
    // ties against the previous leaf in the original source order.
    climate: ClimateTiles,
    carver_climate: Vec<Option<(ChunkPos, ClimateMatch)>>,
    carvers: CarvingCache,
    overlap: Arc<overlap::Overlap>,
    proto_cache: BTreeMap<ChunkPos, Arc<ProtoChunkData>>,
    proto_order: VecDeque<ChunkPos>,
    packed: PackedProtos,
    decorations: DecorationCache,
    window: decoration::Window,
}

// In the fixed Overworld graph only depth varies vertically. Its clamped
// linear term is exactly zero at block Y=128. Keep the unquantized offset
// until after applying the same f32 gradient, even at negative coordinates.
#[derive(Clone, Copy, Default)]
struct ClimateSlice([f32; 6]);

impl ClimateSlice {
    #[inline]
    fn at(self, qy: i32) -> [f32; 6] {
        let mut channels = self.0;
        let dy = (qy.clamp(-16, 80) + 16) * 4;
        let gradient = 1.5 + dy as f32 * (-3.0 / 384.0);
        channels[4] += gradient;
        channels
    }
}

// The one-quart border overlaps the next chunk. Keep at most 32×32
// tiles per generator, tagged with full signed coordinates. The cache
// holds noise only, never the last-leaf-dependent biome choice.
#[derive(Default)]
struct ClimateTiles {
    tiles: Vec<Option<(ChunkPos, [ClimateSlice; 16])>>,
}

impl ClimateTiles {
    fn padded(
        &mut self,
        router: &VanillaNoiseRouter,
        chunk: ChunkPos,
    ) -> Result<[ClimateSlice; 36], DensityError> {
        if self.tiles.is_empty() {
            self.tiles.resize(32 * 32, None);
        }
        let mut points = [ClimateSlice::default(); 36];
        for (i, point) in points.iter_mut().enumerate() {
            let x = chunk.x * 4 - 1 + (i % 6) as i32;
            let z = chunk.z * 4 - 1 + (i / 6) as i32;
            let pos = ChunkPos {
                x: x >> 2,
                z: z >> 2,
            };
            let slot = ((pos.x & 31) + (pos.z & 31) * 32) as usize;
            let local = ((x & 3) + (z & 3) * 4) as usize;
            *point = match &self.tiles[slot] {
                Some((key, tile)) if *key == pos => tile[local],
                _ => self.tiles[slot].insert((pos, Self::sample(router, pos)?)).1[local],
            };
        }
        Ok(points)
    }

    fn sample(
        router: &VanillaNoiseRouter,
        chunk: ChunkPos,
    ) -> Result<[ClimateSlice; 16], DensityError> {
        let volume = DensityVolume {
            size_x: 4,
            size_y: 1,
            size_z: 4,
            min_x: chunk.x << 4,
            min_y: 128,
            min_z: chunk.z << 4,
            step_x: 4,
            step_y: 4,
            step_z: 4,
        };
        let mut ctx = SamplerContext::cached();
        let mut points = [ClimateSlice::default(); 16];
        let mut values = [0.0; 16];
        for (channel, field) in [
            router.temperature,
            router.vegetation,
            router.continents,
            router.erosion,
            router.depth,
            router.ridges,
        ]
        .into_iter()
        .enumerate()
        {
            router
                .arena()
                .sample_volume_into(&mut ctx, field, volume, &mut values)?;
            for (point, &value) in points.iter_mut().zip(&values) {
                point.0[channel] = value;
            }
        }
        Ok(points)
    }
}

impl VanillaChunkGenerator {
    pub fn new(dimension: DimensionId, seed: i64) -> Result<Self, GeneratorError> {
        let (preset, geometry, surface_rule, prelim_graph, default_block) = match dimension {
            DimensionId::Overworld => (
                NoiseSettingsPreset::Overworld,
                DimensionGeometry::OVERWORLD,
                NamedMaterialRuleId::Overworld,
                DensityGraphId::OverworldChunkSurfaceLevel,
                BLOCK_STONE,
            ),
            DimensionId::Nether => (
                NoiseSettingsPreset::Nether,
                DimensionGeometry::NETHER,
                NamedMaterialRuleId::Nether,
                DensityGraphId::Zero,
                BLOCK_NETHERRACK,
            ),
            DimensionId::End => (
                NoiseSettingsPreset::End,
                DimensionGeometry::END,
                NamedMaterialRuleId::End,
                DensityGraphId::Zero,
                BLOCK_END_STONE,
            ),
        };
        let router = VanillaNoiseRouter::from_preset(preset, seed)?;
        let biome_source = match dimension {
            DimensionId::Overworld => VanillaBiomeSource::overworld()
                .map_err(|_| GeneratorError::UnsupportedBiomeConfig)?,
            DimensionId::Nether => {
                VanillaBiomeSource::nether().map_err(|_| GeneratorError::UnsupportedBiomeConfig)?
            }
            DimensionId::End => VanillaBiomeSource::end(),
        };
        let mut rs = router.random_state().clone();
        let sea_level = preset.sea_level();
        let mut surface_system =
            SurfaceSystem::new(&mut rs, default_block, sea_level, prelim_graph)?;
        if dimension == DimensionId::Overworld {
            surface_system.prepare_overworld(router.arena(), &mut rs)?;
        }
        let structure_planner =
            StructurePlanner::new(dimension, seed, Some((&biome_source, &router)));
        let ns = preset.noise_settings();

        Ok(Self {
            dimension,
            preset,
            seed,
            geometry,
            gen_min_y: ns.min_y,
            gen_height: ns.height.max(1) as usize,
            sea_level,
            surface_rule,
            router: Arc::new(router),
            biome_source,
            surface_system: Arc::new(surface_system),
            structure_planner,
            overlap: Arc::default(),
            feature_eval: FeatureEvalContext::new(),
            climate: ClimateTiles::default(),
            carver_climate: Vec::new(),
            carvers: CarvingCache::default(),
            proto_cache: BTreeMap::new(),
            proto_order: VecDeque::new(),
            packed: PackedProtos::default(),
            decorations: DecorationCache::default(),
            window: decoration::Window::default(),
        })
    }

    /// Reuse the compiled noise graph and stronghold positions. A new
    /// streaming consumer must not rescan the seed on the simulation thread.
    pub fn without_cache(&self) -> Self {
        Self {
            dimension: self.dimension,
            preset: self.preset,
            seed: self.seed,
            geometry: self.geometry,
            gen_min_y: self.gen_min_y,
            gen_height: self.gen_height,
            sea_level: self.sea_level,
            surface_rule: self.surface_rule,
            router: Arc::clone(&self.router),
            biome_source: self.biome_source.clone(),
            surface_system: self.surface_system.clone(),
            structure_planner: self.structure_planner.without_cache(),
            overlap: Arc::clone(&self.overlap),
            feature_eval: FeatureEvalContext::new(),
            climate: ClimateTiles::default(),
            carver_climate: Vec::new(),
            carvers: CarvingCache::default(),
            proto_cache: BTreeMap::new(),
            proto_order: VecDeque::new(),
            packed: PackedProtos::default(),
            decorations: DecorationCache::default(),
            window: decoration::Window::default(),
        }
    }

    pub(crate) fn share_view_border(&self, x: i32) {
        self.overlap.set_split(x);
    }

    /// Fork only immutable work from the original join area. Each worker
    /// still owns its LRU, packer, planner and write buffers. No saved
    /// edits, generated snapshots or live lighting are shared.
    pub(crate) fn fork_view(&self) -> Self {
        let mut other = self.without_cache();
        other.proto_cache = self.proto_cache.clone();
        other.proto_order = self.proto_order.clone();
        other.decorations = self.decorations.clone();
        other
    }

    #[inline]
    pub const fn dimension(&self) -> DimensionId {
        self.dimension
    }

    #[inline]
    pub const fn preset(&self) -> NoiseSettingsPreset {
        self.preset
    }

    #[inline]
    pub const fn seed(&self) -> i64 {
        self.seed
    }

    #[inline]
    pub const fn geometry(&self) -> DimensionGeometry {
        self.geometry
    }

    #[inline]
    pub const fn sea_level(&self) -> i32 {
        self.sea_level
    }

    #[inline]
    pub fn router(&self) -> &VanillaNoiseRouter {
        &self.router
    }

    #[inline]
    pub fn biome_source(&self) -> &VanillaBiomeSource {
        &self.biome_source
    }

    #[inline]
    pub fn structure_planner(&self) -> &StructurePlanner {
        &self.structure_planner
    }

    #[inline]
    pub fn biome_at_quart(&self, qx: i32, qy: i32, qz: i32) -> BiomeId {
        let mut ctx = SamplerContext::cached();
        self.biome_source
            .biome_at_quart(&self.router, &mut ctx, qx, qy, qz)
    }

    #[inline]
    pub fn preliminary_surface_y(&self, block_x: i32, block_z: i32) -> i32 {
        match self.dimension {
            DimensionId::Overworld => {
                let qx = quart_to_block(quart_from_block(block_x));
                let qz = quart_to_block(quart_from_block(block_z));
                let mut ctx = SamplerContext::cached();
                self.router
                    .sample_value(&mut ctx, self.router.chunk_surface_level, qx, 0, qz)
                    .floor() as i32
            }
            DimensionId::Nether => 64,
            DimensionId::End => {
                let mut ctx = SamplerContext::cached();
                let d = self
                    .router
                    .sample_final_density(&mut ctx, block_x, 60, block_z);
                if d > 0.0 { 62 } else { 0 }
            }
        }
    }

    fn touch_proto_cache(&mut self, chunk: ChunkPos) {
        if self.proto_cache.contains_key(&chunk) {
            self.proto_order.retain(|&c| c != chunk);
            self.proto_order.push_back(chunk);
        }
    }

    fn insert_proto_cache(
        &mut self,
        chunk: ChunkPos,
        data: ProtoChunkData,
        pin_center: Option<ChunkPos>,
    ) {
        let data = Arc::new(data);
        if let std::collections::btree_map::Entry::Occupied(mut e) = self.proto_cache.entry(chunk) {
            e.insert(data);
            self.proto_order.retain(|&c| c != chunk);
            self.proto_order.push_back(chunk);
            return;
        }
        let mut guard = self.proto_order.len();
        while self.proto_order.len() >= MAX_PROTO_CACHE_CHUNKS && guard > 0 {
            guard -= 1;
            if let Some(old) = self.proto_order.pop_front() {
                let pinned = pin_center
                    .is_some_and(|c| (old.x - c.x).abs() <= 2 && (old.z - c.z).abs() <= 2);
                if pinned {
                    self.proto_order.push_back(old);
                } else if let Some(proto) = self.proto_cache.remove(&old) {
                    self.packed.insert(old, proto);
                }
            }
        }
        self.proto_cache.insert(chunk, data);
        self.proto_order.push_back(chunk);
    }

    fn restore_proto(&mut self, pos: ChunkPos, pin_center: Option<ChunkPos>) {
        if !self.proto_cache.contains_key(&pos)
            && let Some(data) = self.packed.take(pos, self.gen_height)
        {
            self.insert_proto_cache(pos, data, pin_center);
        }
    }

    fn structure_starts(&mut self, chunk: ChunkPos) -> Vec<StructureStart> {
        let router = self.router.as_ref();
        let biome_source = &self.biome_source;
        let dimension = self.dimension;

        // 1. StructureStarts & StructureReferences (bounded 8-chunk read horizon)
        let mut sctx = SamplerContext::cached();
        let mut hctx = SamplerContext::cached();
        {
            // Jigsaw and ocean checks often walk a whole vertical line.
            // Reuse its six fields but still resolve every biome in order.
            let mut previous: Option<(i32, i32, ClimateSlice, ClimateColumn<'_, BiomeId>)> = None;
            let mut biome_fn = |bx: i32, by: i32, bz: i32| {
                let x = quart_from_block(bx);
                let y = quart_from_block(by);
                let z = quart_from_block(bz);
                let VanillaBiomeSource::Overworld(params) = biome_source else {
                    return biome_source.biome_at_quart(router, &mut sctx, x, y, z);
                };
                if let Some((px, pz, slice, column)) = &previous
                    && (*px, *pz) == (x, z)
                {
                    return column.find_value(ClimateTargetPoint::from_array(slice.at(y)));
                }
                #[cfg(test)]
                let time_str_bio = std::time::Instant::now();
                let base = router.sample_climate_at_quart(&mut sctx, x, 32, z);
                let column = params.column(ClimateTargetPoint::from_array(base));
                let slice = ClimateSlice(base);
                let biome = column.find_value(ClimateTargetPoint::from_array(slice.at(y)));
                previous = Some((x, z, slice, column));
                #[cfg(test)]
                crate::vanilla_generator::record(77, time_str_bio);
                biome
            };
            let mut height_fn = |bx: i32, bz: i32, _hm: HeightmapType| match dimension {
                DimensionId::Overworld => {
                    let qx = quart_to_block(quart_from_block(bx));
                    let qz = quart_to_block(quart_from_block(bz));
                    #[cfg(test)]
                    let time_str_height = std::time::Instant::now();
                    let level = router
                        .sample_value(&mut hctx, router.chunk_surface_level, qx, 0, qz)
                        .floor() as i32;
                    #[cfg(test)]
                    crate::vanilla_generator::record(78, time_str_height);
                    level
                }
                DimensionId::Nether => 64,
                DimensionId::End => {
                    let d = router.sample_final_density(&mut hctx, bx, 60, bz);
                    if d > 0.0 { 62 } else { 0 }
                }
            };
            let mut cctx = SamplerContext::cached();
            let mut column_fn = |bx: i32, by: i32, bz: i32| {
                router.sample_final_density(&mut cctx, bx, by, bz) > 0.0
            };
            self.structure_planner.starts_affecting_chunk_with_column(
                chunk,
                &mut biome_fn,
                &mut height_fn,
                Some(&mut column_fn),
            )
        }
    }

    /// Generates chunk through `Carvers` (`StructureStarts -> StructureReferences -> Biomes -> Noise -> Surface -> Carvers`)
    /// using only bounded `8`-chunk deterministic read-only lookups (zero cascading chunkgen).
    fn ensure_proto_carved_with_pin(
        &mut self,
        chunk: ChunkPos,
        pin_center: Option<ChunkPos>,
        prepared: &mut Prepared,
    ) -> Result<(), GeneratorError> {
        self.restore_proto(chunk, pin_center);
        if self.proto_cache.contains_key(&chunk) {
            self.touch_proto_cache(chunk);
            return Ok(());
        }
        let data = match prepared.take(chunk) {
            Some(result) => result?,
            None => self.plan_proto(chunk)?.finish()?,
        };
        self.insert_proto_cache(chunk, data, pin_center);
        Ok(())
    }

    // Keep structure and climate decisions on the owning generator. In
    // particular, equal-distance biome matches depend on the previous leaf.
    fn plan_proto(&mut self, chunk: ChunkPos) -> Result<ProtoPlan, GeneratorError> {
        #[cfg(test)]
        let time_structure = std::time::Instant::now();
        let structure_starts = self.structure_starts(chunk);
        #[cfg(test)]
        crate::vanilla_generator::record(0, time_structure);
        let router = self.router.as_ref();
        let biome_source = &self.biome_source;
        let dimension = self.dimension;

        let mut sctx = SamplerContext::cached();

        // 2. Biomes (4x4x4 quart grid across all `geometry.section_count` sections + 1-quart neighbor padding for BiomeManager Voronoi zoom)
        let sec_count = self.geometry.section_count;
        let q_min_x = quart_from_block(chunk.x << 4);
        let q_min_z = quart_from_block(chunk.z << 4);
        let q_min_y = quart_from_block(self.geometry.min_y);
        let q_height = sec_count * 4;
        #[cfg(test)]
        let time_climate = std::time::Instant::now();
        let grid = match biome_source {
            VanillaBiomeSource::Overworld(params) => {
                #[cfg(test)]
                let time_climategrid = std::time::Instant::now();
                let points = self.climate.padded(router, chunk)?;
                #[cfg(test)]
                crate::vanilla_generator::record(2, time_climategrid);
                #[cfg(test)]
                let time_init_climate = std::time::Instant::now();
                let columns: Vec<_> = points
                    .iter()
                    .map(|col| params.column(ClimateTargetPoint::from_array(col.0)))
                    .collect();
                #[cfg(test)]
                crate::vanilla_generator::record(61, time_init_climate);
                Some((columns, points))
            }
            _ => None,
        };
        let mut sample_biome = |px: usize, py: usize, pz: usize| {
            if let Some((columns, points)) = &grid {
                let i = px + pz * 6;
                let depth = points[i].at(q_min_y + py as i32)[4];
                columns[i].find_depth(crate::vanilla_biomes::quantize_coord(depth))
            } else {
                biome_source.biome_at_quart(
                    router,
                    &mut sctx,
                    q_min_x - 1 + px as i32,
                    q_min_y + py as i32,
                    q_min_z - 1 + pz as i32,
                )
            }
        };
        #[cfg(test)]
        let time_set_biomes = std::time::Instant::now();
        let mut padded_biomes = vec![BIOME_PLAINS; 6 * 6 * q_height];
        for pz in 0..6_usize {
            for px in 0..6_usize {
                if (1..=4).contains(&px) && (1..=4).contains(&pz) {
                    continue;
                }
                let base = (px + pz * 6) * q_height;
                for qy_off in 0..q_height {
                    padded_biomes[base + qy_off] = sample_biome(px, qy_off, pz);
                }
            }
        }
        let mut biomes_quart = vec![BIOME_PLAINS; 4 * 4 * q_height];
        let mut biome_sections = vec![[0_i32; 64]; sec_count];
        for (sec, biome_sec) in biome_sections.iter_mut().enumerate().take(sec_count) {
            // Climate lookup keeps the previous leaf on ties. Sample in
            // section order with Z varying fastest, then store X-fast cells.
            for lx in 0..4 {
                for ly in 0..4 {
                    for lz in 0..4 {
                        let b = sample_biome(lx + 1, sec * 4 + ly, lz + 1);
                        let p_idx = ((lx + 1) + (lz + 1) * 6) * q_height + sec * 4 + ly;
                        padded_biomes[p_idx] = b;
                        let q_idx = (lx + lz * 4) * q_height + sec * 4 + ly;
                        biomes_quart[q_idx] = b;
                        let cell_idx = (ly << 4) | (lz << 2) | lx;
                        biome_sec[cell_idx] = i32::from(b.0);
                    }
                }
            }
        }
        #[cfg(test)]
        crate::vanilla_generator::record(62, time_set_biomes);
        drop(grid);
        let surf_qy = quart_from_block(
            self.sea_level
                .clamp(self.geometry.min_y, self.geometry.max_y() - 1),
        );
        let surface_biome =
            biome_source.biome_at_quart(router, &mut sctx, q_min_x + 2, surf_qy, q_min_z + 2);

        #[cfg(test)]
        crate::vanilla_generator::record(1, time_climate);
        #[cfg(test)]
        let time_mask = std::time::Instant::now();
        let mask = if matches!(dimension, DimensionId::Overworld | DimensionId::Nether) {
            let carv_ctx = if dimension == DimensionId::Overworld {
                CarvingContext::OVERWORLD
            } else {
                CarvingContext::NETHER
            };
            let mut carv_sctx = SamplerContext::cached();
            if self.carver_climate.is_empty() {
                self.carver_climate.resize(64 * 64, None);
            }
            let mask = self.carvers.mask(self.seed, carv_ctx, chunk, |src_chunk| {
                let (VanillaBiomeSource::Overworld(params) | VanillaBiomeSource::Nether(params)) =
                    biome_source
                else {
                    return &[];
                };
                let slot = (src_chunk.x & 63) + (src_chunk.z & 63) * 64;
                let entry = &mut self.carver_climate[slot as usize];
                let point = match *entry {
                    Some((pos, point)) if pos == src_chunk => point,
                    _ => {
                        #[cfg(test)]
                        let time_carver_channel = std::time::Instant::now();
                        let values = router.sample_climate_at_quart(
                            &mut carv_sctx,
                            src_chunk.x << 2,
                            0,
                            src_chunk.z << 2,
                        );
                        let point = params.nearest(ClimateTargetPoint::from_array(values));
                        #[cfg(test)]
                        crate::vanilla_generator::record(73, time_carver_channel);
                        *entry = Some((src_chunk, point));
                        point
                    }
                };
                biome_carvers(params.resolve(point))
            });
            Some(mask)
        } else {
            None
        };
        #[cfg(test)]
        crate::vanilla_generator::record(3, time_mask);
        Ok(ProtoPlan {
            overlap: Arc::clone(&self.overlap),
            chunk,
            structure_starts,
            mask,
            padded_biomes,
            biomes_quart,
            biome_sections,
            surface_biome,
            router: Arc::clone(&self.router),
            surface_system: Arc::clone(&self.surface_system),
            surface_rule: self.surface_rule,
            seed: self.seed,
            gen_height: self.gen_height,
            gen_min_y: self.gen_min_y,
            sea_level: self.sea_level,
            q_min_y,
        })
    }
}

type TerrainCells = (Vec<VanillaBlockState>, Vec<[i32; 3]>);

// One independent noise and surface job. No live store, mutable planner
// or feature writes cross this boundary.
struct ProtoPlan {
    overlap: Arc<overlap::Overlap>,
    chunk: ChunkPos,
    structure_starts: Vec<StructureStart>,
    mask: Option<CarvingMask>,
    padded_biomes: Vec<BiomeId>,
    biomes_quart: Vec<BiomeId>,
    biome_sections: Vec<[i32; 64]>,
    surface_biome: BiomeId,
    router: Arc<VanillaNoiseRouter>,
    surface_system: Arc<SurfaceSystem>,
    surface_rule: NamedMaterialRuleId,
    seed: i64,
    gen_height: usize,
    gen_min_y: i32,
    sea_level: i32,
    q_min_y: i32,
}

impl ProtoPlan {
    fn finish(self) -> Result<ProtoChunkData, GeneratorError> {
        let beardifier = Beardifier::for_chunk(self.chunk, &self.structure_starts);
        let slot = self
            .overlap
            .slot(self.chunk)
            .filter(|_| !beardifier.has_beardifier());
        #[cfg(test)]
        let time_all_cells = std::time::Instant::now();
        let (blocks_y_fast, fluid_updates) = match slot.and_then(|i| self.overlap.load(i, &self)) {
            Some(cells) => cells,
            None => {
                let (blocks, updates) = self.compute_cells(&beardifier)?;
                if let Some(slot) = slot {
                    self.overlap.store(
                        slot,
                        self.chunk,
                        self.padded_biomes,
                        self.mask,
                        &blocks,
                        &updates,
                    );
                }
                (blocks, updates)
            }
        };
        // Record a conservative upper bound once, before any of the
        // nine decoration windows read this chunk. Use complete groups
        // of 16 so empty sky tests are contiguous comparisons.
        #[cfg(test)]
        crate::vanilla_generator::record(63, time_all_cells);
        let mut occupied = self.gen_height;
        while occupied >= 16
            && blocks_y_fast
                .chunks_exact(self.gen_height)
                .all(|col| col[occupied - 16..occupied] == [BLOCK_AIR; 16])
        {
            occupied -= 16;
        }
        Ok(ProtoChunkData {
            blocks_y_fast,
            packed: None,
            occupied,
            biomes_quart: self.biomes_quart,
            biome_sections: self.biome_sections,
            surface_biome: self.surface_biome,
            structure_starts: Some(self.structure_starts),
            fluid_updates,
        })
    }

    fn compute_cells(&self, beardifier: &Beardifier) -> Result<TerrainCells, GeneratorError> {
        let chunk = self.chunk;
        let router = self.router.as_ref();
        let padded_biomes = &self.padded_biomes;
        let q_height = padded_biomes.len() / 36;
        let q_min_x = quart_from_block(chunk.x << 4);
        let q_min_z = quart_from_block(chunk.z << 4);
        let q_min_y = self.q_min_y;
        let biome_mgr = BiomeManager::from_world_seed(self.seed);
        let biome_at_block = |bx: i32, by: i32, bz: i32| -> BiomeId {
            // Zoom chooses one of eight quart corners. A uniform cube
            // has the same answer for every seed, including Y clamping.
            let x = ((bx - 2) >> 2) - q_min_x + 1;
            let z = ((bz - 2) >> 2) - q_min_z + 1;
            if (0..5).contains(&x) && (0..5).contains(&z) {
                let y = ((by - 2) >> 2) - q_min_y;
                let last = q_height as i32 - 1;
                let y0 = y.clamp(0, last) as usize;
                let y1 = (y + 1).clamp(0, last) as usize;
                let base = (x + z * 6) as usize * q_height;
                let first = padded_biomes[base + y0];
                if [0, 1, 6, 7].into_iter().all(|offset| {
                    let column = base + offset * q_height;
                    padded_biomes[column + y0] == first && padded_biomes[column + y1] == first
                }) {
                    return first;
                }
            }
            biome_mgr.get_biome(bx, by, bz, |qx, qy, qz| {
                let px = (qx - (q_min_x - 1)).clamp(0, 5) as usize;
                let pz = (qz - (q_min_z - 1)).clamp(0, 5) as usize;
                let py = (qy - q_min_y).clamp(0, q_height as i32 - 1) as usize;
                padded_biomes[(px + pz * 6) * q_height + py]
            })
        };

        #[cfg(test)]
        let time_aquiferinit = std::time::Instant::now();
        // 3. Noise (with Beardifier hook attached to SamplerContext)
        let mut noise_ctx = SamplerContext::with_hook(true, beardifier);
        let mut noise_chunk = router.create_terrain_chunk(&mut noise_ctx, chunk.x, chunk.z)?;
        #[cfg(test)]
        crate::vanilla_generator::record(4, time_aquiferinit);
        #[cfg(test)]
        let time_noise = std::time::Instant::now();
        let mut blocks_y_fast = vec![BLOCK_AIR; 16 * 16 * self.gen_height];
        let mut fluid_updates =
            noise_chunk.compute_terrain(router, &mut noise_ctx, &mut blocks_y_fast)?;

        #[cfg(test)]
        crate::vanilla_generator::record(5, time_noise);
        #[cfg(test)]
        let time_surface = std::time::Instant::now();
        // 4. Surface
        // The prepared Overworld rules already own their samplers. Keep
        // fallback compilation lazy instead of cloning every router octave.
        let mut rs = if router.settings.preset == NoiseSettingsPreset::Overworld {
            VanillaRandomState::new(self.seed, false)
        } else {
            router.random_state().clone()
        };
        let surf_ctx = SurfaceGenerationContext {
            min_gen_y: self.gen_min_y,
            gen_depth: self.gen_height as i32,
            sea_level: self.sea_level,
        };
        self.surface_system.build_chunk_surface(
            chunk,
            surf_ctx,
            &mut rs,
            router.arena(),
            &mut noise_ctx,
            self.surface_rule,
            biome_at_block,
            &mut blocks_y_fast,
            Some(padded_biomes),
        )?;

        #[cfg(test)]
        crate::vanilla_generator::record(6, time_surface);
        #[cfg(test)]
        let time_carve = std::time::Instant::now();
        // 5. Carvers (Overworld + Nether; End has no carvers)
        if let Some(mask) = self.mask.as_ref().filter(|m| !m.is_empty()) {
            let mut carv_surf_ctx = SamplerContext::cached();
            let mut carv_updates = apply_carving_mask_with_gradient(
                chunk,
                self.gen_min_y,
                self.gen_height,
                mask,
                noise_chunk.aquifer_mut(),
                router.arena(),
                &mut noise_ctx,
                &mut blocks_y_fast,
                |wx, wy, wz, under_fluid, gx, gz| {
                    let b = biome_at_block(wx, wy, wz);
                    self.surface_system
                        .top_material_with_gradient(
                            surf_ctx,
                            &mut rs,
                            router.arena(),
                            &mut carv_surf_ctx,
                            self.surface_rule,
                            b,
                            wx,
                            wy,
                            wz,
                            under_fluid,
                            gx,
                            gz,
                        )
                        .ok()
                        .flatten()
                },
            );
            fluid_updates.append(&mut carv_updates);
        }

        #[cfg(test)]
        crate::vanilla_generator::record(7, time_carve);
        Ok((blocks_y_fast, fluid_updates))
    }
}

impl VanillaChunkGenerator {
    fn validate_chunk(chunk: ChunkPos) -> Result<(), GeneratorError> {
        // Leave room for the lighting halo, feature groups, structure
        // horizon and conversion to signed block coordinates.
        if [chunk.x, chunk.z]
            .into_iter()
            .any(|v| v.unsigned_abs() > (i32::MAX as u32 / 16) - 32)
        {
            return Err(FeatureError::InvalidChunkDimensions.into());
        }
        Ok(())
    }

    fn composed_block_entities(
        &self,
        chunk: ChunkPos,
        center_proto: &Composed,
    ) -> Vec<BlockEntityRecord> {
        let extra = &center_proto.extra;
        #[cfg(test)]
        let time_entities = std::time::Instant::now();
        let mut block_entities = build_block_entities_for_chunk(
            chunk,
            self.gen_min_y,
            self.gen_height,
            &center_proto.blocks_y_fast,
            &extra.loot_chests,
            &extra.spawners,
            &extra.structure_bes,
        );
        for rec in &extra.feature_block_entities {
            if !block_entities
                .iter()
                .any(|existing| existing.pos == rec.pos)
            {
                block_entities.push(rec.clone());
            }
        }

        #[cfg(test)]
        crate::vanilla_generator::record(9, time_entities);
        block_entities
    }

    pub(crate) fn generate_streamed_chunk(
        &mut self,
        chunk: ChunkPos,
        helper: Option<&CarveWorker>,
    ) -> Result<StreamedChunk, GeneratorError> {
        self.stream_with_lookahead(chunk, helper, &VecDeque::new(), &mut Prepared::default())
    }

    pub(crate) fn stream_with_lookahead(
        &mut self,
        chunk: ChunkPos,
        helper: Option<&CarveWorker>,
        tail: &VecDeque<ChunkPos>,
        prepared: &mut Prepared,
    ) -> Result<StreamedChunk, GeneratorError> {
        Self::validate_chunk(chunk)?;
        if let Some(helper) = helper {
            self.prepare_sources(chunk, tail, helper, prepared)?;
        }
        let center = self.compose(chunk, prepared)?;
        let block_entities = self.composed_block_entities(chunk, &center);
        let blocks_y_fast = if self.gen_height == usize::from(self.geometry.height) {
            center.blocks_y_fast
        } else {
            self.pad_to_dimension_height(&center.blocks_y_fast)
        };
        Ok(StreamedChunk {
            position: chunk,
            geometry: self.geometry,
            status: ChunkStatus::Features,
            blocks_y_fast,
            biome_sections: center.biome_sections,
            block_entities,
            loot_chests: center.extra.loot_chests,
            spawners: center.extra.spawners,
            entities: center.extra.entities,
            fluid_updates: center.extra.fluid_updates,
        })
    }

    /// Generates a chunk up to `target_status`. Every decorated chunk
    /// includes all nine sources, even after eviction or worker replacement.
    pub fn generate_chunk_to_status(
        &mut self,
        chunk: ChunkPos,
        target_status: ChunkStatus,
    ) -> Result<GeneratedChunk, GeneratorError> {
        if target_status == ChunkStatus::Features {
            return Ok(self
                .generate_streamed_chunk(chunk, None)?
                .into_generated(self.dimension));
        }
        Self::validate_chunk(chunk)?;
        if target_status < ChunkStatus::Features {
            self.ensure_proto_carved_with_pin(chunk, None, &mut Prepared::default())?;
            let proto = self
                .proto_cache
                .get(&chunk)
                .ok_or(GeneratorError::Feature(FeatureError::EmptyChunkStorage))?;
            let full_blocks = self.pad_to_dimension_height(&proto.blocks_y_fast);
            let snapshot = build_snapshot(chunk, self.geometry, &full_blocks);
            return Ok(GeneratedChunk {
                position: chunk,
                dimension: self.dimension,
                geometry: self.geometry,
                status: target_status,
                blocks_y_fast: full_blocks,
                biome_sections: proto.biome_sections.clone(),
                snapshot,
                block_entities: Vec::new(),
                loot_chests: Vec::new(),
                spawners: Vec::new(),
                entities: Vec::new(),
                fluid_updates: proto.fluid_updates.clone(),
                light: None,
            });
        }

        // Direct light requests use the same fully composed terrain for
        // every neighbor, independent of which chunks happen to be cached.
        let mut window = BTreeMap::new();
        let radius = i32::from(target_status >= ChunkStatus::Light);
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let npos = ChunkPos {
                    x: chunk.x + dx,
                    z: chunk.z + dz,
                };
                window.insert(npos, self.compose(npos, &mut Prepared::default())?);
            }
        }

        let center_proto = window.get(&chunk).ok_or(FeatureError::EmptyChunkStorage)?;
        let extra = &center_proto.extra;
        #[cfg(test)]
        let time_snapshot = std::time::Instant::now();
        let mut full_blocks = self.pad_to_dimension_height(&center_proto.blocks_y_fast);
        if target_status == ChunkStatus::Full && self.dimension == DimensionId::Overworld {
            finish_bubble_columns(&mut full_blocks, usize::from(self.geometry.height));
            self.finish_connections(&window, chunk, &mut full_blocks);
        }
        let mut snapshot = build_snapshot(chunk, self.geometry, &full_blocks);
        #[cfg(test)]
        crate::vanilla_generator::record(8, time_snapshot);
        let block_entities = self.composed_block_entities(chunk, center_proto);
        let light = if target_status >= ChunkStatus::Light {
            let mut store = crate::ChunkStore::new_with_geometry(
                self.geometry,
                BlockState(0),
                9,
                // The capacity is per chunk. Even a void center can border solid terrain.
                256 * usize::from(self.geometry.height),
            );
            store
                .restore_chunk(&snapshot)
                .map_err(GeneratorError::LightSnapshot)?;
            for dz in -1_i32..=1 {
                for dx in -1_i32..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let npos = ChunkPos {
                        x: chunk.x + dx,
                        z: chunk.z + dz,
                    };
                    let nproto = window
                        .get(&npos)
                        .ok_or(GeneratorError::MissingLightChunk(npos))?;
                    let mut nfull = self.pad_to_dimension_height(&nproto.blocks_y_fast);
                    if target_status == ChunkStatus::Full
                        && self.dimension == DimensionId::Overworld
                    {
                        self.finish_connections(&window, npos, &mut nfull);
                    }
                    let nsnap = build_snapshot(npos, self.geometry, &nfull);
                    store
                        .restore_chunk(&nsnap)
                        .map_err(GeneratorError::LightSnapshot)?;
                }
            }
            Some(
                ChunkLightData::compute_with_neighbors_with_shapes(
                    &store,
                    chunk,
                    vanilla_light_shape_props,
                )
                .ok_or(GeneratorError::MissingLightChunk(chunk))?,
            )
        } else {
            None
        };

        if target_status == ChunkStatus::Full
            && let Some(light) = &light
        {
            // Mushrooms and air have identical light propagation. Remove
            // unsuitable placements from both representations after lighting.
            let height = usize::from(self.geometry.height);
            let brown = blocks::default_state_by_name("brown_mushroom");
            let red = blocks::default_state_by_name("red_mushroom");
            snapshot.entries.retain(|&(p, state)| {
                let st = Some(VanillaBlockState(state.0));
                if (st != brown && st != red) || light.block_light(p.x, p.y, p.z) < 13 {
                    return true;
                }
                let index = (usize::from(p.x) + 16 * usize::from(p.z)) * height
                    + (p.y - self.geometry.min_y) as usize;
                if p.y > self.geometry.min_y
                    && matches!(
                        blocks::state_to_block(full_blocks[index - 1])
                            .and_then(blocks::block_meta)
                            .map(|m| m.name),
                        Some("mycelium" | "podzol" | "crimson_nylium" | "warped_nylium")
                    )
                {
                    return true;
                }
                full_blocks[index] = BLOCK_AIR;
                false
            });
        }

        Ok(GeneratedChunk {
            position: chunk,
            dimension: self.dimension,
            geometry: self.geometry,
            status: target_status,
            blocks_y_fast: full_blocks,
            biome_sections: center_proto.biome_sections.clone(),
            snapshot,
            block_entities,
            loot_chests: extra.loot_chests.clone(),
            spawners: extra.spawners.clone(),
            entities: extra.entities.clone(),
            fluid_updates: extra.fluid_updates.clone(),
            light,
        })
    }

    #[allow(dead_code, clippy::too_many_arguments)]
    fn finalize_decorated_chunk(
        &self,
        chunk: ChunkPos,
        target_status: ChunkStatus,
        biome_sections: Vec<[i32; 64]>,
        fluid_updates: Vec<[i32; 3]>,
        region: &StagedChunkRegion,
        loot_chests: Vec<PlacedLootChestMeta>,
        spawners: Vec<PlacedSpawnerMeta>,
    ) -> GeneratedChunk {
        self.finalize_decorated_chunk_with_extras(
            chunk,
            target_status,
            biome_sections,
            fluid_updates,
            region,
            loot_chests,
            spawners,
            Vec::new(),
            Vec::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn finalize_decorated_chunk_with_extras(
        &self,
        chunk: ChunkPos,
        target_status: ChunkStatus,
        biome_sections: Vec<[i32; 64]>,
        fluid_updates: Vec<[i32; 3]>,
        region: &StagedChunkRegion,
        mut loot_chests: Vec<PlacedLootChestMeta>,
        mut spawners: Vec<PlacedSpawnerMeta>,
        mut structure_bes: Vec<PlacedBlockEntityMeta>,
        mut entities: Vec<PlacedEntityMeta>,
    ) -> GeneratedChunk {
        let in_chunk = |p: [i32; 3]| (p[0] >> 4) == chunk.x && (p[2] >> 4) == chunk.z;
        let min_y = self.geometry.min_y;
        let max_y = min_y + i32::from(self.geometry.height);
        loot_chests.retain(|c| in_chunk(c.pos));
        spawners.retain(|s| in_chunk(s.pos));
        structure_bes.retain(|m| in_chunk(m.pos));
        entities.retain(|e| {
            let ex = e.pos[0].floor() as i32;
            let ey = e.pos[1].floor() as i32;
            let ez = e.pos[2].floor() as i32;
            (ex >> 4) == chunk.x && (ez >> 4) == chunk.z && (min_y..max_y).contains(&ey)
        });

        let center_blocks = region.center_blocks();
        let full_blocks = self.pad_to_dimension_height(center_blocks);
        let snapshot = build_snapshot(chunk, self.geometry, &full_blocks);
        let mut block_entities = build_block_entities_for_chunk(
            chunk,
            self.gen_min_y,
            self.gen_height,
            center_blocks,
            &loot_chests,
            &spawners,
            &structure_bes,
        );
        let min_x = chunk.x << 4;
        let max_x = min_x + 16;
        let min_z = chunk.z << 4;
        let max_z = min_z + 16;
        for rec in region.block_entities() {
            let p = rec.pos;
            if (min_x..max_x).contains(&p.x)
                && (min_z..max_z).contains(&p.z)
                && (min_y..max_y).contains(&p.y)
                && !block_entities.iter().any(|existing| existing.pos == p)
            {
                block_entities.push(rec.clone());
            }
        }

        let light = if target_status >= ChunkStatus::Light {
            let mut store = crate::ChunkStore::new_with_geometry(
                self.geometry,
                BlockState(0),
                1,
                snapshot.entries.len().max(1),
            );
            let _ = store.restore_chunk(&snapshot);
            ChunkLightData::compute_from_chunk_with_shapes(&store, chunk, vanilla_light_shape_props)
        } else {
            None
        };

        GeneratedChunk {
            position: chunk,
            dimension: self.dimension,
            geometry: self.geometry,
            status: target_status,
            blocks_y_fast: full_blocks,
            biome_sections,
            snapshot,
            block_entities,
            loot_chests,
            spawners,
            entities,
            fluid_updates,
            light,
        }
    }

    pub fn generate_chunk(&mut self, chunk: ChunkPos) -> Result<GeneratedChunk, GeneratorError> {
        self.generate_chunk_to_status(chunk, ChunkStatus::Full)
    }

    // Nearby structure pieces can remove or add supports after a feature is
    // placed, including across chunk borders. Read only the staged window.
    fn finish_connections(
        &self,
        window: &BTreeMap<ChunkPos, Composed>,
        center: ChunkPos,
        blocks_y_fast: &mut [VanillaBlockState],
    ) {
        use crate::block_updates::{Direction, fence_connects_to};
        let height = usize::from(self.geometry.height);
        let neighbor = |p: BlockPos| {
            let chunk = ChunkPos {
                x: center.x + (p.x >> 4),
                z: center.z + (p.z >> 4),
            };
            if p.y < 0 || p.y as usize >= self.gen_height {
                return BLOCK_AIR;
            }
            let column = (p.x & 15) + 16 * (p.z & 15);
            window.get(&chunk).map_or(BLOCK_AIR, |c| {
                c.blocks_y_fast[column as usize * self.gen_height + p.y as usize]
            })
        };
        for (index, state) in blocks_y_fast.iter_mut().enumerate() {
            let Some(meta) = blocks::state_to_block(*state).and_then(blocks::block_meta) else {
                continue;
            };
            let lichen = meta.name == "glow_lichen";
            if !lichen && !meta.name.ends_with("_fence") {
                continue;
            }
            let p = BlockPos {
                x: (index / height % 16) as i32,
                y: (index % height) as i32,
                z: (index / height / 16) as i32,
            };
            let mut attached = false;
            let dirs = if lichen {
                Direction::UPDATE_ORDER.as_slice()
            } else {
                Direction::HORIZONTAL.as_slice()
            };
            for &dir in dirs {
                let face = dir.as_str();
                let old = blocks::get_property(*state, face) == Some("true");
                if lichen && !old {
                    continue;
                }
                let adjacent = neighbor(dir.offset(p));
                let connected = if lichen {
                    blocks::collision_shapes(adjacent) == [0]
                } else {
                    fence_connects_to(adjacent, dir, meta.name)
                };
                attached |= connected;
                if old != connected {
                    *state = blocks::with_property(
                        *state,
                        face,
                        if connected { "true" } else { "false" },
                    )
                    .unwrap_or(*state);
                }
            }
            if lichen && !attached {
                *state = if blocks::get_property(*state, "waterlogged") == Some("true") {
                    blocks::default_state_by_name("water").unwrap_or(BLOCK_AIR)
                } else {
                    BLOCK_AIR
                };
            }
        }
    }

    fn pad_to_dimension_height(&self, gen_blocks: &[VanillaBlockState]) -> Vec<VanillaBlockState> {
        let dim_h = usize::from(self.geometry.height);
        if dim_h == self.gen_height {
            return gen_blocks.to_vec();
        }
        let mut out = vec![BLOCK_AIR; 16 * 16 * dim_h];
        let copy_h = self.gen_height.min(dim_h);
        for xz in 0..256_usize {
            let src_start = xz * self.gen_height;
            let dst_start = xz * dim_h;
            out[dst_start..dst_start + copy_h]
                .copy_from_slice(&gen_blocks[src_start..src_start + copy_h]);
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Snapshot, Light Props, BlockEntity & Dry Spawn Column Helpers
// ---------------------------------------------------------------------------

#[inline]
pub fn vanilla_light_props(state: BlockState) -> BlockLightProps {
    let vs = VanillaBlockState(state.0);
    BlockLightProps {
        opacity: blocks::opacity(vs),
        emission: blocks::luminance(vs),
    }
}

// Resolve continuous source-water runs only after neighboring decoration
// has finished. A flowing or waterlogged block breaks the column.
fn finish_bubble_columns(blocks_y_fast: &mut [VanillaBlockState], height: usize) {
    let (Some(water), Some(magma), Some(sand), Some(bubble)) = (
        blocks::default_state_by_name("water"),
        blocks::default_state_by_name("magma_block"),
        blocks::default_state_by_name("soul_sand"),
        blocks::default_state_by_name("bubble_column"),
    ) else {
        return;
    };
    let rising = blocks::with_property(bubble, "drag", "false").unwrap_or(bubble);
    for column in blocks_y_fast.chunks_exact_mut(height) {
        let mut source = None;
        for state in column {
            if *state == water {
                if let Some(bubbles) = source {
                    *state = bubbles;
                }
            } else {
                source = if *state == magma {
                    Some(bubble)
                } else if *state == sand {
                    Some(rising)
                } else {
                    None
                };
            }
        }
    }
}

fn build_snapshot(
    chunk: ChunkPos,
    geometry: DimensionGeometry,
    blocks_y_fast: &[VanillaBlockState],
) -> ChunkSnapshot {
    let dim_h = usize::from(geometry.height);
    let min_y = geometry.min_y;
    let mut entries = Vec::new();
    for x in 0..16_u8 {
        for y_off in 0..dim_h {
            let y = min_y + y_off as i32;
            for z in 0..16_u8 {
                let idx = (usize::from(x) + (usize::from(z) << 4)) * dim_h + y_off;
                let st = blocks_y_fast.get(idx).copied().unwrap_or(BLOCK_AIR);
                if st != BLOCK_AIR {
                    entries.push((LocalBlockPos { x, y, z }, BlockState(st.0)));
                }
            }
        }
    }
    ChunkSnapshot {
        position: chunk,
        default_state: BlockState(0),
        entries,
    }
}

fn push_nbt_str_bytes(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes[..usize::from(len)]);
}

fn nbt_int(out: &mut Vec<u8>, name: &str, v: i32) {
    out.push(3);
    push_nbt_str_bytes(out, name);
    out.extend_from_slice(&v.to_be_bytes());
}

fn nbt_long(out: &mut Vec<u8>, name: &str, v: i64) {
    out.push(4);
    push_nbt_str_bytes(out, name);
    out.extend_from_slice(&v.to_be_bytes());
}

fn nbt_string(out: &mut Vec<u8>, name: &str, v: &str) {
    out.push(8);
    push_nbt_str_bytes(out, name);
    push_nbt_str_bytes(out, v);
}

#[inline]
fn chunk_block_at(
    chunk: ChunkPos,
    min_y: i32,
    gen_height: usize,
    center_blocks: &[VanillaBlockState],
    pos: [i32; 3],
) -> Option<VanillaBlockState> {
    if (pos[0] >> 4) != chunk.x || (pos[2] >> 4) != chunk.z {
        return None;
    }
    let y_off = usize::try_from(pos[1] - min_y).ok()?;
    if y_off >= gen_height {
        return None;
    }
    let lx = (pos[0] & 15) as usize;
    let lz = (pos[2] & 15) as usize;
    center_blocks
        .get((lx + (lz << 4)) * gen_height + y_off)
        .copied()
}

fn resolve_block_entity_id(state: VanillaBlockState) -> Option<(BlockEntityTypeId, &'static str)> {
    let block_id = blocks::state_to_block(state)?;
    let name = blocks::block_meta(block_id)?.name;
    let (be_key, full_id) = match name {
        "barrel" => ("barrel", "minecraft:barrel"),
        "dispenser" => ("dispenser", "minecraft:dispenser"),
        "dropper" => ("dropper", "minecraft:dropper"),
        "decorated_pot" => ("decorated_pot", "minecraft:decorated_pot"),
        "trapped_chest" => ("trapped_chest", "minecraft:trapped_chest"),
        "furnace" => ("furnace", "minecraft:furnace"),
        "blast_furnace" => ("blast_furnace", "minecraft:blast_furnace"),
        "smoker" => ("smoker", "minecraft:smoker"),
        "hopper" => ("hopper", "minecraft:hopper"),
        "campfire" | "soul_campfire" => ("campfire", "minecraft:campfire"),
        "chiseled_bookshelf" => ("chiseled_bookshelf", "minecraft:chiseled_bookshelf"),
        "suspicious_sand" | "suspicious_gravel" | "brushable_block" => {
            ("brushable_block", "minecraft:brushable_block")
        }
        "trial_spawner" => ("trial_spawner", "minecraft:trial_spawner"),
        "vault" => ("vault", "minecraft:vault"),
        "spawner" => ("mob_spawner", "minecraft:mob_spawner"),
        "ender_chest" => ("ender_chest", "minecraft:ender_chest"),
        "lectern" => ("lectern", "minecraft:lectern"),
        "brewing_stand" => ("brewing_stand", "minecraft:brewing_stand"),
        "jukebox" => ("jukebox", "minecraft:jukebox"),
        "chest" => ("chest", "minecraft:chest"),
        other if other == "shulker_box" || other.ends_with("_shulker_box") => {
            ("shulker_box", "minecraft:shulker_box")
        }
        _ => return None,
    };
    let be_type = blocks::block_entity_type_from_name(be_key)?;
    Some((be_type, full_id))
}

fn build_block_entities_for_chunk(
    chunk: ChunkPos,
    min_y: i32,
    gen_height: usize,
    center_blocks: &[VanillaBlockState],
    loot_chests: &[PlacedLootChestMeta],
    spawners: &[PlacedSpawnerMeta],
    structure_bes: &[PlacedBlockEntityMeta],
) -> Vec<BlockEntityRecord> {
    let mut out = Vec::new();
    let chest_be = blocks::block_entity_type_from_name("chest").unwrap_or(BlockEntityTypeId(1));
    let spawner_be =
        blocks::block_entity_type_from_name("mob_spawner").unwrap_or(BlockEntityTypeId(9));

    for lc in loot_chests {
        let actual_st = chunk_block_at(chunk, min_y, gen_height, center_blocks, lc.pos)
            .unwrap_or(VanillaBlockState::AIR);
        let (be_type, be_id) =
            resolve_block_entity_id(actual_st).unwrap_or((chest_be, "minecraft:chest"));
        let mut nbt = Vec::with_capacity(96);
        nbt.push(0x0a);
        nbt_string(&mut nbt, "id", be_id);
        nbt_int(&mut nbt, "x", lc.pos[0]);
        nbt_int(&mut nbt, "y", lc.pos[1]);
        nbt_int(&mut nbt, "z", lc.pos[2]);
        nbt_string(&mut nbt, "LootTable", lc.loot_table);
        nbt_long(&mut nbt, "LootTableSeed", lc.seed);
        nbt.push(0x00);
        out.push(BlockEntityRecord {
            pos: BlockPos {
                x: lc.pos[0],
                y: lc.pos[1],
                z: lc.pos[2],
            },
            be_type,
            nbt_payload: nbt,
        });
    }
    for sp in spawners {
        let mut nbt = Vec::with_capacity(96);
        nbt.push(0x0a);
        nbt_string(&mut nbt, "id", "minecraft:mob_spawner");
        nbt_int(&mut nbt, "x", sp.pos[0]);
        nbt_int(&mut nbt, "y", sp.pos[1]);
        nbt_int(&mut nbt, "z", sp.pos[2]);
        nbt.push(0x0a);
        push_nbt_str_bytes(&mut nbt, "SpawnData");
        nbt.push(0x0a);
        push_nbt_str_bytes(&mut nbt, "entity");
        nbt_string(&mut nbt, "id", sp.entity_id);
        nbt.push(0x00);
        nbt.push(0x00);
        nbt.push(0x00);
        out.push(BlockEntityRecord {
            pos: BlockPos {
                x: sp.pos[0],
                y: sp.pos[1],
                z: sp.pos[2],
            },
            be_type: spawner_be,
            nbt_payload: nbt,
        });
    }
    for meta in structure_bes {
        let pos = BlockPos {
            x: meta.pos[0],
            y: meta.pos[1],
            z: meta.pos[2],
        };
        if out.iter().any(|existing| existing.pos == pos) {
            continue;
        }
        let actual_st = chunk_block_at(chunk, min_y, gen_height, center_blocks, meta.pos)
            .filter(|&st| !blocks::is_air(st))
            .unwrap_or(meta.block_state);
        let resolved = match meta.data_marker {
            "minecraft:trial_spawner" => blocks::block_entity_type_from_name("trial_spawner")
                .map(|id| (id, "minecraft:trial_spawner")),
            "minecraft:vault" => {
                blocks::block_entity_type_from_name("vault").map(|id| (id, "minecraft:vault"))
            }
            _ => resolve_block_entity_id(actual_st),
        };
        let Some((be_type, be_id)) = resolved else {
            continue;
        };
        let mut nbt = Vec::with_capacity(64);
        nbt.push(0x0a);
        nbt_string(&mut nbt, "id", be_id);
        nbt_int(&mut nbt, "x", meta.pos[0]);
        nbt_int(&mut nbt, "y", meta.pos[1]);
        nbt_int(&mut nbt, "z", meta.pos[2]);
        nbt.push(0x00);
        out.push(BlockEntityRecord {
            pos,
            be_type,
            nbt_payload: nbt,
        });
    }
    out
}

#[inline]
fn is_water_or_river_biome(b: BiomeId) -> bool {
    matches!(
        b,
        BIOME_OCEAN
            | BIOME_DEEP_OCEAN
            | BIOME_WARM_OCEAN
            | BIOME_LUKEWARM_OCEAN
            | BIOME_DEEP_LUKEWARM_OCEAN
            | BIOME_COLD_OCEAN
            | BIOME_DEEP_COLD_OCEAN
            | BIOME_FROZEN_OCEAN
            | BIOME_DEEP_FROZEN_OCEAN
            | BIOME_RIVER
            | BIOME_FROZEN_RIVER
    )
}

/// Deterministic safe Overworld spawn finder (`find_dry_spawn_column(seed)`):
/// searches spirally from `(0, 0)` for a dry solid surface column above sea level (`y >= 63`)
/// in a non-ocean/non-river biome, returning the feet `BlockPos` (`y` of the air block above ground).
pub fn find_dry_spawn_column(seed: i64) -> BlockPos {
    let Ok(mut chunk_gen) = VanillaChunkGenerator::new(DimensionId::Overworld, seed) else {
        return BlockPos { x: 0, y: 64, z: 0 };
    };
    let mut ctx = SamplerContext::cached();

    // Check spiral of chunks around origin
    for ring in 0_i32..=16 {
        for dz in -ring..=ring {
            for dx in -ring..=ring {
                if dx.abs().max(dz.abs()) != ring {
                    continue;
                }
                let bx = (dx << 4) + 8;
                let bz = (dz << 4) + 8;
                let surf = chunk_gen.preliminary_surface_y(bx, bz);
                if surf < 62 {
                    continue;
                }
                let qx = quart_from_block(bx);
                let qz = quart_from_block(bz);
                let qy = quart_from_block(surf);
                let biome =
                    chunk_gen
                        .biome_source
                        .biome_at_quart(&chunk_gen.router, &mut ctx, qx, qy, qz);
                if is_water_or_river_biome(biome) {
                    continue;
                }
                // Generate chunk and verify exact dry solid column
                if let Ok(chunk) = chunk_gen
                    .generate_chunk_to_status(ChunkPos { x: dx, z: dz }, ChunkStatus::Carvers)
                {
                    let dim_h = usize::from(chunk.geometry.height);
                    let min_y = chunk.geometry.min_y;
                    for lx in [8_usize, 4, 12] {
                        for lz in [8_usize, 4, 12] {
                            let col = (lx + (lz << 4)) * dim_h;
                            for y in (63..250).rev() {
                                let idx = col + (y - min_y) as usize;
                                let st = chunk.blocks_y_fast[idx];
                                if !blocks::is_air(st) {
                                    if blocks::fluid_at(st).is_none()
                                        && blocks::blocks_motion(st)
                                        && blocks::is_air(chunk.blocks_y_fast[idx + 1])
                                        && blocks::is_air(chunk.blocks_y_fast[idx + 2])
                                    {
                                        return BlockPos {
                                            x: (dx << 4) + lx as i32,
                                            y: y + 1,
                                            z: (dz << 4) + lz as i32,
                                        };
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    BlockPos { x: 8, y: 64, z: 8 }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(test)]
const TIMERS: usize = 82 + crate::vanilla_features::PLACED_FEATURE_COUNT;
#[cfg(test)]
static PROFILE: [(AtomicU64, AtomicU64); TIMERS] =
    [const { (AtomicU64::new(0), AtomicU64::new(0)) }; TIMERS];

#[cfg(test)]
pub(crate) fn record(i: usize, start: std::time::Instant) {
    PROFILE[i]
        .0
        .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
    PROFILE[i].1.fetch_add(1, Ordering::Relaxed);
}

#[cfg(test)]
pub(crate) fn print_profile() {
    let labels = [
        "structure",
        "climate",
        "climategrid",
        "mask",
        "aquiferinit",
        "noise",
        "surface",
        "carve",
        "snapshot",
        "entities",
        "pack",
        "unpack",
        "window",
        "region",
        "features",
        "writes",
        "flora",
        "wait",
        "blended",
        "noise3d",
        "aquifer",
        "coarse",
        "interpolate",
        "caves",
        "heights",
        "compile",
        "prelim",
        "apply",
        "ore",
        "step0",
        "step1",
        "step2",
        "step3",
        "step4",
        "step5",
        "step6",
        "step7",
        "step8",
        "step9",
        "step10",
        "worker",
        "helper",
        "stage",
        "initialize",
        "seed",
        "sky",
        "block",
        "publish",
        "fluid",
        "scalar_surface",
        "ice",
        "cuts",
        "probe",
        "spheres",
        "inside",
        "place_vein",
        "slow_axis",
        "fast_axis",
        "replay",
        "probe_halo",
        "patch",
        "init_climate",
        "set_biomes",
        "all_cells",
        "reuse_window",
        "aux_plan",
        "deep",
        "top",
        "simple",
        "only",
        "source_build",
        "source_walk",
        "compress_mask",
        "carver_channel",
        "scan_any",
        "scan_special",
        "band",
        "str_bio",
        "str_height",
        "str_compute",
        "str_built",
        "str_jig",
    ];
    let labels = labels
        .into_iter()
        .chain(crate::vanilla_features::PlacedFeatureId::ALL.map(|p| p.name()));
    for (idx, ((ns, calls), label)) in PROFILE.iter().zip(labels).enumerate() {
        let ms = ns.swap(0, Ordering::Relaxed) / 1_000_000;
        let count = calls.swap(0, Ordering::Relaxed);
        if idx < 82 || ms > 0 {
            eprintln!("cpu_profile {label} {ms}ms count={count}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_biomes::{BIOME_THE_END, BIOME_THE_VOID, BiomeDimension, biome_meta};
    use crate::vanilla_features::{
        ConfiguredFeatureId, WorldGenRegion, WorldgenRandom, place_named_configured_feature,
    };

    #[test]
    fn packed_lanes_preserve_runs_at_boundaries() {
        for count in [0_usize, 1, 15, 16, 23, 1024, 384 * 256] {
            for length in [1, 7, 16, 17, 127, 384, 4096] {
                let blocks: Vec<_> = (0..count)
                    .map(|i| VanillaBlockState((i / length % 3) as u32))
                    .collect();
                let expected: Vec<_> = blocks
                    .chunk_by(|a, b| a == b)
                    .map(|run| (run[0], run.len() as u32))
                    .collect();
                let packed = PackedProtos::encode(&blocks);
                assert_eq!(&*packed, &expected[..]);
            }
        }
    }

    #[test]
    fn staged_dense_sections_match_sparse_restore() -> Result<(), crate::SnapshotError> {
        let pos = ChunkPos { x: -2, z: 5 };
        for geometry in [DimensionGeometry::OVERWORLD, DimensionGeometry::NETHER] {
            let height = usize::from(geometry.height);
            let mut states = vec![BLOCK_AIR; height * 256];
            for (column, cells) in states.chunks_exact_mut(height).enumerate() {
                cells[16..32].fill(BLOCK_STONE);
                for (band, colors) in [2, 15, 16, 31, 255, 256, 257].into_iter().enumerate() {
                    for y in 0..16 {
                        let i = column * 16 + y;
                        if !i.is_multiple_of(7) {
                            cells[32 + band * 16 + y] = VanillaBlockState(1 + (i % colors) as u32);
                        }
                    }
                }
            }
            let snapshot = build_snapshot(pos, geometry, &states);
            let mut sparse = crate::ChunkStore::new_with_geometry(
                geometry,
                BlockState(0),
                1,
                snapshot.entries.len(),
            );
            let mut dense = sparse.clone();
            sparse.restore_chunk(&snapshot)?;
            assert!(dense.stage_terrain(pos, &states[1..]).is_err());
            assert!(!dense.is_loaded(pos));
            dense.stage_terrain(pos, &states)?;
            assert!(dense.stage_terrain(pos, &states).is_err());
            assert!(sparse.chunk_section_views(pos) == dense.chunk_section_views(pos));
            assert!(sparse.snapshot_chunk(pos) == dense.snapshot_chunk(pos));

            let mut small = crate::ChunkStore::new_with_geometry(
                geometry,
                BlockState(0),
                1,
                snapshot.entries.len() - 1,
            );
            assert!(small.stage_terrain(pos, &states).is_err());
            assert!(!small.is_loaded(pos));
        }
        Ok(())
    }

    #[test]
    #[ignore = "release benchmark for an unexplored 25x25 view"]
    fn profile_unexplored() -> Result<(), GeneratorError> {
        for parallel in [false, true] {
            let mut generator = VanillaChunkGenerator::new(DimensionId::Overworld, 0)?;
            let helper = if parallel {
                Some(CarveWorker::new().ok_or(GeneratorError::TerrainHelperStopped)?)
            } else {
                None
            };
            let mut digest = 0_u64;
            let mut samples = Vec::with_capacity(625);
            let start = std::time::Instant::now();
            for z in -312..-287 {
                let mut prepared = Prepared::default();
                for x in 400..425 {
                    let before = std::time::Instant::now();
                    let pos = ChunkPos { x, z };
                    let batch = MAX_STREAM_BATCH as i32;
                    let end = (x + batch - (x - 400) % batch).min(425);
                    let tail = (x + 1..end).map(|x| ChunkPos { x, z }).collect();
                    let worker = helper.as_ref();
                    let chunk =
                        generator.stream_with_lookahead(pos, worker, &tail, &mut prepared)?;
                    samples.push(before.elapsed());
                    for state in &chunk.blocks_y_fast {
                        digest = digest.rotate_left(9).wrapping_add(state.0 as u64);
                    }
                    for id in chunk
                        .biome_sections
                        .iter()
                        .flatten()
                        .chain(chunk.fluid_updates.iter().flatten())
                    {
                        digest = digest.rotate_left(7).wrapping_add(*id as u64);
                    }
                }
            }
            let wall = start.elapsed();
            assert_eq!(digest, 0xe84c_3de1_af08_e007);
            let first = samples[0];
            samples.sort_unstable();
            eprintln!(
                "unexplored parallel={parallel} wall={wall:?} digest={digest:x} first={first:?} p50={:?} p95={:?} max={:?}",
                samples[312], samples[593], samples[624]
            );
            print_profile();
        }
        Ok(())
    }

    #[test]
    fn padded_overworld_climate_matches_every_scalar_channel() -> Result<(), GeneratorError> {
        for (seed, x, z) in [
            (0, 3, 5),
            (-31, -40, -4),
            (7, -1, 26),
            (i64::MIN, 1_874_983, -1_874_956),
        ] {
            let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, seed)?;
            let mut tiles = ClimateTiles::default();
            let pos = ChunkPos { x, z };
            let _ = tiles.padded(&router, pos)?;
            let _ = tiles.padded(&router, ChunkPos { x: x - 32, z })?;
            let points = tiles.padded(&router, pos)?;
            let mut ctx = SamplerContext::cached();
            let mut iter = points
                .into_iter()
                .flat_map(|p| (-16..80).map(move |y| p.at(y)));
            for qz in (z * 4 - 1)..=(z * 4 + 4) {
                for qx in (x * 4 - 1)..=(x * 4 + 4) {
                    for qy in -16..80 {
                        let expected = router.sample_climate_at_quart(&mut ctx, qx, qy, qz);
                        assert_eq!(
                            iter.next().map(|point| point.map(f32::to_bits)),
                            Some(expected.map(f32::to_bits)),
                            "seed {seed} quart ({qx}, {qy}, {qz})"
                        );
                    }
                }
            }
            assert!(iter.next().is_none());
        }
        Ok(())
    }

    #[test]
    fn shared_border_requires_matching_positions_biomes_and_caves() -> Result<(), GeneratorError> {
        let mut east = VanillaChunkGenerator::new(DimensionId::Overworld, 17)?;
        let center = ChunkPos { x: -4, z: 3 };
        east.share_view_border(center.x);
        let mut west = east.without_cache();
        let cache = Arc::clone(&west.overlap);
        assert!(Arc::ptr_eq(&cache, &east.overlap));
        assert!(cache.slot(ChunkPos { x: -8, z: 3 }).is_none());
        assert!(cache.slot(ChunkPos { x: -1, z: 3 }).is_none());
        let slot = cache.slot(center).ok_or(FeatureError::EmptyChunkStorage)?;
        let mut a = east.plan_proto(center)?;
        a.structure_starts.clear();
        let original = a.finish()?;
        let mut b = west.plan_proto(center)?;
        b.structure_starts.clear();
        let (blocks, ticks) = cache
            .load(slot, &b)
            .ok_or(FeatureError::EmptyChunkStorage)?;
        assert!(blocks == original.blocks_y_fast);
        assert_eq!(ticks, original.fluid_updates);
        b.chunk.z += 32;
        assert!(cache.load(slot, &b).is_none());
        b.chunk = center;
        let biome = b.padded_biomes[0];
        b.padded_biomes[0] = BIOME_THE_END;
        assert!(cache.load(slot, &b).is_none());
        b.padded_biomes[0] = biome;
        b.mask = None;
        assert!(cache.load(slot, &b).is_none());
        Ok(())
    }

    #[test]
    fn forked_view_shares_hot_terrain_but_packs_and_decorates_independently()
    -> Result<(), GeneratorError> {
        let mut east = VanillaChunkGenerator::new(DimensionId::Overworld, 0)?;
        let center = ChunkPos { x: 3, z: 5 };
        let border = ChunkPos { x: 2, z: 6 };
        east.generate_chunk_to_status(center, ChunkStatus::Features)?;
        let mut west = east.fork_view();
        let original = &east.proto_cache[&center];
        assert!(Arc::ptr_eq(original, &west.proto_cache[&center]));
        while let Some(pos) = west.proto_order.pop_front() {
            if let Some(data) = west.proto_cache.remove(&pos) {
                west.packed.insert(pos, data);
            }
        }
        assert!(east.proto_cache.contains_key(&center));
        assert!(east.packed.chunks.is_empty());
        let a = east.generate_chunk_to_status(border, ChunkStatus::Features)?;
        let helper = CarveWorker::new().ok_or(GeneratorError::TerrainHelperStopped)?;
        let b = west.generate_streamed_chunk(border, Some(&helper))?;
        assert!(a.blocks_y_fast == b.blocks_y_fast);
        assert_eq!(a.biome_sections, b.biome_sections);
        assert_eq!(a.fluid_updates, b.fluid_updates);
        assert_eq!(a.block_entities, b.block_entities);
        Ok(())
    }

    #[test]
    fn forest_corner_survives_decoration_cache_turnover() -> Result<(), GeneratorError> {
        let mut generator = VanillaChunkGenerator::new(DimensionId::Overworld, 0)?;
        let mut chunks = BTreeMap::new();
        // X=48, Z=95 is one block north of the four-way corner.
        for (x, z) in [(2, 5), (3, 5), (2, 6), (3, 6)] {
            let pos = ChunkPos { x, z };
            let chunk = generator.generate_chunk_to_status(pos, ChunkStatus::Features)?;
            chunks.insert(pos, chunk);
            // Force hot-cache turnover between adjacent requests. This
            // includes sources whose structure plans now need rebuilding.
            while let Some(old) = generator.proto_order.pop_front() {
                if let Some(data) = generator.proto_cache.remove(&old) {
                    generator.packed.insert(old, data);
                }
            }
        }
        let leaves = |x: i32, y: i32, z: i32| {
            let chunk = &chunks[&ChunkPos {
                x: x >> 4,
                z: z >> 4,
            }];
            let column = ((x & 15) + 16 * (z & 15)) as usize;
            let idx =
                column * usize::from(chunk.geometry.height) + (y - chunk.geometry.min_y) as usize;
            blocks::state_to_block(chunk.blocks_y_fast[idx])
                .and_then(blocks::block_meta)
                .is_some_and(|b| b.name.ends_with("_leaves"))
        };
        assert!((66..80).any(|y| (80..112).any(|z| leaves(47, y, z) && leaves(48, y, z))));
        assert!((66..80).any(|y| (32..64).any(|x| leaves(x, y, 95) && leaves(x, y, 96))));
        assert_eq!(
            generator.packed.runs,
            generator
                .packed
                .chunks
                .values()
                .map(|p| p.columns.len())
                .sum::<usize>()
        );
        assert!(!generator.packed.chunks.is_empty());
        // Reverse the request order after all three terrain caches turn
        // over. The planner and noise caches remain warm.
        generator.packed = PackedProtos::default();
        generator.decorations = DecorationCache::default();
        let helper = CarveWorker::new().ok_or(GeneratorError::TerrainHelperStopped)?;
        for (&pos, original) in chunks.iter().rev() {
            let revisited = generator.generate_streamed_chunk(pos, Some(&helper))?;
            assert!(
                original.blocks_y_fast == revisited.blocks_y_fast,
                "terrain changed at {pos:?}"
            );
            assert_eq!(original.biome_sections, revisited.biome_sections);
            assert_eq!(original.fluid_updates, revisited.fluid_updates);
            assert_eq!(original.block_entities, revisited.block_entities);
            assert_eq!(original.loot_chests, revisited.loot_chests);
            assert_eq!(original.spawners, revisited.spawners);
            assert_eq!(original.entities, revisited.entities);
        }
        Ok(())
    }

    #[test]
    fn bubble_columns_stop_at_flowing_water_and_column_boundaries() -> Result<(), &'static str> {
        let water = blocks::default_state_by_name("water").ok_or("water")?;
        let magma = blocks::default_state_by_name("magma_block").ok_or("magma")?;
        let sand = blocks::default_state_by_name("soul_sand").ok_or("sand")?;
        let flowing = blocks::with_property(water, "level", "2").ok_or("level")?;
        let bubble = blocks::default_state_by_name("bubble_column").ok_or("bubble")?;
        let rising = blocks::with_property(bubble, "drag", "false").ok_or("drag")?;
        let mut blocks = [
            magma, water, water, flowing, water, sand, water, magma, water, water,
        ];
        finish_bubble_columns(&mut blocks, 5);
        assert_eq!(
            blocks,
            [
                magma, bubble, bubble, flowing, water, sand, rising, magma, bubble, bubble
            ]
        );
        let mut split = [magma, water, water, water];
        finish_bubble_columns(&mut split, 2);
        assert_eq!(split, [magma, bubble, water, water]);
        Ok(())
    }

    #[test]
    fn finished_chunks_include_neighbor_edits_and_light() -> Result<(), GeneratorError> {
        let mut generator = VanillaChunkGenerator::new(DimensionId::Overworld, -2026)?;
        for (x, z) in [(-1, 0), (-1, 1), (0, 1), (0, 0)] {
            generator.generate_chunk_to_status(ChunkPos { x, z }, ChunkStatus::Features)?;
        }
        let chunk = generator.generate_chunk(ChunkPos { x: 0, z: 0 })?;
        // At (0, -4, 12) lush caves and lukewarm ocean are equidistant.
        // The previous Z sample breaks the tie in favor of the ocean.
        assert_eq!(
            chunk.biome_sections[3][(3 << 4) | (3 << 2)],
            i32::from(crate::vanilla_biomes::BIOME_LUKEWARM_OCEAN.0)
        );
        let height = usize::from(chunk.geometry.height);
        for (x, y, z, name) in [
            (14, -33, 12, "lava"),
            (14, -27, 0, "moss_carpet"),
            (12, -33, 9, "oak_planks"),
        ] {
            let index = (x + z * 16) * height + (y - chunk.geometry.min_y) as usize;
            assert_eq!(
                Some(chunk.blocks_y_fast[index]),
                blocks::default_state_by_name(name)
            );
        }
        let light = chunk
            .light
            .ok_or(GeneratorError::MissingLightChunk(chunk.position))?;
        assert_eq!(light.block_light(14, -33, 11), 14);
        let next = generator.generate_chunk(ChunkPos { x: -1, z: 1 })?;
        let light = next
            .light
            .ok_or(GeneratorError::MissingLightChunk(next.position))?;
        assert_eq!(light.block_light(8, -32, 0), 0);
        Ok(())
    }

    #[test]
    fn overworld_nether_end_chunk_generators_produce_valid_deterministic_chunks()
    -> Result<(), GeneratorError> {
        for dim in [
            DimensionId::Overworld,
            DimensionId::Nether,
            DimensionId::End,
        ] {
            let mut gen_a = VanillaChunkGenerator::new(dim, 12345)?;
            let mut gen_b = VanillaChunkGenerator::new(dim, 12345)?;
            let c_a = gen_a.generate_chunk(ChunkPos { x: 0, z: 0 })?;
            let c_b = gen_b.generate_chunk(ChunkPos { x: 0, z: 0 })?;
            assert_eq!(c_a.geometry, dim.geometry());
            assert_eq!(c_a.status, ChunkStatus::Full);
            assert_eq!(c_a.biome_sections.len(), dim.geometry().section_count);
            assert_eq!(c_a.blocks_y_fast, c_b.blocks_y_fast);
            assert_eq!(c_a.biome_sections, c_b.biome_sections);
            assert!(c_a.light.is_some());

            let dim_h = usize::from(dim.geometry().height);
            assert_eq!(c_a.blocks_y_fast.len(), 16 * 16 * dim_h);
            for &st in &c_a.blocks_y_fast {
                assert!(st.is_valid());
            }
            // Nether & End terrain 0..128 and air-padded 128..256
            if matches!(dim, DimensionId::Nether | DimensionId::End) {
                for x in 0..16 {
                    for z in 0..16 {
                        let base = (x + z * 16) * dim_h;
                        for y in 128..256 {
                            assert_eq!(c_a.blocks_y_fast[base + y], BLOCK_AIR);
                        }
                    }
                }
            }
            if dim == DimensionId::Nether {
                let bedrock =
                    blocks::default_state_by_name("bedrock").unwrap_or(VanillaBlockState::AIR);
                assert_eq!(c_a.blocks_y_fast[0], bedrock);
                assert_eq!(c_a.blocks_y_fast[127], bedrock);
            }
            if dim == DimensionId::End {
                // End central island terrain uses end_stone; exit podium is deferred to EndDragonFight.
                assert!(c_a.blocks_y_fast.contains(&BLOCK_END_STONE));
            }
            // Check biome IDs match dimension
            for sec in &c_a.biome_sections {
                for &bid in sec {
                    let meta = biome_meta(BiomeId(bid as u16))
                        .ok_or(GeneratorError::UnsupportedBiomeConfig)?;
                    let expected_dim = match dim {
                        DimensionId::Overworld => BiomeDimension::Overworld,
                        DimensionId::Nether => BiomeDimension::Nether,
                        DimensionId::End => BiomeDimension::End,
                    };
                    assert_eq!(meta.dimension, expected_dim);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn empty_chunk_receives_light_from_dense_neighbor() -> Result<(), GeneratorError> {
        let mut generator = VanillaChunkGenerator::new(DimensionId::End, 12345)?;
        let center = ChunkPos { x: 0, z: 0 };
        generator.generate_chunk_to_status(center, ChunkStatus::Features)?;
        for proto in generator.proto_cache.values_mut() {
            Arc::make_mut(proto).blocks_y_fast.fill(BLOCK_AIR);
        }
        let east = generator
            .proto_cache
            .get_mut(&ChunkPos { x: 1, z: 0 })
            .ok_or(GeneratorError::Feature(FeatureError::EmptyChunkStorage))?;
        let glowstone = blocks::default_state_by_name("glowstone")
            .ok_or(GeneratorError::UnsupportedBiomeConfig)?;
        // An empty center used to limit each neighbor to just nine entries.
        Arc::make_mut(east).blocks_y_fast[32..48].fill(glowstone);
        let chunk = generator.generate_chunk(center)?;
        assert_eq!(
            chunk.light.map(|light| light.block_light(15, 40, 0)),
            Some(14)
        );
        Ok(())
    }

    #[test]
    fn end_outer_islands_generate_terrain_past_1000_blocks() -> Result<(), GeneratorError> {
        let mut end_gen = VanillaChunkGenerator::new(DimensionId::End, 2026)?;
        let outer = end_gen.generate_chunk(ChunkPos { x: 70, z: 0 })?;
        assert!(
            outer
                .biome_sections
                .iter()
                .flatten()
                .any(|&b| BiomeId(b as u16) != BIOME_THE_END && BiomeId(b as u16) != BIOME_THE_VOID)
        );
        Ok(())
    }

    #[test]
    fn find_dry_spawn_column_is_deterministic_and_dry() {
        let s1 = find_dry_spawn_column(7777);
        let s2 = find_dry_spawn_column(7777);
        assert_eq!(s1, s2);
        assert!(s1.y >= 63);
    }

    #[test]
    fn generated_chunk_retains_brushable_block_entities_from_region() -> Result<(), GeneratorError>
    {
        use crate::vanilla_biomes::BIOME_DESERT;
        use crate::vanilla_features::WorldGenRegion;

        let generator = VanillaChunkGenerator::new(DimensionId::Overworld, 5150)?;
        let chunk = ChunkPos { x: 0, z: 0 };
        let mut region = StagedChunkRegion::new_filled(
            5150,
            chunk,
            generator.gen_min_y,
            generator.gen_height,
            generator.sea_level,
            BLOCK_AIR,
            BIOME_DESERT,
        )?;
        let stone = blocks::default_state_by_name("minecraft:stone").unwrap_or(BLOCK_STONE);
        let sand = blocks::default_state_by_name("minecraft:sand").unwrap_or(BLOCK_STONE);
        for x in -16..32 {
            for z in -16..32 {
                for y in -64..=62 {
                    let _ = region.set_block(x, y, z, stone);
                }
                let _ = region.set_block(x, 63, z, sand);
            }
        }
        let mut rng = WorldgenRandom::new_xoroshiro(5150);
        assert!(place_named_configured_feature(
            ConfiguredFeatureId::DesertWell,
            &mut region,
            &mut rng,
            [8, 64, 8]
        ));
        let brushable_be = blocks::block_entity_type_from_name("minecraft:brushable_block")
            .ok_or(GeneratorError::UnsupportedBiomeConfig)?;

        // Inject an out-of-chunk record and a duplicate-position record to verify center filtering & dedup.
        let expected_in_chunk: Vec<BlockPos> = region
            .block_entities()
            .iter()
            .filter(|r| (0..16).contains(&r.pos.x) && (0..16).contains(&r.pos.z))
            .map(|r| r.pos)
            .collect();
        assert!(!expected_in_chunk.is_empty());
        region.set_block_entity(BlockEntityRecord {
            pos: expected_in_chunk[0],
            be_type: brushable_be,
            nbt_payload: vec![0x0a, 0x00],
        });
        region.set_block_entity(BlockEntityRecord {
            pos: BlockPos { x: -1, y: 63, z: 8 },
            be_type: brushable_be,
            nbt_payload: vec![0x0a, 0x00],
        });

        let generated = generator.finalize_decorated_chunk(
            chunk,
            ChunkStatus::Full,
            vec![[BIOME_DESERT.0 as i32; 64]; generator.geometry.section_count],
            Vec::new(),
            &region,
            Vec::new(),
            Vec::new(),
        );
        assert!(
            generated
                .block_entities
                .iter()
                .any(|be| be.be_type == brushable_be),
            "GeneratedChunk::block_entities must retain brushable_block entities"
        );
        assert!(
            generated
                .block_entities
                .iter()
                .all(|be| (0..16).contains(&be.pos.x) && (0..16).contains(&be.pos.z))
        );
        assert_eq!(
            generated
                .block_entities
                .iter()
                .filter(|be| be.pos == expected_in_chunk[0])
                .count(),
            1
        );
        Ok(())
    }

    #[test]
    fn block_entities_match_underlying_container_and_marker_types() -> Result<(), GeneratorError> {
        let chunk = ChunkPos { x: 0, z: 0 };
        let min_y = -64_i32;
        let gen_height = 384_usize;
        let mut center_blocks = vec![BLOCK_AIR; 16 * 16 * gen_height];

        let set_at = |buf: &mut [VanillaBlockState], x: i32, y: i32, z: i32, name: &str| {
            let st = blocks::default_state_by_name(name).unwrap_or(BLOCK_AIR);
            let idx = ((x as usize) + ((z as usize) << 4)) * gen_height + ((y - min_y) as usize);
            buf[idx] = st;
            st
        };

        set_at(&mut center_blocks, 1, 64, 1, "barrel");
        set_at(&mut center_blocks, 2, 64, 2, "dispenser");
        set_at(&mut center_blocks, 3, 64, 3, "decorated_pot");
        set_at(&mut center_blocks, 4, 64, 4, "trapped_chest");
        let furnace_st = set_at(&mut center_blocks, 5, 64, 5, "furnace");
        let trial_st = set_at(&mut center_blocks, 6, 64, 6, "trial_spawner");
        let vault_st = set_at(&mut center_blocks, 7, 64, 7, "vault");

        let loot = vec![
            PlacedLootChestMeta {
                pos: [1, 64, 1],
                loot_table: "minecraft:chests/village/village_armorer",
                seed: 1,
            },
            PlacedLootChestMeta {
                pos: [2, 64, 2],
                loot_table: "minecraft:chests/jungle_temple_dispenser",
                seed: 2,
            },
            PlacedLootChestMeta {
                pos: [3, 64, 3],
                loot_table: "minecraft:pots/trial_chambers/corridor",
                seed: 3,
            },
            PlacedLootChestMeta {
                pos: [4, 64, 4],
                loot_table: "minecraft:chests/ancient_city",
                seed: 4,
            },
        ];
        let extra_bes = vec![
            PlacedBlockEntityMeta {
                pos: [5, 64, 5],
                block_state: furnace_st,
                data_marker: "",
            },
            PlacedBlockEntityMeta {
                pos: [6, 64, 6],
                block_state: trial_st,
                data_marker: "minecraft:trial_spawner",
            },
            PlacedBlockEntityMeta {
                pos: [7, 64, 7],
                block_state: vault_st,
                data_marker: "minecraft:vault",
            },
        ];

        let bes = build_block_entities_for_chunk(
            chunk,
            min_y,
            gen_height,
            &center_blocks,
            &loot,
            &[],
            &extra_bes,
        );
        assert_eq!(bes.len(), 7);
        let expect_types = [
            "barrel",
            "dispenser",
            "decorated_pot",
            "trapped_chest",
            "furnace",
            "trial_spawner",
            "vault",
        ];
        for (rec, expected) in bes.iter().zip(expect_types) {
            let expected_id = blocks::block_entity_type_from_name(expected)
                .ok_or(GeneratorError::UnsupportedBiomeConfig)?;
            assert_eq!(rec.be_type, expected_id);
            let expected_str = format!("minecraft:{expected}");
            assert!(
                rec.nbt_payload
                    .windows(expected_str.len())
                    .any(|w| w == expected_str.as_bytes()),
                "NBT missing {expected_str}"
            );
        }
        Ok(())
    }

    #[test]
    fn cross_chunk_decoration_propagates_neighbor_features_into_center()
    -> Result<(), GeneratorError> {
        let mut overworld_gen = VanillaChunkGenerator::new(DimensionId::Overworld, 12345)?;
        let c0 = overworld_gen
            .generate_chunk_to_status(ChunkPos { x: 0, z: 0 }, ChunkStatus::Features)?;
        let c1 = overworld_gen
            .generate_chunk_to_status(ChunkPos { x: 1, z: 0 }, ChunkStatus::Features)?;
        assert_eq!(c0.blocks_y_fast.len(), 16 * 16 * 384);
        assert_eq!(c1.blocks_y_fast.len(), 16 * 16 * 384);

        // Verify EndPodiumInactive places bedrock rim across (-1, 0) / (0, 0) in a 3x3 StagedChunkRegion,
        // while VanillaChunkGenerator defers End podium placement to EndDragonFight.
        let mut end_reg = StagedChunkRegion::new_filled(
            999,
            ChunkPos { x: 0, z: 0 },
            0,
            128,
            0,
            BLOCK_AIR,
            crate::vanilla_biomes::BIOME_THE_END,
        )?;
        let mut rng = WorldgenRandom::new_xoroshiro(999);
        assert!(place_named_configured_feature(
            ConfiguredFeatureId::EndPodiumInactive,
            &mut end_reg,
            &mut rng,
            [0, 64, 0],
        ));
        let bedrock = blocks::default_state_by_name("bedrock").unwrap_or(BLOCK_AIR);
        assert_eq!(end_reg.get_block(-1, 63, 0), bedrock);
        assert_eq!(end_reg.get_block(-3, 64, 0), bedrock);
        assert_eq!(end_reg.get_block(0, 64, 0), bedrock);

        let mut end_gen = VanillaChunkGenerator::new(DimensionId::End, 999)?;
        let end_c0 =
            end_gen.generate_chunk_to_status(ChunkPos { x: 0, z: 0 }, ChunkStatus::Features)?;
        let end_cm1 =
            end_gen.generate_chunk_to_status(ChunkPos { x: -1, z: 0 }, ChunkStatus::Features)?;
        assert!(!end_c0.blocks_y_fast.is_empty());
        assert!(!end_cm1.blocks_y_fast.is_empty());
        Ok(())
    }
}
