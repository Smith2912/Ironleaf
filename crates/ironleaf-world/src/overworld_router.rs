//! Original finite normal-Overworld shifted-noise router inputs.
//! These six named scalar fields are not a full router, biome source or terrain
//! generator. Existing climate APIs and their three-definition scope are intact.

use crate::{
    density_program::{BoundDensityProgram, DensityError, DensityNode, DensityProgram},
    overworld_climate::{
        ClimateBuildError, ClimateNoise, ClimateNoiseMetadata, ClimateNoisePlan,
        normal_overworld_noise, selected_parity_noise,
    },
    world_random_state::{DimensionScope, ResourceKey, WorkCredits, WorldRandomState},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalOverworldInput {
    Temperature,
    Vegetation,
    Continents,
    Erosion,
    Ridges,
    RidgesFolded,
}

impl NormalOverworldInput {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Temperature => "minecraft:overworld/temperature",
            Self::Vegetation => "minecraft:overworld/vegetation",
            Self::Continents => "minecraft:overworld/continents",
            Self::Erosion => "minecraft:overworld/erosion",
            Self::Ridges => "minecraft:overworld/ridges",
            Self::RidgesFolded => "minecraft:overworld/ridges_folded",
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Temperature => 0,
            Self::Vegetation => 1,
            Self::Continents => 2,
            Self::Erosion => 3,
            Self::Ridges => 4,
            Self::RidgesFolded => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalRouterNoise {
    Offset,
    Temperature,
    Vegetation,
    Continentalness,
    Erosion,
    Ridge,
}

impl NormalRouterNoise {
    fn index(self) -> usize {
        match self {
            Self::Offset => 0,
            Self::Temperature => 1,
            Self::Vegetation => 2,
            Self::Continentalness => 3,
            Self::Erosion => 4,
            Self::Ridge => 5,
        }
    }
}

/// The three accepted climate rows are delegated unchanged; the three new rows
/// reuse the same internal parity preparation and frozen numerical owners.
pub fn normal_router_noise(kind: NormalRouterNoise) -> Result<ClimateNoisePlan, ClimateBuildError> {
    match kind {
        NormalRouterNoise::Offset => normal_overworld_noise(ClimateNoise::Offset),
        NormalRouterNoise::Temperature => normal_overworld_noise(ClimateNoise::Temperature),
        NormalRouterNoise::Vegetation => normal_overworld_noise(ClimateNoise::Vegetation),
        NormalRouterNoise::Continentalness => selected_parity_noise(
            "minecraft:continentalness",
            -9,
            &[1.0, 1.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0],
            256.0 / 511.0,
            8,
        ),
        NormalRouterNoise::Erosion => selected_parity_noise(
            "minecraft:erosion",
            -9,
            &[1.0, 1.0, 0.0, 1.0, 1.0],
            16.0 / 31.0,
            4,
        ),
        NormalRouterNoise::Ridge => selected_parity_noise(
            "minecraft:ridge",
            -7,
            &[1.0, 2.0, 1.0, 0.0, 0.0, 0.0],
            32.0 / 63.0,
            2,
        ),
    }
}

/// Exactly eight nodes, using shared offset children and the source's literal
/// scale0.25/0Y. Each bound program admits all six declared keys in node order.
/// Memoization and work counters retain the existing scalar-component policy.
pub fn normal_router_program(
    field: NormalOverworldInput,
) -> Result<DensityProgram, ClimateBuildError> {
    DensityProgram::new(&normal_router_nodes()?, field.index() + 2)
        .map_err(ClimateBuildError::Program)
}

/// Same accepted eight-node table; internal reuse introduces no new noise row,
/// parameter or root selection for the existing six public router fields.
pub(crate) fn normal_router_nodes() -> Result<[DensityNode; 8], ClimateBuildError> {
    let key = |name| ResourceKey::new(name).map_err(ClimateBuildError::Key);
    let offset = key("minecraft:offset")?;
    let temperature = key("minecraft:temperature")?;
    let vegetation = key("minecraft:vegetation")?;
    let continents = key("minecraft:continentalness")?;
    let erosion = key("minecraft:erosion")?;
    let ridge = key("minecraft:ridge")?;
    Ok([
            DensityNode::ShiftA { key: offset },
            DensityNode::ShiftB { key: offset },
            DensityNode::ShiftedXzNoise {
                key: temperature,
                xz_scale: 0.25,
                y_scale: 0.0,
                shift_x: 0,
                shift_z: 1,
            },
            DensityNode::ShiftedXzNoise {
                key: vegetation,
                xz_scale: 0.25,
                y_scale: 0.0,
                shift_x: 0,
                shift_z: 1,
            },
            DensityNode::ShiftedXzNoise {
                key: continents,
                xz_scale: 0.25,
                y_scale: 0.0,
                shift_x: 0,
                shift_z: 1,
            },
            DensityNode::ShiftedXzNoise {
                key: erosion,
                xz_scale: 0.25,
                y_scale: 0.0,
                shift_x: 0,
                shift_z: 1,
            },
            DensityNode::ShiftedXzNoise {
                key: ridge,
                xz_scale: 0.25,
                y_scale: 0.0,
                shift_x: 0,
                shift_z: 1,
            },
            DensityNode::RidgesFolded { input: 6 },
        ])
}

/// Explicit partial normal-Overworld inputs, with no dimension/mode switch,
/// imported registry, final-density selection or default server activation.
#[derive(Debug)]
pub struct NormalOverworldRouterInputs {
    state: WorldRandomState,
    programs: [DensityProgram; 6],
    metadata: [ClimateNoiseMetadata; 6],
}

impl NormalOverworldRouterInputs {
    pub fn new(seed: i64) -> Result<Self, ClimateBuildError> {
        let plans = [
            normal_router_noise(NormalRouterNoise::Offset)?,
            normal_router_noise(NormalRouterNoise::Temperature)?,
            normal_router_noise(NormalRouterNoise::Vegetation)?,
            normal_router_noise(NormalRouterNoise::Continentalness)?,
            normal_router_noise(NormalRouterNoise::Erosion)?,
            normal_router_noise(NormalRouterNoise::Ridge)?,
        ];
        let metadata = plans.each_ref().map(ClimateNoisePlan::metadata);
        let mut definitions = Vec::new();
        definitions
            .try_reserve_exact(6)
            .map_err(|_| ClimateBuildError::AllocationCapacity)?;
        for plan in plans {
            definitions.push(plan.into_definition());
        }
        Ok(Self {
            state: WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
                .map_err(ClimateBuildError::State)?,
            programs: [
                normal_router_program(NormalOverworldInput::Temperature)?,
                normal_router_program(NormalOverworldInput::Vegetation)?,
                normal_router_program(NormalOverworldInput::Continents)?,
                normal_router_program(NormalOverworldInput::Erosion)?,
                normal_router_program(NormalOverworldInput::Ridges)?,
                normal_router_program(NormalOverworldInput::RidgesFolded)?,
            ],
            metadata,
        })
    }
    pub fn metadata(&self, kind: NormalRouterNoise) -> ClimateNoiseMetadata {
        self.metadata[kind.index()]
    }
    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }

    /// Existing independent per-key transactions apply; earlier successful
    /// cache entries remain charged on a later binding failure, without refund.
    pub fn bind(
        &mut self,
        field: NormalOverworldInput,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        self.programs[field.index()].bind(&mut self.state, credits)
    }
}
