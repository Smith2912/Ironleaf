//! MC 26.3 (`70d65961` / `2b0e90a6`) full 67-biome registry metadata (`BiomeId(0..=66)`),
//! 7D `Climate` parameter space & `RTree` (`CHILDREN_PER_NODE = 19`),
//! `OverworldBiomeBuilder`, Nether multi-noise, and End ring biome source.

use std::cell::RefCell;

use ironleaf_model::{BIOME_COUNT, BiomeId};

use crate::vanilla_density::SamplerContext;
use crate::vanilla_router::{VanillaNoiseRouter, quart_to_block};

// ---------------------------------------------------------------------------
// Canonical BiomeId(0..=66) Constants & Metadata (`2b0e90a6` & `configuration_exchange.rs`)
// ---------------------------------------------------------------------------

pub const BIOME_PLAINS: BiomeId = BiomeId(0);
pub const BIOME_SUNFLOWER_PLAINS: BiomeId = BiomeId(1);
pub const BIOME_SNOWY_PLAINS: BiomeId = BiomeId(2);
pub const BIOME_ICE_SPIKES: BiomeId = BiomeId(3);
pub const BIOME_DESERT: BiomeId = BiomeId(4);
pub const BIOME_SWAMP: BiomeId = BiomeId(5);
pub const BIOME_MANGROVE_SWAMP: BiomeId = BiomeId(6);
pub const BIOME_FOREST: BiomeId = BiomeId(7);
pub const BIOME_FLOWER_FOREST: BiomeId = BiomeId(8);
pub const BIOME_BIRCH_FOREST: BiomeId = BiomeId(9);
pub const BIOME_DAPPLED_FOREST: BiomeId = BiomeId(10);
pub const BIOME_DARK_FOREST: BiomeId = BiomeId(11);
pub const BIOME_PALE_GARDEN: BiomeId = BiomeId(12);
pub const BIOME_OLD_GROWTH_BIRCH_FOREST: BiomeId = BiomeId(13);
pub const BIOME_OLD_GROWTH_PINE_TAIGA: BiomeId = BiomeId(14);
pub const BIOME_OLD_GROWTH_SPRUCE_TAIGA: BiomeId = BiomeId(15);
pub const BIOME_TAIGA: BiomeId = BiomeId(16);
pub const BIOME_SNOWY_TAIGA: BiomeId = BiomeId(17);
pub const BIOME_SAVANNA: BiomeId = BiomeId(18);
pub const BIOME_SAVANNA_PLATEAU: BiomeId = BiomeId(19);
pub const BIOME_WINDSWEPT_HILLS: BiomeId = BiomeId(20);
pub const BIOME_WINDSWEPT_GRAVELLY_HILLS: BiomeId = BiomeId(21);
pub const BIOME_WINDSWEPT_FOREST: BiomeId = BiomeId(22);
pub const BIOME_WINDSWEPT_SAVANNA: BiomeId = BiomeId(23);
pub const BIOME_JUNGLE: BiomeId = BiomeId(24);
pub const BIOME_SPARSE_JUNGLE: BiomeId = BiomeId(25);
pub const BIOME_BAMBOO_JUNGLE: BiomeId = BiomeId(26);
pub const BIOME_BADLANDS: BiomeId = BiomeId(27);
pub const BIOME_ERODED_BADLANDS: BiomeId = BiomeId(28);
pub const BIOME_WOODED_BADLANDS: BiomeId = BiomeId(29);
pub const BIOME_MEADOW: BiomeId = BiomeId(30);
pub const BIOME_CHERRY_GROVE: BiomeId = BiomeId(31);
pub const BIOME_GROVE: BiomeId = BiomeId(32);
pub const BIOME_SNOWY_SLOPES: BiomeId = BiomeId(33);
pub const BIOME_FROZEN_PEAKS: BiomeId = BiomeId(34);
pub const BIOME_JAGGED_PEAKS: BiomeId = BiomeId(35);
pub const BIOME_STONY_PEAKS: BiomeId = BiomeId(36);
pub const BIOME_RIVER: BiomeId = BiomeId(37);
pub const BIOME_FROZEN_RIVER: BiomeId = BiomeId(38);
pub const BIOME_BEACH: BiomeId = BiomeId(39);
pub const BIOME_SNOWY_BEACH: BiomeId = BiomeId(40);
pub const BIOME_STONY_SHORE: BiomeId = BiomeId(41);
pub const BIOME_WARM_OCEAN: BiomeId = BiomeId(42);
pub const BIOME_LUKEWARM_OCEAN: BiomeId = BiomeId(43);
pub const BIOME_DEEP_LUKEWARM_OCEAN: BiomeId = BiomeId(44);
pub const BIOME_OCEAN: BiomeId = BiomeId(45);
pub const BIOME_DEEP_OCEAN: BiomeId = BiomeId(46);
pub const BIOME_COLD_OCEAN: BiomeId = BiomeId(47);
pub const BIOME_DEEP_COLD_OCEAN: BiomeId = BiomeId(48);
pub const BIOME_FROZEN_OCEAN: BiomeId = BiomeId(49);
pub const BIOME_DEEP_FROZEN_OCEAN: BiomeId = BiomeId(50);
pub const BIOME_MUSHROOM_FIELDS: BiomeId = BiomeId(51);
pub const BIOME_DRIPSTONE_CAVES: BiomeId = BiomeId(52);
pub const BIOME_LUSH_CAVES: BiomeId = BiomeId(53);
pub const BIOME_DEEP_DARK: BiomeId = BiomeId(54);
pub const BIOME_SULFUR_CAVES: BiomeId = BiomeId(55);
pub const BIOME_NETHER_WASTES: BiomeId = BiomeId(56);
pub const BIOME_SOUL_SAND_VALLEY: BiomeId = BiomeId(57);
pub const BIOME_CRIMSON_FOREST: BiomeId = BiomeId(58);
pub const BIOME_WARPED_FOREST: BiomeId = BiomeId(59);
pub const BIOME_BASALT_DELTAS: BiomeId = BiomeId(60);
pub const BIOME_THE_END: BiomeId = BiomeId(61);
pub const BIOME_SMALL_END_ISLANDS: BiomeId = BiomeId(62);
pub const BIOME_END_MIDLANDS: BiomeId = BiomeId(63);
pub const BIOME_END_HIGHLANDS: BiomeId = BiomeId(64);
pub const BIOME_END_BARRENS: BiomeId = BiomeId(65);
pub const BIOME_THE_VOID: BiomeId = BiomeId(66);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TemperatureModifier {
    None,
    Frozen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BiomeDimension {
    Overworld,
    Nether,
    End,
    Void,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VanillaBiomeMeta {
    pub id: BiomeId,
    pub name: &'static str,
    pub has_precipitation: bool,
    pub temperature: f32,
    pub temperature_modifier: TemperatureModifier,
    pub downfall: f32,
    pub dimension: BiomeDimension,
}

const fn biome_meta_entry(
    id: u16,
    name: &'static str,
    has_precipitation: bool,
    temperature: f32,
    temperature_modifier: TemperatureModifier,
    downfall: f32,
    dimension: BiomeDimension,
) -> VanillaBiomeMeta {
    VanillaBiomeMeta {
        id: BiomeId(id),
        name,
        has_precipitation,
        temperature,
        temperature_modifier,
        downfall,
        dimension,
    }
}

pub static VANILLA_BIOMES: [VanillaBiomeMeta; BIOME_COUNT] = [
    biome_meta_entry(
        0,
        "minecraft:plains",
        true,
        0.8,
        TemperatureModifier::None,
        0.4,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        1,
        "minecraft:sunflower_plains",
        true,
        0.8,
        TemperatureModifier::None,
        0.4,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        2,
        "minecraft:snowy_plains",
        true,
        0.0,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        3,
        "minecraft:ice_spikes",
        true,
        0.0,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        4,
        "minecraft:desert",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        5,
        "minecraft:swamp",
        true,
        0.8,
        TemperatureModifier::None,
        0.9,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        6,
        "minecraft:mangrove_swamp",
        true,
        0.8,
        TemperatureModifier::None,
        0.9,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        7,
        "minecraft:forest",
        true,
        0.7,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        8,
        "minecraft:flower_forest",
        true,
        0.7,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        9,
        "minecraft:birch_forest",
        true,
        0.6,
        TemperatureModifier::None,
        0.6,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        10,
        "minecraft:dappled_forest",
        true,
        0.6,
        TemperatureModifier::None,
        0.6,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        11,
        "minecraft:dark_forest",
        true,
        0.7,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        12,
        "minecraft:pale_garden",
        true,
        0.7,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        13,
        "minecraft:old_growth_birch_forest",
        true,
        0.6,
        TemperatureModifier::None,
        0.6,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        14,
        "minecraft:old_growth_pine_taiga",
        true,
        0.3,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        15,
        "minecraft:old_growth_spruce_taiga",
        true,
        0.25,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        16,
        "minecraft:taiga",
        true,
        0.25,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        17,
        "minecraft:snowy_taiga",
        true,
        -0.5,
        TemperatureModifier::None,
        0.4,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        18,
        "minecraft:savanna",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        19,
        "minecraft:savanna_plateau",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        20,
        "minecraft:windswept_hills",
        true,
        0.2,
        TemperatureModifier::None,
        0.3,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        21,
        "minecraft:windswept_gravelly_hills",
        true,
        0.2,
        TemperatureModifier::None,
        0.3,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        22,
        "minecraft:windswept_forest",
        true,
        0.2,
        TemperatureModifier::None,
        0.3,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        23,
        "minecraft:windswept_savanna",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        24,
        "minecraft:jungle",
        true,
        0.95,
        TemperatureModifier::None,
        0.9,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        25,
        "minecraft:sparse_jungle",
        true,
        0.95,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        26,
        "minecraft:bamboo_jungle",
        true,
        0.95,
        TemperatureModifier::None,
        0.9,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        27,
        "minecraft:badlands",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        28,
        "minecraft:eroded_badlands",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        29,
        "minecraft:wooded_badlands",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        30,
        "minecraft:meadow",
        true,
        0.5,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        31,
        "minecraft:cherry_grove",
        true,
        0.5,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        32,
        "minecraft:grove",
        true,
        -0.2,
        TemperatureModifier::None,
        0.8,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        33,
        "minecraft:snowy_slopes",
        true,
        -0.3,
        TemperatureModifier::None,
        0.9,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        34,
        "minecraft:frozen_peaks",
        true,
        -0.7,
        TemperatureModifier::None,
        0.9,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        35,
        "minecraft:jagged_peaks",
        true,
        -0.7,
        TemperatureModifier::None,
        0.9,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        36,
        "minecraft:stony_peaks",
        true,
        1.0,
        TemperatureModifier::None,
        0.3,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        37,
        "minecraft:river",
        true,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        38,
        "minecraft:frozen_river",
        true,
        0.0,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        39,
        "minecraft:beach",
        true,
        0.8,
        TemperatureModifier::None,
        0.4,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        40,
        "minecraft:snowy_beach",
        true,
        0.05,
        TemperatureModifier::None,
        0.3,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        41,
        "minecraft:stony_shore",
        true,
        0.2,
        TemperatureModifier::None,
        0.3,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        42,
        "minecraft:warm_ocean",
        true,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        43,
        "minecraft:lukewarm_ocean",
        true,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        44,
        "minecraft:deep_lukewarm_ocean",
        true,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        45,
        "minecraft:ocean",
        true,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        46,
        "minecraft:deep_ocean",
        true,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        47,
        "minecraft:cold_ocean",
        true,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        48,
        "minecraft:deep_cold_ocean",
        true,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        49,
        "minecraft:frozen_ocean",
        true,
        0.0,
        TemperatureModifier::Frozen,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        50,
        "minecraft:deep_frozen_ocean",
        true,
        0.5,
        TemperatureModifier::Frozen,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        51,
        "minecraft:mushroom_fields",
        true,
        0.9,
        TemperatureModifier::None,
        1.0,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        52,
        "minecraft:dripstone_caves",
        true,
        0.8,
        TemperatureModifier::None,
        0.4,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        53,
        "minecraft:lush_caves",
        true,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        54,
        "minecraft:deep_dark",
        true,
        0.8,
        TemperatureModifier::None,
        0.4,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        55,
        "minecraft:sulfur_caves",
        true,
        0.8,
        TemperatureModifier::None,
        0.4,
        BiomeDimension::Overworld,
    ),
    biome_meta_entry(
        56,
        "minecraft:nether_wastes",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Nether,
    ),
    biome_meta_entry(
        57,
        "minecraft:soul_sand_valley",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Nether,
    ),
    biome_meta_entry(
        58,
        "minecraft:crimson_forest",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Nether,
    ),
    biome_meta_entry(
        59,
        "minecraft:warped_forest",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Nether,
    ),
    biome_meta_entry(
        60,
        "minecraft:basalt_deltas",
        false,
        2.0,
        TemperatureModifier::None,
        0.0,
        BiomeDimension::Nether,
    ),
    biome_meta_entry(
        61,
        "minecraft:the_end",
        false,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::End,
    ),
    biome_meta_entry(
        62,
        "minecraft:small_end_islands",
        false,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::End,
    ),
    biome_meta_entry(
        63,
        "minecraft:end_midlands",
        false,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::End,
    ),
    biome_meta_entry(
        64,
        "minecraft:end_highlands",
        false,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::End,
    ),
    biome_meta_entry(
        65,
        "minecraft:end_barrens",
        false,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::End,
    ),
    biome_meta_entry(
        66,
        "minecraft:the_void",
        false,
        0.5,
        TemperatureModifier::None,
        0.5,
        BiomeDimension::Void,
    ),
];

#[inline]
pub fn biome_meta(id: BiomeId) -> Option<&'static VanillaBiomeMeta> {
    VANILLA_BIOMES.get(usize::from(id.0))
}

#[inline]
pub fn biome_name(id: BiomeId) -> Option<&'static str> {
    biome_meta(id).map(|m| m.name)
}

pub fn biome_from_name(name: &str) -> Option<BiomeId> {
    if name.contains(':') {
        VANILLA_BIOMES.iter().find(|m| m.name == name).map(|m| m.id)
    } else {
        VANILLA_BIOMES
            .iter()
            .find(|m| m.name.strip_prefix("minecraft:") == Some(name))
            .map(|m| m.id)
    }
}

// ---------------------------------------------------------------------------
// 7D Climate Space & RTree (`Climate.java` at `70d65961`)
// ---------------------------------------------------------------------------

pub const CLIMATE_PARAMETER_COUNT: usize = 7;
pub const RTREE_CHILDREN_PER_NODE: usize = 19;
const CLIMATE_QUANTIZATION_FACTOR: f32 = 10_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClimateError {
    EmptyParameterList,
    InvalidParameterSpan,
    InvalidChildrenPerNode,
}

#[inline]
pub const fn quantize_coord(coord: f32) -> i64 {
    (coord * CLIMATE_QUANTIZATION_FACTOR) as i64
}

#[inline]
pub const fn unquantize_coord(coord: i64) -> f32 {
    (coord as f32) / CLIMATE_QUANTIZATION_FACTOR
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClimateParameter {
    pub min: i64,
    pub max: i64,
}

impl ClimateParameter {
    #[inline]
    pub const fn new(min: i64, max: i64) -> Self {
        Self { min, max }
    }

    #[inline]
    pub const fn point(value: f32) -> Self {
        let q = quantize_coord(value);
        Self { min: q, max: q }
    }

    #[inline]
    pub fn span(min: f32, max: f32) -> Result<Self, ClimateError> {
        if min > max {
            Err(ClimateError::InvalidParameterSpan)
        } else {
            Ok(Self {
                min: quantize_coord(min),
                max: quantize_coord(max),
            })
        }
    }

    /// Checked const-friendly span helper for statically ordered literals.
    #[inline]
    pub const fn span_const(min: f32, max: f32) -> Self {
        Self {
            min: quantize_coord(min),
            max: quantize_coord(max),
        }
    }

    #[inline]
    pub const fn span_params(min: Self, max: Self) -> Self {
        Self {
            min: min.min,
            max: max.max,
        }
    }

    #[inline]
    pub const fn distance(self, target: i64) -> i64 {
        let above = target - self.max;
        let below = self.min - target;
        if above > 0 {
            above
        } else if below > 0 {
            below
        } else {
            0
        }
    }

    #[inline]
    pub const fn combine(self, other: Self) -> Self {
        Self {
            min: if self.min < other.min {
                self.min
            } else {
                other.min
            },
            max: if self.max > other.max {
                self.max
            } else {
                other.max
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClimateTargetPoint {
    pub temperature: i64,
    pub humidity: i64,
    pub continentalness: i64,
    pub erosion: i64,
    pub depth: i64,
    pub weirdness: i64,
}

impl ClimateTargetPoint {
    #[inline]
    pub const fn from_floats(
        temperature: f32,
        humidity: f32,
        continentalness: f32,
        erosion: f32,
        depth: f32,
        weirdness: f32,
    ) -> Self {
        Self {
            temperature: quantize_coord(temperature),
            humidity: quantize_coord(humidity),
            continentalness: quantize_coord(continentalness),
            erosion: quantize_coord(erosion),
            depth: quantize_coord(depth),
            weirdness: quantize_coord(weirdness),
        }
    }

    #[inline]
    pub const fn from_array(values: [f32; 6]) -> Self {
        Self::from_floats(
            values[0], values[1], values[2], values[3], values[4], values[5],
        )
    }

    #[inline]
    pub const fn to_parameter_array(self) -> [i64; CLIMATE_PARAMETER_COUNT] {
        [
            self.temperature,
            self.humidity,
            self.continentalness,
            self.erosion,
            self.depth,
            self.weirdness,
            0,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClimateParameterPoint {
    pub temperature: ClimateParameter,
    pub humidity: ClimateParameter,
    pub continentalness: ClimateParameter,
    pub erosion: ClimateParameter,
    pub depth: ClimateParameter,
    pub weirdness: ClimateParameter,
    pub offset: i64,
}

impl ClimateParameterPoint {
    #[inline]
    pub const fn new(
        temperature: ClimateParameter,
        humidity: ClimateParameter,
        continentalness: ClimateParameter,
        erosion: ClimateParameter,
        depth: ClimateParameter,
        weirdness: ClimateParameter,
        offset: f32,
    ) -> Self {
        Self {
            temperature,
            humidity,
            continentalness,
            erosion,
            depth,
            weirdness,
            offset: quantize_coord(offset),
        }
    }

    #[inline]
    pub const fn point(
        temperature: f32,
        humidity: f32,
        continentalness: f32,
        erosion: f32,
        depth: f32,
        weirdness: f32,
        offset: f32,
    ) -> Self {
        Self::new(
            ClimateParameter::point(temperature),
            ClimateParameter::point(humidity),
            ClimateParameter::point(continentalness),
            ClimateParameter::point(erosion),
            ClimateParameter::point(depth),
            ClimateParameter::point(weirdness),
            offset,
        )
    }

    #[inline]
    pub const fn parameter_space(self) -> [ClimateParameter; CLIMATE_PARAMETER_COUNT] {
        [
            self.temperature,
            self.humidity,
            self.continentalness,
            self.erosion,
            self.depth,
            self.weirdness,
            ClimateParameter::new(self.offset, self.offset),
        ]
    }

    #[inline]
    pub const fn fitness(self, target: ClimateTargetPoint) -> i64 {
        let dt = self.temperature.distance(target.temperature);
        let dh = self.humidity.distance(target.humidity);
        let dc = self.continentalness.distance(target.continentalness);
        let de = self.erosion.distance(target.erosion);
        let dd = self.depth.distance(target.depth);
        let dw = self.weirdness.distance(target.weirdness);
        dt * dt + dh * dh + dc * dc + de * de + dd * dd + dw * dw + self.offset * self.offset
    }
}

#[derive(Debug, Clone)]
enum RTreeNode<T> {
    Leaf {
        space: [ClimateParameter; CLIMATE_PARAMETER_COUNT],
        value: T,
    },
    SubTree {
        space: [ClimateParameter; CLIMATE_PARAMETER_COUNT],
        children: Vec<usize>,
    },
}

impl<T> RTreeNode<T> {
    #[inline]
    fn space(&self) -> &[ClimateParameter; CLIMATE_PARAMETER_COUNT] {
        match self {
            Self::Leaf { space, .. } | Self::SubTree { space, .. } => space,
        }
    }

    #[inline]
    fn distance(&self, target: &[i64; CLIMATE_PARAMETER_COUNT]) -> i64 {
        let space = self.space();
        let mut total = 0_i64;
        for i in 0..CLIMATE_PARAMETER_COUNT {
            let d = space[i].distance(target[i]);
            total += d * d;
        }
        total
    }
}

#[derive(Debug, Clone)]
pub struct ClimateRTree<T> {
    nodes: Vec<RTreeNode<T>>,
    root: usize,
}

impl<T: Copy> ClimateRTree<T> {
    #[inline]
    fn space_cost(space: &[ClimateParameter; CLIMATE_PARAMETER_COUNT]) -> i64 {
        let mut result = 0_i64;
        for param in space {
            result += (param.max - param.min).abs();
        }
        result
    }

    pub fn search(&self, target: ClimateTargetPoint, last_leaf: &mut Option<usize>) -> T {
        let target_arr = target.to_parameter_array();
        let best_idx = self.search_node(self.root, &target_arr, *last_leaf);
        *last_leaf = Some(best_idx);
        match self.nodes[best_idx] {
            RTreeNode::Leaf { value, .. } => value,
            RTreeNode::SubTree { .. } => self.first_leaf_value(),
        }
    }

    fn first_leaf_value(&self) -> T {
        for node in &self.nodes {
            if let RTreeNode::Leaf { value, .. } = node {
                return *value;
            }
        }
        match self.nodes[self.root] {
            RTreeNode::Leaf { value, .. } => value,
            RTreeNode::SubTree { ref children, .. } => {
                let mut cur = children[0];
                loop {
                    match self.nodes[cur] {
                        RTreeNode::Leaf { value, .. } => return value,
                        RTreeNode::SubTree { ref children, .. } => cur = children[0],
                    }
                }
            }
        }
    }

    fn search_node(
        &self,
        node_idx: usize,
        target: &[i64; CLIMATE_PARAMETER_COUNT],
        candidate: Option<usize>,
    ) -> usize {
        match &self.nodes[node_idx] {
            RTreeNode::Leaf { .. } => node_idx,
            RTreeNode::SubTree { children, .. } => {
                let mut min_distance =
                    candidate.map_or(i64::MAX, |c| self.nodes[c].distance(target));
                let mut closest_leaf = candidate;

                for &child_idx in children {
                    let child_distance = self.nodes[child_idx].distance(target);
                    if min_distance > child_distance {
                        let leaf_idx = self.search_node(child_idx, target, closest_leaf);
                        let leaf_distance = if leaf_idx == child_idx {
                            child_distance
                        } else {
                            self.nodes[leaf_idx].distance(target)
                        };
                        if min_distance > leaf_distance {
                            min_distance = leaf_distance;
                            closest_leaf = Some(leaf_idx);
                        }
                    }
                }

                closest_leaf.unwrap_or(node_idx)
            }
        }
    }
}

/// Clean non-moving `bucketize` helper for `ClimateRTree`: we partition indices/BuildItems
/// using index-range buckets so `children` never gets consumed while testing all 7 dimensions.
#[derive(Debug, Clone)]
struct IndexBucket {
    space: [ClimateParameter; CLIMATE_PARAMETER_COUNT],
    items: Vec<usize>,
}

impl<T: Copy> ClimateRTree<T> {
    pub fn build(
        values: &[(ClimateParameterPoint, T)],
        children_per_node: usize,
    ) -> Result<Self, ClimateError> {
        if values.is_empty() {
            return Err(ClimateError::EmptyParameterList);
        }
        if children_per_node < 2 {
            return Err(ClimateError::InvalidChildrenPerNode);
        }

        let mut nodes = Vec::with_capacity(values.len() * 2);
        let mut leaf_indices = Vec::with_capacity(values.len());
        for &(pt, value) in values {
            let idx = nodes.len();
            nodes.push(RTreeNode::Leaf {
                space: pt.parameter_space(),
                value,
            });
            leaf_indices.push(idx);
        }
        let root = Self::build_recursive(&mut nodes, leaf_indices, children_per_node);
        Ok(Self { nodes, root })
    }

    fn space_of(
        nodes: &[RTreeNode<T>],
        items: &[usize],
    ) -> [ClimateParameter; CLIMATE_PARAMETER_COUNT] {
        let mut space = *nodes[items[0]].space();
        for &idx in &items[1..] {
            let cs = nodes[idx].space();
            for d in 0..CLIMATE_PARAMETER_COUNT {
                space[d] = space[d].combine(cs[d]);
            }
        }
        space
    }

    fn sort_node_indices(
        nodes: &[RTreeNode<T>],
        indices: &mut [usize],
        start_dim: usize,
        absolute: bool,
    ) {
        indices.sort_by(|&a, &b| {
            let sa = nodes[a].space();
            let sb = nodes[b].space();
            for offset in 0..CLIMATE_PARAMETER_COUNT {
                let d = (start_dim + offset) % CLIMATE_PARAMETER_COUNT;
                let ca = (sa[d].min + sa[d].max) / 2;
                let cb = (sb[d].min + sb[d].max) / 2;
                let ka = if absolute { ca.abs() } else { ca };
                let kb = if absolute { cb.abs() } else { cb };
                let ord = ka.cmp(&kb);
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            std::cmp::Ordering::Equal
        });
    }

    fn bucketize_indices(
        nodes: &[RTreeNode<T>],
        indices: &[usize],
        children_per_node: usize,
    ) -> Vec<IndexBucket> {
        let len_f = indices.len() as f64;
        let c_f = children_per_node as f64;
        let exp = ((len_f - 0.01).ln() / c_f.ln()).floor();
        let expected_children_count = (c_f.powf(exp) as usize).max(1);

        let mut buckets = Vec::new();
        for chunk in indices.chunks(expected_children_count) {
            let space = Self::space_of(nodes, chunk);
            buckets.push(IndexBucket {
                space,
                items: chunk.to_vec(),
            });
        }
        buckets
    }

    fn build_recursive(
        nodes: &mut Vec<RTreeNode<T>>,
        mut children: Vec<usize>,
        children_per_node: usize,
    ) -> usize {
        if children.len() == 1 {
            return children[0];
        }
        if children.len() <= children_per_node {
            children.sort_by_key(|&idx| {
                let space = nodes[idx].space();
                let mut mag = 0_i64;
                for param in space {
                    mag += ((param.min + param.max) / 2).abs();
                }
                mag
            });
            let space = Self::space_of(nodes, &children);
            let idx = nodes.len();
            nodes.push(RTreeNode::SubTree { space, children });
            return idx;
        }

        let mut min_cost = i64::MAX;
        let mut min_dimension = 0_usize;
        let mut min_buckets: Vec<IndexBucket> = Vec::new();

        for d in 0..CLIMATE_PARAMETER_COUNT {
            Self::sort_node_indices(nodes, &mut children, d, false);
            let buckets = Self::bucketize_indices(nodes, &children, children_per_node);
            let mut total_cost = 0_i64;
            for bucket in &buckets {
                total_cost += Self::space_cost(&bucket.space);
            }
            if min_cost > total_cost {
                min_cost = total_cost;
                min_dimension = d;
                min_buckets = buckets;
            }
        }

        min_buckets.sort_by(|a, b| {
            let sa = &a.space;
            let sb = &b.space;
            for offset in 0..CLIMATE_PARAMETER_COUNT {
                let d = (min_dimension + offset) % CLIMATE_PARAMETER_COUNT;
                let ca = ((sa[d].min + sa[d].max) / 2).abs();
                let cb = ((sb[d].min + sb[d].max) / 2).abs();
                let ord = ca.cmp(&cb);
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            std::cmp::Ordering::Equal
        });

        let built_children: Vec<usize> = min_buckets
            .into_iter()
            .map(|b| Self::build_recursive(nodes, b.items, children_per_node))
            .collect();
        let space = Self::space_of(nodes, &built_children);
        let idx = nodes.len();
        nodes.push(RTreeNode::SubTree {
            space,
            children: built_children,
        });
        idx
    }
}

#[derive(Debug, Clone)]
pub struct ClimateParameterList<T> {
    values: Vec<(ClimateParameterPoint, T)>,
    index: ClimateRTree<T>,
    last_leaf: RefCell<Option<usize>>,
}

impl<T: Copy> ClimateParameterList<T> {
    pub fn new(values: Vec<(ClimateParameterPoint, T)>) -> Result<Self, ClimateError> {
        Self::with_children_per_node(values, RTREE_CHILDREN_PER_NODE)
    }

    pub fn with_children_per_node(
        values: Vec<(ClimateParameterPoint, T)>,
        children_per_node: usize,
    ) -> Result<Self, ClimateError> {
        let index = ClimateRTree::build(&values, children_per_node)?;
        Ok(Self {
            values,
            index,
            last_leaf: RefCell::new(None),
        })
    }

    #[inline]
    pub fn values(&self) -> &[(ClimateParameterPoint, T)] {
        &self.values
    }

    #[inline]
    pub fn find_value(&self, target: ClimateTargetPoint) -> T {
        let mut guard = self.last_leaf.borrow_mut();
        self.index.search(target, &mut guard)
    }

    #[inline]
    pub fn find_value_stateless(&self, target: ClimateTargetPoint) -> T {
        let mut scratch = None;
        self.index.search(target, &mut scratch)
    }

    pub fn find_value_brute_force(&self, target: ClimateTargetPoint) -> T {
        let mut best_fitness = self.values[0].0.fitness(target);
        let mut best = self.values[0].1;
        for &(point, val) in &self.values[1..] {
            let fitness = point.fitness(target);
            if fitness < best_fitness {
                best_fitness = fitness;
                best = val;
            }
        }
        best
    }
}

// ---------------------------------------------------------------------------
// OverworldBiomeBuilder (`OverworldBiomeBuilder.java` at `70d65961`)
// ---------------------------------------------------------------------------

pub struct OverworldBiomeBuilder {
    full_range: ClimateParameter,
    temperatures: [ClimateParameter; 5],
    humidities: [ClimateParameter; 5],
    erosions: [ClimateParameter; 7],
    frozen_range: ClimateParameter,
    unfrozen_range: ClimateParameter,
    mushroom_fields_continentalness: ClimateParameter,
    deep_ocean_continentalness: ClimateParameter,
    ocean_continentalness: ClimateParameter,
    coast_continentalness: ClimateParameter,
    inland_continentalness: ClimateParameter,
    near_inland_continentalness: ClimateParameter,
    mid_inland_continentalness: ClimateParameter,
    far_inland_continentalness: ClimateParameter,
}

impl Default for OverworldBiomeBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl OverworldBiomeBuilder {
    const OCEANS: [[BiomeId; 5]; 2] = [
        [
            BIOME_DEEP_FROZEN_OCEAN,
            BIOME_DEEP_COLD_OCEAN,
            BIOME_DEEP_OCEAN,
            BIOME_DEEP_LUKEWARM_OCEAN,
            BIOME_WARM_OCEAN,
        ],
        [
            BIOME_FROZEN_OCEAN,
            BIOME_COLD_OCEAN,
            BIOME_OCEAN,
            BIOME_LUKEWARM_OCEAN,
            BIOME_WARM_OCEAN,
        ],
    ];

    const MIDDLE_BIOMES: [[BiomeId; 5]; 5] = [
        [
            BIOME_SNOWY_PLAINS,
            BIOME_SNOWY_PLAINS,
            BIOME_SNOWY_PLAINS,
            BIOME_SNOWY_TAIGA,
            BIOME_TAIGA,
        ],
        [
            BIOME_PLAINS,
            BIOME_PLAINS,
            BIOME_FOREST,
            BIOME_TAIGA,
            BIOME_OLD_GROWTH_SPRUCE_TAIGA,
        ],
        [
            BIOME_FLOWER_FOREST,
            BIOME_PLAINS,
            BIOME_FOREST,
            BIOME_BIRCH_FOREST,
            BIOME_DARK_FOREST,
        ],
        [
            BIOME_SAVANNA,
            BIOME_SAVANNA,
            BIOME_FOREST,
            BIOME_JUNGLE,
            BIOME_JUNGLE,
        ],
        [
            BIOME_DESERT,
            BIOME_DESERT,
            BIOME_DESERT,
            BIOME_DESERT,
            BIOME_DESERT,
        ],
    ];

    const MIDDLE_BIOMES_VARIANT: [[Option<BiomeId>; 5]; 5] = [
        [
            Some(BIOME_ICE_SPIKES),
            None,
            Some(BIOME_SNOWY_TAIGA),
            None,
            None,
        ],
        [
            Some(BIOME_DAPPLED_FOREST),
            None,
            None,
            None,
            Some(BIOME_OLD_GROWTH_PINE_TAIGA),
        ],
        [
            Some(BIOME_SUNFLOWER_PLAINS),
            None,
            None,
            Some(BIOME_OLD_GROWTH_BIRCH_FOREST),
            None,
        ],
        [
            None,
            None,
            Some(BIOME_PLAINS),
            Some(BIOME_SPARSE_JUNGLE),
            Some(BIOME_BAMBOO_JUNGLE),
        ],
        [None, None, None, None, None],
    ];

    const PLATEAU_BIOMES: [[BiomeId; 5]; 5] = [
        [
            BIOME_SNOWY_PLAINS,
            BIOME_SNOWY_PLAINS,
            BIOME_SNOWY_PLAINS,
            BIOME_SNOWY_TAIGA,
            BIOME_SNOWY_TAIGA,
        ],
        [
            BIOME_MEADOW,
            BIOME_MEADOW,
            BIOME_FOREST,
            BIOME_TAIGA,
            BIOME_OLD_GROWTH_SPRUCE_TAIGA,
        ],
        [
            BIOME_MEADOW,
            BIOME_MEADOW,
            BIOME_MEADOW,
            BIOME_MEADOW,
            BIOME_PALE_GARDEN,
        ],
        [
            BIOME_SAVANNA_PLATEAU,
            BIOME_SAVANNA_PLATEAU,
            BIOME_FOREST,
            BIOME_FOREST,
            BIOME_JUNGLE,
        ],
        [
            BIOME_BADLANDS,
            BIOME_BADLANDS,
            BIOME_BADLANDS,
            BIOME_WOODED_BADLANDS,
            BIOME_WOODED_BADLANDS,
        ],
    ];

    const PLATEAU_BIOMES_VARIANT: [[Option<BiomeId>; 5]; 5] = [
        [Some(BIOME_ICE_SPIKES), None, None, None, None],
        [
            Some(BIOME_CHERRY_GROVE),
            None,
            Some(BIOME_MEADOW),
            Some(BIOME_MEADOW),
            Some(BIOME_OLD_GROWTH_PINE_TAIGA),
        ],
        [
            Some(BIOME_CHERRY_GROVE),
            Some(BIOME_CHERRY_GROVE),
            Some(BIOME_FOREST),
            Some(BIOME_BIRCH_FOREST),
            None,
        ],
        [None, None, None, None, None],
        [
            Some(BIOME_ERODED_BADLANDS),
            Some(BIOME_ERODED_BADLANDS),
            None,
            None,
            None,
        ],
    ];

    const SHATTERED_BIOMES: [[Option<BiomeId>; 5]; 5] = [
        [
            Some(BIOME_WINDSWEPT_GRAVELLY_HILLS),
            Some(BIOME_WINDSWEPT_GRAVELLY_HILLS),
            Some(BIOME_WINDSWEPT_HILLS),
            Some(BIOME_WINDSWEPT_FOREST),
            Some(BIOME_WINDSWEPT_FOREST),
        ],
        [
            Some(BIOME_WINDSWEPT_GRAVELLY_HILLS),
            Some(BIOME_WINDSWEPT_GRAVELLY_HILLS),
            Some(BIOME_WINDSWEPT_HILLS),
            Some(BIOME_WINDSWEPT_FOREST),
            Some(BIOME_WINDSWEPT_FOREST),
        ],
        [
            Some(BIOME_WINDSWEPT_HILLS),
            Some(BIOME_WINDSWEPT_HILLS),
            Some(BIOME_WINDSWEPT_HILLS),
            Some(BIOME_WINDSWEPT_FOREST),
            Some(BIOME_WINDSWEPT_FOREST),
        ],
        [None, None, None, None, None],
        [None, None, None, None, None],
    ];

    pub const fn new() -> Self {
        let temperatures = [
            ClimateParameter::span_const(-1.0, -0.45),
            ClimateParameter::span_const(-0.45, -0.15),
            ClimateParameter::span_const(-0.15, 0.2),
            ClimateParameter::span_const(0.2, 0.55),
            ClimateParameter::span_const(0.55, 1.0),
        ];
        let humidities = [
            ClimateParameter::span_const(-1.0, -0.35),
            ClimateParameter::span_const(-0.35, -0.1),
            ClimateParameter::span_const(-0.1, 0.1),
            ClimateParameter::span_const(0.1, 0.3),
            ClimateParameter::span_const(0.3, 1.0),
        ];
        let erosions = [
            ClimateParameter::span_const(-1.0, -0.78),
            ClimateParameter::span_const(-0.78, -0.375),
            ClimateParameter::span_const(-0.375, -0.2225),
            ClimateParameter::span_const(-0.2225, 0.05),
            ClimateParameter::span_const(0.05, 0.45),
            ClimateParameter::span_const(0.45, 0.55),
            ClimateParameter::span_const(0.55, 1.0),
        ];
        Self {
            full_range: ClimateParameter::span_const(-1.0, 1.0),
            frozen_range: temperatures[0],
            unfrozen_range: ClimateParameter::span_params(temperatures[1], temperatures[4]),
            temperatures,
            humidities,
            erosions,
            mushroom_fields_continentalness: ClimateParameter::span_const(-1.2, -1.05),
            deep_ocean_continentalness: ClimateParameter::span_const(-1.05, -0.455),
            ocean_continentalness: ClimateParameter::span_const(-0.455, -0.19),
            coast_continentalness: ClimateParameter::span_const(-0.19, -0.11),
            inland_continentalness: ClimateParameter::span_const(-0.11, 0.55),
            near_inland_continentalness: ClimateParameter::span_const(-0.11, 0.03),
            mid_inland_continentalness: ClimateParameter::span_const(0.03, 0.3),
            far_inland_continentalness: ClimateParameter::span_const(0.3, 1.0),
        }
    }

    pub fn build_parameter_list(&self) -> Result<ClimateParameterList<BiomeId>, ClimateError> {
        let mut out = Vec::with_capacity(8_000);
        self.add_off_coast_biomes(&mut out);
        self.add_inland_biomes(&mut out);
        self.add_underground_biomes(&mut out);
        ClimateParameterList::new(out)
    }

    fn add_off_coast_biomes(&self, out: &mut Vec<(ClimateParameterPoint, BiomeId)>) {
        self.add_surface_biome(
            out,
            self.full_range,
            self.full_range,
            self.mushroom_fields_continentalness,
            self.full_range,
            self.full_range,
            0.0,
            BIOME_MUSHROOM_FIELDS,
        );
        for t in 0..self.temperatures.len() {
            let temp = self.temperatures[t];
            self.add_surface_biome(
                out,
                temp,
                self.full_range,
                self.deep_ocean_continentalness,
                self.full_range,
                self.full_range,
                0.0,
                Self::OCEANS[0][t],
            );
            self.add_surface_biome(
                out,
                temp,
                self.full_range,
                self.ocean_continentalness,
                self.full_range,
                self.full_range,
                0.0,
                Self::OCEANS[1][t],
            );
        }
    }

    fn add_inland_biomes(&self, out: &mut Vec<(ClimateParameterPoint, BiomeId)>) {
        self.add_mid_slice(out, ClimateParameter::span_const(-1.0, -0.933_333_34));
        self.add_high_slice(
            out,
            ClimateParameter::span_const(-0.933_333_34, -0.766_666_7),
        );
        self.add_peaks(
            out,
            ClimateParameter::span_const(-0.766_666_7, -0.566_666_66),
        );
        self.add_high_slice(out, ClimateParameter::span_const(-0.566_666_66, -0.4));
        self.add_mid_slice(out, ClimateParameter::span_const(-0.4, -0.266_666_68));
        self.add_low_slice(out, ClimateParameter::span_const(-0.266_666_68, -0.05));
        self.add_valleys(out, ClimateParameter::span_const(-0.05, 0.05));
        self.add_low_slice(out, ClimateParameter::span_const(0.05, 0.266_666_68));
        self.add_mid_slice(out, ClimateParameter::span_const(0.266_666_68, 0.4));
        self.add_high_slice(out, ClimateParameter::span_const(0.4, 0.566_666_66));
        self.add_peaks(out, ClimateParameter::span_const(0.566_666_66, 0.766_666_7));
        self.add_high_slice(out, ClimateParameter::span_const(0.766_666_7, 0.933_333_34));
        self.add_mid_slice(out, ClimateParameter::span_const(0.933_333_34, 1.0));
    }

    fn add_peaks(
        &self,
        out: &mut Vec<(ClimateParameterPoint, BiomeId)>,
        weirdness: ClimateParameter,
    ) {
        let coast_to_far = ClimateParameter::span_params(
            self.coast_continentalness,
            self.far_inland_continentalness,
        );
        let coast_to_near = ClimateParameter::span_params(
            self.coast_continentalness,
            self.near_inland_continentalness,
        );
        let mid_to_far = ClimateParameter::span_params(
            self.mid_inland_continentalness,
            self.far_inland_continentalness,
        );
        let e2_to_e3 = ClimateParameter::span_params(self.erosions[2], self.erosions[3]);

        for t in 0..5 {
            let temp = self.temperatures[t];
            for h in 0..5 {
                let hum = self.humidities[h];
                let middle = self.pick_middle_biome(t, h, weirdness);
                let middle_or_badlands = self.pick_middle_biome_or_badlands_if_hot(t, h, weirdness);
                let middle_or_slope =
                    self.pick_middle_biome_or_badlands_if_hot_or_slope_if_cold(t, h, weirdness);
                let plateau = self.pick_plateau_biome(t, h, weirdness);
                let shattered = self.pick_shattered_biome(t, h, weirdness);
                let shattered_or_windswept =
                    Self::maybe_pick_windswept_savanna_biome(t, h, weirdness, shattered);
                let peak = self.pick_peak_biome(t, h, weirdness);

                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_far,
                    self.erosions[0],
                    weirdness,
                    0.0,
                    peak,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_near,
                    self.erosions[1],
                    weirdness,
                    0.0,
                    middle_or_slope,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[1],
                    weirdness,
                    0.0,
                    peak,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_near,
                    e2_to_e3,
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[2],
                    weirdness,
                    0.0,
                    plateau,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.mid_inland_continentalness,
                    self.erosions[3],
                    weirdness,
                    0.0,
                    middle_or_badlands,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.far_inland_continentalness,
                    self.erosions[3],
                    weirdness,
                    0.0,
                    plateau,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_far,
                    self.erosions[4],
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_near,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    shattered_or_windswept,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    shattered,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_far,
                    self.erosions[6],
                    weirdness,
                    0.0,
                    middle,
                );
            }
        }
    }

    fn add_high_slice(
        &self,
        out: &mut Vec<(ClimateParameterPoint, BiomeId)>,
        weirdness: ClimateParameter,
    ) {
        let coast_to_far = ClimateParameter::span_params(
            self.coast_continentalness,
            self.far_inland_continentalness,
        );
        let coast_to_near = ClimateParameter::span_params(
            self.coast_continentalness,
            self.near_inland_continentalness,
        );
        let mid_to_far = ClimateParameter::span_params(
            self.mid_inland_continentalness,
            self.far_inland_continentalness,
        );
        let e0_to_e1 = ClimateParameter::span_params(self.erosions[0], self.erosions[1]);
        let e2_to_e3 = ClimateParameter::span_params(self.erosions[2], self.erosions[3]);

        for t in 0..5 {
            let temp = self.temperatures[t];
            for h in 0..5 {
                let hum = self.humidities[h];
                let middle = self.pick_middle_biome(t, h, weirdness);
                let middle_or_badlands = self.pick_middle_biome_or_badlands_if_hot(t, h, weirdness);
                let middle_or_slope =
                    self.pick_middle_biome_or_badlands_if_hot_or_slope_if_cold(t, h, weirdness);
                let plateau = self.pick_plateau_biome(t, h, weirdness);
                let shattered = self.pick_shattered_biome(t, h, weirdness);
                let middle_or_windswept =
                    Self::maybe_pick_windswept_savanna_biome(t, h, weirdness, middle);
                let slope = self.pick_slope_biome(t, h, weirdness);
                let peak = self.pick_peak_biome(t, h, weirdness);

                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.coast_continentalness,
                    e0_to_e1,
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.near_inland_continentalness,
                    self.erosions[0],
                    weirdness,
                    0.0,
                    slope,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[0],
                    weirdness,
                    0.0,
                    peak,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.near_inland_continentalness,
                    self.erosions[1],
                    weirdness,
                    0.0,
                    middle_or_slope,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[1],
                    weirdness,
                    0.0,
                    slope,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_near,
                    e2_to_e3,
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[2],
                    weirdness,
                    0.0,
                    plateau,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.mid_inland_continentalness,
                    self.erosions[3],
                    weirdness,
                    0.0,
                    middle_or_badlands,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.far_inland_continentalness,
                    self.erosions[3],
                    weirdness,
                    0.0,
                    plateau,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_far,
                    self.erosions[4],
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_near,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    middle_or_windswept,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    shattered,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_far,
                    self.erosions[6],
                    weirdness,
                    0.0,
                    middle,
                );
            }
        }
    }

    fn add_mid_slice(
        &self,
        out: &mut Vec<(ClimateParameterPoint, BiomeId)>,
        weirdness: ClimateParameter,
    ) {
        let near_to_far = ClimateParameter::span_params(
            self.near_inland_continentalness,
            self.far_inland_continentalness,
        );
        let near_to_mid = ClimateParameter::span_params(
            self.near_inland_continentalness,
            self.mid_inland_continentalness,
        );
        let coast_to_near = ClimateParameter::span_params(
            self.coast_continentalness,
            self.near_inland_continentalness,
        );
        let coast_to_far = ClimateParameter::span_params(
            self.coast_continentalness,
            self.far_inland_continentalness,
        );
        let mid_to_far = ClimateParameter::span_params(
            self.mid_inland_continentalness,
            self.far_inland_continentalness,
        );

        self.add_surface_biome(
            out,
            self.full_range,
            self.full_range,
            self.coast_continentalness,
            ClimateParameter::span_params(self.erosions[0], self.erosions[2]),
            weirdness,
            0.0,
            BIOME_STONY_SHORE,
        );
        self.add_surface_biome(
            out,
            ClimateParameter::span_params(self.temperatures[1], self.temperatures[2]),
            self.full_range,
            near_to_far,
            self.erosions[6],
            weirdness,
            0.0,
            BIOME_SWAMP,
        );
        self.add_surface_biome(
            out,
            ClimateParameter::span_params(self.temperatures[3], self.temperatures[4]),
            self.full_range,
            near_to_far,
            self.erosions[6],
            weirdness,
            0.0,
            BIOME_MANGROVE_SWAMP,
        );

        for t in 0..5 {
            let temp = self.temperatures[t];
            for h in 0..5 {
                let hum = self.humidities[h];
                let middle = self.pick_middle_biome(t, h, weirdness);
                let middle_or_badlands = self.pick_middle_biome_or_badlands_if_hot(t, h, weirdness);
                let middle_or_slope =
                    self.pick_middle_biome_or_badlands_if_hot_or_slope_if_cold(t, h, weirdness);
                let shattered = self.pick_shattered_biome(t, h, weirdness);
                let plateau = self.pick_plateau_biome(t, h, weirdness);
                let beach = Self::pick_beach_biome(t);
                let middle_or_windswept =
                    Self::maybe_pick_windswept_savanna_biome(t, h, weirdness, middle);
                let shattered_coast = self.pick_shattered_coast_biome(t, h, weirdness);
                let slope = self.pick_slope_biome(t, h, weirdness);

                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    near_to_far,
                    self.erosions[0],
                    weirdness,
                    0.0,
                    slope,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    near_to_mid,
                    self.erosions[1],
                    weirdness,
                    0.0,
                    middle_or_slope,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.far_inland_continentalness,
                    self.erosions[1],
                    weirdness,
                    0.0,
                    if t == 0 { slope } else { plateau },
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.near_inland_continentalness,
                    self.erosions[2],
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.mid_inland_continentalness,
                    self.erosions[2],
                    weirdness,
                    0.0,
                    middle_or_badlands,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.far_inland_continentalness,
                    self.erosions[2],
                    weirdness,
                    0.0,
                    plateau,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    coast_to_near,
                    self.erosions[3],
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[3],
                    weirdness,
                    0.0,
                    middle_or_badlands,
                );
                if weirdness.max < 0 {
                    self.add_surface_biome(
                        out,
                        temp,
                        hum,
                        self.coast_continentalness,
                        self.erosions[4],
                        weirdness,
                        0.0,
                        beach,
                    );
                    self.add_surface_biome(
                        out,
                        temp,
                        hum,
                        near_to_far,
                        self.erosions[4],
                        weirdness,
                        0.0,
                        middle,
                    );
                } else {
                    self.add_surface_biome(
                        out,
                        temp,
                        hum,
                        coast_to_far,
                        self.erosions[4],
                        weirdness,
                        0.0,
                        middle,
                    );
                }
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.coast_continentalness,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    shattered_coast,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.near_inland_continentalness,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    middle_or_windswept,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    shattered,
                );
                if weirdness.max < 0 {
                    self.add_surface_biome(
                        out,
                        temp,
                        hum,
                        self.coast_continentalness,
                        self.erosions[6],
                        weirdness,
                        0.0,
                        beach,
                    );
                } else {
                    self.add_surface_biome(
                        out,
                        temp,
                        hum,
                        self.coast_continentalness,
                        self.erosions[6],
                        weirdness,
                        0.0,
                        middle,
                    );
                }
                if t == 0 {
                    self.add_surface_biome(
                        out,
                        temp,
                        hum,
                        near_to_far,
                        self.erosions[6],
                        weirdness,
                        0.0,
                        middle,
                    );
                }
            }
        }
    }

    fn add_low_slice(
        &self,
        out: &mut Vec<(ClimateParameterPoint, BiomeId)>,
        weirdness: ClimateParameter,
    ) {
        let near_to_far = ClimateParameter::span_params(
            self.near_inland_continentalness,
            self.far_inland_continentalness,
        );
        let mid_to_far = ClimateParameter::span_params(
            self.mid_inland_continentalness,
            self.far_inland_continentalness,
        );
        let e0_to_e1 = ClimateParameter::span_params(self.erosions[0], self.erosions[1]);
        let e2_to_e3 = ClimateParameter::span_params(self.erosions[2], self.erosions[3]);
        let e3_to_e4 = ClimateParameter::span_params(self.erosions[3], self.erosions[4]);

        self.add_surface_biome(
            out,
            self.full_range,
            self.full_range,
            self.coast_continentalness,
            ClimateParameter::span_params(self.erosions[0], self.erosions[2]),
            weirdness,
            0.0,
            BIOME_STONY_SHORE,
        );
        self.add_surface_biome(
            out,
            ClimateParameter::span_params(self.temperatures[1], self.temperatures[2]),
            self.full_range,
            near_to_far,
            self.erosions[6],
            weirdness,
            0.0,
            BIOME_SWAMP,
        );
        self.add_surface_biome(
            out,
            ClimateParameter::span_params(self.temperatures[3], self.temperatures[4]),
            self.full_range,
            near_to_far,
            self.erosions[6],
            weirdness,
            0.0,
            BIOME_MANGROVE_SWAMP,
        );

        for t in 0..5 {
            let temp = self.temperatures[t];
            for h in 0..5 {
                let hum = self.humidities[h];
                let middle = self.pick_middle_biome(t, h, weirdness);
                let middle_or_badlands = self.pick_middle_biome_or_badlands_if_hot(t, h, weirdness);
                let middle_or_slope =
                    self.pick_middle_biome_or_badlands_if_hot_or_slope_if_cold(t, h, weirdness);
                let beach = Self::pick_beach_biome(t);
                let middle_or_windswept =
                    Self::maybe_pick_windswept_savanna_biome(t, h, weirdness, middle);
                let shattered_coast = self.pick_shattered_coast_biome(t, h, weirdness);

                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.near_inland_continentalness,
                    e0_to_e1,
                    weirdness,
                    0.0,
                    middle_or_badlands,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    e0_to_e1,
                    weirdness,
                    0.0,
                    middle_or_slope,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.near_inland_continentalness,
                    e2_to_e3,
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    e2_to_e3,
                    weirdness,
                    0.0,
                    middle_or_badlands,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.coast_continentalness,
                    e3_to_e4,
                    weirdness,
                    0.0,
                    beach,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    near_to_far,
                    self.erosions[4],
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.coast_continentalness,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    shattered_coast,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.near_inland_continentalness,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    middle_or_windswept,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    self.erosions[5],
                    weirdness,
                    0.0,
                    middle,
                );
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    self.coast_continentalness,
                    self.erosions[6],
                    weirdness,
                    0.0,
                    beach,
                );
                if t == 0 {
                    self.add_surface_biome(
                        out,
                        temp,
                        hum,
                        near_to_far,
                        self.erosions[6],
                        weirdness,
                        0.0,
                        middle,
                    );
                }
            }
        }
    }

    fn add_valleys(
        &self,
        out: &mut Vec<(ClimateParameterPoint, BiomeId)>,
        weirdness: ClimateParameter,
    ) {
        let e0_to_e1 = ClimateParameter::span_params(self.erosions[0], self.erosions[1]);
        let e2_to_e5 = ClimateParameter::span_params(self.erosions[2], self.erosions[5]);
        let coast_to_far = ClimateParameter::span_params(
            self.coast_continentalness,
            self.far_inland_continentalness,
        );
        let inland_to_far = ClimateParameter::span_params(
            self.inland_continentalness,
            self.far_inland_continentalness,
        );
        let mid_to_far = ClimateParameter::span_params(
            self.mid_inland_continentalness,
            self.far_inland_continentalness,
        );

        self.add_surface_biome(
            out,
            self.frozen_range,
            self.full_range,
            self.coast_continentalness,
            e0_to_e1,
            weirdness,
            0.0,
            if weirdness.max < 0 {
                BIOME_STONY_SHORE
            } else {
                BIOME_FROZEN_RIVER
            },
        );
        self.add_surface_biome(
            out,
            self.unfrozen_range,
            self.full_range,
            self.coast_continentalness,
            e0_to_e1,
            weirdness,
            0.0,
            if weirdness.max < 0 {
                BIOME_STONY_SHORE
            } else {
                BIOME_RIVER
            },
        );
        self.add_surface_biome(
            out,
            self.frozen_range,
            self.full_range,
            self.near_inland_continentalness,
            e0_to_e1,
            weirdness,
            0.0,
            BIOME_FROZEN_RIVER,
        );
        self.add_surface_biome(
            out,
            self.unfrozen_range,
            self.full_range,
            self.near_inland_continentalness,
            e0_to_e1,
            weirdness,
            0.0,
            BIOME_RIVER,
        );
        self.add_surface_biome(
            out,
            self.frozen_range,
            self.full_range,
            coast_to_far,
            e2_to_e5,
            weirdness,
            0.0,
            BIOME_FROZEN_RIVER,
        );
        self.add_surface_biome(
            out,
            self.unfrozen_range,
            self.full_range,
            coast_to_far,
            e2_to_e5,
            weirdness,
            0.0,
            BIOME_RIVER,
        );
        self.add_surface_biome(
            out,
            self.frozen_range,
            self.full_range,
            self.coast_continentalness,
            self.erosions[6],
            weirdness,
            0.0,
            BIOME_FROZEN_RIVER,
        );
        self.add_surface_biome(
            out,
            self.unfrozen_range,
            self.full_range,
            self.coast_continentalness,
            self.erosions[6],
            weirdness,
            0.0,
            BIOME_RIVER,
        );
        self.add_surface_biome(
            out,
            ClimateParameter::span_params(self.temperatures[1], self.temperatures[2]),
            self.full_range,
            inland_to_far,
            self.erosions[6],
            weirdness,
            0.0,
            BIOME_SWAMP,
        );
        self.add_surface_biome(
            out,
            ClimateParameter::span_params(self.temperatures[3], self.temperatures[4]),
            self.full_range,
            inland_to_far,
            self.erosions[6],
            weirdness,
            0.0,
            BIOME_MANGROVE_SWAMP,
        );
        self.add_surface_biome(
            out,
            self.frozen_range,
            self.full_range,
            inland_to_far,
            self.erosions[6],
            weirdness,
            0.0,
            BIOME_FROZEN_RIVER,
        );

        for t in 0..5 {
            let temp = self.temperatures[t];
            for h in 0..5 {
                let hum = self.humidities[h];
                let middle_or_badlands = self.pick_middle_biome_or_badlands_if_hot(t, h, weirdness);
                self.add_surface_biome(
                    out,
                    temp,
                    hum,
                    mid_to_far,
                    e0_to_e1,
                    weirdness,
                    0.0,
                    middle_or_badlands,
                );
            }
        }
    }

    fn add_underground_biomes(&self, out: &mut Vec<(ClimateParameterPoint, BiomeId)>) {
        self.add_underground_biome(
            out,
            self.full_range,
            self.full_range,
            ClimateParameter::span_const(0.8, 1.0),
            self.full_range,
            self.full_range,
            0.0,
            BIOME_DRIPSTONE_CAVES,
        );
        self.add_underground_biome(
            out,
            self.full_range,
            ClimateParameter::span_const(0.7, 1.0),
            self.full_range,
            self.full_range,
            self.full_range,
            0.0,
            BIOME_LUSH_CAVES,
        );
        self.add_underground_biome(
            out,
            self.full_range,
            self.full_range,
            ClimateParameter::span_params(self.coast_continentalness, self.inland_continentalness),
            ClimateParameter::span_params(self.erosions[5], self.erosions[6]),
            ClimateParameter::span_const(-1.1, -0.85),
            0.0,
            BIOME_SULFUR_CAVES,
        );
        self.add_bottom_biome(
            out,
            self.full_range,
            self.full_range,
            self.full_range,
            ClimateParameter::span_params(self.erosions[0], self.erosions[1]),
            self.full_range,
            0.0,
            BIOME_DEEP_DARK,
        );
    }

    fn pick_middle_biome(&self, t: usize, h: usize, weirdness: ClimateParameter) -> BiomeId {
        if weirdness.max < 0 {
            Self::MIDDLE_BIOMES[t][h]
        } else {
            Self::MIDDLE_BIOMES_VARIANT[t][h].unwrap_or(Self::MIDDLE_BIOMES[t][h])
        }
    }

    fn pick_middle_biome_or_badlands_if_hot(
        &self,
        t: usize,
        h: usize,
        weirdness: ClimateParameter,
    ) -> BiomeId {
        if t == 4 {
            Self::pick_badlands_biome(h, weirdness)
        } else {
            self.pick_middle_biome(t, h, weirdness)
        }
    }

    fn pick_middle_biome_or_badlands_if_hot_or_slope_if_cold(
        &self,
        t: usize,
        h: usize,
        weirdness: ClimateParameter,
    ) -> BiomeId {
        if t == 0 {
            self.pick_slope_biome(t, h, weirdness)
        } else {
            self.pick_middle_biome_or_badlands_if_hot(t, h, weirdness)
        }
    }

    fn maybe_pick_windswept_savanna_biome(
        t: usize,
        h: usize,
        weirdness: ClimateParameter,
        underlying: BiomeId,
    ) -> BiomeId {
        if t > 1 && h < 4 && weirdness.max >= 0 {
            BIOME_WINDSWEPT_SAVANNA
        } else {
            underlying
        }
    }

    fn pick_shattered_coast_biome(
        &self,
        t: usize,
        h: usize,
        weirdness: ClimateParameter,
    ) -> BiomeId {
        let base = if weirdness.max >= 0 {
            self.pick_middle_biome(t, h, weirdness)
        } else {
            Self::pick_beach_biome(t)
        };
        Self::maybe_pick_windswept_savanna_biome(t, h, weirdness, base)
    }

    const fn pick_beach_biome(t: usize) -> BiomeId {
        if t == 0 {
            BIOME_SNOWY_BEACH
        } else if t == 4 {
            BIOME_DESERT
        } else {
            BIOME_BEACH
        }
    }

    const fn pick_badlands_biome(h: usize, weirdness: ClimateParameter) -> BiomeId {
        if h < 2 {
            if weirdness.max < 0 {
                BIOME_BADLANDS
            } else {
                BIOME_ERODED_BADLANDS
            }
        } else if h < 3 {
            BIOME_BADLANDS
        } else {
            BIOME_WOODED_BADLANDS
        }
    }

    fn pick_plateau_biome(&self, t: usize, h: usize, weirdness: ClimateParameter) -> BiomeId {
        if weirdness.max >= 0
            && let Some(variant) = Self::PLATEAU_BIOMES_VARIANT[t][h]
        {
            return variant;
        }
        Self::PLATEAU_BIOMES[t][h]
    }

    const fn pick_peak_biome(&self, t: usize, h: usize, weirdness: ClimateParameter) -> BiomeId {
        if t <= 2 {
            if weirdness.max < 0 {
                BIOME_JAGGED_PEAKS
            } else {
                BIOME_FROZEN_PEAKS
            }
        } else if t == 3 {
            BIOME_STONY_PEAKS
        } else {
            Self::pick_badlands_biome(h, weirdness)
        }
    }

    fn pick_slope_biome(&self, t: usize, h: usize, weirdness: ClimateParameter) -> BiomeId {
        if t >= 3 {
            self.pick_plateau_biome(t, h, weirdness)
        } else if h <= 1 {
            BIOME_SNOWY_SLOPES
        } else {
            BIOME_GROVE
        }
    }

    fn pick_shattered_biome(&self, t: usize, h: usize, weirdness: ClimateParameter) -> BiomeId {
        Self::SHATTERED_BIOMES[t][h].unwrap_or_else(|| self.pick_middle_biome(t, h, weirdness))
    }

    #[allow(clippy::too_many_arguments)]
    fn add_surface_biome(
        &self,
        out: &mut Vec<(ClimateParameterPoint, BiomeId)>,
        temperature: ClimateParameter,
        humidity: ClimateParameter,
        continentalness: ClimateParameter,
        erosion: ClimateParameter,
        weirdness: ClimateParameter,
        offset: f32,
        biome: BiomeId,
    ) {
        out.push((
            ClimateParameterPoint::new(
                temperature,
                humidity,
                continentalness,
                erosion,
                ClimateParameter::point(0.0),
                weirdness,
                offset,
            ),
            biome,
        ));
        out.push((
            ClimateParameterPoint::new(
                temperature,
                humidity,
                continentalness,
                erosion,
                ClimateParameter::point(1.0),
                weirdness,
                offset,
            ),
            biome,
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn add_underground_biome(
        &self,
        out: &mut Vec<(ClimateParameterPoint, BiomeId)>,
        temperature: ClimateParameter,
        humidity: ClimateParameter,
        continentalness: ClimateParameter,
        erosion: ClimateParameter,
        weirdness: ClimateParameter,
        offset: f32,
        biome: BiomeId,
    ) {
        out.push((
            ClimateParameterPoint::new(
                temperature,
                humidity,
                continentalness,
                erosion,
                ClimateParameter::span_const(0.2, 0.9),
                weirdness,
                offset,
            ),
            biome,
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn add_bottom_biome(
        &self,
        out: &mut Vec<(ClimateParameterPoint, BiomeId)>,
        temperature: ClimateParameter,
        humidity: ClimateParameter,
        continentalness: ClimateParameter,
        erosion: ClimateParameter,
        weirdness: ClimateParameter,
        offset: f32,
        biome: BiomeId,
    ) {
        out.push((
            ClimateParameterPoint::new(
                temperature,
                humidity,
                continentalness,
                erosion,
                ClimateParameter::point(1.1),
                weirdness,
                offset,
            ),
            biome,
        ));
    }
}

// ---------------------------------------------------------------------------
// Nether & End Biome Sources (`MultiNoiseBiomeSourceParameterList.java`, `TheEndBiomeSource.java`)
// ---------------------------------------------------------------------------

pub fn nether_biome_parameters() -> Result<ClimateParameterList<BiomeId>, ClimateError> {
    ClimateParameterList::new(vec![
        (
            ClimateParameterPoint::point(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            BIOME_NETHER_WASTES,
        ),
        (
            ClimateParameterPoint::point(0.0, -0.5, 0.0, 0.0, 0.0, 0.0, 0.0),
            BIOME_SOUL_SAND_VALLEY,
        ),
        (
            ClimateParameterPoint::point(0.4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            BIOME_CRIMSON_FOREST,
        ),
        (
            ClimateParameterPoint::point(0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.375),
            BIOME_WARPED_FOREST,
        ),
        (
            ClimateParameterPoint::point(-0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.175),
            BIOME_BASALT_DELTAS,
        ),
    ])
}

#[inline]
pub fn end_biome_from_erosion(chunk_x: i32, chunk_z: i32, erosion: f64) -> BiomeId {
    let cx = i64::from(chunk_x);
    let cz = i64::from(chunk_z);
    if cx * cx + cz * cz <= 4096 {
        BIOME_THE_END
    } else if erosion > 0.25 {
        BIOME_END_HIGHLANDS
    } else if erosion >= -0.0625 {
        BIOME_END_MIDLANDS
    } else if erosion < -0.21875 {
        BIOME_SMALL_END_ISLANDS
    } else {
        BIOME_END_BARRENS
    }
}

pub fn end_biome_at_quart(
    router: &VanillaNoiseRouter,
    ctx: &mut SamplerContext<'_>,
    quart_x: i32,
    quart_y: i32,
    quart_z: i32,
) -> BiomeId {
    let block_x = quart_to_block(quart_x);
    let block_y = quart_to_block(quart_y);
    let block_z = quart_to_block(quart_z);
    let chunk_x = block_x >> 4;
    let chunk_z = block_z >> 4;
    if i64::from(chunk_x) * i64::from(chunk_x) + i64::from(chunk_z) * i64::from(chunk_z) <= 4096 {
        return BIOME_THE_END;
    }
    let weird_block_x = (chunk_x * 2 + 1) * 8;
    let weird_block_z = (chunk_z * 2 + 1) * 8;
    let erosion =
        f64::from(router.sample_value(ctx, router.erosion, weird_block_x, block_y, weird_block_z));
    end_biome_from_erosion(chunk_x, chunk_z, erosion)
}

#[derive(Debug, Clone)]
pub enum VanillaBiomeSource {
    Overworld(ClimateParameterList<BiomeId>),
    Nether(ClimateParameterList<BiomeId>),
    End,
}

impl VanillaBiomeSource {
    pub fn overworld() -> Result<Self, ClimateError> {
        Ok(Self::Overworld(
            OverworldBiomeBuilder::new().build_parameter_list()?,
        ))
    }

    pub fn nether() -> Result<Self, ClimateError> {
        Ok(Self::Nether(nether_biome_parameters()?))
    }

    pub const fn end() -> Self {
        Self::End
    }

    pub fn biome_at_quart(
        &self,
        router: &VanillaNoiseRouter,
        ctx: &mut SamplerContext<'_>,
        quart_x: i32,
        quart_y: i32,
        quart_z: i32,
    ) -> BiomeId {
        match self {
            Self::Overworld(params) | Self::Nether(params) => {
                let target = ClimateTargetPoint::from_array(
                    router.sample_climate_at_quart(ctx, quart_x, quart_y, quart_z),
                );
                params.find_value(target)
            }
            Self::End => end_biome_at_quart(router, ctx, quart_x, quart_y, quart_z),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_density::DensityError;
    use crate::vanilla_router::NoiseSettingsPreset;

    #[test]
    fn all_67_biomes_have_exact_ids_and_lookup() {
        assert_eq!(VANILLA_BIOMES.len(), BIOME_COUNT);
        for (i, meta) in VANILLA_BIOMES.iter().enumerate() {
            assert_eq!(usize::from(meta.id.0), i);
            assert_eq!(biome_meta(meta.id).map(|m| m.name), Some(meta.name));
            assert_eq!(biome_from_name(meta.name), Some(meta.id));
            if let Some(short) = meta.name.strip_prefix("minecraft:") {
                assert_eq!(biome_from_name(short), Some(meta.id));
            }
        }
        assert_eq!(biome_from_name("minecraft:plains"), Some(BIOME_PLAINS));
        assert_eq!(
            biome_from_name("minecraft:sulfur_caves"),
            Some(BIOME_SULFUR_CAVES)
        );
        assert_eq!(
            biome_from_name("minecraft:nether_wastes"),
            Some(BIOME_NETHER_WASTES)
        );
        assert_eq!(biome_from_name("minecraft:the_end"), Some(BIOME_THE_END));
        assert_eq!(biome_from_name("minecraft:the_void"), Some(BIOME_THE_VOID));
    }

    #[test]
    fn overworld_rtree_matches_brute_force_across_climate_grid() -> Result<(), ClimateError> {
        let list = OverworldBiomeBuilder::new().build_parameter_list()?;
        assert!(list.values().len() > 7000);

        // Verify R-tree matches brute-force search across diverse 6D target points
        // (surfaces, oceans, peaks, valleys, caves, deep dark, sulfur caves).
        let temps = [-0.8_f32, -0.3, 0.0, 0.35, 0.75];
        let hums = [-0.6_f32, 0.0, 0.5, 0.85];
        let conts = [-1.1_f32, -0.6, -0.15, 0.1, 0.6];
        let erosions = [-0.9_f32, -0.3, 0.2, 0.7];
        let depths = [0.0_f32, 0.5, 1.0, 1.1];
        let weirds = [-0.9_f32, -0.65, 0.0, 0.65];

        for &t in &temps {
            for &h in &hums {
                for &c in &conts {
                    for &e in &erosions {
                        for &d in &depths {
                            for &w in &weirds {
                                let target = ClimateTargetPoint::from_floats(t, h, c, e, d, w);
                                let tree_biome = list.find_value(target);
                                let brute_biome = list.find_value_brute_force(target);
                                if tree_biome != brute_biome {
                                    let tree_min_fitness = list
                                        .values()
                                        .iter()
                                        .filter(|&&(_, b)| b == tree_biome)
                                        .map(|&(p, _)| p.fitness(target))
                                        .min();
                                    let brute_min_fitness = list
                                        .values()
                                        .iter()
                                        .filter(|&&(_, b)| b == brute_biome)
                                        .map(|&(p, _)| p.fitness(target))
                                        .min();
                                    assert_eq!(
                                        tree_min_fitness, brute_min_fitness,
                                        "R-tree non-tie mismatch at ({t},{h},{c},{e},{d},{w}): {tree_biome:?} vs {brute_biome:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn nether_and_end_biome_sources_match_canonical_rules() -> Result<(), Box<dyn std::error::Error>>
    {
        let nether_list = nether_biome_parameters().map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            nether_list.find_value(ClimateTargetPoint::from_floats(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0
            )),
            BIOME_NETHER_WASTES
        );
        assert_eq!(
            nether_list.find_value(ClimateTargetPoint::from_floats(
                0.0, -0.5, 0.0, 0.0, 0.0, 0.0
            )),
            BIOME_SOUL_SAND_VALLEY
        );
        assert_eq!(
            nether_list.find_value(ClimateTargetPoint::from_floats(
                0.4, 0.0, 0.0, 0.0, 0.0, 0.0
            )),
            BIOME_CRIMSON_FOREST
        );
        assert_eq!(
            nether_list.find_value(ClimateTargetPoint::from_floats(
                0.0, 0.5, 0.0, 0.0, 0.0, 0.0
            )),
            BIOME_WARPED_FOREST
        );
        assert_eq!(
            nether_list.find_value(ClimateTargetPoint::from_floats(
                -0.5, 0.0, 0.0, 0.0, 0.0, 0.0
            )),
            BIOME_BASALT_DELTAS
        );

        // End ring distance & erosion cutoffs
        assert_eq!(end_biome_from_erosion(0, 0, -1.0), BIOME_THE_END);
        assert_eq!(end_biome_from_erosion(64, 0, -1.0), BIOME_THE_END);
        assert_eq!(end_biome_from_erosion(65, 0, 0.5), BIOME_END_HIGHLANDS);
        assert_eq!(end_biome_from_erosion(65, 0, 0.0), BIOME_END_MIDLANDS);
        assert_eq!(end_biome_from_erosion(65, 0, -0.15), BIOME_END_BARRENS);
        assert_eq!(end_biome_from_erosion(65, 0, -0.5), BIOME_SMALL_END_ISLANDS);

        // Integration check with VanillaNoiseRouter for Overworld, Nether, End
        let mut ctx = SamplerContext::cached();
        let ow_router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 12345)
            .map_err(|e: DensityError| format!("{e:?}"))?;
        let ow_source = VanillaBiomeSource::overworld().map_err(|e| format!("{e:?}"))?;
        let ow_biome = ow_source.biome_at_quart(&ow_router, &mut ctx, 0, 16, 0);
        assert_eq!(
            biome_meta(ow_biome).map(|m| m.dimension),
            Some(BiomeDimension::Overworld)
        );

        let nether_router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Nether, 12345)
            .map_err(|e: DensityError| format!("{e:?}"))?;
        let nether_source = VanillaBiomeSource::nether().map_err(|e| format!("{e:?}"))?;
        let nether_biome = nether_source.biome_at_quart(&nether_router, &mut ctx, 0, 8, 0);
        assert_eq!(
            biome_meta(nether_biome).map(|m| m.dimension),
            Some(BiomeDimension::Nether)
        );

        let end_router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::End, 12345)
            .map_err(|e: DensityError| format!("{e:?}"))?;
        let end_source = VanillaBiomeSource::end();
        assert_eq!(
            end_source.biome_at_quart(&end_router, &mut ctx, 0, 16, 0),
            BIOME_THE_END
        );
        let outer_end = end_source.biome_at_quart(&end_router, &mut ctx, 400, 16, 0);
        assert_eq!(
            biome_meta(outer_end).map(|m| m.dimension),
            Some(BiomeDimension::End)
        );

        Ok(())
    }
}
