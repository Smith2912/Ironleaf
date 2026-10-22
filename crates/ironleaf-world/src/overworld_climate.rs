//! Original finite normal-Overworld temperature/vegetation router construction.
//! Three selected reference definitions only; no registry import or final terrain.
//! Parity parameter preparation composes the frozen unadjusted math owners.

use crate::{
    density_program::{BoundDensityProgram, DensityError, DensityNode, DensityProgram},
    unadjusted_normalization::{UnadjustedNormalizationError, UnadjustedNormalizationPlan},
    world_random_state::{
        DimensionScope, KeyError, NoiseDefinition, ResourceKey, StateError, WorkCredits,
        WorldRandomState,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClimateChannel {
    Temperature,
    Vegetation,
}

impl ClimateChannel {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Temperature => "minecraft:overworld/temperature",
            Self::Vegetation => "minecraft:overworld/vegetation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClimateNoise {
    Offset,
    Temperature,
    Vegetation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClimateBuildError {
    Key(KeyError),
    Normalization(UnadjustedNormalizationError),
    Program(DensityError),
    State(StateError),
    InvalidDerivedParameter,
    AllocationCapacity,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClimateNoiseMetadata {
    pub key: ResourceKey,
    pub base_octave: i32,
    pub modifiers: &'static [f64],
    pub initial_adjustment: f64,
    pub baseline_modern_factor: f64,
    pub parity_factor: f64,
    pub parity_base_amplitude: f64,
    pub final_initial_amplitude: f64,
}

#[derive(Debug)]
pub struct ClimateNoisePlan {
    metadata: ClimateNoiseMetadata,
    plan: UnadjustedNormalizationPlan,
}

impl ClimateNoisePlan {
    pub fn metadata(&self) -> ClimateNoiseMetadata {
        self.metadata
    }
    pub fn plan(&self) -> &UnadjustedNormalizationPlan {
        &self.plan
    }
    pub fn into_definition(self) -> NoiseDefinition {
        NoiseDefinition::new(self.metadata.key, self.plan)
    }
}

/// Finite createParity preparation for exactly the three selected built-ins.
/// The powers used by Java are exact for these fixed counts: 8/15 or32/63.
/// Recompute the final modern plan after the base-amplitude correction; do not
/// simplify the quotient/product or substitute the old factor for the final one.
pub fn normal_overworld_noise(kind: ClimateNoise) -> Result<ClimateNoisePlan, ClimateBuildError> {
    let (name, base_octave, modifiers, adjustment, nonzero_span): (
        &str,
        i32,
        &'static [f64],
        f64,
        i32,
    ) = match kind {
        ClimateNoise::Offset => ("minecraft:offset", -3, &[1.0, 1.0, 1.0, 0.0], 8.0 / 15.0, 2),
        ClimateNoise::Temperature => (
            "minecraft:temperature",
            -10,
            &[1.5, 0.0, 1.0, 0.0, 0.0, 0.0],
            32.0 / 63.0,
            2,
        ),
        ClimateNoise::Vegetation => (
            "minecraft:vegetation",
            -8,
            &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            32.0 / 63.0,
            1,
        ),
    };
    selected_parity_noise(name, base_octave, modifiers, adjustment, nonzero_span)
}

/// Shared internal preparation for the finite selected built-in tables. This
/// introduces no public normalization mode or arbitrary registry input route.
pub(crate) fn selected_parity_noise(
    name: &str,
    base_octave: i32,
    modifiers: &'static [f64],
    adjustment: f64,
    nonzero_span: i32,
) -> Result<ClimateNoisePlan, ClimateBuildError> {
    let key = ResourceKey::new(name).map_err(ClimateBuildError::Key)?;
    let baseline = UnadjustedNormalizationPlan::from_bounded_parameters(
        adjustment,
        base_octave,
        modifiers.len(),
        modifiers,
    )
    .map_err(ClimateBuildError::Normalization)?;
    let baseline_modern_factor = baseline.normalization_factor().factor();
    let parity_deviation = 0.1_f64 * (1.0_f64 + 1.0_f64 / f64::from(nonzero_span + 1));
    let parity_factor = (1.0_f64 * 0.5_f64 * 0.3333333333333333_f64) / parity_deviation;
    let parity_base_amplitude = if baseline_modern_factor == 0.0 {
        1.0
    } else {
        parity_factor / baseline_modern_factor
    };
    let final_initial_amplitude = parity_base_amplitude * adjustment;
    if !parity_base_amplitude.is_finite()
        || !final_initial_amplitude.is_finite()
        || parity_base_amplitude <= 0.0
        || final_initial_amplitude <= 0.0
    {
        return Err(ClimateBuildError::InvalidDerivedParameter);
    }
    let plan = UnadjustedNormalizationPlan::from_bounded_parameters(
        final_initial_amplitude,
        base_octave,
        modifiers.len(),
        modifiers,
    )
    .map_err(ClimateBuildError::Normalization)?;
    Ok(ClimateNoisePlan {
        metadata: ClimateNoiseMetadata {
            key,
            base_octave,
            modifiers,
            initial_adjustment: adjustment,
            baseline_modern_factor,
            parity_factor,
            parity_base_amplitude,
            final_initial_amplitude,
        },
        plan,
    })
}

/// Four nodes express the two real named channels and their shared shifts.
/// Every declared key is bound by the existing program contract; both channels
/// therefore reuse the same three cached noise owners in declaration order.
pub fn normal_overworld_program(
    channel: ClimateChannel,
) -> Result<DensityProgram, ClimateBuildError> {
    let offset = ResourceKey::new("minecraft:offset").map_err(ClimateBuildError::Key)?;
    let temperature = ResourceKey::new("minecraft:temperature").map_err(ClimateBuildError::Key)?;
    let vegetation = ResourceKey::new("minecraft:vegetation").map_err(ClimateBuildError::Key)?;
    DensityProgram::new(
        &[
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
        ],
        match channel {
            ClimateChannel::Temperature => 2,
            ClimateChannel::Vegetation => 3,
        },
    )
    .map_err(ClimateBuildError::Program)
}

/// Opt-in normal Overworld channels. This type selects neither a biome nor a
/// terrain generator. It cannot select Nether/End, legacy or large-biome modes.
#[derive(Debug)]
pub struct NormalOverworldClimate {
    state: WorldRandomState,
    temperature: DensityProgram,
    vegetation: DensityProgram,
    metadata: [ClimateNoiseMetadata; 3],
}

impl NormalOverworldClimate {
    pub fn new(seed: i64) -> Result<Self, ClimateBuildError> {
        let offset = normal_overworld_noise(ClimateNoise::Offset)?;
        let temperature = normal_overworld_noise(ClimateNoise::Temperature)?;
        let vegetation = normal_overworld_noise(ClimateNoise::Vegetation)?;
        let metadata = [
            offset.metadata(),
            temperature.metadata(),
            vegetation.metadata(),
        ];
        let mut definitions = Vec::new();
        definitions
            .try_reserve_exact(3)
            .map_err(|_| ClimateBuildError::AllocationCapacity)?;
        definitions.push(offset.into_definition());
        definitions.push(temperature.into_definition());
        definitions.push(vegetation.into_definition());
        Ok(Self {
            state: WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
                .map_err(ClimateBuildError::State)?,
            temperature: normal_overworld_program(ClimateChannel::Temperature)?,
            vegetation: normal_overworld_program(ClimateChannel::Vegetation)?,
            metadata,
        })
    }

    pub fn metadata(&self, kind: ClimateNoise) -> ClimateNoiseMetadata {
        self.metadata[match kind {
            ClimateNoise::Offset => 0,
            ClimateNoise::Temperature => 1,
            ClimateNoise::Vegetation => 2,
        }]
    }

    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }

    /// Existing per-key transactions apply: earlier successful constructions
    /// remain cached/charged if a later binding fails. No refund or implicit fill.
    pub fn bind(
        &mut self,
        channel: ClimateChannel,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        match channel {
            ClimateChannel::Temperature => self.temperature.bind(&mut self.state, credits),
            ClimateChannel::Vegetation => self.vegetation.bind(&mut self.state, credits),
        }
    }
}
