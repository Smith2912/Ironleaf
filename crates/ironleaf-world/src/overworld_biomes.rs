//! Full MC 26.3 (`70d65961`) 56-biome Overworld classifier and 4x4x4 wire-quart sampler.
//! Translates `OverworldBiomeBuilder.java` multi-noise climate thresholds onto the
//! existing `NormalOverworldRouterInputs` fields and matches `MULTIPLAYER_EXTRA_BIOMES`
//! zero-based wire IDs `0..=55`.

#![forbid(unsafe_code)]

use ironleaf_model::ChunkPos;

use crate::{
    normal_block_interpolation::InterpolationError,
    normal_surface_preview::{NormalSurfacePreviewError, OverworldBiome},
    overworld_climate::ClimateBuildError,
    overworld_router::{NormalOverworldInput, NormalOverworldRouterInputs},
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::WorkCredits,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FullOverworldBiome {
    Plains = 0,
    SunflowerPlains = 1,
    SnowyPlains = 2,
    IceSpikes = 3,
    Desert = 4,
    Swamp = 5,
    MangroveSwamp = 6,
    Forest = 7,
    FlowerForest = 8,
    BirchForest = 9,
    DappledForest = 10,
    DarkForest = 11,
    PaleGarden = 12,
    OldGrowthBirchForest = 13,
    OldGrowthPineTaiga = 14,
    OldGrowthSpruceTaiga = 15,
    Taiga = 16,
    SnowyTaiga = 17,
    Savanna = 18,
    SavannaPlateau = 19,
    WindsweptHills = 20,
    WindsweptGravellyHills = 21,
    WindsweptForest = 22,
    WindsweptSavanna = 23,
    Jungle = 24,
    SparseJungle = 25,
    BambooJungle = 26,
    Badlands = 27,
    ErodedBadlands = 28,
    WoodedBadlands = 29,
    Meadow = 30,
    CherryGrove = 31,
    Grove = 32,
    SnowySlopes = 33,
    FrozenPeaks = 34,
    JaggedPeaks = 35,
    StonyPeaks = 36,
    River = 37,
    FrozenRiver = 38,
    Beach = 39,
    SnowyBeach = 40,
    StonyShore = 41,
    WarmOcean = 42,
    LukewarmOcean = 43,
    DeepLukewarmOcean = 44,
    Ocean = 45,
    DeepOcean = 46,
    ColdOcean = 47,
    DeepColdOcean = 48,
    FrozenOcean = 49,
    DeepFrozenOcean = 50,
    MushroomFields = 51,
    DripstoneCaves = 52,
    LushCaves = 53,
    DeepDark = 54,
    SulfurCaves = 55,
}

impl FullOverworldBiome {
    pub const fn wire_id(self) -> i32 {
        self as u8 as i32
    }

    pub const fn registry_key(self) -> &'static str {
        match self {
            Self::Plains => "minecraft:plains",
            Self::SunflowerPlains => "minecraft:sunflower_plains",
            Self::SnowyPlains => "minecraft:snowy_plains",
            Self::IceSpikes => "minecraft:ice_spikes",
            Self::Desert => "minecraft:desert",
            Self::Swamp => "minecraft:swamp",
            Self::MangroveSwamp => "minecraft:mangrove_swamp",
            Self::Forest => "minecraft:forest",
            Self::FlowerForest => "minecraft:flower_forest",
            Self::BirchForest => "minecraft:birch_forest",
            Self::DappledForest => "minecraft:dappled_forest",
            Self::DarkForest => "minecraft:dark_forest",
            Self::PaleGarden => "minecraft:pale_garden",
            Self::OldGrowthBirchForest => "minecraft:old_growth_birch_forest",
            Self::OldGrowthPineTaiga => "minecraft:old_growth_pine_taiga",
            Self::OldGrowthSpruceTaiga => "minecraft:old_growth_spruce_taiga",
            Self::Taiga => "minecraft:taiga",
            Self::SnowyTaiga => "minecraft:snowy_taiga",
            Self::Savanna => "minecraft:savanna",
            Self::SavannaPlateau => "minecraft:savanna_plateau",
            Self::WindsweptHills => "minecraft:windswept_hills",
            Self::WindsweptGravellyHills => "minecraft:windswept_gravelly_hills",
            Self::WindsweptForest => "minecraft:windswept_forest",
            Self::WindsweptSavanna => "minecraft:windswept_savanna",
            Self::Jungle => "minecraft:jungle",
            Self::SparseJungle => "minecraft:sparse_jungle",
            Self::BambooJungle => "minecraft:bamboo_jungle",
            Self::Badlands => "minecraft:badlands",
            Self::ErodedBadlands => "minecraft:eroded_badlands",
            Self::WoodedBadlands => "minecraft:wooded_badlands",
            Self::Meadow => "minecraft:meadow",
            Self::CherryGrove => "minecraft:cherry_grove",
            Self::Grove => "minecraft:grove",
            Self::SnowySlopes => "minecraft:snowy_slopes",
            Self::FrozenPeaks => "minecraft:frozen_peaks",
            Self::JaggedPeaks => "minecraft:jagged_peaks",
            Self::StonyPeaks => "minecraft:stony_peaks",
            Self::River => "minecraft:river",
            Self::FrozenRiver => "minecraft:frozen_river",
            Self::Beach => "minecraft:beach",
            Self::SnowyBeach => "minecraft:snowy_beach",
            Self::StonyShore => "minecraft:stony_shore",
            Self::WarmOcean => "minecraft:warm_ocean",
            Self::LukewarmOcean => "minecraft:lukewarm_ocean",
            Self::DeepLukewarmOcean => "minecraft:deep_lukewarm_ocean",
            Self::Ocean => "minecraft:ocean",
            Self::DeepOcean => "minecraft:deep_ocean",
            Self::ColdOcean => "minecraft:cold_ocean",
            Self::DeepColdOcean => "minecraft:deep_cold_ocean",
            Self::FrozenOcean => "minecraft:frozen_ocean",
            Self::DeepFrozenOcean => "minecraft:deep_frozen_ocean",
            Self::MushroomFields => "minecraft:mushroom_fields",
            Self::DripstoneCaves => "minecraft:dripstone_caves",
            Self::LushCaves => "minecraft:lush_caves",
            Self::DeepDark => "minecraft:deep_dark",
            Self::SulfurCaves => "minecraft:sulfur_caves",
        }
    }

    pub const fn is_ocean(self) -> bool {
        matches!(
            self,
            Self::WarmOcean
                | Self::LukewarmOcean
                | Self::DeepLukewarmOcean
                | Self::Ocean
                | Self::DeepOcean
                | Self::ColdOcean
                | Self::DeepColdOcean
                | Self::FrozenOcean
                | Self::DeepFrozenOcean
        )
    }

    pub const fn is_river(self) -> bool {
        matches!(self, Self::River | Self::FrozenRiver)
    }

    pub const fn is_frozen(self) -> bool {
        matches!(
            self,
            Self::SnowyPlains
                | Self::IceSpikes
                | Self::SnowyTaiga
                | Self::Grove
                | Self::SnowySlopes
                | Self::FrozenPeaks
                | Self::JaggedPeaks
                | Self::FrozenRiver
                | Self::SnowyBeach
                | Self::FrozenOcean
                | Self::DeepFrozenOcean
        )
    }

    pub const fn is_dry_snowy(self) -> bool {
        matches!(
            self,
            Self::SnowyPlains | Self::SnowyTaiga | Self::SnowyBeach
        )
    }

    pub const fn is_cold_or_deep_ocean(self) -> bool {
        matches!(
            self,
            Self::DeepOcean
                | Self::ColdOcean
                | Self::DeepColdOcean
                | Self::FrozenOcean
                | Self::DeepFrozenOcean
        )
    }

    pub const fn is_arid(self) -> bool {
        matches!(
            self,
            Self::Desert | Self::Badlands | Self::ErodedBadlands | Self::WoodedBadlands
        )
    }

    pub const fn is_mountain(self) -> bool {
        matches!(
            self,
            Self::WindsweptHills
                | Self::WindsweptGravellyHills
                | Self::WindsweptForest
                | Self::SnowySlopes
                | Self::FrozenPeaks
                | Self::JaggedPeaks
                | Self::StonyPeaks
                | Self::StonyShore
        )
    }

    pub const fn to_legacy_biome(self) -> OverworldBiome {
        match self {
            Self::Forest
            | Self::FlowerForest
            | Self::BirchForest
            | Self::DappledForest
            | Self::DarkForest
            | Self::PaleGarden
            | Self::OldGrowthBirchForest
            | Self::OldGrowthPineTaiga
            | Self::OldGrowthSpruceTaiga
            | Self::Taiga
            | Self::SnowyTaiga
            | Self::Jungle
            | Self::SparseJungle
            | Self::BambooJungle
            | Self::Grove => OverworldBiome::Forest,
            Self::WindsweptHills
            | Self::WindsweptGravellyHills
            | Self::WindsweptForest
            | Self::SnowySlopes
            | Self::FrozenPeaks
            | Self::JaggedPeaks
            | Self::StonyPeaks
            | Self::StonyShore => OverworldBiome::RockyPeaks,
            Self::Meadow | Self::CherryGrove => OverworldBiome::Meadow,
            _ => OverworldBiome::Plains,
        }
    }
}

const OCEANS: [[FullOverworldBiome; 5]; 2] = [
    [
        FullOverworldBiome::DeepFrozenOcean,
        FullOverworldBiome::DeepColdOcean,
        FullOverworldBiome::DeepOcean,
        FullOverworldBiome::DeepLukewarmOcean,
        FullOverworldBiome::WarmOcean,
    ],
    [
        FullOverworldBiome::FrozenOcean,
        FullOverworldBiome::ColdOcean,
        FullOverworldBiome::Ocean,
        FullOverworldBiome::LukewarmOcean,
        FullOverworldBiome::WarmOcean,
    ],
];

const MIDDLE_BIOMES: [[FullOverworldBiome; 5]; 5] = [
    [
        FullOverworldBiome::SnowyPlains,
        FullOverworldBiome::SnowyPlains,
        FullOverworldBiome::SnowyPlains,
        FullOverworldBiome::SnowyTaiga,
        FullOverworldBiome::Taiga,
    ],
    [
        FullOverworldBiome::Plains,
        FullOverworldBiome::Plains,
        FullOverworldBiome::Forest,
        FullOverworldBiome::Taiga,
        FullOverworldBiome::OldGrowthSpruceTaiga,
    ],
    [
        FullOverworldBiome::FlowerForest,
        FullOverworldBiome::Plains,
        FullOverworldBiome::Forest,
        FullOverworldBiome::BirchForest,
        FullOverworldBiome::DarkForest,
    ],
    [
        FullOverworldBiome::Savanna,
        FullOverworldBiome::Savanna,
        FullOverworldBiome::Forest,
        FullOverworldBiome::Jungle,
        FullOverworldBiome::Jungle,
    ],
    [
        FullOverworldBiome::Desert,
        FullOverworldBiome::Desert,
        FullOverworldBiome::Desert,
        FullOverworldBiome::Desert,
        FullOverworldBiome::Desert,
    ],
];

const MIDDLE_BIOMES_VARIANT: [[Option<FullOverworldBiome>; 5]; 5] = [
    [
        Some(FullOverworldBiome::IceSpikes),
        None,
        Some(FullOverworldBiome::SnowyTaiga),
        None,
        None,
    ],
    [
        Some(FullOverworldBiome::DappledForest),
        None,
        None,
        None,
        Some(FullOverworldBiome::OldGrowthPineTaiga),
    ],
    [
        Some(FullOverworldBiome::SunflowerPlains),
        None,
        None,
        Some(FullOverworldBiome::OldGrowthBirchForest),
        None,
    ],
    [
        None,
        None,
        Some(FullOverworldBiome::Plains),
        Some(FullOverworldBiome::SparseJungle),
        Some(FullOverworldBiome::BambooJungle),
    ],
    [None, None, None, None, None],
];

const PLATEAU_BIOMES: [[FullOverworldBiome; 5]; 5] = [
    [
        FullOverworldBiome::SnowyPlains,
        FullOverworldBiome::SnowyPlains,
        FullOverworldBiome::SnowyPlains,
        FullOverworldBiome::SnowyTaiga,
        FullOverworldBiome::SnowyTaiga,
    ],
    [
        FullOverworldBiome::Meadow,
        FullOverworldBiome::Meadow,
        FullOverworldBiome::Forest,
        FullOverworldBiome::Taiga,
        FullOverworldBiome::OldGrowthSpruceTaiga,
    ],
    [
        FullOverworldBiome::Meadow,
        FullOverworldBiome::Meadow,
        FullOverworldBiome::Meadow,
        FullOverworldBiome::Meadow,
        FullOverworldBiome::PaleGarden,
    ],
    [
        FullOverworldBiome::SavannaPlateau,
        FullOverworldBiome::SavannaPlateau,
        FullOverworldBiome::Forest,
        FullOverworldBiome::Forest,
        FullOverworldBiome::Jungle,
    ],
    [
        FullOverworldBiome::Badlands,
        FullOverworldBiome::Badlands,
        FullOverworldBiome::Badlands,
        FullOverworldBiome::WoodedBadlands,
        FullOverworldBiome::WoodedBadlands,
    ],
];

const PLATEAU_BIOMES_VARIANT: [[Option<FullOverworldBiome>; 5]; 5] = [
    [Some(FullOverworldBiome::IceSpikes), None, None, None, None],
    [
        Some(FullOverworldBiome::CherryGrove),
        None,
        Some(FullOverworldBiome::Meadow),
        Some(FullOverworldBiome::Meadow),
        Some(FullOverworldBiome::OldGrowthPineTaiga),
    ],
    [
        Some(FullOverworldBiome::CherryGrove),
        Some(FullOverworldBiome::CherryGrove),
        Some(FullOverworldBiome::Forest),
        Some(FullOverworldBiome::BirchForest),
        None,
    ],
    [None, None, None, None, None],
    [
        Some(FullOverworldBiome::ErodedBadlands),
        Some(FullOverworldBiome::ErodedBadlands),
        None,
        None,
        None,
    ],
];

const SHATTERED_BIOMES: [[Option<FullOverworldBiome>; 5]; 5] = [
    [
        Some(FullOverworldBiome::WindsweptGravellyHills),
        Some(FullOverworldBiome::WindsweptGravellyHills),
        Some(FullOverworldBiome::WindsweptHills),
        Some(FullOverworldBiome::WindsweptForest),
        Some(FullOverworldBiome::WindsweptForest),
    ],
    [
        Some(FullOverworldBiome::WindsweptGravellyHills),
        Some(FullOverworldBiome::WindsweptGravellyHills),
        Some(FullOverworldBiome::WindsweptHills),
        Some(FullOverworldBiome::WindsweptForest),
        Some(FullOverworldBiome::WindsweptForest),
    ],
    [
        Some(FullOverworldBiome::WindsweptHills),
        Some(FullOverworldBiome::WindsweptHills),
        Some(FullOverworldBiome::WindsweptHills),
        Some(FullOverworldBiome::WindsweptForest),
        Some(FullOverworldBiome::WindsweptForest),
    ],
    [None, None, None, None, None],
    [None, None, None, None, None],
];

#[inline]
fn temp_index(t: f32) -> usize {
    if t < -0.45 {
        0
    } else if t < -0.15 {
        1
    } else if t < 0.2 {
        2
    } else if t < 0.55 {
        3
    } else {
        4
    }
}

#[inline]
fn hum_index(h: f32) -> usize {
    if h < -0.35 {
        0
    } else if h < -0.1 {
        1
    } else if h < 0.1 {
        2
    } else if h < 0.3 {
        3
    } else {
        4
    }
}

#[inline]
fn erosion_index(e: f32) -> usize {
    if e < -0.78 {
        0
    } else if e < -0.375 {
        1
    } else if e < -0.2225 {
        2
    } else if e < 0.05 {
        3
    } else if e < 0.45 {
        4
    } else if e < 0.55 {
        5
    } else {
        6
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContinentBand {
    Coast,
    NearInland,
    MidInland,
    FarInland,
}

#[inline]
fn pick_middle(t: usize, h: usize, weirdness_neg: bool) -> FullOverworldBiome {
    if weirdness_neg {
        MIDDLE_BIOMES[t][h]
    } else {
        MIDDLE_BIOMES_VARIANT[t][h].unwrap_or(MIDDLE_BIOMES[t][h])
    }
}

#[inline]
fn pick_badlands(h: usize, weirdness_neg: bool) -> FullOverworldBiome {
    if h < 2 {
        if weirdness_neg {
            FullOverworldBiome::Badlands
        } else {
            FullOverworldBiome::ErodedBadlands
        }
    } else if h < 3 {
        FullOverworldBiome::Badlands
    } else {
        FullOverworldBiome::WoodedBadlands
    }
}

#[inline]
fn pick_middle_or_badlands(t: usize, h: usize, weirdness_neg: bool) -> FullOverworldBiome {
    if t == 4 {
        pick_badlands(h, weirdness_neg)
    } else {
        pick_middle(t, h, weirdness_neg)
    }
}

#[inline]
fn pick_plateau(t: usize, h: usize, weirdness_neg: bool) -> FullOverworldBiome {
    if !weirdness_neg && let Some(variant) = PLATEAU_BIOMES_VARIANT[t][h] {
        return variant;
    }
    PLATEAU_BIOMES[t][h]
}

#[inline]
fn pick_slope(t: usize, h: usize, weirdness_neg: bool) -> FullOverworldBiome {
    if t >= 3 {
        pick_plateau(t, h, weirdness_neg)
    } else if h <= 1 {
        FullOverworldBiome::SnowySlopes
    } else {
        FullOverworldBiome::Grove
    }
}

#[inline]
fn pick_middle_or_badlands_or_slope(t: usize, h: usize, weirdness_neg: bool) -> FullOverworldBiome {
    if t == 0 {
        pick_slope(t, h, weirdness_neg)
    } else {
        pick_middle_or_badlands(t, h, weirdness_neg)
    }
}

#[inline]
fn pick_peak(t: usize, h: usize, weirdness_neg: bool) -> FullOverworldBiome {
    if t <= 2 {
        if weirdness_neg {
            FullOverworldBiome::JaggedPeaks
        } else {
            FullOverworldBiome::FrozenPeaks
        }
    } else if t == 3 {
        FullOverworldBiome::StonyPeaks
    } else {
        pick_badlands(h, weirdness_neg)
    }
}

#[inline]
fn pick_shattered(t: usize, h: usize, weirdness_neg: bool) -> FullOverworldBiome {
    SHATTERED_BIOMES[t][h].unwrap_or_else(|| pick_middle(t, h, weirdness_neg))
}

#[inline]
fn maybe_windswept_savanna(
    t: usize,
    h: usize,
    weirdness_neg: bool,
    underlying: FullOverworldBiome,
) -> FullOverworldBiome {
    if t > 1 && h < 4 && !weirdness_neg {
        FullOverworldBiome::WindsweptSavanna
    } else {
        underlying
    }
}

#[inline]
fn pick_beach(t: usize) -> FullOverworldBiome {
    if t == 0 {
        FullOverworldBiome::SnowyBeach
    } else if t == 4 {
        FullOverworldBiome::Desert
    } else {
        FullOverworldBiome::Beach
    }
}

#[inline]
fn pick_shattered_coast(t: usize, h: usize, weirdness_neg: bool) -> FullOverworldBiome {
    let base = if weirdness_neg {
        pick_beach(t)
    } else {
        pick_middle(t, h, false)
    };
    maybe_windswept_savanna(t, h, weirdness_neg, base)
}

#[inline]
fn pick_swamp(t: usize) -> Option<FullOverworldBiome> {
    if (1..=2).contains(&t) {
        Some(FullOverworldBiome::Swamp)
    } else if (3..=4).contains(&t) {
        Some(FullOverworldBiome::MangroveSwamp)
    } else {
        None
    }
}

/// Classify the surface Overworld biome from MC 26.3 5D multi-noise coordinates.
pub fn classify_overworld_surface_biome(
    temperature: f32,
    humidity: f32,
    continents: f32,
    erosion: f32,
    weirdness: f32,
) -> FullOverworldBiome {
    let t = temp_index(temperature);
    let h = hum_index(humidity);

    if continents < -1.05 {
        return FullOverworldBiome::MushroomFields;
    }
    if continents < -0.455 {
        return OCEANS[0][t];
    }
    if continents < -0.19 {
        return OCEANS[1][t];
    }

    let c = if continents < -0.11 {
        ContinentBand::Coast
    } else if continents < 0.03 {
        ContinentBand::NearInland
    } else if continents < 0.3 {
        ContinentBand::MidInland
    } else {
        ContinentBand::FarInland
    };

    let e = erosion_index(erosion);
    let neg = weirdness < 0.0;
    let w = weirdness.abs();
    let river = if t == 0 {
        FullOverworldBiome::FrozenRiver
    } else {
        FullOverworldBiome::River
    };

    if w < 0.05 {
        return match (c, e) {
            (ContinentBand::Coast, 0..=1) => {
                if neg {
                    FullOverworldBiome::StonyShore
                } else {
                    river
                }
            }
            (ContinentBand::NearInland, 0..=1) => river,
            (_, 0..=1) => pick_middle_or_badlands(t, h, neg),
            (_, 2..=5) => river,
            (ContinentBand::Coast, 6) => river,
            (_, 6) => pick_swamp(t).unwrap_or(river),
            _ => river,
        };
    }

    if w < 0.26666668 {
        return match (c, e) {
            (ContinentBand::Coast, 0..=2) => FullOverworldBiome::StonyShore,
            (ContinentBand::Coast, 3..=4 | 6) => pick_beach(t),
            (ContinentBand::Coast, 5) => pick_shattered_coast(t, h, neg),
            (_, 6) => pick_swamp(t).unwrap_or_else(|| pick_middle(t, h, neg)),
            (ContinentBand::NearInland, 0 | 1) => pick_middle_or_badlands(t, h, neg),
            (_, 0 | 1) => pick_middle_or_badlands_or_slope(t, h, neg),
            (ContinentBand::NearInland, 2 | 3) => pick_middle(t, h, neg),
            (_, 2 | 3) => pick_middle_or_badlands(t, h, neg),
            (_, 4) => pick_middle(t, h, neg),
            (ContinentBand::NearInland, 5) => {
                maybe_windswept_savanna(t, h, neg, pick_middle(t, h, neg))
            }
            (_, 5) => pick_middle(t, h, neg),
            _ => pick_middle(t, h, neg),
        };
    }

    if w < 0.4 || w >= 0.93333334 {
        return match (c, e) {
            (ContinentBand::Coast, 0..=2) => FullOverworldBiome::StonyShore,
            (ContinentBand::Coast, 4) => {
                if neg {
                    pick_beach(t)
                } else {
                    pick_middle(t, h, neg)
                }
            }
            (ContinentBand::Coast, 5) => pick_shattered_coast(t, h, neg),
            (ContinentBand::Coast, 6) => {
                if neg {
                    pick_beach(t)
                } else {
                    pick_middle(t, h, neg)
                }
            }
            (_, 6) => pick_swamp(t).unwrap_or_else(|| pick_middle(t, h, neg)),
            (_, 0) => pick_slope(t, h, neg),
            (ContinentBand::FarInland, 1) => {
                if t == 0 {
                    pick_slope(t, h, neg)
                } else {
                    pick_plateau(t, h, neg)
                }
            }
            (_, 1) => pick_middle_or_badlands_or_slope(t, h, neg),
            (ContinentBand::NearInland, 2) => pick_middle(t, h, neg),
            (ContinentBand::MidInland, 2) => pick_middle_or_badlands(t, h, neg),
            (ContinentBand::FarInland, 2) => pick_plateau(t, h, neg),
            (ContinentBand::NearInland, 3) => pick_middle(t, h, neg),
            (ContinentBand::Coast, 3) => pick_middle(t, h, neg),
            (_, 3) => pick_middle_or_badlands(t, h, neg),
            (_, 4) => pick_middle(t, h, neg),
            (ContinentBand::NearInland, 5) => {
                maybe_windswept_savanna(t, h, neg, pick_middle(t, h, neg))
            }
            (_, 5) => pick_shattered(t, h, neg),
            _ => pick_middle(t, h, neg),
        };
    }

    if !(0.56666666..0.7666667).contains(&w) {
        // addHighSlice
        return match (c, e) {
            (ContinentBand::Coast, 0..=1) => pick_middle(t, h, neg),
            (ContinentBand::NearInland, 0) => pick_slope(t, h, neg),
            (_, 0) => pick_peak(t, h, neg),
            (ContinentBand::NearInland, 1) => pick_middle_or_badlands_or_slope(t, h, neg),
            (_, 1) => pick_slope(t, h, neg),
            (ContinentBand::Coast | ContinentBand::NearInland, 2..=3) => pick_middle(t, h, neg),
            (_, 2) => pick_plateau(t, h, neg),
            (ContinentBand::MidInland, 3) => pick_middle_or_badlands(t, h, neg),
            (ContinentBand::FarInland, 3) => pick_plateau(t, h, neg),
            (_, 4) => pick_middle(t, h, neg),
            (ContinentBand::Coast | ContinentBand::NearInland, 5) => {
                maybe_windswept_savanna(t, h, neg, pick_middle(t, h, neg))
            }
            (_, 5) => pick_shattered(t, h, neg),
            _ => pick_middle(t, h, neg),
        };
    }

    // addPeaks
    match (c, e) {
        (_, 0) => pick_peak(t, h, neg),
        (ContinentBand::Coast | ContinentBand::NearInland, 1) => {
            pick_middle_or_badlands_or_slope(t, h, neg)
        }
        (_, 1) => pick_peak(t, h, neg),
        (ContinentBand::Coast | ContinentBand::NearInland, 2..=3) => pick_middle(t, h, neg),
        (_, 2) => pick_plateau(t, h, neg),
        (ContinentBand::MidInland, 3) => pick_middle_or_badlands(t, h, neg),
        (ContinentBand::FarInland, 3) => pick_plateau(t, h, neg),
        (_, 4) => pick_middle(t, h, neg),
        (ContinentBand::Coast | ContinentBand::NearInland, 5) => {
            maybe_windswept_savanna(t, h, neg, pick_shattered(t, h, neg))
        }
        (_, 5) => pick_shattered(t, h, neg),
        _ => pick_middle(t, h, neg),
    }
}

/// Classify underground/cave biomes for a vertical quart at `y`.
pub const fn classify_overworld_cave_biome(
    surface: FullOverworldBiome,
    y: i32,
    humidity: f32,
    continents: f32,
    erosion: f32,
    weirdness: f32,
) -> FullOverworldBiome {
    if y < -16 && erosion < -0.225 {
        FullOverworldBiome::DeepDark
    } else if y < 40 && humidity > 0.7 {
        FullOverworldBiome::LushCaves
    } else if y < 40 && continents > 0.8 {
        FullOverworldBiome::DripstoneCaves
    } else if y < 40
        && continents >= -0.19
        && continents <= 0.55
        && erosion > 0.45
        && weirdness < -0.85
    {
        FullOverworldBiome::SulfurCaves
    } else {
        surface
    }
}

/// Precomputed 4x4 surface biomes + 24x64 wire-encoded quart biome IDs for one chunk.
#[derive(Debug, Clone)]
pub struct ChunkBiomeGrid {
    pub surface: [FullOverworldBiome; 16],
    pub has_deep_dark: bool,
    pub wire_sections: [[i32; 64]; 24],
}

impl ChunkBiomeGrid {
    #[inline]
    pub fn surface_at(&self, lx: u8, lz: u8) -> FullOverworldBiome {
        let qx = (usize::from(lx) >> 2).min(3);
        let qz = (usize::from(lz) >> 2).min(3);
        self.surface[qz * 4 + qx]
    }

    #[inline]
    pub fn biome_wire_id_at(&self, lx: u8, y: i32, lz: u8) -> i32 {
        let sec = ((y + 64) >> 4).clamp(0, 23) as usize;
        let qy = (((y + 64) & 15) >> 2).clamp(0, 3) as usize;
        let qx = (usize::from(lx) >> 2).min(3);
        let qz = (usize::from(lz) >> 2).min(3);
        self.wire_sections[sec][(qy * 4 + qz) * 4 + qx]
    }
}

/// Samples all 5 Overworld climate fields once per 4x4 quart column for fast chunk biome classification.
#[derive(Debug)]
pub struct OverworldBiomeSampler {
    router: NormalOverworldRouterInputs,
}

impl OverworldBiomeSampler {
    pub fn new(seed: i64) -> Result<Self, ClimateBuildError> {
        Ok(Self {
            router: NormalOverworldRouterInputs::new(seed)?,
        })
    }

    pub fn sample_chunk(
        &mut self,
        position: ChunkPos,
    ) -> Result<ChunkBiomeGrid, NormalSurfacePreviewError> {
        let base_x = position
            .x
            .checked_mul(16)
            .ok_or(NormalSurfacePreviewError::Interpolation(
                InterpolationError::CoordinateOverflow,
            ))?;
        let base_z = position
            .z
            .checked_mul(16)
            .ok_or(NormalSurfacePreviewError::Interpolation(
                InterpolationError::CoordinateOverflow,
            ))?;
        base_x
            .checked_add(15)
            .ok_or(NormalSurfacePreviewError::Interpolation(
                InterpolationError::CoordinateOverflow,
            ))?;
        base_z
            .checked_add(15)
            .ok_or(NormalSurfacePreviewError::Interpolation(
                InterpolationError::CoordinateOverflow,
            ))?;

        let temp = self.sample_2d_quarts(NormalOverworldInput::Temperature, base_x, base_z)?;
        let hum = self.sample_2d_quarts(NormalOverworldInput::Vegetation, base_x, base_z)?;
        let cont = self.sample_2d_quarts(NormalOverworldInput::Continents, base_x, base_z)?;
        let eros = self.sample_2d_quarts(NormalOverworldInput::Erosion, base_x, base_z)?;
        let weird = self.sample_2d_quarts(NormalOverworldInput::Ridges, base_x, base_z)?;

        let mut surface = [FullOverworldBiome::Plains; 16];
        for i in 0..16 {
            surface[i] =
                classify_overworld_surface_biome(temp[i], hum[i], cont[i], eros[i], weird[i]);
        }

        let mut has_deep_dark = false;
        let mut wire_sections = [[0_i32; 64]; 24];
        for (sec_idx, section) in wire_sections.iter_mut().enumerate() {
            let sec_base_y = -64 + (sec_idx as i32) * 16;
            let mut palette = [-1_i32; 8];
            let mut palette_len = 0_usize;
            for qy in 0..4 {
                let y = sec_base_y + (qy as i32) * 4 + 2;
                for qz in 0..4 {
                    for qx in 0..4 {
                        let col = qz * 4 + qx;
                        let biome = classify_overworld_cave_biome(
                            surface[col],
                            y,
                            hum[col],
                            cont[col],
                            eros[col],
                            weird[col],
                        );
                        if biome == FullOverworldBiome::DeepDark {
                            has_deep_dark = true;
                        }
                        let mut id = biome.wire_id();
                        if !palette[..palette_len].contains(&id) {
                            if palette_len < 8 {
                                palette[palette_len] = id;
                                palette_len += 1;
                            } else {
                                // `encode_biome_palette` admits at most 8 distinct IDs per section.
                                id = palette[0];
                            }
                        }
                        section[(qy * 4 + qz) * 4 + qx] = id;
                    }
                }
            }
        }

        Ok(ChunkBiomeGrid {
            surface,
            has_deep_dark,
            wire_sections,
        })
    }

    fn sample_2d_quarts(
        &mut self,
        field: NormalOverworldInput,
        base_x: i32,
        base_z: i32,
    ) -> Result<[f32; 16], NormalSurfacePreviewError> {
        let mut credits = WorkCredits {
            resource_hashes: 32,
            construction: ConstructionCredits {
                parent_draws: 512,
                child_draws: 131_072,
                named_hashes: 1024,
            },
        };
        let mut bound = self
            .router
            .bind(field, &mut credits)
            .map_err(NormalSurfacePreviewError::ScalarDensity)?;
        let mut values = [0.0_f32; 16];
        for qz in 0..4 {
            let wz = base_z + (qz as i32) * 4 + 2;
            for qx in 0..4 {
                let wx = base_x + (qx as i32) * 4 + 2;
                let sample = bound
                    .sample([wx, 64, wz], 5)
                    .map_err(NormalSurfacePreviewError::ScalarDensity)?;
                values[qz * 4 + qx] = sample.value;
            }
        }
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_classifier_covers_all_climate_slices_and_caves() {
        assert_eq!(
            classify_overworld_surface_biome(0.0, 0.0, -1.1, 0.0, 0.2),
            FullOverworldBiome::MushroomFields
        );
        assert_eq!(
            classify_overworld_surface_biome(-0.6, 0.0, -0.7, 0.0, 0.2),
            FullOverworldBiome::DeepFrozenOcean
        );
        assert_eq!(
            classify_overworld_surface_biome(0.7, -0.5, 0.1, 0.2, -0.2),
            FullOverworldBiome::Desert
        );
        assert_eq!(
            classify_overworld_surface_biome(0.7, -0.5, 0.4, -0.1, 0.2),
            FullOverworldBiome::ErodedBadlands
        );
        assert_eq!(
            classify_overworld_surface_biome(-0.6, 0.0, 0.2, -0.9, 0.65),
            FullOverworldBiome::FrozenPeaks
        );
        assert_eq!(
            classify_overworld_surface_biome(0.0, 0.0, 0.1, 0.2, 0.01),
            FullOverworldBiome::River
        );
        assert_eq!(
            classify_overworld_surface_biome(0.0, 0.0, 0.1, 0.7, 0.2),
            FullOverworldBiome::Swamp
        );
        assert_eq!(
            classify_overworld_cave_biome(FullOverworldBiome::Plains, -32, 0.0, 0.0, -0.5, 0.0),
            FullOverworldBiome::DeepDark
        );
        assert_eq!(
            classify_overworld_cave_biome(FullOverworldBiome::Plains, 10, 0.8, 0.0, 0.0, 0.0),
            FullOverworldBiome::LushCaves
        );
        assert_eq!(
            classify_overworld_cave_biome(FullOverworldBiome::Plains, 10, 0.0, 0.9, 0.0, 0.0),
            FullOverworldBiome::DripstoneCaves
        );
    }

    #[test]
    fn biome_sampler_is_deterministic_and_bounded_per_section() -> Result<(), String> {
        let mut s1 = OverworldBiomeSampler::new(0).map_err(|e| format!("{e:?}"))?;
        let mut s2 = OverworldBiomeSampler::new(0).map_err(|e| format!("{e:?}"))?;
        let pos = ChunkPos { x: 12, z: -7 };
        let g1 = s1.sample_chunk(pos).map_err(|e| format!("{e:?}"))?;
        let g2 = s2.sample_chunk(pos).map_err(|e| format!("{e:?}"))?;
        assert_eq!(g1.surface, g2.surface);
        assert_eq!(g1.wire_sections, g2.wire_sections);
        for section in &g1.wire_sections {
            let mut uniq = Vec::new();
            for &id in section {
                assert!((0..=55).contains(&id));
                if !uniq.contains(&id) {
                    uniq.push(id);
                }
            }
            assert!(uniq.len() <= 8);
        }
        Ok(())
    }
}
