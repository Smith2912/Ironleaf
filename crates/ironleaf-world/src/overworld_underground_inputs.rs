//! Original cavern-density and pillar inputs to the selected underground field.
//! These fixed roots do not assemble the complete underground or final density.
use crate::{
    blended_noise::{Base3dCredits, Base3dError, NormalOverworldBase3d},
    density_program::{BoundDensityProgram, DensityError, DensityNode as N, DensityProgram},
    overworld_cave_entrances::{mapping, radius},
    overworld_climate::{ClimateBuildError, ClimateNoisePlan, selected_parity_noise},
    overworld_router::{NormalRouterNoise, normal_router_noise},
    overworld_shape::normal_jagged_noise,
    overworld_sloped_cheese::normal_sloped_cheese_nodes,
    world_random_state::{
        DimensionScope, NoiseDefinition, ResourceKey, WorkCredits, WorldRandomState,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalUndergroundNoise {
    Layer,
    Cheese,
    Pillar,
    Rareness,
    Thickness,
}
const KINDS: [NormalUndergroundNoise; 5] = [
    NormalUndergroundNoise::Layer,
    NormalUndergroundNoise::Cheese,
    NormalUndergroundNoise::Pillar,
    NormalUndergroundNoise::Rareness,
    NormalUndergroundNoise::Thickness,
];

pub fn normal_underground_noise(
    kind: NormalUndergroundNoise,
) -> Result<ClimateNoisePlan, ClimateBuildError> {
    match kind {
        NormalUndergroundNoise::Layer => {
            selected_parity_noise("minecraft:cave_layer", -8, &[1.0], 1.0, 0)
        }
        NormalUndergroundNoise::Cheese => selected_parity_noise(
            "minecraft:cave_cheese",
            -8,
            &[0.5, 1.0, 2.0, 1.0, 2.0, 1.0, 0.0, 2.0, 0.0],
            256.0 / 511.0,
            7,
        ),
        NormalUndergroundNoise::Pillar => {
            selected_parity_noise("minecraft:pillar", -7, &[1.0, 1.0], 2.0 / 3.0, 1)
        }
        NormalUndergroundNoise::Rareness => {
            selected_parity_noise("minecraft:pillar_rareness", -8, &[1.0], 1.0, 0)
        }
        NormalUndergroundNoise::Thickness => {
            selected_parity_noise("minecraft:pillar_thickness", -8, &[1.0], 1.0, 0)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalUndergroundInput {
    CavernDensity,
    Pillars,
    CutoffPillars,
}
impl NormalUndergroundInput {
    fn index(self) -> usize {
        match self {
            Self::CavernDensity => 0,
            Self::Pillars => 1,
            Self::CutoffPillars => 2,
        }
    }
    pub const fn name(self) -> &'static str {
        match self {
            Self::CavernDensity => "ironleaf:overworld/caves/cavern_density",
            Self::Pillars => "ironleaf:overworld/caves/pillars",
            Self::CutoffPillars => "ironleaf:overworld/caves/cutoff_pillars",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndergroundInputBuildError {
    Inputs(ClimateBuildError),
    Base3d(Base3dError),
}

fn nodes(keys: [ResourceKey; 5]) -> Result<[N; 50], ClimateBuildError> {
    let rare = mapping(-1.0, 1.0, 0.0, -2.0);
    let thick = mapping(-1.0, 1.0, 0.0, 1.1);
    let mut nodes = [N::Constant(0.0); 50];
    nodes[..22].copy_from_slice(&normal_sloped_cheese_nodes()?);
    nodes[22..].copy_from_slice(&[
        // The one-frequency source overload changes Y only.
        N::Noise {
            key: keys[0],
            xz_scale: 1.0,
            y_scale: 8.0,
        },
        // For finite input, x*x has +0 for either zero sign, exactly as this
        // existing general product's left-zero shortcut. No second noise draw.
        N::Multiply {
            left: 22,
            right: 22,
        },
        N::ConstantMultiply {
            input: 23,
            factor: 4.0,
        },
        N::Noise {
            key: keys[1],
            xz_scale: 1.0,
            y_scale: 0.6666666666666666,
        },
        N::Constant(0.27),
        N::Add {
            left: 25,
            right: 26,
        },
        N::Clamp {
            input: 27,
            minimum: -1.0,
            maximum: 1.0,
        },
        N::ConstantMultiply {
            input: 21,
            factor: -0.64,
        },
        N::Constant(1.5),
        N::Add {
            left: 29,
            right: 30,
        },
        N::Clamp {
            input: 31,
            minimum: 0.0,
            maximum: 0.5,
        },
        N::Add {
            left: 28,
            right: 32,
        },
        N::Add {
            left: 24,
            right: 33,
        },
        N::Noise {
            key: keys[2],
            xz_scale: 25.0,
            y_scale: 0.3,
        },
        N::ConstantMultiply {
            input: 35,
            factor: 2.0,
        },
        N::Noise {
            key: keys[3],
            xz_scale: 1.0,
            y_scale: 1.0,
        },
        N::ConstantMultiply {
            input: 37,
            factor: rare[0],
        },
        N::Constant(rare[1]),
        N::Add {
            left: 38,
            right: 39,
        },
        N::Add {
            left: 36,
            right: 40,
        },
        N::Noise {
            key: keys[4],
            xz_scale: 1.0,
            y_scale: 1.0,
        },
        N::ConstantMultiply {
            input: 42,
            factor: thick[0],
        },
        N::Constant(thick[1]),
        N::Add {
            left: 43,
            right: 44,
        },
        N::Cube { input: 45 },
        N::Multiply {
            left: 41,
            right: 46,
        },
        N::Constant(-1000000.0),
        N::RangeChoice {
            input: 47,
            minimum: -1000000.0,
            maximum: 0.03,
            when_in: 48,
            when_out: 47,
        },
    ]);
    Ok(nodes)
}
pub(crate) struct UndergroundInputPreparation {
    pub(crate) nodes: [N; 50],
    pub(crate) definitions: Vec<NoiseDefinition>,
    pub(crate) radii: Option<[f32; 5]>,
}
pub(crate) fn prepare_underground_inputs(
    composition: bool,
) -> Result<UndergroundInputPreparation, ClimateBuildError> {
    let plans = [
        normal_underground_noise(KINDS[0])?,
        normal_underground_noise(KINDS[1])?,
        normal_underground_noise(KINDS[2])?,
        normal_underground_noise(KINDS[3])?,
        normal_underground_noise(KINDS[4])?,
    ];
    let keys = std::array::from_fn(|i| plans[i].metadata().key);
    let nodes = nodes(keys)?;
    // The old owner adds no composition-only validation or credit failure.
    let radii = if composition {
        Some([
            radius(&plans[0])?,
            radius(&plans[1])?,
            radius(&plans[2])?,
            radius(&plans[3])?,
            radius(&plans[4])?,
        ])
    } else {
        None
    };
    let mut definitions = Vec::new();
    definitions
        .try_reserve_exact(12)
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
    definitions.extend(plans.into_iter().map(ClimateNoisePlan::into_definition));
    Ok(UndergroundInputPreparation {
        nodes,
        definitions,
        radii,
    })
}
fn prepare() -> Result<([N; 50], Vec<NoiseDefinition>), ClimateBuildError> {
    let prepared = prepare_underground_inputs(false)?;
    Ok((prepared.nodes, prepared.definitions))
}

/// All three fixed roots bind all twelve declared definitions, including the
/// shared sloped prefix. Even pillar-only bindings require this seed's Base3D.
#[derive(Debug)]
pub struct NormalOverworldUndergroundInputs {
    programs: [DensityProgram; 3],
    state: WorldRandomState,
    base3d: NormalOverworldBase3d,
}
impl NormalOverworldUndergroundInputs {
    pub fn new(seed: i64, credits: &mut Base3dCredits) -> Result<Self, UndergroundInputBuildError> {
        let (nodes, definitions) = prepare().map_err(UndergroundInputBuildError::Inputs)?;
        let program = |root| {
            DensityProgram::new(&nodes, root)
                .map_err(ClimateBuildError::Program)
                .map_err(UndergroundInputBuildError::Inputs)
        };
        let programs = [program(34)?, program(47)?, program(49)?];
        let state = WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
            .map_err(ClimateBuildError::State)
            .map_err(UndergroundInputBuildError::Inputs)?;
        // All fallible program/definition/cache preparation precedes Base3D.
        let base3d = NormalOverworldBase3d::new(seed, credits)
            .map_err(UndergroundInputBuildError::Base3d)?;
        Ok(Self {
            programs,
            state,
            base3d,
        })
    }
    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }
    pub fn bind(
        &mut self,
        field: NormalUndergroundInput,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        self.programs[field.index()].bind_with_base3d(&mut self.state, &self.base3d, credits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unadjusted_normal_construction::ConstructionCredits;
    #[test]
    fn underground_inputs_private_fixed_table_and_base_preflight() -> Result<(), String> {
        fn show(e: impl std::fmt::Debug) -> String {
            format!("{e:?}")
        }
        let (table, defs) = prepare().map_err(show)?;
        assert_eq!(table.len(), 50);
        assert_eq!(defs.len(), 12);
        assert_eq!(&table[..22], &normal_sloped_cheese_nodes().map_err(show)?);
        assert!(matches!(
            table[22],
            N::Noise {
                xz_scale: 1.0,
                y_scale: 8.0,
                ..
            }
        ));
        assert!(matches!(
            table[25],
            N::Noise {
                xz_scale: 1.0,
                y_scale: 0.6666666666666666,
                ..
            }
        ));
        assert_eq!(
            table[23],
            N::Multiply {
                left: 22,
                right: 22
            }
        );
        assert_eq!(
            table[38],
            N::ConstantMultiply {
                input: 37,
                factor: -1.0
            }
        );
        assert_eq!(table[39], N::Constant(-1.0));
        assert_eq!(
            mapping(-1.0, 1.0, 0.0, 1.1).map(f32::to_bits),
            [0x3f0c_cccd; 2]
        );
        assert_eq!(table[46], N::Cube { input: 45 });
        assert_eq!(
            table[47],
            N::Multiply {
                left: 41,
                right: 46
            }
        );
        assert_eq!(
            table[49],
            N::RangeChoice {
                input: 47,
                minimum: -1000000.0,
                maximum: 0.03,
                when_in: 48,
                when_out: 47
            }
        );
        let p = DensityProgram::new(&table, 49).map_err(show)?;
        let mut state = WorldRandomState::new(42, DimensionScope::Overworld, false, defs, 0)
            .map_err(|e| format!("{e:?}"))?;
        let mut credits = WorkCredits {
            resource_hashes: 12,
            construction: ConstructionCredits {
                parent_draws: 512,
                child_draws: 131072,
                named_hashes: 1024,
            },
        };
        let before = credits;
        assert!(matches!(
            p.bind(&mut state, &mut credits),
            Err(DensityError::Base3dOwnerRequired)
        ));
        assert_eq!(credits, before);
        assert_eq!(state.cached_noise_count(), 0);
        let mut base_work = Base3dCredits {
            root_draws: 2,
            resource_hashes: 1,
            terrain_draws: 100000,
        };
        let wrong = NormalOverworldBase3d::new(43, &mut base_work).map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            p.bind_with_base3d(&mut state, &wrong, &mut credits),
            Err(DensityError::Base3d(Base3dError::SeedMismatch))
        ));
        assert_eq!(credits, before);
        assert_eq!(state.cached_noise_count(), 0);
        Ok(())
    }
}
