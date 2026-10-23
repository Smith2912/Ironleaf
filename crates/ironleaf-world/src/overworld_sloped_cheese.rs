//! Original normal unblended sloped-cheese scalar composition, before caves.
//! Reuses accepted spline/noise/seed owners. This is neither final density nor
//! a native-volume/interpolation, aquifer, surface or default generator route.
use crate::{
    blended_noise::{Base3dCredits, Base3dError, NormalOverworldBase3d},
    density_program::{BoundDensityProgram, DensityError, DensityNode as N, DensityProgram},
    overworld_climate::ClimateBuildError,
    overworld_router::{NormalRouterNoise, normal_router_nodes, normal_router_noise},
    overworld_shape::normal_jagged_noise,
    world_random_state::{DimensionScope, ResourceKey, WorkCredits, WorldRandomState},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlopedCheeseBuildError {
    Inputs(ClimateBuildError),
    Base3d(Base3dError),
}

/// Exactly 22 selected scalar nodes. Keep the general product's depth sum on
/// the left; keep quarter-negative and constant *4 as separate rounded steps.
pub fn normal_sloped_cheese_program() -> Result<DensityProgram, ClimateBuildError> {
    let [a, b, c, d, e, f, g, h] = normal_router_nodes()?;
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
            N::NormalTerrainOffset {
                continents: 4,
                erosion: 5,
                ridges_folded: 7,
            },
            N::YGradient {
                from_y: -64,
                to_y: 320,
                from_value: 1.5,
                to_value: -1.5,
            },
            N::Add { left: 9, right: 8 },
            N::NormalTerrainFactor {
                continents: 4,
                erosion: 5,
                raw_ridges: 6,
                ridges_folded: 7,
            },
            N::NormalUnscaledJaggedness {
                continents: 4,
                erosion: 5,
                raw_ridges: 6,
                ridges_folded: 7,
            },
            N::Noise {
                key: ResourceKey::new("minecraft:jagged").map_err(ClimateBuildError::Key)?,
                xz_scale: 1500.0,
                y_scale: 0.0,
            },
            N::HalfNegative { input: 13 },
            N::Multiply {
                left: 12,
                right: 14,
            },
            N::Add {
                left: 10,
                right: 15,
            },
            N::Multiply {
                left: 16,
                right: 11,
            },
            N::QuarterNegative { input: 17 },
            N::ConstantMultiply {
                input: 18,
                factor: 4.0,
            },
            N::NormalOverworldBase3d,
            N::Add {
                left: 19,
                right: 20,
            },
        ],
        21,
    )
    .map_err(ClimateBuildError::Program)
}

#[derive(Debug)]
pub struct NormalOverworldSlopedCheese {
    program: DensityProgram,
    state: WorldRandomState,
    base3d: NormalOverworldBase3d,
}
impl NormalOverworldSlopedCheese {
    pub const fn name() -> &'static str {
        "ironleaf:overworld/unblended_sloped_cheese"
    }

    /// Program and noise definitions/state finish before the accepted Base3D
    /// constructor commits its caller credits. No fallible work follows it.
    /// Named noise binding remains a separate per-key credit transaction.
    pub fn new(seed: i64, credits: &mut Base3dCredits) -> Result<Self, SlopedCheeseBuildError> {
        let input = SlopedCheeseBuildError::Inputs;
        let program = normal_sloped_cheese_program().map_err(input)?;
        let mut definitions = Vec::new();
        definitions
            .try_reserve_exact(7)
            .map_err(|_| input(ClimateBuildError::AllocationCapacity))?;
        for kind in [
            NormalRouterNoise::Offset,
            NormalRouterNoise::Temperature,
            NormalRouterNoise::Vegetation,
            NormalRouterNoise::Continentalness,
            NormalRouterNoise::Erosion,
            NormalRouterNoise::Ridge,
        ] {
            definitions.push(normal_router_noise(kind).map_err(input)?.into_definition());
        }
        definitions.push(normal_jagged_noise().map_err(input)?.into_definition());
        let state = WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
            .map_err(|error| input(ClimateBuildError::State(error)))?;
        let base3d =
            NormalOverworldBase3d::new(seed, credits).map_err(SlopedCheeseBuildError::Base3d)?;
        Ok(Self {
            program,
            state,
            base3d,
        })
    }
    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }
    pub fn bind(
        &mut self,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        self.program
            .bind_with_base3d(&mut self.state, &self.base3d, credits)
    }
}
