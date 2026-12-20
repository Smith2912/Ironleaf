//! MC 26.3 (`70d65961` / `2b0e90a6`) Phase B feature placement:
//! - Deterministic `WorldgenRandom` chunk decoration & feature seeding (`Xoroshiro128PlusPlus`)
//! - Bounded `3x3` `StagedChunkRegion` (`WorldGenRegion`) preventing cascading chunkgen
//! - All 18 `PlacementModifier` types (`15` standard + `3` inline) across all `273` `PlacedFeature`s
//! - All `47` (`58` total with inline) `Feature` types across all `240` `ConfiguredFeature`s
//! - Per-biome feature tables for all `67` biomes x `11` `GenerationStep.Decoration` steps.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use ironleaf_model::{
    BIOME_COUNT, BiomeId, BlockEntityRecord, BlockId, ChunkPos, FluidId, VanillaBlockState, blocks,
};

use crate::vanilla_biomes::{BiomeDimension, BiomeManager, biome_meta};
use crate::vanilla_noise_defs::{
    LegacyRandomSource, NoiseKey, NormalNoiseDef, NormalNoiseSampler, SimplexNoise, VanillaRandom,
};
use crate::vanilla_structures::{
    BoundingBox, RegionStructureSink, StructureMetadataBuffer, StructureStart,
    place_structure_start_with_rng, structures_for_step,
};

mod data_features;
mod data_placed;
mod data_trees;
mod placers;
mod sapling;
pub use sapling::grow_sapling;
mod tags_and_bsps;

pub use data_features::{
    CONFIGURED_FEATURE_COUNT, CONFIGURED_FEATURE_NAMES, ConfiguredFeatureId, StaticFeature,
};
pub use data_placed::{
    PLACED_FEATURE_COUNT, PLACED_FEATURE_NAMES, PlacedFeatureId, PlacedRef,
    StaticPlacementModifier, biome_features_for_step,
};
pub use data_trees::{FallenTreeConfig, TreeConfig};
pub use tags_and_bsps::{
    BLOCK_TAG_COUNT, BlockTagId, NAMED_BSP_COUNT, NamedBspId, StaticBlockPredicate, StaticBsp,
    StaticRuleTest, block_in_tag, tag_block_ids,
};

// ---------------------------------------------------------------------------
// Core Geometry, Anchors, Steps, and Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Direction {
    pub const ALL: [Self; 6] = [
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];
    pub const HORIZONTAL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];

    #[inline]
    pub const fn step(self) -> [i32; 3] {
        match self {
            Self::Down => [0, -1, 0],
            Self::Up => [0, 1, 0],
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::East => [1, 0, 0],
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }

    #[inline]
    pub const fn clockwise(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
            other => other,
        }
    }

    #[inline]
    pub const fn counter_clockwise(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
            Self::East => Self::North,
            other => other,
        }
    }

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }

    #[inline]
    pub const fn axis_str(self) -> &'static str {
        match self {
            Self::Down | Self::Up => "y",
            Self::North | Self::South => "z",
            Self::West | Self::East => "x",
        }
    }

    #[inline]
    pub fn random(rng: &mut WorldgenRandom) -> Self {
        Self::ALL[rng.next_int_bound(6) as usize]
    }

    #[inline]
    pub fn random_horizontal(rng: &mut WorldgenRandom) -> Self {
        Self::HORIZONTAL[rng.next_int_bound(4) as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VerticalAnchor {
    Absolute(i32),
    AboveBottom(i32),
    BelowTop(i32),
    RelativeToSeaLevel(i32),
}

impl VerticalAnchor {
    #[inline]
    pub const fn resolve_y(self, min_y: i32, height: i32, sea_level: i32) -> i32 {
        match self {
            Self::Absolute(y) => y,
            Self::AboveBottom(offset) => min_y + offset,
            Self::BelowTop(offset) => min_y + height - 1 - offset,
            Self::RelativeToSeaLevel(offset) => sea_level + offset,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HeightmapType {
    WorldSurface,
    WorldSurfaceWg,
    OceanFloor,
    OceanFloorWg,
    MotionBlocking,
    MotionBlockingNoLeaves,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum GenerationStep {
    RawGeneration = 0,
    Lakes = 1,
    LocalModifications = 2,
    UndergroundStructures = 3,
    SurfaceStructures = 4,
    Strongholds = 5,
    UndergroundOres = 6,
    UndergroundDecoration = 7,
    FluidSprings = 8,
    VegetalDecoration = 9,
    TopLayerModification = 10,
}

impl GenerationStep {
    pub const COUNT: usize = 11;
    pub const ALL: [Self; Self::COUNT] = [
        Self::RawGeneration,
        Self::Lakes,
        Self::LocalModifications,
        Self::UndergroundStructures,
        Self::SurfaceStructures,
        Self::Strongholds,
        Self::UndergroundOres,
        Self::UndergroundDecoration,
        Self::FluidSprings,
        Self::VegetalDecoration,
        Self::TopLayerModification,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureError {
    EmptyChunkStorage,
    InvalidChunkDimensions,
}

impl std::fmt::Display for FeatureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyChunkStorage => write!(f, "chunk storage buffer is empty"),
            Self::InvalidChunkDimensions => {
                write!(
                    f,
                    "invalid height or buffer length for 3x3 staged chunk region"
                )
            }
        }
    }
}

impl std::error::Error for FeatureError {}

// ---------------------------------------------------------------------------
// WorldgenRandom (`WorldgenRandom.java` + `Xoroshiro128PlusPlus`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct WorldgenRandom {
    inner: VanillaRandom,
    next_next_gaussian: f64,
    have_next_next_gaussian: bool,
}

impl WorldgenRandom {
    #[inline]
    pub fn new_xoroshiro(seed: i64) -> Self {
        Self {
            inner: VanillaRandom::from_seed(seed, false),
            next_next_gaussian: 0.0,
            have_next_next_gaussian: false,
        }
    }

    #[inline]
    pub fn new_legacy(seed: i64) -> Self {
        Self {
            inner: VanillaRandom::Legacy(LegacyRandomSource::new(seed)),
            next_next_gaussian: 0.0,
            have_next_next_gaussian: false,
        }
    }

    #[inline]
    pub fn as_vanilla(&mut self) -> VanillaRandom {
        self.inner
    }

    #[inline]
    pub fn set_seed(&mut self, seed: i64) {
        let legacy = matches!(self.inner, VanillaRandom::Legacy(_));
        self.inner = VanillaRandom::from_seed(seed, legacy);
        self.have_next_next_gaussian = false;
    }

    /// Java `WorldgenRandom.next(int bits)` (`WorldgenRandom.java:31-40`).
    #[inline]
    pub fn next_bits(&mut self, bits: u32) -> i32 {
        if bits == 0 {
            return 0;
        }
        let bits = bits.min(32);
        match &mut self.inner {
            VanillaRandom::Legacy(rng) => rng.next(bits),
            VanillaRandom::Xoroshiro(rng) => (rng.next_u64() >> (64 - bits)) as u32 as i32,
        }
    }

    /// Exact `WorldgenRandom.setDecorationSeed(worldSeed, minBlockX, minBlockZ)`.
    pub fn set_decoration_seed(
        &mut self,
        world_seed: i64,
        min_block_x: i32,
        min_block_z: i32,
    ) -> i64 {
        self.set_seed(world_seed);
        let x_scale = self.next_long() | 1;
        let z_scale = self.next_long() | 1;
        let result = i64::from(min_block_x)
            .wrapping_mul(x_scale)
            .wrapping_add(i64::from(min_block_z).wrapping_mul(z_scale))
            ^ world_seed;
        self.set_seed(result);
        result
    }

    /// Exact `WorldgenRandom.setFeatureSeed(decorationSeed, featureIndex, step)`.
    #[inline]
    pub fn set_feature_seed(&mut self, decoration_seed: i64, feature_index: usize, step: usize) {
        let seed = decoration_seed
            .wrapping_add(feature_index as i64)
            .wrapping_add(10_000_i64 * (step as i64));
        self.set_seed(seed);
    }

    #[inline]
    pub fn next_int(&mut self) -> i32 {
        self.next_bits(32)
    }

    #[inline]
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        if (bound & bound.wrapping_sub(1)) == 0 {
            return ((i64::from(bound) * i64::from(self.next_bits(31))) >> 31) as i32;
        }
        for _ in 0..1024 {
            let sample = self.next_bits(31);
            let modulo = sample % bound;
            if sample.wrapping_sub(modulo).wrapping_add(bound - 1) >= 0 {
                return modulo;
            }
        }
        0
    }

    #[inline]
    pub fn next_int_between_inclusive(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            min
        } else {
            self.next_int_bound(max - min + 1) + min
        }
    }

    #[inline]
    pub fn next_bool(&mut self) -> bool {
        self.next_bits(1) != 0
    }

    #[inline]
    pub fn next_long(&mut self) -> i64 {
        let upper = self.next_bits(32);
        let lower = self.next_bits(32);
        (i64::from(upper) << 32).wrapping_add(i64::from(lower))
    }

    #[inline]
    pub fn next_float(&mut self) -> f32 {
        (self.next_bits(24) as f32) * 5.960_464_5e-8_f32
    }

    #[inline]
    pub fn next_double(&mut self) -> f64 {
        let upper = self.next_bits(26);
        let lower = self.next_bits(27);
        let combined = (i64::from(upper) << 27) + i64::from(lower);
        (combined as f64) * 1.110_223_024_625_156_5e-16_f64
    }

    /// Exact `MarsagliaPolarGaussian.nextGaussian()`.
    #[inline]
    pub fn next_gaussian(&mut self) -> f64 {
        if self.have_next_next_gaussian {
            self.have_next_next_gaussian = false;
            return self.next_next_gaussian;
        }
        loop {
            let x = 2.0 * self.next_double() - 1.0;
            let y = 2.0 * self.next_double() - 1.0;
            let radius_squared = x * x + y * y;
            if radius_squared < 1.0 && radius_squared != 0.0 {
                let multiplier = (-2.0 * radius_squared.ln() / radius_squared).sqrt();
                self.next_next_gaussian = y * multiplier;
                self.have_next_next_gaussian = true;
                return x * multiplier;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Metadata Records (Spawners, Loot Chests, Scheduled Ticks) & WorldGenRegion
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpawnerEntity {
    Skeleton,
    Zombie,
    Spider,
    CaveSpider,
    Silverfish,
    Blaze,
    MagmaCube,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LootTableId {
    SimpleDungeon,
    SpawnBonusChest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduledTick {
    pub pos: [i32; 3],
    pub state: VanillaBlockState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedSpawner {
    pub pos: [i32; 3],
    pub entity: SpawnerEntity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedLootChest {
    pub pos: [i32; 3],
    pub loot_table: LootTableId,
    pub seed: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedEntityMeta {
    pub pos: [f64; 3],
    pub entity_id: &'static str,
    pub yaw: f32,
    pub pitch: f32,
    pub item: Option<&'static str>,
    pub persistent: bool,
}

/// Bounded read/write view restricted to a `3x3` staged chunk window around `center_chunk()`.
/// Prevents cascading chunk generation during decoration.
pub trait WorldGenRegion {
    fn world_seed(&self) -> i64;
    fn min_y(&self) -> i32;
    fn height(&self) -> usize;
    fn sea_level(&self) -> i32;
    fn center_chunk(&self) -> ChunkPos;

    /// Optional direct access when this region is exactly the staged window.
    /// Adapters with different read or write semantics keep the default.
    fn staged_window(&mut self) -> Option<&mut StagedChunkRegion> {
        None
    }

    #[inline]
    fn max_y(&self) -> i32 {
        self.min_y() + (self.height() as i32) - 1
    }

    #[inline]
    fn in_bounds(&self, x: i32, y: i32, z: i32) -> bool {
        if y < self.min_y() || y > self.max_y() {
            return false;
        }
        let center = self.center_chunk();
        let cx = x >> 4;
        let cz = z >> 4;
        (cx - center.x).abs() <= 1 && (cz - center.z).abs() <= 1
    }

    fn get_block(&self, x: i32, y: i32, z: i32) -> VanillaBlockState;

    /// Preserve the distinction between an air block and a missing neighbor.
    fn block_in_bounds(&self, x: i32, y: i32, z: i32) -> Option<VanillaBlockState> {
        self.in_bounds(x, y, z).then(|| self.get_block(x, y, z))
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState) -> bool;
    fn get_biome(&self, x: i32, y: i32, z: i32) -> BiomeId;
    fn get_height(&self, kind: HeightmapType, x: i32, z: i32) -> i32;

    /// Inclusive upper bound on all OceanFloorWg probes.
    fn ocean_floor_ceiling(&self) -> i32 {
        i32::MAX
    }

    fn schedule_tick(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState);
    fn set_spawner(&mut self, x: i32, y: i32, z: i32, entity: SpawnerEntity);
    fn set_loot_chest(&mut self, x: i32, y: i32, z: i32, loot_table: LootTableId, seed: i64);
    fn set_block_entity(&mut self, _record: BlockEntityRecord) {}
    fn add_entity(&mut self, _entity: PlacedEntityMeta) {}

    /// Collects distinct biomes across all 4x4x4 quart sections of the `3x3` chunk neighborhood
    /// around `center` (`ChunkPos.rangeClosed(center, 1)`), matching `ChunkGenerator.applyBiomeDecoration`.
    fn collect_biomes_in_3x3(&self, center: ChunkPos) -> Vec<BiomeId> {
        let mut biomes = Vec::new();
        let mut seen = [false; BIOME_COUNT];
        let min_y = self.min_y();
        let max_y = self.max_y();
        for dz in -1_i32..=1 {
            for dx in -1_i32..=1 {
                let base_x = (center.x + dx) << 4;
                let base_z = (center.z + dz) << 4;
                if !self.in_bounds(base_x, min_y, base_z) {
                    continue;
                }
                for qx in 0..4_i32 {
                    for qz in 0..4_i32 {
                        for by in (min_y..=max_y).step_by(4) {
                            let b = self.get_biome(base_x + (qx << 2), by, base_z + (qz << 2));
                            let idx = usize::from(b.0);
                            if idx < BIOME_COUNT && !seen[idx] {
                                seen[idx] = true;
                                biomes.push(b);
                            }
                        }
                    }
                }
            }
        }
        biomes
    }
}

/// Concrete `3x3` chunk-window implementation of `WorldGenRegion` using Y-fast block columns.
#[derive(Debug, Clone)]
pub struct StagedChunkRegion {
    biome_manager: BiomeManager,
    // Lazy ocean-floor offsets for repeated ore probes in the 3x3 window.
    ocean_floor: Vec<OnceLock<usize>>,
    occupied: usize,
    world_seed: i64,
    center_chunk: ChunkPos,
    min_y: i32,
    height: usize,
    sea_level: i32,
    chunks: [Vec<VanillaBlockState>; 9],
    recording: bool,
    write_mask: [Vec<u64>; 9],
    biomes: [BiomeId; 9],
    biomes_quart: [Option<Vec<BiomeId>>; 9],
    scheduled_ticks: Vec<ScheduledTick>,
    spawners: Vec<PlacedSpawner>,
    loot_chests: Vec<PlacedLootChest>,
    block_entities: Vec<BlockEntityRecord>,
    entities: Vec<PlacedEntityMeta>,
}

impl StagedChunkRegion {
    // The generator proves that every cell at and above this offset
    // in all nine chunks is air, including earlier feature writes.
    pub(crate) fn bound_occupied_height(&mut self, height: usize) {
        self.occupied = height.min(self.height);
    }

    pub(crate) fn into_blocks(self) -> ([Vec<VanillaBlockState>; 9], usize) {
        (self.chunks, self.occupied)
    }

    pub fn new_filled(
        world_seed: i64,
        center_chunk: ChunkPos,
        min_y: i32,
        height: usize,
        sea_level: i32,
        fill_block: VanillaBlockState,
        fill_biome: BiomeId,
    ) -> Result<Self, FeatureError> {
        if height == 0 {
            return Err(FeatureError::InvalidChunkDimensions);
        }
        let chunk_len = 16 * 16 * height;
        let chunks = std::array::from_fn(|_| vec![fill_block; chunk_len]);
        Ok(Self {
            biome_manager: BiomeManager::from_world_seed(world_seed),
            ocean_floor: vec![OnceLock::new(); 9 * 256],
            occupied: height,
            world_seed,
            center_chunk,
            min_y,
            height,
            sea_level,
            chunks,
            biomes: [fill_biome; 9],
            recording: false,
            write_mask: [const { Vec::new() }; 9],
            biomes_quart: [const { None }; 9],
            scheduled_ticks: Vec::new(),
            spawners: Vec::new(),
            loot_chests: Vec::new(),
            block_entities: Vec::new(),
            entities: Vec::new(),
        })
    }

    pub fn from_chunks(
        world_seed: i64,
        center_chunk: ChunkPos,
        min_y: i32,
        height: usize,
        sea_level: i32,
        chunks: [Vec<VanillaBlockState>; 9],
        biomes: [BiomeId; 9],
    ) -> Result<Self, FeatureError> {
        if height == 0 {
            return Err(FeatureError::InvalidChunkDimensions);
        }
        let expected = 16 * 16 * height;
        if chunks.iter().any(|c| c.len() != expected) {
            return Err(FeatureError::InvalidChunkDimensions);
        }
        Ok(Self {
            biome_manager: BiomeManager::from_world_seed(world_seed),
            ocean_floor: vec![OnceLock::new(); 9 * 256],
            occupied: height,
            world_seed,
            center_chunk,
            min_y,
            height,
            sea_level,
            chunks,
            biomes,
            recording: false,
            write_mask: [const { Vec::new() }; 9],
            biomes_quart: [const { None }; 9],
            scheduled_ticks: Vec::new(),
            spawners: Vec::new(),
            loot_chests: Vec::new(),
            block_entities: Vec::new(),
            entities: Vec::new(),
        })
    }

    pub fn set_chunk_biomes_quart(&mut self, slot: usize, biomes_quart: Vec<BiomeId>) {
        if slot < 9 {
            self.biomes_quart[slot] = Some(biomes_quart);
        }
    }

    #[inline]
    fn slot_and_idx(&self, x: i32, y: i32, z: i32) -> Option<(usize, usize)> {
        if y < self.min_y || y >= self.min_y + (self.height as i32) {
            return None;
        }
        let cx = x >> 4;
        let cz = z >> 4;
        let dx = cx - self.center_chunk.x;
        let dz = cz - self.center_chunk.z;
        if dx.abs() > 1 || dz.abs() > 1 {
            return None;
        }
        let slot = ((dz + 1) * 3 + (dx + 1)) as usize;
        let lx = (x & 15) as usize;
        let lz = (z & 15) as usize;
        let y_off = (y - self.min_y) as usize;
        let idx = (lx + (lz << 4)) * self.height + y_off;
        Some((slot, idx))
    }

    #[inline]
    fn quart_biome(&self, qx: i32, qy: i32, qz: i32) -> BiomeId {
        let cx = qx >> 2;
        let cz = qz >> 2;
        let dx = cx - self.center_chunk.x;
        let dz = cz - self.center_chunk.z;
        if dx.abs() > 1 || dz.abs() > 1 {
            return self.biomes[4];
        }
        let slot = ((dz + 1) * 3 + (dx + 1)) as usize;
        if let Some(quart) = &self.biomes_quart[slot] {
            let q_height = quart.len() / 16;
            if q_height > 0 {
                let lx = (qx & 3) as usize;
                let lz = (qz & 3) as usize;
                let q_min_y = self.min_y >> 2;
                let clamped_qy = (qy - q_min_y).clamp(0, (q_height - 1) as i32) as usize;
                let q_idx = (lx + lz * 4) * q_height + clamped_qy;
                if let Some(&b) = quart.get(q_idx) {
                    return b;
                }
            }
        }
        self.biomes[slot]
    }

    #[inline]
    pub fn chunk_blocks(&self, dx: i32, dz: i32) -> Option<&[VanillaBlockState]> {
        if dx.abs() > 1 || dz.abs() > 1 {
            return None;
        }
        let slot = ((dz + 1) * 3 + (dx + 1)) as usize;
        Some(&self.chunks[slot])
    }

    /// Track final values for explicit writes, including a structure clearing
    /// already empty space. One bit per cell, only during terrain decoration.
    pub(crate) fn record_writes(&mut self) {
        // A source usually edits only part of its 3×3 window. An
        // untouched slot needs neither storage nor a scan at export.
        self.recording = true;
        for mask in &mut self.write_mask {
            mask.clear();
        }
    }

    pub(crate) fn recorded_blocks(&self, slot: usize) -> Box<[(u32, VanillaBlockState)]> {
        let mask = &self.write_mask[slot];
        let cells = &self.chunks[slot];
        let count = mask.iter().map(|word| word.count_ones() as usize).sum();
        let mut out = Vec::with_capacity(count);
        for (word, &bits) in mask.iter().enumerate() {
            let mut pending = bits;
            while pending != 0 {
                let index = 64 * word + pending.trailing_zeros() as usize;
                out.push((index as u32, cells[index]));
                pending &= pending - 1;
            }
        }
        out.into_boxed_slice()
    }

    #[inline]
    pub fn chunk_blocks_mut(&mut self, dx: i32, dz: i32) -> Option<&mut [VanillaBlockState]> {
        if dx.abs() > 1 || dz.abs() > 1 {
            return None;
        }
        let slot = ((dz + 1) * 3 + (dx + 1)) as usize;
        // A mutable slice may change any cell. Every chunk has 256
        // columns, so the final mask word is always complete.
        self.occupied = self.height;
        if self.recording {
            let mask = &mut self.write_mask[slot];
            mask.resize(self.chunks[slot].len().div_ceil(64), u64::MAX);
            mask.fill(u64::MAX);
        }
        self.ocean_floor[slot * 256..(slot + 1) * 256].fill_with(OnceLock::new);
        Some(&mut self.chunks[slot])
    }

    #[inline]
    pub fn center_blocks(&self) -> &[VanillaBlockState] {
        &self.chunks[4]
    }

    #[inline]
    pub fn scheduled_ticks(&self) -> &[ScheduledTick] {
        &self.scheduled_ticks
    }

    #[inline]
    pub fn spawners(&self) -> &[PlacedSpawner] {
        &self.spawners
    }

    #[inline]
    pub fn loot_chests(&self) -> &[PlacedLootChest] {
        &self.loot_chests
    }

    #[inline]
    pub fn block_entities(&self) -> &[BlockEntityRecord] {
        &self.block_entities
    }

    #[inline]
    pub fn entities(&self) -> &[PlacedEntityMeta] {
        &self.entities
    }
}

impl WorldGenRegion for StagedChunkRegion {
    fn staged_window(&mut self) -> Option<&mut StagedChunkRegion> {
        Some(self)
    }

    #[inline]
    fn world_seed(&self) -> i64 {
        self.world_seed
    }

    #[inline]
    fn min_y(&self) -> i32 {
        self.min_y
    }

    #[inline]
    fn height(&self) -> usize {
        self.height
    }

    #[inline]
    fn sea_level(&self) -> i32 {
        self.sea_level
    }

    #[inline]
    fn center_chunk(&self) -> ChunkPos {
        self.center_chunk
    }

    fn block_in_bounds(&self, x: i32, y: i32, z: i32) -> Option<VanillaBlockState> {
        let (slot, idx) = self.slot_and_idx(x, y, z)?;
        Some(self.chunks[slot][idx])
    }

    fn get_block(&self, x: i32, y: i32, z: i32) -> VanillaBlockState {
        let Some((slot, idx)) = self.slot_and_idx(x, y, z) else {
            return VanillaBlockState(0);
        };
        self.chunks[slot][idx]
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState) -> bool {
        let Some((slot, idx)) = self.slot_and_idx(x, y, z) else {
            return false;
        };
        let offset = (y - self.min_y) as usize + 1;
        self.occupied = self.occupied.max(offset);
        let column = (x & 15) as usize + ((z & 15) as usize * 16);
        let floor = &mut self.ocean_floor[slot * 256 + column];
        if let Some(&top) = floor.get()
            && offset >= top
        {
            if blocks::blocks_motion(state) {
                *floor = OnceLock::from(offset);
            } else if offset == top {
                floor.take();
            }
        }
        self.chunks[slot][idx] = state;
        if self.recording {
            let mask = &mut self.write_mask[slot];
            if mask.is_empty() {
                mask.resize(self.chunks[slot].len().div_ceil(64), 0);
            }
            mask[idx / 64] |= 1u64 << (idx % 64);
        }
        true
    }

    fn get_biome(&self, x: i32, y: i32, z: i32) -> BiomeId {
        // Voronoi zoom selects exactly one of these eight quart points.
        // Most feature attempts lie wholly within the same biome.
        let qx = (x - 2) >> 2;
        let qy = (y - 2) >> 2;
        let qz = (z - 2) >> 2;
        let first = self.quart_biome(qx, qy, qz);
        for dx in 0..=1 {
            for dz in 0..=1 {
                if self.quart_biome(qx + dx, qy + 1, qz + dz) != first
                    || ((dx | dz) != 0 && self.quart_biome(qx + dx, qy, qz + dz) != first)
                {
                    let (x, y, z) = self.biome_manager.zoom_quart(x, y, z);
                    return self.quart_biome(x, y, z);
                }
            }
        }
        first
    }

    fn ocean_floor_ceiling(&self) -> i32 {
        self.min_y.saturating_add(self.occupied as i32)
    }

    fn get_height(&self, kind: HeightmapType, x: i32, z: i32) -> i32 {
        let cx = x >> 4;
        let cz = z >> 4;
        let dx = cx - self.center_chunk.x;
        let dz = cz - self.center_chunk.z;
        if dx.abs() > 1 || dz.abs() > 1 {
            return self.min_y;
        }
        let slot = ((dz + 1) * 3 + (dx + 1)) as usize;
        let lx = (x & 15) as usize;
        let lz = (z & 15) as usize;
        let col_base = (lx + (lz << 4)) * self.height;
        let col = &self.chunks[slot][col_base..col_base + self.occupied];
        if matches!(
            kind,
            HeightmapType::OceanFloor | HeightmapType::OceanFloorWg
        ) {
            let height = self.ocean_floor[slot * 256 + lx + (lz << 4)].get_or_init(|| {
                col.iter()
                    .rposition(|&st| st != VanillaBlockState::AIR && blocks::blocks_motion(st))
                    .map_or(0, |i| i + 1)
            });
            return self.min_y + *height as i32;
        }
        for y_off in (0..col.len()).rev() {
            let st = col[y_off];
            if st == VanillaBlockState::AIR {
                continue;
            }
            let matched = match kind {
                HeightmapType::WorldSurface | HeightmapType::WorldSurfaceWg => !blocks::is_air(st),
                HeightmapType::OceanFloor | HeightmapType::OceanFloorWg => {
                    blocks::blocks_motion(st)
                }
                HeightmapType::MotionBlocking => {
                    blocks::blocks_motion(st) || blocks::has_fluid_flag(st)
                }
                HeightmapType::MotionBlockingNoLeaves => {
                    (blocks::blocks_motion(st) || blocks::has_fluid_flag(st))
                        && !block_in_tag(st, BlockTagId::Leaves)
                }
            };
            if matched {
                return self.min_y + (y_off as i32) + 1;
            }
        }
        self.min_y
    }

    fn schedule_tick(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState) {
        if self.in_bounds(x, y, z) {
            self.scheduled_ticks.push(ScheduledTick {
                pos: [x, y, z],
                state,
            });
        }
    }

    fn set_spawner(&mut self, x: i32, y: i32, z: i32, entity: SpawnerEntity) {
        if self.in_bounds(x, y, z) {
            self.spawners.push(PlacedSpawner {
                pos: [x, y, z],
                entity,
            });
        }
    }

    fn set_loot_chest(&mut self, x: i32, y: i32, z: i32, loot_table: LootTableId, seed: i64) {
        if self.in_bounds(x, y, z) {
            self.loot_chests.push(PlacedLootChest {
                pos: [x, y, z],
                loot_table,
                seed,
            });
        }
    }

    fn set_block_entity(&mut self, record: BlockEntityRecord) {
        if self.in_bounds(record.pos.x, record.pos.y, record.pos.z) {
            self.block_entities.push(record);
        }
    }

    fn add_entity(&mut self, entity: PlacedEntityMeta) {
        let bx = entity.pos[0].floor() as i32;
        let by = entity.pos[1].floor() as i32;
        let bz = entity.pos[2].floor() as i32;
        if self.in_bounds(bx, by, bz) {
            self.entities.push(entity);
        }
    }

    fn collect_biomes_in_3x3(&self, center: ChunkPos) -> Vec<BiomeId> {
        self.decoration_biomes(center).0
    }
}

impl StagedChunkRegion {
    // Only a complete set of possible zoom results can prove that a
    // placement passes the biome filter at every position. Include the
    // exterior fallback in the proof, never in the placement list.
    fn decoration_biomes(&self, center: ChunkPos) -> (Vec<BiomeId>, bool) {
        let mut biomes = Vec::new();
        let mut seen = [false; BIOME_COUNT + 1];
        let mut complete = center == self.center_chunk;
        for dz in -1_i32..=1 {
            for dx in -1_i32..=1 {
                let rel_dx = (center.x + dx) - self.center_chunk.x;
                let rel_dz = (center.z + dz) - self.center_chunk.z;
                if rel_dx.abs() > 1 || rel_dz.abs() > 1 {
                    continue;
                }
                let slot = ((rel_dz + 1) * 3 + (rel_dx + 1)) as usize;
                let entries = match self.biomes_quart[slot].as_deref() {
                    Some(quart) if !quart.is_empty() => {
                        complete &= quart.len() >= 16;
                        quart
                    }
                    _ => std::slice::from_ref(&self.biomes[slot]),
                };
                for &b in entries {
                    let index = usize::from(b.0).min(BIOME_COUNT);
                    if !seen[index] {
                        seen[index] = true;
                        if index < BIOME_COUNT {
                            biomes.push(b);
                        }
                    }
                }
            }
        }
        complete &= !seen[BIOME_COUNT] && biomes.contains(&self.biomes[4]);
        (biomes, complete)
    }
}

// ---------------------------------------------------------------------------
// Evaluation Context & Distribution / Predicate / RuleTest / BSP Evaluators
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct FeatureEvalContext {
    biome_info_noise: Option<SimplexNoise>,
    normal_cache: BTreeMap<(i64, i32, u64), NormalNoiseSampler>,
}

impl Default for FeatureEvalContext {
    fn default() -> Self {
        Self::new()
    }
}

impl FeatureEvalContext {
    pub fn new() -> Self {
        let mut rng = VanillaRandom::Legacy(LegacyRandomSource::new(2345));
        let biome_info_noise = SimplexNoise::new(&mut rng, true).ok();
        Self {
            biome_info_noise,
            normal_cache: BTreeMap::new(),
        }
    }

    #[inline]
    fn biome_info_noise_2d(&self, x: f64, z: f64) -> f64 {
        self.biome_info_noise
            .as_ref()
            .map_or(0.0, |n| f64::from(n.get_2d(x, z)))
    }

    fn get_or_create_normal(
        &mut self,
        seed: i64,
        base_octave: i32,
        base_amp: f64,
    ) -> Option<&NormalNoiseSampler> {
        let key = (seed, base_octave, base_amp.to_bits());
        if let std::collections::btree_map::Entry::Vacant(e) = self.normal_cache.entry(key) {
            let mut rng = VanillaRandom::Legacy(LegacyRandomSource::new(seed));
            let def = NormalNoiseDef {
                key: NoiseKey::Surface,
                name: "minecraft:feature_noise",
                base_octave,
                base_amplitude: base_amp,
                octave_count: 1,
                normalize: true,
                amplitude_modifiers: &[],
            };
            if let Ok(sampler) = def.create(&mut rng) {
                e.insert(sampler);
            }
        }
        self.normal_cache.get(&key)
    }
}

#[inline]
pub(crate) fn block_id_list_slice(start: usize, len: usize) -> &'static [u16] {
    &tags_and_bsps::BLOCK_ID_LISTS[start..start + len]
}

pub(crate) fn eval_int_dist(idx: usize, rng: &mut WorldgenRandom) -> i32 {
    match tags_and_bsps::INT_DISTS[idx] {
        tags_and_bsps::IntDist::Constant(v) => v,
        tags_and_bsps::IntDist::Uniform { min, max } => rng.next_int_between_inclusive(min, max),
        tags_and_bsps::IntDist::BiasedToBottom { min, max } => {
            if max <= min {
                min
            } else {
                let inner = rng.next_int_bound(max - min + 1);
                min + rng.next_int_bound(inner + 1)
            }
        }
        tags_and_bsps::IntDist::VeryBiasedToBottom { min, max } => {
            if max <= min {
                min
            } else {
                let r1 = rng.next_int_bound(max - min + 1);
                let r2 = rng.next_int_bound(r1 + 1);
                min + rng.next_int_bound(r2 + 1)
            }
        }
        tags_and_bsps::IntDist::Trapezoid { min, max, plateau } => {
            let range = max - min;
            if range < plateau {
                rng.next_int_between_inclusive(min, max)
            } else {
                // The falling side uses a subtraction. Adding two samples gives
                // the same distribution but changes every seeded patch. Even a
                // zero-width axis consumes both draws.
                let fall = (range - plateau) / 2;
                min + fall + rng.next_int_bound(range - fall + 1) - rng.next_int_bound(fall + 1)
            }
        }
        tags_and_bsps::IntDist::Clamped { min, max, source } => {
            eval_int_dist(source, rng).clamp(min, max)
        }
        tags_and_bsps::IntDist::ClampedNormal {
            min,
            max,
            mean,
            deviation,
        } => {
            let v = f64::from(mean) + rng.next_gaussian() * f64::from(deviation);
            (v.round() as i32).clamp(min, max)
        }
        tags_and_bsps::IntDist::WeightedList { start, len } => {
            let entries = &tags_and_bsps::INT_WEIGHTED[start..start + len];
            let total: i32 = entries.iter().map(|e| e.1.max(0)).sum();
            if total <= 0 {
                return 0;
            }
            let mut pick = rng.next_int_bound(total);
            for &(dist_idx, w) in entries {
                pick -= w.max(0);
                if pick < 0 {
                    return eval_int_dist(dist_idx, rng);
                }
            }
            0
        }
    }
}

pub(crate) fn eval_float_dist(d: tags_and_bsps::FloatDist, rng: &mut WorldgenRandom) -> f32 {
    match d {
        tags_and_bsps::FloatDist::Constant(v) => v,
        tags_and_bsps::FloatDist::Uniform {
            min_inclusive,
            max_exclusive,
        } => min_inclusive + rng.next_float() * (max_exclusive - min_inclusive),
        tags_and_bsps::FloatDist::Trapezoid { min, max, plateau } => {
            let range = (max - min).max(0.0);
            let slope = ((range - plateau) / 2.0).max(0.0);
            min + rng.next_float() * (range - slope) + rng.next_float() * slope
        }
        tags_and_bsps::FloatDist::ClampedNormal {
            min,
            max,
            mean,
            deviation,
        } => {
            ((f64::from(mean) + rng.next_gaussian() * f64::from(deviation)) as f32).clamp(min, max)
        }
    }
}

fn eval_height_dist(
    idx: usize,
    rng: &mut WorldgenRandom,
    min_y: i32,
    height: i32,
    sea_level: i32,
) -> i32 {
    match tags_and_bsps::HEIGHT_DISTS[idx] {
        tags_and_bsps::HeightDist::Constant(a) => a.resolve_y(min_y, height, sea_level),
        tags_and_bsps::HeightDist::Uniform {
            min_inclusive,
            max_inclusive,
        } => {
            let lo = min_inclusive.resolve_y(min_y, height, sea_level);
            let hi = max_inclusive.resolve_y(min_y, height, sea_level);
            rng.next_int_between_inclusive(lo, hi)
        }
        tags_and_bsps::HeightDist::BiasedToBottom {
            min_inclusive,
            max_inclusive,
            inner,
        } => {
            let lo = min_inclusive.resolve_y(min_y, height, sea_level);
            let hi = max_inclusive.resolve_y(min_y, height, sea_level);
            if hi - lo - inner < 0 {
                lo
            } else {
                lo + rng.next_int_bound((hi - lo - inner + 1).max(1))
            }
        }
        tags_and_bsps::HeightDist::VeryBiasedToBottom {
            min_inclusive,
            max_inclusive,
            inner,
        } => {
            let lo = min_inclusive.resolve_y(min_y, height, sea_level);
            let hi = max_inclusive.resolve_y(min_y, height, sea_level);
            if hi - lo - inner < 0 {
                lo
            } else {
                let first = rng.next_int_between_inclusive(lo + inner, hi);
                let second = lo + rng.next_int_bound(first - lo);
                lo + rng.next_int_bound(second - lo + inner)
            }
        }
        tags_and_bsps::HeightDist::Trapezoid {
            min_inclusive,
            max_inclusive,
            plateau,
        } => {
            let lo = min_inclusive.resolve_y(min_y, height, sea_level);
            let hi = max_inclusive.resolve_y(min_y, height, sea_level);
            if lo >= hi {
                lo
            } else {
                let range = hi - lo;
                if range <= plateau {
                    rng.next_int_between_inclusive(lo, hi)
                } else {
                    let mid = (range - plateau) / 2;
                    lo + rng.next_int_bound(range - mid + 1) + rng.next_int_bound(mid + 1)
                }
            }
        }
        tags_and_bsps::HeightDist::WeightedList { start, len } => {
            let entries = &tags_and_bsps::HEIGHT_WEIGHTED[start..start + len];
            let total: i32 = entries.iter().map(|e| e.1.max(0)).sum();
            if total <= 0 {
                return min_y;
            }
            let mut pick = rng.next_int_bound(total);
            for &(h_idx, w) in entries {
                pick -= w.max(0);
                if pick < 0 {
                    return eval_height_dist(h_idx, rng, min_y, height, sea_level);
                }
            }
            min_y
        }
    }
}

pub(crate) fn eval_block_predicate(
    idx: usize,
    region: &dyn WorldGenRegion,
    _eval: &mut FeatureEvalContext,
    pos: [i32; 3],
) -> bool {
    match tags_and_bsps::BLOCK_PREDICATES[idx] {
        StaticBlockPredicate::True => true,
        StaticBlockPredicate::Replaceable { offset } => {
            let st = region.get_block(pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]);
            blocks::is_replaceable(st)
        }
        StaticBlockPredicate::AllOf { start, len } => tags_and_bsps::PREDICATE_CHILDREN
            [start..start + len]
            .iter()
            .all(|&c| eval_block_predicate(c, region, _eval, pos)),
        StaticBlockPredicate::AnyOf { start, len } => tags_and_bsps::PREDICATE_CHILDREN
            [start..start + len]
            .iter()
            .any(|&c| eval_block_predicate(c, region, _eval, pos)),
        StaticBlockPredicate::Not(c) => !eval_block_predicate(c, region, _eval, pos),
        StaticBlockPredicate::HasSturdyFace { offset, direction } => {
            let st = region.get_block(pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]);
            let bit = match direction {
                Direction::Down => 1,
                Direction::Up => 2,
                Direction::North => 4,
                Direction::South => 8,
                Direction::West => 16,
                Direction::East => 32,
            };
            (blocks::side_flags(st) & bit) != 0 || blocks::is_solid(st)
        }
        StaticBlockPredicate::HeightRange {
            min_inclusive,
            max_inclusive,
        } => {
            let lo =
                min_inclusive.resolve_y(region.min_y(), region.height() as i32, region.sea_level());
            let hi =
                max_inclusive.resolve_y(region.min_y(), region.height() as i32, region.sea_level());
            pos[1] >= lo && pos[1] <= hi
        }
        StaticBlockPredicate::InsideWorldBounds { offset } => {
            region.in_bounds(pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2])
        }
        StaticBlockPredicate::MatchingBlockTag { offset, tag } => {
            let st = region.get_block(pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]);
            block_in_tag(st, tag)
        }
        StaticBlockPredicate::MatchingBlocks { offset, start, len } => {
            let st = region.get_block(pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]);
            blocks::state_to_block(st)
                .is_some_and(|bid| block_id_list_slice(start, len).contains(&bid.0))
        }
        StaticBlockPredicate::MatchingFluids { offset, fluid_mask } => {
            let st = region.get_block(pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]);
            match blocks::fluid_at(st) {
                Some((FluidId::WATER | FluidId::FLOWING_WATER, _, _)) => (fluid_mask & 1) != 0,
                Some((FluidId::LAVA | FluidId::FLOWING_LAVA, _, _)) => (fluid_mask & 2) != 0,
                _ => false,
            }
        }
        StaticBlockPredicate::Solid { offset } => {
            let st = region.get_block(pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]);
            blocks::is_solid(st)
        }
        StaticBlockPredicate::VolumeMatch {
            min,
            max,
            predicate,
        } => {
            for dx in min[0]..=max[0] {
                for dy in min[1]..=max[1] {
                    for dz in min[2]..=max[2] {
                        if !eval_block_predicate(
                            predicate,
                            region,
                            _eval,
                            [pos[0] + dx, pos[1] + dy, pos[2] + dz],
                        ) {
                            return false;
                        }
                    }
                }
            }
            true
        }
        StaticBlockPredicate::WouldSurvive { offset, state } => {
            let x = pos[0] + offset[0];
            let y = pos[1] + offset[1];
            let z = pos[2] + offset[2];
            eval_would_survive(state, region, x, y, z)
        }
    }
}

#[inline]
fn state_block_name(state: VanillaBlockState) -> Option<&'static str> {
    blocks::state_to_block(state)
        .and_then(blocks::block_meta)
        .map(|m| m.name)
}

#[inline]
fn is_substrate_overworld(state: VanillaBlockState) -> bool {
    matches!(
        state_block_name(state),
        Some(
            "dirt"
                | "grass_block"
                | "podzol"
                | "coarse_dirt"
                | "mycelium"
                | "rooted_dirt"
                | "moss_block"
                | "pale_moss_block"
                | "mud"
                | "muddy_mangrove_roots"
        )
    )
}

#[inline]
fn is_supports_vegetation(state: VanillaBlockState) -> bool {
    is_substrate_overworld(state) || state_block_name(state) == Some("farmland")
}

#[inline]
fn is_supports_cactus(state: VanillaBlockState) -> bool {
    block_in_tag(state, BlockTagId::Sand)
        || matches!(
            state_block_name(state),
            Some("sand" | "red_sand" | "suspicious_sand")
        )
}

#[inline]
fn has_water_fluid(state: VanillaBlockState) -> bool {
    matches!(
        blocks::fluid_at(state),
        Some((FluidId::WATER | FluidId::FLOWING_WATER, _, _))
    )
}

#[inline]
fn has_lava_fluid(state: VanillaBlockState) -> bool {
    matches!(
        blocks::fluid_at(state),
        Some((FluidId::LAVA | FluidId::FLOWING_LAVA, _, _))
    )
}

#[inline]
fn is_sturdy_support(state: VanillaBlockState) -> bool {
    !blocks::is_air(state)
        && blocks::is_solid(state)
        && !block_in_tag(state, BlockTagId::Leaves)
        && blocks::fluid_at(state).is_none()
}

/// A feature can replace the support of a plant placed by another
/// feature source. Re-evaluate ground plants in the final columns, before
/// lighting and before the runtime overlays any saved player changes.
/// Walk upward so losing a lower half also removes its upper half.
pub(crate) fn check_surface_flora(blocks_y_fast: &mut [VanillaBlockState], height: usize) {
    // One bounded table per process. Avoid per-cell registry searches
    // through stone, air, liquids and leaves on the generation path.
    static FLORA: OnceLock<Vec<bool>> = OnceLock::new();
    let flora = FLORA.get_or_init(|| {
        let mut table = vec![false; ironleaf_model::MAX_VANILLA_BLOCK_STATE as usize + 1];
        for block in &blocks::BLOCKS {
            if matches!(
                block.name,
                "short_grass"
                    | "tall_grass"
                    | "fern"
                    | "large_fern"
                    | "bush"
                    | "firefly_bush"
                    | "leaf_litter"
                    | "pink_petals"
                    | "wildflowers"
                    | "dandelion"
                    | "poppy"
                    | "blue_orchid"
                    | "allium"
                    | "azure_bluet"
                    | "red_tulip"
                    | "orange_tulip"
                    | "white_tulip"
                    | "pink_tulip"
                    | "oxeye_daisy"
                    | "cornflower"
                    | "lily_of_the_valley"
                    | "sunflower"
                    | "lilac"
                    | "rose_bush"
                    | "peony"
                    | "closed_eyeblossom"
                    | "open_eyeblossom"
            ) {
                let start = block.state_start as usize;
                table[start..start + usize::from(block.state_count)].fill(true);
            }
        }
        table
    });
    for column in blocks_y_fast.chunks_exact_mut(height.max(1)) {
        // A full-height column contains many sections of empty sky.
        // Mixed sections still walk upward across section boundaries.
        for start in (0..column.len()).step_by(16) {
            let end = (start + 16).min(column.len());
            if column[start..end] == [VanillaBlockState::AIR; 16] {
                continue;
            }
            for y in start..end {
                let plant = column[y];
                if flora.get(plant.0 as usize) != Some(&true) {
                    continue;
                }
                let below = if y == 0 {
                    VanillaBlockState::AIR
                } else {
                    column[y - 1]
                };
                let supported = match blocks::get_property(plant, "half") {
                    Some("upper") => blocks::with_property(plant, "half", "lower") == Some(below),
                    Some("lower") => {
                        is_supports_vegetation(below)
                            && column.get(y + 1).is_some_and(|&top| {
                                blocks::with_property(plant, "half", "upper") == Some(top)
                            })
                    }
                    _ if state_block_name(plant) == Some("leaf_litter") => is_sturdy_support(below),
                    _ => is_supports_vegetation(below),
                };
                if !supported {
                    column[y] = VanillaBlockState::AIR;
                }
            }
        }
    }
}

pub(crate) fn eval_would_survive(
    state: VanillaBlockState,
    region: &dyn WorldGenRegion,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let below = region.get_block(x, y - 1, z);
    let below_name = state_block_name(below);
    let above = region.get_block(x, y + 1, z);
    let above_name = state_block_name(above);
    match state_block_name(state) {
        Some("cactus") => {
            for [dx, _, dz] in Direction::HORIZONTAL.map(Direction::step) {
                let nb = region.get_block(x + dx, y, z + dz);
                if blocks::is_solid(nb) || has_lava_fluid(nb) {
                    return false;
                }
            }
            if blocks::fluid_at(above).is_some() && !blocks::is_solid(above) {
                return false;
            }
            below_name == Some("cactus") || is_supports_cactus(below)
        }
        Some("cactus_flower") => below_name == Some("cactus") || is_sturdy_support(below),
        Some("sugar_cane") => {
            if below_name == Some("sugar_cane") {
                return true;
            }
            if !(is_substrate_overworld(below) || is_supports_cactus(below)) {
                return false;
            }
            Direction::HORIZONTAL.iter().any(|dir| {
                let [dx, _, dz] = dir.step();
                let nb = region.get_block(x + dx, y - 1, z + dz);
                has_water_fluid(nb) || state_block_name(nb) == Some("frosted_ice")
            })
        }
        Some("mangrove_propagule") => {
            if blocks::get_property(state, "hanging") == Some("true") {
                above_name == Some("mangrove_leaves")
            } else {
                is_supports_vegetation(below) || below_name == Some("clay")
            }
        }
        Some(
            "crimson_fungus" | "warped_fungus" | "crimson_roots" | "warped_roots"
            | "nether_sprouts",
        ) => {
            matches!(
                below_name,
                Some("crimson_nylium" | "warped_nylium" | "soul_soil")
            ) || is_supports_vegetation(below)
        }
        Some("dead_bush" | "short_dry_grass" | "tall_dry_grass") => {
            is_supports_cactus(below)
                || block_in_tag(below, BlockTagId::Terracotta)
                || is_substrate_overworld(below)
        }
        Some("lily_pad") => {
            has_water_fluid(below) || matches!(below_name, Some("ice" | "frosted_ice"))
        }
        Some("leaf_litter" | "brown_mushroom" | "red_mushroom") => is_sturdy_support(below),
        Some("moss_carpet" | "pale_moss_carpet") => {
            !blocks::is_air(below) && blocks::is_solid(below) && blocks::fluid_at(below).is_none()
        }
        Some("snow") => {
            !blocks::is_air(below)
                && blocks::is_solid(below)
                && blocks::fluid_at(below).is_none()
                && !matches!(
                    below_name,
                    Some("ice" | "packed_ice" | "barrier" | "honey_block" | "soul_sand")
                )
        }
        Some("seagrass" | "tall_seagrass" | "kelp" | "kelp_plant" | "sea_pickle") => {
            has_water_fluid(region.get_block(x, y, z)) && is_sturdy_support(below)
        }
        Some("hanging_roots" | "spore_blossom") => is_sturdy_support(above),
        Some("pale_hanging_moss") => {
            is_sturdy_support(above)
                || matches!(above_name, Some("pale_hanging_moss" | "pale_oak_leaves"))
        }
        Some("fire") => {
            is_sturdy_support(below)
                || Direction::HORIZONTAL.iter().any(|dir| {
                    let [dx, _, dz] = dir.step();
                    is_sturdy_support(region.get_block(x + dx, y, z + dz))
                })
        }
        Some("soul_fire") => matches!(below_name, Some("soul_sand" | "soul_soil")),
        Some("azalea" | "flowering_azalea") => {
            is_supports_vegetation(below) || below_name == Some("clay")
        }
        Some("small_dripleaf") => {
            is_supports_vegetation(below)
                || below_name == Some("clay")
                || (has_water_fluid(region.get_block(x, y, z)) && is_sturdy_support(below))
        }
        Some("big_dripleaf" | "big_dripleaf_stem") => {
            is_supports_vegetation(below)
                || matches!(
                    below_name,
                    Some("clay" | "big_dripleaf" | "big_dripleaf_stem")
                )
        }
        Some("wither_rose") => {
            is_supports_vegetation(below)
                || matches!(below_name, Some("netherrack" | "soul_sand" | "soul_soil"))
        }
        Some("bamboo" | "bamboo_sapling") => {
            is_supports_vegetation(below)
                || is_supports_cactus(below)
                || matches!(below_name, Some("gravel" | "bamboo" | "bamboo_sapling"))
        }
        Some("pointed_dripstone") => {
            is_sturdy_support(below)
                || is_sturdy_support(above)
                || below_name == Some("pointed_dripstone")
                || above_name == Some("pointed_dripstone")
        }
        _ if blocks::is_solid(state) && blocks::fluid_at(state).is_none() => true,
        _ => is_supports_vegetation(below),
    }
}

pub(crate) fn eval_rule_test(idx: usize, state: VanillaBlockState, pos: [i32; 3]) -> bool {
    match tags_and_bsps::RULE_TESTS[idx] {
        StaticRuleTest::AlwaysTrue => true,
        StaticRuleTest::BlockMatch(bid) => {
            blocks::state_to_block(state).is_some_and(|b| b.0 == bid)
        }
        StaticRuleTest::BlockStateMatch(st) => state == st,
        StaticRuleTest::TagMatch(tag) => block_in_tag(state, tag),
        StaticRuleTest::MatchingBlocks { start, len } => blocks::state_to_block(state)
            .is_some_and(|bid| block_id_list_slice(start, len).contains(&bid.0)),
        StaticRuleTest::HeightMatch {
            min_inclusive,
            max_inclusive,
        } => {
            let lo = min_inclusive.resolve_y(-64, 384, 63);
            let hi = max_inclusive.resolve_y(-64, 384, 63);
            pos[1] >= lo && pos[1] <= hi
        }
        StaticRuleTest::AllOf { start, len } => tags_and_bsps::RULE_TEST_CHILDREN
            [start..start + len]
            .iter()
            .all(|&c| eval_rule_test(c, state, pos)),
        StaticRuleTest::AnyOf { start, len } => tags_and_bsps::RULE_TEST_CHILDREN
            [start..start + len]
            .iter()
            .any(|&c| eval_rule_test(c, state, pos)),
        StaticRuleTest::Not(c) => !eval_rule_test(c, state, pos),
    }
}

pub(crate) fn eval_bsp(
    idx: usize,
    region: &dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    pos: [i32; 3],
) -> VanillaBlockState {
    match tags_and_bsps::BSPS[idx] {
        StaticBsp::NamedRef(id) => eval_bsp(
            tags_and_bsps::NAMED_BSP_ROOTS[id as usize],
            region,
            rng,
            eval,
            pos,
        ),
        StaticBsp::Simple(st) => st,
        StaticBsp::Rotated { state, direction } => {
            let dir = direction.unwrap_or_else(|| Direction::random(rng));
            let base = eval_bsp(state, region, rng, eval, pos);
            let s1 = blocks::with_property(base, "axis", dir.axis_str()).unwrap_or(base);
            blocks::with_property(s1, "facing", dir.as_str()).unwrap_or(s1)
        }
        StaticBsp::Weighted { start, len } => {
            let entries = &tags_and_bsps::BSP_WEIGHTED[start..start + len];
            let total: i32 = entries.iter().map(|e| e.1.max(0)).sum();
            if total <= 0 {
                return VanillaBlockState(0);
            }
            let mut pick = rng.next_int_bound(total);
            for &(st, w) in entries {
                pick -= w.max(0);
                if pick < 0 {
                    return st;
                }
            }
            entries[0].0
        }
        StaticBsp::RandomizedInt {
            source,
            property,
            values,
        } => {
            let base = eval_bsp(source, region, rng, eval, pos);
            let val = eval_int_dist(values, rng);
            let s = val.to_string();
            blocks::with_property(base, property, &s).unwrap_or(base)
        }
        StaticBsp::RuleBased {
            fallback,
            rules_start,
            rules_len,
        } => {
            for &(pred, then_bsp) in &tags_and_bsps::BSP_RULES[rules_start..rules_start + rules_len]
            {
                if eval_block_predicate(pred, region, eval, pos) {
                    return eval_bsp(then_bsp, region, rng, eval, pos);
                }
            }
            match fallback {
                Some(fb) => eval_bsp(fb, region, rng, eval, pos),
                None => region.get_block(pos[0], pos[1], pos[2]),
            }
        }
        StaticBsp::Noise {
            seed,
            base_octave,
            base_amp,
            scale,
            states_start,
            states_len,
        } => {
            let states = &tags_and_bsps::BSP_STATES[states_start..states_start + states_len];
            if states.is_empty() {
                return VanillaBlockState(0);
            }
            let nv = eval
                .get_or_create_normal(seed, base_octave, base_amp)
                .map_or(0.0, |n| {
                    n.sample(
                        f64::from(pos[0]) * f64::from(scale),
                        f64::from(pos[1]) * f64::from(scale),
                        f64::from(pos[2]) * f64::from(scale),
                    )
                });
            let t = ((1.0 + nv) / 2.0).clamp(0.0, 0.9999);
            states[(t * (states.len() as f32)) as usize]
        }
        StaticBsp::DualNoise {
            seed,
            base_octave,
            base_amp,
            scale,
            slow_base_octave,
            slow_base_amp,
            slow_scale,
            variety_min,
            variety_max,
            states_start,
            states_len,
        } => {
            let states = &tags_and_bsps::BSP_STATES[states_start..states_start + states_len];
            if states.is_empty() {
                return VanillaBlockState(0);
            }
            let slow_val = eval
                .get_or_create_normal(seed, slow_base_octave, slow_base_amp)
                .map_or(0.0, |n| {
                    n.sample(
                        f64::from(pos[0]) * f64::from(slow_scale),
                        f64::from(pos[1]) * f64::from(slow_scale),
                        f64::from(pos[2]) * f64::from(slow_scale),
                    )
                });
            let frac = ((f64::from(slow_val) + 1.0) * 0.5).clamp(0.0, 1.0);
            let local_var = ((f64::from(variety_min)
                + frac * f64::from(variety_max + 1 - variety_min))
                as usize)
                .clamp(1, 64);
            let mut pool = Vec::with_capacity(local_var);
            for i in 0..local_var {
                let sv = eval
                    .get_or_create_normal(seed, slow_base_octave, slow_base_amp)
                    .map_or(0.0, |n| {
                        n.sample(
                            f64::from(pos[0] + (i as i32) * 0xD511) * f64::from(slow_scale),
                            f64::from(pos[1]) * f64::from(slow_scale),
                            f64::from(pos[2] + (i as i32) * 0x85BA) * f64::from(slow_scale),
                        )
                    });
                let st_idx =
                    (((1.0 + sv) / 2.0).clamp(0.0, 0.9999) * (states.len() as f32)) as usize;
                pool.push(states[st_idx]);
            }
            let fast_val = eval
                .get_or_create_normal(seed, base_octave, base_amp)
                .map_or(0.0, |n| {
                    n.sample(
                        f64::from(pos[0]) * f64::from(scale),
                        f64::from(pos[1]) * f64::from(scale),
                        f64::from(pos[2]) * f64::from(scale),
                    )
                });
            let f_idx =
                (((1.0 + fast_val) / 2.0).clamp(0.0, 0.9999) * (pool.len() as f32)) as usize;
            pool[f_idx]
        }
        StaticBsp::NoiseThreshold {
            seed,
            base_octave,
            base_amp,
            scale,
            threshold,
            high_chance,
            default_state,
            low_start,
            low_len,
            high_start,
            high_len,
        } => {
            let nv = eval
                .get_or_create_normal(seed, base_octave, base_amp)
                .map_or(0.0, |n| {
                    n.sample(
                        f64::from(pos[0]) * f64::from(scale),
                        f64::from(pos[1]) * f64::from(scale),
                        f64::from(pos[2]) * f64::from(scale),
                    )
                });
            if f64::from(nv) < threshold {
                let low = &tags_and_bsps::BSP_STATES[low_start..low_start + low_len];
                if low.is_empty() {
                    default_state
                } else {
                    low[rng.next_int_bound(low.len() as i32) as usize]
                }
            } else if rng.next_float() < high_chance {
                let high = &tags_and_bsps::BSP_STATES[high_start..high_start + high_len];
                if high.is_empty() {
                    default_state
                } else {
                    high[rng.next_int_bound(high.len() as i32) as usize]
                }
            } else {
                default_state
            }
        }
        StaticBsp::RandomBlockTag(tag) => {
            let ids = tag_block_ids(tag);
            if ids.is_empty() {
                region.get_block(pos[0], pos[1], pos[2])
            } else {
                let pick = ids[rng.next_int_bound(ids.len() as i32) as usize];
                blocks::default_state(BlockId(pick))
                    .unwrap_or_else(|| region.get_block(pos[0], pos[1], pos[2]))
            }
        }
        StaticBsp::RandomBlockList { start, len } => {
            let ids = block_id_list_slice(start, len);
            if ids.is_empty() {
                region.get_block(pos[0], pos[1], pos[2])
            } else {
                let pick = ids[rng.next_int_bound(ids.len() as i32) as usize];
                blocks::default_state(BlockId(pick))
                    .unwrap_or_else(|| region.get_block(pos[0], pos[1], pos[2]))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// PlacementModifier Stack Evaluator & Chunk Decoration Entry Points
// ---------------------------------------------------------------------------

pub fn place_named_configured_feature(
    id: ConfiguredFeatureId,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    let mut eval = FeatureEvalContext::new();
    placers::place_configured_feature(id, region, rng, &mut eval, origin)
}

pub fn place_named_placed_feature(
    id: PlacedFeatureId,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    let mut eval = FeatureEvalContext::new();
    place_placed_ref(PlacedRef::Named(id), region, rng, &mut eval, origin)
}

pub(crate) fn place_placed_ref(
    pref: PlacedRef,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
) -> bool {
    place_placed_ref_with_biome(pref, None, region, rng, eval, origin)
}

fn place_placed_ref_with_biome(
    pref: PlacedRef,
    active_biome_check: Option<(PlacedFeatureId, usize)>,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
) -> bool {
    let pf = match pref {
        PlacedRef::Named(id) => data_placed::PLACED_FEATURES[id as usize],
        PlacedRef::Inline(idx) => data_placed::INLINE_PLACED_FEATURES[idx],
    };
    let mod_idxs = &data_placed::PLACED_MOD_LISTS[pf.mod_start..pf.mod_start + pf.mod_len];
    let place_leaf = |region: &mut dyn WorldGenRegion,
                      rng: &mut WorldgenRandom,
                      eval: &mut FeatureEvalContext,
                      pos: [i32; 3]|
     -> bool {
        match pf.feature {
            data_placed::FeatureRef::Named(cid) => {
                placers::place_configured_feature(cid, region, rng, eval, pos)
            }
            data_placed::FeatureRef::Inline(f_idx) => {
                placers::place_static_feature(f_idx, region, rng, eval, pos)
            }
        }
    };
    if mod_idxs.is_empty() {
        return place_leaf(region, rng, eval, origin);
    }

    // The common ore pipeline produces identical starting positions and
    // exactly one X/Z and Y per repetition. Finish each leaf before drawing
    // the next position, as in the depth-first modifier stack below.
    let mut any = false;
    let modifiers = &data_placed::PLACEMENT_MODIFIERS;
    if active_biome_check.is_none()
        && let &[count, square, height, biome] = mod_idxs
        && let StaticPlacementModifier::Count(dist) = modifiers[count]
        && matches!(modifiers[square], StaticPlacementModifier::InSquare)
        && let StaticPlacementModifier::HeightRange(range) = modifiers[height]
        && matches!(modifiers[biome], StaticPlacementModifier::Biome)
    {
        for _ in 0..eval_int_dist(dist, rng).clamp(0, 4096) {
            let x = origin[0] + rng.next_int_bound(16);
            let z = origin[2] + rng.next_int_bound(16);
            let y = eval_height_dist(
                range,
                rng,
                region.min_y(),
                region.height() as i32,
                region.sea_level(),
            );
            any |= place_leaf(region, rng, eval, [x, y, z]);
        }
        return any;
    }

    let mut stack: Vec<([i32; 3], usize)> = vec![(origin, 0)];
    let mut modified_positions: Vec<[i32; 3]> = Vec::new();
    while let Some((pos, mod_idx)) = stack.pop() {
        modified_positions.clear();
        apply_placement_modifier(
            data_placed::PLACEMENT_MODIFIERS[mod_idxs[mod_idx]],
            active_biome_check,
            region,
            rng,
            eval,
            pos,
            &mut modified_positions,
        );
        let next_mod = mod_idx + 1;
        if next_mod < mod_idxs.len() {
            for &next_pos in modified_positions.iter().rev() {
                stack.push((next_pos, next_mod));
            }
        } else {
            for &next_pos in &modified_positions {
                any |= place_leaf(region, rng, eval, next_pos);
            }
        }
    }
    any
}

fn apply_placement_modifier(
    modifier: StaticPlacementModifier,
    active_biome_check: Option<(PlacedFeatureId, usize)>,
    region: &dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    pos: [i32; 3],
    out: &mut Vec<[i32; 3]>,
) {
    match modifier {
        StaticPlacementModifier::Biome => {
            if let Some((pf_id, step)) = active_biome_check {
                let local_biome = region.get_biome(pos[0], pos[1], pos[2]);
                if biome_features_for_step(local_biome, step).contains(&pf_id) {
                    out.push(pos);
                }
            } else {
                out.push(pos);
            }
        }
        StaticPlacementModifier::BlockPredicateFilter(pred) => {
            if eval_block_predicate(pred, region, eval, pos) {
                out.push(pos);
            }
        }
        StaticPlacementModifier::Count(dist_idx) => {
            let count = eval_int_dist(dist_idx, rng).clamp(0, 4096);
            for _ in 0..count {
                out.push(pos);
            }
        }
        StaticPlacementModifier::CountOnEveryLayer(dist_idx) => {
            let bedrock_id = blocks::block_from_name("bedrock");
            let water_id = blocks::block_from_name("water");
            let lava_id = blocks::block_from_name("lava");
            let is_empty_layer_block = |st: VanillaBlockState| -> bool {
                if blocks::is_air(st) {
                    return true;
                }
                let bid = blocks::state_to_block(st);
                bid.is_some() && (bid == water_id || bid == lava_id)
            };
            let min_y = region.min_y();
            let mut layer = 0_i32;
            loop {
                let mut found_any = false;
                let mut i = 0_i32;
                while i < eval_int_dist(dist_idx, rng).clamp(0, 256) {
                    let x = rng.next_int_bound(16) + pos[0];
                    let z = rng.next_int_bound(16) + pos[2];
                    let start_y = region.get_height(HeightmapType::MotionBlocking, x, z);
                    let mut current_layer = 0_i32;
                    let mut current_block = region.get_block(x, start_y, z);
                    let mut y = start_y;
                    while y > min_y {
                        let below_block = region.get_block(x, y - 1, z);
                        if !is_empty_layer_block(below_block)
                            && is_empty_layer_block(current_block)
                            && blocks::state_to_block(below_block) != bedrock_id
                        {
                            if current_layer == layer {
                                out.push([x, y, z]);
                                found_any = true;
                                break;
                            }
                            current_layer += 1;
                        }
                        current_block = below_block;
                        y -= 1;
                    }
                    i += 1;
                }
                layer += 1;
                if !found_any {
                    break;
                }
            }
        }
        StaticPlacementModifier::Cuboid {
            xz_size,
            y_size,
            include_edges,
            include_interior,
        } => {
            let r_xz = eval_int_dist(xz_size, rng);
            let r_y = eval_int_dist(y_size, rng);
            for dx in -r_xz..=r_xz {
                for dy in -r_y..=r_y {
                    for dz in -r_xz..=r_xz {
                        let is_edge = dx.abs() == r_xz || dy.abs() == r_y || dz.abs() == r_xz;
                        if (is_edge && include_edges) || (!is_edge && include_interior) {
                            out.push([pos[0] + dx, pos[1] + dy, pos[2] + dz]);
                        }
                    }
                }
            }
        }
        StaticPlacementModifier::EnvironmentScan {
            direction,
            target_cond,
            allowed_cond,
            max_steps,
        } => {
            // Only start scanning from an allowed block. The first disallowed
            // block reached by stepping can still be the target surface.
            if !eval_block_predicate(allowed_cond, region, eval, pos) {
                return;
            }
            let step = direction.step();
            let mut cur = pos;
            for _ in 0..=max_steps {
                if eval_block_predicate(target_cond, region, eval, cur) {
                    out.push(cur);
                    break;
                }
                if !eval_block_predicate(allowed_cond, region, eval, cur) {
                    break;
                }
                cur = [cur[0] + step[0], cur[1] + step[1], cur[2] + step[2]];
                if cur[1] < region.min_y() || cur[1] > region.max_y() {
                    break;
                }
            }
        }
        StaticPlacementModifier::FixedPlacement { start, len } => {
            for &p in &data_placed::FIXED_POSITIONS[start..start + len] {
                if (p[0] >> 4) == (pos[0] >> 4) && (p[2] >> 4) == (pos[2] >> 4) {
                    out.push(p);
                }
            }
        }
        StaticPlacementModifier::HeightRange(h_dist) => {
            let y = eval_height_dist(
                h_dist,
                rng,
                region.min_y(),
                region.height() as i32,
                region.sea_level(),
            );
            out.push([pos[0], y, pos[2]]);
        }
        StaticPlacementModifier::Heightmap(hm) => {
            let y = region.get_height(hm, pos[0], pos[2]);
            if y > region.min_y() {
                out.push([pos[0], y, pos[2]]);
            }
        }
        StaticPlacementModifier::InSquare => {
            let x = pos[0] + rng.next_int_bound(16);
            let z = pos[2] + rng.next_int_bound(16);
            out.push([x, pos[1], z]);
        }
        StaticPlacementModifier::NoiseBasedCount {
            ratio,
            factor,
            offset,
        } => {
            let n =
                eval.biome_info_noise_2d(f64::from(pos[0]) / factor, f64::from(pos[2]) / factor);
            let count = ((n + offset) * f64::from(ratio)).ceil() as i32;
            for _ in 0..count.clamp(0, 1024) {
                out.push(pos);
            }
        }
        StaticPlacementModifier::NoiseThresholdCount {
            noise_level,
            below_noise,
            above_noise,
        } => {
            let n = eval.biome_info_noise_2d(f64::from(pos[0]) / 200.0, f64::from(pos[2]) / 200.0);
            let count = if n < noise_level {
                below_noise
            } else {
                above_noise
            };
            for _ in 0..count.clamp(0, 1024) {
                out.push(pos);
            }
        }
        StaticPlacementModifier::Offset { x, y, z } => {
            out.push([
                pos[0] + eval_int_dist(x, rng),
                pos[1] + eval_int_dist(y, rng),
                pos[2] + eval_int_dist(z, rng),
            ]);
        }
        StaticPlacementModifier::RandomChance(chance) => {
            if rng.next_float() < chance {
                out.push(pos);
            }
        }
        StaticPlacementModifier::RandomlySelected { start, len } => {
            if len > 0 {
                let pick = rng.next_int_bound(len as i32) as usize;
                let sub_idx = data_placed::RANDOM_SEL_MOD_LISTS[start + pick];
                apply_placement_modifier(
                    data_placed::PLACEMENT_MODIFIERS[sub_idx],
                    active_biome_check,
                    region,
                    rng,
                    eval,
                    pos,
                    out,
                );
            }
        }
        StaticPlacementModifier::RarityFilter(chance) => {
            if chance <= 1 || rng.next_float() < (1.0 / (chance as f32)) {
                out.push(pos);
            }
        }
        StaticPlacementModifier::SurfaceRelativeThresholdFilter {
            heightmap,
            min_inclusive,
            max_inclusive,
        } => {
            let surface_y = region.get_height(heightmap, pos[0], pos[2]);
            let min_ok = pos[1] >= surface_y.saturating_add(min_inclusive);
            let max_ok = pos[1] <= surface_y.saturating_add(max_inclusive);
            if min_ok && max_ok {
                out.push(pos);
            }
        }
        StaticPlacementModifier::SurfaceWaterDepthFilter(max_depth) => {
            let world_surf = region.get_height(HeightmapType::WorldSurfaceWg, pos[0], pos[2]);
            let ocean_floor = region.get_height(HeightmapType::OceanFloorWg, pos[0], pos[2]);
            if world_surf - ocean_floor <= max_depth {
                out.push(pos);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// FeatureSorter (`FeatureSorter.java:33-147`) & Chunk Decoration Entry Points
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureCycleError {
    pub involved_biomes: Vec<BiomeId>,
}

impl std::fmt::Display for FeatureCycleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Feature order cycle found, involved biomes: {:?}",
            self.involved_biomes
        )
    }
}

impl std::error::Error for FeatureCycleError {}

#[derive(Debug, Clone)]
pub struct StepFeatureData {
    pub features: Vec<PlacedFeatureId>,
    index_mapping: [i32; PLACED_FEATURE_COUNT],
}

impl StepFeatureData {
    pub fn new(features: Vec<PlacedFeatureId>) -> Self {
        let mut index_mapping = [-1_i32; PLACED_FEATURE_COUNT];
        for (idx, &pf) in features.iter().enumerate() {
            let slot = pf as usize;
            if slot < PLACED_FEATURE_COUNT {
                index_mapping[slot] = idx as i32;
            }
        }
        Self {
            features,
            index_mapping,
        }
    }

    #[inline]
    pub fn index_of(&self, feature: PlacedFeatureId) -> Option<usize> {
        let slot = feature as usize;
        if slot >= PLACED_FEATURE_COUNT {
            return None;
        }
        let idx = self.index_mapping[slot];
        if idx >= 0 { Some(idx as usize) } else { None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct FeatureSortNode {
    step: usize,
    feature_index: usize,
    feature: PlacedFeatureId,
}

fn graph_depth_first_search(
    edges: &BTreeMap<FeatureSortNode, BTreeSet<FeatureSortNode>>,
    discovered: &mut BTreeSet<FeatureSortNode>,
    currently_visiting: &mut BTreeSet<FeatureSortNode>,
    reverse_topological_order: &mut Vec<FeatureSortNode>,
    current: FeatureSortNode,
) -> bool {
    if discovered.contains(&current) {
        return false;
    }
    if currently_visiting.contains(&current) {
        return true;
    }
    currently_visiting.insert(current);
    if let Some(neighbors) = edges.get(&current) {
        for &next in neighbors {
            if graph_depth_first_search(
                edges,
                discovered,
                currently_visiting,
                reverse_topological_order,
                next,
            ) {
                return true;
            }
        }
    }
    currently_visiting.remove(&current);
    discovered.insert(current);
    reverse_topological_order.push(current);
    false
}

/// Topological feature sorter matching `net.minecraft.world.level.biome.FeatureSorter`.
pub struct FeatureSorter;

impl FeatureSorter {
    /// Builds per-step globally ordered `PlacedFeatureId` tables across `feature_sources`,
    /// matching `FeatureSorter.buildFeaturesPerStep` (`FeatureSorter.java:33-147`).
    pub fn build_features_per_step(
        feature_sources: &[BiomeId],
        try_reducing_error: bool,
    ) -> Result<Vec<StepFeatureData>, FeatureCycleError> {
        let mut feature_index: [Option<usize>; PLACED_FEATURE_COUNT] = [None; PLACED_FEATURE_COUNT];
        let mut next_feature_index = 0_usize;
        let mut edges: BTreeMap<FeatureSortNode, BTreeSet<FeatureSortNode>> = BTreeMap::new();
        let mut max_step = 0_usize;

        for &biome in feature_sources {
            let mut per_biome: Vec<FeatureSortNode> = Vec::new();
            for step in 0..GenerationStep::COUNT {
                let features = biome_features_for_step(biome, step);
                if !features.is_empty() {
                    max_step = max_step.max(step + 1);
                }
                for &pf in features {
                    let slot = pf as usize;
                    let idx = match feature_index[slot] {
                        Some(existing) => existing,
                        None => {
                            let assigned = next_feature_index;
                            next_feature_index += 1;
                            feature_index[slot] = Some(assigned);
                            assigned
                        }
                    };
                    per_biome.push(FeatureSortNode {
                        step,
                        feature_index: idx,
                        feature: pf,
                    });
                }
            }
            for i in 0..per_biome.len() {
                let adj = edges.entry(per_biome[i]).or_default();
                if i + 1 < per_biome.len() {
                    adj.insert(per_biome[i + 1]);
                }
            }
        }

        let mut discovered = BTreeSet::new();
        let mut currently_visiting = BTreeSet::new();
        let mut sorted_features = Vec::with_capacity(edges.len());
        for &node in edges.keys() {
            if !discovered.contains(&node)
                && graph_depth_first_search(
                    &edges,
                    &mut discovered,
                    &mut currently_visiting,
                    &mut sorted_features,
                    node,
                )
            {
                if !try_reducing_error {
                    return Err(FeatureCycleError {
                        involved_biomes: feature_sources.to_vec(),
                    });
                }
                let mut reduced = feature_sources.to_vec();
                loop {
                    let last_len = reduced.len();
                    let mut i = 0_usize;
                    while i < reduced.len() {
                        let removed = reduced.remove(i);
                        if Self::build_features_per_step(&reduced, false).is_ok() {
                            reduced.insert(i, removed);
                            i += 1;
                        }
                    }
                    if last_len == reduced.len() {
                        break;
                    }
                }
                return Err(FeatureCycleError {
                    involved_biomes: reduced,
                });
            }
        }

        sorted_features.reverse();
        let step_count = max_step.max(GenerationStep::COUNT);
        let mut out = Vec::with_capacity(step_count);
        for step in 0..step_count {
            let features_in_step: Vec<PlacedFeatureId> = sorted_features
                .iter()
                .filter(|node| node.step == step)
                .map(|node| node.feature)
                .collect();
            out.push(StepFeatureData::new(features_in_step));
        }
        Ok(out)
    }

    /// Global topological feature order across all `67` MC 26.3 biomes (`OnceLock`-cached).
    pub fn global() -> &'static [StepFeatureData] {
        static GLOBAL: OnceLock<Vec<StepFeatureData>> = OnceLock::new();
        GLOBAL
            .get_or_init(|| {
                let all_biomes: Vec<BiomeId> =
                    (0..BIOME_COUNT).map(|i| BiomeId(i as u16)).collect();
                Self::build_features_per_step(&all_biomes, true).unwrap_or_else(|_| {
                    vec![StepFeatureData::new(Vec::new()); GenerationStep::COUNT]
                })
            })
            .as_slice()
    }

    /// Per-dimension topological feature order matching `ChunkGenerator`'s `biomeSource.possibleBiomes()`.
    pub fn for_dimension(dim: BiomeDimension) -> &'static [StepFeatureData] {
        static OVERWORLD: OnceLock<Vec<StepFeatureData>> = OnceLock::new();
        static NETHER: OnceLock<Vec<StepFeatureData>> = OnceLock::new();
        static END: OnceLock<Vec<StepFeatureData>> = OnceLock::new();
        let build = |target_dim: BiomeDimension| -> Vec<StepFeatureData> {
            // Feature indices are seeded by the first encounter of each biome
            // in the source. Registry IDs need not follow climate parameter order.
            let mut biomes = Vec::with_capacity(BIOME_COUNT);
            if target_dim == BiomeDimension::Overworld
                && let Ok(points) =
                    crate::vanilla_biomes::OverworldBiomeBuilder::new().build_parameter_list()
            {
                let mut seen = [false; BIOME_COUNT];
                for &(_, id) in points.values() {
                    if !seen[usize::from(id.0)] {
                        seen[usize::from(id.0)] = true;
                        biomes.push(id);
                    }
                }
            } else {
                biomes.extend(
                    (0..BIOME_COUNT)
                        .map(|i| BiomeId(i as u16))
                        .filter(|&b| biome_meta(b).is_some_and(|m| m.dimension == target_dim)),
                );
            }
            Self::build_features_per_step(&biomes, true)
                .unwrap_or_else(|_| vec![StepFeatureData::new(Vec::new()); GenerationStep::COUNT])
        };
        match dim {
            BiomeDimension::Overworld => OVERWORLD
                .get_or_init(|| build(BiomeDimension::Overworld))
                .as_slice(),
            BiomeDimension::Nether => NETHER
                .get_or_init(|| build(BiomeDimension::Nether))
                .as_slice(),
            BiomeDimension::End => END.get_or_init(|| build(BiomeDimension::End)).as_slice(),
            BiomeDimension::Void => Self::global(),
        }
    }
}

fn select_feature_sorter_for_biomes(biomes: &[BiomeId]) -> &'static [StepFeatureData] {
    let mut common_dim: Option<BiomeDimension> = None;
    for &b in biomes {
        let Some(meta) = biome_meta(b) else {
            return FeatureSorter::global();
        };
        match common_dim {
            None => common_dim = Some(meta.dimension),
            Some(prev) if prev != meta.dimension => return FeatureSorter::global(),
            Some(_) => {}
        }
    }
    match common_dim {
        Some(dim) => FeatureSorter::for_dimension(dim),
        None => FeatureSorter::global(),
    }
}

// A structure's packed chunk references are visited in descending hash-table
// slot order, with the reserved zero key first. Overlapping starts share the
// step's random stream, so visiting the same chunks in scan order changes both.
fn order_structure_references(starts: &mut [&StructureStart]) {
    if starts.len() < 2 {
        return;
    }
    let capacity = (starts.len() * 4).div_ceil(3).next_power_of_two().max(32);
    let mut slots = vec![None; capacity + 1];
    for &start in starts.iter() {
        let pos = start.chunk_pos;
        let key = (u64::from(pos.z as u32) << 32) | u64::from(pos.x as u32);
        let slot = if key == 0 {
            capacity
        } else {
            let hash = key.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let hash = hash ^ (hash >> 32);
            let mut index = (hash ^ (hash >> 16)) as usize & (capacity - 1);
            while slots[index].is_some() {
                index = (index + 1) & (capacity - 1);
            }
            index
        };
        slots[slot] = Some(start);
    }
    for (out, start) in starts.iter_mut().zip(slots.into_iter().rev().flatten()) {
        *out = start;
    }
}

type FeatureBits = [u64; PLACED_FEATURE_COUNT.div_ceil(64)];

// Index by sorter position to keep feature seed order, including entries
// shared by several biomes or repeated within one biome.
fn feature_coverage(
    step: usize,
    data: &StepFeatureData,
    biomes: &[BiomeId],
) -> (FeatureBits, FeatureBits) {
    let mut any = FeatureBits::default();
    let mut all = [u64::MAX; PLACED_FEATURE_COUNT.div_ceil(64)];
    for &biome in biomes {
        let mut current = FeatureBits::default();
        for &id in biome_features_for_step(biome, step) {
            if let Some(i) = data.index_of(id) {
                current[i / 64] |= 1 << (i % 64);
            }
        }
        for i in 0..current.len() {
            any[i] |= current[i];
            all[i] &= current[i];
        }
    }
    (any, all)
}

/// Applies all `11` `GenerationStep.Decoration` steps (`structures` + `FeatureSorter` features)
/// deterministically across `target_chunk` within the `3x3` staged chunk window (`region`),
/// matching `ChunkGenerator.applyBiomeDecoration` (`ChunkGenerator.java:347-483`).
pub fn apply_biome_decoration_with_structures(
    world_seed: i64,
    region: &mut dyn WorldGenRegion,
    target_chunk: ChunkPos,
    structure_starts: &[StructureStart],
    writable_area: BoundingBox,
    eval: &mut FeatureEvalContext,
) -> StructureMetadataBuffer {
    let origin = [target_chunk.x << 4, region.min_y(), target_chunk.z << 4];
    let mut rng = WorldgenRandom::new_xoroshiro(world_seed);
    let deco_seed = rng.set_decoration_seed(world_seed, origin[0], origin[2]);

    let (possible_biomes, complete) = if let Some(staged) = region.staged_window() {
        staged.decoration_biomes(target_chunk)
    } else {
        (region.collect_biomes_in_3x3(target_chunk), false)
    };
    let feature_list = select_feature_sorter_for_biomes(&possible_biomes);
    let mut structure_meta = StructureMetadataBuffer::default();

    for step in 0..GenerationStep::COUNT {
        #[cfg(test)]
        let _step = crate::vanilla_generator::profile::Stage::start(10 + step);
        let step_enum = GenerationStep::ALL[step];
        if !structure_starts.is_empty() {
            let mut sink = RegionStructureSink::new(region);
            for (struct_idx, &struct_id) in structures_for_step(step_enum).iter().enumerate() {
                rng.set_feature_seed(deco_seed, struct_idx, step);
                let mut references: Vec<_> = structure_starts
                    .iter()
                    .filter(|start| {
                        start.structure_id == struct_id
                            && start.bounding_box.intersects(writable_area)
                    })
                    .collect();
                order_structure_references(&mut references);
                for start in references {
                    place_structure_start_with_rng(
                        start,
                        world_seed,
                        writable_area,
                        &mut sink,
                        &mut rng,
                    );
                }
            }
            structure_meta.loot_chests.extend(sink.meta.loot_chests);
            structure_meta.spawners.extend(sink.meta.spawners);
            structure_meta
                .block_entities
                .extend(sink.meta.block_entities);
            structure_meta.entities.extend(sink.meta.entities);
        }

        if let Some(step_data) = feature_list.get(step) {
            let (any, all) = feature_coverage(step, step_data, &possible_biomes);
            for (global_idx, &pf_id) in step_data.features.iter().enumerate() {
                let word = global_idx / 64;
                let bit = 1 << (global_idx % 64);
                if any[word] & bit == 0 {
                    continue;
                }
                let universal = complete && all[word] & bit != 0;
                rng.set_feature_seed(deco_seed, global_idx, step);
                let _ = place_placed_ref_with_biome(
                    PlacedRef::Named(pf_id),
                    (!universal).then_some((pf_id, step)),
                    region,
                    &mut rng,
                    eval,
                    origin,
                );
            }
        }
    }

    structure_meta
}

/// Applies all `11` `GenerationStep.Decoration` steps deterministically across `target_chunk`
/// within the `3x3` staged chunk window (`region`) using a caller-supplied `FeatureEvalContext`.
pub fn apply_biome_decoration_for_chunk_with_eval(
    world_seed: i64,
    region: &mut dyn WorldGenRegion,
    target_chunk: ChunkPos,
    eval: &mut FeatureEvalContext,
) {
    let empty_clip = BoundingBox::new(0, 0, 0, -1, -1, -1);
    let _ = apply_biome_decoration_with_structures(
        world_seed,
        region,
        target_chunk,
        &[],
        empty_clip,
        eval,
    );
}

/// Applies all `11` `GenerationStep.Decoration` steps deterministically across `target_chunk`.
pub fn apply_biome_decoration_for_chunk(
    world_seed: i64,
    region: &mut dyn WorldGenRegion,
    target_chunk: ChunkPos,
) {
    let mut eval = FeatureEvalContext::new();
    apply_biome_decoration_for_chunk_with_eval(world_seed, region, target_chunk, &mut eval);
}

/// Applies all `11` `GenerationStep.Decoration` steps deterministically across `region.center_chunk()`.
/// Writes are bounded inside the `3x3` staged chunk window (`region`).
pub fn apply_biome_decoration(world_seed: i64, region: &mut dyn WorldGenRegion) {
    let center = region.center_chunk();
    apply_biome_decoration_for_chunk(world_seed, region, center);
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_biomes::{
        BIOME_BASALT_DELTAS, BIOME_CRIMSON_FOREST, BIOME_DESERT, BIOME_FOREST, BIOME_PLAINS,
        BIOME_THE_END,
    };

    #[test]
    fn registries_match_vanilla_26_3_counts_and_lookups() -> Result<(), FeatureError> {
        assert_eq!(CONFIGURED_FEATURE_COUNT, 240);
        assert_eq!(PLACED_FEATURE_COUNT, 273);
        assert_eq!(NAMED_BSP_COUNT, 8);
        assert_eq!(BLOCK_TAG_COUNT, 42);

        for &cid in &ConfiguredFeatureId::ALL {
            assert_eq!(ConfiguredFeatureId::from_name(cid.name()), Some(cid));
        }
        for &pid in &PlacedFeatureId::ALL {
            assert_eq!(PlacedFeatureId::from_name(pid.name()), Some(pid));
        }

        // Plains biome has underground ores & vegetation
        let plains_ores =
            biome_features_for_step(BIOME_PLAINS, GenerationStep::UndergroundOres as usize);
        assert!(!plains_ores.is_empty());
        // Basalt deltas has basalt features
        let basalt_step7 = biome_features_for_step(
            BIOME_BASALT_DELTAS,
            GenerationStep::UndergroundDecoration as usize,
        );
        assert!(!basalt_step7.is_empty());
        // The End has end_platform / end_spike etc.
        let end_total: usize = (0..GenerationStep::COUNT)
            .map(|s| biome_features_for_step(BIOME_THE_END, s).len())
            .sum();
        assert!(end_total > 0);
        Ok(())
    }

    #[test]
    fn universal_ore_filters_keep_the_same_writes_and_random_draws() -> Result<(), FeatureError> {
        let mut a = StagedChunkRegion::new_filled(
            31,
            ChunkPos { x: -1, z: 2 },
            -64,
            384,
            63,
            crate::vanilla_router::BLOCK_STONE,
            BIOME_PLAINS,
        )?;
        a.record_writes();
        let mut b = a.clone();
        let step = GenerationStep::UndergroundOres as usize;
        let mut first = FeatureEvalContext::new();
        let mut second = FeatureEvalContext::new();
        for &id in biome_features_for_step(BIOME_PLAINS, step) {
            let mut r1 = WorldgenRandom::new_xoroshiro(id as i64);
            let mut r2 = WorldgenRandom::new_xoroshiro(id as i64);
            let origin = [-16, -64, 32];
            let fast = place_placed_ref_with_biome(
                PlacedRef::Named(id),
                None,
                &mut a,
                &mut r1,
                &mut first,
                origin,
            );
            let general = place_placed_ref_with_biome(
                PlacedRef::Named(id),
                Some((id, step)),
                &mut b,
                &mut r2,
                &mut second,
                origin,
            );
            assert_eq!(fast, general);
            assert_eq!(r1.next_long(), r2.next_long());
        }
        assert!(a.chunks == b.chunks);
        assert!(a.write_mask == b.write_mask);
        Ok(())
    }

    #[test]
    fn feature_coverage_matches_individual_biome_filters() -> Result<(), FeatureError> {
        let center = ChunkPos { x: -1, z: 0 };
        let mut region = StagedChunkRegion::new_filled(
            7,
            center,
            -4,
            16,
            0,
            VanillaBlockState::AIR,
            BIOME_PLAINS,
        )?;
        assert!(region.decoration_biomes(center).1);
        for slot in 0..9 {
            region.set_chunk_biomes_quart(slot, vec![BIOME_FOREST; 16]);
        }
        // An exterior sample can return plains even if all quarts are forest.
        assert!(!region.decoration_biomes(center).1);
        region.set_chunk_biomes_quart(0, vec![BIOME_PLAINS; 16]);
        assert!(region.decoration_biomes(center).1);
        assert!(!region.decoration_biomes(ChunkPos { x: 0, z: 0 }).1);
        region.set_chunk_biomes_quart(0, vec![BIOME_PLAINS; 15]);
        assert!(!region.decoration_biomes(center).1);
        region.set_chunk_biomes_quart(1, vec![BIOME_PLAINS; 16]);
        region.set_chunk_biomes_quart(0, vec![BiomeId(u16::MAX); 16]);
        assert!(!region.decoration_biomes(center).1);

        for i in 0..BIOME_COUNT {
            let biomes = [BIOME_FOREST, BiomeId(i as u16), BIOME_PLAINS];
            let list = select_feature_sorter_for_biomes(&biomes);
            for (step, data) in list.iter().enumerate() {
                let (any, all) = feature_coverage(step, data, &biomes);
                for (idx, &id) in data.features.iter().enumerate() {
                    let present = |&b| biome_features_for_step(b, step).contains(&id);
                    let mask = 1 << (idx % 64);
                    assert_eq!(any[idx / 64] & mask != 0, biomes.iter().any(present));
                    assert_eq!(all[idx / 64] & mask != 0, biomes.iter().all(present));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn ore_probes_follow_point_and_bulk_edits() -> Result<(), FeatureError> {
        let air = VanillaBlockState::AIR;
        let stone = crate::vanilla_router::BLOCK_STONE;
        let mut region = StagedChunkRegion::new_filled(
            0,
            ChunkPos { x: 0, z: 0 },
            -4,
            16,
            0,
            air,
            BIOME_PLAINS,
        )?;
        let floor = |r: &StagedChunkRegion| r.get_height(HeightmapType::OceanFloorWg, -1, 3);
        region.bound_occupied_height(0);
        assert_eq!(region.ocean_floor_ceiling(), -4);
        assert_eq!(floor(&region), -4);
        assert!(region.set_block(-1, 7, 3, stone));
        assert_eq!(region.ocean_floor_ceiling(), 8);
        assert!(region.set_block(-1, 1, 3, stone));
        assert_eq!(floor(&region), 8);
        assert!(region.set_block(-1, 7, 3, air));
        assert_eq!(floor(&region), 2);
        let column = region
            .chunk_blocks_mut(-1, 0)
            .ok_or(FeatureError::EmptyChunkStorage)?;
        column[(15 + 3 * 16) * 16 + 15] = stone;
        assert_eq!(region.ocean_floor_ceiling(), 12);
        assert_eq!(floor(&region), 12);
        assert_eq!(region.get_height(HeightmapType::OceanFloor, 15, 3), -4);
        Ok(())
    }

    #[test]
    fn climate_encounter_order_controls_decoration_seeds() {
        let step = GenerationStep::VegetalDecoration as usize;
        let features = &FeatureSorter::for_dimension(BiomeDimension::Overworld)[step];
        assert_eq!(features.index_of(PlacedFeatureId::CaveVines), Some(31));
        assert_eq!(
            features.index_of(PlacedFeatureId::SeagrassNormal),
            Some(104)
        );
    }

    #[test]
    fn very_biased_spring_reaches_exposed_deepslate() {
        let mut rng = WorldgenRandom::new_xoroshiro(-2026);
        let seed = rng.set_decoration_seed(-2026, 0, 0);
        rng.set_feature_seed(seed, 1, GenerationStep::FluidSprings as usize);
        assert_eq!((rng.next_int_bound(16), rng.next_int_bound(16)), (14, 12));
        let feature = data_placed::PLACED_FEATURES[PlacedFeatureId::SpringLava as usize];
        let modifiers =
            &data_placed::PLACED_MOD_LISTS[feature.mod_start..feature.mod_start + feature.mod_len];
        let height = modifiers
            .iter()
            .find_map(|&i| match data_placed::PLACEMENT_MODIFIERS[i] {
                StaticPlacementModifier::HeightRange(range) => {
                    Some(eval_height_dist(range, &mut rng, -64, 384, 63))
                }
                _ => None,
            });
        assert_eq!(height, Some(-33));
    }

    #[test]
    fn decoration_seeding_and_bounded_3x3_region_are_deterministic_and_safe()
    -> Result<(), FeatureError> {
        let mut r1 = WorldgenRandom::new_xoroshiro(12345);
        let mut r2 = WorldgenRandom::new_xoroshiro(12345);
        let s1 = r1.set_decoration_seed(12345, -16, 32);
        let s2 = r2.set_decoration_seed(12345, -16, 32);
        assert_eq!(s1, s2);
        r1.set_feature_seed(s1, 3, GenerationStep::UndergroundOres as usize);
        r2.set_feature_seed(s2, 3, GenerationStep::UndergroundOres as usize);
        assert_eq!(r1.next_long(), r2.next_long());

        let stone =
            blocks::default_state_by_name("stone").ok_or(FeatureError::EmptyChunkStorage)?;
        let mut region = StagedChunkRegion::new_filled(
            42,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            stone,
            BIOME_PLAINS,
        )?;
        // Inside 3x3 chunk window (-16..31) succeeds
        assert!(region.in_bounds(-16, 0, -16));
        assert!(region.in_bounds(31, 0, 31));
        assert!(region.set_block(-16, 10, -16, stone));
        // Outside 3x3 chunk window (-17 or 32) is cleanly rejected without panic or cascading chunkgen
        assert!(!region.in_bounds(-17, 0, 0));
        assert!(!region.in_bounds(32, 0, 0));
        assert!(!region.set_block(32, 10, 0, stone));
        Ok(())
    }

    #[test]
    fn overworld_nether_and_end_features_place_cleanly() -> Result<(), FeatureError> {
        let stone =
            blocks::default_state_by_name("stone").ok_or(FeatureError::EmptyChunkStorage)?;
        let air = blocks::default_state_by_name("air").ok_or(FeatureError::EmptyChunkStorage)?;
        let grass =
            blocks::default_state_by_name("grass_block").ok_or(FeatureError::EmptyChunkStorage)?;
        let dirt = blocks::default_state_by_name("dirt").ok_or(FeatureError::EmptyChunkStorage)?;
        let netherrack =
            blocks::default_state_by_name("netherrack").ok_or(FeatureError::EmptyChunkStorage)?;
        let end_stone =
            blocks::default_state_by_name("end_stone").ok_or(FeatureError::EmptyChunkStorage)?;

        // 1. Overworld: Oak tree + Coal ore + Amethyst geode + End-to-end Plains decoration
        let mut ow = StagedChunkRegion::new_filled(
            777,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            air,
            BIOME_FOREST,
        )?;
        for cx in -1..=1 {
            for cz in -1..=1 {
                for lx in 0..16 {
                    for lz in 0..16 {
                        let x = (cx << 4) + lx;
                        let z = (cz << 4) + lz;
                        for y in -64..=63 {
                            let _ = ow.set_block(x, y, z, stone);
                        }
                        let _ = ow.set_block(x, 62, z, dirt);
                        let _ = ow.set_block(x, 63, z, grass);
                    }
                }
            }
        }
        let mut rng = WorldgenRandom::new_xoroshiro(777);
        assert!(place_named_configured_feature(
            ConfiguredFeatureId::Oak,
            &mut ow,
            &mut rng,
            [8, 64, 8]
        ));
        assert!(place_named_configured_feature(
            ConfiguredFeatureId::OreCoal,
            &mut ow,
            &mut rng,
            [8, 24, 8]
        ));
        assert!(place_named_configured_feature(
            ConfiguredFeatureId::AmethystGeode,
            &mut ow,
            &mut rng,
            [8, 0, 8]
        ));

        let mut ow_deco_a = StagedChunkRegion::new_filled(
            2026,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            air,
            BIOME_DESERT,
        )?;
        for cx in -1..=1 {
            for cz in -1..=1 {
                for lx in 0..16 {
                    for lz in 0..16 {
                        let x = (cx << 4) + lx;
                        let z = (cz << 4) + lz;
                        for y in -64..=63 {
                            let _ = ow_deco_a.set_block(x, y, z, stone);
                        }
                    }
                }
            }
        }
        let mut ow_deco_b = ow_deco_a.clone();
        apply_biome_decoration(2026, &mut ow_deco_a);
        apply_biome_decoration(2026, &mut ow_deco_b);
        assert_eq!(ow_deco_a.center_blocks(), ow_deco_b.center_blocks());

        // 2. Nether: Crimson fungus + Basalt column
        let mut nether = StagedChunkRegion::new_filled(
            888,
            ChunkPos { x: 0, z: 0 },
            0,
            128,
            31,
            air,
            BIOME_CRIMSON_FOREST,
        )?;
        let crimson_nylium = blocks::default_state_by_name("crimson_nylium")
            .ok_or(FeatureError::EmptyChunkStorage)?;
        for x in 0..16 {
            for z in 0..16 {
                for y in 0..=32 {
                    let _ = nether.set_block(x, y, z, netherrack);
                }
                let _ = nether.set_block(x, 32, z, crimson_nylium);
            }
        }
        assert!(place_named_configured_feature(
            ConfiguredFeatureId::CrimsonFungus,
            &mut nether,
            &mut rng,
            [8, 33, 8]
        ));
        assert_ne!(nether.get_block(8, 33, 8), air);

        // 3. End: End podium
        let mut end = StagedChunkRegion::new_filled(
            999,
            ChunkPos { x: 0, z: 0 },
            0,
            128,
            0,
            air,
            BIOME_THE_END,
        )?;
        for x in -8..=8 {
            for z in -8..=8 {
                let _ = end.set_block(x, 60, z, end_stone);
            }
        }
        assert!(place_named_configured_feature(
            ConfiguredFeatureId::EndPodiumInactive,
            &mut end,
            &mut rng,
            [0, 61, 0]
        ));
        let bedrock =
            blocks::default_state_by_name("bedrock").ok_or(FeatureError::EmptyChunkStorage)?;
        assert_eq!(end.get_block(0, 62, 0), bedrock);
        Ok(())
    }

    #[test]
    fn uniform_quarts_match_zoom_at_cave_and_region_borders() -> Result<(), FeatureError> {
        let mut region = StagedChunkRegion::new_filled(
            137,
            ChunkPos { x: -1, z: 1 },
            -64,
            128,
            63,
            VanillaBlockState::AIR,
            BIOME_PLAINS,
        )?;
        for slot in [0, 1, 3, 4, 5, 7, 8] {
            let mut quart = vec![BIOME_PLAINS; 16 * 32];
            for column in quart.as_chunks_mut::<32>().0 {
                column[..slot + 1].fill(crate::vanilla_biomes::BIOME_DRIPSTONE_CAVES);
            }
            region.set_chunk_biomes_quart(slot, quart);
        }
        for x in -36..20 {
            for z in -4..52 {
                for y in [-80, -62, -57, -51, -45, -42, -37, -28, 0, 80] {
                    let (a, b, c) = region.biome_manager.zoom_quart(x, y, z);
                    assert_eq!(region.get_biome(x, y, z), region.quart_biome(a, b, c));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn quart_3d_biomes_and_real_nbt_templates_work() -> Result<(), FeatureError> {
        use crate::vanilla_biomes::BIOME_DRIPSTONE_CAVES;

        let air = blocks::default_state_by_name("air").ok_or(FeatureError::EmptyChunkStorage)?;
        let stone =
            blocks::default_state_by_name("stone").ok_or(FeatureError::EmptyChunkStorage)?;
        let sand = blocks::default_state_by_name("sand").ok_or(FeatureError::EmptyChunkStorage)?;
        let sandstone =
            blocks::default_state_by_name("sandstone").ok_or(FeatureError::EmptyChunkStorage)?;
        let suspicious_sand = blocks::default_state_by_name("suspicious_sand")
            .ok_or(FeatureError::EmptyChunkStorage)?;
        let bone_block =
            blocks::default_state_by_name("bone_block").ok_or(FeatureError::EmptyChunkStorage)?;

        // 1. 3D quart biome query & cave biome collection/filtering
        let mut reg = StagedChunkRegion::new_filled(
            1337,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            stone,
            BIOME_PLAINS,
        )?;
        let q_height = 384 / 4; // 96 quart layers
        let mut quart = vec![BIOME_PLAINS; 16 * q_height];
        for lx in 0..4 {
            for lz in 0..4 {
                for qy in 0..16 {
                    // y in -64..0 -> Dripstone Caves
                    quart[(lx + lz * 4) * q_height + qy] = BIOME_DRIPSTONE_CAVES;
                }
            }
        }
        reg.set_chunk_biomes_quart(4, quart);
        assert_eq!(reg.get_biome(4, -32, 4), BIOME_DRIPSTONE_CAVES);
        assert_eq!(reg.get_biome(4, 64, 4), BIOME_PLAINS);
        let mut out_ok = Vec::new();
        let mut out_rej = Vec::new();
        let mut rng = WorldgenRandom::new_xoroshiro(1337);
        let mut eval = FeatureEvalContext::new();
        apply_placement_modifier(
            StaticPlacementModifier::Biome,
            Some((
                PlacedFeatureId::DripstoneCluster,
                GenerationStep::UndergroundDecoration as usize,
            )),
            &reg,
            &mut rng,
            &mut eval,
            [4, -32, 4],
            &mut out_ok,
        );
        apply_placement_modifier(
            StaticPlacementModifier::Biome,
            Some((
                PlacedFeatureId::DripstoneCluster,
                GenerationStep::UndergroundDecoration as usize,
            )),
            &reg,
            &mut rng,
            &mut eval,
            [4, 64, 4],
            &mut out_rej,
        );
        assert_eq!(out_ok.len(), 1);
        assert!(out_rej.is_empty());

        // 2. Real NBT template placement: desert_well + suspicious_sand BlockEntityRecord + fossil
        let mut tmpl_reg = StagedChunkRegion::new_filled(
            5150,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            air,
            BIOME_DESERT,
        )?;
        for x in -16..32 {
            for z in -16..32 {
                for y in -64..=62 {
                    let _ = tmpl_reg.set_block(x, y, z, stone);
                }
                let _ = tmpl_reg.set_block(x, 63, z, sand);
            }
        }
        assert!(place_named_configured_feature(
            ConfiguredFeatureId::DesertWell,
            &mut tmpl_reg,
            &mut rng,
            [8, 64, 8]
        ));
        let mut found_sandstone = false;
        for x in 0..16 {
            for z in 0..16 {
                for y in 61..=70 {
                    if tmpl_reg.get_block(x, y, z) == sandstone {
                        found_sandstone = true;
                    }
                }
            }
        }
        assert!(found_sandstone);
        assert!(!tmpl_reg.block_entities().is_empty());
        assert_eq!(
            tmpl_reg.get_block(
                tmpl_reg.block_entities()[0].pos.x,
                tmpl_reg.block_entities()[0].pos.y,
                tmpl_reg.block_entities()[0].pos.z
            ),
            suspicious_sand
        );

        assert!(place_named_configured_feature(
            ConfiguredFeatureId::FossilCoal,
            &mut tmpl_reg,
            &mut rng,
            [8, 64, 8]
        ));
        let mut found_bone = false;
        for x in -8..24 {
            for z in -8..24 {
                for y in 0..64 {
                    if tmpl_reg.get_block(x, y, z) == bone_block {
                        found_bone = true;
                    }
                }
            }
        }
        assert!(found_bone);
        Ok(())
    }

    #[test]
    fn composed_flora_keeps_supported_pairs_and_respects_column_edges() -> Result<(), String> {
        let air = VanillaBlockState::AIR;
        let grass = blocks::default_state_by_name("grass_block").ok_or("missing grass_block")?;
        let water = blocks::default_state_by_name("water").ok_or("missing water")?;
        let short = blocks::default_state_by_name("short_grass").ok_or("missing short_grass")?;
        let tall = blocks::default_state_by_name("tall_grass").ok_or("missing tall_grass")?;
        let lower = blocks::with_property(tall, "half", "lower").ok_or("missing lower half")?;
        let upper = blocks::with_property(tall, "half", "upper").ok_or("missing upper half")?;
        let cave = blocks::default_state_by_name("cave_air").ok_or("missing cave_air")?;
        let leaves = blocks::default_state_by_name("oak_leaves").ok_or("missing leaves")?;
        let mut columns = [
            [grass, lower, upper],
            [water, lower, upper],
            [cave, short, air],
            [grass, short, upper],
            [leaves, short, air],
            [air, grass, lower],
            [upper, grass, short],
            [grass, lower, leaves],
        ];
        let mut sections = [air; 49];
        sections[14..17].copy_from_slice(&[grass, lower, upper]);
        sections[47..].copy_from_slice(&[lower, upper]);
        check_surface_flora(&mut sections, 49);
        assert_eq!(sections[14..17], [grass, lower, upper]);
        assert_eq!(sections[47..], [air, air]);
        check_surface_flora(columns.as_flattened_mut(), 3);
        assert_eq!(
            columns,
            [
                [grass, lower, upper],
                [water, air, air],
                [cave, air, air],
                [grass, short, air],
                [leaves, air, air],
                [air, grass, air],
                [air, grass, short],
                [grass, air, leaves],
            ]
        );
        Ok(())
    }

    #[test]
    fn would_survive_validates_target_block_rules() -> Result<(), String> {
        let air = VanillaBlockState::AIR;
        let stone = blocks::default_state_by_name("stone").ok_or("missing stone")?;
        let grass = blocks::default_state_by_name("grass_block").ok_or("missing grass_block")?;
        let sand = blocks::default_state_by_name("sand").ok_or("missing sand")?;
        let water = blocks::default_state_by_name("water").ok_or("missing water")?;
        let oak_sapling =
            blocks::default_state_by_name("oak_sapling").ok_or("missing oak_sapling")?;
        let cactus = blocks::default_state_by_name("cactus").ok_or("missing cactus")?;
        let sugar_cane = blocks::default_state_by_name("sugar_cane").ok_or("missing sugar_cane")?;

        let mut reg = StagedChunkRegion::new_filled(
            1234,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            air,
            BIOME_PLAINS,
        )
        .map_err(|e| e.to_string())?;

        // Sapling cannot survive on bare stone or sand, passes on grass_block
        assert!(reg.set_block(4, 63, 4, stone));
        assert!(!eval_would_survive(oak_sapling, &reg, 4, 64, 4));
        assert!(reg.set_block(4, 63, 4, sand));
        assert!(!eval_would_survive(oak_sapling, &reg, 4, 64, 4));
        assert!(reg.set_block(4, 63, 4, grass));
        assert!(eval_would_survive(oak_sapling, &reg, 4, 64, 4));

        // Cactus survives on sand with clear sides, fails when solid block is adjacent
        assert!(reg.set_block(8, 63, 8, sand));
        assert!(eval_would_survive(cactus, &reg, 8, 64, 8));
        assert!(reg.set_block(9, 64, 8, stone));
        assert!(!eval_would_survive(cactus, &reg, 8, 64, 8));

        // Sugar cane requires adjacent water beside supporting ground
        assert!(reg.set_block(12, 63, 12, grass));
        assert!(!eval_would_survive(sugar_cane, &reg, 12, 64, 12));
        assert!(reg.set_block(13, 63, 12, water));
        assert!(eval_would_survive(sugar_cane, &reg, 12, 64, 12));

        // Short grass, flowers, firefly bush, and leaf litter cannot survive above air/water/leaves
        let oak_leaves = blocks::default_state_by_name("oak_leaves").ok_or("missing oak_leaves")?;
        let pumpkin = blocks::default_state_by_name("pumpkin").ok_or("missing pumpkin")?;
        for name in [
            "short_grass",
            "poppy",
            "dandelion",
            "firefly_bush",
            "leaf_litter",
        ] {
            let plant = blocks::default_state_by_name(name).ok_or("missing plant")?;
            assert!(reg.set_block(2, 63, 2, air));
            assert!(!eval_would_survive(plant, &reg, 2, 64, 2));
            assert!(reg.set_block(2, 63, 2, water));
            assert!(!eval_would_survive(plant, &reg, 2, 64, 2));
            assert!(reg.set_block(2, 63, 2, oak_leaves));
            assert!(!eval_would_survive(plant, &reg, 2, 64, 2));
            assert!(reg.set_block(2, 63, 2, grass));
            assert!(eval_would_survive(plant, &reg, 2, 64, 2));
        }
        assert!(reg.set_block(3, 63, 3, grass));
        assert!(eval_would_survive(pumpkin, &reg, 3, 64, 3));

        // Full Overworld chunk generation must never place surface flora on air, water, or leaves
        let mut generator = crate::vanilla_generator::VanillaChunkGenerator::new(
            ironleaf_model::DimensionId::Overworld,
            42,
        )
        .map_err(|e| format!("{e:?}"))?;
        let flora_names = [
            "short_grass",
            "tall_grass",
            "poppy",
            "dandelion",
            "firefly_bush",
            "fern",
            "large_fern",
            "bush",
            "wildflowers",
            "pink_petals",
            "leaf_litter",
        ];
        for cx in -1..=1 {
            for cz in -1..=1 {
                let chunk = generator
                    .generate_chunk(ChunkPos { x: cx, z: cz })
                    .map_err(|e| format!("{e:?}"))?;
                let height = chunk.geometry.height as usize;
                for lx in 0..16_usize {
                    for lz in 0..16_usize {
                        let col = (lz * 16 + lx) * height;
                        for ly in 1..height {
                            let st = chunk.blocks_y_fast[col + ly];
                            if let Some(name) = state_block_name(st)
                                && flora_names.contains(&name)
                            {
                                let lower_half = blocks::get_property(st, "half") != Some("upper");
                                if !lower_half {
                                    continue;
                                }
                                let below_st = chunk.blocks_y_fast[col + ly - 1];
                                assert!(
                                    !blocks::is_air(below_st)
                                        && blocks::fluid_at(below_st).is_none()
                                        && !block_in_tag(below_st, BlockTagId::Leaves),
                                    "floating {name} in ({cx},{cz}) at ({lx},{ly},{lz}) over {:?}",
                                    state_block_name(below_st)
                                );
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn worldgen_random_xoroshiro_matches_bit_random_source_and_marsaglia_gaussian() {
        use crate::xoroshiro::Xoroshiro128PlusPlus;

        let seed = 12345_i64;
        let mut raw = Xoroshiro128PlusPlus::from_seed(seed);
        let mut wgr = WorldgenRandom::new_xoroshiro(seed);

        // 1. next_long() consumes 2 raw draws via next(32) twice
        let hi = (raw.next_u64() >> 32) as u32 as i32;
        let lo = (raw.next_u64() >> 32) as u32 as i32;
        let expected_long = (i64::from(hi) << 32).wrapping_add(i64::from(lo));
        assert_eq!(wgr.next_long(), expected_long);

        // 2. next_bool() checks MSB bit 63 (next(1) != 0)
        let b_word = raw.next_u64();
        assert_eq!(wgr.next_bool(), (b_word >> 63) != 0);

        // 3. next_int_bound(power_of_2) and next_int_bound(non_power_of_2) use next(31)
        let pow2_sample = (raw.next_u64() >> 33) as u32 as i32;
        assert_eq!(
            wgr.next_int_bound(8),
            ((8_i64 * i64::from(pow2_sample)) >> 31) as i32
        );
        let non_pow2 = loop {
            let s = (raw.next_u64() >> 33) as u32 as i32;
            let m = s % 7;
            if s.wrapping_sub(m).wrapping_add(6) >= 0 {
                break m;
            }
        };
        assert_eq!(wgr.next_int_bound(7), non_pow2);

        // 4. next_float() uses next(24)
        let f_sample = (raw.next_u64() >> 40) as u32 as i32;
        assert_eq!(
            wgr.next_float().to_bits(),
            ((f_sample as f32) * 5.960_464_5e-8_f32).to_bits()
        );

        // 5. next_double() uses next(26) then next(27) (2 raw draws)
        let d_hi = (raw.next_u64() >> 38) as u32 as i32;
        let d_lo = (raw.next_u64() >> 37) as u32 as i32;
        let d_comb = (i64::from(d_hi) << 27) + i64::from(d_lo);
        assert_eq!(
            wgr.next_double().to_bits(),
            ((d_comb as f64) * 1.110_223_024_625_156_5e-16_f64).to_bits()
        );

        // 6. set_decoration_seed consumes 4 raw draws (2 next_long calls)
        let mut raw_deco = Xoroshiro128PlusPlus::from_seed(seed);
        let x_hi = (raw_deco.next_u64() >> 32) as u32 as i32;
        let x_lo = (raw_deco.next_u64() >> 32) as u32 as i32;
        let z_hi = (raw_deco.next_u64() >> 32) as u32 as i32;
        let z_lo = (raw_deco.next_u64() >> 32) as u32 as i32;
        let x_scale = (i64::from(x_hi) << 32).wrapping_add(i64::from(x_lo)) | 1;
        let z_scale = (i64::from(z_hi) << 32).wrapping_add(i64::from(z_lo)) | 1;
        let expected_deco = i64::from(-16)
            .wrapping_mul(x_scale)
            .wrapping_add(i64::from(32).wrapping_mul(z_scale))
            ^ seed;
        assert_eq!(wgr.set_decoration_seed(seed, -16, 32), expected_deco);

        // 7. MarsagliaPolarGaussian pairs two gaussians and resets on set_seed
        wgr.set_seed(9876);
        let g1 = wgr.next_gaussian();
        let g2 = wgr.next_gaussian();
        assert_ne!(g1, g2);
        // Resetting seed mid-pair clears cached next_next_gaussian
        wgr.set_seed(9876);
        assert_eq!(wgr.next_gaussian().to_bits(), g1.to_bits());
        wgr.set_seed(9876);
        assert_eq!(wgr.next_gaussian().to_bits(), g1.to_bits());
    }
}
