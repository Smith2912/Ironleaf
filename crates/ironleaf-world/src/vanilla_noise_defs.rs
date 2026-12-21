//! MC 26.3 RNG (`Xoroshiro128PlusPlus`, `LegacyRandomSource`), 64 `NormalNoise`
//! definitions, `BlendedNoise`, `SimplexNoise`, and `VanillaRandomState`.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use crate::{
    named_octave_seed::digest_one_block,
    perlin_noise::{PerlinNoise, PreparedPerlinY},
    positional_random::{PositionalXoroshiro, coordinate_seed},
    xoroshiro::Xoroshiro128PlusPlus,
};

const MAX_REJECTION_DRAWS: usize = 65_536;
const SECOND_INPUT_FACTOR: f64 = 1.018_126_888_217_522_7;
const LAYER_DEVIATION_COEFF: f64 = 0.270_224_783_124_521_1;
const TARGET_DEVIATION_COEFF: f64 = 0.333_333_333_333_333_3;

const LEGACY_MULTIPLIER: u64 = 25_214_903_917;
const LEGACY_INCREMENT: u64 = 11;
const LEGACY_MASK: u64 = (1_u64 << 48) - 1;
const FLOAT_UNIT: f32 = 5.960_464_5e-8_f32;
const DOUBLE_UNIT: f64 = 1.110_223_024_625_156_5e-16_f64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseBuildError {
    InvalidBound,
    RejectionDrawLimit,
    InvalidAmplitudeCount,
    PositiveOctaveDisabled,
    PerlinConstruction,
    CompensationOverflow,
    NonFiniteRange,
}

// ---------------------------------------------------------------------------
// MD5 (RFC 1321) for arbitrary-length resource identifiers
// ---------------------------------------------------------------------------

fn md5_compress_block(state: &mut [u32; 4], block: &[u8; 64]) {
    const ROTATIONS: [[u32; 4]; 4] = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];
    const SINE_WORDS: [u32; 64] = [
        0xd76a_a478,
        0xe8c7_b756,
        0x2420_70db,
        0xc1bd_ceee,
        0xf57c_0faf,
        0x4787_c62a,
        0xa830_4613,
        0xfd46_9501,
        0x6980_98d8,
        0x8b44_f7af,
        0xffff_5bb1,
        0x895c_d7be,
        0x6b90_1122,
        0xfd98_7193,
        0xa679_438e,
        0x49b4_0821,
        0xf61e_2562,
        0xc040_b340,
        0x265e_5a51,
        0xe9b6_c7aa,
        0xd62f_105d,
        0x0244_1453,
        0xd8a1_e681,
        0xe7d3_fbc8,
        0x21e1_cde6,
        0xc337_07d6,
        0xf4d5_0d87,
        0x455a_14ed,
        0xa9e3_e905,
        0xfcef_a3f8,
        0x676f_02d9,
        0x8d2a_4c8a,
        0xfffa_3942,
        0x8771_f681,
        0x6d9d_6122,
        0xfde5_380c,
        0xa4be_ea44,
        0x4bde_cfa9,
        0xf6bb_4b60,
        0xbebf_bc70,
        0x289b_7ec6,
        0xeaa1_27fa,
        0xd4ef_3085,
        0x0488_1d05,
        0xd9d4_d039,
        0xe6db_99e5,
        0x1fa2_7cf8,
        0xc4ac_5665,
        0xf429_2244,
        0x432a_ff97,
        0xab94_23a7,
        0xfc93_a039,
        0x655b_59c3,
        0x8f0c_cc92,
        0xffef_f47d,
        0x8584_5dd1,
        0x6fa8_7e4f,
        0xfe2c_e6e0,
        0xa301_4314,
        0x4e08_11a1,
        0xf753_7e82,
        0xbd3a_f235,
        0x2ad7_d2bb,
        0xeb86_d391,
    ];
    let message: [u32; 16] = std::array::from_fn(|slot| {
        let off = slot * 4;
        u32::from_le_bytes([block[off], block[off + 1], block[off + 2], block[off + 3]])
    });
    let mut regs = *state;
    for (round, rotations) in ROTATIONS.iter().enumerate() {
        for step in 0..16 {
            let [a, b, c, d] = regs;
            let (selection, word) = match round {
                0 => ((b & c) | (!b & d), step),
                1 => ((b & d) | (c & !d), (5 * step + 1) % 16),
                2 => (b ^ c ^ d, (3 * step + 5) % 16),
                _ => (c ^ (b | !d), (7 * step) % 16),
            };
            let mixed = a
                .wrapping_add(selection)
                .wrapping_add(message[word])
                .wrapping_add(SINE_WORDS[round * 16 + step]);
            regs = [
                d,
                b.wrapping_add(mixed.rotate_left(rotations[step % 4])),
                b,
                c,
            ];
        }
    }
    for (slot, val) in state.iter_mut().enumerate() {
        *val = val.wrapping_add(regs[slot]);
    }
}

pub fn md5_digest(input: &[u8]) -> [u8; 16] {
    if input.len() <= 55 {
        let mut block = [0_u8; 64];
        block[..input.len()].copy_from_slice(input);
        block[input.len()] = 0x80;
        block[56..].copy_from_slice(&((input.len() as u64) * 8).to_le_bytes());
        return digest_one_block(block);
    }

    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    let mut offset = 0_usize;
    while offset + 64 <= input.len() {
        let mut block = [0_u8; 64];
        block.copy_from_slice(&input[offset..offset + 64]);
        md5_compress_block(&mut state, &block);
        offset += 64;
    }
    let rem = input.len() - offset;
    let mut tail = [0_u8; 64];
    tail[..rem].copy_from_slice(&input[offset..]);
    tail[rem] = 0x80;
    if rem >= 56 {
        md5_compress_block(&mut state, &tail);
        tail = [0_u8; 64];
    }
    tail[56..].copy_from_slice(&((input.len() as u64) * 8).to_le_bytes());
    md5_compress_block(&mut state, &tail);

    let mut out = [0_u8; 16];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

pub fn md5_seed_words(name: &str) -> [u64; 2] {
    let digest = md5_digest(name.as_bytes());
    [
        u64::from_be_bytes([
            digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
        ]),
        u64::from_be_bytes([
            digest[8], digest[9], digest[10], digest[11], digest[12], digest[13], digest[14],
            digest[15],
        ]),
    ]
}

// ---------------------------------------------------------------------------
// LegacyRandomSource & LegacyPositionalRandomFactory (70d65961)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyRandomSource {
    seed: u64,
}

impl LegacyRandomSource {
    #[inline]
    pub fn new(seed: i64) -> Self {
        Self {
            seed: ((seed as u64) ^ LEGACY_MULTIPLIER) & LEGACY_MASK,
        }
    }

    #[inline]
    pub fn set_seed(&mut self, seed: i64) {
        self.seed = ((seed as u64) ^ LEGACY_MULTIPLIER) & LEGACY_MASK;
    }

    #[inline]
    pub fn raw_seed(&self) -> u64 {
        self.seed
    }

    #[inline]
    pub fn next(&mut self, bits: u32) -> i32 {
        self.seed = (self
            .seed
            .wrapping_mul(LEGACY_MULTIPLIER)
            .wrapping_add(LEGACY_INCREMENT))
            & LEGACY_MASK;
        (self.seed >> (48 - bits)) as u32 as i32
    }

    #[inline]
    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    pub fn next_int_bound(&mut self, bound: i32) -> Result<i32, NoiseBuildError> {
        if bound <= 0 {
            return Err(NoiseBuildError::InvalidBound);
        }
        if (bound & bound.wrapping_sub(1)) == 0 {
            let prod = i64::from(bound) * i64::from(self.next(31));
            return Ok((prod >> 31) as i32);
        }
        for _ in 0..MAX_REJECTION_DRAWS {
            let sample = self.next(31);
            let modulo = sample % bound;
            if sample.wrapping_sub(modulo).wrapping_add(bound - 1) >= 0 {
                return Ok(modulo);
            }
        }
        Err(NoiseBuildError::RejectionDrawLimit)
    }

    #[inline]
    pub fn next_long(&mut self) -> i64 {
        let upper = self.next(32);
        let lower = self.next(32);
        (i64::from(upper) << 32).wrapping_add(i64::from(lower))
    }

    #[inline]
    pub fn next_boolean(&mut self) -> bool {
        self.next(1) != 0
    }

    #[inline]
    pub fn next_float(&mut self) -> f32 {
        (self.next(24) as f32) * FLOAT_UNIT
    }

    #[inline]
    pub fn next_double(&mut self) -> f64 {
        let upper = self.next(26);
        let lower = self.next(27);
        let combined = (i64::from(upper) << 27) + i64::from(lower);
        (combined as f64) * DOUBLE_UNIT
    }

    pub fn consume_count(&mut self, rounds: usize) {
        for _ in 0..rounds {
            let _ = self.next_int();
        }
    }

    pub fn fork(&mut self) -> Self {
        Self::new(self.next_long())
    }

    pub fn fork_positional(&mut self) -> LegacyPositionalRandomFactory {
        LegacyPositionalRandomFactory::new(self.next_long())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyPositionalRandomFactory {
    seed: i64,
}

impl LegacyPositionalRandomFactory {
    #[inline]
    pub const fn new(seed: i64) -> Self {
        Self { seed }
    }

    #[inline]
    pub const fn seed(&self) -> i64 {
        self.seed
    }

    #[inline]
    pub fn at(&self, x: i32, y: i32, z: i32) -> LegacyRandomSource {
        LegacyRandomSource::new(coordinate_seed(x, y, z) ^ self.seed)
    }

    #[inline]
    pub fn from_hash_of(&self, name: &str) -> LegacyRandomSource {
        let positional_seed = java_string_hash_code(name);
        LegacyRandomSource::new(i64::from(positional_seed) ^ self.seed)
    }

    #[inline]
    pub fn from_seed(&self, seed: i64) -> LegacyRandomSource {
        LegacyRandomSource::new(seed)
    }
}

#[inline]
pub fn java_string_hash_code(s: &str) -> i32 {
    let mut h = 0_i32;
    for unit in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(i32::from(unit));
    }
    h
}

// ---------------------------------------------------------------------------
// Unified RandomSource & PositionalRandomFactory
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VanillaRandom {
    Xoroshiro(Xoroshiro128PlusPlus),
    Legacy(LegacyRandomSource),
}

impl VanillaRandom {
    #[inline]
    pub fn from_seed(seed: i64, legacy: bool) -> Self {
        if legacy {
            Self::Legacy(LegacyRandomSource::new(seed))
        } else {
            Self::Xoroshiro(Xoroshiro128PlusPlus::from_seed(seed))
        }
    }

    #[inline]
    pub fn next_int_bound(&mut self, bound: i32) -> Result<i32, NoiseBuildError> {
        match self {
            Self::Xoroshiro(rng) => rng
                .next_int(bound, MAX_REJECTION_DRAWS)
                .map(|draw| draw.value)
                .map_err(|_| NoiseBuildError::RejectionDrawLimit),
            Self::Legacy(rng) => rng.next_int_bound(bound),
        }
    }

    #[inline]
    pub fn next_long(&mut self) -> i64 {
        match self {
            Self::Xoroshiro(rng) => rng.next_long(),
            Self::Legacy(rng) => rng.next_long(),
        }
    }

    #[inline]
    pub fn next_float(&mut self) -> f32 {
        match self {
            Self::Xoroshiro(rng) => rng.next_float(),
            Self::Legacy(rng) => rng.next_float(),
        }
    }

    #[inline]
    pub fn next_double(&mut self) -> f64 {
        match self {
            Self::Xoroshiro(rng) => rng.next_double(),
            Self::Legacy(rng) => rng.next_double(),
        }
    }

    pub fn consume_count(&mut self, rounds: usize) {
        match self {
            Self::Xoroshiro(rng) => {
                for _ in 0..rounds {
                    let _ = rng.next_u64();
                }
            }
            Self::Legacy(rng) => rng.consume_count(rounds),
        }
    }

    pub fn fork(&mut self) -> Self {
        match self {
            Self::Xoroshiro(rng) => Self::Xoroshiro(rng.fork()),
            Self::Legacy(rng) => Self::Legacy(rng.fork()),
        }
    }

    pub fn fork_positional(&mut self) -> VanillaPositionalFactory {
        match self {
            Self::Xoroshiro(rng) => {
                VanillaPositionalFactory::Xoroshiro(PositionalXoroshiro::fork_from(rng))
            }
            Self::Legacy(rng) => VanillaPositionalFactory::Legacy(rng.fork_positional()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VanillaPositionalFactory {
    Xoroshiro(PositionalXoroshiro),
    Legacy(LegacyPositionalRandomFactory),
}

impl VanillaPositionalFactory {
    #[inline]
    pub fn at(&self, x: i32, y: i32, z: i32) -> VanillaRandom {
        match self {
            Self::Xoroshiro(f) => VanillaRandom::Xoroshiro(f.at(x, y, z)),
            Self::Legacy(f) => VanillaRandom::Legacy(f.at(x, y, z)),
        }
    }

    pub fn from_hash_of(&self, name: &str) -> VanillaRandom {
        match self {
            Self::Xoroshiro(f) => {
                let [name_lo, name_hi] = md5_seed_words(name);
                let [f_lo, f_hi] = f.state();
                VanillaRandom::Xoroshiro(Xoroshiro128PlusPlus::from_state(
                    name_lo ^ f_lo,
                    name_hi ^ f_hi,
                ))
            }
            Self::Legacy(f) => VanillaRandom::Legacy(f.from_hash_of(name)),
        }
    }

    pub fn from_seed(&self, seed: i64) -> VanillaRandom {
        match self {
            Self::Xoroshiro(f) => VanillaRandom::Xoroshiro(f.for_seed(seed)),
            Self::Legacy(f) => VanillaRandom::Legacy(f.from_seed(seed)),
        }
    }
}

// ---------------------------------------------------------------------------
// Perlin Construction from VanillaRandom & SimplexNoise
// ---------------------------------------------------------------------------

pub fn perlin_from_random(
    random: &mut VanillaRandom,
    noise_offset_scale: f64,
) -> Result<(PerlinNoise, [f64; 3], [u8; 256]), NoiseBuildError> {
    let ox = random.next_double() * noise_offset_scale;
    let oy = random.next_double() * noise_offset_scale;
    let oz = random.next_double() * noise_offset_scale;
    let mut perms: [u8; 256] = std::array::from_fn(|i| i as u8);
    for i in 0..256 {
        let offset = random.next_int_bound(256 - i as i32)? as usize;
        perms.swap(i, i + offset);
    }
    let offsets = [ox, oy, oz];
    let noise =
        PerlinNoise::from_parts(perms, offsets).map_err(|_| NoiseBuildError::PerlinConstruction)?;
    Ok((noise, offsets, perms))
}

/// Exact MC 26.3 `SimplexNoise` used by `EndIslandFunction` (`end_outer_islands`).
#[derive(Debug, Clone, Copy)]
pub struct SimplexNoise {
    perms: [u8; 256],
    offset_x: f64,
    offset_y: f64,
    #[allow(dead_code)]
    offset_z: f64,
}

impl SimplexNoise {
    const SQRT_3: f64 = 1.732_050_807_568_877_2; // Math.sqrt(3.0D)
    const F2: f64 = 0.5 * (Self::SQRT_3 - 1.0);
    const G2: f64 = (3.0 - Self::SQRT_3) / 6.0;
    const GRAD: [[i32; 3]; 16] = [
        [1, 1, 0],
        [-1, 1, 0],
        [1, -1, 0],
        [-1, -1, 0],
        [1, 0, 1],
        [-1, 0, 1],
        [1, 0, -1],
        [-1, 0, -1],
        [0, 1, 1],
        [0, -1, 1],
        [0, 1, -1],
        [0, -1, -1],
        [1, 1, 0],
        [0, -1, 1],
        [-1, 1, 0],
        [0, -1, -1],
    ];

    pub fn new(
        random: &mut VanillaRandom,
        discard_noise_offset: bool,
    ) -> Result<Self, NoiseBuildError> {
        let scale = if discard_noise_offset { 0.0 } else { 256.0 };
        let ox = random.next_double() * scale;
        let oy = random.next_double() * scale;
        let oz = random.next_double() * scale;
        let mut perms: [u8; 256] = std::array::from_fn(|i| i as u8);
        for i in 0..256 {
            let offset = random.next_int_bound(256 - i as i32)? as usize;
            perms.swap(i, i + offset);
        }
        Ok(Self {
            perms,
            offset_x: ox,
            offset_y: oy,
            offset_z: oz,
        })
    }

    #[inline]
    fn permute(&self, x: i32) -> usize {
        usize::from(self.perms[(x & 255) as usize])
    }

    #[inline]
    fn corner_noise_3d(index: usize, x: f64, y: f64, z: f64, base: f64) -> f64 {
        let mut t0 = base - x * x - y * y - z * z;
        if t0 < 0.0 {
            0.0
        } else {
            t0 *= t0;
            let g = Self::GRAD[index];
            let dot = f64::from(g[0]) * x + f64::from(g[1]) * y + f64::from(g[2]) * z;
            t0 * t0 * dot
        }
    }

    pub fn get_2d(&self, xin_raw: f64, yin_raw: f64) -> f32 {
        let xin = xin_raw + self.offset_x;
        let yin = yin_raw + self.offset_y;
        let s = (xin + yin) * Self::F2;
        let i = (xin + s).floor() as i32;
        let j = (yin + s).floor() as i32;
        let t = f64::from(i + j) * Self::G2;
        let x0_origin = f64::from(i) - t;
        let y0_origin = f64::from(j) - t;
        let x0 = xin - x0_origin;
        let y0 = yin - y0_origin;
        let (i1, j1) = if x0 > y0 {
            (1_i32, 0_i32)
        } else {
            (0_i32, 1_i32)
        };
        let x1 = x0 - f64::from(i1) + Self::G2;
        let y1 = y0 - f64::from(j1) + Self::G2;
        let x2 = x0 - 1.0 + 2.0 * Self::G2;
        let y2 = y0 - 1.0 + 2.0 * Self::G2;
        let ii = i & 255;
        let jj = j & 255;
        let gi0 = self.permute(ii + self.permute(jj) as i32) % 12;
        let gi1 = self.permute(ii + i1 + self.permute(jj + j1) as i32) % 12;
        let gi2 = self.permute(ii + 1 + self.permute(jj + 1) as i32) % 12;
        let n0 = Self::corner_noise_3d(gi0, x0, y0, 0.0, 0.5);
        let n1 = Self::corner_noise_3d(gi1, x1, y1, 0.0, 0.5);
        let n2 = Self::corner_noise_3d(gi2, x2, y2, 0.0, 0.5);
        (70.0 * (n0 + n1 + n2)) as f32
    }
}

// ---------------------------------------------------------------------------
// 64 MC 26.3 NormalNoise Definitions (`worldgen/noise/*.json`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum NoiseKey {
    AquiferBarrier = 0,
    AquiferFluidLevelFloodedness = 1,
    AquiferFluidLevelSpread = 2,
    AquiferLava = 3,
    BadlandsPillar = 4,
    BadlandsPillarRoof = 5,
    BadlandsSurface = 6,
    Calcite = 7,
    CaveCheese = 8,
    CaveEntrance = 9,
    CaveLayer = 10,
    ClayBandsOffset = 11,
    Continentalness = 12,
    ContinentalnessLarge = 13,
    Erosion = 14,
    ErosionLarge = 15,
    Gravel = 16,
    GravelLayer = 17,
    Ice = 18,
    IcebergPillar = 19,
    IcebergPillarRoof = 20,
    IcebergSurface = 21,
    Jagged = 22,
    NetherTemperature = 23,
    NetherVegetation = 24,
    NetherStateSelector = 25,
    NetherWart = 26,
    Netherrack = 27,
    Noodle = 28,
    NoodleRidgeA = 29,
    NoodleRidgeB = 30,
    NoodleThickness = 31,
    Offset = 32,
    OreGap = 33,
    OreVeinA = 34,
    OreVeinB = 35,
    OreVeininess = 36,
    PackedIce = 37,
    Patch = 38,
    Pillar = 39,
    PillarRareness = 40,
    PillarThickness = 41,
    PowderSnow = 42,
    Ridge = 43,
    SmallPatch = 44,
    SoulSandLayer = 45,
    Spaghetti2d = 46,
    Spaghetti2dElevation = 47,
    Spaghetti2dModulator = 48,
    Spaghetti2dThickness = 49,
    Spaghetti3d1 = 50,
    Spaghetti3d2 = 51,
    Spaghetti3dRarity = 52,
    Spaghetti3dThickness = 53,
    SpaghettiRoughness = 54,
    SpaghettiRoughnessModulator = 55,
    SulfurCaveGradient = 56,
    Surface = 57,
    SurfaceSecondary = 58,
    SurfaceSwamp = 59,
    Temperature = 60,
    TemperatureLarge = 61,
    Vegetation = 62,
    VegetationLarge = 63,
}

pub const NOISE_KEY_COUNT: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormalNoiseDef {
    pub key: NoiseKey,
    pub name: &'static str,
    pub base_octave: i32,
    pub base_amplitude: f64,
    pub octave_count: usize,
    pub normalize: bool,
    pub amplitude_modifiers: &'static [f64],
}

pub static VANILLA_NOISE_DEFS: [NormalNoiseDef; NOISE_KEY_COUNT] = [
    NormalNoiseDef {
        key: NoiseKey::AquiferBarrier,
        name: "minecraft:aquifer_barrier",
        base_octave: -3,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::AquiferFluidLevelFloodedness,
        name: "minecraft:aquifer_fluid_level_floodedness",
        base_octave: -7,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::AquiferFluidLevelSpread,
        name: "minecraft:aquifer_fluid_level_spread",
        base_octave: -5,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::AquiferLava,
        name: "minecraft:aquifer_lava",
        base_octave: -1,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::BadlandsPillar,
        name: "minecraft:badlands_pillar",
        base_octave: -2,
        base_amplitude: 0.939_546_696_581_729,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::BadlandsPillarRoof,
        name: "minecraft:badlands_pillar_roof",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::BadlandsSurface,
        name: "minecraft:badlands_surface",
        base_octave: -6,
        base_amplitude: 0.938_173_258_775_100_8,
        octave_count: 3,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Calcite,
        name: "minecraft:calcite",
        base_octave: -9,
        base_amplitude: 0.939_546_696_581_729,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::CaveCheese,
        name: "minecraft:cave_cheese",
        base_octave: -8,
        base_amplitude: 0.836_130_052_435_606_8,
        octave_count: 9,
        normalize: true,
        amplitude_modifiers: &[0.5, 1.0, 2.0, 1.0, 2.0, 1.0, 0.0, 2.0, 0.0],
    },
    NormalNoiseDef {
        key: NoiseKey::CaveEntrance,
        name: "minecraft:cave_entrance",
        base_octave: -7,
        base_amplitude: 0.850_063_488_707_116_7,
        octave_count: 3,
        normalize: true,
        amplitude_modifiers: &[0.4, 0.5, 1.0],
    },
    NormalNoiseDef {
        key: NoiseKey::CaveLayer,
        name: "minecraft:cave_layer",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::ClayBandsOffset,
        name: "minecraft:clay_bands_offset",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Continentalness,
        name: "minecraft:continentalness",
        base_octave: -9,
        base_amplitude: 0.888_083_289_620_522_3,
        octave_count: 9,
        normalize: true,
        amplitude_modifiers: &[1.0, 1.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0],
    },
    NormalNoiseDef {
        key: NoiseKey::ContinentalnessLarge,
        name: "minecraft:continentalness_large",
        base_octave: -11,
        base_amplitude: 0.888_083_289_620_522_3,
        octave_count: 9,
        normalize: true,
        amplitude_modifiers: &[1.0, 1.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0],
    },
    NormalNoiseDef {
        key: NoiseKey::Erosion,
        name: "minecraft:erosion",
        base_octave: -9,
        base_amplitude: 1.063_180_125_160_734,
        octave_count: 5,
        normalize: true,
        amplitude_modifiers: &[1.0, 1.0, 0.0, 1.0, 1.0],
    },
    NormalNoiseDef {
        key: NoiseKey::ErosionLarge,
        name: "minecraft:erosion_large",
        base_octave: -11,
        base_amplitude: 1.063_180_125_160_734,
        octave_count: 5,
        normalize: true,
        amplitude_modifiers: &[1.0, 1.0, 0.0, 1.0, 1.0],
    },
    NormalNoiseDef {
        key: NoiseKey::Gravel,
        name: "minecraft:gravel",
        base_octave: -8,
        base_amplitude: 0.939_546_696_581_729,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::GravelLayer,
        name: "minecraft:gravel_layer",
        base_octave: -8,
        base_amplitude: 1.056_960_674_715_145_7,
        octave_count: 9,
        normalize: true,
        amplitude_modifiers: &[
            1.0,
            1.0,
            1.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.013_333_333_333_333_334,
        ],
    },
    NormalNoiseDef {
        key: NoiseKey::Ice,
        name: "minecraft:ice",
        base_octave: -4,
        base_amplitude: 0.939_546_696_581_729,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::IcebergPillar,
        name: "minecraft:iceberg_pillar",
        base_octave: -6,
        base_amplitude: 0.939_546_696_581_729,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::IcebergPillarRoof,
        name: "minecraft:iceberg_pillar_roof",
        base_octave: -3,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::IcebergSurface,
        name: "minecraft:iceberg_surface",
        base_octave: -6,
        base_amplitude: 0.938_173_258_775_100_8,
        octave_count: 3,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Jagged,
        name: "minecraft:jagged",
        base_octave: -16,
        base_amplitude: 1.038_310_485_607_373_7,
        octave_count: 16,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::NetherTemperature,
        name: "minecraft:nether/temperature",
        base_octave: -7,
        base_amplitude: 0.949_473_105_442_798_1,
        octave_count: 2,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::NetherVegetation,
        name: "minecraft:nether/vegetation",
        base_octave: -7,
        base_amplitude: 0.949_473_105_442_798_1,
        octave_count: 2,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::NetherStateSelector,
        name: "minecraft:nether_state_selector",
        base_octave: -4,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::NetherWart,
        name: "minecraft:nether_wart",
        base_octave: -3,
        base_amplitude: 1.382_710_211_574_834_4,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[1.0, 0.0, 0.0, 0.9],
    },
    NormalNoiseDef {
        key: NoiseKey::Netherrack,
        name: "minecraft:netherrack",
        base_octave: -3,
        base_amplitude: 1.465_949_176_137_022_2,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[1.0, 0.0, 0.0, 0.35],
    },
    NormalNoiseDef {
        key: NoiseKey::Noodle,
        name: "minecraft:noodle",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::NoodleRidgeA,
        name: "minecraft:noodle_ridge_a",
        base_octave: -7,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::NoodleRidgeB,
        name: "minecraft:noodle_ridge_b",
        base_octave: -7,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::NoodleThickness,
        name: "minecraft:noodle_thickness",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Offset,
        name: "minecraft:offset",
        base_octave: -3,
        base_amplitude: 0.938_173_258_775_100_5,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[1.0, 1.0, 1.0, 0.0],
    },
    NormalNoiseDef {
        key: NoiseKey::OreGap,
        name: "minecraft:ore_gap",
        base_octave: -5,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::OreVeinA,
        name: "minecraft:ore_vein_a",
        base_octave: -7,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::OreVeinB,
        name: "minecraft:ore_vein_b",
        base_octave: -7,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::OreVeininess,
        name: "minecraft:ore_veininess",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::PackedIce,
        name: "minecraft:packed_ice",
        base_octave: -7,
        base_amplitude: 0.939_546_696_581_729,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Patch,
        name: "minecraft:patch",
        base_octave: -5,
        base_amplitude: 1.637_127_519_350_388,
        octave_count: 6,
        normalize: true,
        amplitude_modifiers: &[1.0, 0.0, 0.0, 0.0, 0.0, 0.013_333_333_333_333_334],
    },
    NormalNoiseDef {
        key: NoiseKey::Pillar,
        name: "minecraft:pillar",
        base_octave: -7,
        base_amplitude: 0.949_473_105_442_798_1,
        octave_count: 2,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::PillarRareness,
        name: "minecraft:pillar_rareness",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::PillarThickness,
        name: "minecraft:pillar_thickness",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::PowderSnow,
        name: "minecraft:powder_snow",
        base_octave: -6,
        base_amplitude: 0.939_546_696_581_729,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Ridge,
        name: "minecraft:ridge",
        base_octave: -7,
        base_amplitude: 0.914_715_214_995_013_7,
        octave_count: 6,
        normalize: true,
        amplitude_modifiers: &[1.0, 2.0, 1.0, 0.0, 0.0, 0.0],
    },
    NormalNoiseDef {
        key: NoiseKey::SmallPatch,
        name: "minecraft:small_patch",
        base_octave: -3,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[3.0],
    },
    NormalNoiseDef {
        key: NoiseKey::SoulSandLayer,
        name: "minecraft:soul_sand_layer",
        base_octave: -8,
        base_amplitude: 1.056_960_674_715_145_7,
        octave_count: 9,
        normalize: true,
        amplitude_modifiers: &[
            1.0,
            1.0,
            1.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.013_333_333_333_333_334,
        ],
    },
    NormalNoiseDef {
        key: NoiseKey::Spaghetti2d,
        name: "minecraft:spaghetti_2d",
        base_octave: -7,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Spaghetti2dElevation,
        name: "minecraft:spaghetti_2d_elevation",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Spaghetti2dModulator,
        name: "minecraft:spaghetti_2d_modulator",
        base_octave: -11,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Spaghetti2dThickness,
        name: "minecraft:spaghetti_2d_thickness",
        base_octave: -11,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Spaghetti3d1,
        name: "minecraft:spaghetti_3d_1",
        base_octave: -7,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Spaghetti3d2,
        name: "minecraft:spaghetti_3d_2",
        base_octave: -7,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Spaghetti3dRarity,
        name: "minecraft:spaghetti_3d_rarity",
        base_octave: -11,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Spaghetti3dThickness,
        name: "minecraft:spaghetti_3d_thickness",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::SpaghettiRoughness,
        name: "minecraft:spaghetti_roughness",
        base_octave: -5,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::SpaghettiRoughnessModulator,
        name: "minecraft:spaghetti_roughness_modulator",
        base_octave: -8,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::SulfurCaveGradient,
        name: "minecraft:sulfur_cave_gradient",
        base_octave: -5,
        base_amplitude: 1.181_750_783_395_565_4,
        octave_count: 3,
        normalize: true,
        amplitude_modifiers: &[1.0, 0.0, 1.0],
    },
    NormalNoiseDef {
        key: NoiseKey::Surface,
        name: "minecraft:surface",
        base_octave: -6,
        base_amplitude: 0.938_173_258_775_100_8,
        octave_count: 3,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::SurfaceSecondary,
        name: "minecraft:surface_secondary",
        base_octave: -6,
        base_amplitude: 1.058_276_916_509_610_6,
        octave_count: 4,
        normalize: true,
        amplitude_modifiers: &[1.0, 1.0, 0.0, 1.0],
    },
    NormalNoiseDef {
        key: NoiseKey::SurfaceSwamp,
        name: "minecraft:surface_swamp",
        base_octave: -2,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: true,
        amplitude_modifiers: &[],
    },
    NormalNoiseDef {
        key: NoiseKey::Temperature,
        name: "minecraft:temperature",
        base_octave: -10,
        base_amplitude: 1.245_300_792_671_347_3,
        octave_count: 6,
        normalize: true,
        amplitude_modifiers: &[1.5, 0.0, 1.0, 0.0, 0.0, 0.0],
    },
    NormalNoiseDef {
        key: NoiseKey::TemperatureLarge,
        name: "minecraft:temperature_large",
        base_octave: -12,
        base_amplitude: 1.245_300_792_671_347_3,
        octave_count: 6,
        normalize: true,
        amplitude_modifiers: &[1.5, 0.0, 1.0, 0.0, 0.0, 0.0],
    },
    NormalNoiseDef {
        key: NoiseKey::Vegetation,
        name: "minecraft:vegetation",
        base_octave: -8,
        base_amplitude: 0.949_473_105_442_797_8,
        octave_count: 6,
        normalize: true,
        amplitude_modifiers: &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
    },
    NormalNoiseDef {
        key: NoiseKey::VegetationLarge,
        name: "minecraft:vegetation_large",
        base_octave: -10,
        base_amplitude: 0.949_473_105_442_797_8,
        octave_count: 6,
        normalize: true,
        amplitude_modifiers: &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
    },
];

impl NoiseKey {
    #[inline]
    pub const fn as_index(self) -> usize {
        self as u8 as usize
    }

    #[inline]
    pub fn definition(self) -> &'static NormalNoiseDef {
        &VANILLA_NOISE_DEFS[self.as_index()]
    }

    #[inline]
    pub fn name(self) -> &'static str {
        self.definition().name
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let normalized = if name.contains(':') {
            name
        } else {
            return VANILLA_NOISE_DEFS
                .iter()
                .find(|d| d.name.strip_prefix("minecraft:") == Some(name))
                .map(|d| d.key);
        };
        let idx = VANILLA_NOISE_DEFS
            .binary_search_by(|d| d.name.cmp(normalized))
            .ok()?;
        Some(VANILLA_NOISE_DEFS[idx].key)
    }
}

#[derive(Debug, Clone, Copy)]
struct OctaveInfo {
    octave_index: i32,
    frequency: f64,
    amplitude: f64,
}

impl NormalNoiseDef {
    fn build_octaves_and_factor(&self) -> Result<(Vec<OctaveInfo>, f64, f32), NoiseBuildError> {
        if !self.amplitude_modifiers.is_empty()
            && self.amplitude_modifiers.len() != self.octave_count
        {
            return Err(NoiseBuildError::InvalidAmplitudeCount);
        }
        let mut frequency = 2.0_f64.powi(self.base_octave);
        let mut amplitude = if self.normalize {
            let oc = self.octave_count as i32;
            self.base_amplitude * (0.5_f64.powi(-(oc - 1)) / (0.5_f64.powi(-oc) - 1.0))
        } else {
            self.base_amplitude
        };

        let mut octaves = Vec::with_capacity(self.octave_count);
        for i in 0..self.octave_count {
            let modifier = if self.amplitude_modifiers.is_empty() {
                1.0
            } else {
                self.amplitude_modifiers[i]
            };
            if modifier != 0.0 {
                octaves.push(OctaveInfo {
                    octave_index: self.base_octave + i as i32,
                    frequency,
                    amplitude: amplitude * modifier,
                });
            }
            frequency *= 2.0;
            amplitude *= 0.5;
        }

        let target_amplitude: f64 = octaves.iter().map(|o| o.amplitude.abs()).sum();

        let mut sq_sum = 0.0_f64;
        for o in &octaves {
            let layer_dev = LAYER_DEVIATION_COEFF * o.amplitude.abs();
            sq_sum += layer_dev * layer_dev;
        }
        let input_deviation = sq_sum.sqrt();
        let normalization_factor = if input_deviation == 0.0 {
            0.0
        } else {
            (target_amplitude * TARGET_DEVIATION_COEFF) / (input_deviation * 2.0_f64.sqrt())
        };
        let range_bound = (target_amplitude * TARGET_DEVIATION_COEFF * 6.0) as f32;
        if !range_bound.is_finite() {
            return Err(NoiseBuildError::NonFiniteRange);
        }
        Ok((octaves, normalization_factor, range_bound))
    }

    pub fn range(&self) -> Result<(f32, f32), NoiseBuildError> {
        let (_, _, bound) = self.build_octaves_and_factor()?;
        Ok((-bound, bound))
    }

    pub fn create(
        &self,
        random: &mut VanillaRandom,
    ) -> Result<NormalNoiseSampler, NoiseBuildError> {
        let (octaves, normalization_factor, range_bound) = self.build_octaves_and_factor()?;
        let first_random = random.fork_positional();
        let second_random = random.fork_positional();
        let mut layers = Vec::with_capacity(octaves.len() * 2);
        for octave in octaves {
            let octave_seed = format!("octave_{}", octave.octave_index);
            let mut r1 = first_random.from_hash_of(&octave_seed);
            let mut r2 = second_random.from_hash_of(&octave_seed);
            let (first_noise, _, _) = perlin_from_random(&mut r1, 256.0)?;
            let (second_noise, _, _) = perlin_from_random(&mut r2, 256.0)?;
            let value_factor = (normalization_factor * octave.amplitude) as f32;
            layers.push(NoiseLayer {
                noise: first_noise,
                frequency: octave.frequency,
                amplitude: value_factor,
            });
            layers.push(NoiseLayer {
                noise: second_noise,
                frequency: octave.frequency * SECOND_INPUT_FACTOR,
                amplitude: value_factor,
            });
        }
        Ok(NormalNoiseSampler {
            terrain_rows: Arc::default(),
            layers,
            range_min: -range_bound,
            range_max: range_bound,
        })
    }

    pub fn create_for_legacy_nether_biome(
        &self,
        random: &mut VanillaRandom,
    ) -> Result<NormalNoiseSampler, NoiseBuildError> {
        let (_, normalization_factor, range_bound) = self.build_octaves_and_factor()?;
        let amps: Vec<f64> = if self.amplitude_modifiers.is_empty() {
            vec![1.0; self.octave_count]
        } else {
            self.amplitude_modifiers.to_vec()
        };
        let first_stack = create_for_legacy_nether_biome_stack(random, self.base_octave, &amps)?;
        let second_stack = create_for_legacy_nether_biome_stack(random, self.base_octave, &amps)?;
        let value_factor = (normalization_factor * self.base_amplitude) as f32;
        let mut layers = Vec::with_capacity(first_stack.len() + second_stack.len());
        for layer in first_stack {
            layers.push(NoiseLayer {
                noise: layer.noise,
                frequency: layer.frequency,
                amplitude: layer.amplitude * value_factor,
            });
        }
        for layer in second_stack {
            layers.push(NoiseLayer {
                noise: layer.noise,
                frequency: layer.frequency * SECOND_INPUT_FACTOR,
                amplitude: layer.amplitude * value_factor,
            });
        }
        Ok(NormalNoiseSampler {
            terrain_rows: Arc::default(),
            layers,
            range_min: -range_bound,
            range_max: range_bound,
        })
    }
}

fn create_for_legacy_nether_biome_stack(
    random: &mut VanillaRandom,
    first_octave: i32,
    amplitudes: &[f64],
) -> Result<Vec<NoiseLayer>, NoiseBuildError> {
    let octaves = amplitudes.len();
    let zero_octave_index = -first_octave;
    if zero_octave_index < (octaves as i32) - 1 {
        return Err(NoiseBuildError::PositiveOctaveDisabled);
    }
    let mut noise_levels: Vec<Option<PerlinNoise>> = vec![None; octaves];
    let (zero_octave, _, _) = perlin_from_random(random, 256.0)?;
    if zero_octave_index >= 0 && (zero_octave_index as usize) < octaves {
        let amp = amplitudes[zero_octave_index as usize];
        if amp != 0.0 {
            noise_levels[zero_octave_index as usize] = Some(zero_octave);
        }
    }
    let mut i = zero_octave_index - 1;
    while i >= 0 {
        let idx = i as usize;
        if idx < octaves && amplitudes[idx] != 0.0 {
            let (p, _, _) = perlin_from_random(random, 256.0)?;
            noise_levels[idx] = Some(p);
        } else {
            random.consume_count(262);
        }
        i -= 1;
    }

    let mut factor = 2.0_f64.powi(-zero_octave_index);
    let mut value_factor = 2.0_f64.powi(octaves as i32 - 1) / (2.0_f64.powi(octaves as i32) - 1.0);
    let mut layers = Vec::new();
    for (idx, noise) in noise_levels.into_iter().enumerate() {
        if let Some(p) = noise {
            layers.push(NoiseLayer {
                noise: p,
                frequency: factor,
                amplitude: (value_factor * amplitudes[idx]) as f32,
            });
        }
        factor *= 2.0;
        value_factor /= 2.0;
    }
    Ok(layers)
}

// ---------------------------------------------------------------------------
// NormalNoiseSampler & BlendedNoiseSampler
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct NoiseLayer {
    pub noise: PerlinNoise,
    pub frequency: f64,
    pub amplitude: f32,
}

#[derive(Debug, Clone)]
pub struct NormalNoiseSampler {
    terrain_rows: Arc<OnceLock<(u64, Vec<TerrainRow>)>>,
    layers: Vec<NoiseLayer>,
    range_min: f32,
    range_max: f32,
}

impl NormalNoiseSampler {
    // Only the first vertical scale for a sampler is retained. Different
    // scales and grids continue to prepare levels at their actual coordinates.
    pub(crate) fn terrain_rows(&self, scale: f64) -> Option<&[TerrainRow]> {
        if self.layers.len() > 32 {
            return None;
        }
        let (key, rows) = self.terrain_rows.get_or_init(|| {
            let rows = self
                .layers
                .iter()
                .map(|layer| {
                    let factor = scale * layer.frequency;
                    std::array::from_fn(|i| {
                        let y = f64::from(-64 + 8 * i as i32) * factor;
                        layer.noise.prepare_y(y).ok()
                    })
                })
                .collect();
            (scale.to_bits(), rows)
        });
        (*key == scale.to_bits()).then_some(rows)
    }

    #[inline]
    pub fn range(&self) -> (f32, f32) {
        (self.range_min, self.range_max)
    }

    #[inline]
    pub fn layers(&self) -> &[NoiseLayer] {
        &self.layers
    }

    pub fn sample(&self, x: f64, y: f64, z: f64) -> f32 {
        let mut value = 0.0_f32;
        for layer in &self.layers {
            let f = layer.frequency;
            let sample = layer.noise.sample([x * f, y * f, z * f]).unwrap_or(0.0);
            value += layer.amplitude * sample;
        }
        value
    }

    pub fn sample_xz(&self, x: f64, z: f64) -> f32 {
        let mut value = 0.0_f32;
        for layer in &self.layers {
            let f = layer.frequency;
            let sample = layer.noise.sample_xz(x * f, z * f).unwrap_or(0.0);
            value += layer.amplitude * sample;
        }
        value
    }

    /// Accumulates into a Y-fast buffer (`index = y + (x + z * size_x) * size_y`)
    /// matching `NoiseStack::addToVolume` and `PerlinNoise::addToVolume`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_to_volume(
        &self,
        buffer: &mut [f32],
        size_x: usize,
        size_y: usize,
        size_z: usize,
        min_x: i32,
        min_y: i32,
        min_z: i32,
        step_x: i32,
        step_y: i32,
        step_z: i32,
        amplitude_scale: f32,
    ) {
        for layer in &self.layers {
            let xz_scale = step_x as f64 * 0.0 + layer.frequency;
            let y_scale = layer.frequency;
            let layer_amp = amplitude_scale * layer.amplitude;
            let mut idx = 0_usize;
            for iz in 0..size_z {
                let bz = f64::from(min_z + (iz as i32) * step_z) * xz_scale;
                for ix in 0..size_x {
                    let bx = f64::from(min_x + (ix as i32) * step_x) * xz_scale;
                    for iy in 0..size_y {
                        let by = f64::from(min_y + (iy as i32) * step_y) * y_scale;
                        let s = layer
                            .noise
                            .sample_unsmeared_volume_point([bx, by, bz])
                            .unwrap_or(0.0);
                        if let Some(slot) = buffer.get_mut(idx) {
                            *slot += layer_amp * s;
                        }
                        idx += 1;
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SmearedNoiseLayer {
    pub noise: PerlinNoise,
    pub frequency: f64,
    pub fudge_y_scale: f64,
    pub amplitude: f32,
}

type TerrainRow = [Option<PreparedPerlinY>; 49];

impl SmearedNoiseLayer {
    fn prepare_row(&self, row: &mut [Option<PreparedPerlinY>], y: i32, dy: i32, scale: f64) {
        for (i, level) in row.iter_mut().enumerate() {
            let by = f64::from(y + i as i32 * dy);
            let ny = by * scale * self.frequency;
            *level = self.noise.prepare_smeared_y(ny, self.fudge_y_scale).ok();
        }
    }
}

#[derive(Debug, Clone)]
pub struct BlendedNoiseSampler {
    terrain_rows: Arc<OnceLock<Vec<TerrainRow>>>,
    min_limit: Vec<SmearedNoiseLayer>,
    max_limit: Vec<SmearedNoiseLayer>,
    main: Vec<SmearedNoiseLayer>,
    xz_multiplier: f64,
    y_multiplier: f64,
    xz_main_multiplier: f64,
    y_main_multiplier: f64,
    range_min: f32,
    range_max: f32,
}

impl BlendedNoiseSampler {
    const BASE_SCALE: f64 = 684.412;
    const LIMIT_FACTOR: f64 = 0.999_984_741_210_937_5;
    const MAIN_FACTOR: f64 = 12.75;

    pub fn new(
        random: &mut VanillaRandom,
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    ) -> Result<Self, NoiseBuildError> {
        let xz_multiplier = Self::BASE_SCALE * xz_scale;
        let y_multiplier = Self::BASE_SCALE * y_scale;
        let limit_smear_y = y_multiplier * smear_scale_multiplier;
        let main_smear_y = limit_smear_y / y_factor;

        let min_limit = Self::create_fbm(random, -15, limit_smear_y, Self::LIMIT_FACTOR)?;
        let max_limit = Self::create_fbm(random, -15, limit_smear_y, Self::LIMIT_FACTOR)?;
        let main = Self::create_fbm(random, -7, main_smear_y, Self::MAIN_FACTOR)?;

        let range_bound = Self::compute_fbm_range(-15, limit_smear_y, Self::LIMIT_FACTOR);
        Ok(Self {
            terrain_rows: Arc::default(),
            min_limit,
            max_limit,
            main,
            xz_multiplier,
            y_multiplier,
            xz_main_multiplier: xz_multiplier / xz_factor,
            y_main_multiplier: y_multiplier / y_factor,
            range_min: -range_bound,
            range_max: range_bound,
        })
    }

    fn create_fbm(
        random: &mut VanillaRandom,
        first_octave: i32,
        smear_scale_y: f64,
        mut value_factor: f64,
    ) -> Result<Vec<SmearedNoiseLayer>, NoiseBuildError> {
        let octaves = (-first_octave + 1) as usize;
        let mut factor = 1.0_f64;
        value_factor /= 2.0_f64.powi(octaves as i32) - 1.0;
        let mut layers = Vec::with_capacity(octaves);
        for _ in 0..octaves {
            let (noise, _, _) = perlin_from_random(random, 256.0)?;
            layers.push(SmearedNoiseLayer {
                noise,
                frequency: factor,
                fudge_y_scale: smear_scale_y * factor,
                amplitude: value_factor as f32,
            });
            factor /= 2.0;
            value_factor *= 2.0;
        }
        Ok(layers)
    }

    fn compute_fbm_range(first_octave: i32, smear_scale_y: f64, mut value_factor: f64) -> f32 {
        let octaves = (-first_octave + 1) as usize;
        let mut factor = 1.0_f64;
        value_factor /= 2.0_f64.powi(octaves as i32) - 1.0;
        let mut bound = 0.0_f32;
        for _ in 0..octaves {
            let layer_bound = ((smear_scale_y * factor).abs() + 2.0) as f32;
            bound += layer_bound * (value_factor as f32);
            factor /= 2.0;
            value_factor *= 2.0;
        }
        bound
    }

    #[inline]
    pub fn range(&self) -> (f32, f32) {
        (self.range_min, self.range_max)
    }

    fn sample_stack(layers: &[SmearedNoiseLayer], x: f64, y: f64, z: f64, volume_dot: bool) -> f32 {
        let mut value = 0.0_f32;
        for layer in layers {
            let f = layer.frequency;
            let pt = [x * f, y * f, z * f];
            let s = if volume_dot {
                layer
                    .noise
                    .sample_smeared_volume(pt, layer.fudge_y_scale)
                    .unwrap_or(0.0)
            } else {
                layer
                    .noise
                    .sample_smeared(pt, layer.fudge_y_scale)
                    .unwrap_or(0.0)
            };
            value += layer.amplitude * s;
        }
        value
    }

    pub fn sample(&self, block_x: i32, block_y: i32, block_z: i32) -> f32 {
        let bx = f64::from(block_x);
        let by = f64::from(block_y);
        let bz = f64::from(block_z);
        let main_val = Self::sample_stack(
            &self.main,
            bx * self.xz_main_multiplier,
            by * self.y_main_multiplier,
            bz * self.xz_main_multiplier,
            false,
        );
        let choice = (main_val + 0.5).clamp(0.0, 1.0);
        if choice == 0.0 {
            Self::sample_stack(
                &self.min_limit,
                bx * self.xz_multiplier,
                by * self.y_multiplier,
                bz * self.xz_multiplier,
                false,
            )
        } else if choice == 1.0 {
            Self::sample_stack(
                &self.max_limit,
                bx * self.xz_multiplier,
                by * self.y_multiplier,
                bz * self.xz_multiplier,
                false,
            )
        } else {
            let first = Self::sample_stack(
                &self.min_limit,
                bx * self.xz_multiplier,
                by * self.y_multiplier,
                bz * self.xz_multiplier,
                false,
            );
            let second = Self::sample_stack(
                &self.max_limit,
                bx * self.xz_multiplier,
                by * self.y_multiplier,
                bz * self.xz_multiplier,
                false,
            );
            first + choice * (second - first)
        }
    }

    // The coarse terrain grid is at most 5 x 49 x 5. Process one
    // octave at a time so a single row of prepared heights serves all
    // columns. Keep each sample's octave order and exact mix arithmetic.
    fn terrain_grid(&self, out: &mut [f32], size: [usize; 3], origin: [i32; 3], step: [i32; 3]) {
        let [sx, sy, sz] = size;
        let [x, y, z] = origin;
        let [dx, dy, dz] = step;
        let mut choices = [0.0_f32; 5 * 49 * 5];
        let mut high = [0.0_f32; 5 * 49 * 5];
        // The 8 main and 32 limit octaves share their Y coordinates
        // across Overworld chunks. Cache only that exact lattice, at
        // most 40 * 49 samples, in the same order as the three passes.
        let mut rows = (y == -64 && dy == 8).then(|| {
            self.terrain_rows
                .get_or_init(|| {
                    let mut prepared = Vec::with_capacity(40);
                    for (layers, vertical) in [
                        (&self.main, self.y_main_multiplier),
                        (&self.min_limit, self.y_multiplier),
                        (&self.max_limit, self.y_multiplier),
                    ] {
                        for layer in layers {
                            let mut row = [None; 49];
                            layer.prepare_row(&mut row, y, dy, vertical);
                            prepared.push(row);
                        }
                    }
                    prepared
                })
                .iter()
        });
        let mut accumulate = |layers: &[SmearedNoiseLayer],
                              scale: f64,
                              vertical: f64,
                              dst: &mut [f32],
                              skip: Option<(&[f32], f32)>| {
            for layer in layers {
                let mut local;
                let levels = if let Some(row) = rows.as_mut().and_then(Iterator::next) {
                    row
                } else {
                    local = [None; 49];
                    layer.prepare_row(&mut local[..sy], y, dy, vertical);
                    &local
                };
                layer.noise.add_terrain_grid(
                    [sx, sz],
                    |ix, iz| {
                        [
                            f64::from(x + ix as i32 * dx) * scale * layer.frequency,
                            f64::from(z + iz as i32 * dz) * scale * layer.frequency,
                        ]
                    },
                    &levels[..sy],
                    layer.amplitude,
                    (f64::from(dy) * vertical * layer.frequency).abs() < 0.5,
                    dst,
                    skip,
                );
            }
        };
        let choices = &mut choices[..out.len()];
        accumulate(
            &self.main,
            self.xz_main_multiplier,
            self.y_main_multiplier,
            choices,
            None,
        );
        for mix in choices.iter_mut() {
            *mix = (*mix + 0.5).clamp(0.0, 1.0);
        }
        out.fill(0.0);
        accumulate(
            &self.min_limit,
            self.xz_multiplier,
            self.y_multiplier,
            out,
            Some((choices, 1.0)),
        );
        accumulate(
            &self.max_limit,
            self.xz_multiplier,
            self.y_multiplier,
            &mut high,
            Some((choices, 0.0)),
        );
        for ((slot, &mix), &upper) in out.iter_mut().zip(choices.iter()).zip(&high) {
            if mix == 1.0 {
                *slot = upper;
            } else if mix != 0.0 {
                *slot += mix * (upper - *slot);
            }
        }
    }

    /// Evaluates on a volume using `sample_smeared_volume` matching `SmearedPerlinNoise::addToVolume`.
    #[allow(clippy::too_many_arguments)]
    pub fn sample_volume_into(
        &self,
        out: &mut [f32],
        size_x: usize,
        size_y: usize,
        size_z: usize,
        min_x: i32,
        min_y: i32,
        min_z: i32,
        step_x: i32,
        step_y: i32,
        step_z: i32,
    ) {
        if (1..=5).contains(&size_x)
            && (1..=5).contains(&size_z)
            && (2..=49).contains(&size_y)
            && size_x * size_z > 1
            && out.len() == size_x * size_z * size_y
        {
            self.terrain_grid(
                out,
                [size_x, size_y, size_z],
                [min_x, min_y, min_z],
                [step_x, step_y, step_z],
            );
            return;
        }
        let mut idx = 0_usize;
        for iz in 0..size_z {
            let bz = f64::from(min_z + (iz as i32) * step_z);
            for ix in 0..size_x {
                let bx = f64::from(min_x + (ix as i32) * step_x);
                // These stacks have 8, 16 and 16 octaves. Keep the X/Z
                // permutations on the stack for the whole Y column.
                let prepare = |layers: &[SmearedNoiseLayer], scale: f64| {
                    let mut column = [None; 16];
                    for (dest, layer) in column.iter_mut().zip(layers) {
                        let x = bx * scale * layer.frequency;
                        let z = bz * scale * layer.frequency;
                        *dest = layer.noise.prepare_xz(x, z).ok();
                    }
                    column
                };
                let main = prepare(&self.main, self.xz_main_multiplier);
                let lo = prepare(&self.min_limit, self.xz_multiplier);
                let hi = prepare(&self.max_limit, self.xz_multiplier);
                for iy in 0..size_y {
                    let by = f64::from(min_y + (iy as i32) * step_y);
                    let sample = |layers: &[SmearedNoiseLayer],
                                  column: &[Option<crate::perlin_noise::PreparedPerlinXz>],
                                  scale: f64| {
                        let mut sum = 0.0;
                        for (layer, xz) in layers.iter().zip(column) {
                            if let Some(xz) = xz {
                                let y = by * scale * layer.frequency;
                                let value = layer
                                    .noise
                                    .smeared_column_point(xz, y, layer.fudge_y_scale, true)
                                    .unwrap_or(0.0);
                                sum += layer.amplitude * value;
                            }
                        }
                        sum
                    };
                    let v = sample(&self.main, &main, self.y_main_multiplier);
                    let choice = (v + 0.5).clamp(0.0, 1.0);
                    let val = if choice == 1.0 {
                        sample(&self.max_limit, &hi, self.y_multiplier)
                    } else {
                        let first = sample(&self.min_limit, &lo, self.y_multiplier);
                        if choice == 0.0 {
                            first
                        } else {
                            let second = sample(&self.max_limit, &hi, self.y_multiplier);
                            first + choice * (second - first)
                        }
                    };
                    if let Some(slot) = out.get_mut(idx) {
                        *slot = val;
                    }
                    idx += 1;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// VanillaRandomState (`RandomState.java` at `70d65961`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct VanillaRandomState {
    seed: i64,
    use_legacy_random: bool,
    random: VanillaPositionalFactory,
    noise_instances: [Option<NormalNoiseSampler>; NOISE_KEY_COUNT],
    legacy_nether_temperature: Option<NormalNoiseSampler>,
    legacy_nether_vegetation: Option<NormalNoiseSampler>,
    positional_randoms: BTreeMap<String, VanillaPositionalFactory>,
}

impl VanillaRandomState {
    pub fn new(seed: i64, use_legacy_random: bool) -> Self {
        let mut root = VanillaRandom::from_seed(seed, use_legacy_random);
        let random = root.fork_positional();
        Self {
            seed,
            use_legacy_random,
            random,
            noise_instances: std::array::from_fn(|_| None),
            legacy_nether_temperature: None,
            legacy_nether_vegetation: None,
            positional_randoms: BTreeMap::new(),
        }
    }

    #[inline]
    pub const fn seed(&self) -> i64 {
        self.seed
    }

    #[inline]
    pub const fn use_legacy_random(&self) -> bool {
        self.use_legacy_random
    }

    #[inline]
    pub const fn positional_random(&self) -> VanillaPositionalFactory {
        self.random
    }

    /// `RandomState.getOrCreateNoise(key)`: uses `random.fromHashOf(key)` regardless of
    /// legacy nether biome exceptions.
    pub fn get_or_create_noise(
        &mut self,
        key: NoiseKey,
    ) -> Result<&NormalNoiseSampler, NoiseBuildError> {
        let idx = key.as_index();
        if self.noise_instances[idx].is_none() {
            let def = key.definition();
            let mut rng = self.random.from_hash_of(def.name);
            let sampler = def.create(&mut rng)?;
            self.noise_instances[idx] = Some(sampler);
        }
        self.noise_instances[idx]
            .as_ref()
            .ok_or(NoiseBuildError::PerlinConstruction)
    }

    /// `RandomState.CompileContext.createNoiseSampler(key)`: handles legacy Nether
    /// temperature (`seed + 0`) and vegetation (`seed + 1`) exceptions.
    pub fn create_noise_sampler(
        &mut self,
        key: NoiseKey,
    ) -> Result<&NormalNoiseSampler, NoiseBuildError> {
        match key {
            NoiseKey::NetherTemperature => {
                if self.legacy_nether_temperature.is_none() {
                    let mut rng = VanillaRandom::Legacy(LegacyRandomSource::new(self.seed));
                    let sampler = key.definition().create_for_legacy_nether_biome(&mut rng)?;
                    self.legacy_nether_temperature = Some(sampler);
                }
                self.legacy_nether_temperature
                    .as_ref()
                    .ok_or(NoiseBuildError::PerlinConstruction)
            }
            NoiseKey::NetherVegetation => {
                if self.legacy_nether_vegetation.is_none() {
                    let mut rng =
                        VanillaRandom::Legacy(LegacyRandomSource::new(self.seed.wrapping_add(1)));
                    let sampler = key.definition().create_for_legacy_nether_biome(&mut rng)?;
                    self.legacy_nether_vegetation = Some(sampler);
                }
                self.legacy_nether_vegetation
                    .as_ref()
                    .ok_or(NoiseBuildError::PerlinConstruction)
            }
            _ => self.get_or_create_noise(key),
        }
    }

    /// `RandomState.CompileContext.createRandom(seed)`:
    /// `useLegacyRandom && seed == "minecraft:terrain" ? new LegacyRandomSource(seed) : random.fromHashOf(seed)`
    pub fn create_random(&self, id: &str) -> VanillaRandom {
        if self.use_legacy_random && id == "minecraft:terrain" {
            VanillaRandom::Legacy(LegacyRandomSource::new(self.seed))
        } else {
            self.random.from_hash_of(id)
        }
    }

    /// `RandomState.CompileContext.createEndIslandRandom()`: `new LegacyRandomSource(seed)`.
    pub fn create_end_island_random(&self) -> VanillaRandom {
        VanillaRandom::Legacy(LegacyRandomSource::new(self.seed))
    }

    pub fn get_or_create_random_factory(&mut self, name: &str) -> VanillaPositionalFactory {
        if let Some(&factory) = self.positional_randoms.get(name) {
            return factory;
        }
        let mut rng = self.random.from_hash_of(name);
        let factory = rng.fork_positional();
        self.positional_randoms.insert(name.to_owned(), factory);
        factory
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_64_noise_defs_are_sorted_and_valid() -> Result<(), NoiseBuildError> {
        assert_eq!(VANILLA_NOISE_DEFS.len(), 64);
        for (idx, def) in VANILLA_NOISE_DEFS.iter().enumerate() {
            assert_eq!(def.key.as_index(), idx);
            assert_eq!(NoiseKey::from_name(def.name), Some(def.key));
            if let Some(stripped) = def.name.strip_prefix("minecraft:") {
                assert_eq!(NoiseKey::from_name(stripped), Some(def.key));
            }
            if idx > 0 {
                assert!(VANILLA_NOISE_DEFS[idx - 1].name < def.name);
            }
            let (min_r, max_r) = def.range()?;
            assert!(min_r <= max_r && min_r.is_finite() && max_r.is_finite());
        }
        Ok(())
    }

    #[test]
    fn legacy_random_matches_java_lcg_and_sign_extended_next_long() -> Result<(), NoiseBuildError> {
        let mut rng = LegacyRandomSource::new(0);
        // Java new Random(0).nextInt():
        // seed0 = 0x5DEECE66D
        // seed1 = (0x5DEECE66D * 0x5DEECE66D + 11) & ((1<<48)-1)
        let first = rng.next_int();
        let second = rng.next_int();
        assert_eq!(first, -1155484576);
        assert_eq!(second, -723955400);
        let mut rng2 = LegacyRandomSource::new(0);
        // nextLong uses (i64::from(upper) << 32).wrapping_add(i64::from(lower))
        assert_eq!(rng2.next_long(), -4962768465676381896_i64);
        let mut rng3 = LegacyRandomSource::new(12345);
        for _ in 0..16 {
            let v = rng3.next_int_bound(10)?;
            assert!((0..10).contains(&v));
            let p2 = rng3.next_int_bound(16)?;
            assert!((0..16).contains(&p2));
        }
        Ok(())
    }

    #[test]
    fn md5_handles_short_and_multi_block_inputs() {
        let words = md5_seed_words("octave_-16");
        assert_ne!(words, [0, 0]);
        let long_str = "minecraft:overworld/preliminary_surface_level_extended_beyond_55_bytes";
        assert!(long_str.len() > 55);
        let digest = md5_digest(long_str.as_bytes());
        assert_ne!(digest, [0_u8; 16]);
    }

    #[test]
    fn normal_rows_use_the_exact_vertical_scale() -> Result<(), NoiseBuildError> {
        let mut random = VanillaRandomState::new(-371, false);
        let noise = random.create_noise_sampler(NoiseKey::CaveCheese)?;
        let scale = 0.666666687;
        let rows = noise.terrain_rows(scale);
        assert!(rows.is_some());
        let rows = rows.unwrap_or_default();
        assert_eq!(rows.len(), noise.layers().len());
        assert!(noise.terrain_rows(scale + f64::EPSILON).is_none());
        for (row, layer) in rows.iter().zip(noise.layers()) {
            let xz = layer
                .noise
                .prepare_xz(-0.812, 975.0)
                .map_err(|_| NoiseBuildError::PerlinConstruction)?;
            for (i, &level) in row.iter().enumerate() {
                let factor = scale * layer.frequency;
                let y = f64::from(-64 + 8 * i as i32) * factor;
                let point = layer.noise.volume_point_with_xz(&xz, y).ok();
                let cached = level.map(|y| layer.noise.volume_prepared(&xz, y));
                assert_eq!(point.map(f32::to_bits), cached.map(f32::to_bits));
            }
        }
        Ok(())
    }

    #[test]
    fn random_state_instantiates_overworld_and_nether_noises() -> Result<(), NoiseBuildError> {
        let mut overworld = VanillaRandomState::new(42, false);
        let temp_val = overworld
            .create_noise_sampler(NoiseKey::Temperature)?
            .sample(12.0, 0.0, -34.0);
        assert!(temp_val.is_finite());

        let mut nether = VanillaRandomState::new(42, true);
        let nt = nether
            .create_noise_sampler(NoiseKey::NetherTemperature)?
            .sample(1.0, 0.0, 2.0);
        let nv = nether
            .create_noise_sampler(NoiseKey::NetherVegetation)?
            .sample(1.0, 0.0, 2.0);
        assert!(nt.is_finite() && nv.is_finite() && (nt - nv).abs() > 1e-6);

        let mut terrain_rng = overworld.create_random("minecraft:terrain");
        let blended = BlendedNoiseSampler::new(&mut terrain_rng, 0.25, 0.125, 80.0, 160.0, 8.0)?;
        for (y, dy) in [(-64, 8), (-48, 8), (-64, 4), (0, 1), (-64, 8)] {
            let mut grid = [0.0; 3 * 17 * 3];
            blended.sample_volume_into(&mut grid, 3, 17, 3, -12, y, 8, 4, dy, 4);
            let mut column = [0.0; 17];
            blended.sample_volume_into(&mut column, 1, 17, 1, -8, y, 12, 4, dy, 4);
            for (i, v) in column.into_iter().enumerate() {
                assert_eq!(v.to_bits(), grid[4 * 17 + i].to_bits());
            }
        }
        let bv = blended.sample(4, 64, -8);
        assert!(bv.is_finite());
        for (x, z) in [(0, 0), (-17, 57), (28_999_996, -29_000_000)] {
            let mut out = [0.0; 49];
            blended.sample_volume_into(&mut out, 1, 49, 1, x, -64, z, 4, 8, 4);
            for height in [2, 17, 49] {
                let mut grid = vec![0.0; 5 * height * 5];
                blended.sample_volume_into(&mut grid, 5, height, 5, x - 8, -64, z - 8, 4, 8, 4);
                for (i, &expected) in out[..height].iter().enumerate() {
                    assert_eq!(grid[12 * height + i].to_bits(), expected.to_bits());
                }
            }
            for (i, actual) in out.iter().enumerate() {
                let y = (i as i32 * 8) - 64;
                let point = |layers: &[SmearedNoiseLayer], sx: f64, sy: f64| {
                    BlendedNoiseSampler::sample_stack(
                        layers,
                        f64::from(x) * sx,
                        f64::from(y) * sy,
                        f64::from(z) * sx,
                        true,
                    )
                };
                let mix = point(
                    &blended.main,
                    blended.xz_main_multiplier,
                    blended.y_main_multiplier,
                );
                let a = point(
                    &blended.min_limit,
                    blended.xz_multiplier,
                    blended.y_multiplier,
                );
                let b = point(
                    &blended.max_limit,
                    blended.xz_multiplier,
                    blended.y_multiplier,
                );
                let choice = (mix + 0.5).clamp(0.0, 1.0);
                let expected = if choice == 1.0 {
                    b
                } else {
                    a + choice * (b - a)
                };
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
        }
        Ok(())
    }
}
