//! MC 26.3 (`70d65961` / `2b0e90a6`) `WorldCarver`, `CarvingMask`, and `CarvingContext`
//! for all 4 vanilla carvers (`cave`, `cave_extra_underground`, `canyon`, `nether_cave`).

use std::sync::Arc;

use ironleaf_model::{BiomeId, ChunkPos, VanillaBlockState, blocks};

use crate::vanilla_biomes::{
    BIOME_BASALT_DELTAS, BIOME_CRIMSON_FOREST, BIOME_END_BARRENS, BIOME_END_HIGHLANDS,
    BIOME_END_MIDLANDS, BIOME_NETHER_WASTES, BIOME_SMALL_END_ISLANDS, BIOME_SOUL_SAND_VALLEY,
    BIOME_THE_END, BIOME_THE_VOID, BIOME_WARPED_FOREST,
};
use crate::vanilla_density::{CompiledDensityArena, SamplerContext};
use crate::vanilla_noise_defs::LegacyRandomSource;
use crate::vanilla_router::Aquifer;

pub const CARVER_COUNT: usize = 4;
pub const CARVER_REACH_CHUNKS: i32 = 8;
pub const OVERWORLD_LAVA_LEVEL: i32 = -54;
pub const NETHER_LAVA_LEVEL: i32 = 31;

// ---------------------------------------------------------------------------
// Quantized MC Trig (`Mth.sin` / `Mth.cos`) & Worldgen Carver Random
// ---------------------------------------------------------------------------

const SIN_SCALE: f64 = 10_430.378_350_470_453;

#[inline]
pub(crate) fn mc_sin(rad: f64) -> f32 {
    let idx = (rad * SIN_SCALE) as i64 as u64 & 65_535;
    ((idx as f64) / SIN_SCALE).sin() as f32
}

#[inline]
pub(crate) fn mc_cos(rad: f64) -> f32 {
    let idx = (rad * SIN_SCALE + 16_384.0) as i64 as u64 & 65_535;
    ((idx as f64) / SIN_SCALE).sin() as f32
}

#[inline]
fn next_int_bound(rng: &mut LegacyRandomSource, bound: i32) -> i32 {
    if bound <= 0 {
        0
    } else {
        rng.next_int_bound(bound).unwrap_or(0)
    }
}

#[inline]
fn random_between(rng: &mut LegacyRandomSource, min: f32, max_exclusive: f32) -> f32 {
    rng.next_float() * (max_exclusive - min) + min
}

#[inline]
fn random_between_inclusive(rng: &mut LegacyRandomSource, min: i32, max_inclusive: i32) -> i32 {
    if max_inclusive <= min {
        min
    } else {
        next_int_bound(rng, max_inclusive - min + 1) + min
    }
}

/// Deterministic `WorldgenRandom.setLargeFeatureSeed(seed, chunkX, chunkZ)` using `LegacyRandomSource`.
pub fn large_feature_seed(world_seed: i64, chunk_x: i32, chunk_z: i32) -> LegacyRandomSource {
    let mut rng = LegacyRandomSource::new(world_seed);
    let x_scale = rng.next_long();
    let z_scale = rng.next_long();
    let result = i64::from(chunk_x).wrapping_mul(x_scale)
        ^ i64::from(chunk_z).wrapping_mul(z_scale)
        ^ world_seed;
    rng.set_seed(result);
    rng
}

// ---------------------------------------------------------------------------
// Vertical Anchors, Providers, and Carving Context
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VerticalAnchor {
    Absolute(i32),
    AboveBottom(i32),
    BelowTop(i32),
    RelativeToSeaLevel(i32),
}

impl VerticalAnchor {
    #[inline]
    pub const fn resolve_y(self, min_gen_y: i32, gen_depth: i32, sea_level: i32) -> i32 {
        match self {
            Self::Absolute(y) => y,
            Self::AboveBottom(offset) => min_gen_y + offset,
            Self::BelowTop(offset) => gen_depth - 1 + min_gen_y - offset,
            Self::RelativeToSeaLevel(offset) => sea_level + offset,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarvingContext {
    pub min_gen_y: i32,
    pub gen_depth: i32,
    pub sea_level: i32,
}

impl CarvingContext {
    pub const OVERWORLD: Self = Self {
        min_gen_y: -64,
        gen_depth: 384,
        sea_level: 63,
    };
    pub const NETHER: Self = Self {
        min_gen_y: 0,
        gen_depth: 128,
        sea_level: 32,
    };

    #[inline]
    pub const fn new(min_gen_y: i32, gen_depth: i32, sea_level: i32) -> Self {
        Self {
            min_gen_y,
            gen_depth,
            sea_level,
        }
    }

    #[inline]
    pub const fn resolve_y(self, anchor: VerticalAnchor) -> i32 {
        anchor.resolve_y(self.min_gen_y, self.gen_depth, self.sea_level)
    }

    #[inline]
    pub const fn default_mask_bounds(self, protected_top: i32) -> (i32, i32) {
        let min_y = self.min_gen_y + 1;
        let max_y = self.min_gen_y + self.gen_depth - 1 - protected_top;
        (min_y, max_y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarverIntProvider {
    Constant(i32),
    Uniform {
        min_inclusive: i32,
        max_inclusive: i32,
    },
    VeryBiasedToBottom {
        min_inclusive: i32,
        max_inclusive: i32,
    },
}

impl CarverIntProvider {
    pub fn sample(self, rng: &mut LegacyRandomSource) -> i32 {
        match self {
            Self::Constant(v) => v,
            Self::Uniform {
                min_inclusive,
                max_inclusive,
            } => random_between_inclusive(rng, min_inclusive, max_inclusive),
            Self::VeryBiasedToBottom {
                min_inclusive,
                max_inclusive,
            } => {
                let span = (max_inclusive - min_inclusive + 1).max(1);
                let a = next_int_bound(rng, span) + 1;
                let b = next_int_bound(rng, a) + 1;
                min_inclusive + next_int_bound(rng, b)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CarverFloatProvider {
    Constant(f32),
    Uniform {
        min_inclusive: f32,
        max_exclusive: f32,
    },
    Trapezoid {
        min: f32,
        max: f32,
        plateau: f32,
    },
}

impl CarverFloatProvider {
    pub fn sample(self, rng: &mut LegacyRandomSource) -> f32 {
        match self {
            Self::Constant(v) => v,
            Self::Uniform {
                min_inclusive,
                max_exclusive,
            } => random_between(rng, min_inclusive, max_exclusive),
            Self::Trapezoid { min, max, plateau } => {
                let range = max - min;
                let plateau_start = (range - plateau) / 2.0;
                let plateau_end = range - plateau_start;
                min + rng.next_float() * plateau_end + rng.next_float() * plateau_start
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarverHeightProvider {
    Uniform {
        min_inclusive: VerticalAnchor,
        max_inclusive: VerticalAnchor,
    },
}

impl CarverHeightProvider {
    pub fn sample(self, rng: &mut LegacyRandomSource, ctx: CarvingContext) -> i32 {
        match self {
            Self::Uniform {
                min_inclusive,
                max_inclusive,
            } => {
                let min = ctx.resolve_y(min_inclusive);
                let max = ctx.resolve_y(max_inclusive);
                if min > max {
                    min
                } else {
                    random_between_inclusive(rng, min, max)
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// CarvingMask (`16 x height x 16` bitset matching `CarvingMask.java`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarvingMask {
    min_y: i32,
    max_y: i32,
    height: usize,
    words: Vec<u64>,
    any_set: bool,
}

impl CarvingMask {
    pub fn new(min_y: i32, max_y: i32) -> Self {
        let height = if max_y >= min_y {
            (max_y - min_y + 1) as usize
        } else {
            1
        };
        let total_bits = 256 * height;
        Self {
            min_y,
            max_y,
            height,
            words: vec![0_u64; total_bits.div_ceil(64)],
            any_set: false,
        }
    }

    #[inline]
    pub const fn min_y(&self) -> i32 {
        self.min_y
    }

    #[inline]
    pub const fn max_y(&self) -> i32 {
        self.max_y
    }

    #[inline]
    pub const fn height(&self) -> usize {
        self.height
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        !self.any_set
    }

    #[inline]
    fn bit_index(&self, x: usize, y: i32, z: usize) -> Option<usize> {
        if x >= 16 || z >= 16 || y < self.min_y || y > self.max_y {
            return None;
        }
        Some((y - self.min_y) as usize + (z + (x << 4)) * self.height)
    }

    #[inline]
    pub fn carve(&mut self, x: usize, y: i32, z: usize) {
        if let Some(idx) = self.bit_index(x, y, z) {
            let word = idx >> 6;
            let bit = idx & 63;
            if let Some(slot) = self.words.get_mut(word) {
                *slot |= 1_u64 << bit;
                self.any_set = true;
            }
        }
    }

    // The caller clipped this vertical run to the mask. Split unaligned
    // runs across the two backing words without revisiting each set bit.
    #[inline]
    fn merge_column(&mut self, x: usize, y: i32, z: usize, bits: u64) {
        if bits == 0 {
            return;
        }
        let Some(i) = self.bit_index(x, y, z) else {
            return;
        };
        let word = i >> 6;
        let shift = i & 63;
        self.words[word] |= bits << shift;
        if shift != 0 {
            let upper = bits >> (64 - shift);
            if upper != 0 {
                self.words[word + 1] |= upper;
            }
        }
        self.any_set = true;
    }

    #[inline]
    pub fn get(&self, x: usize, y: i32, z: usize) -> bool {
        let Some(idx) = self.bit_index(x, y, z) else {
            return false;
        };
        let word = idx >> 6;
        let bit = idx & 63;
        self.words.get(word).is_some_and(|w| ((*w >> bit) & 1) != 0)
    }

    pub fn set_count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    fn next_set_bit(&self, from: usize) -> Option<usize> {
        let total = 256 * self.height;
        if from >= total {
            return None;
        }
        let mut word_idx = from >> 6;
        let bit_offset = from & 63;
        let mut word = self.words.get(word_idx).copied()? & (!0_u64 << bit_offset);
        loop {
            if word != 0 {
                let idx = (word_idx << 6) + (word.trailing_zeros() as usize);
                return (idx < total).then_some(idx);
            }
            word_idx += 1;
            word = *self.words.get(word_idx)?;
        }
    }

    fn next_clear_bit(&self, from: usize) -> usize {
        let total = 256 * self.height;
        if from >= total {
            return total;
        }
        let mut word_idx = from >> 6;
        let bit_offset = from & 63;
        let mut word = (!self.words.get(word_idx).copied().unwrap_or(0)) & (!0_u64 << bit_offset);
        loop {
            if word != 0 {
                let idx = (word_idx << 6) + (word.trailing_zeros() as usize);
                return idx.min(total);
            }
            word_idx += 1;
            let Some(&raw) = self.words.get(word_idx) else {
                return total;
            };
            word = !raw;
        }
    }

    /// Visits contiguous vertical carved intervals `(local_x, local_z, bottom_y, top_y)` inclusive,
    /// matching `CarvingMask.visit`.
    pub fn visit(&self, mut visitor: impl FnMut(u8, u8, i32, i32)) {
        let mut cursor = 0_usize;
        while let Some(start_idx) = self.next_set_bit(cursor) {
            let end_idx = self.next_clear_bit(start_idx).saturating_sub(1);
            let start_col = start_idx / self.height;
            let end_col = end_idx / self.height;
            for col in start_col..=end_col {
                let x = ((col >> 4) & 15) as u8;
                let z = (col & 15) as u8;
                let col_base = col * self.height;
                let bottom_offset = start_idx.saturating_sub(col_base);
                let top_offset = (end_idx - col_base).min(self.height - 1);
                let bottom_y = (bottom_offset as i32) + self.min_y;
                let top_y = (top_offset as i32) + self.min_y;
                visitor(x, z, bottom_y, top_y);
            }
            cursor = end_idx + 1;
        }
    }
}

// ---------------------------------------------------------------------------
// 4 Vanilla Carvers (`2b0e90a6:worldgen/carver/*.json`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CarverId {
    Cave = 0,
    CaveExtraUnderground = 1,
    Canyon = 2,
    NetherCave = 3,
}

impl CarverId {
    pub const ALL: [Self; CARVER_COUNT] = [
        Self::Cave,
        Self::CaveExtraUnderground,
        Self::Canyon,
        Self::NetherCave,
    ];

    #[inline]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cave => "minecraft:cave",
            Self::CaveExtraUnderground => "minecraft:cave_extra_underground",
            Self::Canyon => "minecraft:canyon",
            Self::NetherCave => "minecraft:nether_cave",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let key = name.strip_prefix("minecraft:").unwrap_or(name);
        match key {
            "cave" => Some(Self::Cave),
            "cave_extra_underground" => Some(Self::CaveExtraUnderground),
            "canyon" => Some(Self::Canyon),
            "nether_cave" => Some(Self::NetherCave),
            _ => None,
        }
    }

    #[inline]
    pub const fn lava_level(self) -> i32 {
        match self {
            Self::NetherCave => NETHER_LAVA_LEVEL,
            Self::Cave | Self::CaveExtraUnderground | Self::Canyon => OVERWORLD_LAVA_LEVEL,
        }
    }

    #[inline]
    pub const fn config(self) -> &'static CarverConfig {
        match self {
            Self::Cave => &CARVER_CAVE,
            Self::CaveExtraUnderground => &CARVER_CAVE_EXTRA_UNDERGROUND,
            Self::Canyon => &CARVER_CANYON,
            Self::NetherCave => &CARVER_NETHER_CAVE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaveCarverConfig {
    pub probability: f32,
    pub y: CarverHeightProvider,
    pub count: CarverIntProvider,
    pub thickness: CarverFloatProvider,
    pub weird_thickness_bias: bool,
    pub room_vertical_radius_multiplier: CarverFloatProvider,
    pub horizontal_radius_multiplier: CarverFloatProvider,
    pub vertical_radius_multiplier: CarverFloatProvider,
    pub start_vertical_radius_multiplier: CarverFloatProvider,
    pub floor_level: CarverFloatProvider,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanyonShapeConfig {
    pub distance_factor: CarverFloatProvider,
    pub thickness: CarverFloatProvider,
    pub width_smoothness: i32,
    pub horizontal_radius_factor: CarverFloatProvider,
    pub vertical_radius_default_factor: f32,
    pub vertical_radius_center_factor: f32,
    pub y_scale: CarverFloatProvider,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanyonCarverConfig {
    pub probability: f32,
    pub y: CarverHeightProvider,
    pub vertical_rotation: CarverFloatProvider,
    pub shape: CanyonShapeConfig,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CarverConfig {
    Cave(CaveCarverConfig),
    Canyon(CanyonCarverConfig),
}

pub static CARVER_CAVE: CarverConfig = CarverConfig::Cave(CaveCarverConfig {
    probability: 0.15,
    y: CarverHeightProvider::Uniform {
        min_inclusive: VerticalAnchor::AboveBottom(8),
        max_inclusive: VerticalAnchor::Absolute(180),
    },
    count: CarverIntProvider::VeryBiasedToBottom {
        min_inclusive: 0,
        max_inclusive: 14,
    },
    thickness: CarverFloatProvider::Trapezoid {
        min: 0.0,
        max: 3.0,
        plateau: 1.0,
    },
    weird_thickness_bias: true,
    room_vertical_radius_multiplier: CarverFloatProvider::Uniform {
        min_inclusive: 0.1,
        max_exclusive: 0.9,
    },
    horizontal_radius_multiplier: CarverFloatProvider::Uniform {
        min_inclusive: 0.7,
        max_exclusive: 1.4,
    },
    vertical_radius_multiplier: CarverFloatProvider::Uniform {
        min_inclusive: 0.8,
        max_exclusive: 1.3,
    },
    start_vertical_radius_multiplier: CarverFloatProvider::Constant(1.0),
    floor_level: CarverFloatProvider::Uniform {
        min_inclusive: -1.0,
        max_exclusive: -0.4,
    },
});

pub static CARVER_CAVE_EXTRA_UNDERGROUND: CarverConfig = CarverConfig::Cave(CaveCarverConfig {
    probability: 0.07,
    y: CarverHeightProvider::Uniform {
        min_inclusive: VerticalAnchor::AboveBottom(8),
        max_inclusive: VerticalAnchor::Absolute(47),
    },
    count: CarverIntProvider::VeryBiasedToBottom {
        min_inclusive: 0,
        max_inclusive: 14,
    },
    thickness: CarverFloatProvider::Trapezoid {
        min: 0.0,
        max: 3.0,
        plateau: 1.0,
    },
    weird_thickness_bias: true,
    room_vertical_radius_multiplier: CarverFloatProvider::Uniform {
        min_inclusive: 0.1,
        max_exclusive: 0.9,
    },
    horizontal_radius_multiplier: CarverFloatProvider::Uniform {
        min_inclusive: 0.7,
        max_exclusive: 1.4,
    },
    vertical_radius_multiplier: CarverFloatProvider::Uniform {
        min_inclusive: 0.8,
        max_exclusive: 1.3,
    },
    start_vertical_radius_multiplier: CarverFloatProvider::Constant(1.0),
    floor_level: CarverFloatProvider::Uniform {
        min_inclusive: -1.0,
        max_exclusive: -0.4,
    },
});

pub static CARVER_CANYON: CarverConfig = CarverConfig::Canyon(CanyonCarverConfig {
    probability: 0.01,
    y: CarverHeightProvider::Uniform {
        min_inclusive: VerticalAnchor::Absolute(10),
        max_inclusive: VerticalAnchor::Absolute(67),
    },
    vertical_rotation: CarverFloatProvider::Uniform {
        min_inclusive: -0.125,
        max_exclusive: 0.125,
    },
    shape: CanyonShapeConfig {
        distance_factor: CarverFloatProvider::Uniform {
            min_inclusive: 0.75,
            max_exclusive: 1.0,
        },
        thickness: CarverFloatProvider::Trapezoid {
            min: 0.0,
            max: 6.0,
            plateau: 2.0,
        },
        width_smoothness: 3,
        horizontal_radius_factor: CarverFloatProvider::Uniform {
            min_inclusive: 0.75,
            max_exclusive: 1.0,
        },
        vertical_radius_default_factor: 1.0,
        vertical_radius_center_factor: 0.0,
        y_scale: CarverFloatProvider::Constant(3.0),
    },
});

pub static CARVER_NETHER_CAVE: CarverConfig = CarverConfig::Cave(CaveCarverConfig {
    probability: 0.2,
    y: CarverHeightProvider::Uniform {
        min_inclusive: VerticalAnchor::Absolute(0),
        max_inclusive: VerticalAnchor::BelowTop(1),
    },
    count: CarverIntProvider::VeryBiasedToBottom {
        min_inclusive: 0,
        max_inclusive: 9,
    },
    thickness: CarverFloatProvider::Trapezoid {
        min: 0.0,
        max: 6.0,
        plateau: 2.0,
    },
    weird_thickness_bias: false,
    room_vertical_radius_multiplier: CarverFloatProvider::Constant(0.5),
    horizontal_radius_multiplier: CarverFloatProvider::Constant(1.0),
    vertical_radius_multiplier: CarverFloatProvider::Constant(1.0),
    start_vertical_radius_multiplier: CarverFloatProvider::Constant(5.0),
    floor_level: CarverFloatProvider::Constant(-0.7),
});

static OVERWORLD_BIOME_CARVERS: [CarverId; 3] = [
    CarverId::Cave,
    CarverId::CaveExtraUnderground,
    CarverId::Canyon,
];
static NETHER_BIOME_CARVERS: [CarverId; 1] = [CarverId::NetherCave];
static EMPTY_BIOME_CARVERS: [CarverId; 0] = [];

/// Exact carver list attached to each of the 67 biomes (`2b0e90a6:worldgen/biome/*.json`).
pub fn biome_carvers(biome: BiomeId) -> &'static [CarverId] {
    match biome {
        BIOME_NETHER_WASTES
        | BIOME_SOUL_SAND_VALLEY
        | BIOME_CRIMSON_FOREST
        | BIOME_WARPED_FOREST
        | BIOME_BASALT_DELTAS => &NETHER_BIOME_CARVERS,
        BIOME_THE_END
        | BIOME_SMALL_END_ISLANDS
        | BIOME_END_MIDLANDS
        | BIOME_END_HIGHLANDS
        | BIOME_END_BARRENS
        | BIOME_THE_VOID => &EMPTY_BIOME_CARVERS,
        _ if biome.is_valid() => &OVERWORLD_BIOME_CARVERS,
        _ => &EMPTY_BIOME_CARVERS,
    }
}

// ---------------------------------------------------------------------------
// WorldCarver Carving Algorithms (`WorldCarver.java`, `CaveWorldCarver.java`, `CanyonWorldCarver.java`)
// ---------------------------------------------------------------------------

pub const DEFAULT_CARVER_RANGE: i32 = 4;

impl CarverConfig {
    #[inline]
    pub const fn range(self) -> i32 {
        DEFAULT_CARVER_RANGE
    }

    #[inline]
    pub const fn probability(self) -> f32 {
        match self {
            Self::Cave(c) => c.probability,
            Self::Canyon(c) => c.probability,
        }
    }

    #[inline]
    pub fn is_start_chunk(self, rng: &mut LegacyRandomSource) -> bool {
        rng.next_float() <= self.probability()
    }

    pub fn carve(
        self,
        ctx: CarvingContext,
        rng: &mut LegacyRandomSource,
        target_chunk: ChunkPos,
        source_chunk: ChunkPos,
        mask: &mut CarvingMask,
    ) -> bool {
        match self {
            Self::Cave(cfg) => cfg.carve(ctx, rng, target_chunk, source_chunk, mask),
            Self::Canyon(cfg) => cfg.carve(ctx, rng, target_chunk, source_chunk, mask),
        }
    }
}

#[inline]
pub fn can_reach(
    chunk: ChunkPos,
    x: f64,
    z: f64,
    current_step: i32,
    total_steps: i32,
    thickness: f32,
) -> bool {
    let x_mid = f64::from((chunk.x << 4) + 8);
    let z_mid = f64::from((chunk.z << 4) + 8);
    let xd = x - x_mid;
    let zd = z - z_mid;
    let remaining = f64::from(total_steps - current_step);
    let rr = f64::from(thickness + 2.0 + 16.0);
    xd * xd + zd * zd - remaining * remaining <= rr * rr
}

#[allow(clippy::too_many_arguments)]
pub fn carve_ellipsoid(
    chunk: ChunkPos,
    x: f64,
    y: f64,
    z: f64,
    horizontal_radius: f64,
    vertical_radius: f64,
    mask: &mut CarvingMask,
    mut should_skip: impl FnMut(f64, f64, f64, i32) -> bool,
) {
    if horizontal_radius <= 0.0 || vertical_radius <= 0.0 {
        return;
    }
    let center_x = f64::from((chunk.x << 4) + 8);
    let center_z = f64::from((chunk.z << 4) + 8);
    let max_delta = 16.0 + horizontal_radius * 2.0;

    if (x - center_x).abs() > max_delta || (z - center_z).abs() > max_delta {
        return;
    }

    let chunk_min_x = chunk.x << 4;
    let chunk_min_z = chunk.z << 4;
    let min_x_idx = ((x - horizontal_radius).floor() as i32 - chunk_min_x - 1).max(0);
    let max_x_idx = ((x + horizontal_radius).floor() as i32 - chunk_min_x).min(15);
    let min_y = ((y - vertical_radius).floor() as i32 - 1).max(mask.min_y());
    let max_y = ((y + vertical_radius).floor() as i32 + 1).min(mask.max_y());
    let min_z_idx = ((z - horizontal_radius).floor() as i32 - chunk_min_z - 1).max(0);
    let max_z_idx = ((z + horizontal_radius).floor() as i32 - chunk_min_z).min(15);

    // Cache each Y and Z normalization once per ellipsoid. Retain the
    // exact callback order and scalar fallback for unusually tall shapes.
    if min_x_idx > max_x_idx || min_z_idx > max_z_idx || max_y <= min_y {
        return;
    }
    let span = (max_y - min_y) as usize;
    if span <= 64 {
        let mut ys = [0.0; 64];
        let mut zs = [0.0; 16];
        for (i, value) in ys[..span].iter_mut().enumerate() {
            *value = (f64::from(max_y - i as i32) - 0.5 - y) / vertical_radius;
        }
        for (value, zi) in zs.iter_mut().zip(min_z_idx..=max_z_idx) {
            *value = (f64::from(chunk_min_z + zi) + 0.5 - z) / horizontal_radius;
        }
        for xi in min_x_idx..=max_x_idx {
            let xd = (f64::from(chunk_min_x + xi) + 0.5 - x) / horizontal_radius;
            for (&zd, zi) in zs.iter().zip(min_z_idx..=max_z_idx) {
                if xd * xd + zd * zd < 1.0 {
                    let mut bits = 0;
                    for (i, &yd) in ys[..span].iter().enumerate() {
                        let keep = !should_skip(xd, yd, zd, max_y - i as i32);
                        bits = (bits << 1) | u64::from(keep);
                    }
                    mask.merge_column(xi as usize, min_y + 1, zi as usize, bits);
                }
            }
        }
        return;
    }
    for x_idx in min_x_idx..=max_x_idx {
        let world_x = chunk_min_x + x_idx;
        let xd = (f64::from(world_x) + 0.5 - x) / horizontal_radius;

        for z_idx in min_z_idx..=max_z_idx {
            let world_z = chunk_min_z + z_idx;
            let zd = (f64::from(world_z) + 0.5 - z) / horizontal_radius;

            if xd * xd + zd * zd < 1.0 {
                let mut world_y = max_y;
                while world_y > min_y {
                    let yd = (f64::from(world_y) - 0.5 - y) / vertical_radius;
                    if !should_skip(xd, yd, zd, world_y) {
                        mask.carve(x_idx as usize, world_y, z_idx as usize);
                    }
                    world_y -= 1;
                }
            }
        }
    }
}

// The tunnel walk depends only on its source seed. A target chunk can
// exit at any earlier step, including before a fork. Keep the exact reach
// tests on the path, and evaluate them only for chunks an ellipsoid touches.
struct Reach {
    x: f64,
    z: f64,
    remaining: i32,
    thickness: f32,
}

// A winding tunnel repeatedly touches the same few target chunks.
// Cache the verified trail prefix, never a decision across a fork.
#[derive(Default)]
struct ReachTrail {
    steps: Vec<Reach>,
    verified: [Option<(ChunkPos, usize)>; 4],
}

impl ReachTrail {
    fn rewind(&mut self, checkpoint: usize) {
        self.steps.truncate(checkpoint);
        for (_, len) in self.verified.iter_mut().flatten() {
            *len = (*len).min(checkpoint);
        }
    }

    fn reaches(&mut self, chunk: ChunkPos) -> bool {
        let slot = (chunk.x & 1) | ((chunk.z & 1) << 1);
        let entry = &mut self.verified[slot as usize];
        let start = match *entry {
            Some((pos, len)) if pos == chunk => len,
            _ => 0,
        };
        for (index, step) in self.steps[start..].iter().enumerate() {
            if !can_reach(chunk, step.x, step.z, 0, step.remaining, step.thickness) {
                *entry = Some((chunk, start + index));
                return false;
            }
        }
        *entry = Some((chunk, self.steps.len()));
        true
    }
}

enum CarveShape {
    Cave(f64),
    Canyon { min_y: i32, widths: Arc<[f32]> },
}

struct Cut {
    center: [f64; 3],
    horizontal: f64,
    vertical: f64,
    shape: CarveShape,
}

impl Cut {
    fn apply(&self, chunk: ChunkPos, mask: &mut CarvingMask) {
        let [x, y, z] = self.center;
        let (h, v) = (self.horizontal, self.vertical);
        match &self.shape {
            CarveShape::Cave(floor) => {
                carve_ellipsoid(chunk, x, y, z, h, v, mask, |xd, yd, zd, _| {
                    yd <= *floor || xd * xd + yd * yd + zd * zd >= 1.0
                });
            }
            CarveShape::Canyon { min_y, widths } => {
                carve_ellipsoid(chunk, x, y, z, h, v, mask, |xd, yd, zd, world_y| {
                    let y_idx = world_y - min_y;
                    let factor = if y_idx > 0 {
                        widths.get((y_idx - 1) as usize).copied().unwrap_or(1.0)
                    } else {
                        1.0
                    };
                    (xd * xd + zd * zd) * f64::from(factor) + yd * yd / 6.0 >= 1.0
                });
            }
        }
    }
}

enum CarveTarget<'a> {
    Single(ChunkPos, &'a mut CarvingMask),
    Nearby {
        source: ChunkPos,
        trail: ReachTrail,
        cuts: &'a mut Vec<Cut>,
        targets: &'a mut std::collections::BTreeMap<ChunkPos, Vec<usize>>,
    },
}

impl CarveTarget<'_> {
    fn checkpoint(&self) -> usize {
        match self {
            Self::Single(..) => 0,
            Self::Nearby { trail, .. } => trail.steps.len(),
        }
    }

    fn rewind(&mut self, checkpoint: usize) {
        if let Self::Nearby { trail, .. } = self {
            trail.rewind(checkpoint);
        }
    }

    fn advance(&mut self, x: f64, z: f64, remaining: i32, thickness: f32) -> bool {
        match self {
            Self::Single(chunk, _) => can_reach(*chunk, x, z, 0, remaining, thickness),
            Self::Nearby { trail, .. } => {
                trail.steps.push(Reach {
                    x,
                    z,
                    remaining,
                    thickness,
                });
                true
            }
        }
    }

    fn ellipsoid(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        horizontal: f64,
        vertical: f64,
        shape: CarveShape,
    ) {
        let cut = Cut {
            center: [x, y, z],
            horizontal,
            vertical,
            shape,
        };
        match self {
            Self::Single(chunk, mask) => cut.apply(*chunk, mask),
            Self::Nearby {
                source,
                trail,
                cuts,
                targets,
            } => {
                let mut needed = false;
                let range = |p: f64, origin: i32| {
                    // A horizontal hit requires a block center inside
                    // the radius. Keep both half-integer endpoints.
                    let lo = (p - horizontal - 0.5).ceil() as i32 >> 4;
                    let hi = (p + horizontal - 0.5).floor() as i32 >> 4;
                    lo.max(origin - CARVER_REACH_CHUNKS)..=hi.min(origin + CARVER_REACH_CHUNKS)
                };
                for cx in range(x, source.x) {
                    for cz in range(z, source.z) {
                        let chunk = ChunkPos { x: cx, z: cz };
                        if !trail.reaches(chunk) {
                            continue;
                        }
                        targets.entry(chunk).or_default().push(cuts.len());
                        needed = true;
                    }
                }
                if needed {
                    cuts.push(cut);
                }
            }
        }
    }
}

impl CaveCarverConfig {
    pub fn carve(
        self,
        ctx: CarvingContext,
        rng: &mut LegacyRandomSource,
        target_chunk: ChunkPos,
        source_chunk: ChunkPos,
        mask: &mut CarvingMask,
    ) -> bool {
        self.carve_into(
            ctx,
            rng,
            source_chunk,
            &mut CarveTarget::Single(target_chunk, mask),
        );
        true
    }

    fn carve_into(
        self,
        ctx: CarvingContext,
        rng: &mut LegacyRandomSource,
        source_chunk: ChunkPos,
        target: &mut CarveTarget<'_>,
    ) {
        target.rewind(0);
        let max_distance = (DEFAULT_CARVER_RANGE * 2 - 1) << 4;
        let cave_count = self.count.sample(rng);
        let src_min_x = source_chunk.x << 4;
        let src_min_z = source_chunk.z << 4;

        for _ in 0..cave_count {
            let x = f64::from(src_min_x + next_int_bound(rng, 16));
            let y = f64::from(self.y.sample(rng, ctx));
            let z = f64::from(src_min_z + next_int_bound(rng, 16));
            let h_mult = f64::from(self.horizontal_radius_multiplier.sample(rng));
            let v_mult = f64::from(self.vertical_radius_multiplier.sample(rng));
            let start_v_mult = f64::from(self.start_vertical_radius_multiplier.sample(rng));
            let floor_level = f64::from(self.floor_level.sample(rng));

            let mut tunnels = 1;
            if next_int_bound(rng, 4) == 0 {
                let room_y_scale = f64::from(self.room_vertical_radius_multiplier.sample(rng));
                let room_thickness = 1.0 + rng.next_float() * 6.0;
                target.rewind(0);
                create_room(target, x, y, z, room_thickness, room_y_scale, floor_level);
                tunnels += next_int_bound(rng, 4);
            }

            for _ in 0..tunnels {
                let horiz_rot = rng.next_float() * 6.283_185_5_f32;
                let vert_rot = (rng.next_float() - 0.5) / 4.0;
                let mut thickness = self.thickness.sample(rng);
                if self.weird_thickness_bias && next_int_bound(rng, 10) == 0 {
                    thickness *= rng.next_float() * rng.next_float() * 3.0 + 1.0;
                }
                let dist = max_distance - next_int_bound(rng, max_distance / 4);
                let tunnel_seed = rng.next_long();
                target.rewind(0);
                create_tunnel(
                    target,
                    tunnel_seed,
                    x,
                    y,
                    z,
                    h_mult,
                    v_mult,
                    thickness,
                    horiz_rot,
                    vert_rot,
                    0,
                    dist,
                    start_v_mult,
                    floor_level,
                );
            }
        }
    }
}

fn create_room(
    target: &mut CarveTarget<'_>,
    x: f64,
    y: f64,
    z: f64,
    thickness: f32,
    y_scale: f64,
    floor_level: f64,
) {
    let horizontal_radius = 1.5 + f64::from(mc_sin(1.570_796_370_506_286_6) * thickness);
    let vertical_radius = horizontal_radius * y_scale;
    target.ellipsoid(
        x + 1.0,
        y,
        z,
        horizontal_radius,
        vertical_radius,
        CarveShape::Cave(floor_level),
    );
}

#[allow(clippy::too_many_arguments)]
fn create_tunnel(
    target: &mut CarveTarget<'_>,
    tunnel_seed: i64,
    mut x: f64,
    mut y: f64,
    mut z: f64,
    h_mult: f64,
    v_mult: f64,
    thickness: f32,
    mut horiz_rot: f32,
    mut vert_rot: f32,
    step: i32,
    dist: i32,
    y_scale: f64,
    floor_level: f64,
) {
    let mut rng = LegacyRandomSource::new(tunnel_seed);
    let half_dist = (dist / 2).max(1);
    let split_point = next_int_bound(&mut rng, half_dist) + dist / 4;
    let steep = next_int_bound(&mut rng, 6) == 0;
    let mut y_rota = 0.0_f32;
    let mut x_rota = 0.0_f32;

    for current_step in step..dist {
        let angle = f64::from(std::f32::consts::PI * (current_step as f32) / (dist as f32));
        let horizontal_radius = 1.5 + f64::from(mc_sin(angle) * thickness);
        let vertical_radius = horizontal_radius * y_scale;
        let cos_x = mc_cos(f64::from(vert_rot));

        x += f64::from(mc_cos(f64::from(horiz_rot)) * cos_x);
        y += f64::from(mc_sin(f64::from(vert_rot)));
        z += f64::from(mc_sin(f64::from(horiz_rot)) * cos_x);

        vert_rot *= if steep { 0.92 } else { 0.7 };
        vert_rot += x_rota * 0.1;
        horiz_rot += y_rota * 0.1;
        x_rota *= 0.9;
        y_rota *= 0.75;
        x_rota += (rng.next_float() - rng.next_float()) * rng.next_float() * 2.0;
        y_rota += (rng.next_float() - rng.next_float()) * rng.next_float() * 4.0;

        if current_step == split_point && thickness > 1.0 {
            let fork = target.checkpoint();
            let s1 = rng.next_long();
            let t1 = rng.next_float() * 0.5 + 0.5;
            create_tunnel(
                target,
                s1,
                x,
                y,
                z,
                h_mult,
                v_mult,
                t1,
                horiz_rot - std::f32::consts::FRAC_PI_2,
                vert_rot / 3.0,
                current_step,
                dist,
                1.0,
                floor_level,
            );
            target.rewind(fork);
            let s2 = rng.next_long();
            let t2 = rng.next_float() * 0.5 + 0.5;
            create_tunnel(
                target,
                s2,
                x,
                y,
                z,
                h_mult,
                v_mult,
                t2,
                horiz_rot + std::f32::consts::FRAC_PI_2,
                vert_rot / 3.0,
                current_step,
                dist,
                1.0,
                floor_level,
            );
            return;
        }

        if next_int_bound(&mut rng, 4) != 0 {
            if !target.advance(x, z, dist - current_step, thickness) {
                return;
            }
            target.ellipsoid(
                x,
                y,
                z,
                horizontal_radius * h_mult,
                vertical_radius * v_mult,
                CarveShape::Cave(floor_level),
            );
        }
    }
}

impl CanyonCarverConfig {
    pub fn carve(
        self,
        ctx: CarvingContext,
        rng: &mut LegacyRandomSource,
        target_chunk: ChunkPos,
        source_chunk: ChunkPos,
        mask: &mut CarvingMask,
    ) -> bool {
        self.carve_into(
            ctx,
            rng,
            source_chunk,
            &mut CarveTarget::Single(target_chunk, mask),
        );
        true
    }

    fn carve_into(
        self,
        ctx: CarvingContext,
        rng: &mut LegacyRandomSource,
        source_chunk: ChunkPos,
        target: &mut CarveTarget<'_>,
    ) {
        target.rewind(0);
        let max_distance = (DEFAULT_CARVER_RANGE * 2 - 1) * 16;
        let src_min_x = source_chunk.x << 4;
        let src_min_z = source_chunk.z << 4;
        let x = f64::from(src_min_x + next_int_bound(rng, 16));
        let y = f64::from(self.y.sample(rng, ctx));
        let z = f64::from(src_min_z + next_int_bound(rng, 16));
        let horiz_rot = rng.next_float() * 6.283_185_5_f32;
        let vert_rot = self.vertical_rotation.sample(rng);
        let y_scale = f64::from(self.shape.y_scale.sample(rng));
        let thickness = self.shape.thickness.sample(rng);
        let dist = ((max_distance as f32) * self.shape.distance_factor.sample(rng)) as i32;
        let tunnel_seed = rng.next_long();
        self.do_carve(
            ctx,
            target,
            tunnel_seed,
            x,
            y,
            z,
            thickness,
            horiz_rot,
            vert_rot,
            0,
            dist,
            y_scale,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn do_carve(
        self,
        ctx: CarvingContext,
        target: &mut CarveTarget<'_>,
        tunnel_seed: i64,
        mut x: f64,
        mut y: f64,
        mut z: f64,
        thickness: f32,
        mut horiz_rot: f32,
        mut vert_rot: f32,
        step: i32,
        distance: i32,
        y_scale: f64,
    ) {
        let mut rng = LegacyRandomSource::new(tunnel_seed);
        let widths: Arc<[f32]> = self.init_width_factors(ctx, &mut rng).into();
        let mut y_rota = 0.0_f32;
        let mut x_rota = 0.0_f32;

        for current_step in step..distance {
            let angle = f64::from((current_step as f32) * std::f32::consts::PI / (distance as f32));
            let mut horizontal_radius = 1.5 + f64::from(mc_sin(angle) * thickness);
            let mut vertical_radius = horizontal_radius * y_scale;

            horizontal_radius *= f64::from(self.shape.horizontal_radius_factor.sample(&mut rng));
            vertical_radius = self.update_vertical_radius(
                &mut rng,
                vertical_radius,
                distance as f32,
                current_step as f32,
            );

            let xc = mc_cos(f64::from(vert_rot));
            let xs = mc_sin(f64::from(vert_rot));
            x += f64::from(mc_cos(f64::from(horiz_rot)) * xc);
            y += f64::from(xs);
            z += f64::from(mc_sin(f64::from(horiz_rot)) * xc);

            vert_rot *= 0.7;
            vert_rot += x_rota * 0.05;
            horiz_rot += y_rota * 0.05;
            x_rota *= 0.8;
            y_rota *= 0.5;
            x_rota += (rng.next_float() - rng.next_float()) * rng.next_float() * 2.0;
            y_rota += (rng.next_float() - rng.next_float()) * rng.next_float() * 4.0;

            if next_int_bound(&mut rng, 4) != 0 {
                if !target.advance(x, z, distance - current_step, thickness) {
                    return;
                }
                target.ellipsoid(
                    x,
                    y,
                    z,
                    horizontal_radius,
                    vertical_radius,
                    CarveShape::Canyon {
                        min_y: ctx.min_gen_y,
                        widths: Arc::clone(&widths),
                    },
                );
            }
        }
    }

    fn init_width_factors(self, ctx: CarvingContext, rng: &mut LegacyRandomSource) -> Vec<f32> {
        let depth = ctx.gen_depth.max(1) as usize;
        let mut factors = vec![1.0_f32; depth];
        let mut width_factor = 1.0_f32;
        let smoothness = self.shape.width_smoothness.max(1);
        for (idx, slot) in factors.iter_mut().enumerate() {
            if idx == 0 || next_int_bound(rng, smoothness) == 0 {
                width_factor = 1.0 + rng.next_float() * rng.next_float();
            }
            *slot = width_factor * width_factor;
        }
        factors
    }

    fn update_vertical_radius(
        self,
        rng: &mut LegacyRandomSource,
        vertical_radius: f64,
        distance: f32,
        current_step: f32,
    ) -> f64 {
        let vertical_multiplier = 1.0 - (0.5 - current_step / distance).abs() * 2.0;
        let factor = self.shape.vertical_radius_default_factor
            + self.shape.vertical_radius_center_factor * vertical_multiplier;
        f64::from(factor) * vertical_radius * f64::from(random_between(rng, 0.75, 1.0))
    }
}

// ---------------------------------------------------------------------------
// Chunk Carving & Mask Application (`NoiseBasedChunkGenerator.generateCarvers` / `applyCarvingMask`)
// ---------------------------------------------------------------------------

#[inline]
pub fn is_uncarvable(state: VanillaBlockState) -> bool {
    // `tags/block/uncarvable.json` contains `minecraft:bedrock`.
    blocks::state_to_block(state)
        .and_then(blocks::block_meta)
        .is_some_and(|m| m.name == "bedrock")
}

/// Checks if a block is replaceable by Overworld/Nether carvers (everything except uncarvable bedrock and fluids when avoiding water).
#[inline]
pub fn is_carver_replaceable(state: VanillaBlockState) -> bool {
    !is_uncarvable(state) && !blocks::is_air(state)
}

/// Keep only geometry and the cuts that reached each target. Applying
/// a mask never needs to rasterize the rest of the 17×17 neighborhood.
struct Patch {
    target: ChunkPos,
    cuts: Box<[usize]>,
}

struct CarvingSource {
    source: ChunkPos,
    carvers: &'static [CarverId],
    patches: Box<[Patch]>,
    cuts: Box<[Cut]>,
    bytes: usize,
}

impl CarvingSource {
    fn build(
        seed: i64,
        ctx: CarvingContext,
        source: ChunkPos,
        carvers: &'static [CarverId],
    ) -> Self {
        #[cfg(test)]
        let time_source_walk = std::time::Instant::now();
        let mut cuts = Vec::new();
        let mut targets = std::collections::BTreeMap::new();
        let mut target = CarveTarget::Nearby {
            source,
            trail: ReachTrail::default(),
            cuts: &mut cuts,
            targets: &mut targets,
        };
        for (index, &id) in carvers.iter().enumerate() {
            let mut rng = large_feature_seed(seed.wrapping_add(index as i64), source.x, source.z);
            let cfg = id.config();
            if cfg.is_start_chunk(&mut rng) {
                match cfg {
                    CarverConfig::Cave(c) => c.carve_into(ctx, &mut rng, source, &mut target),
                    CarverConfig::Canyon(c) => c.carve_into(ctx, &mut rng, source, &mut target),
                }
            }
        }
        #[cfg(test)]
        crate::vanilla_generator::record(71, time_source_walk);
        #[cfg(test)]
        let time_compress_mask = std::time::Instant::now();
        let mut bytes = std::mem::size_of_val(cuts.as_slice());
        // Canyon cuts share one immutable width profile per path.
        let mut last = None;
        for cut in &cuts {
            if let CarveShape::Canyon { widths, .. } = &cut.shape
                && last.is_none_or(|prior| !Arc::ptr_eq(prior, widths))
            {
                bytes += std::mem::size_of_val(&**widths) + 2 * size_of::<usize>();
                last = Some(widths);
            }
        }
        let mut patches = Vec::with_capacity(targets.len());
        for (target, indices) in targets {
            bytes += size_of::<Patch>() + std::mem::size_of_val(indices.as_slice());
            patches.push(Patch {
                target,
                cuts: indices.into_boxed_slice(),
            });
        }
        #[cfg(test)]
        crate::vanilla_generator::record(72, time_compress_mask);
        Self {
            source,
            carvers,
            patches: patches.into_boxed_slice(),
            cuts: cuts.into_boxed_slice(),
            bytes,
        }
    }

    fn apply(&self, chunk: ChunkPos, mask: &mut CarvingMask) {
        if let Some(patch) = self.patches.iter().find(|p| p.target == chunk) {
            #[cfg(test)]
            let time_cut = std::time::Instant::now();
            for &index in &patch.cuts {
                self.cuts[index].apply(chunk, mask);
            }
            #[cfg(test)]
            crate::vanilla_generator::record(51, time_cut);
        }
    }
}

/// Per generator, scoped to one seed, dimension and mask height. Up to
/// 4096 source keys and 8 MiB of cuts and indices, with rotating eviction.
#[derive(Default)]
pub(crate) struct CarvingCache {
    settings: Option<(i64, CarvingContext)>,
    slots: Vec<Option<CarvingSource>>,
    bytes: usize,
    hand: usize,
}

impl CarvingCache {
    const CAPACITY: usize = 8 * 1024 * 1024;

    pub(crate) fn mask(
        &mut self,
        seed: i64,
        ctx: CarvingContext,
        chunk: ChunkPos,
        mut carvers: impl FnMut(ChunkPos) -> &'static [CarverId],
    ) -> CarvingMask {
        if self.settings != Some((seed, ctx)) {
            self.slots.clear();
            self.slots.resize_with(64 * 64, || None);
            self.settings = Some((seed, ctx));
            self.bytes = 0;
        }
        let (min_y, max_y) = ctx.default_mask_bounds(7);
        let mut mask = CarvingMask::new(min_y, max_y);
        for dx in -CARVER_REACH_CHUNKS..=CARVER_REACH_CHUNKS {
            for dz in -CARVER_REACH_CHUNKS..=CARVER_REACH_CHUNKS {
                let source = ChunkPos {
                    x: chunk.x + dx,
                    z: chunk.z + dz,
                };
                // Even a hit advances the caller's climate tie state.
                let ids = carvers(source);
                let i = ((source.x & 63) + (source.z & 63) * 64) as usize;
                if let Some(entry) = &self.slots[i]
                    && entry.source == source
                    && entry.carvers == ids
                {
                    entry.apply(chunk, &mut mask);
                    continue;
                }
                #[cfg(test)]
                let time_source_build = std::time::Instant::now();
                let entry = CarvingSource::build(seed, ctx, source, ids);
                #[cfg(test)]
                crate::vanilla_generator::record(70, time_source_build);
                entry.apply(chunk, &mut mask);
                if entry.bytes > Self::CAPACITY {
                    continue;
                }
                if let Some(old) = self.slots[i].take() {
                    self.bytes -= old.bytes;
                }
                while self.bytes + entry.bytes > Self::CAPACITY {
                    if let Some(old) = self.slots[self.hand].take() {
                        self.bytes -= old.bytes;
                    }
                    self.hand = (self.hand + 1) % self.slots.len();
                }
                self.bytes += entry.bytes;
                self.slots[i] = Some(entry);
            }
        }
        mask
    }
}

/// Runs all carvers within `+-8` chunks of `target_chunk` into `mask`.
pub fn populate_carving_mask(
    world_seed: i64,
    ctx: CarvingContext,
    target_chunk: ChunkPos,
    mut carvers_for_source_chunk: impl FnMut(ChunkPos) -> &'static [CarverId],
    mask: &mut CarvingMask,
) {
    for dx in -CARVER_REACH_CHUNKS..=CARVER_REACH_CHUNKS {
        for dz in -CARVER_REACH_CHUNKS..=CARVER_REACH_CHUNKS {
            let source_chunk = ChunkPos {
                x: target_chunk.x + dx,
                z: target_chunk.z + dz,
            };
            let carvers = carvers_for_source_chunk(source_chunk);
            for (index, &carver_id) in carvers.iter().enumerate() {
                let mut rng = large_feature_seed(
                    world_seed.wrapping_add(index as i64),
                    source_chunk.x,
                    source_chunk.z,
                );
                let cfg = carver_id.config();
                if cfg.is_start_chunk(&mut rng) {
                    cfg.carve(ctx, &mut rng, target_chunk, source_chunk, mask);
                }
            }
        }
    }
}

/// Applies `mask` onto a chunk's block array (`y_fast` order: `(y - min_y) + (x + z * 16) * height`),
/// respecting `#minecraft:uncarvable`, `Aquifer::compute_substance(x, y, z, 0.0)`,
/// and `GRASS_BLOCK`/`MYCELIUM` -> `DIRT` top-material replacement.
#[allow(clippy::too_many_arguments)]
pub fn apply_carving_mask(
    chunk_pos: ChunkPos,
    min_y: i32,
    height: usize,
    mask: &CarvingMask,
    aquifer: &mut Aquifer,
    arena: &CompiledDensityArena,
    sampler_ctx: &mut SamplerContext<'_>,
    blocks_y_fast: &mut [VanillaBlockState],
    mut top_material_for: impl FnMut(i32, i32, i32, bool) -> Option<VanillaBlockState>,
) -> Vec<[i32; 3]> {
    apply_carving_mask_with_gradient(
        chunk_pos,
        min_y,
        height,
        mask,
        aquifer,
        arena,
        sampler_ctx,
        blocks_y_fast,
        |wx, wy, wz, under_fluid, _gx, _gz| top_material_for(wx, wy, wz, under_fluid),
    )
}

/// Applies `mask` onto a chunk's block array, passing `(gradient_x, gradient_z)` from
/// `WORLD_SURFACE_WG` to `top_material_for` (`NoiseBasedChunkGenerator.applyCarvingMask`).
#[allow(clippy::too_many_arguments)]
pub fn apply_carving_mask_with_gradient(
    chunk_pos: ChunkPos,
    min_y: i32,
    height: usize,
    mask: &CarvingMask,
    aquifer: &mut Aquifer,
    arena: &CompiledDensityArena,
    sampler_ctx: &mut SamplerContext<'_>,
    blocks_y_fast: &mut [VanillaBlockState],
    mut top_material_for: impl FnMut(i32, i32, i32, bool, i32, i32) -> Option<VanillaBlockState>,
) -> Vec<[i32; 3]> {
    let mut fluid_updates = Vec::new();
    let grass_block = blocks::default_state_by_name("grass_block");
    let mycelium = blocks::default_state_by_name("mycelium");
    let dirt = blocks::default_state_by_name("dirt");

    // The height map only affects exposed top material. Until the
    // first such replacement all edits are ordinary carves, so a scan
    // then sees exactly the heights an eager map would have tracked.
    let mut heights: Option<[i32; 256]> = None;

    let chunk_min_x = chunk_pos.x << 4;
    let chunk_min_z = chunk_pos.z << 4;

    mask.visit(|lx, lz, bottom_y, top_y| {
        let mut has_grass = false;
        let lx_u = usize::from(lx);
        let lz_u = usize::from(lz);
        let world_x = chunk_min_x + i32::from(lx);
        let world_z = chunk_min_z + i32::from(lz);
        let col_idx = lx_u + (lz_u << 4);
        let col_base = col_idx * height;

        let mut band = crate::vanilla_router::AquiferBand::new();
        let mut world_y = top_y;
        while world_y >= bottom_y {
            let Some(y_off) = world_y
                .checked_sub(min_y)
                .and_then(|d| usize::try_from(d).ok())
            else {
                world_y -= 1;
                continue;
            };
            if y_off >= height {
                world_y -= 1;
                continue;
            }
            let idx = col_base + y_off;
            let Some(&existing) = blocks_y_fast.get(idx) else {
                world_y -= 1;
                continue;
            };
            if is_uncarvable(existing) {
                world_y -= 1;
                continue;
            }
            if Some(existing) == grass_block || Some(existing) == mycelium {
                has_grass = true;
            }
            let pos = [world_x, world_y, world_z];
            if let Some(carved_state) = aquifer.carve(arena, sampler_ctx, pos, &mut band) {
                let has_fluid = blocks::has_fluid_flag(carved_state);
                blocks_y_fast[idx] = carved_state;
                if let Some(world_surface_wg) = &mut heights {
                    if !blocks::is_air(carved_state) {
                        if world_y + 1 > world_surface_wg[col_idx] {
                            world_surface_wg[col_idx] = world_y + 1;
                        }
                    } else if world_y + 1 == world_surface_wg[col_idx] {
                        let mut new_h = min_y;
                        for sy in (0..y_off).rev() {
                            if !blocks::is_air(blocks_y_fast[col_base + sy]) {
                                new_h = min_y + (sy as i32) + 1;
                                break;
                            }
                        }
                        world_surface_wg[col_idx] = new_h;
                    }
                }
                if aquifer.should_schedule_fluid_update() && has_fluid {
                    fluid_updates.push([world_x, world_y, world_z]);
                }
                if has_grass && y_off > 0 {
                    let below_idx = idx - 1;
                    if blocks_y_fast.get(below_idx).copied() == dirt {
                        let world_surface_wg = heights.get_or_insert_with(|| {
                            std::array::from_fn(|i| {
                                let start = i * height;
                                let end = (start + height).min(blocks_y_fast.len());
                                blocks_y_fast
                                    .get(start..end)
                                    .and_then(|col| col.iter().rposition(|&s| !blocks::is_air(s)))
                                    .map_or(min_y, |y| min_y + y as i32 + 1)
                            })
                        });
                        let gx = world_surface_wg[lx_u.min(14) + 1 + (lz_u << 4)]
                            - world_surface_wg[lx_u.saturating_sub(1) + (lz_u << 4)];
                        let gz = world_surface_wg[lx_u + ((lz_u.min(14) + 1) << 4)]
                            - world_surface_wg[lx_u + (lz_u.saturating_sub(1) << 4)];
                        if let Some(top_mat) =
                            top_material_for(world_x, world_y - 1, world_z, has_fluid, gx, gz)
                        {
                            blocks_y_fast[below_idx] = top_mat;
                            if !blocks::is_air(top_mat) && world_y > world_surface_wg[col_idx] {
                                world_surface_wg[col_idx] = world_y;
                            }
                            if blocks::has_fluid_flag(top_mat) {
                                fluid_updates.push([world_x, world_y - 1, world_z]);
                            }
                        }
                    }
                }
            }
            world_y -= 1;
        }
    });

    fluid_updates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_biomes::BIOME_PLAINS;
    use crate::vanilla_density::DensityError;
    use crate::vanilla_router::{
        BLOCK_AIR, BLOCK_LAVA, BLOCK_STONE, BLOCK_WATER, NoiseSettingsPreset, VanillaNoiseRouter,
    };

    #[test]
    fn carving_mask_bitset_and_column_visitor_match_vanilla_bounds() {
        let mut mask = CarvingMask::new(-63, 312);
        assert!(mask.is_empty());
        mask.carve(3, 10, 7);
        mask.carve(3, 11, 7);
        mask.carve(3, 12, 7);
        mask.carve(3, 20, 7);
        mask.carve(15, 312, 15);
        mask.carve(0, -63, 0);
        // Out of bounds ignored cleanly
        mask.carve(16, 10, 0);
        mask.carve(0, -64, 0);

        assert!(!mask.is_empty());
        assert!(mask.get(3, 11, 7));
        assert!(!mask.get(3, 13, 7));
        assert_eq!(mask.set_count(), 6);

        let mut spans = Vec::new();
        mask.visit(|x, z, bottom, top| spans.push((x, z, bottom, top)));
        assert_eq!(
            spans,
            vec![
                (0, 0, -63, -63),
                (3, 7, 10, 12),
                (3, 7, 20, 20),
                (15, 15, 312, 312)
            ]
        );
    }

    #[test]
    fn carved_spans_match_individual_bits_across_words() {
        let chunk = ChunkPos { x: -1, z: 3 };
        for h in [0.25, 1.75, 7.0, 31.0, 34.0, 80.0] {
            for y in [-64.5, -1.3, 58.5, 234.0, 318.0] {
                let mut actual = CarvingMask::new(-64, 318);
                let mut expected = actual.clone();
                let inside = |x: f64, y: f64, z: f64| x * x + y * y + z * z < 1.0;
                carve_ellipsoid(
                    chunk,
                    -3.2,
                    y,
                    51.5,
                    4.2,
                    h,
                    &mut actual,
                    |dx, dy, dz, _| !inside(dx, dy, dz),
                );
                for x in 0..16 {
                    for z in 0..16 {
                        let dx = (x as f64 - 16.0 + 0.5 + 3.2) / 4.2;
                        let dz = (z as f64 + 48.0 + 0.5 - 51.5) / 4.2;
                        for by in -63..=318 {
                            if inside(dx, (f64::from(by) - 0.5 - y) / h, dz) {
                                expected.carve(x, by, z);
                            }
                        }
                    }
                }
                assert!(actual == expected, "y={y} radius={h}");
            }
        }
    }

    #[test]
    fn reach_prefix_rechecks_sibling_forks_and_collisions() {
        let mut trail = ReachTrail::default();
        let a = ChunkPos { x: -1, z: -2 };
        let b = ChunkPos { x: 1, z: -2 };
        let step = |x| Reach {
            x,
            z: -24.0,
            remaining: 0,
            thickness: 1.0,
        };
        trail.steps.push(step(8.0));
        assert!(trail.reaches(a));
        trail.steps.push(step(-8.0));
        assert!(trail.reaches(a));
        assert!(!trail.reaches(b));
        assert!(trail.reaches(a));
        trail.rewind(1);
        trail.steps.push(step(24.0));
        assert!(!trail.reaches(a));
        assert!(trail.reaches(b));
        trail.rewind(0);
        trail.steps.push(step(-8.0));
        assert!(!trail.reaches(b));
    }

    #[test]
    fn delayed_cuts_cover_all_corner_masks() {
        let source = ChunkPos { x: -1, z: -1 };
        let mut hits = [0; 2];
        for i in 0..4096_i64 {
            if i >= 64 && hits.into_iter().all(|count| count > 0) {
                break;
            }
            let seed = (i - 32) * 1_000_003;
            let ctx = CarvingContext::OVERWORLD;
            let ids = &OVERWORLD_BIOME_CARVERS[..];
            let origin = CarvingSource::build(seed, ctx, source, ids);
            if origin.cuts.is_empty() {
                continue;
            }
            let (min_y, max_y) = ctx.default_mask_bounds(7);
            for patch in &origin.patches {
                for &idx in &patch.cuts {
                    let canyon = matches!(origin.cuts[idx].shape, CarveShape::Canyon { .. });
                    hits[usize::from(canyon)] += 1;
                }
            }
            for x in -3..=1 {
                for z in -3..=1 {
                    let chunk = ChunkPos { x, z };
                    let mut expected = CarvingMask::new(min_y, max_y);
                    let mut actual = expected.clone();
                    origin.apply(chunk, &mut actual);
                    populate_carving_mask(
                        seed,
                        ctx,
                        chunk,
                        |pos| if pos == source { ids } else { &[] },
                        &mut expected,
                    );
                    assert!(actual == expected, "seed={seed}, chunk={chunk:?}");
                }
            }
        }
        assert!(hits.into_iter().all(|count| count > 0));
    }

    #[test]
    fn cached_carvers_match_individual_source_walks() {
        let mut cache = CarvingCache::default();
        for (ctx, ids) in [
            (CarvingContext::OVERWORLD, &OVERWORLD_BIOME_CARVERS[..]),
            (CarvingContext::NETHER, &NETHER_BIOME_CARVERS[..]),
        ] {
            let (min_y, max_y) = ctx.default_mask_bounds(7);
            for seed in [0, 123456789, -11235] {
                let mut hits = 0;
                for x in [-3, -2, -1, 0, 1, 2, 62, -2] {
                    let pos = ChunkPos { x, z: -4 };
                    let mut expected = CarvingMask::new(min_y, max_y);
                    populate_carving_mask(seed, ctx, pos, |_| ids, &mut expected);
                    let mut calls = 0;
                    let actual = cache.mask(seed, ctx, pos, |source| {
                        assert_eq!(source.x, pos.x + calls / 17 - 8);
                        assert_eq!(source.z, pos.z + calls % 17 - 8);
                        calls += 1;
                        ids
                    });
                    assert_eq!(calls, 289);
                    assert!(actual == expected, "seed={seed} chunk={pos:?} ctx={ctx:?}");
                    hits += actual.set_count();
                    assert!(cache.bytes <= CarvingCache::CAPACITY);
                }
                assert!(hits > 0);
            }
        }
    }

    #[test]
    fn all_4_carvers_and_biome_attachments_are_deterministic() {
        assert_eq!(CarverId::ALL.len(), 4);
        assert_eq!(biome_carvers(BIOME_PLAINS).len(), 3);
        assert_eq!(biome_carvers(BIOME_NETHER_WASTES), &[CarverId::NetherCave]);
        assert_eq!(biome_carvers(BIOME_THE_END), &[]);
        assert_eq!(biome_carvers(BIOME_THE_VOID), &[]);

        let ctx = CarvingContext::OVERWORLD;
        let (min_y, max_y) = ctx.default_mask_bounds(7);
        let mut mask_a = CarvingMask::new(min_y, max_y);
        let mut mask_b = CarvingMask::new(min_y, max_y);

        // Search nearby chunks around origin so at least one cave/canyon hits (0, 0)
        populate_carving_mask(
            123456789,
            ctx,
            ChunkPos { x: 0, z: 0 },
            |_| &OVERWORLD_BIOME_CARVERS,
            &mut mask_a,
        );
        populate_carving_mask(
            123456789,
            ctx,
            ChunkPos { x: 0, z: 0 },
            |_| &OVERWORLD_BIOME_CARVERS,
            &mut mask_b,
        );
        assert_eq!(mask_a, mask_b);
        assert!(!mask_a.is_empty());
        assert!(mask_a.set_count() > 50);

        // Nether cave determinism
        let n_ctx = CarvingContext::NETHER;
        let (n_min, n_max) = n_ctx.default_mask_bounds(7);
        let mut n_mask = CarvingMask::new(n_min, n_max);
        populate_carving_mask(
            42,
            n_ctx,
            ChunkPos { x: 0, z: 0 },
            |_| &NETHER_BIOME_CARVERS,
            &mut n_mask,
        );
        assert!(!n_mask.is_empty());
    }

    #[test]
    fn apply_carving_mask_preserves_bedrock_avoids_water_and_fills_deep_lava()
    -> Result<(), DensityError> {
        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 77)?;
        let mut sampler_ctx = SamplerContext::cached();
        let chunk_pos = ChunkPos { x: 0, z: 0 };
        let mut nc = router.create_chunk_noise_chunk(&mut sampler_ctx, 0, 0)?;

        let min_y = -64;
        let height = 384;
        let mut blocks_buf = vec![BLOCK_STONE; 16 * 16 * height];

        let bedrock = blocks::default_state_by_name("bedrock").unwrap_or(BLOCK_STONE);
        // Set y=-64 as bedrock and y=60 at (2, 2) as water
        for x in 0..16 {
            for z in 0..16 {
                blocks_buf[(x + z * 16) * height] = bedrock;
            }
        }
        let water_idx = (60 - min_y) as usize + (2 + 2 * 16) * height;
        blocks_buf[water_idx] = BLOCK_WATER;

        let mut mask = CarvingMask::new(-63, 312);
        // Carve through water at y=60, dry stone at y=80, and deep underground y=-60
        mask.carve(2, 60, 2);
        mask.carve(2, 80, 2);
        mask.carve(2, -60, 2);

        let _updates = apply_carving_mask(
            chunk_pos,
            min_y,
            height,
            &mask,
            nc.aquifer_mut(),
            router.arena(),
            &mut sampler_ctx,
            &mut blocks_buf,
            |_, _, _, _| None,
        );

        // Bedrock stays untouched
        assert_eq!(blocks_buf[(2 + 2 * 16) * height], bedrock);
        // Deep underground below -54 fills with lava
        let deep_idx = (-60 - min_y) as usize + (2 + 2 * 16) * height;
        assert_eq!(blocks_buf[deep_idx], BLOCK_LAVA);
        // High stone (y=80) carved to air (or aquifer fluid if flooded)
        let high_idx = (80 - min_y) as usize + (2 + 2 * 16) * height;
        assert_ne!(blocks_buf[high_idx], BLOCK_STONE);
        assert!(blocks_buf[high_idx] == BLOCK_AIR || blocks_buf[high_idx] == BLOCK_WATER);
        // Vanilla applyCarvingMask only skips BlockTags.UNCARVABLE (no pre-aquifer fluid skip),
        // so existing water at y=60 is replaced by aquifer.compute_substance(2, 60, 2, 0.0).
        assert!(blocks_buf[water_idx] == BLOCK_AIR || blocks_buf[water_idx] == BLOCK_WATER);

        // apply_carving_mask_with_gradient passes real WORLD_SURFACE_WG gradients to top_material_for.
        let mut grad_buf = vec![BLOCK_AIR; 16 * 16 * height];
        let grass = blocks::default_state_by_name("grass_block").unwrap_or(BLOCK_STONE);
        let dirt = blocks::default_state_by_name("dirt").unwrap_or(BLOCK_STONE);
        for x in 0..16_usize {
            for z in 0..16_usize {
                let top_y = if x == 6 { 90 } else { 80 };
                let col = (x + z * 16) * height;
                for y in min_y..=top_y {
                    grad_buf[col + (y - min_y) as usize] = BLOCK_STONE;
                }
            }
        }
        let c_col = (5 + 5 * 16) * height;
        grad_buf[c_col + (80 - min_y) as usize] = grass;
        grad_buf[c_col + (79 - min_y) as usize] = dirt;

        let mut g_mask = CarvingMask::new(-63, 312);
        g_mask.carve(5, 80, 5);
        let mut observed_grad: Option<(i32, i32)> = None;
        let _ = apply_carving_mask_with_gradient(
            chunk_pos,
            min_y,
            height,
            &g_mask,
            nc.aquifer_mut(),
            router.arena(),
            &mut sampler_ctx,
            &mut grad_buf,
            |_wx, _wy, _wz, _under_fluid, gx, gz| {
                observed_grad = Some((gx, gz));
                None
            },
        );
        // After carving (5, 80, 5) to air, col (6,5) is at 90+1=91, col (4,5) is at 80+1=81 -> gx = 91 - 81 = 10
        assert_eq!(observed_grad, Some((10, 0)));

        Ok(())
    }
}
