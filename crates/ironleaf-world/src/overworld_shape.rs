//! Original normal unblended Factor and Jaggedness scalar composition.
//! A separate seven-definition owner keeps the accepted six-key owners intact.
use crate::{
    density_program::{BoundDensityProgram, DensityError, DensityNode, DensityProgram},
    overworld_climate::{ClimateBuildError, ClimateNoisePlan, selected_parity_noise},
    overworld_router::{NormalRouterNoise, normal_router_nodes, normal_router_noise},
    world_random_state::{DimensionScope, ResourceKey, WorkCredits, WorldRandomState},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalShapeField {
    UnblendedFactor,
    UnblendedUnscaledJaggedness,
    UnblendedJaggedness,
}
impl NormalShapeField {
    fn index(self) -> usize {
        match self {
            Self::UnblendedFactor => 0,
            Self::UnblendedUnscaledJaggedness => 1,
            Self::UnblendedJaggedness => 2,
        }
    }
    pub const fn name(self) -> &'static str {
        match self {
            Self::UnblendedFactor => "ironleaf:overworld/unblended_factor",
            Self::UnblendedUnscaledJaggedness => "ironleaf:overworld/unblended_unscaled_jaggedness",
            Self::UnblendedJaggedness => "ironleaf:overworld/unblended_jaggedness",
        }
    }
}

/// Selected JAGGED createParity plan: all sixteen octaves retained, span15.
/// Reuse modern normalization with its parity base-amplitude correction.
pub fn normal_jagged_noise() -> Result<ClimateNoisePlan, ClimateBuildError> {
    selected_parity_noise("minecraft:jagged", -16, &[1.0; 16], 32768.0 / 65535.0, 15)
}

pub fn normal_shape_program(field: NormalShapeField) -> Result<DensityProgram, ClimateBuildError> {
    let [a, b, c, d, e, f, g, h] = normal_router_nodes()?;
    let shape = match field {
        NormalShapeField::UnblendedFactor => DensityNode::NormalTerrainFactor {
            continents: 4,
            erosion: 5,
            raw_ridges: 6,
            ridges_folded: 7,
        },
        _ => DensityNode::NormalUnscaledJaggedness {
            continents: 4,
            erosion: 5,
            raw_ridges: 6,
            ridges_folded: 7,
        },
    };
    // Non-Jaggedness programs do not declare or bind the seventh noise key.
    if field != NormalShapeField::UnblendedJaggedness {
        return DensityProgram::new(&[a, b, c, d, e, f, g, h, shape], 8)
            .map_err(ClimateBuildError::Program);
    }
    DensityProgram::new(
        &[
            a,
            b,
            c,
            d,
            e,
            f,
            g,
            h,
            shape,
            DensityNode::Noise {
                key: ResourceKey::new("minecraft:jagged").map_err(ClimateBuildError::Key)?,
                xz_scale: 1500.0,
                y_scale: 0.0,
            },
            DensityNode::HalfNegative { input: 9 },
            DensityNode::Multiply { left: 8, right: 10 },
        ],
        11,
    )
    .map_err(ClimateBuildError::Program)
}

#[derive(Debug)]
pub struct NormalOverworldShape {
    state: WorldRandomState,
    programs: [DensityProgram; 3],
}
impl NormalOverworldShape {
    pub fn new(seed: i64) -> Result<Self, ClimateBuildError> {
        let programs = [
            normal_shape_program(NormalShapeField::UnblendedFactor)?,
            normal_shape_program(NormalShapeField::UnblendedUnscaledJaggedness)?,
            normal_shape_program(NormalShapeField::UnblendedJaggedness)?,
        ];
        let mut definitions = Vec::new();
        definitions
            .try_reserve_exact(7)
            .map_err(|_| ClimateBuildError::AllocationCapacity)?;
        for kind in [
            NormalRouterNoise::Offset,
            NormalRouterNoise::Temperature,
            NormalRouterNoise::Vegetation,
            NormalRouterNoise::Continentalness,
            NormalRouterNoise::Erosion,
            NormalRouterNoise::Ridge,
        ] {
            definitions.push(normal_router_noise(kind)?.into_definition());
        }
        definitions.push(normal_jagged_noise()?.into_definition());
        Ok(Self {
            state: WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
                .map_err(ClimateBuildError::State)?,
            programs,
        })
    }
    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }
    /// Every declared key binds in node order; previous successful key charges
    /// survive a later failure. Sampling has no construction credits or refund.
    pub fn bind(
        &mut self,
        field: NormalShapeField,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        self.programs[field.index()].bind(&mut self.state, credits)
    }
}
