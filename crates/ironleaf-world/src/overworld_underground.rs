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
struct BindingLimits {
    binds: usize,
    declarations: usize,
    lookups: usize,
}
const UNDERGROUND_BINDING: BindingLimits = BindingLimits {
    binds: MAX_CHILD_BINDS,
    declarations: MAX_BIND_DECLARATIONS,
    lookups: MAX_BIND_NOISE_LOOKUPS,
};
const CAVES_BINDING: BindingLimits = BindingLimits {
    binds: 6,
    declarations: 267,
    lookups: 73,
};
const CAVES_SETUP: BindingLimits = BindingLimits {
    binds: 7,
    declarations: 317,
    lookups: 88,
};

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
    fn record(
        &mut self,
        program: &DensityProgram,
        limits: BindingLimits,
    ) -> Result<(), DensityError> {
        let (fixed, declarations, lookups) = program.fixed_binding_shape();
        if fixed {
            return Err(DensityError::UndergroundOwnerRequired);
        }
        self.child_binds += 1;
        self.declarations += declarations;
        self.noise_lookups += lookups;
        if self.child_binds > limits.binds
            || self.declarations > limits.declarations
            || self.noise_lookups > limits.lookups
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
    limits: BindingLimits,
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
fn sample_part(
    program: &DensityProgram,
    memo: &mut [Option<f32>; MAX_DENSITY_NODES],
    p: &mut Point<'_>,
) -> Result<f32, DensityError> {
    p.bindings.record(program, p.limits)?;
    program
        .bind_with_base3d(p.state, p.base, &mut zero_work())?
        .sample_fixed_component(p.point, memo, p.remaining)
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
            total
                .record(program, UNDERGROUND_BINDING)
                .map_err(ClimateBuildError::Program)?;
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
        sample_part(&self.programs[index], memo, p)
    }
    fn body(
        &self,
        inputs: &mut [Option<f32>; MAX_DENSITY_NODES],
        cave: &mut [Option<f32>; MAX_DENSITY_NODES],
        two: &mut [Option<f32>; MAX_DENSITY_NODES],
        p: &mut Point<'_>,
    ) -> Result<f32, DensityError> {
        let mut cached = Some(*two);
        let value = self.body_with_col_2d(inputs, cave, &mut cached, p)?;
        if let Some(updated) = cached {
            *two = updated;
        }
        Ok(value)
    }

    fn body_with_col_2d(
        &self,
        inputs: &mut [Option<f32>; MAX_DENSITY_NODES],
        cave: &mut [Option<f32>; MAX_DENSITY_NODES],
        two_col: &mut Option<[Option<f32>; MAX_DENSITY_NODES]>,
        p: &mut Point<'_>,
    ) -> Result<f32, DensityError> {
        charge(p.remaining)?; // final Max, before its left child
        charge(p.remaining)?; // outer Min
        charge(p.remaining)?; // inner Min
        let mut value = self.part(0, inputs, p)?;
        if value > self.bounds.entrance_lower {
            value = lo(value, self.part(1, cave, p)?);
        }
        if value > self.bounds.spaghetti_roughness_lower {
            charge(p.remaining)?; // Add: 2D first, then shared roughness
            let mut two = match two_col {
                Some(existing) => *existing,
                None => {
                    let programs = cached_column_2d_programs()?;
                    let mut memo = [None; MAX_DENSITY_NODES];
                    let mut rem = crate::overworld_caves::MAX_SLID_CAVES_NODE_VISITS;
                    programs
                        .two_elevation
                        .bind_with_base3d(p.state, p.base, &mut zero_work())?
                        .sample_fixed_component([p.point[0], 0, p.point[2]], &mut memo, &mut rem)?;
                    *two_col = Some(memo);
                    memo
                }
            };
            let spaghetti = self.part(2, &mut two, p)?;
            let roughness = self.part(3, cave, p)?;
            let sum = spaghetti + roughness;
            if !sum.is_finite() {
                return Err(DensityError::NonFinite { node: 0 });
            }
            value = lo(value, sum);
        }
        if value < self.bounds.pillars_upper {
            value = hi(value, self.part(4, inputs, p)?);
        }
        if !value.is_finite() {
            return Err(DensityError::NonFinite { node: 0 });
        }
        Ok(value)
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
            limits: UNDERGROUND_BINDING,
        };
        let value = self.body(&mut inputs, &mut cave, &mut two, &mut p)?;
        Ok(UndergroundSample {
            value,
            #[cfg(test)]
            bindings: p.bindings,
        })
    }
}

/// Closed cave-choice inputs. Neither caller programs nor contexts are public.
#[derive(Debug)]
pub(crate) struct FixedCavesComponents {
    underground: FixedUndergroundComponents,
    roots: [DensityProgram; 2],
}
impl FixedCavesComponents {
    fn new(
        underground: FixedUndergroundComponents,
        roots: [DensityProgram; 2],
    ) -> Result<Self, ClimateBuildError> {
        let mut work = BindingWork::default();
        for program in underground.programs.iter().chain(roots.iter()) {
            work.record(program, CAVES_SETUP)
                .map_err(ClimateBuildError::Program)?;
        }
        if roots[0].fixed_binding_shape() != (false, 50, 13)
            || roots[1].fixed_binding_shape() != (false, 50, 15)
        {
            return Err(ClimateBuildError::InvalidDerivedParameter);
        }
        Ok(Self { underground, roots })
    }
    pub(crate) fn bind_all(
        &self,
        state: &mut WorldRandomState,
        base: &NormalOverworldBase3d,
        credits: &mut WorkCredits,
    ) -> Result<(), DensityError> {
        self.underground.bind_all(state, base, credits)?;
        for program in &self.roots {
            program.bind_with_base3d(state, base, credits)?;
        }
        Ok(())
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
            limits: CAVES_BINDING,
        };
        charge(p.remaining)?; // RangeChoice, before its sloped selector
        let selector = sample_part(&self.roots[0], &mut inputs, &mut p)?;
        let value = if (-1000000.0_f32..1.5625_f32).contains(&selector) {
            // Prefix identity is verified while constructing this fixed owner.
            // Some/None values belong to exactly this point and canonical seed.
            cave[..22].copy_from_slice(&inputs[..22]);
            sample_part(&self.roots[1], &mut cave, &mut p)?
        } else {
            self.underground
                .body(&mut inputs, &mut cave, &mut two, &mut p)?
        };
        Ok(UndergroundSample {
            value,
            #[cfg(test)]
            bindings: p.bindings,
        })
    }

    pub(crate) fn prepare_column_2d(
        cx: i32,
        cz: i32,
        state: &mut WorldRandomState,
        base: &NormalOverworldBase3d,
    ) -> Result<[Option<f32>; MAX_DENSITY_NODES], DensityError> {
        let programs = cached_column_2d_programs()?;
        let mut memo = [None; MAX_DENSITY_NODES];
        let mut rem = crate::overworld_caves::MAX_SLID_CAVES_NODE_VISITS;
        let pt = [cx, 0, cz];
        programs
            .planar_offset
            .bind_with_base3d(state, base, &mut zero_work())?
            .sample_fixed_component(pt, &mut memo, &mut rem)?;
        programs
            .planar_factor
            .bind_with_base3d(state, base, &mut zero_work())?
            .sample_fixed_component(pt, &mut memo, &mut rem)?;
        programs
            .planar_jagged
            .bind_with_base3d(state, base, &mut zero_work())?
            .sample_fixed_component(pt, &mut memo, &mut rem)?;
        Ok(memo)
    }

    pub(crate) fn sample_with_2d(
        &self,
        point: [i32; 3],
        state: &mut WorldRandomState,
        base: &NormalOverworldBase3d,
        col_inputs: &[Option<f32>; MAX_DENSITY_NODES],
        two_col: &mut Option<[Option<f32>; MAX_DENSITY_NODES]>,
        remaining: &mut usize,
    ) -> Result<f32, DensityError> {
        let mut inputs = *col_inputs;
        let mut cave = [None; MAX_DENSITY_NODES];
        let mut p = Point {
            point,
            state,
            base,
            remaining,
            bindings: BindingWork::default(),
            limits: CAVES_BINDING,
        };
        charge(p.remaining)?; // RangeChoice, before its sloped selector
        let selector = sample_part(&self.roots[0], &mut inputs, &mut p)?;
        if (-1000000.0_f32..1.5625_f32).contains(&selector) {
            if selector <= self.underground.bounds.entrance_lower * 5.0_f32 {
                charge(p.remaining)?; // node 49 MinWithRightLowerBound
                charge(p.remaining)?; // memoized node 21 left
                return Ok(selector);
            }
            cave[..22].copy_from_slice(&inputs[..22]);
            sample_part(&self.roots[1], &mut cave, &mut p)
        } else {
            self.underground
                .body_with_col_2d(&mut inputs, &mut cave, two_col, &mut p)
        }
    }

    /// Fast column-batched sample reusing precomputed 2D column inputs and a
    /// precomputed `NormalOverworldBase3d` scalar value for `cy`, bypassing
    /// repeated `sloped_cheese` `bind_with_base3d` and recursion overhead.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sample_with_column_base3d(
        &self,
        point: [i32; 3],
        state: &mut WorldRandomState,
        base: &NormalOverworldBase3d,
        col_inputs: &[Option<f32>; MAX_DENSITY_NODES],
        two_col: &mut Option<[Option<f32>; MAX_DENSITY_NODES]>,
        base3d: f32,
        remaining: &mut usize,
    ) -> Result<f32, DensityError> {
        let (Some(col_offset), Some(col_factor), Some(col_jagged)) =
            (col_inputs[8], col_inputs[11], col_inputs[15])
        else {
            return self.sample_with_2d(point, state, base, col_inputs, two_col, remaining);
        };
        let cy = point[1];
        // Exact node-visit budget and IEEE-754 order of normal_sloped_cheese_nodes[9..=21].
        let y_grad = {
            let factor = (-1.5_f32 - 1.5_f32) / (320_i32 - (-64_i32)) as f32;
            let relative = cy.clamp(-64, 320) - (-64_i32);
            1.5_f32 + relative as f32 * factor
        };
        let n10 = y_grad + col_offset;
        let n16 = n10 + col_jagged;
        let n17 = if n16 == 0.0_f32 {
            0.0_f32
        } else {
            n16 * col_factor
        };
        let n18 = if n17 > 0.0_f32 { n17 } else { n17 * 0.25_f32 };
        let n19 = n18 * 4.0_f32;
        let selector = n19 + base3d;
        if !selector.is_finite() {
            return Err(DensityError::NonFinite { node: 21 });
        }
        let selector_visits = if n16 == 0.0_f32 { 10 } else { 11 };
        if *remaining < selector_visits {
            return Err(DensityError::NodeVisitLimit);
        }
        *remaining -= selector_visits;

        let mut inputs = *col_inputs;
        inputs[20] = Some(base3d);
        inputs[21] = Some(selector);
        let mut cave = [None; MAX_DENSITY_NODES];
        let mut p = Point {
            point,
            state,
            base,
            remaining,
            bindings: BindingWork::default(),
            limits: CAVES_BINDING,
        };
        charge(p.remaining)?; // RangeChoice, before its sloped selector
        if (-1000000.0_f32..1.5625_f32).contains(&selector) {
            if selector <= self.underground.bounds.entrance_lower * 5.0_f32 {
                charge(p.remaining)?; // node 49 MinWithRightLowerBound
                charge(p.remaining)?; // memoized node 21 left
                return Ok(selector);
            }
            cave[21] = Some(selector);
            sample_part(&self.roots[1], &mut cave, &mut p)
        } else {
            self.underground
                .body_with_col_2d(&mut inputs, &mut cave, two_col, &mut p)
        }
    }
}

struct Column2dPrograms {
    planar_offset: DensityProgram,
    planar_factor: DensityProgram,
    planar_jagged: DensityProgram,
    two_elevation: DensityProgram,
}

fn cached_column_2d_programs() -> Result<&'static Column2dPrograms, DensityError> {
    static CACHE: std::sync::OnceLock<Column2dPrograms> = std::sync::OnceLock::new();
    if let Some(programs) = CACHE.get() {
        return Ok(programs);
    }
    let inputs = crate::overworld_sloped_cheese::normal_sloped_cheese_nodes()
        .map_err(|_| DensityError::InvalidParameter { node: 0 })?;
    let two = prepare_underground_spaghetti(true)
        .map_err(|_| DensityError::InvalidParameter { node: 0 })?;
    let built = Column2dPrograms {
        planar_offset: DensityProgram::new(&inputs[..=8], 8)?,
        planar_factor: DensityProgram::new(&inputs[..=11], 11)?,
        planar_jagged: DensityProgram::new(&inputs[..=15], 15)?,
        two_elevation: two.elevation_program,
    };
    let _ = CACHE.set(built);
    CACHE.get().ok_or(DensityError::AllocationCapacity)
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
struct PreparedUndergroundOwner {
    entry: DensityProgram,
    components: FixedUndergroundComponents,
    state: WorldRandomState,
    caves_roots: Option<[DensityProgram; 2]>,
}
fn prepare_underground_owner(
    seed: i64,
    for_caves: bool,
) -> Result<PreparedUndergroundOwner, UndergroundBuildError> {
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
    let caves_roots = if for_caves {
        if inputs.nodes[..22] != cave.nodes[..22] {
            return Err(input(ClimateBuildError::InvalidDerivedParameter));
        }
        Some([program(&inputs.nodes, 21)?, program(&cave.nodes, 49)?])
    } else {
        None
    };
    let entry = if for_caves {
        program(&crate::overworld_caves::slid_caves_nodes(), 4)?
    } else {
        program(&[N::NormalOverworldUnderground], 0)?
    };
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
    Ok(PreparedUndergroundOwner {
        entry,
        components,
        state,
        caves_roots,
    })
}
pub(crate) struct PreparedSlidCaves {
    pub(crate) entry: DensityProgram,
    pub(crate) components: FixedCavesComponents,
    pub(crate) state: WorldRandomState,
}
pub(crate) fn prepare_slid_caves_owner(
    seed: i64,
) -> Result<PreparedSlidCaves, UndergroundBuildError> {
    let p = prepare_underground_owner(seed, true)?;
    let roots = p.caves_roots.ok_or(UndergroundBuildError::Inputs(
        ClimateBuildError::InvalidDerivedParameter,
    ))?;
    let components =
        FixedCavesComponents::new(p.components, roots).map_err(UndergroundBuildError::Inputs)?;
    Ok(PreparedSlidCaves {
        entry: p.entry,
        components,
        state: p.state,
    })
}
impl NormalOverworldUnderground {
    pub const fn name() -> &'static str {
        "ironleaf:overworld/caves/underground"
    }
    pub fn new(seed: i64, credits: &mut Base3dCredits) -> Result<Self, UndergroundBuildError> {
        let PreparedUndergroundOwner {
            entry,
            components,
            state,
            ..
        } = prepare_underground_owner(seed, false)?;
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

impl FixedCavesComponents {
    pub(crate) fn native_spline_tables(
        &self,
    ) -> Option<crate::density_program::NativeSplineTables<'_>> {
        self.underground.programs[0].native_spline_tables()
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
    fn slid_caves_private_choice_prefix_clips_and_separate_work_bounds() -> Result<(), String> {
        let cave = prepare_underground_caves().map_err(show)?;
        let inputs = prepare_underground_inputs(true).map_err(show)?;
        let two = prepare_underground_spaghetti(true).map_err(show)?;
        assert_eq!(&inputs.nodes[..22], &cave.nodes[..22]);
        let bound = bounds(
            cave.bounds,
            inputs.radii.ok_or("radii")?,
            two.output_range.ok_or("range")?,
        )
        .map_err(show)?;
        let mut prepared = prepare_slid_caves_owner(0).map_err(show)?;
        let base = NormalOverworldBase3d::new(0, &mut base_work()).map_err(show)?;
        let mut credits = WorkCredits {
            resource_hashes: 23,
            construction: ConstructionCredits {
                parent_draws: 512,
                child_draws: 131072,
                named_hashes: 1024,
            },
        };
        prepared
            .entry
            .bind_fixed_caves(
                &mut prepared.state,
                &base,
                &prepared.components,
                &mut credits,
            )
            .map_err(show)?;
        assert_eq!(
            (prepared.state.cached_noise_count(), credits.resource_hashes),
            (23, 0)
        );
        let mut total = BindingWork::default();
        for program in prepared
            .components
            .underground
            .programs
            .iter()
            .chain(prepared.components.roots.iter())
        {
            total.record(program, CAVES_SETUP).map_err(show)?;
        }
        assert_eq!(
            total,
            BindingWork {
                child_binds: 7,
                declarations: 317,
                noise_lookups: 88
            }
        );
        for point in [[0, -64, 0], [-16, 0, 16], [16, 250, -1]] {
            let mut remaining = 98;
            let sampled = prepared
                .components
                .sample(point, &mut prepared.state, &base, &mut remaining)
                .map_err(show)?;
            assert!(sampled.value.is_finite());
            assert!(
                sampled.bindings.child_binds <= 6
                    && sampled.bindings.declarations <= 267
                    && sampled.bindings.noise_lookups <= 73
            );
        }
        let entry =
            DensityProgram::new(&crate::overworld_caves::slid_caves_nodes(), 4).map_err(show)?;
        let mut state =
            WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
        let p = |nodes: &[N], root| DensityProgram::new(nodes, root).map_err(show);
        let thresholds = [-1000000.0_f32, 1.5625_f32];
        for threshold in thresholds {
            let bits = threshold.to_bits();
            let neighbors = if threshold < 0.0 {
                [
                    f32::from_bits(bits + 1),
                    threshold,
                    f32::from_bits(bits - 1),
                ]
            } else {
                [
                    f32::from_bits(bits - 1),
                    threshold,
                    f32::from_bits(bits + 1),
                ]
            };
            for selector in neighbors {
                let mut a = [N::Constant(0.0); 50];
                a[21] = N::Constant(selector);
                let mut b = a;
                b[48] = N::Constant(2.0);
                b[49] = N::Add {
                    left: 21,
                    right: 48,
                };
                let components = FixedCavesComponents {
                    underground: fake(
                        Bounds {
                            entrance_lower: -2.0,
                            spaghetti_roughness_lower: -2.0,
                            pillars_upper: 2.0,
                            ..bound
                        },
                        false,
                        1.0,
                    )?,
                    roots: [p(&a, 21)?, p(&b, 49)?],
                };
                let inside = (-1000000.0_f32..1.5625_f32).contains(&selector);
                // Selector prefix is copied: Surface's selector21 is cached,
                // not visited twice. Under branch reuses the same input memo.
                let visits = if inside { 9 } else { 18 };
                let mut b = entry
                    .bind_fixed_caves(&mut state, &base, &components, &mut zero_work())
                    .map_err(show)?;
                let actual = b.sample([0; 3], visits).map_err(show)?;
                assert_eq!(
                    (actual.value.to_bits(), actual.node_visits),
                    (
                        (if inside { selector + 2.0_f32 } else { 1.0_f32 }).to_bits(),
                        visits
                    )
                );
                assert_eq!(
                    b.sample([0; 3], visits - 1),
                    Err(DensityError::NodeVisitLimit)
                );
            }
        }
        let mut a = [N::Constant(0.0); 50];
        a[20] = N::Constant(f32::MAX);
        a[21] = N::Cube { input: 20 };
        let clipped = FixedCavesComponents {
            underground: fake(bound, true, 1.0)?,
            roots: [p(&a, 21)?, p(&a, 49)?],
        };
        let mut b = entry
            .bind_fixed_caves(&mut state, &base, &clipped, &mut zero_work())
            .map_err(show)?;
        for (y, visits, value) in [
            (-65, 2, 0.1171875_f32),
            (-64, 2, 0.1171875),
            (256, 4, -0.078125),
            (320, 4, -0.078125),
        ] {
            let actual = b.sample([0, y, 0], visits).map_err(show)?;
            assert_eq!(
                (actual.value.to_bits(), actual.node_visits),
                (value.to_bits(), visits)
            );
            assert_eq!(
                b.sample([0, y, 0], visits - 1),
                Err(DensityError::NodeVisitLimit)
            );
        }
        assert!(matches!(
            b.sample([0, 0, 0], 103),
            Err(DensityError::NonFinite { node: 21 })
        ));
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
            entry.bind(&mut state, &mut credits),
            Err(DensityError::CavesOwnerRequired)
        ));
        let wrong = NormalOverworldBase3d::new(1, &mut base_work()).map_err(show)?;
        assert!(matches!(
            entry.bind_fixed_caves(&mut state, &wrong, &clipped, &mut credits),
            Err(DensityError::Base3d(Base3dError::SeedMismatch))
        ));
        let mut wrong_shape = crate::overworld_caves::slid_caves_nodes();
        wrong_shape[3] = N::ConstFirstLerp {
            alpha: 1,
            first: 0.0,
            second: 2,
        };
        assert!(matches!(
            p(&wrong_shape, 4)?.bind_fixed_caves(&mut state, &base, &clipped, &mut credits),
            Err(DensityError::InvalidParameter { node: 0 })
        ));
        assert!(matches!(
            entry.bind_fixed_underground(&mut state, &base, &clipped.underground, &mut credits),
            Err(DensityError::InvalidParameter { node: 0 })
        ));
        assert_eq!(credits, before);
        assert_eq!(state.cached_noise_count(), 0);
        let mut recursive = [N::Constant(0.0); 50];
        recursive[0] = N::NormalOverworldCaves;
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
