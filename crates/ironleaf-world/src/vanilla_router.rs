//! MC 26.3 (`70d65961`) 8-field `VanillaNoiseRouter`, `NoiseChunk`,
//! `NoiseSettingsPreset`, `FluidPicker`, and `NoiseBasedAquifer`.

use std::collections::HashMap;
use std::sync::Arc;

use ironleaf_model::VanillaBlockState;
use ironleaf_model::blocks;

use crate::vanilla_density::{
    CompiledDensityArena, CompiledDensityRef, DensityError, DensityGraphId, DensityVolume,
    PresetGraphId, SamplerContext,
};
use crate::vanilla_noise_defs::{VanillaPositionalFactory, VanillaRandomState};

// ---------------------------------------------------------------------------
// Canonical Vanilla Block States (`2b0e90a6:assets/blocks.json` & `ironleaf-model`)
// ---------------------------------------------------------------------------

pub const BLOCK_AIR: VanillaBlockState = VanillaBlockState::AIR;
pub const BLOCK_STONE: VanillaBlockState = VanillaBlockState(1);
pub const BLOCK_WATER: VanillaBlockState = VanillaBlockState(89);
pub const BLOCK_LAVA: VanillaBlockState = VanillaBlockState(105);
pub const BLOCK_NETHERRACK: VanillaBlockState = VanillaBlockState(8667);
pub const BLOCK_END_STONE: VanillaBlockState = VanillaBlockState(11211);

/// `DimensionType.MIN_Y << 4` (`-2032 << 4 = -32512`) in MC 26.3 (`70d65961`).
pub const WAY_BELOW_MIN_Y: i32 = -32_512;

/// `QuartPos::from_block(block_coord) = block_coord >> 2`.
#[inline]
pub const fn quart_from_block(block_coord: i32) -> i32 {
    block_coord >> 2
}

/// `QuartPos::to_block(quart_coord) = quart_coord << 2`.
#[inline]
pub const fn quart_to_block(quart_coord: i32) -> i32 {
    quart_coord << 2
}

// ---------------------------------------------------------------------------
// Noise Settings Presets (`2b0e90a6:worldgen/noise_settings/*.json`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoiseSettingsPreset {
    Overworld,
    LargeBiomes,
    Amplified,
    Nether,
    End,
    Caves,
    FloatingIslands,
}

impl NoiseSettingsPreset {
    #[inline]
    pub const fn noise_settings(self) -> NoiseSettings {
        match self {
            Self::Overworld | Self::LargeBiomes | Self::Amplified => NoiseSettings {
                min_y: -64,
                height: 384,
                size_horizontal: 1,
                size_vertical: 2,
            },
            Self::Nether => NoiseSettings {
                min_y: 0,
                height: 128,
                size_horizontal: 1,
                size_vertical: 2,
            },
            Self::End => NoiseSettings {
                min_y: 0,
                height: 128,
                size_horizontal: 2,
                size_vertical: 1,
            },
            Self::Caves => NoiseSettings {
                min_y: -64,
                height: 192,
                size_horizontal: 1,
                size_vertical: 2,
            },
            Self::FloatingIslands => NoiseSettings {
                min_y: 0,
                height: 256,
                size_horizontal: 1,
                size_vertical: 2,
            },
        }
    }

    #[inline]
    pub const fn sea_level(self) -> i32 {
        match self {
            Self::Overworld | Self::LargeBiomes | Self::Amplified => 63,
            Self::Nether | Self::Caves => 32,
            Self::End => 0,
            Self::FloatingIslands => -64,
        }
    }

    #[inline]
    pub const fn legacy_random_source(self) -> bool {
        matches!(
            self,
            Self::Nether | Self::End | Self::Caves | Self::FloatingIslands
        )
    }

    #[inline]
    pub const fn default_block(self) -> VanillaBlockState {
        match self {
            Self::Nether => BLOCK_NETHERRACK,
            Self::End => BLOCK_END_STONE,
            Self::Overworld
            | Self::LargeBiomes
            | Self::Amplified
            | Self::Caves
            | Self::FloatingIslands => BLOCK_STONE,
        }
    }

    #[inline]
    pub const fn default_fluid(self) -> VanillaBlockState {
        match self {
            Self::Nether => BLOCK_LAVA,
            Self::End => BLOCK_AIR,
            Self::Overworld
            | Self::LargeBiomes
            | Self::Amplified
            | Self::Caves
            | Self::FloatingIslands => BLOCK_WATER,
        }
    }

    #[inline]
    pub const fn has_aquifers(self) -> bool {
        matches!(self, Self::Overworld | Self::LargeBiomes | Self::Amplified)
    }

    #[inline]
    pub const fn disable_mob_generation(self) -> bool {
        matches!(self, Self::End)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoiseSettings {
    pub min_y: i32,
    pub height: i32,
    pub size_horizontal: i32,
    pub size_vertical: i32,
}

impl NoiseSettings {
    #[inline]
    pub const fn cell_width(self) -> i32 {
        quart_to_block(self.size_horizontal)
    }

    #[inline]
    pub const fn cell_height(self) -> i32 {
        quart_to_block(self.size_vertical)
    }

    #[inline]
    pub const fn max_y_exclusive(self) -> i32 {
        self.min_y + self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AquiferConfig {
    pub barrier: CompiledDensityRef,
    pub fluid_level_floodedness: CompiledDensityRef,
    pub fluid_level_spread: CompiledDensityRef,
    pub lava: CompiledDensityRef,
    pub exclusion: CompiledDensityRef,
    pub surface_level: CompiledDensityRef,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoiseGeneratorSettings {
    pub preset: NoiseSettingsPreset,
    pub noise: NoiseSettings,
    pub default_block: VanillaBlockState,
    pub default_fluid: VanillaBlockState,
    pub sea_level: i32,
    pub legacy_random_source: bool,
    pub disable_mob_generation: bool,
    pub aquifers: Option<AquiferConfig>,
}

// ---------------------------------------------------------------------------
// 8-Field VanillaNoiseRouter (`NoiseRouter.java`)
// ---------------------------------------------------------------------------

pub struct VanillaNoiseRouter {
    pub settings: NoiseGeneratorSettings,
    pub temperature: CompiledDensityRef,
    pub vegetation: CompiledDensityRef,
    pub continents: CompiledDensityRef,
    pub erosion: CompiledDensityRef,
    pub depth: CompiledDensityRef,
    pub ridges: CompiledDensityRef,
    pub chunk_surface_level: CompiledDensityRef,
    pub final_density: CompiledDensityRef,
    arena: CompiledDensityArena,
    edges: crate::vanilla_density::TerrainEdges,
    surfaces: Arc<AquiferSurfaces>,
    aquifer_random: VanillaPositionalFactory,
    random_state: VanillaRandomState,
}

impl VanillaNoiseRouter {
    pub fn from_preset(preset: NoiseSettingsPreset, seed: i64) -> Result<Self, DensityError> {
        let legacy = preset.legacy_random_source();
        let mut random_state = VanillaRandomState::new(seed, legacy);
        let mut arena = CompiledDensityArena::new();

        let zero = arena.compile_named(DensityGraphId::Zero, &mut random_state)?;

        let (
            temperature,
            vegetation,
            continents,
            erosion,
            depth,
            ridges,
            chunk_surface_level,
            final_density,
            aquifers,
        ) = match preset {
            NoiseSettingsPreset::Overworld => {
                let t =
                    arena.compile_named(DensityGraphId::OverworldTemperature, &mut random_state)?;
                let v =
                    arena.compile_named(DensityGraphId::OverworldVegetation, &mut random_state)?;
                let c =
                    arena.compile_named(DensityGraphId::OverworldContinents, &mut random_state)?;
                let e = arena.compile_named(DensityGraphId::OverworldErosion, &mut random_state)?;
                let d = arena.compile_named(DensityGraphId::OverworldDepth, &mut random_state)?;
                let r = arena.compile_named(DensityGraphId::OverworldRidges, &mut random_state)?;
                let s = arena.compile_named(
                    DensityGraphId::OverworldChunkSurfaceLevel,
                    &mut random_state,
                )?;
                let f = arena
                    .compile_named(DensityGraphId::OverworldFinalDensity, &mut random_state)?;
                let aq = Self::compile_overworld_aquifer(
                    &mut arena,
                    &mut random_state,
                    PresetGraphId::OverworldAquiferExclusion,
                    DensityGraphId::OverworldPreliminarySurfaceLevel,
                )?;
                (t, v, c, e, d, r, s, f, Some(aq))
            }
            NoiseSettingsPreset::LargeBiomes => {
                let t = arena.compile_named(
                    DensityGraphId::OverworldLargeBiomesTemperature,
                    &mut random_state,
                )?;
                let v = arena.compile_named(
                    DensityGraphId::OverworldLargeBiomesVegetation,
                    &mut random_state,
                )?;
                let c = arena.compile_named(
                    DensityGraphId::OverworldLargeBiomesContinents,
                    &mut random_state,
                )?;
                let e = arena.compile_named(
                    DensityGraphId::OverworldLargeBiomesErosion,
                    &mut random_state,
                )?;
                let d = arena
                    .compile_named(DensityGraphId::OverworldLargeBiomesDepth, &mut random_state)?;
                let r = arena.compile_named(DensityGraphId::OverworldRidges, &mut random_state)?;
                let s = arena.compile_named(
                    DensityGraphId::OverworldLargeBiomesChunkSurfaceLevel,
                    &mut random_state,
                )?;
                let f = arena.compile_named(
                    DensityGraphId::OverworldLargeBiomesFinalDensity,
                    &mut random_state,
                )?;
                let aq = Self::compile_overworld_aquifer(
                    &mut arena,
                    &mut random_state,
                    PresetGraphId::LargeBiomesAquiferExclusion,
                    DensityGraphId::OverworldLargeBiomesPreliminarySurfaceLevel,
                )?;
                (t, v, c, e, d, r, s, f, Some(aq))
            }
            NoiseSettingsPreset::Amplified => {
                let t =
                    arena.compile_named(DensityGraphId::OverworldTemperature, &mut random_state)?;
                let v =
                    arena.compile_named(DensityGraphId::OverworldVegetation, &mut random_state)?;
                let c =
                    arena.compile_named(DensityGraphId::OverworldContinents, &mut random_state)?;
                let e = arena.compile_named(DensityGraphId::OverworldErosion, &mut random_state)?;
                let d = arena
                    .compile_named(DensityGraphId::OverworldAmplifiedDepth, &mut random_state)?;
                let r = arena.compile_named(DensityGraphId::OverworldRidges, &mut random_state)?;
                let s = arena.compile_named(
                    DensityGraphId::OverworldAmplifiedChunkSurfaceLevel,
                    &mut random_state,
                )?;
                let f = arena.compile_named(
                    DensityGraphId::OverworldAmplifiedFinalDensity,
                    &mut random_state,
                )?;
                let aq = Self::compile_overworld_aquifer(
                    &mut arena,
                    &mut random_state,
                    PresetGraphId::AmplifiedAquiferExclusion,
                    DensityGraphId::OverworldAmplifiedPreliminarySurfaceLevel,
                )?;
                (t, v, c, e, d, r, s, f, Some(aq))
            }
            NoiseSettingsPreset::Nether => {
                let t =
                    arena.compile_preset(PresetGraphId::NetherTemperature, &mut random_state)?;
                let v = arena.compile_preset(PresetGraphId::NetherVegetation, &mut random_state)?;
                let f =
                    arena.compile_preset(PresetGraphId::NetherFinalDensity, &mut random_state)?;
                (t, v, zero, zero, zero, zero, zero, f, None)
            }
            NoiseSettingsPreset::End => {
                let e = arena.compile_named(DensityGraphId::EndIslands, &mut random_state)?;
                let f = arena.compile_preset(PresetGraphId::EndFinalDensity, &mut random_state)?;
                (zero, zero, zero, e, zero, zero, zero, f, None)
            }
            NoiseSettingsPreset::Caves => {
                let f =
                    arena.compile_preset(PresetGraphId::CavesFinalDensity, &mut random_state)?;
                (zero, zero, zero, zero, zero, zero, zero, f, None)
            }
            NoiseSettingsPreset::FloatingIslands => {
                let f = arena.compile_preset(
                    PresetGraphId::FloatingIslandsFinalDensity,
                    &mut random_state,
                )?;
                (zero, zero, zero, zero, zero, zero, zero, f, None)
            }
        };

        let aquifer_random = random_state.get_or_create_random_factory("minecraft:aquifer");
        let settings = NoiseGeneratorSettings {
            preset,
            noise: preset.noise_settings(),
            default_block: preset.default_block(),
            default_fluid: preset.default_fluid(),
            sea_level: preset.sea_level(),
            legacy_random_source: legacy,
            disable_mob_generation: preset.disable_mob_generation(),
            aquifers,
        };

        Ok(Self {
            settings,
            temperature,
            vegetation,
            continents,
            erosion,
            depth,
            ridges,
            chunk_surface_level,
            final_density,
            arena,
            edges: crate::vanilla_density::TerrainEdges::default(),
            surfaces: Arc::default(),
            aquifer_random,
            random_state,
        })
    }

    fn compile_overworld_aquifer(
        arena: &mut CompiledDensityArena,
        random_state: &mut VanillaRandomState,
        exclusion_preset: PresetGraphId,
        surface_level_graph: DensityGraphId,
    ) -> Result<AquiferConfig, DensityError> {
        Ok(AquiferConfig {
            barrier: arena.compile_preset(PresetGraphId::OverworldAquiferBarrier, random_state)?,
            fluid_level_floodedness: arena
                .compile_preset(PresetGraphId::OverworldAquiferFloodedness, random_state)?,
            fluid_level_spread: arena
                .compile_preset(PresetGraphId::OverworldAquiferSpread, random_state)?,
            lava: arena.compile_preset(PresetGraphId::OverworldAquiferLava, random_state)?,
            exclusion: arena.compile_preset(exclusion_preset, random_state)?,
            surface_level: arena.compile_named(surface_level_graph, random_state)?,
        })
    }

    #[inline]
    pub fn arena(&self) -> &CompiledDensityArena {
        &self.arena
    }

    #[inline]
    pub fn random_state(&self) -> &VanillaRandomState {
        &self.random_state
    }

    #[inline]
    pub fn sample_value(
        &self,
        ctx: &mut SamplerContext<'_>,
        field: CompiledDensityRef,
        block_x: i32,
        block_y: i32,
        block_z: i32,
    ) -> f32 {
        self.arena
            .sample_value(ctx, field, block_x, block_y, block_z)
    }

    #[inline]
    pub fn sample_final_density(
        &self,
        ctx: &mut SamplerContext<'_>,
        block_x: i32,
        block_y: i32,
        block_z: i32,
    ) -> f32 {
        self.arena
            .sample_value(ctx, self.final_density, block_x, block_y, block_z)
    }

    pub fn sample_final_density_volume(
        &self,
        ctx: &mut SamplerContext<'_>,
        volume: DensityVolume,
        out: &mut [f32],
    ) -> Result<(), DensityError> {
        self.arena
            .sample_volume_into(ctx, self.final_density, volume, out)
    }

    /// Samples all 6 climate parameters `(T, V, C, E, D, W)` at biome quart coordinates,
    /// matching `Climate.Sampler.sample(quartX, quartY, quartZ)`.
    pub fn sample_climate_at_quart(
        &self,
        ctx: &mut SamplerContext<'_>,
        quart_x: i32,
        quart_y: i32,
        quart_z: i32,
    ) -> [f32; 6] {
        let bx = quart_to_block(quart_x);
        let by = quart_to_block(quart_y);
        let bz = quart_to_block(quart_z);
        [
            self.arena.sample_value(ctx, self.temperature, bx, by, bz),
            self.arena.sample_value(ctx, self.vegetation, bx, by, bz),
            self.arena.sample_value(ctx, self.continents, bx, by, bz),
            self.arena.sample_value(ctx, self.erosion, bx, by, bz),
            self.arena.sample_value(ctx, self.depth, bx, by, bz),
            self.arena.sample_value(ctx, self.ridges, bx, by, bz),
        ]
    }

    #[inline]
    pub fn global_fluid_picker(&self) -> VanillaFluidPicker {
        VanillaFluidPicker::new(self.settings.sea_level, self.settings.default_fluid)
    }

    pub fn create_noise_chunk(
        &self,
        ctx: &mut SamplerContext<'_>,
        volume: DensityVolume,
    ) -> Result<NoiseChunk, DensityError> {
        self.prepare_chunk(ctx, volume, None)
    }

    fn prepare_chunk(
        &self,
        ctx: &mut SamplerContext<'_>,
        volume: DensityVolume,
        shared: Option<Arc<AquiferSurfaces>>,
    ) -> Result<NoiseChunk, DensityError> {
        let picker = self.global_fluid_picker();
        let aquifer = match self.settings.aquifers {
            Some(config) => Aquifer::NoiseBased(NoiseBasedAquifer::with_surfaces(
                &self.arena,
                ctx,
                config,
                self.aquifer_random,
                volume,
                picker,
                shared,
            )?),
            None => Aquifer::Disabled(DisabledAquifer::new(picker)),
        };
        Ok(NoiseChunk {
            volume,
            aquifer,
            default_block: self.settings.default_block,
            density_buffer: vec![0.0; volume.size()],
        })
    }

    pub fn create_chunk_noise_chunk(
        &self,
        ctx: &mut SamplerContext<'_>,
        chunk_x: i32,
        chunk_z: i32,
    ) -> Result<NoiseChunk, DensityError> {
        self.create_noise_chunk(ctx, self.chunk_volume(chunk_x, chunk_z))
    }

    // Only the generator uses the fixed, unblended Overworld router.
    pub(crate) fn create_terrain_chunk(
        &self,
        ctx: &mut SamplerContext<'_>,
        x: i32,
        z: i32,
    ) -> Result<NoiseChunk, DensityError> {
        let shared = (self.settings.preset == NoiseSettingsPreset::Overworld && !ctx.has_blender())
            .then(|| Arc::clone(&self.surfaces));
        self.prepare_chunk(ctx, self.chunk_volume(x, z), shared)
    }

    fn chunk_volume(&self, chunk_x: i32, chunk_z: i32) -> DensityVolume {
        let ns = self.settings.noise;
        DensityVolume::block_grid(
            16,
            ns.height.max(0) as usize,
            16,
            chunk_x << 4,
            ns.min_y,
            chunk_z << 4,
        )
    }
}

// ---------------------------------------------------------------------------
// FluidPicker & Aquifer (`Aquifer.java` at `70d65961`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FluidStatus {
    pub fluid_level: i32,
    pub fluid_type: VanillaBlockState,
}

impl FluidStatus {
    #[inline]
    pub const fn at(self, block_y: i32) -> VanillaBlockState {
        if block_y < self.fluid_level {
            self.fluid_type
        } else {
            BLOCK_AIR
        }
    }
}

pub trait FluidPicker {
    fn compute_fluid(&self, block_x: i32, block_y: i32, block_z: i32) -> FluidStatus;
}

/// Vanilla fluid picker matching `NoiseBasedChunkGenerator.createFluidPicker`:
/// - `y < min(-54, sea_level)` -> `(-54, LAVA)`
/// - otherwise -> `(sea_level, default_fluid)`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VanillaFluidPicker {
    lava_status: FluidStatus,
    sea_status: FluidStatus,
    lava_threshold_y: i32,
}

impl VanillaFluidPicker {
    #[inline]
    pub const fn new(sea_level: i32, default_fluid: VanillaBlockState) -> Self {
        Self {
            lava_status: FluidStatus {
                fluid_level: -54,
                fluid_type: BLOCK_LAVA,
            },
            sea_status: FluidStatus {
                fluid_level: sea_level,
                fluid_type: default_fluid,
            },
            lava_threshold_y: if -54 < sea_level { -54 } else { sea_level },
        }
    }
}

impl FluidPicker for VanillaFluidPicker {
    #[inline]
    fn compute_fluid(&self, _block_x: i32, block_y: i32, _block_z: i32) -> FluidStatus {
        if block_y < self.lava_threshold_y {
            self.lava_status
        } else {
            self.sea_status
        }
    }
}

#[derive(Debug, Clone)]
pub enum Aquifer {
    Disabled(DisabledAquifer),
    NoiseBased(NoiseBasedAquifer),
}

impl Aquifer {
    pub(crate) fn carve(
        &mut self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        [x, y, z]: [i32; 3],
        band: &mut AquiferBand,
    ) -> Option<VanillaBlockState> {
        match self {
            Self::Disabled(a) => a.compute_substance(x, y, z, 0.0),
            Self::NoiseBased(a) => {
                // Carvers revisit the same aquifer sites as terrain. A
                // uniform cell has zero pressure and no internal fluid
                // transitions. The lava boundary still needs the full rule.
                if !a.terrain_cells.is_empty()
                    && y > a.global_fluid_picker.lava_threshold_y
                    && y <= a.skip_sampling_above_y
                {
                    let cx = NoiseBasedAquifer::grid_x(x + NoiseBasedAquifer::SAMPLE_OFFSET_X);
                    let cy = NoiseBasedAquifer::grid_y(y + NoiseBasedAquifer::SAMPLE_OFFSET_Y);
                    let cz = NoiseBasedAquifer::grid_z(z + NoiseBasedAquifer::SAMPLE_OFFSET_Z);
                    let slot = a.grid_index(cx, cy, cz);
                    if let Some(Some(cell)) = a.terrain_cells.get(slot)
                        && let Some(fluid) = cell.uniform
                    {
                        a.should_schedule_fluid_update = false;
                        return Some(fluid.at(y));
                    }
                }
                a.substance(arena, ctx, [x, y, z], 0.0, Some(band))
            }
        }
    }

    pub fn compute_substance(
        &mut self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        density: f64,
    ) -> Option<VanillaBlockState> {
        match self {
            Self::Disabled(a) => a.compute_substance(block_x, block_y, block_z, density),
            Self::NoiseBased(a) => {
                a.compute_substance(arena, ctx, block_x, block_y, block_z, density)
            }
        }
    }

    #[inline]
    pub fn should_schedule_fluid_update(&self) -> bool {
        match self {
            Self::Disabled(_) => false,
            Self::NoiseBased(a) => a.should_schedule_fluid_update(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DisabledAquifer {
    picker: VanillaFluidPicker,
}

impl DisabledAquifer {
    #[inline]
    pub const fn new(picker: VanillaFluidPicker) -> Self {
        Self { picker }
    }

    #[inline]
    pub fn compute_substance(
        &self,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        density: f64,
    ) -> Option<VanillaBlockState> {
        if density > 0.0 {
            None
        } else {
            Some(
                self.picker
                    .compute_fluid(block_x, block_y, block_z)
                    .at(block_y),
            )
        }
    }
}

#[derive(Debug, Default)]
struct AquiferSurfaces {
    fluids: [std::sync::Mutex<Vec<Option<FluidSample>>>; 16],
    points: std::sync::Mutex<Vec<Option<SurfacePoint>>>,
    tiles: std::sync::Mutex<Vec<Option<SurfaceTile>>>,
}

// Keep the 4×4 quart tiles sampled in volume mode separate from the
// scalar samples. The two evaluation paths may round differently.
// A site is shared by several chunk-local grids. Quantized surface
// samples can differ at their edges, so key on both inputs reaching the
// final fluid rules. A miss or contended shard always samples normally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FluidInputs {
    site: [i32; 3],
    global: FluidStatus,
    lowest: i32,
    center_wet: bool,
    fields: AquiferConfig,
}

#[derive(Debug, Clone, Copy)]
struct FluidSample {
    inputs: FluidInputs,
    result: FluidStatus,
}

#[derive(Debug, Clone, Copy)]
struct SurfaceTile {
    x: i32,
    z: i32,
    field: CompiledDensityRef,
    levels: [i32; 16],
}

impl AquiferSurfaces {
    fn fluid(&self, inputs: FluidInputs, sample: impl FnOnce() -> FluidStatus) -> FluidStatus {
        let [x, y, z] = inputs.site;
        let slot = (((x >> 4) & 31) + 32 * ((z >> 4) & 31)) as usize;
        let shard = &self.fluids[(y.div_euclid(12) & 15) as usize];
        if let Ok(entries) = shard.try_lock()
            && let Some(Some(entry)) = entries.get(slot)
            && entry.inputs == inputs
        {
            return entry.result;
        }
        let result = sample();
        if let Ok(mut entries) = shard.try_lock() {
            if entries.is_empty() {
                entries.resize(32 * 32, None);
            }
            entries[slot] = Some(FluidSample { inputs, result });
        }
        result
    }

    fn tile(
        &self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        field: CompiledDensityRef,
        volume: DensityVolume,
    ) -> Result<[i32; 16], DensityError> {
        let (x, z) = (volume.min_x, volume.min_z);
        let slot = (((x >> 4) & 31) + 32 * ((z >> 4) & 31)) as usize;
        if let Ok(tiles) = self.tiles.try_lock()
            && let Some(Some(tile)) = tiles.get(slot)
            && tile.x == x
            && tile.z == z
            && tile.field == field
        {
            return Ok(tile.levels);
        }
        let mut samples = [0.0; 16];
        arena.sample_volume_into(ctx, field, volume, &mut samples)?;
        let levels = samples.map(|v| v.floor() as i32);
        if let Ok(mut tiles) = self.tiles.try_lock() {
            if tiles.is_empty() {
                tiles.resize(32 * 32, None);
            }
            tiles[slot] = Some(SurfaceTile {
                x,
                z,
                field,
                levels,
            });
        }
        Ok(levels)
    }
}

// The ordinary 11×11 quart volume plus the 13 fluid offsets extending
// three chunks west and one to each other side. Other shapes retain the
// general map. A miss outside the window is always safe to resample.
#[derive(Debug, Clone)]
enum SurfaceLevels {
    Window {
        x: i32,
        z: i32,
        cells: Box<[Option<i32>; 27 * 19]>,
    },
    General(HashMap<(i32, i32), i32>),
}

impl SurfaceLevels {
    fn index(x: i32, z: i32) -> Option<usize> {
        let (x, z) = ((x >> 2) as usize, (z >> 2) as usize);
        (x < 27 && z < 19).then(|| x + z * 27)
    }

    fn get(&self, bx: i32, bz: i32) -> Option<i32> {
        match self {
            Self::Window { x, z, cells } => cells[Self::index(bx - *x, bz - *z)?],
            Self::General(map) => map.get(&(bx, bz)).copied(),
        }
    }

    fn insert(&mut self, bx: i32, bz: i32, value: i32) {
        match self {
            Self::Window { x, z, cells } => {
                if let Some(slot) = Self::index(bx - *x, bz - *z) {
                    cells[slot] = Some(value);
                }
            }
            Self::General(map) => {
                map.insert((bx, bz), value);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct SurfacePoint {
    x: i32,
    z: i32,
    field: CompiledDensityRef,
    value: i32,
}

impl AquiferSurfaces {
    fn level(
        &self,
        x: i32,
        z: i32,
        field: CompiledDensityRef,
        sample: impl FnOnce() -> i32,
    ) -> i32 {
        let slot = (((x >> 2) & 127) + 128 * ((z >> 2) & 127)) as usize;
        if let Ok(entries) = self.points.try_lock()
            && let Some(Some(point)) = entries.get(slot)
            && point.x == x
            && point.z == z
            && point.field == field
        {
            return point.value;
        }
        let value = sample();
        if let Ok(mut entries) = self.points.try_lock() {
            if entries.is_empty() {
                entries.resize(128 * 128, None);
            }
            entries[slot] = Some(SurfacePoint { x, z, field, value });
        }
        value
    }
}

// Per aquifer, adjacent columns also share the vertical component
// of every site distance. Index by the anchor cell, never by height
// alone. A 128-entry direct map holds at most 64 KiB of sample data.
#[derive(Debug, Clone)]
struct BandSites {
    anchor: usize,
    sites: [usize; 12],
    xz: [[i32; 2]; 12],
    vertical: [[i16; 12]; 12],
}

impl BandSites {
    // Each site supplies twelve distances, one per block height.
    // Sort three groups of four. Pair the lowest of one group with
    // the highest of the other to discard their upper half in one pass.
    #[inline]
    fn closest(&self, x: i32, z: i32) -> [[i16; 12]; 4] {
        type Keys = [[i16; 12]; 4];
        #[inline]
        fn order(keys: &mut Keys, i: usize, j: usize) {
            let (a, b) = (keys[i], keys[j]);
            keys[i] = std::array::from_fn(|k| a[k].min(b[k]));
            keys[j] = std::array::from_fn(|k| a[k].max(b[k]));
        }
        let sorted = |start: usize| -> Keys {
            let mut rows = std::array::from_fn(|i| {
                let [sx, sz] = self.xz[start + i];
                let dx = sx - x;
                let dz = sz - z;
                let horizontal = ((dx * dx + dz * dz) * 16) as i16;
                self.vertical[start + i].map(|dy| horizontal + dy)
            });
            order(&mut rows, 0, 1);
            order(&mut rows, 2, 3);
            order(&mut rows, 0, 2);
            order(&mut rows, 1, 3);
            order(&mut rows, 1, 2);
            rows
        };
        let mut best = sorted(0);
        for start in [4, 8] {
            let next = sorted(start);
            for (row, other) in best.iter_mut().zip(next.iter().rev()) {
                *row = std::array::from_fn(|k| row[k].min(other[k]));
            }
            // The four retained rows form a bitonic sequence per height.
            order(&mut best, 0, 2);
            order(&mut best, 1, 3);
            order(&mut best, 0, 1);
            order(&mut best, 2, 3);
        }
        best
    }

    fn prepare(aq: &mut NoiseBasedAquifer, anchor: usize, [cx, cy, cz]: [i32; 3]) -> Self {
        let bottom = cy * 12 - NoiseBasedAquifer::SAMPLE_OFFSET_Y;
        let mut plan = Self {
            anchor,
            sites: [0; 12],
            xz: [[0; 2]; 12],
            vertical: [[0; 12]; 12],
        };
        let mut order = 12;
        for gx in cx..=cx + 1 {
            for gy in cy - 1..=cy + 1 {
                for gz in cz..=cz + 1 {
                    order -= 1;
                    let idx = aq.grid_index(gx, gy, gz);
                    plan.sites[order] = idx;
                    let [sx, sy, sz] = aq.location(idx, gx, gy, gz);
                    plan.xz[order] = [sx, sz];
                    let start = (sy - bottom) as i16;
                    plan.vertical[order] = std::array::from_fn(|i| {
                        let dy = start - i as i16;
                        dy * dy * 16 + order as i16
                    });
                }
            }
        }
        plan
    }
}

/// Adjacent blocks in one 12-high cell share the same 12 sites. Rank all
/// heights together with integer min/max, keeping the four closest sites.
/// The low four bits order equal distances last-visited first, matching
/// the scalar >= comparisons. |dx|,|dz| <= 20 and |dy| <= 22, so a key is
/// at most (20² + 20² + 22²) * 16 + 11 = 20555, even at negative heights.
pub(crate) struct AquiferBand {
    bottom: i32,
    sites: [usize; 12],
    keys: [[i16; 12]; 4],
}

impl AquiferBand {
    pub(crate) fn new() -> Self {
        Self {
            bottom: i32::MAX,
            sites: [0; 12],
            keys: [[i16::MAX; 12]; 4],
        }
    }

    fn fill(&mut self, aq: &mut NoiseBasedAquifer, x: i32, y: i32, z: i32) {
        let cx = NoiseBasedAquifer::grid_x(x + NoiseBasedAquifer::SAMPLE_OFFSET_X);
        let cy = NoiseBasedAquifer::grid_y(y + NoiseBasedAquifer::SAMPLE_OFFSET_Y);
        let cz = NoiseBasedAquifer::grid_z(z + NoiseBasedAquifer::SAMPLE_OFFSET_Z);
        self.bottom = cy * 12 - NoiseBasedAquifer::SAMPLE_OFFSET_Y;
        #[cfg(test)]
        let time_band = std::time::Instant::now();
        if aq.band_sites.is_empty() {
            aq.band_sites = vec![None; 128].into_boxed_slice();
        }
        let anchor = aq.grid_index(cx, cy, cz);
        let slot = anchor & 127;
        let plan = if let Some(plan) = &aq.band_sites[slot]
            && plan.anchor == anchor
        {
            plan
        } else {
            let prepared = BandSites::prepare(aq, anchor, [cx, cy, cz]);
            aq.band_sites[slot].insert(prepared)
        };
        self.sites = plan.sites;
        #[cfg(test)]
        let compare =
            crate::vanilla_features::PROFILE_COLUMNS.load(std::sync::atomic::Ordering::Relaxed);
        #[cfg(test)]
        let best = if !compare {
            let mut best = [[i16::MAX; 12]; 4];
            for (&[sx, sz], vertical) in plan.xz.iter().zip(&plan.vertical) {
                let dx = sx - x;
                let dz = sz - z;
                let horizontal = ((dx * dx + dz * dz) * 16) as i16;
                // Rank all twelve levels at once. Keep the levels adjacent
                // in each min/max step so independent comparisons vectorize.
                let mut keys = vertical.map(|dy| horizontal + dy);
                for row in &mut best {
                    let prior = *row;
                    *row = std::array::from_fn(|i| prior[i].min(keys[i]));
                    keys = std::array::from_fn(|i| prior[i].max(keys[i]));
                }
            }
            best
        } else {
            plan.closest(x, z)
        };
        #[cfg(not(test))]
        let best = plan.closest(x, z);
        #[cfg(test)]
        crate::vanilla_generator::record(76, time_band);
        self.keys = best;
    }

    #[inline]
    fn nearest(&mut self, aq: &mut NoiseBasedAquifer, x: i32, y: i32, z: i32) -> [(i32, usize); 4] {
        if y < self.bottom || y - self.bottom >= 12 {
            self.fill(aq, x, y, z);
        }
        let offset = (y - self.bottom) as usize;
        std::array::from_fn(|i| {
            let key = self.keys[i][offset];
            (i32::from(key >> 4), self.sites[(key & 15) as usize])
        })
    }
}

// Twelve sites are common to a 16x12x16 aquifer cell. If all twelve
// agree, every pressure comparison and flow test in this cell is zero.
// Otherwise even the highest possible fluid surface can be too far
// below a sample for the pressure barrier to add stone.
#[derive(Debug, Clone, Copy)]
struct AquiferCell {
    uniform: Option<FluidStatus>,
    air_from: i32,
}

impl AquiferCell {
    fn resolve(
        aq: &mut NoiseBasedAquifer,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        [cx, cy, cz]: [i32; 3],
    ) -> Self {
        let mut uniform = None;
        let mut max_level = i32::MIN;
        for x in cx..=cx + 1 {
            for y in cy - 1..=cy + 1 {
                for z in cz..=cz + 1 {
                    let index = aq.grid_index(x, y, z);
                    aq.location(index, x, y, z);
                    let fluid = aq.get_aquifer_status(arena, ctx, index);
                    if max_level == i32::MIN {
                        uniform = Some(fluid);
                    } else if uniform != Some(fluid) {
                        uniform = None;
                    }
                    max_level = max_level.max(fluid.fluid_level);
                }
            }
        }
        // Above both levels the gradient is (higher - y - 0.5) / 2.5.
        // From higher + 5 onward this is below -2, outside the barrier
        // noise interval. No fluid update can be emitted for air.
        Self {
            uniform,
            air_from: max_level.saturating_add(5),
        }
    }
}

#[derive(Debug, Clone)]
pub struct NoiseBasedAquifer {
    config: AquiferConfig,
    positional_random: VanillaPositionalFactory,
    global_fluid_picker: VanillaFluidPicker,
    aquifer_cache: Box<[Option<FluidStatus>]>,
    terrain_cells: Box<[Option<AquiferCell>]>,
    band_sites: Box<[Option<BandSites>]>,
    aquifer_location_cache: Box<[Option<[i32; 3]>]>,
    should_schedule_fluid_update: bool,
    skip_sampling_above_y: i32,
    min_grid_x: i32,
    min_grid_y: i32,
    min_grid_z: i32,
    grid_size_x: i32,
    grid_size_z: i32,
    surface_level_cache: SurfaceLevels,
    shared_surfaces: Option<Arc<AquiferSurfaces>>,
}

impl NoiseBasedAquifer {
    const X_RANGE: i32 = 10;
    const Y_RANGE: i32 = 9;
    const Z_RANGE: i32 = 10;
    const SAMPLE_OFFSET_X: i32 = -5;
    const SAMPLE_OFFSET_Y: i32 = 1;
    const SAMPLE_OFFSET_Z: i32 = -5;
    const FLOWING_UPDATE_SIMILARITY: f64 = 1.0 - ((12 * 12 - 10 * 10) as f64) / 25.0; // -0.76
    const SURFACE_SAMPLING_OFFSETS_IN_CHUNKS: [[i32; 2]; 13] = [
        [0, 0],
        [-2, -1],
        [-1, -1],
        [0, -1],
        [1, -1],
        [-3, 0],
        [-2, 0],
        [-1, 0],
        [1, 0],
        [-2, 1],
        [-1, 1],
        [0, 1],
        [1, 1],
    ];

    pub fn new(
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        config: AquiferConfig,
        positional_random: VanillaPositionalFactory,
        volume: DensityVolume,
        global_fluid_picker: VanillaFluidPicker,
    ) -> Result<Self, DensityError> {
        Self::with_surfaces(
            arena,
            ctx,
            config,
            positional_random,
            volume,
            global_fluid_picker,
            None,
        )
    }

    fn with_surfaces(
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        config: AquiferConfig,
        positional_random: VanillaPositionalFactory,
        volume: DensityVolume,
        global_fluid_picker: VanillaFluidPicker,
        shared_surfaces: Option<Arc<AquiferSurfaces>>,
    ) -> Result<Self, DensityError> {
        let min_grid_x = Self::grid_x(volume.min_x + Self::SAMPLE_OFFSET_X);
        let max_grid_x = Self::grid_x(volume.max_block_x() + Self::SAMPLE_OFFSET_X) + 1;
        let grid_size_x = max_grid_x - min_grid_x + 1;

        let min_grid_y = Self::grid_y(volume.min_y + Self::SAMPLE_OFFSET_Y) - 1;
        let max_grid_y = Self::grid_y(volume.max_block_y() + Self::SAMPLE_OFFSET_Y) + 1;
        let grid_size_y = max_grid_y - min_grid_y + 1;

        let min_grid_z = Self::grid_z(volume.min_z + Self::SAMPLE_OFFSET_Z);
        let max_grid_z = Self::grid_z(volume.max_block_z() + Self::SAMPLE_OFFSET_Z) + 1;
        let grid_size_z = max_grid_z - min_grid_z + 1;

        let total_grid_size = (grid_size_x as usize)
            .saturating_mul(grid_size_y as usize)
            .saturating_mul(grid_size_z as usize);

        let mut this = Self {
            config,
            positional_random,
            global_fluid_picker,
            aquifer_cache: vec![None; total_grid_size].into_boxed_slice(),
            terrain_cells: Box::default(),
            band_sites: Box::default(),
            aquifer_location_cache: vec![None; total_grid_size].into_boxed_slice(),
            should_schedule_fluid_update: false,
            skip_sampling_above_y: i32::MAX,
            min_grid_x,
            min_grid_y,
            min_grid_z,
            grid_size_x,
            grid_size_z,
            surface_level_cache: SurfaceLevels::General(HashMap::new()),
            shared_surfaces,
        };

        let max_surface = this.max_surface_level(
            arena,
            ctx,
            Self::from_grid_x(min_grid_x, 0),
            Self::from_grid_z(min_grid_z, 0),
            Self::from_grid_x(max_grid_x, 9),
            Self::from_grid_z(max_grid_z, 9),
        )?;
        let max_adjusted_surface = Self::adjust_surface_level(max_surface);
        let skip_grid_y = Self::grid_y(max_adjusted_surface + 12) + 1;
        this.skip_sampling_above_y = Self::from_grid_y(skip_grid_y, 11) - 1;
        Ok(this)
    }

    #[inline]
    const fn grid_x(block_coord: i32) -> i32 {
        block_coord >> 4
    }

    #[inline]
    const fn from_grid_x(grid_coord: i32, block_offset: i32) -> i32 {
        (grid_coord << 4) + block_offset
    }

    #[inline]
    const fn grid_y(block_coord: i32) -> i32 {
        block_coord.div_euclid(12)
    }

    #[inline]
    const fn from_grid_y(grid_coord: i32, block_offset: i32) -> i32 {
        grid_coord * 12 + block_offset
    }

    #[inline]
    const fn grid_z(block_coord: i32) -> i32 {
        block_coord >> 4
    }

    #[inline]
    const fn from_grid_z(grid_coord: i32, block_offset: i32) -> i32 {
        (grid_coord << 4) + block_offset
    }

    #[inline]
    const fn adjust_surface_level(preliminary_surface_level: i32) -> i32 {
        preliminary_surface_level + 8
    }

    #[inline]
    fn grid_index(&self, grid_x: i32, grid_y: i32, grid_z: i32) -> usize {
        let x = grid_x - self.min_grid_x;
        let y = grid_y - self.min_grid_y;
        let z = grid_z - self.min_grid_z;
        ((y * self.grid_size_z + z) * self.grid_size_x + x) as usize
    }

    fn max_surface_level(
        &mut self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        min_block_x: i32,
        min_block_z: i32,
        max_block_x: i32,
        max_block_z: i32,
    ) -> Result<i32, DensityError> {
        let min_qx = quart_from_block(min_block_x);
        let max_qx = quart_from_block(max_block_x);
        let min_qz = quart_from_block(min_block_z);
        let max_qz = quart_from_block(max_block_z);
        let vol = DensityVolume {
            size_x: (max_qx - min_qx + 1) as usize,
            size_y: 1,
            size_z: (max_qz - min_qz + 1) as usize,
            min_x: quart_to_block(min_qx),
            min_y: 0,
            min_z: quart_to_block(min_qz),
            step_x: 4,
            step_y: 1,
            step_z: 4,
        };
        if let Some(shared) = &self.shared_surfaces
            && vol.size_x == 11
            && vol.size_z == 11
        {
            let mut max_y = i32::MIN;
            let mut cells = Box::new([None; 27 * 19]);
            for z in [0, 4, 8] {
                for x in [0, 4, 8] {
                    let tile = DensityVolume {
                        size_x: 4,
                        size_z: 4,
                        min_x: vol.block_x(x),
                        min_z: vol.block_z(z),
                        ..vol
                    };
                    let levels = shared.tile(arena, ctx, self.config.surface_level, tile)?;
                    // The last tile on each axis has just three in-volume
                    // samples. The extra row/column must stay scalar misses.
                    for dz in 0..(11 - z).min(4) {
                        let base = x + 12 + (z + dz + 4) * 27;
                        for dx in 0..(11 - x).min(4) {
                            let level = levels[dx + dz * 4];
                            cells[base + dx] = Some(level);
                            max_y = max_y.max(level);
                        }
                    }
                }
            }
            self.surface_level_cache = SurfaceLevels::Window {
                x: vol.min_x - 48,
                z: vol.min_z - 16,
                cells,
            };
            return Ok(max_y);
        }
        let mut buf = vec![0.0_f32; vol.size()];
        arena.sample_volume_into(ctx, self.config.surface_level, vol, &mut buf)?;
        let mut max_y = i32::MIN;
        for iz in 0..vol.size_z {
            let bz = vol.block_z(iz);
            for ix in 0..vol.size_x {
                let bx = vol.block_x(ix);
                let surface = buf[vol.index_unchecked(ix, 0, iz)].floor() as i32;
                self.surface_level_cache.insert(bx, bz, surface);
                if surface > max_y {
                    max_y = surface;
                }
            }
        }
        Ok(max_y)
    }

    fn surface_level(
        &mut self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        block_x: i32,
        block_z: i32,
    ) -> i32 {
        let qx = quart_to_block(quart_from_block(block_x));
        let qz = quart_to_block(quart_from_block(block_z));
        if let Some(cached) = self.surface_level_cache.get(qx, qz) {
            return cached;
        }
        let field = self.config.surface_level;
        let mut sample = || {
            #[cfg(test)]
            let time_scalar_surface = std::time::Instant::now();
            let val = arena.sample_value(ctx, field, qx, 0, qz).floor() as i32;
            #[cfg(test)]
            crate::vanilla_generator::record(49, time_scalar_surface);
            val
        };
        let val = match &self.shared_surfaces {
            Some(shared) => shared.level(qx, qz, field, sample),
            None => sample(),
        };
        self.surface_level_cache.insert(qx, qz, val);
        val
    }

    #[inline]
    pub fn should_schedule_fluid_update(&self) -> bool {
        self.should_schedule_fluid_update
    }

    #[inline]
    fn location(&mut self, index: usize, gx: i32, gy: i32, gz: i32) -> [i32; 3] {
        if let Some(existing) = self.aquifer_location_cache[index] {
            existing
        } else {
            let mut rng = self.positional_random.at(gx, gy, gz);
            let ox = rng.next_int_bound(Self::X_RANGE).unwrap_or(0);
            let oy = rng.next_int_bound(Self::Y_RANGE).unwrap_or(0);
            let oz = rng.next_int_bound(Self::Z_RANGE).unwrap_or(0);
            let computed = [
                Self::from_grid_x(gx, ox),
                Self::from_grid_y(gy, oy),
                Self::from_grid_z(gz, oz),
            ];
            self.aquifer_location_cache[index] = Some(computed);
            computed
        }
    }

    fn nearest(&mut self, block_x: i32, block_y: i32, block_z: i32) -> [(i32, usize); 4] {
        let x_anchor = Self::grid_x(block_x + Self::SAMPLE_OFFSET_X);
        let y_anchor = Self::grid_y(block_y + Self::SAMPLE_OFFSET_Y);
        let z_anchor = Self::grid_z(block_z + Self::SAMPLE_OFFSET_Z);

        let mut d2_1 = i32::MAX;
        let mut d2_2 = i32::MAX;
        let mut d2_3 = i32::MAX;
        let mut d2_4 = i32::MAX;
        let mut idx1 = 0_usize;
        let mut idx2 = 0_usize;
        let mut idx3 = 0_usize;
        let mut idx4 = 0_usize;

        for x1 in 0..=1 {
            for y1 in -1..=1 {
                for z1 in 0..=1 {
                    let gx = x_anchor + x1;
                    let gy = y_anchor + y1;
                    let gz = z_anchor + z1;
                    let index = self.grid_index(gx, gy, gz);
                    let loc = self.location(index, gx, gy, gz);
                    let dx = loc[0] - block_x;
                    let dy = loc[1] - block_y;
                    let dz = loc[2] - block_z;
                    let new_d2 = dx * dx + dy * dy + dz * dz;

                    if d2_1 >= new_d2 {
                        idx4 = idx3;
                        idx3 = idx2;
                        idx2 = idx1;
                        idx1 = index;
                        d2_4 = d2_3;
                        d2_3 = d2_2;
                        d2_2 = d2_1;
                        d2_1 = new_d2;
                    } else if d2_2 >= new_d2 {
                        idx4 = idx3;
                        idx3 = idx2;
                        idx2 = index;
                        d2_4 = d2_3;
                        d2_3 = d2_2;
                        d2_2 = new_d2;
                    } else if d2_3 >= new_d2 {
                        idx4 = idx3;
                        idx3 = index;
                        d2_4 = d2_3;
                        d2_3 = new_d2;
                    } else if d2_4 >= new_d2 {
                        idx4 = index;
                        d2_4 = new_d2;
                    }
                }
            }
        }

        [(d2_1, idx1), (d2_2, idx2), (d2_3, idx3), (d2_4, idx4)]
    }

    pub fn compute_substance(
        &mut self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        density: f64,
    ) -> Option<VanillaBlockState> {
        self.substance(arena, ctx, [block_x, block_y, block_z], density, None)
    }

    fn substance(
        &mut self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        [block_x, block_y, block_z]: [i32; 3],
        density: f64,
        band: Option<&mut AquiferBand>,
    ) -> Option<VanillaBlockState> {
        if density > 0.0 {
            self.should_schedule_fluid_update = false;
            return None;
        }
        let global_fluid = self
            .global_fluid_picker
            .compute_fluid(block_x, block_y, block_z);
        if block_y > self.skip_sampling_above_y {
            self.should_schedule_fluid_update = false;
            return Some(global_fluid.at(block_y));
        }
        if global_fluid.at(block_y) == BLOCK_LAVA {
            self.should_schedule_fluid_update = false;
            return Some(BLOCK_LAVA);
        }

        let [(d2_1, idx1), (d2_2, idx2), (d2_3, idx3), (d2_4, idx4)] = match band {
            Some(band) => band.nearest(self, block_x, block_y, block_z),
            None => self.nearest(block_x, block_y, block_z),
        };
        let closest1 = self.get_aquifer_status(arena, ctx, idx1);
        let similarity12 = Self::similarity(d2_1, d2_2);
        let fluid_state = closest1.at(block_y);

        if similarity12 <= 0.0 {
            if similarity12 >= Self::FLOWING_UPDATE_SIMILARITY {
                let closest2 = self.get_aquifer_status(arena, ctx, idx2);
                self.should_schedule_fluid_update = closest1 != closest2;
            } else {
                self.should_schedule_fluid_update = false;
            }
            return Some(fluid_state);
        }

        if fluid_state == BLOCK_WATER
            && self
                .global_fluid_picker
                .compute_fluid(block_x, block_y - 1, block_z)
                .at(block_y - 1)
                == BLOCK_LAVA
        {
            self.should_schedule_fluid_update = true;
            return Some(fluid_state);
        }

        let mut barrier_noise_cache = f64::NAN;
        let closest2 = self.get_aquifer_status(arena, ctx, idx2);
        let barrier12 = similarity12
            * self.calculate_pressure(
                arena,
                ctx,
                block_x,
                block_y,
                block_z,
                &mut barrier_noise_cache,
                closest1,
                closest2,
            );
        if density + barrier12 > 0.0 {
            self.should_schedule_fluid_update = false;
            return None;
        }

        let closest3 = self.get_aquifer_status(arena, ctx, idx3);
        let similarity13 = Self::similarity(d2_1, d2_3);
        if similarity13 > 0.0 {
            let barrier13 = similarity12
                * similarity13
                * self.calculate_pressure(
                    arena,
                    ctx,
                    block_x,
                    block_y,
                    block_z,
                    &mut barrier_noise_cache,
                    closest1,
                    closest3,
                );
            if density + barrier13 > 0.0 {
                self.should_schedule_fluid_update = false;
                return None;
            }
        }

        let similarity23 = Self::similarity(d2_2, d2_3);
        if similarity23 > 0.0 {
            let barrier23 = similarity12
                * similarity23
                * self.calculate_pressure(
                    arena,
                    ctx,
                    block_x,
                    block_y,
                    block_z,
                    &mut barrier_noise_cache,
                    closest2,
                    closest3,
                );
            if density + barrier23 > 0.0 {
                self.should_schedule_fluid_update = false;
                return None;
            }
        }

        let may_flow12 = closest1 != closest2;
        let may_flow23 = similarity23 >= Self::FLOWING_UPDATE_SIMILARITY && closest2 != closest3;
        let may_flow13 = similarity13 >= Self::FLOWING_UPDATE_SIMILARITY && closest1 != closest3;

        if !may_flow12 && !may_flow23 && !may_flow13 {
            self.should_schedule_fluid_update = similarity13 >= Self::FLOWING_UPDATE_SIMILARITY
                && Self::similarity(d2_1, d2_4) >= Self::FLOWING_UPDATE_SIMILARITY
                && closest1 != self.get_aquifer_status(arena, ctx, idx4);
        } else {
            self.should_schedule_fluid_update = true;
        }

        Some(fluid_state)
    }

    #[inline]
    fn similarity(d2_1: i32, d2_2: i32) -> f64 {
        1.0 - f64::from(d2_2 - d2_1) / 25.0
    }

    #[allow(clippy::too_many_arguments)]
    fn calculate_pressure(
        &self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        barrier_noise_cache: &mut f64,
        closest1: FluidStatus,
        closest2: FluidStatus,
    ) -> f64 {
        let type1 = closest1.at(block_y);
        let type2 = closest2.at(block_y);
        if (type1 == BLOCK_LAVA && type2 == BLOCK_WATER)
            || (type1 == BLOCK_WATER && type2 == BLOCK_LAVA)
        {
            return 2.0;
        }
        let fluid_y_diff = (closest1.fluid_level - closest2.fluid_level).abs();
        if fluid_y_diff == 0 {
            return 0.0;
        }

        let average_fluid_y = 0.5 * f64::from(closest1.fluid_level + closest2.fluid_level);
        let how_far_above = (f64::from(block_y) + 0.5) - average_fluid_y;
        let base_value = f64::from(fluid_y_diff) * 0.5;
        let distance_towards_middle = base_value - how_far_above.abs();

        let gradient = if how_far_above > 0.0 {
            let amp = distance_towards_middle;
            if amp > 0.0 { amp / 1.5 } else { amp / 2.5 }
        } else {
            let amp = 3.0 + distance_towards_middle;
            if amp > 0.0 { amp / 3.0 } else { amp / 10.0 }
        };

        let noise_value = if (-2.0..=2.0).contains(&gradient) {
            if barrier_noise_cache.is_nan() {
                let sampled = f64::from(arena.sample_value(
                    ctx,
                    self.config.barrier,
                    block_x,
                    block_y,
                    block_z,
                ));
                *barrier_noise_cache = sampled;
                sampled
            } else {
                *barrier_noise_cache
            }
        } else {
            0.0
        };

        2.0 * (noise_value + gradient)
    }

    fn get_aquifer_status(
        &mut self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        index: usize,
    ) -> FluidStatus {
        if let Some(status) = self.aquifer_cache[index] {
            return status;
        }
        let loc = self.aquifer_location_cache[index].unwrap_or([0, 0, 0]);
        #[cfg(test)]
        let time_fluid = std::time::Instant::now();
        let status = self.compute_fluid(arena, ctx, loc[0], loc[1], loc[2]);
        #[cfg(test)]
        crate::vanilla_generator::record(48, time_fluid);
        self.aquifer_cache[index] = Some(status);
        status
    }

    fn compute_fluid(
        &mut self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        x: i32,
        y: i32,
        z: i32,
    ) -> FluidStatus {
        let global_fluid = self.global_fluid_picker.compute_fluid(x, y, z);
        let mut lowest_preliminary_surface = i32::MAX;
        let top_of_cell = y + 12;
        let bottom_of_cell = y - 12;
        let mut center_under_global_fluid = false;

        for [ox, oz] in Self::SURFACE_SAMPLING_OFFSETS_IN_CHUNKS {
            let sample_x = x + (ox << 4);
            let sample_z = z + (oz << 4);
            let surface_level = self.surface_level(arena, ctx, sample_x, sample_z);
            let adjusted = Self::adjust_surface_level(surface_level);
            let is_center = ox == 0 && oz == 0;

            if is_center && bottom_of_cell > adjusted {
                return global_fluid;
            }
            let top_pokes_above = top_of_cell > adjusted;
            if top_pokes_above || is_center {
                let global_at_surface = self
                    .global_fluid_picker
                    .compute_fluid(sample_x, adjusted, sample_z);
                if !blocks::is_air(global_at_surface.at(adjusted)) {
                    if is_center {
                        center_under_global_fluid = true;
                    }
                    if top_pokes_above {
                        return global_at_surface;
                    }
                }
            }
            if surface_level < lowest_preliminary_surface {
                lowest_preliminary_surface = surface_level;
            }
        }

        let mut sample = || {
            let fluid_surface_level = self.compute_surface_level(
                arena,
                ctx,
                x,
                y,
                z,
                global_fluid,
                lowest_preliminary_surface,
                center_under_global_fluid,
            );
            let fluid_type =
                self.compute_fluid_type(arena, ctx, x, y, z, global_fluid, fluid_surface_level);
            FluidStatus {
                fluid_level: fluid_surface_level,
                fluid_type,
            }
        };
        if let Some(shared) = &self.shared_surfaces {
            let inputs = FluidInputs {
                site: [x, y, z],
                global: global_fluid,
                lowest: lowest_preliminary_surface,
                center_wet: center_under_global_fluid,
                fields: self.config,
            };
            shared.fluid(inputs, sample)
        } else {
            sample()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_surface_level(
        &self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        x: i32,
        y: i32,
        z: i32,
        global_fluid: FluidStatus,
        lowest_surface_level: i32,
        center_under_global_fluid: bool,
    ) -> i32 {
        let (partially_floodedness, fully_floodedness) =
            if f64::from(arena.sample_value(ctx, self.config.exclusion, x, y, z)) > 0.0 {
                (-1.0, -1.0)
            } else {
                let depth_below_surface = Self::adjust_surface_level(lowest_surface_level) - y;
                let floodedness_factor = if center_under_global_fluid {
                    clamped_map(f64::from(depth_below_surface), 0.0, 64.0, 1.0, 0.0)
                } else {
                    0.0
                };
                let noise_val = f64::from(arena.sample_value(
                    ctx,
                    self.config.fluid_level_floodedness,
                    x,
                    y,
                    z,
                ))
                .clamp(-1.0, 1.0);
                let full_thresh = map(floodedness_factor, 1.0, 0.0, -0.3, 0.8);
                let part_thresh = map(floodedness_factor, 1.0, 0.0, -0.8, 0.4);
                (noise_val - part_thresh, noise_val - full_thresh)
            };

        if fully_floodedness > 0.0 {
            global_fluid.fluid_level
        } else if partially_floodedness > 0.0 {
            self.compute_randomized_fluid_surface_level(arena, ctx, x, y, z, lowest_surface_level)
        } else {
            WAY_BELOW_MIN_Y
        }
    }

    fn compute_randomized_fluid_surface_level(
        &self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        x: i32,
        y: i32,
        z: i32,
        lowest_surface_level: i32,
    ) -> i32 {
        let cell_x = x.div_euclid(16);
        let cell_y = y.div_euclid(40);
        let cell_z = z.div_euclid(16);
        let middle_y = cell_y * 40 + 20;
        let spread = f64::from(
            arena.sample_value(ctx, self.config.fluid_level_spread, cell_x, cell_y, cell_z) * 10.0,
        );
        let spread_quantized = quantize(spread, 3);
        lowest_surface_level.min(middle_y + spread_quantized)
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_fluid_type(
        &self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        x: i32,
        y: i32,
        z: i32,
        global_fluid: FluidStatus,
        fluid_surface_level: i32,
    ) -> VanillaBlockState {
        let mut fluid_type = global_fluid.fluid_type;
        if fluid_surface_level <= -10
            && fluid_surface_level != WAY_BELOW_MIN_Y
            && global_fluid.fluid_type != BLOCK_LAVA
        {
            let cell_x = x.div_euclid(64);
            let cell_y = y.div_euclid(40);
            let cell_z = z.div_euclid(64);
            let lava_val = arena.sample_value(ctx, self.config.lava, cell_x, cell_y, cell_z);
            if lava_val.abs() > 0.3 {
                fluid_type = BLOCK_LAVA;
            }
        }
        fluid_type
    }
}

#[inline]
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

#[inline]
fn inverse_lerp(v: f64, min: f64, max: f64) -> f64 {
    (v - min) / (max - min)
}

#[inline]
fn map(v: f64, from_min: f64, from_max: f64, to_min: f64, to_max: f64) -> f64 {
    lerp(inverse_lerp(v, from_min, from_max), to_min, to_max)
}

#[inline]
fn clamped_map(v: f64, from_min: f64, from_max: f64, to_min: f64, to_max: f64) -> f64 {
    let t = inverse_lerp(v, from_min, from_max).clamp(0.0, 1.0);
    lerp(t, to_min, to_max)
}

#[inline]
fn quantize(value: f64, resolution: i32) -> i32 {
    (value / f64::from(resolution)).floor() as i32 * resolution
}

// ---------------------------------------------------------------------------
// NoiseChunk & Cell Trilinear Interpolation (`NoiseChunk.java` & `NoiseBasedChunkGenerator.doFill`)
// ---------------------------------------------------------------------------

pub struct NoiseChunk {
    volume: DensityVolume,
    aquifer: Aquifer,
    default_block: VanillaBlockState,
    density_buffer: Vec<f32>,
}

impl NoiseChunk {
    #[inline]
    pub const fn volume(&self) -> DensityVolume {
        self.volume
    }

    #[inline]
    pub fn aquifer(&self) -> &Aquifer {
        &self.aquifer
    }

    #[inline]
    pub fn aquifer_mut(&mut self) -> &mut Aquifer {
        &mut self.aquifer
    }

    #[inline]
    pub fn density_buffer(&self) -> &[f32] {
        &self.density_buffer
    }

    /// Computes `final_density` across the chunk volume (applying cell trilinear
    /// interpolation inside `Interpolated` ops — 4x8 Overworld/Nether, 8x4 End).
    pub fn fill_slice(
        &mut self,
        router: &VanillaNoiseRouter,
        ctx: &mut SamplerContext<'_>,
    ) -> Result<&[f32], DensityError> {
        router.sample_final_density_volume(ctx, self.volume, &mut self.density_buffer)?;
        Ok(&self.density_buffer)
    }

    /// Computes both `final_density` and `Aquifer` block state for a single block inside `volume`.
    /// Must call `fill_slice` first (or falls back to direct `sample_final_density`).
    pub fn compute_block(
        &mut self,
        router: &VanillaNoiseRouter,
        ctx: &mut SamplerContext<'_>,
        block_x: i32,
        block_y: i32,
        block_z: i32,
    ) -> VanillaBlockState {
        let density = if let Some(idx) = self.volume.index_of_block(block_x, block_y, block_z) {
            self.density_buffer[idx]
        } else {
            router.sample_final_density(ctx, block_x, block_y, block_z)
        };
        self.aquifer
            .compute_substance(
                &router.arena,
                ctx,
                block_x,
                block_y,
                block_z,
                f64::from(density),
            )
            .unwrap_or(self.default_block)
    }

    /// Only the generator may skip air above the last possible solid.
    /// Public compute and fill_slice always expose the entire density field.
    pub(crate) fn compute_terrain(
        &mut self,
        router: &VanillaNoiseRouter,
        ctx: &mut SamplerContext<'_>,
        out_blocks: &mut [VanillaBlockState],
    ) -> Result<Vec<[i32; 3]>, DensityError> {
        let Aquifer::NoiseBased(aq) = &mut self.aquifer else {
            return self.compute(router, ctx, out_blocks);
        };
        if router.settings.preset != NoiseSettingsPreset::Overworld
            || out_blocks.len() != self.volume.size()
        {
            return self.compute(router, ctx, out_blocks);
        }
        let air_from = aq
            .skip_sampling_above_y
            .saturating_add(1)
            .max(aq.global_fluid_picker.sea_status.fluid_level);
        let Some(height) = router.arena.terrain_density(
            ctx,
            router.final_density,
            self.volume,
            &router.edges,
            air_from,
            &mut self.density_buffer,
        ) else {
            return self.compute(router, ctx, out_blocks);
        };
        // In the fixed Overworld graph the structure field modifies only
        // final density. The aquifer surface field is independent of it.
        // Blending still takes the uncached general path above.
        aq.shared_surfaces = Some(Arc::clone(&router.surfaces));
        #[cfg(test)]
        let time_aquifer = std::time::Instant::now();
        let mut cells = std::mem::take(&mut aq.terrain_cells);
        if cells.len() != aq.aquifer_cache.len() {
            cells = vec![None; aq.aquifer_cache.len()].into_boxed_slice();
        }
        let mut updates = Vec::new();
        for (column, (dest, densities)) in out_blocks
            .as_chunks_mut::<384>()
            .0
            .iter_mut()
            .zip(self.density_buffer.as_chunks::<384>().0)
            .enumerate()
        {
            let x = self.volume.block_x(column % 16);
            let z = self.volume.block_z(column / 16);
            dest[height..].fill(BLOCK_AIR);
            let mut band = AquiferBand::new();
            let cx = NoiseBasedAquifer::grid_x(x + NoiseBasedAquifer::SAMPLE_OFFSET_X);
            let cz = NoiseBasedAquifer::grid_z(z + NoiseBasedAquifer::SAMPLE_OFFSET_Z);
            let picker = aq.global_fluid_picker;
            let mut bottom = i32::MAX;
            let mut cell = AquiferCell {
                uniform: None,
                air_from: i32::MAX,
            };
            for i in (0..height).rev() {
                let density = f64::from(densities[i]);
                if density > 0.0 {
                    dest[i] = self.default_block;
                    continue;
                }
                let y = self.volume.block_y(i);
                if y > aq.skip_sampling_above_y || y < picker.lava_threshold_y {
                    dest[i] = picker.compute_fluid(x, y, z).at(y);
                    continue;
                }
                if y < bottom {
                    let cy = NoiseBasedAquifer::grid_y(y + NoiseBasedAquifer::SAMPLE_OFFSET_Y);
                    bottom = cy * 12 - NoiseBasedAquifer::SAMPLE_OFFSET_Y;
                    let slot = aq.grid_index(cx, cy, cz);
                    cell = *cells[slot].get_or_insert_with(|| {
                        AquiferCell::resolve(aq, &router.arena, ctx, [cx, cy, cz])
                    });
                }
                if y >= cell.air_from {
                    dest[i] = BLOCK_AIR;
                    continue;
                }
                // At the lava boundary adjacent water may need an update.
                if y > picker.lava_threshold_y
                    && let Some(fluid) = cell.uniform
                {
                    dest[i] = fluid.at(y);
                    continue;
                }
                let state = aq
                    .substance(&router.arena, ctx, [x, y, z], density, Some(&mut band))
                    .unwrap_or(self.default_block);
                dest[i] = state;
                if aq.should_schedule_fluid_update() && blocks::has_fluid_flag(state) {
                    updates.push([x, y, z]);
                }
            }
        }
        aq.terrain_cells = cells;
        #[cfg(test)]
        crate::vanilla_generator::record(20, time_aquifer);
        Ok(updates)
    }

    /// Fills `out_blocks` in Y-fast `DensityVolume` order (`iy + (ix + iz * size_x) * size_y`)
    /// iterating top-to-bottom per column matching `NoiseBasedChunkGenerator.doFill`, and
    /// returns coordinates requiring scheduled fluid ticks.
    pub fn compute(
        &mut self,
        router: &VanillaNoiseRouter,
        ctx: &mut SamplerContext<'_>,
        out_blocks: &mut [VanillaBlockState],
    ) -> Result<Vec<[i32; 3]>, DensityError> {
        if out_blocks.len() != self.volume.size() {
            return Err(DensityError::BufferSizeMismatch);
        }
        router.sample_final_density_volume(ctx, self.volume, &mut self.density_buffer)?;
        let mut fluid_updates = Vec::new();
        for iz in 0..self.volume.size_z {
            let bz = self.volume.block_z(iz);
            for ix in 0..self.volume.size_x {
                let bx = self.volume.block_x(ix);
                for iy in (0..self.volume.size_y).rev() {
                    let by = self.volume.block_y(iy);
                    let idx = self.volume.index_unchecked(ix, iy, iz);
                    let density = f64::from(self.density_buffer[idx]);
                    let state = self
                        .aquifer
                        .compute_substance(&router.arena, ctx, bx, by, bz, density)
                        .unwrap_or(self.default_block);
                    out_blocks[idx] = state;
                    if self.aquifer.should_schedule_fluid_update()
                        && (blocks::state_flags(state) & blocks::FLAG_FLUID) != 0
                    {
                        fluid_updates.push([bx, by, bz]);
                    }
                }
            }
        }
        Ok(fluid_updates)
    }

    pub fn preliminary_surface_level(
        &self,
        router: &VanillaNoiseRouter,
        ctx: &mut SamplerContext<'_>,
        block_x: i32,
        block_z: i32,
    ) -> i32 {
        let qx = quart_to_block(quart_from_block(block_x));
        let qz = quart_to_block(quart_from_block(block_z));
        router
            .arena
            .sample_value(ctx, router.chunk_surface_level, qx, 0, qz)
            .floor() as i32
    }
}

/// Trilinearly interpolates a cell of dimensions `(cell_w, cell_h, cell_w)` from its 8 corners.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn trilinear_interpolate_cell(
    c000: f64,
    c100: f64,
    c010: f64,
    c110: f64,
    c001: f64,
    c101: f64,
    c011: f64,
    c111: f64,
    tx: f64,
    ty: f64,
    tz: f64,
) -> f64 {
    let x00 = lerp(tx, c000, c100);
    let x10 = lerp(tx, c010, c110);
    let x01 = lerp(tx, c001, c101);
    let x11 = lerp(tx, c011, c111);
    let y0 = lerp(ty, x00, x10);
    let y1 = lerp(ty, x01, x11);
    lerp(tz, y0, y1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_state_constants_match_ironleaf_model_registry() -> Result<(), DensityError> {
        assert_eq!(
            blocks::default_state_by_name("minecraft:air"),
            Some(BLOCK_AIR)
        );
        assert_eq!(
            blocks::default_state_by_name("minecraft:stone"),
            Some(BLOCK_STONE)
        );
        assert_eq!(
            blocks::default_state_by_name("minecraft:water"),
            Some(BLOCK_WATER)
        );
        assert_eq!(
            blocks::default_state_by_name("minecraft:lava"),
            Some(BLOCK_LAVA)
        );
        assert_eq!(
            blocks::default_state_by_name("minecraft:netherrack"),
            Some(BLOCK_NETHERRACK)
        );
        assert_eq!(
            blocks::default_state_by_name("minecraft:end_stone"),
            Some(BLOCK_END_STONE)
        );
        Ok(())
    }

    #[test]
    fn fluid_picker_matches_overworld_nether_end_rules() {
        let ow = VanillaFluidPicker::new(63, BLOCK_WATER);
        assert_eq!(ow.compute_fluid(0, 62, 0).at(62), BLOCK_WATER);
        assert_eq!(ow.compute_fluid(0, 63, 0).at(63), BLOCK_AIR);
        assert_eq!(ow.compute_fluid(0, -54, 0).at(-54), BLOCK_WATER);
        assert_eq!(ow.compute_fluid(0, -55, 0).at(-55), BLOCK_LAVA);

        let nether = VanillaFluidPicker::new(32, BLOCK_LAVA);
        assert_eq!(nether.compute_fluid(0, 31, 0).at(31), BLOCK_LAVA);
        assert_eq!(nether.compute_fluid(0, 32, 0).at(32), BLOCK_AIR);
        assert_eq!(nether.compute_fluid(0, 0, 0).at(0), BLOCK_LAVA);

        let end = VanillaFluidPicker::new(0, BLOCK_AIR);
        assert_eq!(end.compute_fluid(0, 0, 0).at(0), BLOCK_AIR);
        assert_eq!(end.compute_fluid(0, 64, 0).at(64), BLOCK_AIR);
    }

    #[test]
    fn partial_ore_cells_match_general_interpolation() -> Result<(), DensityError> {
        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, -42)?;
        let mut arena = router.arena().clone();
        let mut random = router.random_state().clone();
        let toggle = arena.compile_named(DensityGraphId::OverworldOreVeinToggle, &mut random)?;
        for height in 1..=24 {
            let grid = DensityVolume::block_grid(16, height, 16, -16, -64, 32);
            let wider = DensityVolume { size_x: 17, ..grid };
            let mut fast = vec![0.0; grid.size()];
            let mut reference = vec![0.0; wider.size()];
            arena.sample_volume_into(&mut SamplerContext::cached(), toggle, grid, &mut fast)?;
            arena.sample_volume_into(
                &mut SamplerContext::uncached(),
                toggle,
                wider,
                &mut reference,
            )?;
            for (i, v) in fast.iter().enumerate() {
                let idx = i + i / (16 * height) * height;
                assert_eq!(v.to_bits(), reference[idx].to_bits());
            }
        }
        Ok(())
    }

    #[test]
    fn fluid_site_rejects_stale_surface_and_coordinate_hits() -> Result<(), DensityError> {
        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 24)?;
        let cache = AquiferSurfaces::default();
        let mut inputs = FluidInputs {
            site: [-7, 24, 59],
            global: router.global_fluid_picker().sea_status,
            lowest: 41,
            center_wet: false,
            fields: router.settings.aquifers.ok_or(DensityError::InvalidRoot)?,
        };
        let water = inputs.global;
        let dry = FluidStatus {
            fluid_level: WAY_BELOW_MIN_Y,
            fluid_type: BLOCK_AIR,
        };
        assert_eq!(cache.fluid(inputs, || water), water);
        assert_eq!(cache.fluid(inputs, || dry), water);
        inputs.lowest += 1;
        assert_eq!(cache.fluid(inputs, || dry), dry);
        inputs.center_wet = true;
        assert_eq!(cache.fluid(inputs, || water), water);
        inputs.site[0] += 512;
        assert_eq!(cache.fluid(inputs, || dry), dry);
        inputs.site[1] -= 192;
        assert_eq!(cache.fluid(inputs, || water), water);
        Ok(())
    }

    #[test]
    fn carved_cells_match_general_substance_and_update_flags() -> Result<(), DensityError> {
        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, -4875)?;
        let mut ctx = SamplerContext::cached();
        let mut other = SamplerContext::cached();
        let mut hits = 0;
        for (cx, cz) in [(0, -1), (-1, 0), (15, -16), (-14, 3)] {
            let mut chunk = router.create_terrain_chunk(&mut ctx, cx, cz)?;
            let mut raw = vec![BLOCK_AIR; chunk.volume.size()];
            chunk.compute_terrain(&router, &mut ctx, &mut raw)?;
            let aq = chunk.aquifer_mut();
            if let Aquifer::NoiseBased(a) = &*aq {
                hits += a
                    .terrain_cells
                    .iter()
                    .flatten()
                    .filter(|c| c.uniform.is_some())
                    .count();
            }
            let mut reference = aq.clone();
            for x in cx * 16..cx * 16 + 16 {
                for z in cz * 16..cz * 16 + 16 {
                    let mut band = AquiferBand::new();
                    for y in (-64..=160).rev() {
                        let actual = aq.carve(&router.arena, &mut ctx, [x, y, z], &mut band);
                        let expected =
                            reference.compute_substance(&router.arena, &mut other, x, y, z, 0.0);
                        assert_eq!(actual, expected, "at {x},{y},{z}");
                        assert_eq!(
                            aq.should_schedule_fluid_update(),
                            reference.should_schedule_fluid_update()
                        );
                    }
                }
            }
        }
        assert!(hits > 0);
        Ok(())
    }

    #[test]
    fn aquifer_bands_match_scalar_nearest_sites() -> Result<(), DensityError> {
        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 891)?;
        let mut context = SamplerContext::cached();
        for (cx, cz) in [(-2, -1), (0, 0), (151, -84)] {
            let mut chunk = router.create_chunk_noise_chunk(&mut context, cx, cz)?;
            let Aquifer::NoiseBased(aq) = chunk.aquifer_mut() else {
                return Err(DensityError::InvalidRoot);
            };
            for x in cx * 16..cx * 16 + 16 {
                for z in cz * 16..cz * 16 + 16 {
                    let mut band = AquiferBand::new();
                    for y in (-64..=319).rev() {
                        assert_eq!(band.nearest(aq, x, y, z), aq.nearest(x, y, z));
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn structured_terrain_matches_general_above_sky_cutoff() -> Result<(), DensityError> {
        struct Towers(i32, i32);
        impl crate::vanilla_density::DensityFieldHook for Towers {
            fn beardifier_bounds(&self) -> (i32, i32) {
                (self.0, self.1)
            }
            fn beardifier(&self, x: i32, y: i32, z: i32) -> f32 {
                if (self.0..=self.1).contains(&y) && (x + z) % 3 == 0 {
                    if y < 70 { -1.25 } else { 1.25 }
                } else {
                    0.0
                }
            }
        }

        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, -234)?;
        for hook in [
            Towers(220, 234),
            Towers(5, 96),
            Towers(i32::MIN, i32::MAX),
            Towers(400, 410),
            Towers(-70, -64),
        ] {
            let mut ctx = SamplerContext::with_hook(true, &hook);
            let mut reference = SamplerContext::with_hook(true, &hook);
            let mut fast = router.create_chunk_noise_chunk(&mut ctx, -17, 20)?;
            let mut full = router.create_chunk_noise_chunk(&mut reference, -17, 20)?;
            let mut a = vec![BLOCK_AIR; fast.volume.size()];
            let mut b = a.clone();
            let ticks = fast.compute_terrain(&router, &mut ctx, &mut a)?;
            let expected = full.compute(&router, &mut reference, &mut b)?;
            assert_eq!(ticks, expected);
            assert!(a == b);
            if hook.0 == 220 {
                assert!(
                    a.as_chunks::<384>()
                        .0
                        .iter()
                        .any(|col| col[284] == BLOCK_STONE)
                );
            }
        }
        Ok(())
    }

    #[test]
    fn tiled_aquifer_matches_volume_and_scalar_edges() -> Result<(), DensityError> {
        for seed in [-13902, 0, 32] {
            let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, seed)?;
            for x in [-35, -4, -3, -2, 29, -3, 409, 410] {
                let z = x / 2 - 11;
                let mut a = SamplerContext::cached();
                let mut b = SamplerContext::cached();
                let mut actual = router.create_terrain_chunk(&mut a, x, z)?;
                let mut full = router.create_chunk_noise_chunk(&mut b, x, z)?;
                let (Aquifer::NoiseBased(aq), Aquifer::NoiseBased(expected)) =
                    (actual.aquifer_mut(), full.aquifer_mut())
                else {
                    return Err(DensityError::InvalidRoot);
                };
                assert!(matches!(
                    aq.surface_level_cache,
                    SurfaceLevels::Window { .. }
                ));
                assert_eq!(aq.skip_sampling_above_y, expected.skip_sampling_above_y);
                for dz in -9..=11 {
                    for dx in -17..=11 {
                        let (bx, bz) = (16 * x + 4 * dx, 16 * z + 4 * dz);
                        assert_eq!(
                            aq.surface_level(router.arena(), &mut a, bx, bz),
                            expected.surface_level(router.arena(), &mut b, bx, bz),
                            "seed={seed} x={bx} z={bz}"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn terrain_edges_and_sky_match_full_volume() -> Result<(), DensityError> {
        for seed in [0, -789] {
            let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, seed)?;
            // Surround a chunk, wrap the cache slots, then revisit it.
            for (x, z) in [
                (-2, -1),
                (0, -1),
                (-1, 0),
                (-1, -2),
                (-1, -1),
                (31, 31),
                (-1, -1),
            ] {
                let mut ctx = SamplerContext::cached();
                let mut actual = router.create_terrain_chunk(&mut ctx, x, z)?;
                let mut full =
                    router.create_chunk_noise_chunk(&mut SamplerContext::cached(), x, z)?;
                let mut a = vec![BLOCK_STONE; actual.volume.size()];
                let mut b = a.clone();
                let ticks = actual.compute_terrain(&router, &mut ctx, &mut a)?;
                let expected = full.compute(&router, &mut SamplerContext::cached(), &mut b)?;
                assert_eq!(ticks, expected);
                assert!(a == b, "seed={seed} chunk={x},{z}");
                // The extra X column forces general interpolation.
                // Disable cached branch trimming for the reference.
                let wider = DensityVolume {
                    size_x: 17,
                    ..actual.volume
                };
                let mut reference = vec![0.0; wider.size()];
                router.sample_final_density_volume(
                    &mut SamplerContext::uncached(),
                    wider,
                    &mut reference,
                )?;
                let height = router
                    .arena
                    .terrain_density(
                        &mut SamplerContext::cached(),
                        router.final_density,
                        actual.volume,
                        &router.edges,
                        120,
                        &mut actual.density_buffer,
                    )
                    .ok_or(DensityError::BufferSizeMismatch)?;
                for col in 0..256 {
                    let start = wider.index_unchecked(col % 16, 0, col / 16);
                    let original = &reference[start..start + 384];
                    let fast = &actual.density_buffer[col * 384..][..height];
                    assert_eq!(&original[..height], fast);
                    assert!(original[height..].iter().all(|&v| v <= 0.0));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn routers_and_noise_chunks_generate_deterministic_blocks_for_all_dimensions()
    -> Result<(), DensityError> {
        let presets = [
            NoiseSettingsPreset::Overworld,
            NoiseSettingsPreset::LargeBiomes,
            NoiseSettingsPreset::Amplified,
            NoiseSettingsPreset::Nether,
            NoiseSettingsPreset::End,
            NoiseSettingsPreset::Caves,
            NoiseSettingsPreset::FloatingIslands,
        ];

        for preset in presets {
            let router = VanillaNoiseRouter::from_preset(preset, 12345)?;
            let ns = router.settings.noise;
            assert_eq!(
                ns.cell_width(),
                if preset == NoiseSettingsPreset::End {
                    8
                } else {
                    4
                }
            );
            assert_eq!(
                ns.cell_height(),
                if preset == NoiseSettingsPreset::End {
                    4
                } else {
                    8
                }
            );

            let mut ctx = SamplerContext::cached();
            let climate = router.sample_climate_at_quart(&mut ctx, 0, 16, 0);
            for v in climate {
                assert!(v.is_finite());
            }

            // Sample a single 4xheightx4 column chunk slice for fast verification.
            let vol = DensityVolume::block_grid(4, ns.height as usize, 4, 0, ns.min_y, 0);
            let mut chunk_a = router.create_noise_chunk(&mut ctx, vol)?;
            let mut blocks_a = vec![BLOCK_AIR; vol.size()];
            let updates_a = chunk_a.compute(&router, &mut ctx, &mut blocks_a)?;

            let mut ctx2 = SamplerContext::cached();
            let mut chunk_b = router.create_noise_chunk(&mut ctx2, vol)?;
            let mut blocks_b = vec![BLOCK_AIR; vol.size()];
            let updates_b = chunk_b.compute(&router, &mut ctx2, &mut blocks_b)?;

            assert_eq!(
                blocks_a, blocks_b,
                "non-deterministic blocks for {preset:?}"
            );
            assert_eq!(
                updates_a, updates_b,
                "non-deterministic fluid updates for {preset:?}"
            );

            // Every returned state must be one of the dimension's valid base blocks/fluids/air.
            for &st in &blocks_a {
                assert!(
                    st == BLOCK_AIR
                        || st == router.settings.default_block
                        || st == router.settings.default_fluid
                        || st == BLOCK_LAVA,
                    "unexpected block state {:?} for {:?}",
                    st,
                    preset
                );
            }
        }

        // Also check End outer islands non-trivial density & Overworld chunk surface level.
        let ow = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 999)?;
        let mut ctx = SamplerContext::cached();
        let surf = ow.sample_value(&mut ctx, ow.chunk_surface_level, 0, 0, 0);
        assert!(surf.is_finite() && surf > -64.0 && surf < 320.0);

        let end = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::End, 999)?;
        let center_erosion = end.sample_value(&mut ctx, end.erosion, 0, 64, 0);
        assert!(center_erosion.is_finite() && center_erosion > 0.0);

        Ok(())
    }

    #[test]
    fn aquifer_handles_deep_lava_and_sea_level_water_deterministically() -> Result<(), DensityError>
    {
        let ow = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, -42)?;
        let mut ctx = SamplerContext::cached();
        let vol = DensityVolume::block_grid(16, 16, 16, 0, -64, 0);
        let mut nc = ow.create_noise_chunk(&mut ctx, vol)?;
        let mut out = vec![BLOCK_AIR; vol.size()];
        let _updates = nc.compute(&ow, &mut ctx, &mut out)?;

        // Deep underground (y < -54) negative-density sample should become lava via global fluid picker.
        let deep_sub = nc
            .aquifer_mut()
            .compute_substance(ow.arena(), &mut ctx, 0, -60, 0, -1.0);
        assert_eq!(deep_sub, Some(BLOCK_LAVA));
        assert!(!nc.aquifer().should_schedule_fluid_update());

        // Positive density always returns None (solid default block).
        let solid = nc
            .aquifer_mut()
            .compute_substance(ow.arena(), &mut ctx, 0, -60, 0, 0.5);
        assert_eq!(solid, None);
        assert!(!nc.aquifer().should_schedule_fluid_update());

        Ok(())
    }
}
