//! Original normal named spaghetti-2D density, not complete underground caves.
//! Reuses the accepted normal noise, range primitives and density/session path.
use crate::{
    density_program::{BoundDensityProgram, DensityError, DensityNode as N, DensityProgram},
    overworld_cave_entrances::{hi, lo, mapping, product_bounds, radius},
    overworld_climate::{ClimateBuildError, ClimateNoisePlan, selected_parity_noise},
    world_random_state::{
        DimensionScope, NoiseDefinition, ResourceKey, WorkCredits, WorldRandomState,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spaghetti2dNoise {
    Modulator,
    Cave,
    Elevation,
    Thickness,
}
const KINDS: [Spaghetti2dNoise; 4] = [
    Spaghetti2dNoise::Modulator,
    Spaghetti2dNoise::Cave,
    Spaghetti2dNoise::Elevation,
    Spaghetti2dNoise::Thickness,
];
pub fn normal_spaghetti2d_noise(
    kind: Spaghetti2dNoise,
) -> Result<ClimateNoisePlan, ClimateBuildError> {
    let (name, octave) = match kind {
        Spaghetti2dNoise::Modulator => ("minecraft:spaghetti_2d_modulator", -11),
        Spaghetti2dNoise::Cave => ("minecraft:spaghetti_2d", -7),
        Spaghetti2dNoise::Elevation => ("minecraft:spaghetti_2d_elevation", -8),
        Spaghetti2dNoise::Thickness => ("minecraft:spaghetti_2d_thickness", -11),
    };
    selected_parity_noise(name, octave, &[1.0], 1.0, 0)
}

#[derive(Debug, Clone, Copy)]
struct Contract {
    thickness_map: [f32; 2],
    cube_upper: f32,
    cave_range: [f32; 2],
    cube_range: [f32; 2],
}
fn contract(r: [f32; 4]) -> Result<Contract, ClimateBuildError> {
    let invalid = ClimateBuildError::InvalidDerivedParameter;
    if r.iter().any(|v| !v.is_finite() || *v <= 0.0) || r[0] < 0.75 {
        return Err(invalid);
    }
    let thickness_map = mapping(-1.0, 1.0, -0.6, -1.3);
    let thick_product = product_bounds([-r[3], r[3]], [thickness_map[0]; 2]);
    let thick = [
        thick_product[0] + thickness_map[1],
        thick_product[1] + thickness_map[1],
    ];
    // Elevation mapping from [-1,1] to [-8,8] has gain8, zero bias: no add.
    let elevation = product_bounds([-r[2], r[2]], [8.0; 2]);
    let sloped = [elevation[0] + (-40.0_f32), elevation[1] + 8.0_f32];
    if !(sloped[0] < 0.0 && sloped[1] > 0.0) {
        return Err(invalid);
    }
    let abs = [0.0, hi(sloped[0].abs(), sloped[1].abs())];
    let pre_cube = [abs[0] + thick[0], abs[1] + thick[1]];
    let a = pre_cube[0] * pre_cube[0] * pre_cube[0];
    let b = pre_cube[1] * pre_cube[1] * pre_cube[1];
    let cubed = [lo(a, b), hi(a, b)];
    let thick_offset = product_bounds(thick, [0.083_f32; 2]);
    let cave = [0.0_f32 + thick_offset[0], 3.0_f32 * r[1] + thick_offset[1]];
    // The two source ranges overlap at zero, so neither whole-expression
    // pruning path replaces the selected guarded-Max sampler.
    let ranges = [
        thick_product,
        thick,
        elevation,
        sloped,
        abs,
        pre_cube,
        cubed,
        thick_offset,
        cave,
    ];
    if ranges
        .iter()
        .any(|p| !p[0].is_finite() || !p[1].is_finite() || p[0] > p[1])
        || !(cubed[0] < 0.0 && cubed[1] > 0.0 && cave[0] < 0.0 && cave[1] > 0.0)
    {
        return Err(invalid);
    }
    Ok(Contract {
        thickness_map,
        cube_upper: cubed[1],
        cave_range: cave,
        cube_range: cubed,
    })
}
fn nodes(keys: [ResourceKey; 4], c: Contract) -> [N; 17] {
    [
        N::Noise {
            key: keys[0],
            xz_scale: 2.0,
            y_scale: 1.0,
        },
        N::Spaghetti2dRarityNoise {
            key: keys[1],
            input: 0,
        },
        N::Noise {
            key: keys[2],
            xz_scale: 1.0,
            y_scale: 0.0,
        },
        N::ConstantMultiply {
            input: 2,
            factor: 8.0,
        },
        N::YGradient {
            from_y: -64,
            to_y: 320,
            from_value: 8.0,
            to_value: -40.0,
        },
        N::Add { left: 3, right: 4 },
        N::Abs { input: 5 },
        N::Noise {
            key: keys[3],
            xz_scale: 2.0,
            y_scale: 1.0,
        },
        N::ConstantMultiply {
            input: 7,
            factor: c.thickness_map[0],
        },
        N::Constant(c.thickness_map[1]),
        N::Add { left: 8, right: 9 },
        N::Add { left: 6, right: 10 },
        N::Cube { input: 11 },
        N::ConstantMultiply {
            input: 10,
            factor: 0.083,
        },
        N::Add { left: 1, right: 13 },
        N::MaxWithRightUpperBound {
            left: 14,
            right: 12,
            right_maximum: c.cube_upper,
        },
        N::Clamp {
            input: 15,
            minimum: -1.0,
            maximum: 1.0,
        },
    ]
}

#[derive(Debug)]
pub struct NormalOverworldSpaghetti2d {
    program: DensityProgram,
    state: WorldRandomState,
}
pub(crate) struct SpaghettiPreparation {
    pub(crate) program: DensityProgram,
    pub(crate) elevation_program: DensityProgram,
    pub(crate) definitions: Vec<NoiseDefinition>,
    pub(crate) output_range: Option<[f32; 2]>,
}
pub(crate) fn prepare_underground_spaghetti(
    composition: bool,
) -> Result<SpaghettiPreparation, ClimateBuildError> {
    let plans = [
        normal_spaghetti2d_noise(KINDS[0])?,
        normal_spaghetti2d_noise(KINDS[1])?,
        normal_spaghetti2d_noise(KINDS[2])?,
        normal_spaghetti2d_noise(KINDS[3])?,
    ];
    let r = [
        radius(&plans[0])?,
        radius(&plans[1])?,
        radius(&plans[2])?,
        radius(&plans[3])?,
    ];
    let keys = std::array::from_fn(|i| plans[i].metadata().key);
    let c = contract(r)?;
    let built_nodes = nodes(keys, c);
    let program = DensityProgram::new(&built_nodes, 16).map_err(ClimateBuildError::Program)?;
    let elevation_program =
        DensityProgram::new(&built_nodes[..=3], 3).map_err(ClimateBuildError::Program)?;
    // Old construction computes no new range arithmetic or refusal here.
    let output_range = composition.then(|| {
        [
            lo(hi(hi(c.cave_range[0], c.cube_range[0]), -1.0), 1.0),
            lo(hi(hi(c.cave_range[1], c.cube_range[1]), -1.0), 1.0),
        ]
    });
    let mut definitions = Vec::new();
    definitions
        .try_reserve_exact(4)
        .map_err(|_| ClimateBuildError::AllocationCapacity)?;
    definitions.extend(plans.into_iter().map(ClimateNoisePlan::into_definition));
    Ok(SpaghettiPreparation {
        program,
        elevation_program,
        definitions,
        output_range,
    })
}
impl NormalOverworldSpaghetti2d {
    pub const fn name() -> &'static str {
        "ironleaf:overworld/caves/spaghetti_2d"
    }
    pub fn new(seed: i64) -> Result<Self, ClimateBuildError> {
        let SpaghettiPreparation {
            program,
            definitions,
            ..
        } = prepare_underground_spaghetti(false)?;
        let state = WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
            .map_err(ClimateBuildError::State)?;
        Ok(Self { program, state })
    }
    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }
    pub fn bind(
        &mut self,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        self.program.bind(&mut self.state, credits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spaghetti_2d_private_canonical_range_contract_and_fixed_topology() -> Result<(), String> {
        let mut r = [0.0; 4];
        let mut keys = [ResourceKey::new("ironleaf:placeholder").map_err(|e| format!("{e:?}"))?; 4];
        for (i, kind) in KINDS.into_iter().enumerate() {
            let plan = normal_spaghetti2d_noise(kind).map_err(|e| format!("{e:?}"))?;
            r[i] = radius(&plan).map_err(|e| format!("{e:?}"))?;
            keys[i] = plan.metadata().key;
            assert!(r[i] > 1.0);
            assert_eq!(
                r[i].to_bits(),
                ((plan.plan().target_sum().value() * 0.3333333333333333_f64 * 6.0_f64) as f32)
                    .to_bits()
            );
        }
        let c = contract(r).map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            c.thickness_map.map(f32::to_bits),
            [0xbeb3_3332, 0xbf73_3333]
        );
        assert_eq!(
            contract([2.0; 4])
                .map_err(|e| format!("{e:?}"))?
                .cube_upper
                .to_bits(),
            0x4829_369f
        );
        let n = nodes(keys, c);
        assert_eq!(n.len(), 17);
        assert_eq!(
            n[2],
            N::Noise {
                key: keys[2],
                xz_scale: 1.0,
                y_scale: 0.0
            }
        );
        assert_eq!(
            n[3],
            N::ConstantMultiply {
                input: 2,
                factor: 8.0
            }
        );
        assert_eq!(n[12], N::Cube { input: 11 });
        assert_eq!(
            n[15],
            N::MaxWithRightUpperBound {
                left: 14,
                right: 12,
                right_maximum: c.cube_upper
            }
        );
        assert!(c.cube_upper > 1.0);
        for invalid in [f32::NAN, f32::INFINITY, f32::MAX, -1.0, 0.0] {
            let mut bad = r;
            bad[2] = invalid;
            assert!(contract(bad).is_err());
        }
        assert!(contract([0.5, r[1], r[2], r[3]]).is_err());
        Ok(())
    }
}
