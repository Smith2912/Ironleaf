//! Original fixed normal underground scalar branch, before slides/noodles.
//! Three fixed memo layouts share one canonical state, Base3D and work budget.
use crate::{
    blended_noise::{Base3dCredits, Base3dError, NormalOverworldBase3d},
    density_program::{
        BoundDensityProgram, DensityError, DensityNode as N, DensityProgram, MAX_DENSITY_NODES,
    },
    overworld_cave_entrances::{
        CaveCompositionBounds, hi, lo, mapping, prepare_underground_caves, product_bounds,
    },
    overworld_climate::ClimateBuildError,
    overworld_spaghetti2d::prepare_underground_spaghetti,
    overworld_underground_inputs::prepare_underground_inputs,
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, WorkCredits, WorldRandomState},
};

/// Evaluator nodes only: dispatch1 + assembly4 + Inputs50 + Cave26 + Spag17.
/// This is not a CPU limit, per-program cap or normal/Base3D internal work count.
pub const MAX_UNDERGROUND_NODE_VISITS: usize = 98;
const MAX_CHILD_BINDS: usize = 5;
const MAX_BIND_DECLARATIONS: usize = 217;
const MAX_BIND_NOISE_LOOKUPS: usize = 60;

#[derive(Debug, Clone, Copy)]
struct Bounds {
    entrance_lower: f32,
    spaghetti_roughness_lower: f32,
    pillars_upper: f32,
    #[cfg(test)]
    ranges: [[f32; 2]; 7],
}
fn bounds(
    c: CaveCompositionBounds,
    r: [f32; 5],
    two: [f32; 2],
) -> Result<Bounds, ClimateBuildError> {
    let invalid = ClimateBuildError::InvalidDerivedParameter;
    if r.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return Err(invalid);
    }
    // The existing source-interval ocean witness includes Base3D zero. Its
    // sloped endpoints force this clamp's FULL [0,.5] interval, not a guess.
    let low_slide = c.sloped_witness[0] * (-0.64_f32) + 1.5_f32;
    let high_slide = c.sloped_witness[1] * (-0.64_f32) + 1.5_f32;
    if !low_slide.is_finite() || !high_slide.is_finite() || low_slide < 0.5 || high_slide > 0.0 {
        return Err(invalid);
    }
    let cheese = [
        lo(hi(-r[1] + 0.27_f32, -1.0), 1.0),
        lo(hi(r[1] + 0.27_f32, -1.0), 1.0),
    ];
    let solid = [cheese[0] + 0.0_f32, cheese[1] + 0.5_f32];
    let cavern = [0.0_f32 + solid[0], ((r[0] * r[0]) * 4.0_f32) + solid[1]];
    let rare_map = mapping(-1.0, 1.0, 0.0, -2.0);
    let rare_product = product_bounds([-r[3], r[3]], [rare_map[0]; 2]);
    let rare = [rare_product[0] + rare_map[1], rare_product[1] + rare_map[1]];
    let pillar_scaled = product_bounds([-r[2], r[2]], [2.0; 2]);
    let pillar_left = [pillar_scaled[0] + rare[0], pillar_scaled[1] + rare[1]];
    let thick_map = mapping(-1.0, 1.0, 0.0, 1.1);
    let thick_product = product_bounds([-r[4], r[4]], [thick_map[0]; 2]);
    let thick = [
        thick_product[0] + thick_map[1],
        thick_product[1] + thick_map[1],
    ];
    let a = (thick[0] * thick[0]) * thick[0];
    let b = (thick[1] * thick[1]) * thick[1];
    let cube = [lo(a, b), hi(a, b)];
    let raw_pillar = product_bounds(pillar_left, cube);
    if !(raw_pillar[0] > -1000000.0 && raw_pillar[0] < 0.03 && raw_pillar[1] > 0.03) {
        return Err(invalid);
    }
    let cutoff = [-1000000.0, raw_pillar[1]];
    let sum = [two[0] + c.roughness[0], two[1] + c.roughness[1]];
    let first_min = [lo(cavern[0], c.entrance[0]), lo(cavern[1], c.entrance[1])];
    let second_min = [lo(first_min[0], sum[0]), lo(first_min[1], sum[1])];
    let output = [hi(second_min[0], cutoff[0]), hi(second_min[1], cutoff[1])];
    let ranges = [
        cavern, c.entrance, sum, first_min, second_min, cutoff, output,
    ];
    // All selected binary pairs overlap at zero. Therefore the source compiler
    // selects the guarded samplers, rather than pruning a whole expression.
    if ranges
        .iter()
        .any(|p| !p[0].is_finite() || !p[1].is_finite() || p[0] >= 0.0 || p[1] <= 0.0)
        || [
            rare_product,
            rare,
            pillar_scaled,
            pillar_left,
            thick_product,
            thick,
            cube,
            raw_pillar,
            two,
            c.roughness,
        ]
        .iter()
        .any(|p| !p[0].is_finite() || !p[1].is_finite() || p[0] > p[1])
    {
        return Err(invalid);
    }
    Ok(Bounds {
        entrance_lower: c.entrance[0],
        spaghetti_roughness_lower: sum[0],
        pillars_upper: cutoff[1],
        #[cfg(test)]
        ranges,
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct BindingWork {
    child_binds: usize,
    declarations: usize,
    noise_lookups: usize,
}
impl BindingWork {
    fn record(&mut self, program: &DensityProgram) -> Result<(), DensityError> {
        let (fixed, declarations, lookups) = program.fixed_binding_shape();
        if fixed {
            return Err(DensityError::UndergroundOwnerRequired);
        }
        self.child_binds += 1;
        self.declarations += declarations;
        self.noise_lookups += lookups;
        if self.child_binds > MAX_CHILD_BINDS
            || self.declarations > MAX_BIND_DECLARATIONS
            || self.noise_lookups > MAX_BIND_NOISE_LOOKUPS
        {
            return Err(DensityError::InvalidParameter { node: 0 });
        }
        Ok(())
    }
}
struct Point<'a> {
    point: [i32; 3],
    state: &'a mut WorldRandomState,
    base: &'a NormalOverworldBase3d,
    remaining: &'a mut usize,
    bindings: BindingWork,
}
pub(crate) struct UndergroundSample {
    pub(crate) value: f32,
    #[cfg(test)]
    bindings: BindingWork,
}
fn charge(remaining: &mut usize) -> Result<(), DensityError> {
    if *remaining == 0 {
        return Err(DensityError::NodeVisitLimit);
    }
    *remaining -= 1;
    Ok(())
}
fn zero_work() -> WorkCredits {
    WorkCredits {
        resource_hashes: 0,
        construction: ConstructionCredits {
            parent_draws: 0,
            child_draws: 0,
            named_hashes: 0,
        },
    }
}

#[derive(Debug)]
pub(crate) struct FixedUndergroundComponents {
    // Cavern34, Entrances47, Spaghetti16, Roughness30, CutoffPillars49.
    programs: [DensityProgram; 5],
    bounds: Bounds,
}
impl FixedUndergroundComponents {
    fn new(programs: [DensityProgram; 5], bounds: Bounds) -> Result<Self, ClimateBuildError> {
        let mut total = BindingWork::default();
        for (program, expected) in programs.iter().zip([50, 50, 17, 50, 50]) {
            if program.fixed_binding_shape().1 != expected {
                return Err(ClimateBuildError::InvalidDerivedParameter);
            }
            total.record(program).map_err(ClimateBuildError::Program)?;
        }
        Ok(Self { programs, bounds })
    }
    pub(crate) fn bind_all(
        &self,
        state: &mut WorldRandomState,
        base: &NormalOverworldBase3d,
        credits: &mut WorkCredits,
    ) -> Result<(), DensityError> {
        // Same original declaration-order binding, one state: 12 keys, seven
        // additional cave keys, four 2D keys, then only shared cache hits.
        for program in &self.programs {
            program.bind_with_base3d(state, base, credits)?;
        }
        Ok(())
    }
    fn part(
        &self,
        index: usize,
        memo: &mut [Option<f32>; MAX_DENSITY_NODES],
        p: &mut Point<'_>,
    ) -> Result<f32, DensityError> {
        let program = &self.programs[index];
        p.bindings.record(program)?;
        program
            .bind_with_base3d(p.state, p.base, &mut zero_work())?
            .sample_fixed_component(p.point, memo, p.remaining)
    }
    pub(crate) fn sample(
        &self,
        point: [i32; 3],
        state: &mut WorldRandomState,
        base: &NormalOverworldBase3d,
        remaining: &mut usize,
    ) -> Result<UndergroundSample, DensityError> {
        let mut inputs = [None; MAX_DENSITY_NODES];
        let mut cave = [None; MAX_DENSITY_NODES];
        let mut two = [None; MAX_DENSITY_NODES];
        let mut p = Point {
            point,
            state,
            base,
            remaining,
            bindings: BindingWork::default(),
        };
        charge(p.remaining)?; // final Max, before its left child
        charge(p.remaining)?; // outer Min
        charge(p.remaining)?; // inner Min
        let mut value = self.part(0, &mut inputs, &mut p)?;
        if value > self.bounds.entrance_lower {
            value = lo(value, self.part(1, &mut cave, &mut p)?);
        }
        if value > self.bounds.spaghetti_roughness_lower {
            charge(p.remaining)?; // Add: 2D first, then shared roughness
            let spaghetti = self.part(2, &mut two, &mut p)?;
            let roughness = self.part(3, &mut cave, &mut p)?;
            let sum = spaghetti + roughness;
            if !sum.is_finite() {
                return Err(DensityError::NonFinite { node: 0 });
            }
            value = lo(value, sum);
        }
        if value < self.bounds.pillars_upper {
            value = hi(value, self.part(4, &mut inputs, &mut p)?);
        }
        if !value.is_finite() {
            return Err(DensityError::NonFinite { node: 0 });
        }
        Ok(UndergroundSample {
            value,
            #[cfg(test)]
            bindings: p.bindings,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndergroundBuildError {
    Inputs(ClimateBuildError),
    Base3d(Base3dError),
}
#[derive(Debug)]
pub struct NormalOverworldUnderground {
    entry: DensityProgram,
    components: FixedUndergroundComponents,
    state: WorldRandomState,
    base: NormalOverworldBase3d,
}
impl NormalOverworldUnderground {
    pub const fn name() -> &'static str {
        "ironleaf:overworld/caves/underground"
    }
    pub fn new(seed: i64, credits: &mut Base3dCredits) -> Result<Self, UndergroundBuildError> {
        let input = UndergroundBuildError::Inputs;
        let cave = prepare_underground_caves().map_err(input)?;
        let inputs = prepare_underground_inputs(true).map_err(input)?;
        let two = prepare_underground_spaghetti(true).map_err(input)?;
        let bound = bounds(
            cave.bounds,
            inputs
                .radii
                .ok_or(ClimateBuildError::InvalidDerivedParameter)
                .map_err(input)?,
            two.output_range
                .ok_or(ClimateBuildError::InvalidDerivedParameter)
                .map_err(input)?,
        )
        .map_err(input)?;
        let program = |nodes: &[N], root| {
            DensityProgram::new(nodes, root)
                .map_err(ClimateBuildError::Program)
                .map_err(input)
        };
        let programs = [
            program(&inputs.nodes, 34)?,
            program(&cave.nodes, 47)?,
            two.program,
            program(&cave.nodes, 30)?,
            program(&inputs.nodes, 49)?,
        ];
        let components = FixedUndergroundComponents::new(programs, bound).map_err(input)?;
        let entry = program(&[N::NormalOverworldUnderground], 0)?;
        let mut definitions = Vec::new();
        definitions
            .try_reserve_exact(23)
            .map_err(|_| input(ClimateBuildError::AllocationCapacity))?;
        // The cave prefix supplies the actual seven common canonical plans
        // used for its range witness. Inputs' same seven factories are omitted;
        // its FIVE consumed noise plans and all FOUR 2D plans remain exact.
        definitions.extend(cave.definitions);
        definitions.extend(inputs.definitions.into_iter().skip(7));
        definitions.extend(two.definitions);
        let state = WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
            .map_err(ClimateBuildError::State)
            .map_err(input)?;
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
            .bind_fixed_underground(&mut self.state, &self.base, &self.components, credits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn show(e: impl std::fmt::Debug) -> String {
        format!("{e:?}")
    }
    fn base_work() -> Base3dCredits {
        Base3dCredits {
            root_draws: 2,
            resource_hashes: 1,
            terrain_draws: 100000,
        }
    }
    fn fake(bounds: Bounds, tie: bool, v: f32) -> Result<FixedUndergroundComponents, String> {
        let mut input = [N::Constant(0.0); 50];
        input[34] = N::Constant(v);
        input[48] = N::Constant(f32::MAX);
        input[49] = if tie {
            N::Cube { input: 48 }
        } else {
            N::Constant(1.0)
        };
        let mut cave = [N::Constant(0.0); 50];
        cave[22] = N::Constant(0.5);
        cave[30] = N::Add {
            left: 22,
            right: 22,
        };
        cave[46] = N::Constant(if tie { f32::MAX } else { 0.0 });
        cave[47] = if tie {
            N::Cube { input: 46 }
        } else {
            N::Add {
                left: 30,
                right: 46,
            }
        };
        let mut two = [N::Constant(0.0); 17];
        two[15] = N::Constant(f32::MAX);
        two[16] = if tie {
            N::Cube { input: 15 }
        } else {
            N::Constant(0.0)
        };
        let p = |nodes: &[N], root| DensityProgram::new(nodes, root).map_err(show);
        FixedUndergroundComponents::new(
            [
                p(&input, 34)?,
                p(&cave, 47)?,
                p(&two, 16)?,
                p(&cave, 30)?,
                p(&input, 49)?,
            ],
            bounds,
        )
        .map_err(show)
    }
    #[test]
    fn full_underground_private_guards_layout_memo_and_overhead_contracts() -> Result<(), String> {
        let cave = prepare_underground_caves().map_err(show)?;
        let inputs = prepare_underground_inputs(true).map_err(show)?;
        let two = prepare_underground_spaghetti(true).map_err(show)?;
        let radii = inputs.radii.ok_or("missing canonical radii")?;
        let two_range = two.output_range.ok_or("missing canonical range")?;
        let bound = bounds(cave.bounds, radii, two_range).map_err(show)?;
        for p in bound.ranges {
            assert!(p[0] < 0.0 && p[1] > 0.0 && p[0].is_finite() && p[1].is_finite());
        }
        assert_eq!(
            bound.entrance_lower.to_bits(),
            cave.bounds.entrance[0].to_bits()
        );
        assert_eq!(
            bound.spaghetti_roughness_lower.to_bits(),
            (two_range[0] + cave.bounds.roughness[0]).to_bits()
        );
        let mut bad = radii;
        bad[0] = f32::MAX;
        assert!(bounds(cave.bounds, bad, two_range).is_err());
        bad = radii;
        bad[4] = f32::NAN;
        assert!(bounds(cave.bounds, bad, two_range).is_err());
        let mut bad_cave = cave.bounds;
        bad_cave.sloped_witness[1] = 0.0;
        assert!(bounds(bad_cave, radii, two_range).is_err());
        // Entrances and roughness never enter the sloped prefix. Its single
        // Base3D is reachable through the Inputs/Cavern root only.
        let mut stack = vec![47, 30];
        let mut reached = std::collections::BTreeSet::new();
        while let Some(i) = stack.pop() {
            if !reached.insert(i) {
                continue;
            }
            assert!((22..48).contains(&i));
            match cave.nodes[i] {
                N::Constant(_) | N::Noise { .. } => {}
                N::Abs { input }
                | N::ConstantMultiply { input, .. }
                | N::Clamp { input, .. }
                | N::Spaghetti3dRarityNoise { input, .. } => stack.push(input),
                N::Add { left, right }
                | N::Multiply { left, right }
                | N::MaxWithRightUpperBound { left, right, .. }
                | N::MinWithRightLowerBound { left, right, .. } => stack.extend([left, right]),
                N::YGradient { .. } => {}
                unexpected => return Err(format!("unexpected cave dependency {unexpected:?}")),
            }
        }
        assert_eq!(reached.len(), 26);
        let mut owner = NormalOverworldUnderground::new(0, &mut base_work()).map_err(show)?;
        let mut credits = WorkCredits {
            resource_hashes: 23,
            construction: ConstructionCredits {
                parent_draws: 512,
                child_draws: 131072,
                named_hashes: 1024,
            },
        };
        owner.bind(&mut credits).map_err(show)?;
        assert_eq!(owner.cached_noise_count(), 23);
        let shapes: Vec<_> = owner
            .components
            .programs
            .iter()
            .map(DensityProgram::fixed_binding_shape)
            .collect();
        assert_eq!(
            shapes,
            vec![
                (false, 50, 13),
                (false, 50, 15),
                (false, 17, 4),
                (false, 50, 15),
                (false, 50, 13)
            ]
        );
        let charged = credits;
        for point in [[0, -64, 0], [-16, 0, 16], [16, 319, -1]] {
            let mut remaining = 97;
            let result = owner
                .components
                .sample(point, &mut owner.state, &owner.base, &mut remaining)
                .map_err(show)?;
            assert!(
                result.bindings.child_binds <= 5
                    && result.bindings.declarations <= 217
                    && result.bindings.noise_lookups <= 60
            );
            assert!(result.value.is_finite());
        }
        assert_eq!(credits, charged);
        let mut state =
            WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
        let base = NormalOverworldBase3d::new(0, &mut base_work()).map_err(show)?;
        let entry = DensityProgram::new(&[N::NormalOverworldUnderground], 0).map_err(show)?;
        let all = fake(
            Bounds {
                entrance_lower: -2.0,
                spaghetti_roughness_lower: -2.0,
                pillars_upper: 2.0,
                ..bound
            },
            false,
            1.0,
        )?;
        let mut b = entry
            .bind_fixed_underground(&mut state, &base, &all, &mut zero_work())
            .map_err(show)?;
        // 1 dispatch +4 assembly +1 cavern +4 cave +1 2D +0 memoed
        // roughness +1 pillars =12, despite five binding loops/217 scans.
        let actual = b.sample([0; 3], 12).map_err(show)?;
        assert_eq!(
            (actual.value.to_bits(), actual.node_visits),
            (1.0_f32.to_bits(), 12)
        );
        assert_eq!(b.sample([0; 3], 11), Err(DensityError::NodeVisitLimit));
        let mut remaining = 11;
        let actual = all
            .sample([0; 3], &mut state, &base, &mut remaining)
            .map_err(show)?;
        assert_eq!(remaining, 0);
        assert_eq!(
            actual.bindings,
            BindingWork {
                child_binds: 5,
                declarations: 217,
                noise_lookups: 0
            }
        );
        // Equality guards retain the left zero sign and skip failing branches.
        for v in [-0.0_f32, 0.0, 1.0] {
            let ties = fake(
                Bounds {
                    entrance_lower: v,
                    spaghetti_roughness_lower: v,
                    pillars_upper: v,
                    ..bound
                },
                true,
                v,
            )?;
            let actual = entry
                .bind_fixed_underground(&mut state, &base, &ties, &mut zero_work())
                .map_err(show)?
                .sample([0; 3], 5)
                .map_err(show)?;
            assert_eq!(
                (actual.value.to_bits(), actual.node_visits),
                (v.to_bits(), 5)
            );
        }
        // Context is refused anywhere before even an earlier missing noise key.
        let key = crate::world_random_state::ResourceKey::new("ironleaf:absent").map_err(show)?;
        let nested = DensityProgram::new(
            &[
                N::Noise {
                    key,
                    xz_scale: 1.0,
                    y_scale: 1.0,
                },
                N::NormalOverworldUnderground,
                N::Add { left: 0, right: 1 },
            ],
            2,
        )
        .map_err(show)?;
        let mut credits = WorkCredits {
            resource_hashes: 23,
            construction: ConstructionCredits {
                parent_draws: 512,
                child_draws: 131072,
                named_hashes: 1024,
            },
        };
        let before = credits;
        assert!(matches!(
            nested.bind(&mut state, &mut credits),
            Err(DensityError::UndergroundOwnerRequired)
        ));
        assert!(matches!(
            nested.bind_with_base3d(&mut state, &base, &mut credits),
            Err(DensityError::UndergroundOwnerRequired)
        ));
        assert!(matches!(
            nested.bind_fixed_underground(&mut state, &base, &all, &mut credits),
            Err(DensityError::InvalidParameter { node: 0 })
        ));
        assert_eq!(credits, before);
        assert_eq!(state.cached_noise_count(), 0);
        let wrong = NormalOverworldBase3d::new(1, &mut base_work()).map_err(show)?;
        assert!(matches!(
            entry.bind_fixed_underground(&mut state, &wrong, &all, &mut credits),
            Err(DensityError::Base3d(Base3dError::SeedMismatch))
        ));
        assert_eq!(credits, before);
        let mut recursive = [N::Constant(0.0); 50];
        recursive[0] = N::NormalOverworldUnderground;
        let p = |nodes: &[N], root| DensityProgram::new(nodes, root).map_err(show);
        assert!(
            FixedUndergroundComponents::new(
                [
                    p(&recursive, 0)?,
                    p(&recursive, 0)?,
                    p(&[N::Constant(0.0); 17], 0)?,
                    p(&recursive, 0)?,
                    p(&recursive, 0)?
                ],
                bound
            )
            .is_err()
        );
        Ok(())
    }
}
