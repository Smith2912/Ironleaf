//! Normal cave choice and slides, before blendDensity/*0.64/interpolation.
use crate::{
    blended_noise::{Base3dCredits, NormalOverworldBase3d},
    density_program::{BoundDensityProgram, DensityError, DensityNode as N, DensityProgram},
    overworld_underground::{
        FixedCavesComponents, PreparedSlidCaves, UndergroundBuildError, prepare_slid_caves_owner,
    },
    world_random_state::{WorkCredits, WorldRandomState},
};
/// Evaluator nodes only; separate from binds, cache lookups and noise internals.
pub const MAX_SLID_CAVES_NODE_VISITS: usize = 103;
pub(crate) fn slid_caves_nodes() -> [N; 5] {
    [
        N::YGradient {
            from_y: -64,
            to_y: -40,
            from_value: 0.0,
            to_value: 1.0,
        },
        N::YGradient {
            from_y: 240,
            to_y: 256,
            from_value: 1.0,
            to_value: 0.0,
        },
        N::NormalOverworldCaves,
        N::ConstFirstLerp {
            alpha: 1,
            first: -0.078125,
            second: 2,
        },
        N::ConstFirstLerp {
            alpha: 0,
            first: 0.1171875,
            second: 3,
        },
    ]
}
#[derive(Debug)]
pub struct NormalOverworldSlidCaves {
    entry: DensityProgram,
    components: FixedCavesComponents,
    state: WorldRandomState,
    base: NormalOverworldBase3d,
}
impl NormalOverworldSlidCaves {
    pub const fn name() -> &'static str {
        "ironleaf:overworld/caves/slid_pre_interpolation"
    }
    pub fn new(seed: i64, credits: &mut Base3dCredits) -> Result<Self, UndergroundBuildError> {
        let PreparedSlidCaves {
            entry,
            components,
            state,
        } = prepare_slid_caves_owner(seed)?;
        let base =
            NormalOverworldBase3d::new(seed, credits).map_err(UndergroundBuildError::Base3d)?;
        Ok(Self {
            entry,
            components,
            state,
            base,
        })
    }
    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }
    pub fn bind(
        &mut self,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        self.entry
            .bind_fixed_caves(&mut self.state, &self.base, &self.components, credits)
    }
}

impl NormalOverworldSlidCaves {
    /// Native spline-coordinate input only; no scalar sampling or terrain phase.
    pub fn bind_corner_coordinates(
        &mut self,
        position: ironleaf_model::ChunkPos,
        credits: &mut WorkCredits,
        limits: crate::normal_corner_coordinates::CornerCoordinateLimits,
    ) -> Result<
        crate::normal_corner_coordinates::BoundCornerCoordinates<'_>,
        crate::normal_corner_coordinates::CornerCoordinateError,
    > {
        use crate::normal_corner_coordinates::{
            BoundCornerCoordinates, CornerBindingWork, CornerCoordinateError, validate_context,
        };
        let frame = validate_context(position, limits)?;
        let before = *credits;
        let cache_before = self.state.cached_noise_count();
        {
            let _bound = self.bind(credits).map_err(CornerCoordinateError::Binding)?;
        }
        let binding = CornerBindingWork::completed(
            before,
            *credits,
            cache_before,
            self.state.cached_noise_count(),
        )?;
        BoundCornerCoordinates::from_bound_state(&mut self.state, position, frame, limits, binding)
    }
}
