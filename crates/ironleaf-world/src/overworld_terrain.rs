//! Original normal-Overworld unblended offset/depth density composition.
//! This does not select a final terrain router, biome, surface or default server
//! generator. It reuses the qualified six-key noise and eight-node input table.
use crate::{
    density_program::{BoundDensityProgram, DensityError, DensityNode, DensityProgram},
    overworld_climate::ClimateBuildError,
    overworld_router::{NormalRouterNoise, normal_router_nodes, normal_router_noise},
    world_random_state::{DimensionScope, WorkCredits, WorldRandomState},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalTerrainField {
    UnblendedOffset,
    UnblendedDepth,
}
impl NormalTerrainField {
    fn index(self) -> usize {
        match self {
            Self::UnblendedOffset => 0,
            Self::UnblendedDepth => 1,
        }
    }
    pub const fn name(self) -> &'static str {
        match self {
            Self::UnblendedOffset => "ironleaf:overworld/unblended_offset",
            Self::UnblendedDepth => "ironleaf:overworld/unblended_depth",
        }
    }
}

pub fn normal_terrain_program(
    field: NormalTerrainField,
) -> Result<DensityProgram, ClimateBuildError> {
    let [a, b, c, d, e, f, g, h] = normal_router_nodes()?;
    let nodes = [
        a,
        b,
        c,
        d,
        e,
        f,
        g,
        h,
        DensityNode::NormalTerrainOffset {
            continents: 4,
            erosion: 5,
            ridges_folded: 7,
        },
        DensityNode::YGradient {
            from_y: -64,
            to_y: 320,
            from_value: 1.5,
            to_value: -1.5,
        },
        DensityNode::Add { left: 9, right: 8 },
    ];
    DensityProgram::new(
        &nodes,
        match field {
            NormalTerrainField::UnblendedOffset => 8,
            NormalTerrainField::UnblendedDepth => 10,
        },
    )
    .map_err(ClimateBuildError::Program)
}

#[derive(Debug)]
pub struct NormalOverworldTerrain {
    state: WorldRandomState,
    programs: [DensityProgram; 2],
}
impl NormalOverworldTerrain {
    pub fn new(seed: i64) -> Result<Self, ClimateBuildError> {
        let programs = [
            normal_terrain_program(NormalTerrainField::UnblendedOffset)?,
            normal_terrain_program(NormalTerrainField::UnblendedDepth)?,
        ];
        let mut definitions = Vec::new();
        definitions
            .try_reserve_exact(6)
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
        Ok(Self {
            state: WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
                .map_err(ClimateBuildError::State)?,
            programs,
        })
    }
    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }
    /// Binding retains existing independent per-key cache/credit transactions.
    /// Sampling performs no construction and mutates no shared noise cache.
    pub fn bind(
        &mut self,
        field: NormalTerrainField,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        self.programs[field.index()].bind(&mut self.state, credits)
    }
}
