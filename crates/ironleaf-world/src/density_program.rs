//! Finite caller-defined scalar density composition over existing noise owners.
//! This is neither the vanilla router registry nor its optimizing compiler.
//! Binding and sampling are separate: successful existing noise-cache builds
//! remain charged if a later binding fails. Bound sampling builds no noise.

use crate::{
    blended_noise::{BASE3D_LAYERS, Base3dError, NormalOverworldBase3d},
    normal_noise::NormalNoiseError,
    overworld_underground::{FixedCavesComponents, FixedUndergroundComponents},
    terrain_offset::{
        MAX_TERRAIN_VISITS, NormalTerrainOffsetSpline, TerrainBuildError, TerrainCoordinate,
        TerrainSampleError, unblended_offset,
    },
    terrain_shape::{MAX_SHAPE_VISITS, NormalTerrainShapeKind, NormalTerrainShapeSpline},
    terrain_spline_core::SplineAxis,
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{ResourceKey, StateError, WorkCredits, WorldRandomState},
};

pub const MAX_DENSITY_NODES: usize = 64;

fn scalar_clamp(value: f32, minimum: f32, maximum: f32) -> f32 {
    // Selected Mth.clamp delegates its upper bound to Java Math.min, whose
    // zero tie selects -0. Rust's floating min/clamp do not promise that tie.
    if value < minimum {
        minimum
    } else if value == 0.0 && maximum == 0.0 {
        f32::from_bits(value.to_bits() | maximum.to_bits())
    } else if value > maximum {
        maximum
    } else {
        value
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DensityNode {
    Constant(f32),
    YGradient {
        from_y: i32,
        to_y: i32,
        from_value: f32,
        to_value: f32,
    },
    Noise {
        key: ResourceKey,
        xz_scale: f64,
        y_scale: f64,
    },
    /// Selected normal-Overworld shift samplers, including their fixed axis
    /// layouts and constant f32 multiplication (not general Mul's zero branch).
    ShiftA {
        key: ResourceKey,
    },
    ShiftB {
        key: ResourceKey,
    },
    /// Scalar shifted-XZ route: offsets are f32 density children promoted to
    /// double after the corresponding block-coordinate scaling. X precedes Z.
    ShiftedXzNoise {
        key: ResourceKey,
        xz_scale: f64,
        y_scale: f64,
        shift_x: usize,
        shift_z: usize,
    },
    Add {
        left: usize,
        right: usize,
    },
    /// Selected scalar MulSampler semantics: left +/-0 returns +0 without
    /// visiting right. This is not the constant-multiply compiler specialization.
    Multiply {
        left: usize,
        right: usize,
    },
    /// f32 selected leaky-ReLU: input>0 unchanged; otherwise input*.5.
    HalfNegative {
        input: usize,
    },
    /// Selected quarter-negative leaky-ReLU, with binary32 rounding.
    QuarterNegative {
        input: usize,
    },
    /// Selected ConstMulSampler. Always evaluates input and multiplies, including
    /// either zero sign; never uses general Multiply's left-zero shortcut.
    ConstantMultiply {
        input: usize,
        factor: f32,
    },
    /// An immutable, seed-checked separately owned accepted scalar Base3D.
    NormalOverworldBase3d,
    /// Only the private, single-leaf normal-underground owner can bind this.
    /// Its fixed component evaluations share one aggregate remaining budget.
    NormalOverworldUnderground,
    /// Closed normal cave choice, available only in the exact slide entry.
    NormalOverworldCaves,
    /// Selected ConstFirstSampler: alpha0 skips second, alpha1 returns it
    /// exactly; other alpha values use ordered f32 first+alpha*(second-first).
    ConstFirstLerp {
        alpha: usize,
        first: f32,
        second: usize,
    },
    Abs {
        input: usize,
    },
    /// Ordered selected Mth.cube: (x*x)*x, preserving signed zero.
    Cube {
        input: usize,
    },
    /// Asserted MinSampler contract, not universal min for unproved bounds.
    /// Canonical fixed owners derive right_minimum from the same noise plans.
    /// At left<=right_minimum return left (including its zero sign) unchanged.
    MinWithRightLowerBound {
        left: usize,
        right: usize,
        right_minimum: f32,
    },
    /// Asserted MaxSampler contract, not universal max for unproved bounds.
    /// At left>=right_maximum return left; otherwise use Java's zero tie.
    MaxWithRightUpperBound {
        left: usize,
        right: usize,
        right_maximum: f32,
    },
    /// Selected 3D spaghetti rarity intervals, scaled noise then abs. This is
    /// not arbitrary interval selection or the distinct 2D rarity mapping.
    Spaghetti3dRarityNoise {
        key: ResourceKey,
        input: usize,
    },
    /// Distinct selected 2D thresholds; shares the original sampling tail.
    Spaghetti2dRarityNoise {
        key: ResourceKey,
        input: usize,
    },
    Clamp {
        input: usize,
        minimum: f32,
        maximum: f32,
    },
    /// Selected normal-Overworld peaks-and-valleys formula. Its final ordinary
    /// constant multiply preserves -0, unlike the general Multiply node.
    RidgesFolded {
        input: usize,
    },
    /// Fixed normal, unblended terrain offset. Coordinates are sampled lazily
    /// by the immutable selected spline, not eagerly materialized as a triple.
    NormalTerrainOffset {
        continents: usize,
        erosion: usize,
        ridges_folded: usize,
    },
    /// Fixed normal, unblended Factor; raw and folded ridges are distinct.
    NormalTerrainFactor {
        continents: usize,
        erosion: usize,
        raw_ridges: usize,
        ridges_folded: usize,
    },
    /// Fixed unscaled spline, before multiplication by half-negative JAGGED.
    NormalUnscaledJaggedness {
        continents: usize,
        erosion: usize,
        raw_ridges: usize,
        ridges_folded: usize,
    },
    RangeChoice {
        input: usize,
        minimum: f32,
        maximum: f32,
        when_in: usize,
        when_out: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DensityError {
    NodeLimit,
    EmptyProgram,
    InvalidRoot,
    ForwardReference { node: usize, child: usize },
    InvalidParameter { node: usize },
    AllocationCapacity,
    NodeVisitLimit,
    NonFinite { node: usize },
    State(StateError),
    Noise(NormalNoiseError),
    Base3dOwnerRequired,
    UndergroundOwnerRequired,
    CavesOwnerRequired,
    Base3d(Base3dError),
    TerrainSplineBuild(TerrainBuildError),
    TerrainSplineInvariant,
    TerrainSplineVisitLimit,
    TerrainSplineDepthLimit,
}

#[derive(Debug)]
pub struct DensityProgram {
    nodes: Vec<DensityNode>,
    root: usize,
    requires_fixed_context: bool,
    requires_caves_context: bool,
    noise_declarations: usize,
    terrain_offset: Option<NormalTerrainOffsetSpline>,
    terrain_factor: Option<NormalTerrainShapeSpline>,
    terrain_jaggedness: Option<NormalTerrainShapeSpline>,
}

impl DensityProgram {
    /// Every child precedes its parent. This bounds depth by64 and refuses
    /// cycles without recursion or a separate mutable graph owner at admission.
    pub fn new(nodes: &[DensityNode], root: usize) -> Result<Self, DensityError> {
        if nodes.len() > MAX_DENSITY_NODES {
            return Err(DensityError::NodeLimit);
        }
        if nodes.is_empty() {
            return Err(DensityError::EmptyProgram);
        }
        if root >= nodes.len() {
            return Err(DensityError::InvalidRoot);
        }
        let mut requires_fixed_context = false;
        let mut requires_caves_context = false;
        let mut noise_declarations = 0;
        for (index, node) in nodes.iter().copied().enumerate() {
            requires_fixed_context |= matches!(
                node,
                DensityNode::NormalOverworldUnderground | DensityNode::NormalOverworldCaves
            );
            requires_caves_context |= matches!(node, DensityNode::NormalOverworldCaves);
            noise_declarations += usize::from(matches!(
                node,
                DensityNode::Noise { .. }
                    | DensityNode::ShiftedXzNoise { .. }
                    | DensityNode::ShiftA { .. }
                    | DensityNode::ShiftB { .. }
                    | DensityNode::Spaghetti3dRarityNoise { .. }
                    | DensityNode::Spaghetti2dRarityNoise { .. }
            ));
            let child = |value| {
                if value < index {
                    Ok(())
                } else {
                    Err(DensityError::ForwardReference {
                        node: index,
                        child: value,
                    })
                }
            };
            let valid = match node {
                DensityNode::Constant(value) => value.is_finite(),
                DensityNode::YGradient {
                    from_y,
                    to_y,
                    from_value,
                    to_value,
                } => {
                    from_y != to_y
                        && from_value.is_finite()
                        && to_value.is_finite()
                        && ((to_value - from_value) / to_y.wrapping_sub(from_y) as f32).is_finite()
                }
                DensityNode::Noise {
                    xz_scale, y_scale, ..
                } => xz_scale.is_finite() && y_scale.is_finite(),
                DensityNode::ShiftA { .. }
                | DensityNode::ShiftB { .. }
                | DensityNode::NormalOverworldBase3d
                | DensityNode::NormalOverworldUnderground => true,
                DensityNode::NormalOverworldCaves => true,
                DensityNode::ConstFirstLerp {
                    alpha,
                    first,
                    second,
                } => {
                    child(alpha)?;
                    child(second)?;
                    first.is_finite()
                }
                DensityNode::ShiftedXzNoise {
                    xz_scale,
                    y_scale,
                    shift_x,
                    shift_z,
                    ..
                } => {
                    child(shift_x)?;
                    child(shift_z)?;
                    xz_scale.is_finite() && y_scale.is_finite()
                }
                DensityNode::Add { left, right } | DensityNode::Multiply { left, right } => {
                    child(left)?;
                    child(right)?;
                    true
                }
                DensityNode::Clamp {
                    input,
                    minimum,
                    maximum,
                } => {
                    child(input)?;
                    minimum.is_finite() && maximum.is_finite() && minimum <= maximum
                }
                DensityNode::MinWithRightLowerBound {
                    left,
                    right,
                    right_minimum,
                } => {
                    child(left)?;
                    child(right)?;
                    right_minimum.is_finite()
                }
                DensityNode::MaxWithRightUpperBound {
                    left,
                    right,
                    right_maximum,
                } => {
                    child(left)?;
                    child(right)?;
                    right_maximum.is_finite()
                }
                DensityNode::Spaghetti3dRarityNoise { input, .. }
                | DensityNode::Spaghetti2dRarityNoise { input, .. }
                | DensityNode::Abs { input }
                | DensityNode::Cube { input } => {
                    child(input)?;
                    true
                }
                DensityNode::ConstantMultiply { input, factor } => {
                    child(input)?;
                    factor.is_finite()
                }
                DensityNode::RidgesFolded { input }
                | DensityNode::HalfNegative { input }
                | DensityNode::QuarterNegative { input } => {
                    child(input)?;
                    true
                }
                DensityNode::NormalTerrainOffset {
                    continents,
                    erosion,
                    ridges_folded,
                } => {
                    child(continents)?;
                    child(erosion)?;
                    child(ridges_folded)?;
                    true
                }
                DensityNode::NormalTerrainFactor {
                    continents,
                    erosion,
                    raw_ridges,
                    ridges_folded,
                }
                | DensityNode::NormalUnscaledJaggedness {
                    continents,
                    erosion,
                    raw_ridges,
                    ridges_folded,
                } => {
                    child(continents)?;
                    child(erosion)?;
                    child(raw_ridges)?;
                    child(ridges_folded)?;
                    true
                }
                DensityNode::RangeChoice {
                    input,
                    minimum,
                    maximum,
                    when_in,
                    when_out,
                } => {
                    child(input)?;
                    child(when_in)?;
                    child(when_out)?;
                    minimum.is_finite() && maximum.is_finite() && minimum <= maximum
                }
            };
            if !valid {
                return Err(DensityError::InvalidParameter { node: index });
            }
        }
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(nodes.len())
            .map_err(|_| DensityError::AllocationCapacity)?;
        owned.extend_from_slice(nodes);
        let terrain_offset = if nodes
            .iter()
            .any(|node| matches!(node, DensityNode::NormalTerrainOffset { .. }))
        {
            Some(NormalTerrainOffsetSpline::new().map_err(DensityError::TerrainSplineBuild)?)
        } else {
            None
        };
        let terrain_factor = if nodes
            .iter()
            .any(|n| matches!(n, DensityNode::NormalTerrainFactor { .. }))
        {
            Some(
                NormalTerrainShapeSpline::new(NormalTerrainShapeKind::Factor)
                    .map_err(DensityError::TerrainSplineBuild)?,
            )
        } else {
            None
        };
        let terrain_jaggedness = if nodes
            .iter()
            .any(|n| matches!(n, DensityNode::NormalUnscaledJaggedness { .. }))
        {
            Some(
                NormalTerrainShapeSpline::new(NormalTerrainShapeKind::UnscaledJaggedness)
                    .map_err(DensityError::TerrainSplineBuild)?,
            )
        } else {
            None
        };
        Ok(Self {
            nodes: owned,
            root,
            requires_fixed_context,
            requires_caves_context,
            noise_declarations,
            terrain_offset,
            terrain_factor,
            terrain_jaggedness,
        })
    }

    /// Explicitly binds every supplied noise node in declaration order. Existing
    /// per-key cache transactions and credit consumption are unchanged; this is
    /// not a transaction spanning several independent cache constructions.
    pub fn bind<'a>(
        &'a self,
        state: &'a mut WorldRandomState,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'a>, DensityError> {
        self.bind_internal(state, None, None, None, credits)
    }

    /// No Base3D construction or replacement occurs here. A mismatched seed or
    /// missing required owner refuses before any declared noise key is charged.
    pub fn bind_with_base3d<'a>(
        &'a self,
        state: &'a mut WorldRandomState,
        base3d: &'a NormalOverworldBase3d,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'a>, DensityError> {
        self.bind_internal(state, Some(base3d), None, None, credits)
    }

    // Constant-time cached preflight; no new per-bind declaration scan.
    pub(crate) fn fixed_binding_shape(&self) -> (bool, usize, usize) {
        (
            self.requires_fixed_context,
            self.nodes.len(),
            self.noise_declarations,
        )
    }
    pub(crate) fn bind_fixed_underground<'a>(
        &'a self,
        state: &'a mut WorldRandomState,
        base3d: &'a NormalOverworldBase3d,
        components: &'a FixedUndergroundComponents,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'a>, DensityError> {
        if self.nodes.len() != 1
            || self.root != 0
            || !matches!(self.nodes[0], DensityNode::NormalOverworldUnderground)
        {
            return Err(DensityError::InvalidParameter { node: 0 });
        }
        if base3d.seed() != state.seed() {
            return Err(DensityError::Base3d(Base3dError::SeedMismatch));
        }
        components.bind_all(state, base3d, credits)?;
        self.bind_internal(state, Some(base3d), Some(components), None, credits)
    }

    pub(crate) fn bind_fixed_caves<'a>(
        &'a self,
        state: &'a mut WorldRandomState,
        base: &'a NormalOverworldBase3d,
        components: &'a FixedCavesComponents,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'a>, DensityError> {
        if self.root != 4
            || self.nodes.as_slice() != crate::overworld_caves::slid_caves_nodes().as_slice()
        {
            return Err(DensityError::InvalidParameter { node: 0 });
        }
        if base.seed() != state.seed() {
            return Err(DensityError::Base3d(Base3dError::SeedMismatch));
        }
        components.bind_all(state, base, credits)?;
        self.bind_internal(state, Some(base), None, Some(components), credits)
    }

    fn bind_internal<'a>(
        &'a self,
        state: &'a mut WorldRandomState,
        base3d: Option<&'a NormalOverworldBase3d>,
        fixed_context: Option<&'a FixedUndergroundComponents>,
        caves_context: Option<&'a FixedCavesComponents>,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'a>, DensityError> {
        if self.requires_fixed_context && fixed_context.is_none() && caves_context.is_none() {
            return Err(if self.requires_caves_context {
                DensityError::CavesOwnerRequired
            } else {
                DensityError::UndergroundOwnerRequired
            });
        }
        if let Some(owner) = base3d {
            if owner.seed() != state.seed() {
                return Err(DensityError::Base3d(Base3dError::SeedMismatch));
            }
        } else if self
            .nodes
            .iter()
            .any(|node| matches!(node, DensityNode::NormalOverworldBase3d))
        {
            return Err(DensityError::Base3dOwnerRequired);
        }
        for node in &self.nodes {
            if let DensityNode::Noise { key, .. }
            | DensityNode::ShiftedXzNoise { key, .. }
            | DensityNode::ShiftA { key }
            | DensityNode::ShiftB { key }
            | DensityNode::Spaghetti3dRarityNoise { key, .. }
            | DensityNode::Spaghetti2dRarityNoise { key, .. } = node
            {
                state.noise(*key, credits).map_err(DensityError::State)?;
            }
        }
        Ok(BoundDensityProgram {
            program: self,
            state,
            base3d,
            fixed_context,
            caves_context,
        })
    }
}

/// Exclusive state borrow prevents definitions/cache ownership changing after
/// binding. Samples use only zero-cost cache hits and no caller construction
/// credits. Point-local memoization visits each selected node at most once.
#[derive(Debug)]
pub struct BoundDensityProgram<'a> {
    program: &'a DensityProgram,
    state: &'a mut WorldRandomState,
    base3d: Option<&'a NormalOverworldBase3d>,
    fixed_context: Option<&'a FixedUndergroundComponents>,
    caves_context: Option<&'a FixedCavesComponents>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DensitySample {
    pub value: f32,
    pub node_visits: usize,
}

impl BoundDensityProgram<'_> {
    pub fn seed(&self) -> i64 {
        self.state.seed()
    }

    pub fn sample(
        &mut self,
        point: [i32; 3],
        maximum_node_visits: usize,
    ) -> Result<DensitySample, DensityError> {
        let mut memo = [None; MAX_DENSITY_NODES];
        let mut remaining = maximum_node_visits;
        let value = self.evaluate(self.program.root, point, &mut memo, &mut remaining)?;
        Ok(DensitySample {
            value,
            node_visits: maximum_node_visits - remaining,
        })
    }

    /// Private fixed-component entry. The caller owns the same-point memo and
    /// passes the original remaining budget; neither is reset here. Components
    /// cannot themselves contain a context leaf or recursively enter this path.
    pub(crate) fn sample_fixed_component(
        &mut self,
        point: [i32; 3],
        memo: &mut [Option<f32>; MAX_DENSITY_NODES],
        remaining: &mut usize,
    ) -> Result<f32, DensityError> {
        if self.fixed_context.is_some()
            || self.caves_context.is_some()
            || self.program.requires_fixed_context
        {
            return Err(DensityError::UndergroundOwnerRequired);
        }
        self.evaluate(self.program.root, point, memo, remaining)
    }

    fn evaluate(
        &mut self,
        index: usize,
        point: [i32; 3],
        memo: &mut [Option<f32>; MAX_DENSITY_NODES],
        remaining: &mut usize,
    ) -> Result<f32, DensityError> {
        if let Some(value) = memo[index] {
            return Ok(value);
        }
        if *remaining == 0 {
            return Err(DensityError::NodeVisitLimit);
        }
        *remaining -= 1;
        let value = match self.program.nodes[index] {
            DensityNode::Constant(value) => value,
            DensityNode::YGradient {
                from_y,
                to_y,
                from_value,
                to_value,
            } => {
                let factor = (to_value - from_value) / to_y.wrapping_sub(from_y) as f32;
                let relative = point[1]
                    .clamp(from_y.min(to_y), from_y.max(to_y))
                    .wrapping_sub(from_y);
                let scaled = relative as f32 * factor;
                from_value + scaled
            }
            DensityNode::Noise {
                key,
                xz_scale,
                y_scale,
            } => {
                let mut zero = WorkCredits {
                    resource_hashes: 0,
                    construction: ConstructionCredits {
                        parent_draws: 0,
                        child_draws: 0,
                        named_hashes: 0,
                    },
                };
                self.state
                    .noise(key, &mut zero)
                    .map_err(DensityError::State)?
                    .sampler
                    .sample([
                        f64::from(point[0]) * xz_scale,
                        f64::from(point[1]) * y_scale,
                        f64::from(point[2]) * xz_scale,
                    ])
                    .map_err(DensityError::Noise)?
            }
            DensityNode::ShiftA { key } | DensityNode::ShiftB { key } => {
                let coordinates = if matches!(self.program.nodes[index], DensityNode::ShiftA { .. })
                {
                    [f64::from(point[0]) * 0.25, 0.0, f64::from(point[2]) * 0.25]
                } else {
                    [f64::from(point[2]) * 0.25, f64::from(point[0]) * 0.25, 0.0]
                };
                let mut zero = WorkCredits {
                    resource_hashes: 0,
                    construction: ConstructionCredits {
                        parent_draws: 0,
                        child_draws: 0,
                        named_hashes: 0,
                    },
                };
                let value = self
                    .state
                    .noise(key, &mut zero)
                    .map_err(DensityError::State)?
                    .sampler
                    .sample(coordinates)
                    .map_err(DensityError::Noise)?;
                value * 4.0_f32
            }
            DensityNode::ShiftedXzNoise {
                key,
                xz_scale,
                y_scale,
                shift_x,
                shift_z,
            } => {
                let offset_x = self.evaluate(shift_x, point, memo, remaining)?;
                let noise_x = f64::from(point[0]) * xz_scale + f64::from(offset_x);
                let noise_y = f64::from(point[1]) * y_scale;
                let offset_z = self.evaluate(shift_z, point, memo, remaining)?;
                let noise_z = f64::from(point[2]) * xz_scale + f64::from(offset_z);
                let mut zero = WorkCredits {
                    resource_hashes: 0,
                    construction: ConstructionCredits {
                        parent_draws: 0,
                        child_draws: 0,
                        named_hashes: 0,
                    },
                };
                self.state
                    .noise(key, &mut zero)
                    .map_err(DensityError::State)?
                    .sampler
                    .sample([noise_x, noise_y, noise_z])
                    .map_err(DensityError::Noise)?
            }
            DensityNode::Add { left, right } => {
                let a = self.evaluate(left, point, memo, remaining)?;
                let b = self.evaluate(right, point, memo, remaining)?;
                a + b
            }
            DensityNode::Multiply { left, right } => {
                let a = self.evaluate(left, point, memo, remaining)?;
                if a == 0.0 {
                    0.0
                } else {
                    a * self.evaluate(right, point, memo, remaining)?
                }
            }
            DensityNode::HalfNegative { input } => {
                let value = self.evaluate(input, point, memo, remaining)?;
                if value > 0.0 { value } else { value * 0.5_f32 }
            }
            DensityNode::QuarterNegative { input } => {
                let value = self.evaluate(input, point, memo, remaining)?;
                if value > 0.0 { value } else { value * 0.25_f32 }
            }
            DensityNode::ConstantMultiply { input, factor } => {
                self.evaluate(input, point, memo, remaining)? * factor
            }
            DensityNode::ConstFirstLerp {
                alpha,
                first,
                second,
            } => {
                let alpha = self.evaluate(alpha, point, memo, remaining)?;
                if alpha == 0.0 {
                    first
                } else if alpha == 1.0 {
                    self.evaluate(second, point, memo, remaining)?
                } else {
                    first + alpha * (self.evaluate(second, point, memo, remaining)? - first)
                }
            }
            DensityNode::NormalOverworldCaves => {
                self.caves_context
                    .ok_or(DensityError::CavesOwnerRequired)?
                    .sample(
                        point,
                        self.state,
                        self.base3d.ok_or(DensityError::Base3dOwnerRequired)?,
                        remaining,
                    )?
                    .value
            }
            DensityNode::NormalOverworldUnderground => {
                self.fixed_context
                    .ok_or(DensityError::UndergroundOwnerRequired)?
                    .sample(
                        point,
                        self.state,
                        self.base3d.ok_or(DensityError::Base3dOwnerRequired)?,
                        remaining,
                    )?
                    .value
            }
            DensityNode::NormalOverworldBase3d => {
                // Node visits and layer samples are distinct work units. Each
                // Base3D visit has this fixed <=40-layer bound; all programs have
                // <=64 nodes, and the selected sloped-cheese graph has one Base3D.
                self.base3d
                    .ok_or(DensityError::Base3dOwnerRequired)?
                    .sampler()
                    .sample_scalar(point, BASE3D_LAYERS)
                    .map_err(DensityError::Base3d)?
                    .value
            }
            DensityNode::Abs { input } => self.evaluate(input, point, memo, remaining)?.abs(),
            DensityNode::Cube { input } => {
                let value = self.evaluate(input, point, memo, remaining)?;
                value * value * value
            }
            DensityNode::MinWithRightLowerBound {
                left,
                right,
                right_minimum,
            } => {
                let a = self.evaluate(left, point, memo, remaining)?;
                if a <= right_minimum {
                    a
                } else {
                    let b = self.evaluate(right, point, memo, remaining)?;
                    if a == 0.0 && b == 0.0 {
                        f32::from_bits(a.to_bits() | b.to_bits())
                    } else if a < b {
                        a
                    } else {
                        b
                    }
                }
            }
            DensityNode::MaxWithRightUpperBound {
                left,
                right,
                right_maximum,
            } => {
                let a = self.evaluate(left, point, memo, remaining)?;
                if a >= right_maximum {
                    a
                } else {
                    let b = self.evaluate(right, point, memo, remaining)?;
                    if a == 0.0 && b == 0.0 {
                        f32::from_bits(a.to_bits() & b.to_bits())
                    } else if a > b {
                        a
                    } else {
                        b
                    }
                }
            }
            DensityNode::Spaghetti3dRarityNoise { key, input }
            | DensityNode::Spaghetti2dRarityNoise { key, input } => {
                let selector = self.evaluate(input, point, memo, remaining)?;
                let rarity = match self.program.nodes[index] {
                    DensityNode::Spaghetti2dRarityNoise { .. } => {
                        if selector < -0.75 {
                            0.5_f32
                        } else if selector < -0.5 {
                            0.75
                        } else if selector < 0.5 {
                            1.0
                        } else if selector < 0.75 {
                            2.0
                        } else {
                            3.0
                        }
                    }
                    _ => {
                        if selector < -0.5 {
                            0.75_f32
                        } else if selector < 0.0 {
                            1.0
                        } else if selector < 0.5 {
                            1.5
                        } else {
                            2.0
                        }
                    }
                };
                let scale = 1.0_f64 / f64::from(rarity);
                let mut zero = WorkCredits {
                    resource_hashes: 0,
                    construction: ConstructionCredits {
                        parent_draws: 0,
                        child_draws: 0,
                        named_hashes: 0,
                    },
                };
                let value = self
                    .state
                    .noise(key, &mut zero)
                    .map_err(DensityError::State)?
                    .sampler
                    .sample(point.map(|v| f64::from(v) * scale))
                    .map_err(DensityError::Noise)?;
                (value * rarity).abs()
            }
            DensityNode::Clamp {
                input,
                minimum,
                maximum,
            } => scalar_clamp(
                self.evaluate(input, point, memo, remaining)?,
                minimum,
                maximum,
            ),
            DensityNode::RidgesFolded { input } => {
                let ridge = self.evaluate(input, point, memo, remaining)?;
                let magnitude = ridge.abs();
                let shifted = magnitude + (-0.6666667_f32);
                let folded_magnitude = shifted.abs();
                let centered = folded_magnitude + (-0.33333334_f32);
                centered * (-3.0_f32)
            }
            DensityNode::NormalTerrainOffset {
                continents,
                erosion,
                ridges_folded,
            } => {
                let program = self.program;
                let spline = program
                    .terrain_offset
                    .as_ref()
                    .ok_or(DensityError::TerrainSplineInvariant)?;
                let sample = spline
                    .sample(
                        |coordinate| {
                            let child = match coordinate {
                                TerrainCoordinate::Continents => continents,
                                TerrainCoordinate::Erosion => erosion,
                                TerrainCoordinate::RidgesFolded => ridges_folded,
                            };
                            self.evaluate(child, point, memo, remaining)
                        },
                        MAX_TERRAIN_VISITS,
                    )
                    .map_err(|error| match error {
                        TerrainSampleError::Coordinate(error) => error,
                        TerrainSampleError::VisitLimit => DensityError::TerrainSplineVisitLimit,
                        TerrainSampleError::DepthLimit => DensityError::TerrainSplineDepthLimit,
                        TerrainSampleError::NonFinite => DensityError::NonFinite { node: index },
                    })?;
                unblended_offset(sample.value)
            }
            DensityNode::NormalTerrainFactor {
                continents,
                erosion,
                raw_ridges,
                ridges_folded,
            }
            | DensityNode::NormalUnscaledJaggedness {
                continents,
                erosion,
                raw_ridges,
                ridges_folded,
            } => {
                let program = self.program;
                let spline = if matches!(
                    program.nodes[index],
                    DensityNode::NormalTerrainFactor { .. }
                ) {
                    program.terrain_factor.as_ref()
                } else {
                    program.terrain_jaggedness.as_ref()
                }
                .ok_or(DensityError::TerrainSplineInvariant)?;
                spline
                    .sample_with(
                        |axis| {
                            let child = match axis {
                                SplineAxis::Continents => continents,
                                SplineAxis::Erosion => erosion,
                                SplineAxis::RawRidges => raw_ridges,
                                SplineAxis::RidgesFolded => ridges_folded,
                            };
                            self.evaluate(child, point, memo, remaining)
                        },
                        MAX_SHAPE_VISITS,
                    )
                    .map_err(|error| match error {
                        TerrainSampleError::Coordinate(error) => error,
                        TerrainSampleError::VisitLimit => DensityError::TerrainSplineVisitLimit,
                        TerrainSampleError::DepthLimit => DensityError::TerrainSplineDepthLimit,
                        TerrainSampleError::NonFinite => DensityError::NonFinite { node: index },
                    })?
                    .value
            }
            DensityNode::RangeChoice {
                input,
                minimum,
                maximum,
                when_in,
                when_out,
            } => {
                let value = self.evaluate(input, point, memo, remaining)?;
                let branch = if value >= minimum && value < maximum {
                    when_in
                } else {
                    when_out
                };
                self.evaluate(branch, point, memo, remaining)?
            }
        };
        if !value.is_finite() {
            return Err(DensityError::NonFinite { node: index });
        }
        memo[index] = Some(value);
        Ok(value)
    }
}

pub(crate) type NativeSplineTables<'a> = (
    &'a NormalTerrainOffsetSpline,
    &'a NormalTerrainShapeSpline,
    &'a NormalTerrainShapeSpline,
);
impl DensityProgram {
    /// The canonical declarations already own these immutable original tables.
    pub(crate) fn native_spline_tables(&self) -> Option<NativeSplineTables<'_>> {
        Some((
            self.terrain_offset.as_ref()?,
            self.terrain_factor.as_ref()?,
            self.terrain_jaggedness.as_ref()?,
        ))
    }
}
