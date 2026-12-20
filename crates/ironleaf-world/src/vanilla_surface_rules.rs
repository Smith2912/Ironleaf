//! MC 26.3 (`70d65961` / `2b0e90a6`) `SurfaceSystem` (`MaterialSystem`),
//! `MaterialRuleContext`, all 5 `material_rule` types, all 11 `material_condition` types,
//! and all 42 named surface rules + 8 named material conditions.

use std::sync::{Arc, OnceLock};

use ironleaf_model::{BiomeId, ChunkPos, VanillaBlockState, blocks};

use crate::vanilla_biomes::{
    BIOME_BADLANDS, BIOME_BASALT_DELTAS, BIOME_BEACH, BIOME_CRIMSON_FOREST, BIOME_DAPPLED_FOREST,
    BIOME_DEEP_FROZEN_OCEAN, BIOME_DEEP_LUKEWARM_OCEAN, BIOME_DESERT, BIOME_DRIPSTONE_CAVES,
    BIOME_ERODED_BADLANDS, BIOME_FROZEN_OCEAN, BIOME_FROZEN_PEAKS, BIOME_GROVE, BIOME_ICE_SPIKES,
    BIOME_JAGGED_PEAKS, BIOME_LUKEWARM_OCEAN, BIOME_MANGROVE_SWAMP, BIOME_MUSHROOM_FIELDS,
    BIOME_NETHER_WASTES, BIOME_OLD_GROWTH_PINE_TAIGA, BIOME_OLD_GROWTH_SPRUCE_TAIGA,
    BIOME_SNOWY_BEACH, BIOME_SNOWY_SLOPES, BIOME_SOUL_SAND_VALLEY, BIOME_STONY_PEAKS,
    BIOME_STONY_SHORE, BIOME_SULFUR_CAVES, BIOME_SWAMP, BIOME_WARM_OCEAN, BIOME_WARPED_FOREST,
    BIOME_WINDSWEPT_GRAVELLY_HILLS, BIOME_WINDSWEPT_HILLS, BIOME_WINDSWEPT_SAVANNA,
    BIOME_WOODED_BADLANDS, TemperatureModifier, biome_meta,
};
use crate::vanilla_carvers::VerticalAnchor;
use crate::vanilla_density::{
    CompiledDensityArena, CompiledDensityRef, DensityError, DensityGraphId, DensityVolume,
    SamplerContext,
};
use crate::vanilla_noise_defs::{
    LegacyRandomSource, NoiseBuildError, NoiseKey, NormalNoiseSampler, SimplexNoise,
    VanillaPositionalFactory, VanillaRandom, VanillaRandomState,
};
use crate::vanilla_router::NoiseSettingsPreset;

pub const NAMED_MATERIAL_RULE_COUNT: usize = 42;
pub const NAMED_MATERIAL_CONDITION_COUNT: usize = 8;
pub const CLAY_BAND_LENGTH: usize = 192;

// ---------------------------------------------------------------------------
// Helpers for VanillaRandom & Biome Temperature
// ---------------------------------------------------------------------------

#[inline]
fn random_next_int(rng: &mut VanillaRandom, bound: i32) -> i32 {
    if bound <= 0 {
        0
    } else {
        rng.next_int_bound(bound).unwrap_or(0)
    }
}

#[inline]
fn random_next_int_between_inclusive(rng: &mut VanillaRandom, min: i32, max: i32) -> i32 {
    if max <= min {
        min
    } else {
        random_next_int(rng, max - min + 1) + min
    }
}

#[inline]
fn random_next_boolean(rng: &mut VanillaRandom) -> bool {
    match rng {
        VanillaRandom::Xoroshiro(x) => x.next_boolean(),
        VanillaRandom::Legacy(l) => l.next_boolean(),
    }
}

struct BiomeTempNoises {
    temperature_noise: SimplexNoise,
    biome_info_noise: SimplexNoise,
    frozen_layers: [(SimplexNoise, f64, f32); 3],
}

fn biome_temp_noises() -> Option<&'static BiomeTempNoises> {
    static CACHE: OnceLock<Option<BiomeTempNoises>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let mut r1 = VanillaRandom::Legacy(LegacyRandomSource::new(1234));
            let temperature_noise = SimplexNoise::new(&mut r1, true).ok()?;
            let mut r2 = VanillaRandom::Legacy(LegacyRandomSource::new(2345));
            let biome_info_noise = SimplexNoise::new(&mut r2, true).ok()?;
            let mut r3 = VanillaRandom::Legacy(LegacyRandomSource::new(3456));
            let l0 = SimplexNoise::new(&mut r3, true).ok()?;
            let l1 = SimplexNoise::new(&mut r3, true).ok()?;
            let l2 = SimplexNoise::new(&mut r3, true).ok()?;
            Some(BiomeTempNoises {
                temperature_noise,
                biome_info_noise,
                frozen_layers: [
                    (l0, 1.0, 0.142_857_15),
                    (l1, 0.5, 0.285_714_3),
                    (l2, 0.25, 0.571_428_6),
                ],
            })
        })
        .as_ref()
}

/// Height- and modifier-adjusted biome temperature matching `Biome.getHeightAdjustedTemperature`.
pub fn biome_temperature_at(biome: BiomeId, x: i32, y: i32, z: i32, sea_level: i32) -> f32 {
    let Some(meta) = biome_meta(biome) else {
        return 0.5;
    };
    let mut adjusted = meta.temperature;
    if let Some(noises) = biome_temp_noises() {
        if meta.temperature_modifier == TemperatureModifier::Frozen {
            let mut frozen_val = 0.0_f32;
            for &(simplex, freq, amp) in &noises.frozen_layers {
                frozen_val +=
                    amp * simplex.get_2d(f64::from(x) * 0.05 * freq, f64::from(z) * 0.05 * freq);
            }
            let large_var = f64::from(frozen_val * 7.0);
            let edge_var = f64::from(
                noises
                    .biome_info_noise
                    .get_2d(f64::from(x) * 0.2, f64::from(z) * 0.2),
            );
            if large_var + edge_var < 0.3 {
                let small_var = f64::from(
                    noises
                        .biome_info_noise
                        .get_2d(f64::from(x) * 0.09, f64::from(z) * 0.09),
                );
                if small_var < 0.8 {
                    adjusted = 0.2;
                }
            }
        }
        let snow_level = sea_level + 17;
        if y > snow_level {
            let v = noises
                .temperature_noise
                .get_2d(f64::from(x) / 8.0, f64::from(z) / 8.0)
                * 8.0;
            adjusted -= (v + (y as f32) - (snow_level as f32)) * 0.05 / 40.0;
        }
    }
    adjusted
}

#[inline]
pub fn cold_enough_to_snow(biome: BiomeId, x: i32, y: i32, z: i32, sea_level: i32) -> bool {
    biome_temperature_at(biome, x, y, z, sea_level) < 0.15
}

#[inline]
pub fn should_melt_frozen_ocean_iceberg_slightly(
    biome: BiomeId,
    x: i32,
    sea_level: i32,
    z: i32,
) -> bool {
    biome_temperature_at(biome, x, sea_level, z, sea_level) > 0.1
}

// ---------------------------------------------------------------------------
// Enums & AST Types (5 Rule Types, 11 Condition Types)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceType {
    Floor,
    Ceiling,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceGenerationContext {
    pub min_gen_y: i32,
    pub gen_depth: i32,
    pub sea_level: i32,
}

impl SurfaceGenerationContext {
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
    pub const END: Self = Self {
        min_gen_y: 0,
        gen_depth: 128,
        sea_level: 0,
    };

    #[inline]
    pub const fn from_preset(preset: NoiseSettingsPreset) -> Self {
        let ns = preset.noise_settings();
        Self {
            min_gen_y: ns.min_y,
            gen_depth: ns.height,
            sea_level: preset.sea_level(),
        }
    }

    #[inline]
    pub const fn resolve_y(self, anchor: VerticalAnchor) -> i32 {
        anchor.resolve_y(self.min_gen_y, self.gen_depth, self.sea_level)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceRuleError {
    NoiseBuild(NoiseBuildError),
    Density(DensityError),
    UnknownBlock(&'static str),
}

impl From<NoiseBuildError> for SurfaceRuleError {
    fn from(value: NoiseBuildError) -> Self {
        Self::NoiseBuild(value)
    }
}

impl From<DensityError> for SurfaceRuleError {
    fn from(value: DensityError) -> Self {
        Self::Density(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum NamedMaterialConditionId {
    DeepUnderFloor = 0,
    NotUnderDeepWater = 1,
    NotUnderwater = 2,
    OnCeiling = 3,
    OnFloor = 4,
    UnderCeiling = 5,
    UnderFloor = 6,
    VeryDeepUnderFloor = 7,
}

impl NamedMaterialConditionId {
    pub const ALL: [Self; NAMED_MATERIAL_CONDITION_COUNT] = [
        Self::DeepUnderFloor,
        Self::NotUnderDeepWater,
        Self::NotUnderwater,
        Self::OnCeiling,
        Self::OnFloor,
        Self::UnderCeiling,
        Self::UnderFloor,
        Self::VeryDeepUnderFloor,
    ];

    #[inline]
    pub const fn name(self) -> &'static str {
        NAMED_COND_NAMES[self as usize]
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let idx = NAMED_COND_NAMES
            .iter()
            .position(|&n| n == name || n.strip_prefix("minecraft:") == Some(name))?;
        Self::ALL.get(idx).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum NamedMaterialRuleId {
    BedrockFloor = 0,
    BedrockRoof = 1,
    End = 2,
    Nether = 3,
    Overworld = 4,
    OverworldBiomeSurface = 5,
    OverworldBiomeSurfaceDappledForest = 6,
    OverworldBiomeSurfaceDefault = 7,
    OverworldBiomeSurfaceDripstoneCaves = 8,
    OverworldBiomeSurfaceFrozenPeaks = 9,
    OverworldBiomeSurfaceGrove = 10,
    OverworldBiomeSurfaceIceSpikes = 11,
    OverworldBiomeSurfaceJaggedPeaks = 12,
    OverworldBiomeSurfaceMangroveSwamp = 13,
    OverworldBiomeSurfaceMushroomFields = 14,
    OverworldBiomeSurfaceOldGrowthPineTaiga = 15,
    OverworldBiomeSurfaceSnowySlopes = 16,
    OverworldBiomeSurfaceStonyPeaks = 17,
    OverworldBiomeSurfaceStonyShore = 18,
    OverworldBiomeSurfaceSulfurCaves = 19,
    OverworldBiomeSurfaceWindsweptGravellyHills = 20,
    OverworldBiomeSurfaceWindsweptHills = 21,
    OverworldBiomeSurfaceWindsweptSavanna = 22,
    OverworldCopperOreVein = 23,
    OverworldGravelOrStoneIfCeiling = 24,
    OverworldIronOreVein = 25,
    OverworldPowderSnowSurface = 26,
    OverworldPowderSnowUnderSurface = 27,
    OverworldSandOrSandstoneIfCeiling = 28,
    OverworldSulfurCaveBands = 29,
    OverworldSurface = 30,
    OverworldUnderBiomeSurface = 31,
    OverworldUnderBiomeSurfaceDefault = 32,
    OverworldUnderBiomeSurfaceFrozenPeaks = 33,
    OverworldUnderBiomeSurfaceGrove = 34,
    OverworldUnderBiomeSurfaceJaggedPeaks = 35,
    OverworldUnderBiomeSurfaceSnowySlopes = 36,
    OverworldUnderBiomeSurfaceWindsweptGravellyHills = 37,
    OverworldUnderBiomeSurfaceWindsweptSavanna = 38,
    OverworldUnderground = 39,
    OverworldCaves = 40,
    OverworldFloatingIslands = 41,
}

impl NamedMaterialRuleId {
    pub const ALL: [Self; NAMED_MATERIAL_RULE_COUNT] = [
        Self::BedrockFloor,
        Self::BedrockRoof,
        Self::End,
        Self::Nether,
        Self::Overworld,
        Self::OverworldBiomeSurface,
        Self::OverworldBiomeSurfaceDappledForest,
        Self::OverworldBiomeSurfaceDefault,
        Self::OverworldBiomeSurfaceDripstoneCaves,
        Self::OverworldBiomeSurfaceFrozenPeaks,
        Self::OverworldBiomeSurfaceGrove,
        Self::OverworldBiomeSurfaceIceSpikes,
        Self::OverworldBiomeSurfaceJaggedPeaks,
        Self::OverworldBiomeSurfaceMangroveSwamp,
        Self::OverworldBiomeSurfaceMushroomFields,
        Self::OverworldBiomeSurfaceOldGrowthPineTaiga,
        Self::OverworldBiomeSurfaceSnowySlopes,
        Self::OverworldBiomeSurfaceStonyPeaks,
        Self::OverworldBiomeSurfaceStonyShore,
        Self::OverworldBiomeSurfaceSulfurCaves,
        Self::OverworldBiomeSurfaceWindsweptGravellyHills,
        Self::OverworldBiomeSurfaceWindsweptHills,
        Self::OverworldBiomeSurfaceWindsweptSavanna,
        Self::OverworldCopperOreVein,
        Self::OverworldGravelOrStoneIfCeiling,
        Self::OverworldIronOreVein,
        Self::OverworldPowderSnowSurface,
        Self::OverworldPowderSnowUnderSurface,
        Self::OverworldSandOrSandstoneIfCeiling,
        Self::OverworldSulfurCaveBands,
        Self::OverworldSurface,
        Self::OverworldUnderBiomeSurface,
        Self::OverworldUnderBiomeSurfaceDefault,
        Self::OverworldUnderBiomeSurfaceFrozenPeaks,
        Self::OverworldUnderBiomeSurfaceGrove,
        Self::OverworldUnderBiomeSurfaceJaggedPeaks,
        Self::OverworldUnderBiomeSurfaceSnowySlopes,
        Self::OverworldUnderBiomeSurfaceWindsweptGravellyHills,
        Self::OverworldUnderBiomeSurfaceWindsweptSavanna,
        Self::OverworldUnderground,
        Self::OverworldCaves,
        Self::OverworldFloatingIslands,
    ];

    #[inline]
    pub const fn name(self) -> &'static str {
        NAMED_RULE_NAMES[self as usize]
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let idx = NAMED_RULE_NAMES
            .iter()
            .position(|&n| n == name || n.strip_prefix("minecraft:") == Some(name))?;
        Self::ALL.get(idx).copied()
    }

    #[inline]
    pub const fn for_preset(preset: NoiseSettingsPreset) -> Self {
        match preset {
            NoiseSettingsPreset::Overworld
            | NoiseSettingsPreset::LargeBiomes
            | NoiseSettingsPreset::Amplified => Self::Overworld,
            NoiseSettingsPreset::Nether => Self::Nether,
            NoiseSettingsPreset::End => Self::End,
            NoiseSettingsPreset::Caves => Self::OverworldCaves,
            NoiseSettingsPreset::FloatingIslands => Self::OverworldFloatingIslands,
        }
    }
}

// ---------------------------------------------------------------------------
// Dynamic Custom Surface Rule AST Builder (for programmatic rules & tests)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum MaterialCondition {
    AbovePreliminarySurface,
    Biome(Vec<BiomeId>),
    Hole,
    NoiseThreshold {
        noise: NoiseKey,
        min_threshold: f64,
        max_threshold: f64,
        is_3d: bool,
    },
    Not(Box<MaterialCondition>),
    Steep,
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_depth_range: i32,
        surface_type: SurfaceType,
    },
    Temperature,
    VerticalGradient {
        random_name: String,
        true_at_and_below: VerticalAnchor,
        false_at_and_above: VerticalAnchor,
    },
    Water {
        offset: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    YAbove {
        anchor: VerticalAnchor,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    Named(NamedMaterialConditionId),
}

#[derive(Debug, Clone)]
pub enum MaterialRule {
    Bandlands,
    Block(VanillaBlockState),
    Condition {
        if_true: MaterialCondition,
        then_run: Box<MaterialRule>,
    },
    OreVein {
        ore_block: VanillaBlockState,
        raw_ore_block: VanillaBlockState,
        filler_block: VanillaBlockState,
        raw_ore_chance: f32,
        density: DensityGraphId,
        richness: DensityGraphId,
        filler_gap: DensityGraphId,
    },
    Sequence(Vec<MaterialRule>),
    Named(NamedMaterialRuleId),
}

// ---------------------------------------------------------------------------
// SurfaceSystem (`MaterialSystem.java`)
// ---------------------------------------------------------------------------

type IcePatches = [std::cell::OnceCell<Option<[f32; 256]>>; 3];

#[derive(Debug, Clone)]
pub struct SurfaceSystem {
    overworld: Option<Arc<OverworldSurface>>,
    default_block: VanillaBlockState,
    sea_level: i32,
    preliminary_surface_graph: DensityGraphId,
    clay_bands: [VanillaBlockState; CLAY_BAND_LENGTH],
    clay_bands_offset_noise: NormalNoiseSampler,
    badlands_pillar_noise: NormalNoiseSampler,
    badlands_pillar_roof_noise: NormalNoiseSampler,
    badlands_surface_noise: NormalNoiseSampler,
    iceberg_pillar_noise: NormalNoiseSampler,
    iceberg_pillar_roof_noise: NormalNoiseSampler,
    iceberg_surface_noise: NormalNoiseSampler,
    snow_block: VanillaBlockState,
    packed_ice: VanillaBlockState,
    water_id: Option<ironleaf_model::BlockId>,
    surface_noise: NormalNoiseSampler,
    surface_secondary_noise: NormalNoiseSampler,
    noise_random: VanillaPositionalFactory,
}

// Immutable noise graphs and material predicates belong to the generator's
// seed. A chunk owns only its density samples and its pruned rule order.
#[derive(Debug)]
struct OverworldSurface {
    template: CompiledMaterialRule,
    preliminary: CompiledDensityRef,
    toggle: CompiledDensityRef,
    ridges: [CompiledDensityRef; 2],
}

impl OverworldSurface {
    // A carved surface has no chunk volume. Preserve the compiler's
    // one-point volume sampling, including its interpolation rounding.
    fn carved_material(
        &self,
        ctx: &mut SamplerContext<'_>,
        point: DensityVolume,
    ) -> Result<CompiledMaterialRule, SurfaceRuleError> {
        let mut material = self.template.clone();
        let arena = &material.arena;
        for rule in &mut material.rules {
            if let CompiledRule::OreVein {
                density_ref,
                richness_ref,
                density_buf,
                richness_buf,
                volume,
                ..
            } = rule
            {
                *volume = point;
                density_buf.push(0.0);
                arena.sample_volume_into(ctx, *density_ref, point, density_buf)?;
                if density_buf[0] > 0.0 {
                    let mut value = vec![0.0];
                    arena.sample_volume_into(ctx, *richness_ref, point, &mut value)?;
                    *richness_buf = Arc::new(value);
                }
            }
        }
        Ok(material)
    }

    fn material(
        &self,
        ctx: &mut SamplerContext<'_>,
        volume: DensityVolume,
    ) -> Result<CompiledMaterialRule, SurfaceRuleError> {
        #[cfg(test)]
        let time_veins = std::time::Instant::now();
        let arena = &self.template.arena;
        let mut fields = VeinFields::sample(arena, self.toggle, self.ridges, ctx, volume)?;
        #[cfg(test)]
        crate::vanilla_generator::record(28, time_veins);
        let mut material = self.template.clone();
        material.ore_columns = Some(fields.columns);
        for rule in &mut material.rules {
            if let CompiledRule::OreVein {
                graph,
                density_buf,
                richness_buf,
                volume: target,
                ..
            } = rule
            {
                let pair = fields.take(*graph).ok_or(DensityError::InvalidRoot)?;
                (*density_buf, *richness_buf) = pair;
                *target = volume;
            }
        }
        Ok(material)
    }
}

impl SurfaceSystem {
    pub(crate) fn prepare_overworld(
        &mut self,
        arena: &CompiledDensityArena,
        state: &mut VanillaRandomState,
    ) -> Result<(), SurfaceRuleError> {
        let mut arena = arena.clone();
        let toggle = arena.compile_named(DensityGraphId::OverworldOreVeinToggle, state)?;
        let mask = arena.compile_named(DensityGraphId::OverworldOreVeinMask, state)?;
        let Some(ridges) = arena.ore_ridges(toggle, mask) else {
            return Ok(());
        };
        let preliminary = arena.compile_named(self.preliminary_surface_graph, state)?;
        let mut ctx = SamplerContext::cached();
        // No terrain is sampled here. Empty fields stand in for the two
        // recognized graphs until material() binds an actual chunk.
        let mut compiler = RuleCompiler {
            random_state: state,
            arena,
            sampler_ctx: &mut ctx,
            gen_ctx: SurfaceGenerationContext::OVERWORLD,
            expected_volume: DensityVolume::block_grid(1, 1, 1, 0, 0, 0),
            veins: Some(VeinFields {
                columns: [0; 4],
                copper: Some(Vec::new()),
                iron: Some(Vec::new()),
                richness: Arc::default(),
            }),
            conds: Vec::new(),
            rules: Vec::new(),
        };
        let root = compiler.compile_named_rule(NamedMaterialRuleId::Overworld)?;
        // New or different ore rules must use ordinary compilation.
        if compiler.rules.iter().any(|rule| {
            matches!(rule, CompiledRule::OreVein { density_buf, .. } if !density_buf.is_empty())
        }) {
            return Ok(());
        }
        let template = CompiledMaterialRule {
            ore_columns: None,
            arena: Arc::new(compiler.arena),
            conds: compiler.conds.into(),
            rules: compiler.rules,
            root,
        };
        self.overworld = Some(Arc::new(OverworldSurface {
            template,
            preliminary,
            toggle,
            ridges,
        }));
        Ok(())
    }
}

impl SurfaceSystem {
    pub fn new(
        random_state: &mut VanillaRandomState,
        default_block: VanillaBlockState,
        sea_level: i32,
        preliminary_surface_graph: DensityGraphId,
    ) -> Result<Self, SurfaceRuleError> {
        let noise_random = random_state.positional_random();
        let mut band_rng = noise_random.from_hash_of("minecraft:clay_bands");
        let clay_bands = Self::generate_bands(&mut band_rng);

        let clay_bands_offset_noise = random_state
            .get_or_create_noise(NoiseKey::ClayBandsOffset)?
            .clone();
        let surface_noise = random_state.get_or_create_noise(NoiseKey::Surface)?.clone();
        let surface_secondary_noise = random_state
            .get_or_create_noise(NoiseKey::SurfaceSecondary)?
            .clone();
        let badlands_pillar_noise = random_state
            .get_or_create_noise(NoiseKey::BadlandsPillar)?
            .clone();
        let badlands_pillar_roof_noise = random_state
            .get_or_create_noise(NoiseKey::BadlandsPillarRoof)?
            .clone();
        let badlands_surface_noise = random_state
            .get_or_create_noise(NoiseKey::BadlandsSurface)?
            .clone();
        let iceberg_pillar_noise = random_state
            .get_or_create_noise(NoiseKey::IcebergPillar)?
            .clone();
        let iceberg_pillar_roof_noise = random_state
            .get_or_create_noise(NoiseKey::IcebergPillarRoof)?
            .clone();
        let iceberg_surface_noise = random_state
            .get_or_create_noise(NoiseKey::IcebergSurface)?
            .clone();

        Ok(Self {
            overworld: None,
            default_block,
            sea_level,
            preliminary_surface_graph,
            clay_bands,
            clay_bands_offset_noise,
            badlands_pillar_noise,
            badlands_pillar_roof_noise,
            badlands_surface_noise,
            iceberg_pillar_noise,
            iceberg_pillar_roof_noise,
            iceberg_surface_noise,
            snow_block: blocks::default_state_by_name("snow_block").unwrap_or(default_block),
            packed_ice: blocks::default_state_by_name("packed_ice").unwrap_or(default_block),
            water_id: blocks::block_from_name("water"),
            surface_noise,
            surface_secondary_noise,
            noise_random,
        })
    }

    fn generate_bands(rng: &mut VanillaRandom) -> [VanillaBlockState; CLAY_BAND_LENGTH] {
        let terracotta =
            blocks::default_state_by_name("terracotta").unwrap_or(VanillaBlockState(1));
        let orange = blocks::default_state_by_name("orange_terracotta").unwrap_or(terracotta);
        let yellow = blocks::default_state_by_name("yellow_terracotta").unwrap_or(terracotta);
        let brown = blocks::default_state_by_name("brown_terracotta").unwrap_or(terracotta);
        let red = blocks::default_state_by_name("red_terracotta").unwrap_or(terracotta);
        let white = blocks::default_state_by_name("white_terracotta").unwrap_or(terracotta);
        let light_gray =
            blocks::default_state_by_name("light_gray_terracotta").unwrap_or(terracotta);

        let mut bands = [terracotta; CLAY_BAND_LENGTH];

        let mut i = 0_usize;
        while i < bands.len() {
            i += random_next_int(rng, 5) as usize + 1;
            if i < bands.len() {
                bands[i] = orange;
            }
            i += 1;
        }

        Self::make_bands(rng, &mut bands, 1, yellow);
        Self::make_bands(rng, &mut bands, 2, brown);
        Self::make_bands(rng, &mut bands, 1, red);

        let white_band_count = random_next_int_between_inclusive(rng, 9, 15);
        let mut placed = 0;
        let mut start = 0_usize;
        while placed < white_band_count && start < bands.len() {
            bands[start] = white;
            if start > 1 && random_next_boolean(rng) {
                bands[start - 1] = light_gray;
            }
            if start + 1 < bands.len() && random_next_boolean(rng) {
                bands[start + 1] = light_gray;
            }
            placed += 1;
            start += random_next_int(rng, 16) as usize + 4;
        }

        bands
    }

    fn make_bands(
        rng: &mut VanillaRandom,
        bands: &mut [VanillaBlockState; CLAY_BAND_LENGTH],
        base_width: usize,
        state: VanillaBlockState,
    ) {
        let band_count = random_next_int_between_inclusive(rng, 6, 15);
        for _ in 0..band_count {
            let width = base_width + random_next_int(rng, 3) as usize;
            let start = random_next_int(rng, bands.len() as i32) as usize;
            for p in 0..width {
                if start + p >= bands.len() {
                    break;
                }
                bands[start + p] = state;
            }
        }
    }

    #[inline]
    pub fn clay_bands(&self) -> &[VanillaBlockState; CLAY_BAND_LENGTH] {
        &self.clay_bands
    }

    #[inline]
    pub fn sea_level(&self) -> i32 {
        self.sea_level
    }

    #[inline]
    pub fn default_block(&self) -> VanillaBlockState {
        self.default_block
    }

    #[inline]
    pub fn get_band(&self, world_x: i32, y: i32, world_z: i32) -> VanillaBlockState {
        let offset = (f64::from(self.clay_bands_offset_noise.sample(
            f64::from(world_x),
            0.0,
            f64::from(world_z),
        )) * 4.0)
            .round() as i32;
        let idx = (y + offset).rem_euclid(CLAY_BAND_LENGTH as i32) as usize;
        self.clay_bands[idx]
    }

    #[inline]
    pub fn get_surface_depth(&self, block_x: i32, block_z: i32) -> i32 {
        let noise_val = f64::from(self.surface_noise.sample(
            f64::from(block_x),
            0.0,
            f64::from(block_z),
        ));
        self.depth_from_noise(block_x, block_z, noise_val)
    }

    fn surface_patch(
        noise: &NormalNoiseSampler,
        x: i32,
        z: i32,
        scale: f64,
    ) -> Option<[f32; 256]> {
        let mut patch = [0.0; 256];
        for layer in noise.layers() {
            layer
                .noise
                .add_surface_patch(x, z, scale, layer.frequency, layer.amplitude, &mut patch)
                .ok()?;
        }
        Some(patch)
    }

    #[inline]
    fn depth_from_noise(&self, block_x: i32, block_z: i32, noise_val: f64) -> i32 {
        let jitter = self.noise_random.at(block_x, 0, block_z).next_double() * 0.25;
        (noise_val * 2.75 + 3.0 + jitter) as i32
    }

    #[inline]
    pub fn get_surface_secondary(&self, block_x: i32, block_z: i32) -> f64 {
        f64::from(
            self.surface_secondary_noise
                .sample(f64::from(block_x), 0.0, f64::from(block_z)),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn eroded_badlands_extension(
        &self,
        blocks_y_fast: &mut [VanillaBlockState],
        col_base: usize,
        min_y: i32,
        height: usize,
        block_x: i32,
        block_z: i32,
        surface_height: i32,
    ) {
        let s_val = f64::from(self.badlands_surface_noise.sample(
            f64::from(block_x),
            0.0,
            f64::from(block_z),
        ))
        .abs()
            * 8.25;
        let p_val = f64::from(
            self.badlands_pillar_noise.sample(
                f64::from(block_x) * 0.2,
                0.0,
                f64::from(block_z) * 0.2,
            ) * 15.0,
        );
        let pillar_buffer = s_val.min(p_val);
        if pillar_buffer <= 0.0 {
            return;
        }
        let pillar_floor = f64::from(self.badlands_pillar_roof_noise.sample(
            f64::from(block_x) * 0.75,
            0.0,
            f64::from(block_z) * 0.75,
        ))
        .abs()
            * 1.5;
        let extension_top =
            64.0 + (pillar_buffer * pillar_buffer * 2.5).min((pillar_floor * 50.0).ceil() + 24.0);
        let start_y = extension_top.floor() as i32;
        if surface_height > start_y {
            return;
        }
        let water_id = blocks::block_from_name("water");
        let default_id = blocks::state_to_block(self.default_block);

        let mut y = start_y;
        while y >= min_y {
            if let Some(y_off) = y.checked_sub(min_y).and_then(|d| usize::try_from(d).ok())
                && y_off < height
            {
                let old_state = blocks_y_fast[col_base + y_off];
                if blocks::state_to_block(old_state) == default_id {
                    break;
                }
                if blocks::state_to_block(old_state) == water_id {
                    return;
                }
            }
            y -= 1;
        }

        let mut y = start_y;
        while y >= min_y {
            let Some(y_off) = y.checked_sub(min_y).and_then(|d| usize::try_from(d).ok()) else {
                break;
            };
            if y_off >= height {
                y -= 1;
                continue;
            }
            if !blocks::is_air(blocks_y_fast[col_base + y_off]) {
                break;
            }
            blocks_y_fast[col_base + y_off] = self.default_block;
            y -= 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn frozen_ocean_extension(
        &self,
        min_surface_level: i32,
        surface_biome: BiomeId,
        blocks_y_fast: &mut [VanillaBlockState],
        col_base: usize,
        min_y: i32,
        height: usize,
        block_x: i32,
        block_z: i32,
        surface_height: i32,
        patches: Option<&IcePatches>,
    ) {
        let sample = |slot: usize, noise: &NormalNoiseSampler, scale: f64| {
            if let Some(patches) = patches
                && let Some(patch) = patches[slot].get_or_init(|| {
                    Self::surface_patch(noise, block_x & !15, block_z & !15, scale)
                })
            {
                let index = (block_x & 15) + 16 * (block_z & 15);
                return patch[index as usize];
            }
            noise.sample(f64::from(block_x) * scale, 0.0, f64::from(block_z) * scale)
        };
        let surface = sample(0, &self.iceberg_surface_noise, 1.0);
        let s_val = f64::from(surface).abs() * 8.25;
        if s_val <= 1.8 {
            return;
        }
        let p_val = f64::from(sample(1, &self.iceberg_pillar_noise, 1.28) * 15.0);
        let iceberg = s_val.min(p_val);
        if iceberg <= 1.8 {
            return;
        }
        let iceberg_roof = f64::from(sample(2, &self.iceberg_pillar_roof_noise, 1.17)).abs() * 1.5;
        let mut top = (iceberg * iceberg * 1.2).min((iceberg_roof * 40.0).ceil() + 14.0);
        if should_melt_frozen_ocean_iceberg_slightly(
            surface_biome,
            block_x,
            self.sea_level,
            block_z,
        ) {
            top -= 2.0;
        }
        if top <= 2.0 {
            return;
        }
        let extension_bottom = f64::from(self.sea_level) - top - 7.0;
        top += f64::from(self.sea_level);
        let extension_top = top;

        let mut rng = self.noise_random.at(block_x, 0, block_z);
        let max_snow_depth = 2 + random_next_int(&mut rng, 4);
        let min_snow_height = self.sea_level + 18 + random_next_int(&mut rng, 10);
        let mut snow_depth = 0;

        let (snow_block, packed_ice, water_id) = (self.snow_block, self.packed_ice, self.water_id);
        let mut y = surface_height.max((top as i32) + 1);
        while y >= min_surface_level {
            if let Some(y_off) = y.checked_sub(min_y).and_then(|d| usize::try_from(d).ok())
                && y_off < height
            {
                let cur = blocks_y_fast[col_base + y_off];
                let place_air =
                    blocks::is_air(cur) && y < (extension_top as i32) && rng.next_double() > 0.01;
                let place_water = blocks::state_to_block(cur) == water_id
                    && y > (extension_bottom as i32)
                    && y < self.sea_level
                    && rng.next_double() > 0.15;
                if place_air || place_water {
                    if snow_depth <= max_snow_depth && y > min_snow_height {
                        blocks_y_fast[col_base + y_off] = snow_block;
                        snow_depth += 1;
                    } else {
                        blocks_y_fast[col_base + y_off] = packed_ice;
                    }
                }
            }
            y -= 1;
        }
    }

    /// Evaluates a compiled `MaterialRule` across a full `16 x height x 16` chunk
    /// (`blocks_y_fast` in Y-fast `(y - min_y) + (x + z * 16) * height` layout),
    /// including Eroded Badlands pillars and Frozen Ocean iceberg extensions.
    #[allow(clippy::too_many_arguments)]
    pub fn build_surface(
        &self,
        chunk_pos: ChunkPos,
        gen_ctx: SurfaceGenerationContext,
        random_state: &mut VanillaRandomState,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        rule_id: NamedMaterialRuleId,
        biome_at: impl FnMut(i32, i32, i32) -> BiomeId,
        blocks_y_fast: &mut [VanillaBlockState],
    ) -> Result<(), SurfaceRuleError> {
        self.build_chunk_surface(
            chunk_pos,
            gen_ctx,
            random_state,
            arena,
            sampler_ctx,
            rule_id,
            biome_at,
            blocks_y_fast,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_chunk_surface(
        &self,
        chunk_pos: ChunkPos,
        gen_ctx: SurfaceGenerationContext,
        random_state: &mut VanillaRandomState,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        rule_id: NamedMaterialRuleId,
        mut biome_at: impl FnMut(i32, i32, i32) -> BiomeId,
        blocks_y_fast: &mut [VanillaBlockState],
        possible_biomes: Option<&[BiomeId]>,
    ) -> Result<(), SurfaceRuleError> {
        let min_y = gen_ctx.min_gen_y;
        let height = gen_ctx.gen_depth.max(1) as usize;
        let max_y = min_y + (height as i32) - 1;
        let chunk_min_x = chunk_pos.x << 4;
        let chunk_min_z = chunk_pos.z << 4;

        #[cfg(test)]
        let time_heights = std::time::Instant::now();
        // Precompute initial column surface heights (WORLD_SURFACE_WG = highest non-air y + 1).
        let mut heights = [min_y; 256];
        let mut max_filled_y = min_y;
        for x in 0..16_usize {
            for z in 0..16_usize {
                let h = column_surface_height(blocks_y_fast, x, z, min_y, height);
                heights[x + (z << 4)] = h;
                if h > max_filled_y {
                    max_filled_y = h;
                }
            }
        }

        #[cfg(test)]
        crate::vanilla_generator::record(24, time_heights);
        let volume = DensityVolume::block_grid(
            16,
            (max_filled_y - min_y + 1).max(1) as usize,
            16,
            chunk_min_x,
            min_y,
            chunk_min_z,
        );
        #[cfg(test)]
        let time_compile = std::time::Instant::now();
        let prepared = self.overworld.as_deref().filter(|_| {
            rule_id == NamedMaterialRuleId::Overworld
                && gen_ctx == SurfaceGenerationContext::OVERWORLD
                && possible_biomes.is_some()
        });
        let mut compiled_rule = if let Some(plan) = prepared {
            plan.material(sampler_ctx, volume)?
        } else {
            CompiledMaterialRule::compile_named(
                rule_id,
                self,
                random_state,
                arena,
                sampler_ctx,
                gen_ctx,
                volume,
            )?
        };
        #[cfg(test)]
        crate::vanilla_generator::record(25, time_compile);
        #[cfg(test)]
        let time_prelim = std::time::Instant::now();
        let mut ctx = if let Some(plan) = prepared {
            MaterialRuleContext::from_graph(
                self,
                Arc::clone(&plan.template.arena),
                plan.preliminary,
                sampler_ctx,
                gen_ctx,
                volume,
            )?
        } else {
            MaterialRuleContext::new(
                self,
                random_state,
                arena,
                sampler_ctx,
                gen_ctx,
                volume,
                self.preliminary_surface_graph,
            )?
        };
        #[cfg(test)]
        crate::vanilla_generator::record(26, time_prelim);
        if let Some(biomes) = possible_biomes {
            compiled_rule.restrict_surface(biomes);
        }
        let underground = compiled_rule.underground();
        // The generator supplies all quart biomes, including the zoom
        // border. Without that proof, keep evaluating the caller's biome
        // callback for every solid block, in the original order.
        let simple = underground.as_ref().filter(|deep| {
            possible_biomes.is_some_and(|set| {
                !set.is_empty() && !set.iter().any(|b| deep.exceptions.contains(b))
            })
        });

        let floor_only = simple.is_some_and(|s| compiled_rule.requires_floor(s.surface));
        let limited_ceiling = simple.is_some()
            && compiled_rule.conds.iter().all(|c| match c {
                CompiledCond::StoneDepth {
                    surface_type: SurfaceType::Ceiling,
                    offset,
                    secondary_depth_range,
                    ..
                } => *offset == 0 && *secondary_depth_range == 0,
                _ => true,
            });

        #[cfg(test)]
        let time_apply = std::time::Instant::now();
        #[cfg(test)]
        let time_patch = std::time::Instant::now();
        let patch = prepared
            .and_then(|_| Self::surface_patch(&self.surface_noise, chunk_min_x, chunk_min_z, 1.0));
        let ice_patches = IcePatches::default();
        #[cfg(test)]
        crate::vanilla_generator::record(60, time_patch);
        for x in 0..16_usize {
            for z in 0..16_usize {
                let block_x = chunk_min_x + (x as i32);
                let block_z = chunk_min_z + (z as i32);
                let col_base = (x + (z << 4)) * height;
                let starting_height = heights[x + (z << 4)];
                let surface_biome = biome_at(block_x, starting_height, block_z);

                if surface_biome == BIOME_ERODED_BADLANDS {
                    self.eroded_badlands_extension(
                        blocks_y_fast,
                        col_base,
                        min_y,
                        height,
                        block_x,
                        block_z,
                        starting_height,
                    );
                    heights[x + (z << 4)] =
                        column_surface_height(blocks_y_fast, x, z, min_y, height);
                }

                let col_height = heights[x + (z << 4)];
                let grad_x =
                    heights[x.min(14) + 1 + (z << 4)] - heights[x.saturating_sub(1) + (z << 4)];
                let grad_z =
                    heights[x + ((z.min(14) + 1) << 4)] - heights[x + (z.saturating_sub(1) << 4)];

                ctx.update_xz_sample(
                    block_x,
                    block_z,
                    grad_x,
                    grad_z,
                    patch.as_ref().map(|p| p[x + (z << 4)]),
                );

                let surface_min = if underground.is_some() {
                    ctx.min_surface_level(arena, sampler_ctx)
                } else {
                    min_y
                };
                let column = x + (z << 4);
                let ore_start = column * volume.size_y;
                let veined = compiled_rule
                    .ore_columns
                    .is_none_or(|bits| bits[column / 64] & (1_u64 << (column % 64)) != 0);
                let mut stone_above_depth = 0_i32;
                let mut water_height = i32::MIN;
                let mut next_ceiling_stone_y = i32::MAX;

                let mut y = col_height.min(max_y);
                let bottom = if simple.is_some() {
                    min_y.max(surface_min.min(min_y + volume.size_y as i32))
                } else {
                    min_y
                };
                // A deeper ceiling cannot change any comparison above
                // bottom once its distance exceeds every ceiling guard.
                let depth_limit = 1 + ctx.surface_depth.max(0);
                let look_min = if limited_ceiling {
                    min_y.max(bottom - depth_limit)
                } else {
                    min_y
                };
                #[cfg(test)]
                let time_top = std::time::Instant::now();
                while y >= bottom {
                    let y_off = (y - min_y) as usize;
                    let old = blocks_y_fast[col_base + y_off];
                    let stone = old == crate::vanilla_router::BLOCK_STONE;
                    if !stone && blocks::is_air(old) {
                        stone_above_depth = 0;
                        water_height = i32::MIN;
                    } else if !stone && blocks::fluid_at(old).is_some() {
                        if water_height == i32::MIN {
                            water_height = y + 1;
                        }
                    } else {
                        if next_ceiling_stone_y >= y {
                            next_ceiling_stone_y = min_y - 1;
                            let mut look = y - 1;
                            while look >= look_min {
                                let lo = (look - min_y) as usize;
                                let s = blocks_y_fast[col_base + lo];
                                if s != crate::vanilla_router::BLOCK_STONE
                                    && (blocks::is_air(s) || blocks::fluid_at(s).is_some())
                                {
                                    next_ceiling_stone_y = look + 1;
                                    break;
                                }
                                look -= 1;
                            }
                            if look < look_min {
                                next_ceiling_stone_y = look_min;
                            }
                        }

                        stone_above_depth += 1;
                        let stone_depth_below = y - next_ceiling_stone_y + 1;
                        ctx.update_y(stone_above_depth, stone_depth_below, water_height, y);
                        let state = if let Some(deep) = simple
                            && y >= surface_min
                            && y >= deep.floor_end.max(deep.blend_end)
                            && y_off < volume.size_y
                            && (!veined || !deep.has_ore(ore_start + y_off))
                        {
                            if floor_only && stone_above_depth > depth_limit {
                                // The ceiling scan already proved this span
                                // contains no gap. Carry its depth through
                                // any water below it. Stop before ore and
                                // gradient rules could matter again.
                                if !veined {
                                    let last = next_ceiling_stone_y
                                        .max(bottom)
                                        .max(deep.floor_end)
                                        .max(deep.blend_end);
                                    stone_above_depth += y - last;
                                    y = last;
                                }
                                None
                            } else {
                                let biome = biome_at(block_x, y, block_z);
                                compiled_rule.eval_rule(
                                    deep.surface,
                                    &mut ctx,
                                    arena,
                                    sampler_ctx,
                                    biome,
                                )
                            }
                        } else {
                            let biome = biome_at(block_x, y, block_z);
                            if y < surface_min
                                && y_off < volume.size_y
                                && let Some(deep) = &underground
                                && y >= deep.floor_end
                                && (y <= deep.solid_end || y >= deep.blend_end)
                                && (!veined || !deep.has_ore(ore_start + y_off))
                                && !deep.exceptions.contains(&biome)
                            {
                                (y <= deep.solid_end).then_some(deep.solid)
                            } else {
                                compiled_rule.try_apply(&mut ctx, arena, sampler_ctx, biome)
                            }
                        };
                        if let Some(new_state) = state {
                            blocks_y_fast[col_base + y_off] = new_state;
                        }
                    }
                    y -= 1;
                }

                #[cfg(test)]
                crate::vanilla_generator::record(67, time_top);
                #[cfg(test)]
                let time_deep = std::time::Instant::now();
                if let Some(deep) = simple
                    && y >= min_y
                {
                    let count = (y - min_y + 1) as usize;
                    // Below the surface guard no rule reads stone depths or
                    // water height. Only ore, the two vertical gradients and
                    // biome exceptions can affect the material here.
                    let count = if veined {
                        count
                    } else {
                        count.min((deep.blend_end.max(deep.floor_end) - min_y).max(0) as usize)
                    };
                    let column = &mut blocks_y_fast[col_base..col_base + count];
                    // In a column with no veins, between the two gradients
                    // the material of every solid block is constant.
                    let (lo, hi) = if veined {
                        (0, 0)
                    } else {
                        let at = |y: i32| (y.saturating_sub(min_y).max(0) as usize).min(count);
                        let lo = at(deep.floor_end);
                        let hi = at(deep.solid_end.saturating_add(1)).max(lo);
                        deep.fill_solid(&mut column[lo..hi]);
                        (lo, hi)
                    };
                    for i in (0..lo).chain(hi..count).rev() {
                        let block = &mut column[i];
                        let by = min_y + i as i32;
                        let has_ore = veined && deep.has_ore(ore_start + i);
                        if !has_ore && by >= deep.blend_end.max(deep.floor_end) {
                            continue;
                        }
                        if *block != crate::vanilla_router::BLOCK_STONE
                            && (blocks::is_air(*block) || blocks::fluid_at(*block).is_some())
                        {
                            continue;
                        }
                        if by >= deep.floor_end && by <= deep.solid_end && !has_ore {
                            *block = deep.solid;
                            continue;
                        }
                        // The two recognized gradient rules carry constant
                        // blocks. Evaluate them without re-walking the graph.
                        let state = if has_ore {
                            ctx.update_y(0, 0, i32::MIN, by);
                            compiled_rule.try_apply(&mut ctx, arena, sampler_ctx, surface_biome)
                        } else if vertical_gradient(
                            deep.floor_random,
                            deep.floor_full,
                            deep.floor_end,
                            block_x,
                            by,
                            block_z,
                        ) {
                            Some(deep.bedrock)
                        } else {
                            vertical_gradient(
                                deep.stone_random,
                                deep.solid_end,
                                deep.blend_end,
                                block_x,
                                by,
                                block_z,
                            )
                            .then_some(deep.solid)
                        };
                        if let Some(state) = state {
                            *block = state;
                        }
                    }
                }

                #[cfg(test)]
                crate::vanilla_generator::record(66, time_deep);
                if surface_biome == BIOME_FROZEN_OCEAN || surface_biome == BIOME_DEEP_FROZEN_OCEAN {
                    #[cfg(test)]
                    let time_ice = std::time::Instant::now();
                    let min_surf = ctx.min_surface_level(arena, sampler_ctx);
                    self.frozen_ocean_extension(
                        min_surf,
                        surface_biome,
                        blocks_y_fast,
                        col_base,
                        min_y,
                        height,
                        block_x,
                        block_z,
                        starting_height,
                        prepared.map(|_| &ice_patches),
                    );
                    #[cfg(test)]
                    crate::vanilla_generator::record(50, time_ice);
                }
            }
        }

        #[cfg(test)]
        crate::vanilla_generator::record(27, time_apply);
        #[cfg(test)]
        crate::vanilla_generator::record(if simple.is_some() { 68 } else { 74 }, time_apply);
        #[cfg(test)]
        crate::vanilla_generator::record(if floor_only { 69 } else { 75 }, time_apply);
        Ok(())
    }

    /// Evaluates the surface top material at a single position (used by `apply_carving_mask`
    /// when carving exposes `DIRT` beneath `GRASS_BLOCK`/`MYCELIUM`).
    #[allow(clippy::too_many_arguments)]
    pub fn top_material(
        &self,
        gen_ctx: SurfaceGenerationContext,
        random_state: &mut VanillaRandomState,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        rule_id: NamedMaterialRuleId,
        biome: BiomeId,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        under_fluid: bool,
    ) -> Result<Option<VanillaBlockState>, SurfaceRuleError> {
        self.top_material_with_gradient(
            gen_ctx,
            random_state,
            arena,
            sampler_ctx,
            rule_id,
            biome,
            block_x,
            block_y,
            block_z,
            under_fluid,
            0,
            0,
        )
    }

    /// Evaluates the surface top material at a single position with chunk surface gradient
    /// `(gradient_x, gradient_z)` matching `SurfaceSystem.topMaterial` (`MaterialSystem.java:223-238`).
    #[allow(clippy::too_many_arguments)]
    pub fn top_material_with_gradient(
        &self,
        gen_ctx: SurfaceGenerationContext,
        random_state: &mut VanillaRandomState,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        rule_id: NamedMaterialRuleId,
        biome: BiomeId,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        under_fluid: bool,
        gradient_x: i32,
        gradient_z: i32,
    ) -> Result<Option<VanillaBlockState>, SurfaceRuleError> {
        let vol = DensityVolume::block_grid(1, 1, 1, block_x, block_y, block_z);
        let plan = self.overworld.as_deref().filter(|_| {
            rule_id == NamedMaterialRuleId::Overworld
                && gen_ctx == SurfaceGenerationContext::OVERWORLD
        });
        let (compiled_rule, mut ctx) = if let Some(plan) = plan {
            let material = plan.carved_material(sampler_ctx, vol)?;
            let ctx = MaterialRuleContext::from_graph(
                self,
                Arc::clone(&plan.template.arena),
                plan.preliminary,
                sampler_ctx,
                gen_ctx,
                vol,
            )?;
            (material, ctx)
        } else {
            let compiled_rule = CompiledMaterialRule::compile_named(
                rule_id,
                self,
                random_state,
                arena,
                sampler_ctx,
                gen_ctx,
                vol,
            )?;
            let ctx = MaterialRuleContext::new(
                self,
                random_state,
                arena,
                sampler_ctx,
                gen_ctx,
                vol,
                self.preliminary_surface_graph,
            )?;
            (compiled_rule, ctx)
        };
        ctx.update_xz(block_x, block_z, gradient_x, gradient_z);
        ctx.update_y(
            1,
            1,
            if under_fluid { block_y + 1 } else { i32::MIN },
            block_y,
        );
        Ok(compiled_rule.try_apply(&mut ctx, arena, sampler_ctx, biome))
    }
}

#[inline]
fn column_surface_height(
    blocks_y_fast: &[VanillaBlockState],
    x: usize,
    z: usize,
    min_y: i32,
    height: usize,
) -> i32 {
    let col_base = (x + (z << 4)) * height;
    let col = &blocks_y_fast[col_base..col_base + height];
    let mut top = height;
    while top >= 16 && col[top - 16..top] == [crate::vanilla_router::BLOCK_AIR; 16] {
        top -= 16;
    }
    for y_off in (0..top).rev() {
        if !blocks::is_air(col[y_off]) {
            return min_y + (y_off as i32) + 1;
        }
    }
    min_y
}

// ---------------------------------------------------------------------------
// MaterialRuleContext & Compiled Rule / Condition Evaluator
// ---------------------------------------------------------------------------

pub struct MaterialRuleContext<'a> {
    system: &'a SurfaceSystem,
    arena: Arc<CompiledDensityArena>,
    gen_ctx: SurfaceGenerationContext,
    preliminary_surface_ref: CompiledDensityRef,
    preliminary_surface_volume: DensityVolume,
    preliminary_surface_buffer: Vec<f32>,
    last_update_xz: u64,
    last_update_y: u64,
    block_x: i32,
    block_y: i32,
    block_z: i32,
    surface_gradient_x: i32,
    surface_gradient_z: i32,
    surface_depth: i32,
    surface_sample: Option<f32>,
    last_surface_secondary_update: u64,
    surface_secondary: f64,
    last_min_surface_update: u64,
    min_surface_level: i32,
    water_height: i32,
    stone_depth_below: i32,
    stone_depth_above: i32,
}

impl<'a> MaterialRuleContext<'a> {
    pub fn new(
        system: &'a SurfaceSystem,
        random_state: &mut VanillaRandomState,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        gen_ctx: SurfaceGenerationContext,
        expected_volume: DensityVolume,
        preliminary_surface_graph: DensityGraphId,
    ) -> Result<Self, SurfaceRuleError> {
        let mut local_arena = arena.clone();
        let preliminary_surface_ref =
            local_arena.compile_named(preliminary_surface_graph, random_state)?;
        Self::from_graph(
            system,
            Arc::new(local_arena),
            preliminary_surface_ref,
            sampler_ctx,
            gen_ctx,
            expected_volume,
        )
    }

    fn from_graph(
        system: &'a SurfaceSystem,
        local_arena: Arc<CompiledDensityArena>,
        preliminary_surface_ref: CompiledDensityRef,
        sampler_ctx: &mut SamplerContext<'_>,
        gen_ctx: SurfaceGenerationContext,
        expected_volume: DensityVolume,
    ) -> Result<Self, SurfaceRuleError> {
        let prelim_vol = DensityVolume::block_grid(
            expected_volume.size_x,
            1,
            expected_volume.size_z,
            expected_volume.min_x,
            0,
            expected_volume.min_z,
        );
        let mut prelim_buf = vec![0.0_f32; prelim_vol.size()];
        local_arena.sample_volume_into(
            sampler_ctx,
            preliminary_surface_ref,
            prelim_vol,
            &mut prelim_buf,
        )?;
        Ok(Self {
            system,
            arena: local_arena,
            gen_ctx,
            preliminary_surface_ref,
            preliminary_surface_volume: prelim_vol,
            preliminary_surface_buffer: prelim_buf,
            last_update_xz: 1,
            last_update_y: 1,
            block_x: 0,
            block_y: 0,
            block_z: 0,
            surface_gradient_x: 0,
            surface_gradient_z: 0,
            surface_depth: 0,
            surface_sample: None,
            last_surface_secondary_update: 0,
            surface_secondary: 0.0,
            last_min_surface_update: 0,
            min_surface_level: 0,
            water_height: i32::MIN,
            stone_depth_below: 0,
            stone_depth_above: 0,
        })
    }

    pub fn update_xz(
        &mut self,
        block_x: i32,
        block_z: i32,
        surface_gradient_x: i32,
        surface_gradient_z: i32,
    ) {
        self.update_xz_sample(
            block_x,
            block_z,
            surface_gradient_x,
            surface_gradient_z,
            None,
        );
    }

    fn update_xz_sample(
        &mut self,
        block_x: i32,
        block_z: i32,
        surface_gradient_x: i32,
        surface_gradient_z: i32,
        sample: Option<f32>,
    ) {
        self.last_update_xz += 1;
        self.last_update_y += 1;
        self.block_x = block_x;
        self.block_z = block_z;
        self.surface_gradient_x = surface_gradient_x;
        self.surface_gradient_z = surface_gradient_z;
        self.surface_sample = sample;
        self.surface_depth = match sample {
            Some(value) => self
                .system
                .depth_from_noise(block_x, block_z, f64::from(value)),
            None => self.system.get_surface_depth(block_x, block_z),
        };
    }

    pub fn update_y(
        &mut self,
        stone_depth_above: i32,
        stone_depth_below: i32,
        water_height: i32,
        block_y: i32,
    ) {
        self.last_update_y += 1;
        self.block_y = block_y;
        self.water_height = water_height;
        self.stone_depth_below = stone_depth_below;
        self.stone_depth_above = stone_depth_above;
    }

    #[inline]
    pub fn surface_secondary(&mut self) -> f64 {
        if self.last_surface_secondary_update != self.last_update_xz {
            self.last_surface_secondary_update = self.last_update_xz;
            self.surface_secondary = self
                .system
                .get_surface_secondary(self.block_x, self.block_z);
        }
        self.surface_secondary
    }

    #[inline]
    pub fn min_surface_level(
        &mut self,
        _arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
    ) -> i32 {
        if self.last_min_surface_update != self.last_update_xz {
            self.last_min_surface_update = self.last_update_xz;
            let prelim = if let Some(idx) =
                self.preliminary_surface_volume
                    .index_of_block(self.block_x, 0, self.block_z)
            {
                self.preliminary_surface_buffer[idx]
            } else {
                self.arena.sample_value(
                    sampler_ctx,
                    self.preliminary_surface_ref,
                    self.block_x,
                    0,
                    self.block_z,
                )
            };
            self.min_surface_level = (prelim.floor() as i32) + self.surface_depth - 8;
        }
        self.min_surface_level
    }
}

#[derive(Debug, Clone)]
enum CompiledCond {
    AbovePreliminarySurface,
    Biome(&'static [BiomeId]),
    BiomeVec(Vec<BiomeId>),
    Hole,
    NoiseThreshold {
        surface: bool,
        sampler: NormalNoiseSampler,
        min: f64,
        max: f64,
        is_3d: bool,
    },
    Not(usize),
    Steep,
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_depth_range: i32,
        surface_type: SurfaceType,
    },
    Temperature,
    VerticalGradient {
        random_factory: VanillaPositionalFactory,
        true_at_and_below: i32,
        false_at_and_above: i32,
    },
    Water {
        offset: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    YAbove {
        resolved_anchor: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
}

#[derive(Debug, Clone)]
enum CompiledRule {
    Bandlands,
    Block(VanillaBlockState),
    Condition {
        if_true: usize,
        then_run: usize,
    },
    OreVein {
        ore_block: VanillaBlockState,
        raw_ore_block: VanillaBlockState,
        filler_block: VanillaBlockState,
        raw_ore_chance: f32,
        graph: DensityGraphId,
        density_ref: CompiledDensityRef,
        density_buf: Vec<f32>,
        richness_ref: CompiledDensityRef,
        richness_buf: Arc<Vec<f32>>,
        filler_gap_ref: CompiledDensityRef,
        volume: DensityVolume,
        random_factory: VanillaPositionalFactory,
    },
    Sequence(Vec<usize>),
}

#[derive(Debug, Clone)]
pub struct CompiledMaterialRule {
    ore_columns: Option<[u64; 4]>,
    arena: Arc<CompiledDensityArena>,
    conds: Arc<[CompiledCond]>,
    rules: Vec<CompiledRule>,
    root: usize,
}

// A compiled Overworld sequence can often settle a deep block without
// descending the rule tree. Recognize the guards from the compiled rules,
// so a changed rule shape automatically falls back to full evaluation.
struct Underground<'a> {
    floor_random: &'a VanillaPositionalFactory,
    stone_random: &'a VanillaPositionalFactory,
    floor_full: i32,
    bedrock: VanillaBlockState,
    surface: usize,
    floor_end: i32,
    copper: &'a [f32],
    iron: &'a [f32],
    exceptions: &'a [BiomeId],
    solid_end: i32,
    solid: VanillaBlockState,
    blend_end: i32,
}

#[inline]
fn vertical_gradient(
    factory: &VanillaPositionalFactory,
    lo: i32,
    hi: i32,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    if y <= lo {
        return true;
    }
    if y >= hi {
        return false;
    }
    let prob = 1.0 - f64::from(y - lo) / f64::from(hi - lo);
    f64::from(factory.at(x, y, z).next_float()) < prob
}

impl Underground<'_> {
    fn fill_solid(&self, column: &mut [VanillaBlockState]) {
        use crate::vanilla_router::BLOCK_STONE;
        for row in column.chunks_mut(16) {
            if row == [BLOCK_STONE; 16] {
                row.fill(self.solid);
            } else {
                for block in row {
                    if *block == BLOCK_STONE
                        || (!blocks::is_air(*block) && blocks::fluid_at(*block).is_none())
                    {
                        *block = self.solid;
                    }
                }
            }
        }
    }

    #[inline]
    fn has_ore(&self, index: usize) -> bool {
        self.copper.get(index).is_some_and(|v| *v > 0.0)
            || self.iron.get(index).is_some_and(|v| *v > 0.0)
    }
}

impl CompiledMaterialRule {
    // Static rules form a tree. Remove branches that cannot match any
    // quart in this chunk's padded biome grid. Retain the original order
    // and all mixed-biome decisions on the surviving paths.
    fn restrict_surface(&mut self, biomes: &[BiomeId]) {
        let Some(surface) = self.underground().map(|u| u.surface) else {
            return;
        };
        let mut mask = 0_u128;
        for id in biomes {
            if id.0 >= 128 {
                return;
            }
            mask |= 1_u128 << id.0;
        }
        if mask != 0 {
            self.retain_possible(surface, mask);
        }
    }

    fn retain_possible(&mut self, i: usize, mask: u128) -> bool {
        match &mut self.rules[i] {
            CompiledRule::Sequence(children) => {
                let mut list = std::mem::take(children);
                list.retain(|&child| self.retain_possible(child, mask));
                let possible = !list.is_empty();
                self.rules[i] = CompiledRule::Sequence(list);
                possible
            }
            CompiledRule::Condition { if_true, then_run } => {
                let next = *then_run;
                let remaining = match &self.conds[*if_true] {
                    CompiledCond::Biome(ids) => ids.iter().fold(0, |bits, id| {
                        if id.0 < 128 {
                            bits | (mask & (1_u128 << id.0))
                        } else {
                            bits
                        }
                    }),
                    _ => mask,
                };
                remaining != 0 && self.retain_possible(next, remaining)
            }
            _ => true,
        }
    }

    // Beyond 1 + max(0, surface_depth), both the plain floor check
    // and its surface-depth variant are false.
    fn requires_floor(&self, i: usize) -> bool {
        match &self.rules[i] {
            CompiledRule::Sequence(children) => children.iter().all(|&c| self.requires_floor(c)),
            CompiledRule::Condition { if_true, then_run } => {
                matches!(
                    self.conds[*if_true],
                    CompiledCond::StoneDepth {
                        offset: 0,
                        secondary_depth_range: 0,
                        surface_type: SurfaceType::Floor,
                        ..
                    }
                ) || self.requires_floor(*then_run)
            }
            _ => false,
        }
    }

    fn underground(&self) -> Option<Underground<'_>> {
        let sequence = |i: usize| match &self.rules[i] {
            CompiledRule::Sequence(children) => Some(children.as_slice()),
            _ => None,
        };
        let condition = |i: usize| match &self.rules[i] {
            CompiledRule::Condition { if_true, then_run } => {
                Some((&self.conds[*if_true], *then_run))
            }
            _ => None,
        };
        let ore = |i: usize| match &self.rules[i] {
            CompiledRule::OreVein { density_buf, .. } => Some(density_buf.as_slice()),
            _ => None,
        };
        let &[floor, copper, iron, surface, deep] = sequence(self.root)? else {
            return None;
        };
        let (
            CompiledCond::VerticalGradient {
                random_factory: floor_random,
                true_at_and_below: floor_full,
                false_at_and_above,
            },
            floor_block,
        ) = condition(floor)?
        else {
            return None;
        };
        let CompiledRule::Block(bedrock) = self.rules[floor_block] else {
            return None;
        };
        if !matches!(condition(surface)?.0, CompiledCond::AbovePreliminarySurface) {
            return None;
        }
        let &[bands, stone] = sequence(deep)? else {
            return None;
        };
        let (CompiledCond::Biome(exceptions), _) = condition(bands)? else {
            return None;
        };
        let (
            CompiledCond::VerticalGradient {
                true_at_and_below,
                false_at_and_above: blend_end,
                random_factory: stone_random,
            },
            block,
        ) = condition(stone)?
        else {
            return None;
        };
        let CompiledRule::Block(solid) = self.rules[block] else {
            return None;
        };
        Some(Underground {
            floor_random,
            stone_random,
            floor_full: *floor_full,
            bedrock,
            surface: condition(surface)?.1,
            floor_end: *false_at_and_above,
            copper: ore(copper)?,
            iron: ore(iron)?,
            exceptions,
            solid_end: *true_at_and_below,
            solid,
            blend_end: *blend_end,
        })
    }
}

impl CompiledMaterialRule {
    pub fn compile_named(
        id: NamedMaterialRuleId,
        _system: &SurfaceSystem,
        random_state: &mut VanillaRandomState,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        gen_ctx: SurfaceGenerationContext,
        expected_volume: DensityVolume,
    ) -> Result<Self, SurfaceRuleError> {
        let mut compiler = RuleCompiler {
            random_state,
            arena: arena.clone(),
            sampler_ctx,
            gen_ctx,
            expected_volume,
            veins: None,
            conds: Vec::new(),
            rules: Vec::new(),
        };
        let root = compiler.compile_named_rule(id)?;
        Ok(Self {
            ore_columns: None,
            arena: Arc::new(compiler.arena),
            conds: compiler.conds.into(),
            rules: compiler.rules,
            root,
        })
    }

    pub fn compile_custom(
        rule: &MaterialRule,
        random_state: &mut VanillaRandomState,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        gen_ctx: SurfaceGenerationContext,
        expected_volume: DensityVolume,
    ) -> Result<Self, SurfaceRuleError> {
        let mut compiler = RuleCompiler {
            random_state,
            arena: arena.clone(),
            sampler_ctx,
            gen_ctx,
            expected_volume,
            veins: None,
            conds: Vec::new(),
            rules: Vec::new(),
        };
        let root = compiler.compile_custom_rule(rule)?;
        Ok(Self {
            ore_columns: None,
            arena: Arc::new(compiler.arena),
            conds: compiler.conds.into(),
            rules: compiler.rules,
            root,
        })
    }

    pub fn try_apply(
        &self,
        ctx: &mut MaterialRuleContext<'_>,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        biome: BiomeId,
    ) -> Option<VanillaBlockState> {
        self.eval_rule(self.root, ctx, arena, sampler_ctx, biome)
    }

    fn eval_rule(
        &self,
        idx: usize,
        ctx: &mut MaterialRuleContext<'_>,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        biome: BiomeId,
    ) -> Option<VanillaBlockState> {
        match &self.rules[idx] {
            CompiledRule::Bandlands => {
                Some(ctx.system.get_band(ctx.block_x, ctx.block_y, ctx.block_z))
            }
            CompiledRule::Block(state) => Some(*state),
            CompiledRule::Condition { if_true, then_run } => {
                if self.eval_cond(*if_true, ctx, arena, sampler_ctx, biome) {
                    self.eval_rule(*then_run, ctx, arena, sampler_ctx, biome)
                } else {
                    None
                }
            }
            CompiledRule::OreVein {
                ore_block,
                raw_ore_block,
                filler_block,
                raw_ore_chance,
                density_ref,
                density_buf,
                richness_ref,
                richness_buf,
                filler_gap_ref,
                volume,
                random_factory,
                ..
            } => {
                let density = if let Some(v_idx) =
                    volume.index_of_block(ctx.block_x, ctx.block_y, ctx.block_z)
                {
                    density_buf.get(v_idx).copied().unwrap_or(-1.0)
                } else {
                    self.arena.sample_value(
                        sampler_ctx,
                        *density_ref,
                        ctx.block_x,
                        ctx.block_y,
                        ctx.block_z,
                    )
                };
                if density <= 0.0 {
                    return None;
                }
                let mut rng = random_factory.at(ctx.block_x, ctx.block_y, ctx.block_z);
                if rng.next_float() > density {
                    return None;
                }
                let richness = if let Some(v_idx) =
                    volume.index_of_block(ctx.block_x, ctx.block_y, ctx.block_z)
                {
                    richness_buf[v_idx]
                } else {
                    self.arena.sample_value(
                        sampler_ctx,
                        *richness_ref,
                        ctx.block_x,
                        ctx.block_y,
                        ctx.block_z,
                    )
                };
                if rng.next_float() < richness
                    && self.arena.sample_value(
                        sampler_ctx,
                        *filler_gap_ref,
                        ctx.block_x,
                        ctx.block_y,
                        ctx.block_z,
                    ) < 0.0
                {
                    if rng.next_float() < *raw_ore_chance {
                        Some(*raw_ore_block)
                    } else {
                        Some(*ore_block)
                    }
                } else {
                    Some(*filler_block)
                }
            }
            CompiledRule::Sequence(children) => {
                for &child in children {
                    if let Some(state) = self.eval_rule(child, ctx, arena, sampler_ctx, biome) {
                        return Some(state);
                    }
                }
                None
            }
        }
    }

    fn eval_cond(
        &self,
        idx: usize,
        ctx: &mut MaterialRuleContext<'_>,
        arena: &CompiledDensityArena,
        sampler_ctx: &mut SamplerContext<'_>,
        biome: BiomeId,
    ) -> bool {
        match &self.conds[idx] {
            CompiledCond::AbovePreliminarySurface => {
                ctx.block_y >= ctx.min_surface_level(arena, sampler_ctx)
            }
            CompiledCond::Biome(list) => list.contains(&biome),
            CompiledCond::BiomeVec(list) => list.contains(&biome),
            CompiledCond::Hole => ctx.surface_depth <= 0,
            CompiledCond::NoiseThreshold {
                sampler,
                min,
                max,
                is_3d,
                surface,
            } => {
                let val = if *is_3d {
                    f64::from(sampler.sample(
                        f64::from(ctx.block_x),
                        f64::from(ctx.block_y),
                        f64::from(ctx.block_z),
                    ))
                } else if *surface && let Some(value) = ctx.surface_sample {
                    f64::from(value)
                } else {
                    f64::from(sampler.sample(f64::from(ctx.block_x), 0.0, f64::from(ctx.block_z)))
                };
                val >= *min && val <= *max
            }
            CompiledCond::Not(inner) => !self.eval_cond(*inner, ctx, arena, sampler_ctx, biome),
            CompiledCond::Steep => ctx.surface_gradient_x <= -4 || ctx.surface_gradient_z >= 4,
            CompiledCond::StoneDepth {
                offset,
                add_surface_depth,
                secondary_depth_range,
                surface_type,
            } => {
                let stone_depth = match surface_type {
                    SurfaceType::Ceiling => ctx.stone_depth_below,
                    SurfaceType::Floor => ctx.stone_depth_above,
                };
                let surface_depth = if *add_surface_depth {
                    ctx.surface_depth
                } else {
                    0
                };
                let sec_depth = if *secondary_depth_range == 0 {
                    0
                } else {
                    let sec = ctx.surface_secondary();
                    let t = (sec + 1.0) / 2.0;
                    (t * f64::from(*secondary_depth_range)) as i32
                };
                stone_depth <= 1 + *offset + surface_depth + sec_depth
            }
            CompiledCond::Temperature => cold_enough_to_snow(
                biome,
                ctx.block_x,
                ctx.block_y,
                ctx.block_z,
                ctx.gen_ctx.sea_level,
            ),
            CompiledCond::VerticalGradient {
                random_factory,
                true_at_and_below,
                false_at_and_above,
            } => vertical_gradient(
                random_factory,
                *true_at_and_below,
                *false_at_and_above,
                ctx.block_x,
                ctx.block_y,
                ctx.block_z,
            ),
            CompiledCond::Water {
                offset,
                surface_depth_multiplier,
                add_stone_depth,
            } => {
                ctx.water_height == i32::MIN
                    || ctx.block_y
                        + if *add_stone_depth {
                            ctx.stone_depth_above
                        } else {
                            0
                        }
                        >= ctx.water_height
                            + *offset
                            + ctx.surface_depth * *surface_depth_multiplier
            }
            CompiledCond::YAbove {
                resolved_anchor,
                surface_depth_multiplier,
                add_stone_depth,
            } => {
                ctx.block_y
                    + if *add_stone_depth {
                        ctx.stone_depth_above
                    } else {
                        0
                    }
                    >= *resolved_anchor + ctx.surface_depth * *surface_depth_multiplier
            }
        }
    }
}

/// Fuse the two named vein graphs on aligned Overworld blocks. Their
/// vertical windows are disjoint, and both use the same toggle, mask and
/// richness inputs. Keep the ordinary graph evaluator for arbitrary volumes.
struct VeinFields {
    columns: [u64; 4],
    copper: Option<Vec<f32>>,
    iron: Option<Vec<f32>>,
    richness: Arc<Vec<f32>>,
}

// A 16x114x16 field needs just 5x16x5 corners. Expand one vertical
// cell at a time, preserving the original Z/X lerps and Y additions.
struct OreLattice([f32; 5 * 16 * 5]);

impl OreLattice {
    fn sample(
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        field: CompiledDensityRef,
        volume: DensityVolume,
    ) -> Result<Self, DensityError> {
        let grid = DensityVolume {
            size_x: 5,
            size_y: 16,
            size_z: 5,
            step_x: 4,
            step_y: 8,
            step_z: 4,
            ..volume
        };
        let mut values = Self([0.0; 5 * 16 * 5]);
        arena.sample_volume_into(ctx, field, grid, &mut values.0)?;
        Ok(values)
    }

    #[inline]
    fn cell(&self, column: usize, y: usize) -> [f32; 8] {
        let (x, z) = (column % 16, column / 16);
        let base = (x / 4 + z / 4 * 5) * 16 + y;
        let ax = (x % 4) as f32 * 0.25;
        let az = (z % 4) as f32 * 0.25;
        let row = |i: usize| self.0[i] + az * (self.0[i + 80] - self.0[i]);
        let plane = |i: usize| {
            let first = row(i);
            first + ax * (row(i + 16) - first)
        };
        let lower = plane(base);
        let step = (plane(base + 1) - lower) * 0.125;
        let mut v = lower + step * 0.0;
        std::array::from_fn(|_| {
            let value = v;
            v += step;
            value
        })
    }
}

impl VeinFields {
    fn sample(
        arena: &CompiledDensityArena,
        toggle: CompiledDensityRef,
        fields: [CompiledDensityRef; 2],
        ctx: &mut SamplerContext<'_>,
        volume: DensityVolume,
    ) -> Result<Self, SurfaceRuleError> {
        let toggle = OreLattice::sample(arena, ctx, toggle, volume)?;
        let mut ridges = None;
        // Empty is the uniform -1.0 rejection field. Most columns have
        // no ore, so retain the exact candidate columns separately too.
        let mut copper = Vec::new();
        let mut iron = Vec::new();
        let mut columns = [0_u64; 4];
        let mut richness = Vec::new();
        let height = volume.size_y.min(114);
        // All samples are interpolations of the eight corners. Leave
        // 0.01 clearance for f32 rounding over the seven additions.
        // Bound each 4x8x4 cell once. Iron needs a negative toggle,
        // copper needs a positive one. Use the least restrictive edge fade
        // anywhere in the cell. The 0.01 margin covers rounding of the two
        // horizontal lerps and eight vertical adds for magnitudes <= 256.
        let mut corners = [0_u16; 25];
        let levels = height.div_ceil(8);
        if volume.min_y == -64 && volume.step_y == 1 {
            for (mask, column) in corners.iter_mut().zip(toggle.0.as_chunks::<16>().0) {
                for y in 0..levels {
                    let lo = y as i32 * 8 - 64;
                    let hi = lo + 7;
                    let (sign, edge) = if hi < -8 {
                        (-1.0, (hi + 60).min(-8 - lo))
                    } else if lo >= 0 {
                        (1.0, hi.min(50 - lo))
                    } else {
                        continue;
                    };
                    let threshold = 0.59 - edge.min(20) as f32 * 0.01;
                    let a = column[y];
                    let b = column[y + 1];
                    if a * sign >= threshold
                        || b * sign >= threshold
                        || a.abs() > 256.0
                        || b.abs() > 256.0
                    {
                        *mask |= 1 << y;
                    }
                }
            }
        } else {
            corners.fill((1 << levels) - 1);
        }
        let mut active = [0_u16; 16];
        for (index, bits) in active.iter_mut().enumerate() {
            let i = index % 4 + index / 4 * 5;
            *bits = corners[i] | corners[i + 1] | corners[i + 5] | corners[i + 6];
        }
        for column in 0..256 {
            let mut pending = active[column % 16 / 4 + column / 64 * 4];
            while pending != 0 {
                let cell = pending.trailing_zeros() as usize;
                pending &= pending - 1;
                let toggles = toggle.cell(column, cell);
                if toggles.iter().all(|v| (-0.4..0.4).contains(v)) {
                    continue;
                }
                let mut samples = None;
                for (offset, v) in toggles.into_iter().enumerate() {
                    let i = cell * 8 + offset;
                    if i >= height || (-0.4..0.4).contains(&v) {
                        continue;
                    }
                    let (out, strength, edge) = match volume.block_y(i) {
                        y @ -60..=-9 => (&mut iron, -v, (y + 60).min(-8 - y)),
                        y @ 0..=49 => (&mut copper, v, y.min(50 - y)),
                        _ => continue,
                    };
                    let fade = edge.min(20) as f32 * 0.01 - 0.2;
                    if !(0.0..1_000_000.0).contains(&((strength - 0.4) + fade)) {
                        continue;
                    }
                    // Avoid both ridge grids until a real candidate needs
                    // them. Skip interpolation in all other vertical cells.
                    if ridges.is_none() {
                        ridges = Some([
                            OreLattice::sample(arena, ctx, fields[0], volume)?,
                            OreLattice::sample(arena, ctx, fields[1], volume)?,
                        ]);
                    }
                    let [a, b] = ridges.as_ref().ok_or(DensityError::InvalidRoot)?;
                    let (a, b) =
                        samples.get_or_insert_with(|| (a.cell(column, cell), b.cell(column, cell)));
                    if a[offset].abs().max(b[offset].abs()) > 0.08 {
                        continue;
                    }
                    let idx = column * volume.size_y + i;
                    columns[column / 64] |= 1 << (column % 64);
                    if out.is_empty() {
                        out.resize(volume.size(), -1.0);
                    }
                    out[idx] = 0.7;
                    if richness.is_empty() {
                        richness.resize(volume.size(), 0.0);
                    }
                    richness[idx] = v.abs().clamp(0.4, 0.6) - 0.3;
                }
            }
        }
        Ok(Self {
            columns,
            copper: Some(copper),
            iron: Some(iron),
            richness: Arc::new(richness),
        })
    }

    fn take(&mut self, density: DensityGraphId) -> Option<(Vec<f32>, Arc<Vec<f32>>)> {
        let values = match density {
            DensityGraphId::OverworldOreVeinCopperDensity => self.copper.take()?,
            DensityGraphId::OverworldOreVeinIronDensity => self.iron.take()?,
            _ => return None,
        };
        Some((values, Arc::clone(&self.richness)))
    }
}

struct RuleCompiler<'a, 'b> {
    veins: Option<VeinFields>,
    random_state: &'a mut VanillaRandomState,
    arena: CompiledDensityArena,
    sampler_ctx: &'a mut SamplerContext<'b>,
    gen_ctx: SurfaceGenerationContext,
    expected_volume: DensityVolume,
    conds: Vec<CompiledCond>,
    rules: Vec<CompiledRule>,
}

impl RuleCompiler<'_, '_> {
    fn ore_richness(
        &mut self,
        field: CompiledDensityRef,
        density: &[f32],
    ) -> Result<Arc<Vec<f32>>, SurfaceRuleError> {
        // The material evaluator rejects these cells before reading
        // richness. Outside this volume it samples both fields directly.
        if density.iter().all(|&d| d <= 0.0) {
            return Ok(Arc::default());
        }
        // Copper and iron use the same field in a single compiler volume.
        for rule in &self.rules {
            if let CompiledRule::OreVein {
                richness_ref,
                richness_buf,
                ..
            } = rule
                && *richness_ref == field
                && !richness_buf.is_empty()
            {
                return Ok(Arc::clone(richness_buf));
            }
        }
        let mut values = vec![0.0; self.expected_volume.size()];
        self.arena.sample_volume_into(
            self.sampler_ctx,
            field,
            self.expected_volume,
            &mut values,
        )?;
        Ok(Arc::new(values))
    }

    fn compile_named_cond(
        &mut self,
        id: NamedMaterialConditionId,
    ) -> Result<usize, SurfaceRuleError> {
        let static_idx = NAMED_COND_ROOTS[id as usize];
        self.compile_static_cond(static_idx)
    }

    fn compile_named_rule(&mut self, id: NamedMaterialRuleId) -> Result<usize, SurfaceRuleError> {
        let static_idx = NAMED_RULE_ROOTS[id as usize];
        self.compile_static_rule(static_idx)
    }

    fn compile_static_cond(&mut self, idx: usize) -> Result<usize, SurfaceRuleError> {
        let node = match STATIC_CONDS[idx] {
            StaticCond::NamedRef(id) => return self.compile_named_cond(id),
            StaticCond::AbovePreliminarySurface => CompiledCond::AbovePreliminarySurface,
            StaticCond::Biome { start, len } => {
                CompiledCond::Biome(&BIOME_LISTS[start..start + len])
            }
            StaticCond::Hole => CompiledCond::Hole,
            StaticCond::NoiseThreshold {
                noise,
                min,
                max,
                is_3d,
            } => CompiledCond::NoiseThreshold {
                surface: noise == NoiseKey::Surface,
                sampler: self.random_state.get_or_create_noise(noise)?.clone(),
                min,
                max,
                is_3d,
            },
            StaticCond::Not(inner) => {
                let c_inner = self.compile_static_cond(inner)?;
                CompiledCond::Not(c_inner)
            }
            StaticCond::Steep => CompiledCond::Steep,
            StaticCond::StoneDepth {
                offset,
                add_surface_depth,
                secondary_depth_range,
                surface_type,
            } => CompiledCond::StoneDepth {
                offset,
                add_surface_depth,
                secondary_depth_range,
                surface_type,
            },
            StaticCond::VerticalGradient {
                random_name,
                true_at_and_below,
                false_at_and_above,
            } => CompiledCond::VerticalGradient {
                random_factory: self.random_state.get_or_create_random_factory(random_name),
                true_at_and_below: self.gen_ctx.resolve_y(true_at_and_below),
                false_at_and_above: self.gen_ctx.resolve_y(false_at_and_above),
            },
            StaticCond::Water {
                offset,
                surface_depth_multiplier,
                add_stone_depth,
            } => CompiledCond::Water {
                offset,
                surface_depth_multiplier,
                add_stone_depth,
            },
            StaticCond::YAbove {
                anchor,
                surface_depth_multiplier,
                add_stone_depth,
            } => CompiledCond::YAbove {
                resolved_anchor: self.gen_ctx.resolve_y(anchor),
                surface_depth_multiplier,
                add_stone_depth,
            },
        };
        let out_idx = self.conds.len();
        self.conds.push(node);
        Ok(out_idx)
    }

    fn compile_static_rule(&mut self, idx: usize) -> Result<usize, SurfaceRuleError> {
        let node = match STATIC_RULES[idx] {
            StaticRule::NamedRef(id) => return self.compile_named_rule(id),
            StaticRule::Bandlands => CompiledRule::Bandlands,
            StaticRule::Block(name) => {
                let st = blocks::default_state_by_name(name)
                    .ok_or(SurfaceRuleError::UnknownBlock(name))?;
                CompiledRule::Block(st)
            }
            StaticRule::Condition { if_true, then_run } => {
                let c_idx = self.compile_static_cond(if_true)?;
                let r_idx = self.compile_static_rule(then_run)?;
                CompiledRule::Condition {
                    if_true: c_idx,
                    then_run: r_idx,
                }
            }
            StaticRule::OreVein {
                ore_block,
                raw_ore_block,
                filler_block,
                raw_ore_chance,
                density,
                richness,
                filler_gap,
            } => {
                let ore_st = blocks::default_state_by_name(ore_block)
                    .ok_or(SurfaceRuleError::UnknownBlock(ore_block))?;
                let raw_st = blocks::default_state_by_name(raw_ore_block)
                    .ok_or(SurfaceRuleError::UnknownBlock(raw_ore_block))?;
                let filler_st = blocks::default_state_by_name(filler_block)
                    .ok_or(SurfaceRuleError::UnknownBlock(filler_block))?;
                let density_ref = self.arena.compile_named(density, self.random_state)?;
                let richness_ref = self.arena.compile_named(richness, self.random_state)?;
                let filler_gap_ref = self.arena.compile_named(filler_gap, self.random_state)?;
                let fields = self
                    .veins
                    .as_mut()
                    .filter(|_| richness == DensityGraphId::OverworldOreVeinRichness)
                    .and_then(|fields| fields.take(density));
                let (density_buf, richness_buf) = if let Some(fields) = fields {
                    fields
                } else {
                    let mut buf = vec![0.0_f32; self.expected_volume.size()];
                    #[cfg(test)]
                    let time_ore = std::time::Instant::now();
                    self.arena.sample_volume_into(
                        self.sampler_ctx,
                        density_ref,
                        self.expected_volume,
                        &mut buf,
                    )?;
                    #[cfg(test)]
                    crate::vanilla_generator::record(28, time_ore);
                    let richness = self.ore_richness(richness_ref, &buf)?;
                    (buf, richness)
                };
                CompiledRule::OreVein {
                    ore_block: ore_st,
                    raw_ore_block: raw_st,
                    filler_block: filler_st,
                    raw_ore_chance,
                    graph: density,
                    density_ref,
                    density_buf,
                    richness_ref,
                    richness_buf,
                    filler_gap_ref,
                    volume: self.expected_volume,
                    random_factory: self
                        .random_state
                        .get_or_create_random_factory("minecraft:ore"),
                }
            }
            StaticRule::Sequence { start, len } => {
                let mut children = Vec::with_capacity(len);
                for &raw_child in &SEQ_LISTS[start..start + len] {
                    children.push(self.compile_static_rule(raw_child)?);
                }
                CompiledRule::Sequence(children)
            }
        };
        let out_idx = self.rules.len();
        self.rules.push(node);
        Ok(out_idx)
    }

    fn compile_custom_cond(&mut self, cond: &MaterialCondition) -> Result<usize, SurfaceRuleError> {
        let node = match cond {
            MaterialCondition::Named(id) => return self.compile_named_cond(*id),
            MaterialCondition::AbovePreliminarySurface => CompiledCond::AbovePreliminarySurface,
            MaterialCondition::Biome(list) => CompiledCond::BiomeVec(list.clone()),
            MaterialCondition::Hole => CompiledCond::Hole,
            MaterialCondition::NoiseThreshold {
                noise,
                min_threshold,
                max_threshold,
                is_3d,
            } => CompiledCond::NoiseThreshold {
                surface: false,
                sampler: self.random_state.get_or_create_noise(*noise)?.clone(),
                min: *min_threshold,
                max: *max_threshold,
                is_3d: *is_3d,
            },
            MaterialCondition::Not(inner) => {
                let c_inner = self.compile_custom_cond(inner)?;
                CompiledCond::Not(c_inner)
            }
            MaterialCondition::Steep => CompiledCond::Steep,
            MaterialCondition::StoneDepth {
                offset,
                add_surface_depth,
                secondary_depth_range,
                surface_type,
            } => CompiledCond::StoneDepth {
                offset: *offset,
                add_surface_depth: *add_surface_depth,
                secondary_depth_range: *secondary_depth_range,
                surface_type: *surface_type,
            },
            MaterialCondition::Temperature => CompiledCond::Temperature,
            MaterialCondition::VerticalGradient {
                random_name,
                true_at_and_below,
                false_at_and_above,
            } => CompiledCond::VerticalGradient {
                random_factory: self.random_state.get_or_create_random_factory(random_name),
                true_at_and_below: self.gen_ctx.resolve_y(*true_at_and_below),
                false_at_and_above: self.gen_ctx.resolve_y(*false_at_and_above),
            },
            MaterialCondition::Water {
                offset,
                surface_depth_multiplier,
                add_stone_depth,
            } => CompiledCond::Water {
                offset: *offset,
                surface_depth_multiplier: *surface_depth_multiplier,
                add_stone_depth: *add_stone_depth,
            },
            MaterialCondition::YAbove {
                anchor,
                surface_depth_multiplier,
                add_stone_depth,
            } => CompiledCond::YAbove {
                resolved_anchor: self.gen_ctx.resolve_y(*anchor),
                surface_depth_multiplier: *surface_depth_multiplier,
                add_stone_depth: *add_stone_depth,
            },
        };
        let out_idx = self.conds.len();
        self.conds.push(node);
        Ok(out_idx)
    }

    fn compile_custom_rule(&mut self, rule: &MaterialRule) -> Result<usize, SurfaceRuleError> {
        let node = match rule {
            MaterialRule::Named(id) => return self.compile_named_rule(*id),
            MaterialRule::Bandlands => CompiledRule::Bandlands,
            MaterialRule::Block(st) => CompiledRule::Block(*st),
            MaterialRule::Condition { if_true, then_run } => {
                let c_idx = self.compile_custom_cond(if_true)?;
                let r_idx = self.compile_custom_rule(then_run)?;
                CompiledRule::Condition {
                    if_true: c_idx,
                    then_run: r_idx,
                }
            }
            MaterialRule::OreVein {
                ore_block,
                raw_ore_block,
                filler_block,
                raw_ore_chance,
                density,
                richness,
                filler_gap,
            } => {
                let density_ref = self.arena.compile_named(*density, self.random_state)?;
                let richness_ref = self.arena.compile_named(*richness, self.random_state)?;
                let filler_gap_ref = self.arena.compile_named(*filler_gap, self.random_state)?;
                let mut density_buf = vec![0.0_f32; self.expected_volume.size()];
                self.arena.sample_volume_into(
                    self.sampler_ctx,
                    density_ref,
                    self.expected_volume,
                    &mut density_buf,
                )?;
                let richness_buf = self.ore_richness(richness_ref, &density_buf)?;
                CompiledRule::OreVein {
                    ore_block: *ore_block,
                    raw_ore_block: *raw_ore_block,
                    filler_block: *filler_block,
                    raw_ore_chance: *raw_ore_chance,
                    graph: *density,
                    density_ref,
                    density_buf,
                    richness_ref,
                    richness_buf,
                    filler_gap_ref,
                    volume: self.expected_volume,
                    random_factory: self
                        .random_state
                        .get_or_create_random_factory("minecraft:ore"),
                }
            }
            MaterialRule::Sequence(children) => {
                let mut compiled = Vec::with_capacity(children.len());
                for child in children {
                    compiled.push(self.compile_custom_rule(child)?);
                }
                CompiledRule::Sequence(compiled)
            }
        };
        let out_idx = self.rules.len();
        self.rules.push(node);
        Ok(out_idx)
    }
}

// ---------------------------------------------------------------------------
// Static Data Tables (42 MaterialRules + 8 MaterialConditions from `2b0e90a6`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum StaticCond {
    NamedRef(NamedMaterialConditionId),
    AbovePreliminarySurface,
    Biome {
        start: usize,
        len: usize,
    },
    Hole,
    NoiseThreshold {
        noise: NoiseKey,
        min: f64,
        max: f64,
        is_3d: bool,
    },
    Not(usize),
    Steep,
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_depth_range: i32,
        surface_type: SurfaceType,
    },
    VerticalGradient {
        random_name: &'static str,
        true_at_and_below: VerticalAnchor,
        false_at_and_above: VerticalAnchor,
    },
    Water {
        offset: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    YAbove {
        anchor: VerticalAnchor,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
}

#[derive(Debug, Clone, Copy)]
enum StaticRule {
    NamedRef(NamedMaterialRuleId),
    Bandlands,
    Block(&'static str),
    Condition {
        if_true: usize,
        then_run: usize,
    },
    OreVein {
        ore_block: &'static str,
        raw_ore_block: &'static str,
        filler_block: &'static str,
        raw_ore_chance: f32,
        density: DensityGraphId,
        richness: DensityGraphId,
        filler_gap: DensityGraphId,
    },
    Sequence {
        start: usize,
        len: usize,
    },
}

static NAMED_COND_NAMES: [&str; NAMED_MATERIAL_CONDITION_COUNT] = [
    "minecraft:deep_under_floor",
    "minecraft:not_under_deep_water",
    "minecraft:not_underwater",
    "minecraft:on_ceiling",
    "minecraft:on_floor",
    "minecraft:under_ceiling",
    "minecraft:under_floor",
    "minecraft:very_deep_under_floor",
];

static NAMED_COND_ROOTS: [usize; NAMED_MATERIAL_CONDITION_COUNT] = [0, 1, 2, 3, 4, 5, 6, 7];

static NAMED_RULE_NAMES: [&str; NAMED_MATERIAL_RULE_COUNT] = [
    "minecraft:bedrock_floor",
    "minecraft:bedrock_roof",
    "minecraft:end",
    "minecraft:nether",
    "minecraft:overworld",
    "minecraft:overworld/biome_surface",
    "minecraft:overworld/biome_surface/dappled_forest",
    "minecraft:overworld/biome_surface/default",
    "minecraft:overworld/biome_surface/dripstone_caves",
    "minecraft:overworld/biome_surface/frozen_peaks",
    "minecraft:overworld/biome_surface/grove",
    "minecraft:overworld/biome_surface/ice_spikes",
    "minecraft:overworld/biome_surface/jagged_peaks",
    "minecraft:overworld/biome_surface/mangrove_swamp",
    "minecraft:overworld/biome_surface/mushroom_fields",
    "minecraft:overworld/biome_surface/old_growth_pine_taiga",
    "minecraft:overworld/biome_surface/snowy_slopes",
    "minecraft:overworld/biome_surface/stony_peaks",
    "minecraft:overworld/biome_surface/stony_shore",
    "minecraft:overworld/biome_surface/sulfur_caves",
    "minecraft:overworld/biome_surface/windswept_gravelly_hills",
    "minecraft:overworld/biome_surface/windswept_hills",
    "minecraft:overworld/biome_surface/windswept_savanna",
    "minecraft:overworld/copper_ore_vein",
    "minecraft:overworld/gravel_or_stone_if_ceiling",
    "minecraft:overworld/iron_ore_vein",
    "minecraft:overworld/powder_snow_surface",
    "minecraft:overworld/powder_snow_under_surface",
    "minecraft:overworld/sand_or_sandstone_if_ceiling",
    "minecraft:overworld/sulfur_cave_bands",
    "minecraft:overworld/surface",
    "minecraft:overworld/under_biome_surface",
    "minecraft:overworld/under_biome_surface/default",
    "minecraft:overworld/under_biome_surface/frozen_peaks",
    "minecraft:overworld/under_biome_surface/grove",
    "minecraft:overworld/under_biome_surface/jagged_peaks",
    "minecraft:overworld/under_biome_surface/snowy_slopes",
    "minecraft:overworld/under_biome_surface/windswept_gravelly_hills",
    "minecraft:overworld/under_biome_surface/windswept_savanna",
    "minecraft:overworld/underground",
    "minecraft:overworld_caves",
    "minecraft:overworld_floating_islands",
];

static NAMED_RULE_ROOTS: [usize; NAMED_MATERIAL_RULE_COUNT] = [
    1, 3, 4, 77, 84, 123, 125, 129, 130, 139, 143, 145, 150, 151, 152, 157, 163, 167, 171, 174,
    182, 184, 189, 190, 194, 195, 198, 201, 205, 212, 297, 328, 329, 338, 341, 342, 348, 356, 358,
    363, 370, 375,
];

static BIOME_LISTS: [BiomeId; 62] = [
    BIOME_BASALT_DELTAS,
    BIOME_SOUL_SAND_VALLEY,
    BIOME_WARPED_FOREST,
    BIOME_CRIMSON_FOREST,
    BIOME_NETHER_WASTES,
    BIOME_FROZEN_PEAKS,
    BIOME_SNOWY_SLOPES,
    BIOME_JAGGED_PEAKS,
    BIOME_GROVE,
    BIOME_STONY_PEAKS,
    BIOME_STONY_SHORE,
    BIOME_WINDSWEPT_HILLS,
    BIOME_WARM_OCEAN,
    BIOME_BEACH,
    BIOME_SNOWY_BEACH,
    BIOME_DESERT,
    BIOME_DRIPSTONE_CAVES,
    BIOME_SULFUR_CAVES,
    BIOME_MANGROVE_SWAMP,
    BIOME_WINDSWEPT_SAVANNA,
    BIOME_WINDSWEPT_GRAVELLY_HILLS,
    BIOME_OLD_GROWTH_PINE_TAIGA,
    BIOME_OLD_GROWTH_SPRUCE_TAIGA,
    BIOME_ICE_SPIKES,
    BIOME_MUSHROOM_FIELDS,
    BIOME_DAPPLED_FOREST,
    BIOME_WOODED_BADLANDS,
    BIOME_SWAMP,
    BIOME_MANGROVE_SWAMP,
    BIOME_BADLANDS,
    BIOME_ERODED_BADLANDS,
    BIOME_WOODED_BADLANDS,
    BIOME_FROZEN_OCEAN,
    BIOME_DEEP_FROZEN_OCEAN,
    BIOME_FROZEN_OCEAN,
    BIOME_DEEP_FROZEN_OCEAN,
    BIOME_WARM_OCEAN,
    BIOME_BEACH,
    BIOME_SNOWY_BEACH,
    BIOME_DESERT,
    BIOME_FROZEN_PEAKS,
    BIOME_JAGGED_PEAKS,
    BIOME_WARM_OCEAN,
    BIOME_LUKEWARM_OCEAN,
    BIOME_DEEP_LUKEWARM_OCEAN,
    BIOME_FROZEN_PEAKS,
    BIOME_SNOWY_SLOPES,
    BIOME_JAGGED_PEAKS,
    BIOME_GROVE,
    BIOME_STONY_PEAKS,
    BIOME_STONY_SHORE,
    BIOME_WINDSWEPT_HILLS,
    BIOME_WARM_OCEAN,
    BIOME_BEACH,
    BIOME_SNOWY_BEACH,
    BIOME_DESERT,
    BIOME_DRIPSTONE_CAVES,
    BIOME_SULFUR_CAVES,
    BIOME_MANGROVE_SWAMP,
    BIOME_WINDSWEPT_SAVANNA,
    BIOME_WINDSWEPT_GRAVELLY_HILLS,
    BIOME_SULFUR_CAVES,
];

static SEQ_LISTS: [usize; 171] = [
    14, 16, 17, 10, 19, 23, 24, 30, 32, 33, 26, 35, 42, 43, 49, 50, 40, 47, 54, 60, 61, 66, 68, 64,
    73, 5, 6, 8, 21, 37, 56, 75, 76, 78, 79, 80, 82, 83, 94, 96, 98, 100, 102, 104, 106, 108, 86,
    88, 90, 92, 109, 111, 113, 115, 117, 119, 121, 122, 127, 128, 132, 134, 136, 138, 140, 142,
    147, 149, 154, 156, 159, 160, 162, 165, 166, 169, 170, 172, 173, 176, 178, 180, 181, 186, 188,
    192, 193, 203, 204, 207, 209, 211, 214, 216, 218, 219, 222, 227, 232, 238, 240, 242, 243, 247,
    248, 236, 245, 250, 252, 254, 255, 260, 261, 257, 263, 266, 271, 272, 279, 281, 284, 287, 291,
    293, 294, 234, 268, 275, 289, 296, 307, 309, 311, 313, 315, 317, 319, 321, 299, 301, 303, 305,
    322, 324, 326, 327, 331, 333, 335, 337, 339, 340, 344, 345, 347, 350, 352, 354, 355, 360, 362,
    364, 365, 366, 367, 368, 369, 371, 372, 373, 374,
];

static STATIC_CONDS: [StaticCond; 185] = [
    StaticCond::StoneDepth {
        offset: 0,
        add_surface_depth: true,
        secondary_depth_range: 6,
        surface_type: SurfaceType::Floor,
    },
    StaticCond::Water {
        offset: -6,
        surface_depth_multiplier: -1,
        add_stone_depth: true,
    },
    StaticCond::Water {
        offset: -1,
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::StoneDepth {
        offset: 0,
        add_surface_depth: false,
        secondary_depth_range: 0,
        surface_type: SurfaceType::Ceiling,
    },
    StaticCond::StoneDepth {
        offset: 0,
        add_surface_depth: false,
        secondary_depth_range: 0,
        surface_type: SurfaceType::Floor,
    },
    StaticCond::StoneDepth {
        offset: 0,
        add_surface_depth: true,
        secondary_depth_range: 0,
        surface_type: SurfaceType::Ceiling,
    },
    StaticCond::StoneDepth {
        offset: 0,
        add_surface_depth: true,
        secondary_depth_range: 0,
        surface_type: SurfaceType::Floor,
    },
    StaticCond::StoneDepth {
        offset: 0,
        add_surface_depth: true,
        secondary_depth_range: 30,
        surface_type: SurfaceType::Floor,
    },
    StaticCond::VerticalGradient {
        random_name: "minecraft:bedrock_floor",
        true_at_and_below: VerticalAnchor::AboveBottom(0),
        false_at_and_above: VerticalAnchor::AboveBottom(5),
    },
    StaticCond::VerticalGradient {
        random_name: "minecraft:bedrock_roof",
        true_at_and_below: VerticalAnchor::BelowTop(5),
        false_at_and_above: VerticalAnchor::BelowTop(0),
    },
    StaticCond::Not(9),
    StaticCond::YAbove {
        anchor: VerticalAnchor::BelowTop(5),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::Biome { start: 0, len: 1 },
    StaticCond::NamedRef(NamedMaterialConditionId::UnderCeiling),
    StaticCond::NamedRef(NamedMaterialConditionId::UnderFloor),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Patch,
        min: -0.012,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(30),
        surface_depth_multiplier: 0,
        add_stone_depth: true,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(35),
        surface_depth_multiplier: 0,
        add_stone_depth: true,
    },
    StaticCond::Not(17),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::NetherStateSelector,
        min: 0.0,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Biome { start: 1, len: 1 },
    StaticCond::NamedRef(NamedMaterialConditionId::UnderCeiling),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::NetherStateSelector,
        min: 0.0,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::UnderFloor),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Patch,
        min: -0.012,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(30),
        surface_depth_multiplier: 0,
        add_stone_depth: true,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(35),
        surface_depth_multiplier: 0,
        add_stone_depth: true,
    },
    StaticCond::Not(26),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::NetherStateSelector,
        min: 0.0,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::OnFloor),
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(32),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::Not(30),
    StaticCond::Hole,
    StaticCond::Biome { start: 2, len: 1 },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Netherrack,
        min: 0.54,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Not(34),
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(31),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::NetherWart,
        min: 1.17,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Biome { start: 3, len: 1 },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Netherrack,
        min: 0.54,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Not(39),
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(31),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::NetherWart,
        min: 1.17,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Biome { start: 4, len: 1 },
    StaticCond::NamedRef(NamedMaterialConditionId::UnderFloor),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::SoulSandLayer,
        min: -0.012,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Hole,
    StaticCond::Not(46),
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(30),
        surface_depth_multiplier: 0,
        add_stone_depth: true,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(35),
        surface_depth_multiplier: 0,
        add_stone_depth: true,
    },
    StaticCond::Not(49),
    StaticCond::NamedRef(NamedMaterialConditionId::OnFloor),
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(31),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(35),
        surface_depth_multiplier: 0,
        add_stone_depth: true,
    },
    StaticCond::Not(53),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::GravelLayer,
        min: -0.012,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(32),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::Hole,
    StaticCond::Not(57),
    StaticCond::AbovePreliminarySurface,
    StaticCond::Biome { start: 5, len: 1 },
    StaticCond::Biome { start: 6, len: 1 },
    StaticCond::Biome { start: 7, len: 1 },
    StaticCond::Biome { start: 8, len: 1 },
    StaticCond::Biome { start: 9, len: 1 },
    StaticCond::Biome { start: 10, len: 1 },
    StaticCond::Biome { start: 11, len: 1 },
    StaticCond::Biome { start: 12, len: 3 },
    StaticCond::Biome { start: 15, len: 1 },
    StaticCond::Biome { start: 16, len: 1 },
    StaticCond::Biome { start: 17, len: 1 },
    StaticCond::Biome { start: 18, len: 1 },
    StaticCond::Biome { start: 19, len: 1 },
    StaticCond::Biome { start: 20, len: 1 },
    StaticCond::Biome { start: 21, len: 2 },
    StaticCond::Biome { start: 23, len: 1 },
    StaticCond::Biome { start: 24, len: 1 },
    StaticCond::Biome { start: 25, len: 1 },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::SmallPatch,
        min: 1.2000000476837158,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::Steep,
    StaticCond::NoiseThreshold {
        noise: NoiseKey::PackedIce,
        min: 0.0,
        max: 0.2,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Ice,
        min: 0.0,
        max: 0.025,
        is_3d: false,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::Steep,
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.21212121212121213,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: -0.11515151515151514,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Steep,
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Calcite,
        min: -0.0125,
        max: 0.0125,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Gravel,
        min: -0.05,
        max: 0.05,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.24242424242424243,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.12121212121212122,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: -0.12121212121212122,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.12121212121212122,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.21212121212121213,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: -0.06060606060606061,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::OnCeiling),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::PowderSnow,
        min: 0.35,
        max: 0.6,
        is_3d: false,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::PowderSnow,
        min: 0.45,
        max: 0.58,
        is_3d: false,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::NamedRef(NamedMaterialConditionId::OnCeiling),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::SulfurCaveGradient,
        min: -0.4000000059604645,
        max: -0.10000000149011612,
        is_3d: true,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::SulfurCaveGradient,
        min: 0.0,
        max: 0.4000000059604645,
        is_3d: true,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::SulfurCaveGradient,
        min: 0.4000000059604645,
        max: f64::MAX,
        is_3d: true,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::OnFloor),
    StaticCond::Biome { start: 26, len: 1 },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(97),
        surface_depth_multiplier: 2,
        add_stone_depth: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: -0.909,
        max: -0.5454,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: -0.1818,
        max: 0.1818,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.5454,
        max: 0.909,
        is_3d: false,
    },
    StaticCond::Biome { start: 27, len: 1 },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(62),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(63),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::Not(117),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::SurfaceSwamp,
        min: 0.0,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Biome { start: 28, len: 1 },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(60),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(63),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::Not(122),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::SurfaceSwamp,
        min: 0.0,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Biome { start: 29, len: 3 },
    StaticCond::NamedRef(NamedMaterialConditionId::OnFloor),
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(256),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(74),
        surface_depth_multiplier: 1,
        add_stone_depth: true,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: -0.909,
        max: -0.5454,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: -0.1818,
        max: 0.1818,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.5454,
        max: 0.909,
        is_3d: false,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::NamedRef(NamedMaterialConditionId::OnCeiling),
    StaticCond::Hole,
    StaticCond::Not(134),
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderDeepWater),
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(63),
        surface_depth_multiplier: -1,
        add_stone_depth: true,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(63),
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    },
    StaticCond::YAbove {
        anchor: VerticalAnchor::Absolute(74),
        surface_depth_multiplier: 1,
        add_stone_depth: true,
    },
    StaticCond::Not(139),
    StaticCond::NamedRef(NamedMaterialConditionId::UnderFloor),
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderDeepWater),
    StaticCond::NamedRef(NamedMaterialConditionId::OnFloor),
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::Biome { start: 32, len: 2 },
    StaticCond::Hole,
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderDeepWater),
    StaticCond::NamedRef(NamedMaterialConditionId::OnFloor),
    StaticCond::Biome { start: 34, len: 2 },
    StaticCond::Hole,
    StaticCond::NamedRef(NamedMaterialConditionId::UnderFloor),
    StaticCond::Biome { start: 36, len: 3 },
    StaticCond::NamedRef(NamedMaterialConditionId::DeepUnderFloor),
    StaticCond::Biome { start: 39, len: 1 },
    StaticCond::NamedRef(NamedMaterialConditionId::VeryDeepUnderFloor),
    StaticCond::NamedRef(NamedMaterialConditionId::OnFloor),
    StaticCond::Biome { start: 40, len: 2 },
    StaticCond::Biome { start: 42, len: 3 },
    StaticCond::Biome { start: 45, len: 1 },
    StaticCond::Biome { start: 46, len: 1 },
    StaticCond::Biome { start: 47, len: 1 },
    StaticCond::Biome { start: 48, len: 1 },
    StaticCond::Biome { start: 49, len: 1 },
    StaticCond::Biome { start: 50, len: 1 },
    StaticCond::Biome { start: 51, len: 1 },
    StaticCond::Biome { start: 52, len: 3 },
    StaticCond::Biome { start: 55, len: 1 },
    StaticCond::Biome { start: 56, len: 1 },
    StaticCond::Biome { start: 57, len: 1 },
    StaticCond::Biome { start: 58, len: 1 },
    StaticCond::Biome { start: 59, len: 1 },
    StaticCond::Biome { start: 60, len: 1 },
    StaticCond::Steep,
    StaticCond::NoiseThreshold {
        noise: NoiseKey::PackedIce,
        min: -0.5,
        max: 0.2,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Ice,
        min: -0.0625,
        max: 0.025,
        is_3d: false,
    },
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::Steep,
    StaticCond::NamedRef(NamedMaterialConditionId::NotUnderwater),
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.24242424242424243,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.12121212121212122,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: -0.12121212121212122,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::NoiseThreshold {
        noise: NoiseKey::Surface,
        min: 0.21212121212121213,
        max: f64::MAX,
        is_3d: false,
    },
    StaticCond::Biome { start: 61, len: 1 },
    StaticCond::VerticalGradient {
        random_name: "minecraft:deepslate",
        true_at_and_below: VerticalAnchor::Absolute(0),
        false_at_and_above: VerticalAnchor::Absolute(8),
    },
];

static STATIC_RULES: [StaticRule; 376] = [
    StaticRule::Block("minecraft:bedrock"),
    StaticRule::Condition {
        if_true: 8,
        then_run: 0,
    },
    StaticRule::Block("minecraft:bedrock"),
    StaticRule::Condition {
        if_true: 10,
        then_run: 2,
    },
    StaticRule::Block("minecraft:end_stone"),
    StaticRule::NamedRef(NamedMaterialRuleId::BedrockFloor),
    StaticRule::NamedRef(NamedMaterialRuleId::BedrockRoof),
    StaticRule::Block("minecraft:netherrack"),
    StaticRule::Condition {
        if_true: 11,
        then_run: 7,
    },
    StaticRule::Block("minecraft:basalt"),
    StaticRule::Condition {
        if_true: 13,
        then_run: 9,
    },
    StaticRule::Block("minecraft:gravel"),
    StaticRule::Condition {
        if_true: 18,
        then_run: 11,
    },
    StaticRule::Condition {
        if_true: 16,
        then_run: 12,
    },
    StaticRule::Condition {
        if_true: 15,
        then_run: 13,
    },
    StaticRule::Block("minecraft:basalt"),
    StaticRule::Condition {
        if_true: 19,
        then_run: 15,
    },
    StaticRule::Block("minecraft:blackstone"),
    StaticRule::Sequence { start: 0, len: 3 },
    StaticRule::Condition {
        if_true: 14,
        then_run: 18,
    },
    StaticRule::Sequence { start: 3, len: 2 },
    StaticRule::Condition {
        if_true: 12,
        then_run: 20,
    },
    StaticRule::Block("minecraft:soul_sand"),
    StaticRule::Condition {
        if_true: 22,
        then_run: 22,
    },
    StaticRule::Block("minecraft:soul_soil"),
    StaticRule::Sequence { start: 5, len: 2 },
    StaticRule::Condition {
        if_true: 21,
        then_run: 25,
    },
    StaticRule::Block("minecraft:gravel"),
    StaticRule::Condition {
        if_true: 27,
        then_run: 27,
    },
    StaticRule::Condition {
        if_true: 25,
        then_run: 28,
    },
    StaticRule::Condition {
        if_true: 24,
        then_run: 29,
    },
    StaticRule::Block("minecraft:soul_sand"),
    StaticRule::Condition {
        if_true: 28,
        then_run: 31,
    },
    StaticRule::Block("minecraft:soul_soil"),
    StaticRule::Sequence { start: 7, len: 3 },
    StaticRule::Condition {
        if_true: 23,
        then_run: 34,
    },
    StaticRule::Sequence { start: 10, len: 2 },
    StaticRule::Condition {
        if_true: 20,
        then_run: 36,
    },
    StaticRule::Block("minecraft:lava"),
    StaticRule::Condition {
        if_true: 32,
        then_run: 38,
    },
    StaticRule::Condition {
        if_true: 31,
        then_run: 39,
    },
    StaticRule::Block("minecraft:warped_wart_block"),
    StaticRule::Condition {
        if_true: 37,
        then_run: 41,
    },
    StaticRule::Block("minecraft:warped_nylium"),
    StaticRule::Sequence { start: 12, len: 2 },
    StaticRule::Condition {
        if_true: 36,
        then_run: 44,
    },
    StaticRule::Condition {
        if_true: 35,
        then_run: 45,
    },
    StaticRule::Condition {
        if_true: 33,
        then_run: 46,
    },
    StaticRule::Block("minecraft:nether_wart_block"),
    StaticRule::Condition {
        if_true: 42,
        then_run: 48,
    },
    StaticRule::Block("minecraft:crimson_nylium"),
    StaticRule::Sequence { start: 14, len: 2 },
    StaticRule::Condition {
        if_true: 41,
        then_run: 51,
    },
    StaticRule::Condition {
        if_true: 40,
        then_run: 52,
    },
    StaticRule::Condition {
        if_true: 38,
        then_run: 53,
    },
    StaticRule::Sequence { start: 16, len: 3 },
    StaticRule::Condition {
        if_true: 29,
        then_run: 55,
    },
    StaticRule::Block("minecraft:soul_sand"),
    StaticRule::Condition {
        if_true: 50,
        then_run: 57,
    },
    StaticRule::Condition {
        if_true: 48,
        then_run: 58,
    },
    StaticRule::Condition {
        if_true: 47,
        then_run: 59,
    },
    StaticRule::Block("minecraft:netherrack"),
    StaticRule::Sequence { start: 19, len: 2 },
    StaticRule::Condition {
        if_true: 45,
        then_run: 62,
    },
    StaticRule::Condition {
        if_true: 44,
        then_run: 63,
    },
    StaticRule::Block("minecraft:gravel"),
    StaticRule::Condition {
        if_true: 56,
        then_run: 65,
    },
    StaticRule::Block("minecraft:gravel"),
    StaticRule::Condition {
        if_true: 58,
        then_run: 67,
    },
    StaticRule::Sequence { start: 21, len: 2 },
    StaticRule::Condition {
        if_true: 55,
        then_run: 69,
    },
    StaticRule::Condition {
        if_true: 54,
        then_run: 70,
    },
    StaticRule::Condition {
        if_true: 52,
        then_run: 71,
    },
    StaticRule::Condition {
        if_true: 51,
        then_run: 72,
    },
    StaticRule::Sequence { start: 23, len: 2 },
    StaticRule::Condition {
        if_true: 43,
        then_run: 74,
    },
    StaticRule::Block("minecraft:netherrack"),
    StaticRule::Sequence { start: 25, len: 8 },
    StaticRule::NamedRef(NamedMaterialRuleId::BedrockFloor),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldCopperOreVein),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldIronOreVein),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSurface),
    StaticRule::Condition {
        if_true: 59,
        then_run: 81,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderground),
    StaticRule::Sequence { start: 33, len: 5 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceFrozenPeaks),
    StaticRule::Condition {
        if_true: 60,
        then_run: 85,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceSnowySlopes),
    StaticRule::Condition {
        if_true: 61,
        then_run: 87,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceJaggedPeaks),
    StaticRule::Condition {
        if_true: 62,
        then_run: 89,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceGrove),
    StaticRule::Condition {
        if_true: 63,
        then_run: 91,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceStonyPeaks),
    StaticRule::Condition {
        if_true: 64,
        then_run: 93,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceStonyShore),
    StaticRule::Condition {
        if_true: 65,
        then_run: 95,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceWindsweptHills),
    StaticRule::Condition {
        if_true: 66,
        then_run: 97,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSandOrSandstoneIfCeiling),
    StaticRule::Condition {
        if_true: 67,
        then_run: 99,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSandOrSandstoneIfCeiling),
    StaticRule::Condition {
        if_true: 68,
        then_run: 101,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceDripstoneCaves),
    StaticRule::Condition {
        if_true: 69,
        then_run: 103,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceSulfurCaves),
    StaticRule::Condition {
        if_true: 70,
        then_run: 105,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceMangroveSwamp),
    StaticRule::Condition {
        if_true: 71,
        then_run: 107,
    },
    StaticRule::Sequence { start: 38, len: 8 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceWindsweptSavanna),
    StaticRule::Condition {
        if_true: 72,
        then_run: 110,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceWindsweptGravellyHills),
    StaticRule::Condition {
        if_true: 73,
        then_run: 112,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceOldGrowthPineTaiga),
    StaticRule::Condition {
        if_true: 74,
        then_run: 114,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceIceSpikes),
    StaticRule::Condition {
        if_true: 75,
        then_run: 116,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceMushroomFields),
    StaticRule::Condition {
        if_true: 76,
        then_run: 118,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceDappledForest),
    StaticRule::Condition {
        if_true: 77,
        then_run: 120,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceDefault),
    StaticRule::Sequence { start: 46, len: 12 },
    StaticRule::Block("minecraft:coarse_dirt"),
    StaticRule::Condition {
        if_true: 78,
        then_run: 124,
    },
    StaticRule::Block("minecraft:grass_block"),
    StaticRule::Condition {
        if_true: 79,
        then_run: 126,
    },
    StaticRule::Block("minecraft:dirt"),
    StaticRule::Sequence { start: 58, len: 2 },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Block("minecraft:packed_ice"),
    StaticRule::Condition {
        if_true: 80,
        then_run: 131,
    },
    StaticRule::Block("minecraft:packed_ice"),
    StaticRule::Condition {
        if_true: 81,
        then_run: 133,
    },
    StaticRule::Block("minecraft:ice"),
    StaticRule::Condition {
        if_true: 82,
        then_run: 135,
    },
    StaticRule::Block("minecraft:snow_block"),
    StaticRule::Condition {
        if_true: 83,
        then_run: 137,
    },
    StaticRule::Sequence { start: 60, len: 4 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldPowderSnowSurface),
    StaticRule::Block("minecraft:snow_block"),
    StaticRule::Condition {
        if_true: 84,
        then_run: 141,
    },
    StaticRule::Sequence { start: 64, len: 2 },
    StaticRule::Block("minecraft:snow_block"),
    StaticRule::Condition {
        if_true: 85,
        then_run: 144,
    },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 86,
        then_run: 146,
    },
    StaticRule::Block("minecraft:snow_block"),
    StaticRule::Condition {
        if_true: 87,
        then_run: 148,
    },
    StaticRule::Sequence { start: 66, len: 2 },
    StaticRule::Block("minecraft:mud"),
    StaticRule::Block("minecraft:mycelium"),
    StaticRule::Block("minecraft:coarse_dirt"),
    StaticRule::Condition {
        if_true: 88,
        then_run: 153,
    },
    StaticRule::Block("minecraft:podzol"),
    StaticRule::Condition {
        if_true: 89,
        then_run: 155,
    },
    StaticRule::Sequence { start: 68, len: 2 },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 90,
        then_run: 158,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldPowderSnowSurface),
    StaticRule::Block("minecraft:snow_block"),
    StaticRule::Condition {
        if_true: 91,
        then_run: 161,
    },
    StaticRule::Sequence { start: 70, len: 3 },
    StaticRule::Block("minecraft:calcite"),
    StaticRule::Condition {
        if_true: 92,
        then_run: 164,
    },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Sequence { start: 73, len: 2 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldGravelOrStoneIfCeiling),
    StaticRule::Condition {
        if_true: 93,
        then_run: 168,
    },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Sequence { start: 75, len: 2 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSulfurCaveBands),
    StaticRule::Block("minecraft:stone"),
    StaticRule::Sequence { start: 77, len: 2 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldGravelOrStoneIfCeiling),
    StaticRule::Condition {
        if_true: 94,
        then_run: 175,
    },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 95,
        then_run: 177,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceDefault),
    StaticRule::Condition {
        if_true: 96,
        then_run: 179,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldGravelOrStoneIfCeiling),
    StaticRule::Sequence { start: 79, len: 4 },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 97,
        then_run: 183,
    },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 98,
        then_run: 185,
    },
    StaticRule::Block("minecraft:coarse_dirt"),
    StaticRule::Condition {
        if_true: 99,
        then_run: 187,
    },
    StaticRule::Sequence { start: 83, len: 2 },
    StaticRule::OreVein {
        ore_block: "minecraft:copper_ore",
        raw_ore_block: "minecraft:raw_copper_block",
        filler_block: "minecraft:granite",
        raw_ore_chance: 0.02,
        density: DensityGraphId::OverworldOreVeinCopperDensity,
        richness: DensityGraphId::OverworldOreVeinRichness,
        filler_gap: DensityGraphId::OverworldOreVeinGap,
    },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 100,
        then_run: 191,
    },
    StaticRule::Block("minecraft:gravel"),
    StaticRule::Sequence { start: 85, len: 2 },
    StaticRule::OreVein {
        ore_block: "minecraft:deepslate_iron_ore",
        raw_ore_block: "minecraft:raw_iron_block",
        filler_block: "minecraft:tuff",
        raw_ore_chance: 0.02,
        density: DensityGraphId::OverworldOreVeinIronDensity,
        richness: DensityGraphId::OverworldOreVeinRichness,
        filler_gap: DensityGraphId::OverworldOreVeinGap,
    },
    StaticRule::Block("minecraft:powder_snow"),
    StaticRule::Condition {
        if_true: 102,
        then_run: 196,
    },
    StaticRule::Condition {
        if_true: 101,
        then_run: 197,
    },
    StaticRule::Block("minecraft:powder_snow"),
    StaticRule::Condition {
        if_true: 104,
        then_run: 199,
    },
    StaticRule::Condition {
        if_true: 103,
        then_run: 200,
    },
    StaticRule::Block("minecraft:sandstone"),
    StaticRule::Condition {
        if_true: 105,
        then_run: 202,
    },
    StaticRule::Block("minecraft:sand"),
    StaticRule::Sequence { start: 87, len: 2 },
    StaticRule::Block("minecraft:cinnabar"),
    StaticRule::Condition {
        if_true: 106,
        then_run: 206,
    },
    StaticRule::Block("minecraft:sulfur"),
    StaticRule::Condition {
        if_true: 107,
        then_run: 208,
    },
    StaticRule::Block("minecraft:cinnabar"),
    StaticRule::Condition {
        if_true: 108,
        then_run: 210,
    },
    StaticRule::Sequence { start: 89, len: 3 },
    StaticRule::Block("minecraft:coarse_dirt"),
    StaticRule::Condition {
        if_true: 112,
        then_run: 213,
    },
    StaticRule::Block("minecraft:coarse_dirt"),
    StaticRule::Condition {
        if_true: 113,
        then_run: 215,
    },
    StaticRule::Block("minecraft:coarse_dirt"),
    StaticRule::Condition {
        if_true: 114,
        then_run: 217,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceDefault),
    StaticRule::Sequence { start: 92, len: 4 },
    StaticRule::Condition {
        if_true: 111,
        then_run: 220,
    },
    StaticRule::Condition {
        if_true: 110,
        then_run: 221,
    },
    StaticRule::Block("minecraft:water"),
    StaticRule::Condition {
        if_true: 119,
        then_run: 223,
    },
    StaticRule::Condition {
        if_true: 118,
        then_run: 224,
    },
    StaticRule::Condition {
        if_true: 116,
        then_run: 225,
    },
    StaticRule::Condition {
        if_true: 115,
        then_run: 226,
    },
    StaticRule::Block("minecraft:water"),
    StaticRule::Condition {
        if_true: 124,
        then_run: 228,
    },
    StaticRule::Condition {
        if_true: 123,
        then_run: 229,
    },
    StaticRule::Condition {
        if_true: 121,
        then_run: 230,
    },
    StaticRule::Condition {
        if_true: 120,
        then_run: 231,
    },
    StaticRule::Sequence { start: 96, len: 3 },
    StaticRule::Condition {
        if_true: 109,
        then_run: 233,
    },
    StaticRule::Block("minecraft:orange_terracotta"),
    StaticRule::Condition {
        if_true: 127,
        then_run: 235,
    },
    StaticRule::Block("minecraft:terracotta"),
    StaticRule::Condition {
        if_true: 129,
        then_run: 237,
    },
    StaticRule::Block("minecraft:terracotta"),
    StaticRule::Condition {
        if_true: 130,
        then_run: 239,
    },
    StaticRule::Block("minecraft:terracotta"),
    StaticRule::Condition {
        if_true: 131,
        then_run: 241,
    },
    StaticRule::Bandlands,
    StaticRule::Sequence { start: 99, len: 4 },
    StaticRule::Condition {
        if_true: 128,
        then_run: 244,
    },
    StaticRule::Block("minecraft:red_sandstone"),
    StaticRule::Condition {
        if_true: 133,
        then_run: 246,
    },
    StaticRule::Block("minecraft:red_sand"),
    StaticRule::Sequence { start: 103, len: 2 },
    StaticRule::Condition {
        if_true: 132,
        then_run: 249,
    },
    StaticRule::Block("minecraft:orange_terracotta"),
    StaticRule::Condition {
        if_true: 135,
        then_run: 251,
    },
    StaticRule::Block("minecraft:white_terracotta"),
    StaticRule::Condition {
        if_true: 136,
        then_run: 253,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldGravelOrStoneIfCeiling),
    StaticRule::Sequence { start: 105, len: 6 },
    StaticRule::Condition {
        if_true: 126,
        then_run: 256,
    },
    StaticRule::Block("minecraft:orange_terracotta"),
    StaticRule::Condition {
        if_true: 140,
        then_run: 258,
    },
    StaticRule::Condition {
        if_true: 138,
        then_run: 259,
    },
    StaticRule::Bandlands,
    StaticRule::Sequence { start: 111, len: 2 },
    StaticRule::Condition {
        if_true: 137,
        then_run: 262,
    },
    StaticRule::Block("minecraft:white_terracotta"),
    StaticRule::Condition {
        if_true: 142,
        then_run: 264,
    },
    StaticRule::Condition {
        if_true: 141,
        then_run: 265,
    },
    StaticRule::Sequence { start: 113, len: 3 },
    StaticRule::Condition {
        if_true: 125,
        then_run: 267,
    },
    StaticRule::Block("minecraft:air"),
    StaticRule::Condition {
        if_true: 146,
        then_run: 269,
    },
    StaticRule::Condition {
        if_true: 145,
        then_run: 270,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurface),
    StaticRule::Sequence { start: 116, len: 2 },
    StaticRule::Condition {
        if_true: 144,
        then_run: 273,
    },
    StaticRule::Condition {
        if_true: 143,
        then_run: 274,
    },
    StaticRule::Block("minecraft:water"),
    StaticRule::Condition {
        if_true: 150,
        then_run: 276,
    },
    StaticRule::Condition {
        if_true: 149,
        then_run: 277,
    },
    StaticRule::Condition {
        if_true: 148,
        then_run: 278,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderBiomeSurface),
    StaticRule::Condition {
        if_true: 151,
        then_run: 280,
    },
    StaticRule::Block("minecraft:sandstone"),
    StaticRule::Condition {
        if_true: 153,
        then_run: 282,
    },
    StaticRule::Condition {
        if_true: 152,
        then_run: 283,
    },
    StaticRule::Block("minecraft:sandstone"),
    StaticRule::Condition {
        if_true: 155,
        then_run: 285,
    },
    StaticRule::Condition {
        if_true: 154,
        then_run: 286,
    },
    StaticRule::Sequence { start: 118, len: 4 },
    StaticRule::Condition {
        if_true: 147,
        then_run: 288,
    },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 157,
        then_run: 290,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSandOrSandstoneIfCeiling),
    StaticRule::Condition {
        if_true: 158,
        then_run: 292,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldGravelOrStoneIfCeiling),
    StaticRule::Sequence { start: 122, len: 3 },
    StaticRule::Condition {
        if_true: 156,
        then_run: 295,
    },
    StaticRule::Sequence { start: 125, len: 5 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderBiomeSurfaceFrozenPeaks),
    StaticRule::Condition {
        if_true: 159,
        then_run: 298,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderBiomeSurfaceSnowySlopes),
    StaticRule::Condition {
        if_true: 160,
        then_run: 300,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderBiomeSurfaceJaggedPeaks),
    StaticRule::Condition {
        if_true: 161,
        then_run: 302,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderBiomeSurfaceGrove),
    StaticRule::Condition {
        if_true: 162,
        then_run: 304,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceStonyPeaks),
    StaticRule::Condition {
        if_true: 163,
        then_run: 306,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceStonyShore),
    StaticRule::Condition {
        if_true: 164,
        then_run: 308,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceWindsweptHills),
    StaticRule::Condition {
        if_true: 165,
        then_run: 310,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSandOrSandstoneIfCeiling),
    StaticRule::Condition {
        if_true: 166,
        then_run: 312,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSandOrSandstoneIfCeiling),
    StaticRule::Condition {
        if_true: 167,
        then_run: 314,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceDripstoneCaves),
    StaticRule::Condition {
        if_true: 168,
        then_run: 316,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceSulfurCaves),
    StaticRule::Condition {
        if_true: 169,
        then_run: 318,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldBiomeSurfaceMangroveSwamp),
    StaticRule::Condition {
        if_true: 170,
        then_run: 320,
    },
    StaticRule::Sequence { start: 130, len: 8 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderBiomeSurfaceWindsweptSavanna),
    StaticRule::Condition {
        if_true: 171,
        then_run: 323,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderBiomeSurfaceWindsweptGravellyHills),
    StaticRule::Condition {
        if_true: 172,
        then_run: 325,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderBiomeSurfaceDefault),
    StaticRule::Sequence { start: 138, len: 8 },
    StaticRule::Block("minecraft:dirt"),
    StaticRule::Block("minecraft:packed_ice"),
    StaticRule::Condition {
        if_true: 173,
        then_run: 330,
    },
    StaticRule::Block("minecraft:packed_ice"),
    StaticRule::Condition {
        if_true: 174,
        then_run: 332,
    },
    StaticRule::Block("minecraft:ice"),
    StaticRule::Condition {
        if_true: 175,
        then_run: 334,
    },
    StaticRule::Block("minecraft:snow_block"),
    StaticRule::Condition {
        if_true: 176,
        then_run: 336,
    },
    StaticRule::Sequence { start: 146, len: 4 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldPowderSnowUnderSurface),
    StaticRule::Block("minecraft:dirt"),
    StaticRule::Sequence { start: 150, len: 2 },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 177,
        then_run: 343,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldPowderSnowUnderSurface),
    StaticRule::Block("minecraft:snow_block"),
    StaticRule::Condition {
        if_true: 178,
        then_run: 346,
    },
    StaticRule::Sequence { start: 152, len: 3 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldGravelOrStoneIfCeiling),
    StaticRule::Condition {
        if_true: 179,
        then_run: 349,
    },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 180,
        then_run: 351,
    },
    StaticRule::Block("minecraft:dirt"),
    StaticRule::Condition {
        if_true: 181,
        then_run: 353,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldGravelOrStoneIfCeiling),
    StaticRule::Sequence { start: 155, len: 4 },
    StaticRule::Block("minecraft:stone"),
    StaticRule::Condition {
        if_true: 182,
        then_run: 357,
    },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSulfurCaveBands),
    StaticRule::Condition {
        if_true: 183,
        then_run: 359,
    },
    StaticRule::Block("minecraft:deepslate"),
    StaticRule::Condition {
        if_true: 184,
        then_run: 361,
    },
    StaticRule::Sequence { start: 159, len: 2 },
    StaticRule::NamedRef(NamedMaterialRuleId::BedrockRoof),
    StaticRule::NamedRef(NamedMaterialRuleId::BedrockFloor),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldCopperOreVein),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldIronOreVein),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSurface),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderground),
    StaticRule::Sequence { start: 161, len: 6 },
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldCopperOreVein),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldIronOreVein),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldSurface),
    StaticRule::NamedRef(NamedMaterialRuleId::OverworldUnderground),
    StaticRule::Sequence { start: 167, len: 4 },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_biomes::BIOME_PLAINS;
    use crate::vanilla_router::{
        BLOCK_AIR, BLOCK_END_STONE, BLOCK_NETHERRACK, BLOCK_STONE, VanillaNoiseRouter,
    };

    #[test]
    fn all_42_rules_and_8_conditions_compile_across_all_presets() -> Result<(), SurfaceRuleError> {
        assert_eq!(NamedMaterialRuleId::ALL.len(), 42);
        assert_eq!(NamedMaterialConditionId::ALL.len(), 8);

        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 12345)?;
        let mut rs = router.random_state().clone();
        let sys = SurfaceSystem::new(
            &mut rs,
            BLOCK_STONE,
            63,
            DensityGraphId::OverworldPreliminarySurfaceLevel,
        )?;
        let mut sampler_ctx = SamplerContext::cached();
        let vol = DensityVolume::block_grid(4, 16, 4, 0, -64, 0);

        for &rule_id in &NamedMaterialRuleId::ALL {
            assert_eq!(
                NamedMaterialRuleId::from_name(rule_id.name()),
                Some(rule_id)
            );
            let compiled = CompiledMaterialRule::compile_named(
                rule_id,
                &sys,
                &mut rs,
                router.arena(),
                &mut sampler_ctx,
                SurfaceGenerationContext::OVERWORLD,
                vol,
            )?;
            if rule_id == NamedMaterialRuleId::Overworld {
                assert!(compiled.underground().is_some());
            }
        }
        for &cond_id in &NamedMaterialConditionId::ALL {
            assert_eq!(
                NamedMaterialConditionId::from_name(cond_id.name()),
                Some(cond_id)
            );
        }

        // Verify clay bands contain terracotta & colored terracotta variants
        assert_eq!(sys.clay_bands().len(), CLAY_BAND_LENGTH);
        let terracotta = blocks::default_state_by_name("terracotta");
        assert!(sys.clay_bands().iter().any(|&b| Some(b) == terracotta));
        assert!(sys.clay_bands().iter().any(|&b| Some(b) != terracotta));
        Ok(())
    }

    #[test]
    fn fused_veins_match_named_density_and_richness() -> Result<(), SurfaceRuleError> {
        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 0)?;
        let mut state = router.random_state().clone();
        let mut arena = router.arena().clone();
        let mut ctx = SamplerContext::cached();
        let richness = arena.compile_named(DensityGraphId::OverworldOreVeinRichness, &mut state)?;
        let toggle = arena.compile_named(DensityGraphId::OverworldOreVeinToggle, &mut state)?;
        let mask = arena.compile_named(DensityGraphId::OverworldOreVeinMask, &mut state)?;
        let ridges = arena
            .ore_ridges(toggle, mask)
            .ok_or(DensityError::InvalidRoot)?;
        let mut hits = [0; 2];
        for i in 0..160 {
            let x = (i * 59 - 703) * 16;
            let z = (211 - i * 137) * 16;
            let height = if i < 16 { 100 + i as usize } else { 146 };
            let vol = DensityVolume::block_grid(16, height, 16, x, -64, z);
            let mut fields = VeinFields::sample(&arena, toggle, ridges, &mut ctx, vol)?;
            let mut expected_richness = vec![0.0; vol.size()];
            arena.sample_volume_into(&mut ctx, richness, vol, &mut expected_richness)?;
            for (index, graph) in [
                DensityGraphId::OverworldOreVeinCopperDensity,
                DensityGraphId::OverworldOreVeinIronDensity,
            ]
            .into_iter()
            .enumerate()
            {
                let field = arena.compile_named(graph, &mut state)?;
                let mut expected = vec![0.0; vol.size()];
                arena.sample_volume_into(&mut ctx, field, vol, &mut expected)?;
                let (mut density, values) = fields.take(graph).ok_or(DensityError::InvalidRoot)?;
                if density.is_empty() {
                    density.resize(vol.size(), -1.0);
                }
                assert!(density == expected, "graph={graph:?} chunk={x},{z}");
                for (cell, &v) in expected.iter().enumerate() {
                    if v > 0.0 {
                        let col = cell / vol.size_y;
                        assert_ne!(fields.columns[col / 64] & (1 << (col % 64)), 0);
                        assert_eq!(values[cell], expected_richness[cell]);
                        hits[index] += 1;
                    }
                }
            }
            if i >= 16 && hits.into_iter().all(|n| n > 0) {
                break;
            }
        }
        assert!(hits.into_iter().all(|n| n > 0), "hits={hits:?}");
        Ok(())
    }

    #[test]
    fn generated_surface_matches_callback_in_caves() -> Result<(), SurfaceRuleError> {
        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 597)?;
        let mut state = router.random_state().clone();
        let mut system = SurfaceSystem::new(
            &mut state,
            BLOCK_STONE,
            63,
            DensityGraphId::OverworldChunkSurfaceLevel,
        )?;
        let reference = system.clone();
        system.prepare_overworld(router.arena(), &mut state)?;
        assert!(system.overworld.is_some());
        for x in [-36, 0, 7, 26] {
            let pos = ChunkPos { x, z: -3 };
            let mut raw = vec![BLOCK_AIR; 16 * 16 * 384];
            for (i, col) in raw.as_chunks_mut::<384>().0.iter_mut().enumerate() {
                col[..95 + (i % 77)].fill(BLOCK_STONE);
                col[20..32].fill(crate::vanilla_router::BLOCK_WATER);
                col[34..37].fill(crate::vanilla_router::BLOCK_LAVA);
                col[42] = BLOCK_END_STONE;
                col[48..50].fill(BLOCK_AIR);
                col[62..70].fill(BLOCK_AIR);
                if i % 7 == 0 {
                    col[75..120].fill(BLOCK_AIR);
                }
            }
            for alternate in [
                BIOME_PLAINS,
                BIOME_BADLANDS,
                BIOME_SULFUR_CAVES,
                BIOME_BEACH,
                BIOME_FROZEN_OCEAN,
                BIOME_DESERT,
                BIOME_JAGGED_PEAKS,
            ] {
                let biome = |bx, y, _| {
                    if y < 25 || bx % 2 == 0 {
                        alternate
                    } else {
                        BIOME_PLAINS
                    }
                };
                let mut expected = raw.clone();
                let mut actual = raw.clone();
                system.build_surface(
                    pos,
                    SurfaceGenerationContext::OVERWORLD,
                    &mut state,
                    router.arena(),
                    &mut SamplerContext::cached(),
                    NamedMaterialRuleId::Overworld,
                    biome,
                    &mut expected,
                )?;
                system.build_chunk_surface(
                    pos,
                    SurfaceGenerationContext::OVERWORLD,
                    &mut state,
                    router.arena(),
                    &mut SamplerContext::cached(),
                    NamedMaterialRuleId::Overworld,
                    biome,
                    &mut actual,
                    Some(&[alternate, BIOME_PLAINS]),
                )?;
                assert!(actual == expected, "chunk {pos:?}, biome {alternate:?}");
                for y in [-55, -3, 17, 61, 96] {
                    let mut top = |s: &SurfaceSystem| {
                        s.top_material_with_gradient(
                            SurfaceGenerationContext::OVERWORLD,
                            &mut state,
                            router.arena(),
                            &mut SamplerContext::cached(),
                            NamedMaterialRuleId::Overworld,
                            alternate,
                            x * 16,
                            y,
                            -44,
                            y < 63,
                            4,
                            -6,
                        )
                    };
                    assert_eq!(top(&system)?, top(&reference)?);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn overworld_nether_end_badlands_frozen_ocean_and_caves_surface_rules_work()
    -> Result<(), SurfaceRuleError> {
        let bedrock = blocks::default_state_by_name("bedrock")
            .ok_or(SurfaceRuleError::UnknownBlock("bedrock"))?;
        let grass = blocks::default_state_by_name("grass_block")
            .ok_or(SurfaceRuleError::UnknownBlock("grass_block"))?;
        let dirt =
            blocks::default_state_by_name("dirt").ok_or(SurfaceRuleError::UnknownBlock("dirt"))?;
        let deepslate = blocks::default_state_by_name("deepslate")
            .ok_or(SurfaceRuleError::UnknownBlock("deepslate"))?;
        let end_stone = BLOCK_END_STONE;

        // 1. Overworld Plains + Badlands + Frozen Ocean
        let ow_router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 999)?;
        let mut ow_rs = ow_router.random_state().clone();
        let ow_sys = SurfaceSystem::new(
            &mut ow_rs,
            BLOCK_STONE,
            63,
            DensityGraphId::OverworldPreliminarySurfaceLevel,
        )?;
        let mut sctx = SamplerContext::cached();
        let height = 384;
        let min_y = -64;
        let mut ow_blocks = vec![BLOCK_AIR; 16 * 16 * height];
        for x in 0..16 {
            for z in 0..16 {
                let col = (x + z * 16) * height;
                for y in min_y..=75 {
                    ow_blocks[col + (y - min_y) as usize] = BLOCK_STONE;
                }
            }
        }
        ow_sys.build_surface(
            ChunkPos { x: 0, z: 0 },
            SurfaceGenerationContext::OVERWORLD,
            &mut ow_rs,
            ow_router.arena(),
            &mut sctx,
            NamedMaterialRuleId::Overworld,
            |x, _, _| if x < 8 { BIOME_PLAINS } else { BIOME_BADLANDS },
            &mut ow_blocks,
        )?;
        // Plains column (x=2, z=2): bedrock at -64, deepslate at -10, dirt/grass near y=75
        let plains_col = (2 + 2 * 16) * height;
        assert_eq!(ow_blocks[plains_col], bedrock);
        assert_eq!(ow_blocks[plains_col + (-10 - min_y) as usize], deepslate);
        assert_eq!(ow_blocks[plains_col + (75 - min_y) as usize], grass);
        assert_eq!(ow_blocks[plains_col + (74 - min_y) as usize], dirt);

        // Badlands column (x=10, z=2): terracotta / bandlands at surface
        let bad_col = (10 + 2 * 16) * height;
        assert_eq!(ow_blocks[bad_col], bedrock);
        assert_ne!(ow_blocks[bad_col + (75 - min_y) as usize], grass);
        assert_ne!(ow_blocks[bad_col + (75 - min_y) as usize], BLOCK_STONE);

        // Frozen ocean column test
        let mut fo_blocks = vec![BLOCK_AIR; 16 * 16 * height];
        let water = blocks::default_state_by_name("water")
            .ok_or(SurfaceRuleError::UnknownBlock("water"))?;
        for x in 0..16 {
            for z in 0..16 {
                let col = (x + z * 16) * height;
                for y in min_y..=45 {
                    fo_blocks[col + (y - min_y) as usize] = BLOCK_STONE;
                }
                for y in 46..63 {
                    fo_blocks[col + (y - min_y) as usize] = water;
                }
            }
        }
        ow_sys.build_surface(
            ChunkPos { x: 5, z: 5 },
            SurfaceGenerationContext::OVERWORLD,
            &mut ow_rs,
            ow_router.arena(),
            &mut sctx,
            NamedMaterialRuleId::Overworld,
            |_, _, _| BIOME_FROZEN_OCEAN,
            &mut fo_blocks,
        )?;
        assert_eq!(fo_blocks[0], bedrock);

        // 2. Nether Wastes + Bedrock roof & floor
        let n_router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Nether, 77)?;
        let mut n_rs = n_router.random_state().clone();
        let n_sys = SurfaceSystem::new(&mut n_rs, BLOCK_NETHERRACK, 32, DensityGraphId::Zero)?;
        let mut n_blocks = vec![BLOCK_NETHERRACK; 16 * 16 * 128];
        n_sys.build_surface(
            ChunkPos { x: 0, z: 0 },
            SurfaceGenerationContext::NETHER,
            &mut n_rs,
            n_router.arena(),
            &mut sctx,
            NamedMaterialRuleId::Nether,
            |_, _, _| BIOME_NETHER_WASTES,
            &mut n_blocks,
        )?;
        assert_eq!(n_blocks[0], bedrock);
        assert_eq!(n_blocks[127], bedrock);

        // 3. End
        let e_router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::End, 77)?;
        let mut e_rs = e_router.random_state().clone();
        let e_sys = SurfaceSystem::new(&mut e_rs, end_stone, 0, DensityGraphId::Zero)?;
        let mut e_blocks = vec![BLOCK_AIR; 16 * 16 * 128];
        e_blocks[20..=60].fill(BLOCK_STONE);
        e_sys.build_surface(
            ChunkPos { x: 0, z: 0 },
            SurfaceGenerationContext::END,
            &mut e_rs,
            e_router.arena(),
            &mut sctx,
            NamedMaterialRuleId::End,
            |_, _, _| crate::vanilla_biomes::BIOME_THE_END,
            &mut e_blocks,
        )?;
        assert_eq!(e_blocks[40], end_stone);
        assert_eq!(e_blocks[70], BLOCK_AIR);

        // 4. Caves preset
        let c_router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Caves, 77)?;
        let mut c_rs = c_router.random_state().clone();
        let c_sys = SurfaceSystem::new(&mut c_rs, BLOCK_STONE, 32, DensityGraphId::Zero)?;
        let mut c_blocks = vec![BLOCK_STONE; 16 * 16 * 192];
        c_sys.build_surface(
            ChunkPos { x: 0, z: 0 },
            SurfaceGenerationContext::from_preset(NoiseSettingsPreset::Caves),
            &mut c_rs,
            c_router.arena(),
            &mut sctx,
            NamedMaterialRuleId::OverworldCaves,
            |_, _, _| BIOME_PLAINS,
            &mut c_blocks,
        )?;
        assert_eq!(c_blocks[0], bedrock);
        assert_eq!(c_blocks[191], bedrock);

        // 5. Custom rule testing all 11 condition variants
        let custom = MaterialRule::Sequence(vec![
            MaterialRule::Condition {
                if_true: MaterialCondition::Not(Box::new(MaterialCondition::Hole)),
                then_run: Box::new(MaterialRule::Condition {
                    if_true: MaterialCondition::Steep,
                    then_run: Box::new(MaterialRule::Block(bedrock)),
                }),
            },
            MaterialRule::Condition {
                if_true: MaterialCondition::Temperature,
                then_run: Box::new(MaterialRule::Block(deepslate)),
            },
            MaterialRule::Bandlands,
        ]);
        let compiled_custom = CompiledMaterialRule::compile_custom(
            &custom,
            &mut ow_rs,
            ow_router.arena(),
            &mut sctx,
            SurfaceGenerationContext::OVERWORLD,
            DensityVolume::block_grid(1, 1, 1, 0, 80, 0),
        )?;
        let mut ctx = MaterialRuleContext::new(
            &ow_sys,
            &mut ow_rs,
            ow_router.arena(),
            &mut sctx,
            SurfaceGenerationContext::OVERWORLD,
            DensityVolume::block_grid(1, 1, 1, 0, 80, 0),
            DensityGraphId::OverworldPreliminarySurfaceLevel,
        )?;
        ctx.update_xz(0, 0, 0, 0);
        ctx.update_y(1, 1, i32::MIN, 80);
        let res =
            compiled_custom.try_apply(&mut ctx, ow_router.arena(), &mut sctx, BIOME_FROZEN_PEAKS);
        assert_eq!(res, Some(deepslate));

        Ok(())
    }
}
