//! MC 26.3 (`70d65961`) compiled `DensityFunction` AST, arena, optimizer,
//! and evaluator supporting all 33 op types and all 55 named `density_function` graphs.

mod terrain;
pub(crate) use terrain::TerrainEdges;

use std::collections::BTreeMap;

use crate::vanilla_noise_defs::{
    BlendedNoiseSampler, NoiseBuildError, NoiseKey, NormalNoiseSampler, SimplexNoise,
    VanillaRandomState,
};

// ---------------------------------------------------------------------------
// Core Geometry, Enums, Errors & Context Hooks
// ---------------------------------------------------------------------------

pub const AXIS_X: u8 = 1;
pub const AXIS_Y: u8 = 2;
pub const AXIS_Z: u8 = 4;
pub const ALL_AXES: u8 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    #[inline]
    pub const fn bit(self) -> u8 {
        match self {
            Self::X => AXIS_X,
            Self::Y => AXIS_Y,
            Self::Z => AXIS_Z,
        }
    }

    #[inline]
    pub const fn choose(self, x: i32, y: i32, z: i32) -> i32 {
        match self {
            Self::X => x,
            Self::Y => y,
            Self::Z => z,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TilingMode {
    ClampToEdge,
    Repeat,
    MirroredRepeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DistanceMetric {
    Euclidean,
    EuclideanSquared,
    Manhattan,
    Chebyshev,
}

impl DistanceMetric {
    #[inline]
    pub fn compute(self, dx: f32, dy: f32, dz: f32) -> f32 {
        match self {
            Self::Euclidean => (dx * dx + dy * dy + dz * dz).sqrt(),
            Self::EuclideanSquared => dx * dx + dy * dy + dz * dz,
            Self::Manhattan => dx.abs() + dy.abs() + dz.abs(),
            Self::Chebyshev => dx.abs().max(dy.abs()).max(dz.abs()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnaryOp {
    Abs,
    Square,
    Cube,
    HalfNegative,
    QuarterNegative,
    Negate,
    Squeeze,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DensityError {
    InvalidRoot,
    InvalidChildIndex,
    InvalidSplineIndex,
    InvalidThresholdCount,
    ZeroGradientRange,
    CyclicGraph,
    MissingNoise,
    NoiseBuild(NoiseBuildError),
    BufferSizeMismatch,
}

impl From<NoiseBuildError> for DensityError {
    fn from(value: NoiseBuildError) -> Self {
        Self::NoiseBuild(value)
    }
}

/// Optional external field hooks (`Beardifier`, `Blender`) for `SamplerContext`.
pub trait DensityFieldHook {
    /// Only skip sampling when a hook explicitly guarantees a zero field.
    fn has_beardifier(&self) -> bool {
        true
    }
    /// Inclusive vertical support of the structure field. Unknown hooks
    /// keep the full height. A narrower range guarantees zero outside it.
    fn beardifier_bounds(&self) -> (i32, i32) {
        (i32::MIN, i32::MAX)
    }
    fn beardifier(&self, _x: i32, _y: i32, _z: i32) -> f32 {
        0.0
    }
    /// Consecutive Y values for one structure column, lowest first.
    /// Arbitrary hooks keep their exact scalar sample order.
    fn beardifier_column(&self, x: i32, mut y: i32, z: i32, out: &mut [f32]) {
        for sample in out {
            *sample = self.beardifier(x, y, z);
            y = y.saturating_add(1);
        }
    }
    fn blend_alpha(&self, _x: i32, _z: i32) -> f32 {
        1.0
    }
    fn blend_offset(&self, _x: i32, _z: i32) -> f32 {
        0.0
    }
    fn blend_density(&self, _x: i32, _y: i32, _z: i32, density: f32) -> f32 {
        density
    }
    fn has_blender(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NoopFieldHook;

impl DensityFieldHook for NoopFieldHook {
    fn has_beardifier(&self) -> bool {
        false
    }
}

/// Y-fast sampling volume matching `DensityVolume.java` (`70d65961`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DensityVolume {
    pub size_x: usize,
    pub size_y: usize,
    pub size_z: usize,
    pub min_x: i32,
    pub min_y: i32,
    pub min_z: i32,
    pub step_x: i32,
    pub step_y: i32,
    pub step_z: i32,
}

impl DensityVolume {
    #[inline]
    pub const fn block_grid(
        size_x: usize,
        size_y: usize,
        size_z: usize,
        min_x: i32,
        min_y: i32,
        min_z: i32,
    ) -> Self {
        Self {
            size_x,
            size_y,
            size_z,
            min_x,
            min_y,
            min_z,
            step_x: 1,
            step_y: 1,
            step_z: 1,
        }
    }

    #[inline]
    pub const fn size(&self) -> usize {
        self.size_x * self.size_y * self.size_z
    }

    #[inline]
    pub const fn index_unchecked(&self, ix: usize, iy: usize, iz: usize) -> usize {
        iy + (ix + iz * self.size_x) * self.size_y
    }

    #[inline]
    pub const fn block_x(&self, ix: usize) -> i32 {
        self.min_x + (ix as i32) * self.step_x
    }

    #[inline]
    pub const fn block_y(&self, iy: usize) -> i32 {
        self.min_y + (iy as i32) * self.step_y
    }

    #[inline]
    pub const fn block_z(&self, iz: usize) -> i32 {
        self.min_z + (iz as i32) * self.step_z
    }

    #[inline]
    pub const fn max_block_x(&self) -> i32 {
        self.min_x + (self.size_x as i32) * self.step_x - 1
    }

    #[inline]
    pub const fn max_block_y(&self) -> i32 {
        self.min_y + (self.size_y as i32) * self.step_y - 1
    }

    #[inline]
    pub const fn max_block_z(&self) -> i32 {
        self.min_z + (self.size_z as i32) * self.step_z - 1
    }

    pub fn index_of_block(&self, bx: i32, by: i32, bz: i32) -> Option<usize> {
        let rx = bx - self.min_x;
        let ry = by - self.min_y;
        let rz = bz - self.min_z;
        if rx < 0 || ry < 0 || rz < 0 {
            return None;
        }
        let span_x = (self.size_x as i32) * self.step_x;
        let span_y = (self.size_y as i32) * self.step_y;
        let span_z = (self.size_z as i32) * self.step_z;
        if rx >= span_x || ry >= span_y || rz >= span_z {
            return None;
        }
        if self.step_x == 1 && self.step_y == 1 && self.step_z == 1 {
            return Some(self.index_unchecked(rx as usize, ry as usize, rz as usize));
        }
        if rx.rem_euclid(self.step_x) == 0
            && ry.rem_euclid(self.step_y) == 0
            && rz.rem_euclid(self.step_z) == 0
        {
            return Some(self.index_unchecked(
                rx.div_euclid(self.step_x) as usize,
                ry.div_euclid(self.step_y) as usize,
                rz.div_euclid(self.step_z) as usize,
            ));
        }
        None
    }
}

#[derive(Debug, Clone, Default)]
struct CacheCell {
    volume: Option<DensityVolume>,
    buffer: Vec<f32>,
    value_key: Option<[i32; 3]>,
    value: f32,
}

pub struct SamplerContext<'a> {
    enable_caches: bool,
    cache_cells: Vec<CacheCell>,
    buffer_pool: Vec<Vec<f32>>,
    hook: &'a dyn DensityFieldHook,
}

impl<'a> SamplerContext<'a> {
    pub(crate) fn has_blender(&self) -> bool {
        self.hook.has_blender()
    }

    pub fn uncached() -> Self {
        static NOOP: NoopFieldHook = NoopFieldHook;
        Self {
            enable_caches: false,
            cache_cells: Vec::new(),
            buffer_pool: Vec::new(),
            hook: &NOOP,
        }
    }

    pub fn cached() -> Self {
        static NOOP: NoopFieldHook = NoopFieldHook;
        Self {
            enable_caches: true,
            cache_cells: Vec::new(),
            buffer_pool: Vec::new(),
            hook: &NOOP,
        }
    }

    pub fn with_hook(enable_caches: bool, hook: &'a dyn DensityFieldHook) -> Self {
        Self {
            enable_caches,
            cache_cells: Vec::new(),
            buffer_pool: Vec::new(),
            hook,
        }
    }

    pub fn clear_caches(&mut self) {
        for cell in &mut self.cache_cells {
            cell.volume = None;
            cell.value_key = None;
        }
    }

    fn acquire_buffer(&mut self, len: usize) -> Vec<f32> {
        let mut buf = self.buffer_pool.pop().unwrap_or_default();
        buf.resize(len, 0.0);
        buf
    }

    fn release_buffer(&mut self, buf: Vec<f32>) {
        if self.buffer_pool.len() < 64 {
            self.buffer_pool.push(buf);
        }
    }
}

// ---------------------------------------------------------------------------
// Static & Custom AST Definitions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct StaticSplinePoint {
    pub location: f32,
    pub value: u16,
    pub derivative: f32,
}

#[derive(Debug, Clone, Copy)]
pub enum StaticSplineNode {
    Constant(f32),
    Multipoint {
        coordinate: u16,
        points_start: u16,
        points_len: u16,
    },
}

#[derive(Debug, Clone, Copy)]
pub enum StaticDfNode {
    Constant(f32),
    Ref(DensityGraphId),
    Unary {
        op: UnaryOp,
        input: u16,
    },
    Binary {
        op: BinaryOp,
        left: u16,
        right: u16,
    },
    Clamp {
        input: u16,
        min: f32,
        max: f32,
    },
    Lerp {
        alpha: u16,
        first: u16,
        second: u16,
    },
    RangeChoice {
        input: u16,
        min_inclusive: f32,
        max_exclusive: f32,
        when_in_range: u16,
        when_out_of_range: u16,
    },
    IntervalSelect {
        input: u16,
        thresholds_start: u16,
        thresholds_len: u16,
        functions_start: u16,
        functions_len: u16,
    },
    Gradient {
        axis: Axis,
        tiling: TilingMode,
        from_coord: i32,
        to_coord: i32,
        from_value: f32,
        to_value: f32,
    },
    Noise {
        noise: NoiseKey,
        xz_scale: f64,
        y_scale: f64,
        shift_x: u16,
        shift_y: u16,
        shift_z: u16,
    },
    ShiftA(NoiseKey),
    ShiftB(NoiseKey),
    OldBlendedNoise {
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    },
    EndOuterIslands,
    DistanceToPoint {
        point: [i32; 3],
        metric: DistanceMetric,
    },
    FindTopSurface {
        density: u16,
        upper_bound: u16,
        lower_bound: i32,
        cell_height: i32,
    },
    Slice {
        axis: Axis,
        coordinate: i32,
        input: u16,
    },
    Spline(u16),
    Cache(u16),
    Interpolated {
        input: u16,
        cell_size_xz: i32,
        cell_size_y: i32,
    },
    BlendAlpha,
    BlendOffset,
    BlendDensity(u16),
    Beardifier,
}

#[derive(Debug, Clone, Copy)]
pub struct DfAstView<'a> {
    pub nodes: &'a [StaticDfNode],
    pub splines: &'a [StaticSplineNode],
    pub spline_points: &'a [StaticSplinePoint],
    pub thresholds: &'a [f32],
    pub children: &'a [u16],
}

/// Builder for custom `DensityFunction` ASTs across all 33 MC 26.3 op types.
#[derive(Debug, Clone, Default)]
pub struct CustomDfAst {
    pub nodes: Vec<StaticDfNode>,
    pub splines: Vec<StaticSplineNode>,
    pub spline_points: Vec<StaticSplinePoint>,
    pub thresholds: Vec<f32>,
    pub children: Vec<u16>,
}

impl CustomDfAst {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn view(&self) -> DfAstView<'_> {
        DfAstView {
            nodes: &self.nodes,
            splines: &self.splines,
            spline_points: &self.spline_points,
            thresholds: &self.thresholds,
            children: &self.children,
        }
    }

    pub fn push(&mut self, node: StaticDfNode) -> u16 {
        let idx = self.nodes.len() as u16;
        self.nodes.push(node);
        idx
    }

    pub fn constant(&mut self, value: f32) -> u16 {
        self.push(StaticDfNode::Constant(value))
    }

    pub fn named_ref(&mut self, id: DensityGraphId) -> u16 {
        self.push(StaticDfNode::Ref(id))
    }

    pub fn unary(&mut self, op: UnaryOp, input: u16) -> u16 {
        self.push(StaticDfNode::Unary { op, input })
    }

    pub fn binary(&mut self, op: BinaryOp, left: u16, right: u16) -> u16 {
        self.push(StaticDfNode::Binary { op, left, right })
    }

    pub fn clamp(&mut self, input: u16, min: f32, max: f32) -> u16 {
        self.push(StaticDfNode::Clamp { input, min, max })
    }

    pub fn lerp(&mut self, alpha: u16, first: u16, second: u16) -> u16 {
        self.push(StaticDfNode::Lerp {
            alpha,
            first,
            second,
        })
    }

    pub fn range_choice(
        &mut self,
        input: u16,
        min_inclusive: f32,
        max_exclusive: f32,
        when_in_range: u16,
        when_out_of_range: u16,
    ) -> u16 {
        self.push(StaticDfNode::RangeChoice {
            input,
            min_inclusive,
            max_exclusive,
            when_in_range,
            when_out_of_range,
        })
    }

    pub fn interval_select(&mut self, input: u16, thresholds: &[f32], functions: &[u16]) -> u16 {
        let t_start = self.thresholds.len() as u16;
        self.thresholds.extend_from_slice(thresholds);
        let f_start = self.children.len() as u16;
        self.children.extend_from_slice(functions);
        self.push(StaticDfNode::IntervalSelect {
            input,
            thresholds_start: t_start,
            thresholds_len: thresholds.len() as u16,
            functions_start: f_start,
            functions_len: functions.len() as u16,
        })
    }

    pub fn gradient(
        &mut self,
        axis: Axis,
        tiling: TilingMode,
        from_coord: i32,
        to_coord: i32,
        from_value: f32,
        to_value: f32,
    ) -> u16 {
        self.push(StaticDfNode::Gradient {
            axis,
            tiling,
            from_coord,
            to_coord,
            from_value,
            to_value,
        })
    }

    pub fn noise(&mut self, noise: NoiseKey, xz_scale: f64, y_scale: f64) -> u16 {
        let zero = self.constant(0.0);
        self.push(StaticDfNode::Noise {
            noise,
            xz_scale,
            y_scale,
            shift_x: zero,
            shift_y: zero,
            shift_z: zero,
        })
    }

    pub fn shifted_noise(
        &mut self,
        noise: NoiseKey,
        xz_scale: f64,
        y_scale: f64,
        shift_x: u16,
        shift_y: u16,
        shift_z: u16,
    ) -> u16 {
        self.push(StaticDfNode::Noise {
            noise,
            xz_scale,
            y_scale,
            shift_x,
            shift_y,
            shift_z,
        })
    }

    pub fn spline_const(&mut self, value: f32) -> u16 {
        let idx = self.splines.len() as u16;
        self.splines.push(StaticSplineNode::Constant(value));
        idx
    }

    pub fn spline_multipoint(&mut self, coordinate: u16, points: &[(f32, u16, f32)]) -> u16 {
        let start = self.spline_points.len() as u16;
        for &(location, value, derivative) in points {
            self.spline_points.push(StaticSplinePoint {
                location,
                value,
                derivative,
            });
        }
        let idx = self.splines.len() as u16;
        self.splines.push(StaticSplineNode::Multipoint {
            coordinate,
            points_start: start,
            points_len: points.len() as u16,
        });
        idx
    }

    pub fn spline(&mut self, spline_idx: u16) -> u16 {
        self.push(StaticDfNode::Spline(spline_idx))
    }

    pub fn cache(&mut self, input: u16) -> u16 {
        self.push(StaticDfNode::Cache(input))
    }

    pub fn interpolated(&mut self, input: u16, cell_size_xz: i32, cell_size_y: i32) -> u16 {
        self.push(StaticDfNode::Interpolated {
            input,
            cell_size_xz,
            cell_size_y,
        })
    }
}

// ---------------------------------------------------------------------------
// Interval Bounds (matching `net.minecraft.util.Interval` at `70d65961`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
struct Interval {
    min: f32,
    max: f32,
}

impl Interval {
    const INFINITE: Self = Self {
        min: f32::NEG_INFINITY,
        max: f32::INFINITY,
    };

    #[inline]
    fn is_nai(self) -> bool {
        self.min.is_nan() || self.max.is_nan() || self.max < self.min
    }

    #[inline]
    fn of(min: f32, max: f32) -> Self {
        if min.is_nan() || max.is_nan() || max < min {
            Self::INFINITE
        } else {
            Self { min, max }
        }
    }

    #[inline]
    fn exact(v: f32) -> Self {
        Self::of(v, v)
    }

    #[inline]
    fn contains(self, v: f32) -> bool {
        v >= self.min && v <= self.max
    }

    fn encapsulating(a: Self, b: Self) -> Self {
        if a.is_nai() {
            b
        } else if b.is_nai() {
            a
        } else {
            Self::of(a.min.min(b.min), a.max.max(b.max))
        }
    }

    fn add(a: Self, b: Self) -> Self {
        let min = a.min + b.min;
        let max = a.max + b.max;
        if min.is_nan() || max.is_nan() {
            Self::INFINITE
        } else {
            Self::of(min, max)
        }
    }

    fn sub(a: Self, b: Self) -> Self {
        let min = a.min - b.max;
        let max = a.max - b.min;
        if min.is_nan() || max.is_nan() {
            Self::INFINITE
        } else {
            Self::of(min, max)
        }
    }

    #[inline]
    fn mul_bound(a: f32, b: f32) -> f32 {
        if a != 0.0 && b != 0.0 { a * b } else { 0.0 }
    }

    fn mul(a: Self, b: Self) -> Self {
        let p1 = Self::mul_bound(a.min, b.min);
        let p2 = Self::mul_bound(a.min, b.max);
        let p3 = Self::mul_bound(a.max, b.min);
        let p4 = Self::mul_bound(a.max, b.max);
        Self::of(p1.min(p2).min(p3.min(p4)), p1.max(p2).max(p3.max(p4)))
    }

    fn div(a: Self, b: Self) -> Self {
        let rec = if b.min == 0.0 && b.max == 0.0 {
            Self::INFINITE
        } else if !b.contains(0.0) {
            Self::of(1.0 / b.max, 1.0 / b.min)
        } else if b.max == 0.0 {
            Self::of(f32::NEG_INFINITY, 1.0 / b.min)
        } else if b.min == 0.0 {
            Self::of(1.0 / b.max, f32::INFINITY)
        } else {
            Self::INFINITE
        };
        Self::mul(a, rec)
    }

    fn min(a: Self, b: Self) -> Self {
        Self::of(a.min.min(b.min), a.max.min(b.max))
    }

    fn max(a: Self, b: Self) -> Self {
        Self::of(a.min.max(b.min), a.max.max(b.max))
    }

    fn clamp(a: Self, min: f32, max: f32) -> Self {
        if a.min >= max {
            Self::exact(max)
        } else if a.max <= min {
            Self::exact(min)
        } else {
            Self::of(a.min.max(min), a.max.min(max))
        }
    }

    fn abs(a: Self) -> Self {
        let hi = a.min.abs().max(a.max.abs());
        if a.contains(0.0) {
            Self::of(0.0, hi)
        } else {
            Self::of(a.min.abs().min(a.max.abs()), hi)
        }
    }

    fn square(a: Self) -> Self {
        let s1 = a.min * a.min;
        let s2 = a.max * a.max;
        let hi = s1.max(s2);
        if a.contains(0.0) {
            Self::of(0.0, hi)
        } else {
            Self::of(s1.min(s2), hi)
        }
    }

    fn map_monotonic(a: Self, f: impl Fn(f32) -> f32) -> Self {
        let lo = f(a.min);
        let hi = f(a.max);
        Self::of(lo.min(hi), lo.max(hi))
    }

    fn lerp(alpha: Self, first: Self, second: Self) -> Self {
        let f1 = first.min;
        let f2 = first.max;
        let s1 = second.min;
        let s2 = second.max;
        if !f1.is_finite() || !f2.is_finite() || !s1.is_finite() || !s2.is_finite() {
            return Self::INFINITE;
        }
        let c1 = f1 + Self::mul_bound(alpha.min, s1 - f1);
        let c2 = f1 + Self::mul_bound(alpha.max, s1 - f1);
        let c3 = f2 + Self::mul_bound(alpha.min, s1 - f2);
        let c4 = f2 + Self::mul_bound(alpha.max, s1 - f2);
        let c5 = f1 + Self::mul_bound(alpha.min, s2 - f1);
        let c6 = f1 + Self::mul_bound(alpha.max, s2 - f1);
        let c7 = f2 + Self::mul_bound(alpha.min, s2 - f2);
        let c8 = f2 + Self::mul_bound(alpha.max, s2 - f2);
        Self::of(
            c1.min(c2).min(c3.min(c4)).min(c5.min(c6).min(c7.min(c8))),
            c1.max(c2).max(c3.max(c4)).max(c5.max(c6).max(c7.max(c8))),
        )
    }
}

// ---------------------------------------------------------------------------
// IR Graph (Inlined + Cache Deduplicated + SliceUniformAxes Rewritten)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum IrSplineNode {
    Constant(u32),
    Multipoint {
        coord: usize,
        points: Vec<(u32, usize, u32)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum IrOp {
    Constant(u32),
    Unary {
        op: UnaryOp,
        input: usize,
    },
    Binary {
        op: BinaryOp,
        left: usize,
        right: usize,
    },
    Clamp {
        input: usize,
        min: u32,
        max: u32,
    },
    Lerp {
        alpha: usize,
        first: usize,
        second: usize,
    },
    RangeChoice {
        input: usize,
        min_inc: u32,
        max_exc: u32,
        when_in: usize,
        when_out: usize,
    },
    IntervalSelect {
        input: usize,
        thresholds: Vec<u32>,
        functions: Vec<usize>,
    },
    Gradient {
        axis: Axis,
        tiling: TilingMode,
        from_coord: i32,
        to_coord: i32,
        from_val: u32,
        to_val: u32,
    },
    Noise {
        noise: NoiseKey,
        xz_scale: u64,
        y_scale: u64,
        shift_x: usize,
        shift_y: usize,
        shift_z: usize,
    },
    ShiftA(NoiseKey),
    ShiftB(NoiseKey),
    OldBlendedNoise {
        xz_scale: u64,
        y_scale: u64,
        xz_factor: u64,
        y_factor: u64,
        smear_scale_multiplier: u64,
    },
    EndOuterIslands,
    DistanceToPoint {
        point: [i32; 3],
        metric: DistanceMetric,
    },
    FindTopSurface {
        density: usize,
        upper_bound: usize,
        lower_bound: i32,
        cell_height: i32,
    },
    Slice {
        axis: Axis,
        coordinate: i32,
        input: usize,
    },
    Spline(usize),
    PreparedCache {
        cache_id: usize,
        inner: usize,
        range_min: u32,
        range_max: u32,
        axes: u8,
    },
    Interpolated {
        input: usize,
        cell_size_xz: i32,
        cell_size_y: i32,
    },
    BlendAlpha,
    BlendOffset,
    BlendDensity(usize),
    Beardifier,
}

// ---------------------------------------------------------------------------
// Compiled Arena & Runtime Evaluators
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CompiledDensityRef(u32);

#[derive(Debug, Clone, Copy)]
enum CompiledSpline {
    Constant(f32),
    Multipoint {
        coord_slot: usize,
        points_start: usize,
        points_len: usize,
    },
}

#[derive(Debug, Clone, Copy)]
struct CompiledSplinePoint {
    location: f32,
    value: usize,
    derivative: f32,
}

#[derive(Debug, Clone, Copy)]
enum CompiledOp {
    Constant(f32),
    Unary {
        op: UnaryOp,
        input: usize,
    },
    ConstAdd {
        left: usize,
        right: f32,
    },
    Add {
        left: usize,
        right: usize,
    },
    ConstSub {
        left: f32,
        right: usize,
    },
    Sub {
        left: usize,
        right: usize,
    },
    ConstMul {
        left: usize,
        right: f32,
    },
    Mul {
        left: usize,
        right: usize,
    },
    ConstDiv {
        left: f32,
        right: usize,
    },
    Div {
        left: usize,
        right: usize,
    },
    ConstMin {
        left: usize,
        right: f32,
    },
    Min {
        left: usize,
        right: usize,
        right_min: f32,
    },
    ConstMax {
        left: usize,
        right: f32,
    },
    Max {
        left: usize,
        right: usize,
        right_max: f32,
    },
    Clamp {
        input: usize,
        min: f32,
        max: f32,
    },
    ConstFirstLerp {
        alpha: usize,
        first: f32,
        second: usize,
    },
    ConstSecondLerp {
        alpha: usize,
        first: usize,
        second: f32,
    },
    Lerp {
        alpha: usize,
        first: usize,
        second: usize,
    },
    RangeChoiceConst {
        input: usize,
        min_inc: f32,
        max_exc: f32,
        when_in: f32,
        when_out: f32,
    },
    RangeChoice {
        input: usize,
        min_inc: f32,
        max_exc: f32,
        when_in: usize,
        when_out: usize,
    },
    IntervalSelectSingle {
        input: usize,
        threshold: f32,
        if_below: usize,
        if_above: usize,
    },
    IntervalSelect {
        input: usize,
        thresholds_start: usize,
        thresholds_len: usize,
        functions_start: usize,
        functions_len: usize,
    },
    GradientClamped {
        axis: Axis,
        from_coord: i32,
        min_coord: i32,
        max_coord: i32,
        from_val: f32,
        factor: f32,
    },
    GradientRepeat {
        axis: Axis,
        from_coord: i32,
        range: i32,
        from_val: f32,
        factor: f32,
    },
    GradientMirrored {
        axis: Axis,
        from_coord: i32,
        range: i32,
        from_val: f32,
        factor: f32,
    },
    NoiseUnshifted {
        noise_idx: usize,
        xz_scale: f64,
        y_scale: f64,
    },
    NoiseShiftedXz {
        noise_idx: usize,
        xz_scale: f64,
        y_scale: f64,
        shift_x: usize,
        shift_z: usize,
    },
    NoiseShiftedXyz {
        noise_idx: usize,
        xz_scale: f64,
        y_scale: f64,
        shift_x: usize,
        shift_y: usize,
        shift_z: usize,
    },
    ShiftA {
        noise_idx: usize,
    },
    ShiftB {
        noise_idx: usize,
    },
    OldBlendedNoise {
        blended_idx: usize,
    },
    EndOuterIslands,
    DistanceToPoint {
        point: [i32; 3],
        metric: DistanceMetric,
    },
    FindTopSurface {
        density: usize,
        upper_bound: usize,
        lower_bound: i32,
        cell_height: i32,
    },
    SliceX {
        coordinate: i32,
        input: usize,
    },
    SliceY {
        coordinate: i32,
        input: usize,
    },
    SliceZ {
        coordinate: i32,
        input: usize,
    },
    SliceXz {
        x: i32,
        z: i32,
        input: usize,
    },
    Spline {
        root_spline: usize,
        coords_start: usize,
        coords_len: usize,
    },
    PreparedCache {
        cache_id: usize,
        input: usize,
    },
    Interpolated {
        input: usize,
        cell_size_xz: i32,
        cell_size_y: i32,
        inv_xz: f32,
        inv_y: f32,
    },
    BlendAlpha,
    BlendOffset,
    BlendDensity {
        input: usize,
    },
    Beardifier,
}

#[inline]
fn java_min(a: f32, b: f32) -> f32 {
    if a == 0.0 && b == 0.0 {
        f32::from_bits(a.to_bits() | b.to_bits())
    } else if a < b {
        a
    } else {
        b
    }
}

#[inline]
fn java_max(a: f32, b: f32) -> f32 {
    if a == 0.0 && b == 0.0 {
        f32::from_bits(a.to_bits() & b.to_bits())
    } else if a > b {
        a
    } else {
        b
    }
}

#[inline]
fn java_clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min { min } else { java_min(v, max) }
}

#[inline]
fn mth_lerp(alpha: f32, first: f32, second: f32) -> f32 {
    first + alpha * (second - first)
}

#[inline]
fn mth_lerp2(a1: f32, a2: f32, x00: f32, x10: f32, x01: f32, x11: f32) -> f32 {
    mth_lerp(a2, mth_lerp(a1, x00, x10), mth_lerp(a1, x01, x11))
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn mth_lerp3(
    a1: f32,
    a2: f32,
    a3: f32,
    x000: f32,
    x100: f32,
    x010: f32,
    x110: f32,
    x001: f32,
    x101: f32,
    x011: f32,
    x111: f32,
) -> f32 {
    mth_lerp(
        a3,
        mth_lerp2(a1, a2, x000, x100, x010, x110),
        mth_lerp2(a1, a2, x001, x101, x011, x111),
    )
}

#[derive(Debug, Clone)]
pub struct CompiledDensityArena {
    ir_nodes: Vec<IrOp>,
    ir_map: BTreeMap<IrOp, usize>,
    ir_splines: Vec<IrSplineNode>,
    ir_spline_map: BTreeMap<IrSplineNode, usize>,
    prepared_caches: BTreeMap<usize, usize>,
    compiled_cache_ops: BTreeMap<usize, usize>,
    next_cache_id: usize,

    ops: Vec<CompiledOp>,
    splines: Vec<CompiledSpline>,
    spline_points: Vec<CompiledSplinePoint>,
    spline_coords: Vec<usize>,
    thresholds: Vec<f32>,
    functions: Vec<usize>,

    noises: Vec<NormalNoiseSampler>,
    noise_indices: BTreeMap<NoiseKey, usize>,
    blended_noises: Vec<BlendedNoiseSampler>,
    blended_keys: BTreeMap<(u64, u64, u64, u64, u64), usize>,
    end_island_noise: Option<SimplexNoise>,
}

impl Default for CompiledDensityArena {
    fn default() -> Self {
        Self::new()
    }
}

impl CompiledDensityArena {
    pub fn new() -> Self {
        Self {
            ir_nodes: Vec::new(),
            ir_map: BTreeMap::new(),
            ir_splines: Vec::new(),
            ir_spline_map: BTreeMap::new(),
            prepared_caches: BTreeMap::new(),
            compiled_cache_ops: BTreeMap::new(),
            next_cache_id: 0,
            ops: Vec::new(),
            splines: Vec::new(),
            spline_points: Vec::new(),
            spline_coords: Vec::new(),
            thresholds: Vec::new(),
            functions: Vec::new(),
            noises: Vec::new(),
            noise_indices: BTreeMap::new(),
            blended_noises: Vec::new(),
            blended_keys: BTreeMap::new(),
            end_island_noise: None,
        }
    }

    pub fn cache_count(&self) -> usize {
        self.next_cache_id
    }

    pub fn compile_named(
        &mut self,
        id: DensityGraphId,
        random_state: &mut VanillaRandomState,
    ) -> Result<CompiledDensityRef, DensityError> {
        let root = usize::from(DENSITY_GRAPH_ENTRIES[id.as_index()].2);
        self.compile_view(vanilla_static_view(), root, random_state)
    }

    pub fn compile_preset(
        &mut self,
        id: PresetGraphId,
        random_state: &mut VanillaRandomState,
    ) -> Result<CompiledDensityRef, DensityError> {
        let root = usize::from(PRESET_GRAPH_ROOTS[id as u8 as usize]);
        self.compile_view(vanilla_static_view(), root, random_state)
    }

    pub fn compile_view(
        &mut self,
        view: DfAstView<'_>,
        root: usize,
        random_state: &mut VanillaRandomState,
    ) -> Result<CompiledDensityRef, DensityError> {
        if root >= view.nodes.len() {
            return Err(DensityError::InvalidRoot);
        }
        let mut stack = Vec::new();
        let ir_root = self.lower_and_dedup(view, root, &mut stack, random_state)?;
        let sliced_ir = self.slice_uniform_axes(ir_root, ALL_AXES);
        let op_idx = self.emit_compiled(sliced_ir, random_state)?;
        Ok(CompiledDensityRef(op_idx as u32))
    }

    fn intern_ir(&mut self, op: IrOp) -> usize {
        if let Some(&idx) = self.ir_map.get(&op) {
            return idx;
        }
        let idx = self.ir_nodes.len();
        self.ir_nodes.push(op.clone());
        self.ir_map.insert(op, idx);
        idx
    }

    fn intern_ir_spline(&mut self, sp: IrSplineNode) -> usize {
        if let Some(&idx) = self.ir_spline_map.get(&sp) {
            return idx;
        }
        let idx = self.ir_splines.len();
        self.ir_splines.push(sp.clone());
        self.ir_spline_map.insert(sp, idx);
        idx
    }

    fn lower_spline(
        &mut self,
        view: DfAstView<'_>,
        sp_idx: usize,
        stack: &mut Vec<(usize, bool)>,
        random_state: &mut VanillaRandomState,
    ) -> Result<usize, DensityError> {
        let sp = view
            .splines
            .get(sp_idx)
            .copied()
            .ok_or(DensityError::InvalidSplineIndex)?;
        match sp {
            StaticSplineNode::Constant(v) => {
                Ok(self.intern_ir_spline(IrSplineNode::Constant(v.to_bits())))
            }
            StaticSplineNode::Multipoint {
                coordinate,
                points_start,
                points_len,
            } => {
                let coord_ir =
                    self.lower_and_dedup(view, usize::from(coordinate), stack, random_state)?;
                let start = usize::from(points_start);
                let end = start + usize::from(points_len);
                let slice = view
                    .spline_points
                    .get(start..end)
                    .ok_or(DensityError::InvalidSplineIndex)?;
                let mut pts = Vec::with_capacity(slice.len());
                for pt in slice {
                    let val_ir =
                        self.lower_spline(view, usize::from(pt.value), stack, random_state)?;
                    pts.push((pt.location.to_bits(), val_ir, pt.derivative.to_bits()));
                }
                Ok(self.intern_ir_spline(IrSplineNode::Multipoint {
                    coord: coord_ir,
                    points: pts,
                }))
            }
        }
    }

    fn lower_and_dedup(
        &mut self,
        view: DfAstView<'_>,
        node_idx: usize,
        stack: &mut Vec<(usize, bool)>,
        random_state: &mut VanillaRandomState,
    ) -> Result<usize, DensityError> {
        let is_static_view = std::ptr::eq(view.nodes.as_ptr(), STATIC_NODES.as_ptr());
        if stack.contains(&(node_idx, is_static_view)) {
            return Err(DensityError::CyclicGraph);
        }
        stack.push((node_idx, is_static_view));
        let res = self.lower_node_inner(view, node_idx, stack, random_state);
        stack.pop();
        res
    }

    fn lower_node_inner(
        &mut self,
        view: DfAstView<'_>,
        node_idx: usize,
        stack: &mut Vec<(usize, bool)>,
        random_state: &mut VanillaRandomState,
    ) -> Result<usize, DensityError> {
        let node = view
            .nodes
            .get(node_idx)
            .copied()
            .ok_or(DensityError::InvalidChildIndex)?;
        let ir = match node {
            StaticDfNode::Constant(v) => IrOp::Constant(v.to_bits()),
            StaticDfNode::Ref(id) => {
                let target_root = usize::from(DENSITY_GRAPH_ENTRIES[id.as_index()].2);
                return self.lower_and_dedup(
                    vanilla_static_view(),
                    target_root,
                    stack,
                    random_state,
                );
            }
            StaticDfNode::Unary { op, input } => {
                let inp = self.lower_and_dedup(view, usize::from(input), stack, random_state)?;
                IrOp::Unary { op, input: inp }
            }
            StaticDfNode::Binary { op, left, right } => {
                let l = self.lower_and_dedup(view, usize::from(left), stack, random_state)?;
                let r = self.lower_and_dedup(view, usize::from(right), stack, random_state)?;
                IrOp::Binary {
                    op,
                    left: l,
                    right: r,
                }
            }
            StaticDfNode::Clamp { input, min, max } => {
                let inp = self.lower_and_dedup(view, usize::from(input), stack, random_state)?;
                IrOp::Clamp {
                    input: inp,
                    min: min.to_bits(),
                    max: max.to_bits(),
                }
            }
            StaticDfNode::Lerp {
                alpha,
                first,
                second,
            } => {
                let a = self.lower_and_dedup(view, usize::from(alpha), stack, random_state)?;
                let f = self.lower_and_dedup(view, usize::from(first), stack, random_state)?;
                let s = self.lower_and_dedup(view, usize::from(second), stack, random_state)?;
                IrOp::Lerp {
                    alpha: a,
                    first: f,
                    second: s,
                }
            }
            StaticDfNode::RangeChoice {
                input,
                min_inclusive,
                max_exclusive,
                when_in_range,
                when_out_of_range,
            } => {
                let inp = self.lower_and_dedup(view, usize::from(input), stack, random_state)?;
                let wi =
                    self.lower_and_dedup(view, usize::from(when_in_range), stack, random_state)?;
                let wo = self.lower_and_dedup(
                    view,
                    usize::from(when_out_of_range),
                    stack,
                    random_state,
                )?;
                IrOp::RangeChoice {
                    input: inp,
                    min_inc: min_inclusive.to_bits(),
                    max_exc: max_exclusive.to_bits(),
                    when_in: wi,
                    when_out: wo,
                }
            }
            StaticDfNode::IntervalSelect {
                input,
                thresholds_start,
                thresholds_len,
                functions_start,
                functions_len,
            } => {
                if usize::from(thresholds_len) + 1 != usize::from(functions_len) {
                    return Err(DensityError::InvalidThresholdCount);
                }
                let inp = self.lower_and_dedup(view, usize::from(input), stack, random_state)?;
                let ts = usize::from(thresholds_start);
                let te = ts + usize::from(thresholds_len);
                let th_slice = view
                    .thresholds
                    .get(ts..te)
                    .ok_or(DensityError::InvalidThresholdCount)?;
                let thresholds = th_slice.iter().map(|v| v.to_bits()).collect();
                let fs = usize::from(functions_start);
                let fe = fs + usize::from(functions_len);
                let fn_slice = view
                    .children
                    .get(fs..fe)
                    .ok_or(DensityError::InvalidChildIndex)?;
                let mut functions = Vec::with_capacity(fn_slice.len());
                for &child in fn_slice {
                    functions.push(self.lower_and_dedup(
                        view,
                        usize::from(child),
                        stack,
                        random_state,
                    )?);
                }
                IrOp::IntervalSelect {
                    input: inp,
                    thresholds,
                    functions,
                }
            }
            StaticDfNode::Gradient {
                axis,
                tiling,
                from_coord,
                to_coord,
                from_value,
                to_value,
            } => {
                if from_coord == to_coord {
                    return Err(DensityError::ZeroGradientRange);
                }
                IrOp::Gradient {
                    axis,
                    tiling,
                    from_coord,
                    to_coord,
                    from_val: from_value.to_bits(),
                    to_val: to_value.to_bits(),
                }
            }
            StaticDfNode::Noise {
                noise,
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
            } => {
                let sx = self.lower_and_dedup(view, usize::from(shift_x), stack, random_state)?;
                let sy = self.lower_and_dedup(view, usize::from(shift_y), stack, random_state)?;
                let sz = self.lower_and_dedup(view, usize::from(shift_z), stack, random_state)?;
                IrOp::Noise {
                    noise,
                    xz_scale: xz_scale.to_bits(),
                    y_scale: y_scale.to_bits(),
                    shift_x: sx,
                    shift_y: sy,
                    shift_z: sz,
                }
            }
            StaticDfNode::ShiftA(noise) => IrOp::ShiftA(noise),
            StaticDfNode::ShiftB(noise) => IrOp::ShiftB(noise),
            StaticDfNode::OldBlendedNoise {
                xz_scale,
                y_scale,
                xz_factor,
                y_factor,
                smear_scale_multiplier,
            } => IrOp::OldBlendedNoise {
                xz_scale: xz_scale.to_bits(),
                y_scale: y_scale.to_bits(),
                xz_factor: xz_factor.to_bits(),
                y_factor: y_factor.to_bits(),
                smear_scale_multiplier: smear_scale_multiplier.to_bits(),
            },
            StaticDfNode::EndOuterIslands => IrOp::EndOuterIslands,
            StaticDfNode::DistanceToPoint { point, metric } => {
                IrOp::DistanceToPoint { point, metric }
            }
            StaticDfNode::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                let d = self.lower_and_dedup(view, usize::from(density), stack, random_state)?;
                let u =
                    self.lower_and_dedup(view, usize::from(upper_bound), stack, random_state)?;
                IrOp::FindTopSurface {
                    density: d,
                    upper_bound: u,
                    lower_bound,
                    cell_height,
                }
            }
            StaticDfNode::Slice {
                axis,
                coordinate,
                input,
            } => {
                let inp = self.lower_and_dedup(view, usize::from(input), stack, random_state)?;
                IrOp::Slice {
                    axis,
                    coordinate,
                    input: inp,
                }
            }
            StaticDfNode::Spline(sp_idx) => {
                let sp = self.lower_spline(view, usize::from(sp_idx), stack, random_state)?;
                IrOp::Spline(sp)
            }
            StaticDfNode::Cache(input) => {
                let inp = self.lower_and_dedup(view, usize::from(input), stack, random_state)?;
                if let Some(&prepared_ir) = self.prepared_caches.get(&inp) {
                    return Ok(prepared_ir);
                }
                let cache_id = self.next_cache_id;
                self.next_cache_id += 1;
                let range = self.ir_range(inp, random_state)?;
                let axes = self.ir_domain_axes(inp);
                let sliced_inner = self.slice_uniform_axes(inp, ALL_AXES);
                let prepared_ir = self.intern_ir(IrOp::PreparedCache {
                    cache_id,
                    inner: sliced_inner,
                    range_min: range.min.to_bits(),
                    range_max: range.max.to_bits(),
                    axes,
                });
                self.prepared_caches.insert(inp, prepared_ir);
                return Ok(prepared_ir);
            }
            StaticDfNode::Interpolated {
                input,
                cell_size_xz,
                cell_size_y,
            } => {
                let inp = self.lower_and_dedup(view, usize::from(input), stack, random_state)?;
                IrOp::Interpolated {
                    input: inp,
                    cell_size_xz,
                    cell_size_y,
                }
            }
            StaticDfNode::BlendAlpha => IrOp::BlendAlpha,
            StaticDfNode::BlendOffset => IrOp::BlendOffset,
            StaticDfNode::BlendDensity(input) => {
                let inp = self.lower_and_dedup(view, usize::from(input), stack, random_state)?;
                IrOp::BlendDensity(inp)
            }
            StaticDfNode::Beardifier => IrOp::Beardifier,
        };
        Ok(self.intern_ir(ir))
    }

    fn ir_domain_axes(&self, ir_idx: usize) -> u8 {
        match &self.ir_nodes[ir_idx] {
            IrOp::Constant(_) => 0,
            IrOp::Unary { input, .. }
            | IrOp::Clamp { input, .. }
            | IrOp::Interpolated { input, .. }
            | IrOp::BlendDensity(input) => self.ir_domain_axes(*input),
            IrOp::Binary { left, right, .. } => {
                self.ir_domain_axes(*left) | self.ir_domain_axes(*right)
            }
            IrOp::Lerp {
                alpha,
                first,
                second,
            } => {
                self.ir_domain_axes(*alpha)
                    | self.ir_domain_axes(*first)
                    | self.ir_domain_axes(*second)
            }
            IrOp::RangeChoice {
                input,
                when_in,
                when_out,
                ..
            } => {
                self.ir_domain_axes(*input)
                    | self.ir_domain_axes(*when_in)
                    | self.ir_domain_axes(*when_out)
            }
            IrOp::IntervalSelect {
                input, functions, ..
            } => {
                let mut axes = self.ir_domain_axes(*input);
                for f in functions {
                    axes |= self.ir_domain_axes(*f);
                }
                axes
            }
            IrOp::Gradient { axis, .. } => axis.bit(),
            IrOp::Noise {
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
                ..
            } => {
                let mut axes = ALL_AXES;
                if f64::from_bits(*y_scale) == 0.0 {
                    axes &= !AXIS_Y;
                }
                if f64::from_bits(*xz_scale) == 0.0 {
                    axes &= !(AXIS_X | AXIS_Z);
                }
                axes | self.ir_domain_axes(*shift_x)
                    | self.ir_domain_axes(*shift_y)
                    | self.ir_domain_axes(*shift_z)
            }
            IrOp::ShiftA(_) | IrOp::ShiftB(_) | IrOp::EndOuterIslands => AXIS_X | AXIS_Z,
            IrOp::OldBlendedNoise { .. } | IrOp::DistanceToPoint { .. } | IrOp::Beardifier => {
                ALL_AXES
            }
            IrOp::FindTopSurface {
                density,
                upper_bound,
                ..
            } => (self.ir_domain_axes(*density) | self.ir_domain_axes(*upper_bound)) & !AXIS_Y,
            IrOp::Slice { axis, input, .. } => self.ir_domain_axes(*input) & !axis.bit(),
            IrOp::Spline(sp_idx) => self.ir_spline_axes(*sp_idx),
            IrOp::PreparedCache { axes, .. } => *axes,
            IrOp::BlendAlpha | IrOp::BlendOffset => AXIS_X | AXIS_Z,
        }
    }

    fn ir_spline_axes(&self, sp_idx: usize) -> u8 {
        match &self.ir_splines[sp_idx] {
            IrSplineNode::Constant(_) => 0,
            IrSplineNode::Multipoint { coord, points } => {
                let mut axes = self.ir_domain_axes(*coord);
                for &(_, val_sp, _) in points {
                    axes |= self.ir_spline_axes(val_sp);
                }
                axes
            }
        }
    }

    fn slice_uniform_axes(&mut self, ir_idx: usize, parent_axes: u8) -> usize {
        if matches!(
            self.ir_nodes[ir_idx],
            IrOp::Constant(_) | IrOp::Gradient { .. } | IrOp::PreparedCache { .. }
        ) {
            return ir_idx;
        }
        let domain_axes = self.ir_domain_axes(ir_idx);
        let child_parent_axes = if parent_axes == domain_axes {
            parent_axes
        } else {
            domain_axes
        };
        let rewritten = self.rewrite_ir_children(ir_idx, child_parent_axes);
        if parent_axes == domain_axes {
            return rewritten;
        }
        let removed_axes = parent_axes & !domain_axes;
        self.remove_axes(rewritten, removed_axes)
    }

    fn remove_axes(&mut self, mut ir_idx: usize, axes: u8) -> usize {
        let mut existing = 0_u8;
        let mut cur = ir_idx;
        while let IrOp::Slice { axis, input, .. } = self.ir_nodes[cur] {
            existing |= axis.bit();
            cur = input;
        }
        let filtered = axes & !existing;
        if (filtered & AXIS_X) != 0 {
            ir_idx = self.intern_ir(IrOp::Slice {
                axis: Axis::X,
                coordinate: 0,
                input: ir_idx,
            });
        }
        if (filtered & AXIS_Z) != 0 {
            ir_idx = self.intern_ir(IrOp::Slice {
                axis: Axis::Z,
                coordinate: 0,
                input: ir_idx,
            });
        }
        if (filtered & AXIS_Y) != 0 {
            ir_idx = self.intern_ir(IrOp::Slice {
                axis: Axis::Y,
                coordinate: 0,
                input: ir_idx,
            });
        }
        ir_idx
    }

    fn rewrite_ir_children(&mut self, ir_idx: usize, parent_axes: u8) -> usize {
        let node = self.ir_nodes[ir_idx].clone();
        match node {
            IrOp::Constant(_)
            | IrOp::Gradient { .. }
            | IrOp::ShiftA(_)
            | IrOp::ShiftB(_)
            | IrOp::OldBlendedNoise { .. }
            | IrOp::EndOuterIslands
            | IrOp::DistanceToPoint { .. }
            | IrOp::PreparedCache { .. }
            | IrOp::BlendAlpha
            | IrOp::BlendOffset
            | IrOp::Beardifier => ir_idx,
            IrOp::Unary { op, input } => {
                let ni = self.slice_uniform_axes(input, parent_axes);
                if ni == input {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::Unary { op, input: ni })
                }
            }
            IrOp::Binary { op, left, right } => {
                let nl = self.slice_uniform_axes(left, parent_axes);
                let nr = self.slice_uniform_axes(right, parent_axes);
                if nl == left && nr == right {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::Binary {
                        op,
                        left: nl,
                        right: nr,
                    })
                }
            }
            IrOp::Clamp { input, min, max } => {
                let ni = self.slice_uniform_axes(input, parent_axes);
                if ni == input {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::Clamp {
                        input: ni,
                        min,
                        max,
                    })
                }
            }
            IrOp::Lerp {
                alpha,
                first,
                second,
            } => {
                let na = self.slice_uniform_axes(alpha, parent_axes);
                let nf = self.slice_uniform_axes(first, parent_axes);
                let ns = self.slice_uniform_axes(second, parent_axes);
                if na == alpha && nf == first && ns == second {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::Lerp {
                        alpha: na,
                        first: nf,
                        second: ns,
                    })
                }
            }
            IrOp::RangeChoice {
                input,
                min_inc,
                max_exc,
                when_in,
                when_out,
            } => {
                let ni = self.slice_uniform_axes(input, parent_axes);
                let nwi = self.slice_uniform_axes(when_in, parent_axes);
                let nwo = self.slice_uniform_axes(when_out, parent_axes);
                if ni == input && nwi == when_in && nwo == when_out {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::RangeChoice {
                        input: ni,
                        min_inc,
                        max_exc,
                        when_in: nwi,
                        when_out: nwo,
                    })
                }
            }
            IrOp::IntervalSelect {
                input,
                thresholds,
                functions,
            } => {
                let ni = self.slice_uniform_axes(input, parent_axes);
                let mut changed = ni != input;
                let mut nfns = Vec::with_capacity(functions.len());
                for f in functions {
                    let nf = self.slice_uniform_axes(f, parent_axes);
                    changed |= nf != f;
                    nfns.push(nf);
                }
                if !changed {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::IntervalSelect {
                        input: ni,
                        thresholds,
                        functions: nfns,
                    })
                }
            }
            IrOp::Noise {
                noise,
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
            } => {
                let nx = self.slice_uniform_axes(shift_x, parent_axes);
                let ny = self.slice_uniform_axes(shift_y, parent_axes);
                let nz = self.slice_uniform_axes(shift_z, parent_axes);
                if nx == shift_x && ny == shift_y && nz == shift_z {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::Noise {
                        noise,
                        xz_scale,
                        y_scale,
                        shift_x: nx,
                        shift_y: ny,
                        shift_z: nz,
                    })
                }
            }
            IrOp::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                let nd = self.slice_uniform_axes(density, parent_axes);
                let nu = self.slice_uniform_axes(upper_bound, parent_axes);
                if nd == density && nu == upper_bound {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::FindTopSurface {
                        density: nd,
                        upper_bound: nu,
                        lower_bound,
                        cell_height,
                    })
                }
            }
            IrOp::Slice {
                axis,
                coordinate,
                input,
            } => {
                let ni = self.slice_uniform_axes(input, parent_axes);
                if ni == input {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::Slice {
                        axis,
                        coordinate,
                        input: ni,
                    })
                }
            }
            IrOp::Spline(sp_idx) => {
                let nsp = self.rewrite_ir_spline(sp_idx, parent_axes);
                if nsp == sp_idx {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::Spline(nsp))
                }
            }
            IrOp::Interpolated {
                input,
                cell_size_xz,
                cell_size_y,
            } => {
                let ni = self.slice_uniform_axes(input, parent_axes);
                if ni == input {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::Interpolated {
                        input: ni,
                        cell_size_xz,
                        cell_size_y,
                    })
                }
            }
            IrOp::BlendDensity(input) => {
                let ni = self.slice_uniform_axes(input, parent_axes);
                if ni == input {
                    ir_idx
                } else {
                    self.intern_ir(IrOp::BlendDensity(ni))
                }
            }
        }
    }

    fn rewrite_ir_spline(&mut self, sp_idx: usize, parent_axes: u8) -> usize {
        let sp = self.ir_splines[sp_idx].clone();
        match sp {
            IrSplineNode::Constant(_) => sp_idx,
            IrSplineNode::Multipoint { coord, points } => {
                let nc = self.slice_uniform_axes(coord, parent_axes);
                let mut changed = nc != coord;
                let mut npts = Vec::with_capacity(points.len());
                for (loc, val_sp, deriv) in points {
                    let nv = self.rewrite_ir_spline(val_sp, parent_axes);
                    changed |= nv != val_sp;
                    npts.push((loc, nv, deriv));
                }
                if !changed {
                    sp_idx
                } else {
                    self.intern_ir_spline(IrSplineNode::Multipoint {
                        coord: nc,
                        points: npts,
                    })
                }
            }
        }
    }

    fn ir_range(
        &self,
        ir_idx: usize,
        random_state: &VanillaRandomState,
    ) -> Result<Interval, DensityError> {
        let r = match &self.ir_nodes[ir_idx] {
            IrOp::Constant(bits) => Interval::exact(f32::from_bits(*bits)),
            IrOp::Unary { op, input } => {
                let inp = self.ir_range(*input, random_state)?;
                match op {
                    UnaryOp::Abs => Interval::abs(inp),
                    UnaryOp::Square => Interval::square(inp),
                    UnaryOp::Cube => Interval::map_monotonic(inp, |v| v * v * v),
                    UnaryOp::HalfNegative => {
                        Interval::map_monotonic(inp, |v| if v > 0.0 { v } else { v * 0.5 })
                    }
                    UnaryOp::QuarterNegative => {
                        Interval::map_monotonic(inp, |v| if v > 0.0 { v } else { v * 0.25 })
                    }
                    UnaryOp::Negate => Interval::sub(Interval::exact(0.0), inp),
                    UnaryOp::Squeeze => Interval::map_monotonic(inp, |v| {
                        let c = v.clamp(-1.0, 1.0);
                        c / 2.0 - (c * c * c) / 24.0
                    }),
                }
            }
            IrOp::Binary { op, left, right } => {
                let l = self.ir_range(*left, random_state)?;
                let r = self.ir_range(*right, random_state)?;
                match op {
                    BinaryOp::Add => Interval::add(l, r),
                    BinaryOp::Sub => Interval::sub(l, r),
                    BinaryOp::Mul => Interval::mul(l, r),
                    BinaryOp::Div => Interval::div(l, r),
                    BinaryOp::Min => Interval::min(l, r),
                    BinaryOp::Max => Interval::max(l, r),
                }
            }
            IrOp::Clamp { input, min, max } => Interval::clamp(
                self.ir_range(*input, random_state)?,
                f32::from_bits(*min),
                f32::from_bits(*max),
            ),
            IrOp::Lerp {
                alpha,
                first,
                second,
            } => Interval::lerp(
                self.ir_range(*alpha, random_state)?,
                self.ir_range(*first, random_state)?,
                self.ir_range(*second, random_state)?,
            ),
            IrOp::RangeChoice {
                when_in, when_out, ..
            } => Interval::encapsulating(
                self.ir_range(*when_in, random_state)?,
                self.ir_range(*when_out, random_state)?,
            ),
            IrOp::IntervalSelect { functions, .. } => {
                let mut acc = self.ir_range(functions[0], random_state)?;
                for &f in &functions[1..] {
                    acc = Interval::encapsulating(acc, self.ir_range(f, random_state)?);
                }
                acc
            }
            IrOp::Gradient {
                from_val, to_val, ..
            } => {
                let a = f32::from_bits(*from_val);
                let b = f32::from_bits(*to_val);
                Interval::of(a.min(b), a.max(b))
            }
            IrOp::Noise { noise, .. } => {
                let (lo, hi) = noise.definition().range()?;
                Interval::of(lo, hi)
            }
            IrOp::ShiftA(noise) | IrOp::ShiftB(noise) => {
                let (lo, hi) = noise.definition().range()?;
                Interval::mul(Interval::of(lo, hi), Interval::exact(4.0))
            }
            IrOp::OldBlendedNoise {
                y_scale,
                smear_scale_multiplier,
                ..
            } => {
                let smear =
                    684.412 * f64::from_bits(*y_scale) * f64::from_bits(*smear_scale_multiplier);
                let octaves = 16_usize;
                let mut factor = 1.0_f64;
                let mut vf = 0.999_984_741_210_937_5 / (2.0_f64.powi(octaves as i32) - 1.0);
                let mut bound = 0.0_f32;
                for _ in 0..octaves {
                    let b = ((smear * factor).abs() + 2.0) as f32;
                    bound += b * (vf as f32);
                    factor /= 2.0;
                    vf *= 2.0;
                }
                Interval::of(-bound, bound)
            }
            IrOp::EndOuterIslands => Interval::of(-0.84375, 0.5625),
            IrOp::DistanceToPoint { .. } => Interval::of(0.0, f32::INFINITY),
            IrOp::FindTopSurface {
                upper_bound,
                lower_bound,
                ..
            } => {
                let lb = *lower_bound as f32;
                let ub = self.ir_range(*upper_bound, random_state)?.max;
                Interval::of(lb, lb.max(ub))
            }
            IrOp::Slice { input, .. }
            | IrOp::Interpolated { input, .. }
            | IrOp::BlendDensity(input) => self.ir_range(*input, random_state)?,
            IrOp::Spline(sp_idx) => self.ir_spline_range(*sp_idx, random_state)?,
            IrOp::PreparedCache {
                range_min,
                range_max,
                ..
            } => Interval::of(f32::from_bits(*range_min), f32::from_bits(*range_max)),
            IrOp::BlendAlpha => Interval::of(0.0, 1.0),
            IrOp::BlendOffset | IrOp::Beardifier => Interval::INFINITE,
        };
        let _ = random_state;
        Ok(r)
    }

    fn ir_spline_range(
        &self,
        sp_idx: usize,
        random_state: &VanillaRandomState,
    ) -> Result<Interval, DensityError> {
        match &self.ir_splines[sp_idx] {
            IrSplineNode::Constant(bits) => Ok(Interval::exact(f32::from_bits(*bits))),
            IrSplineNode::Multipoint { coord, points } => {
                let coord_range = self.ir_range(*coord, random_state)?;
                if coord_range.is_nai() || points.is_empty() {
                    return Ok(Interval::INFINITE);
                }
                let mut min_v = f32::INFINITY;
                let mut max_v = f32::NEG_INFINITY;
                let last = points.len() - 1;
                let loc0 = f32::from_bits(points[0].0);
                let d0 = f32::from_bits(points[0].2);
                let val_ranges: Vec<Interval> = points
                    .iter()
                    .map(|p| self.ir_spline_range(p.1, random_state))
                    .collect::<Result<Vec<_>, _>>()?;
                if coord_range.min < loc0 {
                    let e1 = val_ranges[0].min + d0 * (coord_range.min - loc0);
                    let e2 = val_ranges[0].max + d0 * (coord_range.min - loc0);
                    min_v = min_v.min(e1.min(e2));
                    max_v = max_v.max(e1.max(e2));
                }
                let loc_last = f32::from_bits(points[last].0);
                let d_last = f32::from_bits(points[last].2);
                if coord_range.max > loc_last {
                    let e1 = val_ranges[last].min + d_last * (coord_range.max - loc_last);
                    let e2 = val_ranges[last].max + d_last * (coord_range.max - loc_last);
                    min_v = min_v.min(e1.min(e2));
                    max_v = max_v.max(e1.max(e2));
                }
                for r in &val_ranges {
                    min_v = min_v.min(r.min);
                    max_v = max_v.max(r.max);
                }
                for i in 0..last {
                    let x1 = f32::from_bits(points[i].0);
                    let x2 = f32::from_bits(points[i + 1].0);
                    let dx = x2 - x1;
                    let r1 = val_ranges[i];
                    let r2 = val_ranges[i + 1];
                    let d1 = f32::from_bits(points[i].2);
                    let d2 = f32::from_bits(points[i + 1].2);
                    if d1 != 0.0 || d2 != 0.0 {
                        let p1 = d1 * dx;
                        let p2 = d2 * dx;
                        let min_l1 = r1.min.min(r2.min);
                        let max_l1 = r1.max.max(r2.max);
                        let min_a = p1 - r2.max + r1.min;
                        let max_a = p1 - r2.min + r1.max;
                        let min_b = -p2 + r2.min - r1.max;
                        let max_b = -p2 + r2.max - r1.min;
                        min_v = min_v.min(min_l1 + 0.25 * min_a.min(min_b));
                        max_v = max_v.max(max_l1 + 0.25 * max_a.max(max_b));
                    }
                }
                Ok(Interval::of(min_v, max_v))
            }
        }
    }

    fn get_or_create_noise(
        &mut self,
        key: NoiseKey,
        random_state: &mut VanillaRandomState,
    ) -> Result<usize, DensityError> {
        if let Some(&idx) = self.noise_indices.get(&key) {
            return Ok(idx);
        }
        let sampler = random_state.create_noise_sampler(key)?.clone();
        let idx = self.noises.len();
        self.noises.push(sampler);
        self.noise_indices.insert(key, idx);
        Ok(idx)
    }

    fn get_or_create_blended(
        &mut self,
        xz_scale: u64,
        y_scale: u64,
        xz_factor: u64,
        y_factor: u64,
        smear: u64,
        random_state: &mut VanillaRandomState,
    ) -> Result<usize, DensityError> {
        let key = (xz_scale, y_scale, xz_factor, y_factor, smear);
        if let Some(&idx) = self.blended_keys.get(&key) {
            return Ok(idx);
        }
        let mut rng = random_state.create_random("minecraft:terrain");
        let sampler = BlendedNoiseSampler::new(
            &mut rng,
            f64::from_bits(xz_scale),
            f64::from_bits(y_scale),
            f64::from_bits(xz_factor),
            f64::from_bits(y_factor),
            f64::from_bits(smear),
        )?;
        let idx = self.blended_noises.len();
        self.blended_noises.push(sampler);
        self.blended_keys.insert(key, idx);
        Ok(idx)
    }

    fn ensure_end_island_noise(
        &mut self,
        random_state: &VanillaRandomState,
    ) -> Result<(), DensityError> {
        if self.end_island_noise.is_none() {
            let mut rng = random_state.create_end_island_random();
            rng.consume_count(17_292);
            self.end_island_noise = Some(SimplexNoise::new(&mut rng, true)?);
        }
        Ok(())
    }

    fn push_op(&mut self, op: CompiledOp) -> usize {
        let idx = self.ops.len();
        self.ops.push(op);
        idx
    }

    fn emit_compiled(
        &mut self,
        ir_idx: usize,
        random_state: &mut VanillaRandomState,
    ) -> Result<usize, DensityError> {
        let ir = self.ir_nodes[ir_idx].clone();
        let op = match ir {
            IrOp::Constant(bits) => CompiledOp::Constant(f32::from_bits(bits)),
            IrOp::Unary { op, input } => {
                let inp = self.emit_compiled(input, random_state)?;
                CompiledOp::Unary { op, input: inp }
            }
            IrOp::Binary { op, left, right } => {
                let left_ir = self.ir_nodes[left].clone();
                let right_ir = self.ir_nodes[right].clone();
                match op {
                    BinaryOp::Add => {
                        if let IrOp::Constant(bits) = left_ir {
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::ConstAdd {
                                left: r,
                                right: f32::from_bits(bits),
                            }
                        } else if let IrOp::Constant(bits) = right_ir {
                            let l = self.emit_compiled(left, random_state)?;
                            CompiledOp::ConstAdd {
                                left: l,
                                right: f32::from_bits(bits),
                            }
                        } else {
                            let l = self.emit_compiled(left, random_state)?;
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::Add { left: l, right: r }
                        }
                    }
                    BinaryOp::Sub => {
                        if let IrOp::Constant(bits) = left_ir {
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::ConstSub {
                                left: f32::from_bits(bits),
                                right: r,
                            }
                        } else if let IrOp::Constant(bits) = right_ir {
                            let l = self.emit_compiled(left, random_state)?;
                            CompiledOp::ConstAdd {
                                left: l,
                                right: -f32::from_bits(bits),
                            }
                        } else {
                            let l = self.emit_compiled(left, random_state)?;
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::Sub { left: l, right: r }
                        }
                    }
                    BinaryOp::Mul => {
                        if let IrOp::Constant(bits) = left_ir {
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::ConstMul {
                                left: r,
                                right: f32::from_bits(bits),
                            }
                        } else if let IrOp::Constant(bits) = right_ir {
                            let l = self.emit_compiled(left, random_state)?;
                            CompiledOp::ConstMul {
                                left: l,
                                right: f32::from_bits(bits),
                            }
                        } else {
                            let l = self.emit_compiled(left, random_state)?;
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::Mul { left: l, right: r }
                        }
                    }
                    BinaryOp::Div => {
                        if let IrOp::Constant(bits) = left_ir {
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::ConstDiv {
                                left: f32::from_bits(bits),
                                right: r,
                            }
                        } else if let IrOp::Constant(bits) = right_ir {
                            let l = self.emit_compiled(left, random_state)?;
                            CompiledOp::ConstMul {
                                left: l,
                                right: 1.0 / f32::from_bits(bits),
                            }
                        } else {
                            let l = self.emit_compiled(left, random_state)?;
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::Div { left: l, right: r }
                        }
                    }
                    BinaryOp::Min => {
                        let lr = self.ir_range(left, random_state)?;
                        let rr = self.ir_range(right, random_state)?;
                        if lr.max < rr.min {
                            return self.emit_compiled(left, random_state);
                        }
                        if rr.max < lr.min {
                            return self.emit_compiled(right, random_state);
                        }
                        if let IrOp::Constant(bits) = left_ir {
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::ConstMin {
                                left: r,
                                right: f32::from_bits(bits),
                            }
                        } else if let IrOp::Constant(bits) = right_ir {
                            let l = self.emit_compiled(left, random_state)?;
                            CompiledOp::ConstMin {
                                left: l,
                                right: f32::from_bits(bits),
                            }
                        } else {
                            let l = self.emit_compiled(left, random_state)?;
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::Min {
                                left: l,
                                right: r,
                                right_min: rr.min,
                            }
                        }
                    }
                    BinaryOp::Max => {
                        let lr = self.ir_range(left, random_state)?;
                        let rr = self.ir_range(right, random_state)?;
                        if lr.min > rr.max {
                            return self.emit_compiled(left, random_state);
                        }
                        if rr.min > lr.max {
                            return self.emit_compiled(right, random_state);
                        }
                        if let IrOp::Constant(bits) = left_ir {
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::ConstMax {
                                left: r,
                                right: f32::from_bits(bits),
                            }
                        } else if let IrOp::Constant(bits) = right_ir {
                            let l = self.emit_compiled(left, random_state)?;
                            CompiledOp::ConstMax {
                                left: l,
                                right: f32::from_bits(bits),
                            }
                        } else {
                            let l = self.emit_compiled(left, random_state)?;
                            let r = self.emit_compiled(right, random_state)?;
                            CompiledOp::Max {
                                left: l,
                                right: r,
                                right_max: rr.max,
                            }
                        }
                    }
                }
            }
            IrOp::Clamp { input, min, max } => {
                let inp = self.emit_compiled(input, random_state)?;
                CompiledOp::Clamp {
                    input: inp,
                    min: f32::from_bits(min),
                    max: f32::from_bits(max),
                }
            }
            IrOp::Lerp {
                alpha,
                first,
                second,
            } => {
                let a = self.emit_compiled(alpha, random_state)?;
                if let IrOp::Constant(bits) = self.ir_nodes[first] {
                    let s = self.emit_compiled(second, random_state)?;
                    CompiledOp::ConstFirstLerp {
                        alpha: a,
                        first: f32::from_bits(bits),
                        second: s,
                    }
                } else if let IrOp::Constant(bits) = self.ir_nodes[second] {
                    let f = self.emit_compiled(first, random_state)?;
                    CompiledOp::ConstSecondLerp {
                        alpha: a,
                        first: f,
                        second: f32::from_bits(bits),
                    }
                } else {
                    let f = self.emit_compiled(first, random_state)?;
                    let s = self.emit_compiled(second, random_state)?;
                    CompiledOp::Lerp {
                        alpha: a,
                        first: f,
                        second: s,
                    }
                }
            }
            IrOp::RangeChoice {
                input,
                min_inc,
                max_exc,
                when_in,
                when_out,
            } => {
                let inp = self.emit_compiled(input, random_state)?;
                if let (IrOp::Constant(in_b), IrOp::Constant(out_b)) =
                    (&self.ir_nodes[when_in], &self.ir_nodes[when_out])
                {
                    CompiledOp::RangeChoiceConst {
                        input: inp,
                        min_inc: f32::from_bits(min_inc),
                        max_exc: f32::from_bits(max_exc),
                        when_in: f32::from_bits(*in_b),
                        when_out: f32::from_bits(*out_b),
                    }
                } else {
                    let wi = self.emit_compiled(when_in, random_state)?;
                    let wo = self.emit_compiled(when_out, random_state)?;
                    CompiledOp::RangeChoice {
                        input: inp,
                        min_inc: f32::from_bits(min_inc),
                        max_exc: f32::from_bits(max_exc),
                        when_in: wi,
                        when_out: wo,
                    }
                }
            }
            IrOp::IntervalSelect {
                input,
                thresholds,
                functions,
            } => {
                let inp = self.emit_compiled(input, random_state)?;
                if thresholds.len() == 1 {
                    let below = self.emit_compiled(functions[0], random_state)?;
                    let above = self.emit_compiled(functions[1], random_state)?;
                    CompiledOp::IntervalSelectSingle {
                        input: inp,
                        threshold: f32::from_bits(thresholds[0]),
                        if_below: below,
                        if_above: above,
                    }
                } else {
                    let th_start = self.thresholds.len();
                    for b in &thresholds {
                        self.thresholds.push(f32::from_bits(*b));
                    }
                    let mut compiled_fns = Vec::with_capacity(functions.len());
                    for f in functions {
                        compiled_fns.push(self.emit_compiled(f, random_state)?);
                    }
                    let fn_start = self.functions.len();
                    self.functions.extend(compiled_fns);
                    CompiledOp::IntervalSelect {
                        input: inp,
                        thresholds_start: th_start,
                        thresholds_len: thresholds.len(),
                        functions_start: fn_start,
                        functions_len: self.functions.len() - fn_start,
                    }
                }
            }
            IrOp::Gradient {
                axis,
                tiling,
                from_coord,
                to_coord,
                from_val,
                to_val,
            } => {
                let range = to_coord - from_coord;
                let fv = f32::from_bits(from_val);
                let tv = f32::from_bits(to_val);
                let factor = (tv - fv) / (range as f32);
                match tiling {
                    TilingMode::ClampToEdge => CompiledOp::GradientClamped {
                        axis,
                        from_coord,
                        min_coord: from_coord.min(to_coord),
                        max_coord: from_coord.max(to_coord),
                        from_val: fv,
                        factor,
                    },
                    TilingMode::Repeat => CompiledOp::GradientRepeat {
                        axis,
                        from_coord,
                        range,
                        from_val: fv,
                        factor,
                    },
                    TilingMode::MirroredRepeat => CompiledOp::GradientMirrored {
                        axis,
                        from_coord,
                        range,
                        from_val: fv,
                        factor,
                    },
                }
            }
            IrOp::Noise {
                noise,
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
            } => {
                let noise_idx = self.get_or_create_noise(noise, random_state)?;
                let xz = f64::from_bits(xz_scale);
                let y = f64::from_bits(y_scale);
                let is_zero = |nodes: &[IrOp], idx: usize| matches!(nodes[idx], IrOp::Constant(b) if f32::from_bits(b) == 0.0);
                if is_zero(&self.ir_nodes, shift_x)
                    && is_zero(&self.ir_nodes, shift_y)
                    && is_zero(&self.ir_nodes, shift_z)
                {
                    CompiledOp::NoiseUnshifted {
                        noise_idx,
                        xz_scale: xz,
                        y_scale: y,
                    }
                } else {
                    let shift_y_zero = is_zero(&self.ir_nodes, shift_y);
                    let sx = self.emit_compiled(shift_x, random_state)?;
                    let sz = self.emit_compiled(shift_z, random_state)?;
                    if shift_y_zero {
                        CompiledOp::NoiseShiftedXz {
                            noise_idx,
                            xz_scale: xz,
                            y_scale: y,
                            shift_x: sx,
                            shift_z: sz,
                        }
                    } else {
                        let sy = self.emit_compiled(shift_y, random_state)?;
                        CompiledOp::NoiseShiftedXyz {
                            noise_idx,
                            xz_scale: xz,
                            y_scale: y,
                            shift_x: sx,
                            shift_y: sy,
                            shift_z: sz,
                        }
                    }
                }
            }
            IrOp::ShiftA(noise) => {
                let noise_idx = self.get_or_create_noise(noise, random_state)?;
                CompiledOp::ShiftA { noise_idx }
            }
            IrOp::ShiftB(noise) => {
                let noise_idx = self.get_or_create_noise(noise, random_state)?;
                CompiledOp::ShiftB { noise_idx }
            }
            IrOp::OldBlendedNoise {
                xz_scale,
                y_scale,
                xz_factor,
                y_factor,
                smear_scale_multiplier,
            } => {
                let blended_idx = self.get_or_create_blended(
                    xz_scale,
                    y_scale,
                    xz_factor,
                    y_factor,
                    smear_scale_multiplier,
                    random_state,
                )?;
                CompiledOp::OldBlendedNoise { blended_idx }
            }
            IrOp::EndOuterIslands => {
                self.ensure_end_island_noise(random_state)?;
                CompiledOp::EndOuterIslands
            }
            IrOp::DistanceToPoint { point, metric } => {
                CompiledOp::DistanceToPoint { point, metric }
            }
            IrOp::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                let d = self.emit_compiled(density, random_state)?;
                let u = self.emit_compiled(upper_bound, random_state)?;
                CompiledOp::FindTopSurface {
                    density: d,
                    upper_bound: u,
                    lower_bound,
                    cell_height,
                }
            }
            IrOp::Slice {
                axis,
                coordinate,
                input,
            } => {
                if let IrOp::Slice {
                    axis: inner_axis,
                    coordinate: inner_coord,
                    input: inner_input,
                } = self.ir_nodes[input]
                    && ((axis == Axis::X && inner_axis == Axis::Z)
                        || (axis == Axis::Z && inner_axis == Axis::X))
                {
                    let (x, z) = if axis == Axis::X {
                        (coordinate, inner_coord)
                    } else {
                        (inner_coord, coordinate)
                    };
                    let inp = self.emit_compiled(inner_input, random_state)?;
                    return Ok(self.push_op(CompiledOp::SliceXz { x, z, input: inp }));
                }
                let inp = self.emit_compiled(input, random_state)?;
                match axis {
                    Axis::X => CompiledOp::SliceX {
                        coordinate,
                        input: inp,
                    },
                    Axis::Y => CompiledOp::SliceY {
                        coordinate,
                        input: inp,
                    },
                    Axis::Z => CompiledOp::SliceZ {
                        coordinate,
                        input: inp,
                    },
                }
            }
            IrOp::Spline(sp_ir) => {
                let mut coord_map: BTreeMap<usize, usize> = BTreeMap::new();
                let mut coord_ir_list: Vec<usize> = Vec::new();
                let root_spline =
                    self.emit_compiled_spline(sp_ir, &mut coord_map, &mut coord_ir_list)?;
                let mut compiled_coords = Vec::with_capacity(coord_ir_list.len());
                for c_ir in coord_ir_list {
                    compiled_coords.push(self.emit_compiled(c_ir, random_state)?);
                }
                let coords_start = self.spline_coords.len();
                let coords_len = compiled_coords.len();
                self.spline_coords.extend(compiled_coords);
                CompiledOp::Spline {
                    root_spline,
                    coords_start,
                    coords_len,
                }
            }
            IrOp::PreparedCache {
                cache_id, inner, ..
            } => {
                if let Some(&existing_op) = self.compiled_cache_ops.get(&cache_id) {
                    return Ok(existing_op);
                }
                let inp = self.emit_compiled(inner, random_state)?;
                let op_idx = self.push_op(CompiledOp::PreparedCache {
                    cache_id,
                    input: inp,
                });
                self.compiled_cache_ops.insert(cache_id, op_idx);
                return Ok(op_idx);
            }
            IrOp::Interpolated {
                input,
                cell_size_xz,
                cell_size_y,
            } => {
                let inp = self.emit_compiled(input, random_state)?;
                CompiledOp::Interpolated {
                    input: inp,
                    cell_size_xz,
                    cell_size_y,
                    inv_xz: 1.0 / (cell_size_xz as f32),
                    inv_y: 1.0 / (cell_size_y as f32),
                }
            }
            IrOp::BlendAlpha => CompiledOp::BlendAlpha,
            IrOp::BlendOffset => CompiledOp::BlendOffset,
            IrOp::BlendDensity(input) => {
                let inp = self.emit_compiled(input, random_state)?;
                CompiledOp::BlendDensity { input: inp }
            }
            IrOp::Beardifier => CompiledOp::Beardifier,
        };
        Ok(self.push_op(op))
    }

    fn emit_compiled_spline(
        &mut self,
        sp_ir: usize,
        coord_map: &mut BTreeMap<usize, usize>,
        coord_ir_list: &mut Vec<usize>,
    ) -> Result<usize, DensityError> {
        let sp = self.ir_splines[sp_ir].clone();
        let compiled = match sp {
            IrSplineNode::Constant(bits) => CompiledSpline::Constant(f32::from_bits(bits)),
            IrSplineNode::Multipoint { coord, points } => {
                let coord_slot = if let Some(&slot) = coord_map.get(&coord) {
                    slot
                } else {
                    let slot = coord_ir_list.len();
                    coord_ir_list.push(coord);
                    coord_map.insert(coord, slot);
                    slot
                };
                let mut compiled_pts = Vec::with_capacity(points.len());
                for (loc_b, val_sp, deriv_b) in points {
                    let val_compiled =
                        self.emit_compiled_spline(val_sp, coord_map, coord_ir_list)?;
                    compiled_pts.push(CompiledSplinePoint {
                        location: f32::from_bits(loc_b),
                        value: val_compiled,
                        derivative: f32::from_bits(deriv_b),
                    });
                }
                let points_start = self.spline_points.len();
                let points_len = compiled_pts.len();
                self.spline_points.extend(compiled_pts);
                CompiledSpline::Multipoint {
                    coord_slot,
                    points_start,
                    points_len,
                }
            }
        };
        let idx = self.splines.len();
        self.splines.push(compiled);
        Ok(idx)
    }

    // -----------------------------------------------------------------------
    // Scalar & Volume Evaluation
    // -----------------------------------------------------------------------

    #[inline]
    pub fn sample_value(
        &self,
        ctx: &mut SamplerContext<'_>,
        func: CompiledDensityRef,
        bx: i32,
        by: i32,
        bz: i32,
    ) -> f32 {
        self.eval_value(ctx, func.0 as usize, bx, by, bz)
    }

    pub fn sample_volume_into(
        &self,
        ctx: &mut SamplerContext<'_>,
        func: CompiledDensityRef,
        volume: DensityVolume,
        out: &mut [f32],
    ) -> Result<(), DensityError> {
        if out.len() != volume.size() {
            return Err(DensityError::BufferSizeMismatch);
        }
        self.eval_volume(ctx, func.0 as usize, volume, out);
        Ok(())
    }

    fn eval_unary(op: UnaryOp, x: f32) -> f32 {
        match op {
            UnaryOp::Abs => x.abs(),
            UnaryOp::Square => x * x,
            UnaryOp::Cube => x * x * x,
            UnaryOp::HalfNegative => {
                if x > 0.0 {
                    x
                } else {
                    x * 0.5
                }
            }
            UnaryOp::QuarterNegative => {
                if x > 0.0 {
                    x
                } else {
                    x * 0.25
                }
            }
            UnaryOp::Negate => -x,
            UnaryOp::Squeeze => {
                let c = x.clamp(-1.0, 1.0);
                c / 2.0 - (c * c * c) / 24.0
            }
        }
    }

    fn eval_value(
        &self,
        ctx: &mut SamplerContext<'_>,
        op_idx: usize,
        bx: i32,
        by: i32,
        bz: i32,
    ) -> f32 {
        match self.ops[op_idx] {
            CompiledOp::Constant(v) => v,
            CompiledOp::Unary { op, input } => {
                Self::eval_unary(op, self.eval_value(ctx, input, bx, by, bz))
            }
            CompiledOp::ConstAdd { left, right } => self.eval_value(ctx, left, bx, by, bz) + right,
            CompiledOp::Add { left, right } => {
                self.eval_value(ctx, left, bx, by, bz) + self.eval_value(ctx, right, bx, by, bz)
            }
            CompiledOp::ConstSub { left, right } => left - self.eval_value(ctx, right, bx, by, bz),
            CompiledOp::Sub { left, right } => {
                self.eval_value(ctx, left, bx, by, bz) - self.eval_value(ctx, right, bx, by, bz)
            }
            CompiledOp::ConstMul { left, right } => self.eval_value(ctx, left, bx, by, bz) * right,
            CompiledOp::Mul { left, right } => {
                let l = self.eval_value(ctx, left, bx, by, bz);
                if l == 0.0 {
                    0.0
                } else {
                    l * self.eval_value(ctx, right, bx, by, bz)
                }
            }
            CompiledOp::ConstDiv { left, right } => left / self.eval_value(ctx, right, bx, by, bz),
            CompiledOp::Div { left, right } => {
                let l = self.eval_value(ctx, left, bx, by, bz);
                if l == 0.0 {
                    0.0
                } else {
                    l / self.eval_value(ctx, right, bx, by, bz)
                }
            }
            CompiledOp::ConstMin { left, right } => {
                java_min(self.eval_value(ctx, left, bx, by, bz), right)
            }
            CompiledOp::Min {
                left,
                right,
                right_min,
            } => {
                let l = self.eval_value(ctx, left, bx, by, bz);
                if l <= right_min {
                    l
                } else {
                    java_min(l, self.eval_value(ctx, right, bx, by, bz))
                }
            }
            CompiledOp::ConstMax { left, right } => {
                java_max(self.eval_value(ctx, left, bx, by, bz), right)
            }
            CompiledOp::Max {
                left,
                right,
                right_max,
            } => {
                let l = self.eval_value(ctx, left, bx, by, bz);
                if l >= right_max {
                    l
                } else {
                    java_max(l, self.eval_value(ctx, right, bx, by, bz))
                }
            }
            CompiledOp::Clamp { input, min, max } => {
                java_clamp(self.eval_value(ctx, input, bx, by, bz), min, max)
            }
            CompiledOp::ConstFirstLerp {
                alpha,
                first,
                second,
            } => {
                let a = self.eval_value(ctx, alpha, bx, by, bz);
                if a == 0.0 {
                    first
                } else if a == 1.0 {
                    self.eval_value(ctx, second, bx, by, bz)
                } else {
                    mth_lerp(a, first, self.eval_value(ctx, second, bx, by, bz))
                }
            }
            CompiledOp::ConstSecondLerp {
                alpha,
                first,
                second,
            } => {
                let a = self.eval_value(ctx, alpha, bx, by, bz);
                if a == 0.0 {
                    self.eval_value(ctx, first, bx, by, bz)
                } else if a == 1.0 {
                    second
                } else {
                    mth_lerp(a, self.eval_value(ctx, first, bx, by, bz), second)
                }
            }
            CompiledOp::Lerp {
                alpha,
                first,
                second,
            } => {
                let a = self.eval_value(ctx, alpha, bx, by, bz);
                if a == 0.0 {
                    self.eval_value(ctx, first, bx, by, bz)
                } else if a == 1.0 {
                    self.eval_value(ctx, second, bx, by, bz)
                } else {
                    let f = self.eval_value(ctx, first, bx, by, bz);
                    let s = self.eval_value(ctx, second, bx, by, bz);
                    mth_lerp(a, f, s)
                }
            }
            CompiledOp::RangeChoiceConst {
                input,
                min_inc,
                max_exc,
                when_in,
                when_out,
            } => {
                let v = self.eval_value(ctx, input, bx, by, bz);
                if v >= min_inc && v < max_exc {
                    when_in
                } else {
                    when_out
                }
            }
            CompiledOp::RangeChoice {
                input,
                min_inc,
                max_exc,
                when_in,
                when_out,
            } => {
                let v = self.eval_value(ctx, input, bx, by, bz);
                if v >= min_inc && v < max_exc {
                    self.eval_value(ctx, when_in, bx, by, bz)
                } else {
                    self.eval_value(ctx, when_out, bx, by, bz)
                }
            }
            CompiledOp::IntervalSelectSingle {
                input,
                threshold,
                if_below,
                if_above,
            } => {
                let v = self.eval_value(ctx, input, bx, by, bz);
                if v < threshold {
                    self.eval_value(ctx, if_below, bx, by, bz)
                } else {
                    self.eval_value(ctx, if_above, bx, by, bz)
                }
            }
            CompiledOp::IntervalSelect {
                input,
                thresholds_start,
                thresholds_len,
                functions_start,
                functions_len,
            } => {
                let v = self.eval_value(ctx, input, bx, by, bz);
                let mut chosen = functions_len - 1;
                for i in 0..thresholds_len {
                    if v < self.thresholds[thresholds_start + i] {
                        chosen = i;
                        break;
                    }
                }
                let fn_op = self.functions[functions_start + chosen];
                self.eval_value(ctx, fn_op, bx, by, bz)
            }
            CompiledOp::GradientClamped {
                axis,
                from_coord,
                min_coord,
                max_coord,
                from_val,
                factor,
            } => {
                let c = axis.choose(bx, by, bz);
                let rel = c.clamp(min_coord, max_coord) - from_coord;
                from_val + (rel as f32) * factor
            }
            CompiledOp::GradientRepeat {
                axis,
                from_coord,
                range,
                from_val,
                factor,
            } => {
                let rel = axis.choose(bx, by, bz) - from_coord;
                from_val + (rel.rem_euclid(range) as f32) * factor
            }
            CompiledOp::GradientMirrored {
                axis,
                from_coord,
                range,
                from_val,
                factor,
            } => {
                let rel = axis.choose(bx, by, bz) - from_coord;
                let tile = rel.div_euclid(range);
                let local = rel - tile * range;
                if (tile & 1) == 0 {
                    from_val + (local as f32) * factor
                } else {
                    from_val + ((range - local) as f32) * factor
                }
            }
            CompiledOp::NoiseUnshifted {
                noise_idx,
                xz_scale,
                y_scale,
            } => self.noises[noise_idx].sample(
                f64::from(bx) * xz_scale,
                f64::from(by) * y_scale,
                f64::from(bz) * xz_scale,
            ),
            CompiledOp::NoiseShiftedXz {
                noise_idx,
                xz_scale,
                y_scale,
                shift_x,
                shift_z,
            } => {
                let ox = f64::from(self.eval_value(ctx, shift_x, bx, by, bz));
                let oz = f64::from(self.eval_value(ctx, shift_z, bx, by, bz));
                self.noises[noise_idx].sample(
                    f64::from(bx) * xz_scale + ox,
                    f64::from(by) * y_scale,
                    f64::from(bz) * xz_scale + oz,
                )
            }
            CompiledOp::NoiseShiftedXyz {
                noise_idx,
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
            } => {
                let ox = f64::from(self.eval_value(ctx, shift_x, bx, by, bz));
                let oy = f64::from(self.eval_value(ctx, shift_y, bx, by, bz));
                let oz = f64::from(self.eval_value(ctx, shift_z, bx, by, bz));
                self.noises[noise_idx].sample(
                    f64::from(bx) * xz_scale + ox,
                    f64::from(by) * y_scale + oy,
                    f64::from(bz) * xz_scale + oz,
                )
            }
            CompiledOp::ShiftA { noise_idx } => {
                self.noises[noise_idx].sample(f64::from(bx) * 0.25, 0.0, f64::from(bz) * 0.25) * 4.0
            }
            CompiledOp::ShiftB { noise_idx } => {
                self.noises[noise_idx].sample(f64::from(bz) * 0.25, f64::from(bx) * 0.25, 0.0) * 4.0
            }
            CompiledOp::OldBlendedNoise { blended_idx } => {
                self.blended_noises[blended_idx].sample(bx, by, bz)
            }
            CompiledOp::EndOuterIslands => self.eval_end_islands(bx, bz),
            CompiledOp::DistanceToPoint { point, metric } => metric.compute(
                (point[0] - bx) as f32,
                (point[1] - by) as f32,
                (point[2] - bz) as f32,
            ),
            CompiledOp::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                let ub = self.eval_value(ctx, upper_bound, bx, by, bz);
                self.find_surface_from(ctx, density, bx, bz, ub, lower_bound, cell_height)
            }
            CompiledOp::SliceX { coordinate, input } => {
                self.eval_value(ctx, input, coordinate, by, bz)
            }
            CompiledOp::SliceY { coordinate, input } => {
                self.eval_value(ctx, input, bx, coordinate, bz)
            }
            CompiledOp::SliceZ { coordinate, input } => {
                self.eval_value(ctx, input, bx, by, coordinate)
            }
            CompiledOp::SliceXz { x, z, input } => self.eval_value(ctx, input, x, by, z),
            CompiledOp::Spline {
                root_spline,
                coords_start,
                coords_len,
            } => {
                let mut cached = [f32::NAN; 16];
                let mut extra = if coords_len > 16 {
                    vec![f32::NAN; coords_len]
                } else {
                    Vec::new()
                };
                let slice = if coords_len <= 16 {
                    &mut cached[..coords_len]
                } else {
                    &mut extra[..coords_len]
                };
                self.eval_spline_point(ctx, root_spline, coords_start, slice, bx, by, bz)
            }
            CompiledOp::PreparedCache { cache_id, input } => {
                if !ctx.enable_caches {
                    return self.eval_value(ctx, input, bx, by, bz);
                }
                if ctx.cache_cells.len() <= cache_id {
                    ctx.cache_cells
                        .resize_with(cache_id + 1, CacheCell::default);
                }
                let cell = &ctx.cache_cells[cache_id];
                if cell.value_key == Some([bx, by, bz]) {
                    return cell.value;
                }
                if let Some(vol) = cell.volume
                    && let Some(idx) = vol.index_of_block(bx, by, bz)
                    && let Some(&val) = cell.buffer.get(idx)
                {
                    return val;
                }
                let val = self.eval_value(ctx, input, bx, by, bz);
                let cell = &mut ctx.cache_cells[cache_id];
                cell.value_key = Some([bx, by, bz]);
                cell.value = val;
                val
            }
            CompiledOp::Interpolated {
                input,
                cell_size_xz,
                cell_size_y,
                inv_xz,
                inv_y,
            } => {
                let xin = bx.rem_euclid(cell_size_xz);
                let yin = by.rem_euclid(cell_size_y);
                let zin = bz.rem_euclid(cell_size_xz);
                if xin == 0 && yin == 0 && zin == 0 {
                    return self.eval_value(ctx, input, bx, by, bz);
                }
                let vol = DensityVolume {
                    size_x: 2,
                    size_y: 2,
                    size_z: 2,
                    min_x: bx - xin,
                    min_y: by - yin,
                    min_z: bz - zin,
                    step_x: cell_size_xz,
                    step_y: cell_size_y,
                    step_z: cell_size_xz,
                };
                let mut buf = ctx.acquire_buffer(8);
                self.eval_volume(ctx, input, vol, &mut buf);
                let out = mth_lerp3(
                    (xin as f32) * inv_xz,
                    (yin as f32) * inv_y,
                    (zin as f32) * inv_xz,
                    buf[vol.index_unchecked(0, 0, 0)],
                    buf[vol.index_unchecked(1, 0, 0)],
                    buf[vol.index_unchecked(0, 1, 0)],
                    buf[vol.index_unchecked(1, 1, 0)],
                    buf[vol.index_unchecked(0, 0, 1)],
                    buf[vol.index_unchecked(1, 0, 1)],
                    buf[vol.index_unchecked(0, 1, 1)],
                    buf[vol.index_unchecked(1, 1, 1)],
                );
                ctx.release_buffer(buf);
                out
            }
            CompiledOp::BlendAlpha => ctx.hook.blend_alpha(bx, bz),
            CompiledOp::BlendOffset => ctx.hook.blend_offset(bx, bz),
            CompiledOp::BlendDensity { input } => {
                let v = self.eval_value(ctx, input, bx, by, bz);
                ctx.hook.blend_density(bx, by, bz, v)
            }
            CompiledOp::Beardifier => ctx.hook.beardifier(bx, by, bz),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_spline_point(
        &self,
        ctx: &mut SamplerContext<'_>,
        sp_idx: usize,
        coords_start: usize,
        cached_coords: &mut [f32],
        bx: i32,
        by: i32,
        bz: i32,
    ) -> f32 {
        match self.splines[sp_idx] {
            CompiledSpline::Constant(v) => v,
            CompiledSpline::Multipoint {
                coord_slot,
                points_start,
                points_len,
            } => {
                let input = if !cached_coords[coord_slot].is_nan() {
                    cached_coords[coord_slot]
                } else {
                    let op = self.spline_coords[coords_start + coord_slot];
                    let v = self.eval_value(ctx, op, bx, by, bz);
                    cached_coords[coord_slot] = v;
                    v
                };
                let pts = &self.spline_points[points_start..points_start + points_len];
                let start = Self::find_spline_interval(pts, input);
                let last = pts.len() - 1;
                if start < 0 {
                    let val = self.eval_spline_point(
                        ctx,
                        pts[0].value,
                        coords_start,
                        cached_coords,
                        bx,
                        by,
                        bz,
                    );
                    let d = pts[0].derivative;
                    if d == 0.0 {
                        val
                    } else {
                        val + d * (input - pts[0].location)
                    }
                } else if start as usize == last {
                    let val = self.eval_spline_point(
                        ctx,
                        pts[last].value,
                        coords_start,
                        cached_coords,
                        bx,
                        by,
                        bz,
                    );
                    let d = pts[last].derivative;
                    if d == 0.0 {
                        val
                    } else {
                        val + d * (input - pts[last].location)
                    }
                } else {
                    let s = start as usize;
                    let p1 = pts[s];
                    let p2 = pts[s + 1];
                    let t = (input - p1.location) / (p2.location - p1.location);
                    let y1 = self.eval_spline_point(
                        ctx,
                        p1.value,
                        coords_start,
                        cached_coords,
                        bx,
                        by,
                        bz,
                    );
                    let y2 = self.eval_spline_point(
                        ctx,
                        p2.value,
                        coords_start,
                        cached_coords,
                        bx,
                        by,
                        bz,
                    );
                    let dx = p2.location - p1.location;
                    let a = p1.derivative * dx - (y2 - y1);
                    let b = -p2.derivative * dx + (y2 - y1);
                    mth_lerp(t, y1, y2) + t * (1.0 - t) * mth_lerp(t, a, b)
                }
            }
        }
    }

    #[inline]
    fn find_spline_interval(pts: &[CompiledSplinePoint], input: f32) -> isize {
        let mut from = 0_usize;
        let mut len = pts.len();
        while len > 0 {
            let half = len / 2;
            let mid = from + half;
            if input < pts[mid].location {
                len = half;
            } else {
                from = mid + 1;
                len -= half + 1;
            }
        }
        (from as isize) - 1
    }

    #[allow(clippy::too_many_arguments)]
    fn find_surface_from(
        &self,
        ctx: &mut SamplerContext<'_>,
        density_op: usize,
        bx: i32,
        bz: i32,
        upper_bound: f32,
        lower_bound: i32,
        cell_height: i32,
    ) -> f32 {
        let top_y = ((upper_bound / (cell_height as f32)).floor() as i32) * cell_height;
        if top_y <= lower_bound {
            return lower_bound as f32;
        }
        let mut probe_y = top_y;
        while probe_y >= lower_bound {
            if self.eval_value(ctx, density_op, bx, probe_y, bz) > 0.0 {
                return probe_y as f32;
            }
            probe_y -= cell_height;
        }
        lower_bound as f32
    }

    fn eval_end_islands(&self, bx: i32, bz: i32) -> f32 {
        let Some(noise) = &self.end_island_noise else {
            return 0.0;
        };
        let section_x = bx / 8;
        let section_z = bz / 8;
        let chunk_x = section_x / 2;
        let chunk_z = section_z / 2;
        let sub_x = section_x % 2;
        let sub_z = section_z % 2;
        let mut doffs = -100.0_f32;
        for xo in -12..=12_i32 {
            for zo in -12..=12_i32 {
                let tx = i64::from(chunk_x + xo);
                let tz = i64::from(chunk_z + zo);
                if tx * tx + tz * tz > 4096 && noise.get_2d(tx as f64, tz as f64) < -0.9 {
                    let island_size =
                        ((tx.abs() as f32) * 3439.0 + (tz.abs() as f32) * 147.0) % 13.0 + 9.0;
                    let xd = (sub_x - xo * 2) as f32;
                    let zd = (sub_z - zo * 2) as f32;
                    let new_doffs =
                        (100.0 - (xd * xd + zd * zd).sqrt() * island_size).clamp(-100.0, 80.0);
                    doffs = doffs.max(new_doffs);
                }
            }
        }
        (doffs - 8.0) / 128.0
    }

    fn eval_volume(
        &self,
        ctx: &mut SamplerContext<'_>,
        op_idx: usize,
        volume: DensityVolume,
        out: &mut [f32],
    ) {
        match self.ops[op_idx] {
            CompiledOp::Constant(v) => out.fill(v),
            CompiledOp::Unary { op, input } => {
                self.eval_volume(ctx, input, volume, out);
                for slot in out.iter_mut() {
                    *slot = Self::eval_unary(op, *slot);
                }
            }
            CompiledOp::ConstAdd { left, right } => {
                self.eval_volume(ctx, left, volume, out);
                for slot in out.iter_mut() {
                    *slot += right;
                }
            }
            CompiledOp::Add { left, right } => {
                self.eval_volume(ctx, left, volume, out);
                let mut r_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, right, volume, &mut r_buf);
                for (l, &r) in out.iter_mut().zip(&r_buf) {
                    *l += r;
                }
                ctx.release_buffer(r_buf);
            }
            CompiledOp::ConstSub { left, right } => {
                self.eval_volume(ctx, right, volume, out);
                for slot in out.iter_mut() {
                    *slot = left - *slot;
                }
            }
            CompiledOp::Sub { left, right } => {
                self.eval_volume(ctx, left, volume, out);
                let mut r_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, right, volume, &mut r_buf);
                for (l, &r) in out.iter_mut().zip(&r_buf) {
                    *l -= r;
                }
                ctx.release_buffer(r_buf);
            }
            CompiledOp::ConstMul { left, right } => {
                self.eval_volume(ctx, left, volume, out);
                for slot in out.iter_mut() {
                    *slot *= right;
                }
            }
            CompiledOp::Mul { left, right } => {
                self.eval_volume(ctx, left, volume, out);
                let mut r_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, right, volume, &mut r_buf);
                for (l, &r) in out.iter_mut().zip(&r_buf) {
                    *l *= r;
                }
                ctx.release_buffer(r_buf);
            }
            CompiledOp::ConstDiv { left, right } => {
                self.eval_volume(ctx, right, volume, out);
                for slot in out.iter_mut() {
                    *slot = left / *slot;
                }
            }
            CompiledOp::Div { left, right } => {
                self.eval_volume(ctx, left, volume, out);
                let mut r_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, right, volume, &mut r_buf);
                for (l, &r) in out.iter_mut().zip(&r_buf) {
                    *l /= r;
                }
                ctx.release_buffer(r_buf);
            }
            CompiledOp::ConstMin { left, right } => {
                self.eval_volume(ctx, left, volume, out);
                for slot in out.iter_mut() {
                    if right < *slot {
                        *slot = right;
                    }
                }
            }
            CompiledOp::Min { left, right, .. } => {
                self.eval_volume(ctx, left, volume, out);
                let mut r_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, right, volume, &mut r_buf);
                for (l, &r) in out.iter_mut().zip(&r_buf) {
                    if r < *l {
                        *l = r;
                    }
                }
                ctx.release_buffer(r_buf);
            }
            CompiledOp::ConstMax { left, right } => {
                self.eval_volume(ctx, left, volume, out);
                for slot in out.iter_mut() {
                    if right > *slot {
                        *slot = right;
                    }
                }
            }
            CompiledOp::Max { left, right, .. } => {
                self.eval_volume(ctx, left, volume, out);
                let mut r_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, right, volume, &mut r_buf);
                for (l, &r) in out.iter_mut().zip(&r_buf) {
                    if r > *l {
                        *l = r;
                    }
                }
                ctx.release_buffer(r_buf);
            }
            CompiledOp::Clamp { input, min, max } => {
                self.eval_volume(ctx, input, volume, out);
                for slot in out.iter_mut() {
                    *slot = java_clamp(*slot, min, max);
                }
            }
            CompiledOp::ConstFirstLerp {
                alpha,
                first,
                second,
            } => {
                self.eval_volume(ctx, alpha, volume, out);
                let mut s_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, second, volume, &mut s_buf);
                for (slot, &s) in out.iter_mut().zip(&s_buf) {
                    let a = *slot;
                    *slot = if a == 0.0 {
                        first
                    } else if a == 1.0 {
                        s
                    } else {
                        mth_lerp(a, first, s)
                    };
                }
                ctx.release_buffer(s_buf);
            }
            CompiledOp::ConstSecondLerp {
                alpha,
                first,
                second,
            } => {
                self.eval_volume(ctx, alpha, volume, out);
                let mut f_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, first, volume, &mut f_buf);
                for (slot, &f) in out.iter_mut().zip(&f_buf) {
                    let a = *slot;
                    *slot = if a == 0.0 {
                        f
                    } else if a == 1.0 {
                        second
                    } else {
                        mth_lerp(a, f, second)
                    };
                }
                ctx.release_buffer(f_buf);
            }
            CompiledOp::Lerp {
                alpha,
                first,
                second,
            } => {
                self.eval_volume(ctx, alpha, volume, out);
                let mut f_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, first, volume, &mut f_buf);
                let mut s_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, second, volume, &mut s_buf);
                for ((slot, &f), &s) in out.iter_mut().zip(&f_buf).zip(&s_buf) {
                    let a = *slot;
                    *slot = if a == 0.0 {
                        f
                    } else if a == 1.0 {
                        s
                    } else {
                        mth_lerp(a, f, s)
                    };
                }
                ctx.release_buffer(s_buf);
                ctx.release_buffer(f_buf);
            }
            CompiledOp::RangeChoiceConst {
                input,
                min_inc,
                max_exc,
                when_in,
                when_out,
            } => {
                self.eval_volume(ctx, input, volume, out);
                for slot in out.iter_mut() {
                    let v = *slot;
                    *slot = if v >= min_inc && v < max_exc {
                        when_in
                    } else {
                        when_out
                    };
                }
            }
            CompiledOp::RangeChoice {
                input,
                min_inc,
                max_exc,
                when_in,
                when_out,
            } => {
                self.eval_volume(ctx, when_in, volume, out);
                let mut in_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, input, volume, &mut in_buf);
                // A constant outside branch can be selected in place.
                if let CompiledOp::Constant(value) = self.ops[when_out] {
                    for (slot, &v) in out.iter_mut().zip(&in_buf) {
                        if v < min_inc || v >= max_exc {
                            *slot = value;
                        }
                    }
                    ctx.release_buffer(in_buf);
                    return;
                }
                // In the aligned Overworld grid, the underground branch often
                // has no consumers above sea level. Preserve the grid origin
                // and step so each remaining sample has identical coordinates.
                if ctx.enable_caches
                    && volume.step_y == 8
                    && (volume.size_y == 49
                        || ((2..49).contains(&volume.size_y)
                            && min_inc == -1_000_000.0
                            && max_exc == 1.5625))
                    && volume.min_y == -64
                    && volume.step_x == 4
                    && volume.step_z == 4
                    && !ctx.hook.has_blender()
                    && !ctx.hook.has_beardifier()
                {
                    let outside = |&v: &f32| v < min_inc || v >= max_exc;
                    let height = in_buf
                        .chunks_exact(volume.size_y)
                        .filter_map(|col| col.iter().rposition(outside))
                        .max()
                        .map_or(0, |y| (y + 1).max(2));
                    if height < volume.size_y {
                        if height > 0 {
                            let lower = DensityVolume {
                                size_y: height,
                                ..volume
                            };
                            let mut buf = ctx.acquire_buffer(lower.size());
                            self.eval_volume(ctx, when_out, lower, &mut buf);
                            for ((dst, src), mask) in out
                                .chunks_exact_mut(volume.size_y)
                                .zip(buf.chunks_exact(height))
                                .zip(in_buf.chunks_exact(volume.size_y))
                            {
                                for ((slot, &v), test) in dst.iter_mut().zip(src).zip(mask) {
                                    if outside(test) {
                                        *slot = v;
                                    }
                                }
                            }
                            ctx.release_buffer(buf);
                        }
                        ctx.release_buffer(in_buf);
                        return;
                    }
                }
                let mut out_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, when_out, volume, &mut out_buf);
                for ((slot, &v), &wo) in out.iter_mut().zip(&in_buf).zip(&out_buf) {
                    if v < min_inc || v >= max_exc {
                        *slot = wo;
                    }
                }
                ctx.release_buffer(out_buf);
                ctx.release_buffer(in_buf);
            }
            CompiledOp::IntervalSelectSingle {
                input,
                threshold,
                if_below,
                if_above,
            } => {
                self.eval_volume(ctx, input, volume, out);
                let mut b_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, if_below, volume, &mut b_buf);
                let mut a_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, if_above, volume, &mut a_buf);
                for ((slot, &b), &a) in out.iter_mut().zip(&b_buf).zip(&a_buf) {
                    *slot = if *slot < threshold { b } else { a };
                }
                ctx.release_buffer(a_buf);
                ctx.release_buffer(b_buf);
            }
            CompiledOp::IntervalSelect {
                input,
                thresholds_start,
                thresholds_len,
                functions_start,
                functions_len,
            } => {
                self.eval_volume(ctx, input, volume, out);
                let mut bufs = Vec::with_capacity(functions_len);
                for i in 0..functions_len {
                    let mut b = ctx.acquire_buffer(out.len());
                    self.eval_volume(ctx, self.functions[functions_start + i], volume, &mut b);
                    bufs.push(b);
                }
                for (idx, slot) in out.iter_mut().enumerate() {
                    let v = *slot;
                    let mut chosen = functions_len - 1;
                    for ti in 0..thresholds_len {
                        if v < self.thresholds[thresholds_start + ti] {
                            chosen = ti;
                            break;
                        }
                    }
                    *slot = bufs[chosen][idx];
                }
                for b in bufs {
                    ctx.release_buffer(b);
                }
            }
            CompiledOp::GradientClamped {
                axis,
                from_coord,
                min_coord,
                max_coord,
                from_val,
                factor,
            } => self.fill_gradient_volume(axis, volume, out, |c| {
                let rel = c.clamp(min_coord, max_coord) - from_coord;
                from_val + (rel as f32) * factor
            }),
            CompiledOp::GradientRepeat {
                axis,
                from_coord,
                range,
                from_val,
                factor,
            } => self.fill_gradient_volume(axis, volume, out, |c| {
                let rel = c - from_coord;
                from_val + (rel.rem_euclid(range) as f32) * factor
            }),
            CompiledOp::GradientMirrored {
                axis,
                from_coord,
                range,
                from_val,
                factor,
            } => self.fill_gradient_volume(axis, volume, out, |c| {
                let rel = c - from_coord;
                let tile = rel.div_euclid(range);
                let local = rel - tile * range;
                if (tile & 1) == 0 {
                    from_val + (local as f32) * factor
                } else {
                    from_val + ((range - local) as f32) * factor
                }
            }),
            CompiledOp::NoiseUnshifted {
                noise_idx,
                xz_scale,
                y_scale,
            } => {
                #[cfg(test)]
                let time_noise3d = std::time::Instant::now();
                out.fill(0.0);
                let noise = &self.noises[noise_idx];
                let reuse =
                    (2..=49).contains(&volume.size_y) && (volume.size_x > 1 || volume.size_z > 1);
                let rows = if reuse && volume.min_y == -64 && volume.step_y == 8 {
                    noise.terrain_rows(y_scale)
                } else {
                    None
                };
                for (index, layer) in noise.layers().iter().enumerate() {
                    let xz_s = xz_scale * layer.frequency;
                    let y_s = y_scale * layer.frequency;
                    let amp = layer.amplitude;
                    let mut local;
                    let levels = if let Some(row) = rows.and_then(|v| v.get(index)) {
                        row
                    } else {
                        local = [None; 49];
                        if reuse {
                            for (i, slot) in local[..volume.size_y].iter_mut().enumerate() {
                                let by = f64::from(volume.block_y(i)) * y_s;
                                *slot = layer.noise.prepare_y(by).ok();
                            }
                        }
                        &local
                    };
                    if reuse && (1..=5).contains(&volume.size_x) && (1..=5).contains(&volume.size_z)
                    {
                        layer.noise.add_terrain_grid(
                            [volume.size_x, volume.size_z],
                            |ix, iz| {
                                [
                                    f64::from(volume.block_x(ix)) * xz_s,
                                    f64::from(volume.block_z(iz)) * xz_s,
                                ]
                            },
                            &levels[..volume.size_y],
                            amp,
                            (f64::from(volume.step_y) * y_s).abs() < 0.5,
                            out,
                            None,
                        );
                        continue;
                    }
                    let mut idx = 0_usize;
                    for iz in 0..volume.size_z {
                        let bz = f64::from(volume.block_z(iz)) * xz_s;
                        for ix in 0..volume.size_x {
                            let bx = f64::from(volume.block_x(ix)) * xz_s;
                            let Ok(xz) = layer.noise.prepare_xz(bx, bz) else {
                                idx += volume.size_y;
                                continue;
                            };
                            if reuse && (f64::from(volume.step_y) * y_s).abs() < 0.5 {
                                layer.noise.add_column(
                                    &xz,
                                    &levels[..volume.size_y],
                                    amp,
                                    &mut out[idx..idx + volume.size_y],
                                    None,
                                );
                                idx += volume.size_y;
                                continue;
                            }
                            if reuse {
                                for &level in &levels[..volume.size_y] {
                                    let s =
                                        level.map_or(0.0, |y| layer.noise.volume_prepared(&xz, y));
                                    out[idx] += amp * s;
                                    idx += 1;
                                }
                                continue;
                            }
                            for iy in 0..volume.size_y {
                                let by = f64::from(volume.block_y(iy)) * y_s;
                                let s = layer.noise.volume_point_with_xz(&xz, by).unwrap_or(0.0);
                                out[idx] += amp * s;
                                idx += 1;
                            }
                        }
                    }
                }
                #[cfg(test)]
                crate::vanilla_generator::record(19, time_noise3d);
            }
            CompiledOp::NoiseShiftedXz {
                noise_idx,
                xz_scale,
                y_scale,
                shift_x,
                shift_z,
            } => {
                self.eval_volume(ctx, shift_x, volume, out);
                let mut sz_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, shift_z, volume, &mut sz_buf);
                let noise = &self.noises[noise_idx];
                let mut idx = 0_usize;
                for iz in 0..volume.size_z {
                    let base_z = f64::from(volume.block_z(iz)) * xz_scale;
                    for ix in 0..volume.size_x {
                        let base_x = f64::from(volume.block_x(ix)) * xz_scale;
                        for iy in 0..volume.size_y {
                            let nx = base_x + f64::from(out[idx]);
                            let ny = f64::from(volume.block_y(iy)) * y_scale;
                            let nz = base_z + f64::from(sz_buf[idx]);
                            out[idx] = noise.sample(nx, ny, nz);
                            idx += 1;
                        }
                    }
                }
                ctx.release_buffer(sz_buf);
            }
            CompiledOp::NoiseShiftedXyz {
                noise_idx,
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
            } => {
                self.eval_volume(ctx, shift_x, volume, out);
                let mut sy_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, shift_y, volume, &mut sy_buf);
                let mut sz_buf = ctx.acquire_buffer(out.len());
                self.eval_volume(ctx, shift_z, volume, &mut sz_buf);
                let noise = &self.noises[noise_idx];
                let mut idx = 0_usize;
                for iz in 0..volume.size_z {
                    let base_z = f64::from(volume.block_z(iz)) * xz_scale;
                    for ix in 0..volume.size_x {
                        let base_x = f64::from(volume.block_x(ix)) * xz_scale;
                        for iy in 0..volume.size_y {
                            let nx = base_x + f64::from(out[idx]);
                            let ny =
                                f64::from(volume.block_y(iy)) * y_scale + f64::from(sy_buf[idx]);
                            let nz = base_z + f64::from(sz_buf[idx]);
                            out[idx] = noise.sample(nx, ny, nz);
                            idx += 1;
                        }
                    }
                }
                ctx.release_buffer(sz_buf);
                ctx.release_buffer(sy_buf);
            }
            CompiledOp::ShiftA { noise_idx } => {
                out.fill(0.0);
                let noise = &self.noises[noise_idx];
                for layer in noise.layers() {
                    let s = 0.25 * layer.frequency;
                    let amp = 4.0 * layer.amplitude;
                    let mut idx = 0_usize;
                    for iz in 0..volume.size_z {
                        let bz = f64::from(volume.block_z(iz)) * s;
                        for ix in 0..volume.size_x {
                            let bx = f64::from(volume.block_x(ix)) * s;
                            for _iy in 0..volume.size_y {
                                let v = layer
                                    .noise
                                    .sample_unsmeared_volume_point([bx, 0.0, bz])
                                    .unwrap_or(0.0);
                                out[idx] += amp * v;
                                idx += 1;
                            }
                        }
                    }
                }
            }
            CompiledOp::ShiftB { noise_idx } => {
                let mut trans = ctx.acquire_buffer(volume.size_z * volume.size_x);
                trans.fill(0.0);
                let noise = &self.noises[noise_idx];
                for layer in noise.layers() {
                    let s = 0.25 * layer.frequency;
                    let amp = 4.0 * layer.amplitude;
                    let mut t_idx = 0_usize;
                    for ix in 0..volume.size_x {
                        let bx = f64::from(volume.block_x(ix)) * s;
                        for iz in 0..volume.size_z {
                            let bz = f64::from(volume.block_z(iz)) * s;
                            let v = layer
                                .noise
                                .sample_unsmeared_volume_point([bz, bx, 0.0])
                                .unwrap_or(0.0);
                            trans[t_idx] += amp * v;
                            t_idx += 1;
                        }
                    }
                }
                for iz in 0..volume.size_z {
                    for ix in 0..volume.size_x {
                        let val = trans[iz + ix * volume.size_z];
                        let start = volume.index_unchecked(ix, 0, iz);
                        out[start..start + volume.size_y].fill(val);
                    }
                }
                ctx.release_buffer(trans);
            }
            CompiledOp::OldBlendedNoise { blended_idx } => {
                #[cfg(test)]
                let time_blended = std::time::Instant::now();
                self.blended_noises[blended_idx].sample_volume_into(
                    out,
                    volume.size_x,
                    volume.size_y,
                    volume.size_z,
                    volume.min_x,
                    volume.min_y,
                    volume.min_z,
                    volume.step_x,
                    volume.step_y,
                    volume.step_z,
                );
                #[cfg(test)]
                crate::vanilla_generator::record(18, time_blended);
            }
            CompiledOp::EndOuterIslands => {
                for iz in 0..volume.size_z {
                    let bz = volume.block_z(iz);
                    for ix in 0..volume.size_x {
                        let bx = volume.block_x(ix);
                        let val = self.eval_end_islands(bx, bz);
                        let start = volume.index_unchecked(ix, 0, iz);
                        out[start..start + volume.size_y].fill(val);
                    }
                }
            }
            CompiledOp::DistanceToPoint { point, metric } => {
                let mut idx = 0_usize;
                for iz in 0..volume.size_z {
                    let dz = (point[2] - volume.block_z(iz)) as f32;
                    for ix in 0..volume.size_x {
                        let dx = (point[0] - volume.block_x(ix)) as f32;
                        for iy in 0..volume.size_y {
                            let dy = (point[1] - volume.block_y(iy)) as f32;
                            out[idx] = metric.compute(dx, dy, dz);
                            idx += 1;
                        }
                    }
                }
            }
            CompiledOp::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                if volume.size_y == 1 {
                    self.eval_volume(ctx, upper_bound, volume, out);
                    let mut idx = 0_usize;
                    for iz in 0..volume.size_z {
                        let bz = volume.block_z(iz);
                        for ix in 0..volume.size_x {
                            let bx = volume.block_x(ix);
                            let ub = out[idx];
                            out[idx] = self.find_surface_from(
                                ctx,
                                density,
                                bx,
                                bz,
                                ub,
                                lower_bound,
                                cell_height,
                            );
                            idx += 1;
                        }
                    }
                } else {
                    let mut slice_vol = volume;
                    slice_vol.size_y = 1;
                    let mut slice_buf = ctx.acquire_buffer(slice_vol.size());
                    self.eval_volume(ctx, upper_bound, slice_vol, &mut slice_buf);
                    let mut s_idx = 0_usize;
                    for iz in 0..volume.size_z {
                        let bz = volume.block_z(iz);
                        for ix in 0..volume.size_x {
                            let bx = volume.block_x(ix);
                            let ub = slice_buf[s_idx];
                            let v = self.find_surface_from(
                                ctx,
                                density,
                                bx,
                                bz,
                                ub,
                                lower_bound,
                                cell_height,
                            );
                            let start = volume.index_unchecked(ix, 0, iz);
                            out[start..start + volume.size_y].fill(v);
                            s_idx += 1;
                        }
                    }
                    ctx.release_buffer(slice_buf);
                }
            }
            CompiledOp::SliceX { coordinate, input } => {
                if volume.size_x == 1 && volume.min_x == coordinate {
                    self.eval_volume(ctx, input, volume, out);
                } else {
                    let in_vol = DensityVolume {
                        size_x: 1,
                        min_x: coordinate,
                        ..volume
                    };
                    let mut in_buf = ctx.acquire_buffer(in_vol.size());
                    self.eval_volume(ctx, input, in_vol, &mut in_buf);
                    let mut idx = 0_usize;
                    for iz in 0..volume.size_z {
                        for _ix in 0..volume.size_x {
                            for iy in 0..volume.size_y {
                                out[idx] = in_buf[in_vol.index_unchecked(0, iy, iz)];
                                idx += 1;
                            }
                        }
                    }
                    ctx.release_buffer(in_buf);
                }
            }
            CompiledOp::SliceY { coordinate, input } => {
                if volume.size_y == 1 && volume.min_y == coordinate {
                    self.eval_volume(ctx, input, volume, out);
                } else {
                    let in_vol = DensityVolume {
                        size_y: 1,
                        min_y: coordinate,
                        ..volume
                    };
                    let mut in_buf = ctx.acquire_buffer(in_vol.size());
                    self.eval_volume(ctx, input, in_vol, &mut in_buf);
                    for iz in 0..volume.size_z {
                        for ix in 0..volume.size_x {
                            let val = in_buf[in_vol.index_unchecked(ix, 0, iz)];
                            let start = volume.index_unchecked(ix, 0, iz);
                            out[start..start + volume.size_y].fill(val);
                        }
                    }
                    ctx.release_buffer(in_buf);
                }
            }
            CompiledOp::SliceZ { coordinate, input } => {
                if volume.size_z == 1 && volume.min_z == coordinate {
                    self.eval_volume(ctx, input, volume, out);
                } else {
                    let in_vol = DensityVolume {
                        size_z: 1,
                        min_z: coordinate,
                        ..volume
                    };
                    let mut in_buf = ctx.acquire_buffer(in_vol.size());
                    self.eval_volume(ctx, input, in_vol, &mut in_buf);
                    let mut idx = 0_usize;
                    for _iz in 0..volume.size_z {
                        for ix in 0..volume.size_x {
                            for iy in 0..volume.size_y {
                                out[idx] = in_buf[in_vol.index_unchecked(ix, iy, 0)];
                                idx += 1;
                            }
                        }
                    }
                    ctx.release_buffer(in_buf);
                }
            }
            CompiledOp::SliceXz { x, z, input } => {
                if volume.size_x == 1
                    && volume.size_z == 1
                    && volume.min_x == x
                    && volume.min_z == z
                {
                    self.eval_volume(ctx, input, volume, out);
                } else {
                    let in_vol = DensityVolume {
                        size_x: 1,
                        size_z: 1,
                        min_x: x,
                        min_z: z,
                        ..volume
                    };
                    let mut in_buf = ctx.acquire_buffer(in_vol.size());
                    self.eval_volume(ctx, input, in_vol, &mut in_buf);
                    for iy in 0..volume.size_y {
                        let val = in_buf[in_vol.index_unchecked(0, iy, 0)];
                        let mut idx = volume.index_unchecked(0, iy, 0);
                        for _iz in 0..volume.size_z {
                            for _ix in 0..volume.size_x {
                                out[idx] = val;
                                idx += volume.size_y;
                            }
                        }
                    }
                    ctx.release_buffer(in_buf);
                }
            }
            CompiledOp::Spline {
                root_spline,
                coords_start,
                coords_len,
            } => {
                let mut coord_bufs: Vec<Option<Vec<f32>>> = vec![None; coords_len];
                for (i, slot) in out.iter_mut().enumerate() {
                    *slot = self.eval_spline_volume(
                        ctx,
                        root_spline,
                        coords_start,
                        &mut coord_bufs,
                        volume,
                        i,
                    );
                }
                for buf in coord_bufs.into_iter().flatten() {
                    ctx.release_buffer(buf);
                }
            }
            CompiledOp::PreparedCache { cache_id, input } => {
                if !ctx.enable_caches {
                    self.eval_volume(ctx, input, volume, out);
                    return;
                }
                if ctx.cache_cells.len() <= cache_id {
                    ctx.cache_cells
                        .resize_with(cache_id + 1, CacheCell::default);
                }
                if ctx.cache_cells[cache_id].volume == Some(volume)
                    && ctx.cache_cells[cache_id].buffer.len() == out.len()
                {
                    out.copy_from_slice(&ctx.cache_cells[cache_id].buffer);
                    return;
                }
                // Reuse the already sampled columns inside a shorter branch.
                let cached = &ctx.cache_cells[cache_id];
                if let Some(full) = cached.volume
                    && volume.size_y >= 2
                    && full.size_y > volume.size_y
                    && (DensityVolume {
                        size_y: full.size_y,
                        ..volume
                    }) == full
                    && cached.buffer.len() == full.size()
                {
                    for (dst, src) in out
                        .chunks_exact_mut(volume.size_y)
                        .zip(cached.buffer.chunks_exact(full.size_y))
                    {
                        dst.copy_from_slice(&src[..volume.size_y]);
                    }
                    return;
                }
                let mut buf = std::mem::take(&mut ctx.cache_cells[cache_id].buffer);
                buf.resize(out.len(), 0.0);
                self.eval_volume(ctx, input, volume, &mut buf);
                out.copy_from_slice(&buf);
                let cell = &mut ctx.cache_cells[cache_id];
                cell.volume = Some(volume);
                cell.buffer = buf;
            }
            CompiledOp::Interpolated {
                input,
                cell_size_xz,
                cell_size_y,
                inv_xz,
                inv_y,
            } => {
                if (volume.step_x == cell_size_xz || volume.size_x == 1)
                    && (volume.step_y == cell_size_y || volume.size_y == 1)
                    && (volume.step_z == cell_size_xz || volume.size_z == 1)
                    && volume.min_x.rem_euclid(cell_size_xz) == 0
                    && volume.min_y.rem_euclid(cell_size_y) == 0
                    && volume.min_z.rem_euclid(cell_size_xz) == 0
                {
                    self.eval_volume(ctx, input, volume, out);
                } else if volume.step_x == 1 && volume.step_y == 1 && volume.step_z == 1 {
                    self.eval_interpolated_block_step(
                        ctx,
                        input,
                        volume,
                        out,
                        cell_size_xz,
                        cell_size_y,
                        inv_xz,
                        inv_y,
                    );
                } else {
                    let block_vol = DensityVolume::block_grid(
                        volume.size_x * (volume.step_x as usize),
                        volume.size_y * (volume.step_y as usize),
                        volume.size_z * (volume.step_z as usize),
                        volume.min_x,
                        volume.min_y,
                        volume.min_z,
                    );
                    let mut block_buf = ctx.acquire_buffer(block_vol.size());
                    self.eval_interpolated_block_step(
                        ctx,
                        input,
                        block_vol,
                        &mut block_buf,
                        cell_size_xz,
                        cell_size_y,
                        inv_xz,
                        inv_y,
                    );
                    for iz in 0..volume.size_z {
                        for ix in 0..volume.size_x {
                            for iy in 0..volume.size_y {
                                let v = block_buf[block_vol.index_unchecked(
                                    ix * (volume.step_x as usize),
                                    iy * (volume.step_y as usize),
                                    iz * (volume.step_z as usize),
                                )];
                                out[volume.index_unchecked(ix, iy, iz)] = v;
                            }
                        }
                    }
                    ctx.release_buffer(block_buf);
                }
            }
            CompiledOp::BlendAlpha => {
                if !ctx.hook.has_blender() {
                    out.fill(1.0);
                } else {
                    for iz in 0..volume.size_z {
                        let bz = volume.block_z(iz);
                        for ix in 0..volume.size_x {
                            let bx = volume.block_x(ix);
                            let v = ctx.hook.blend_alpha(bx, bz);
                            let start = volume.index_unchecked(ix, 0, iz);
                            out[start..start + volume.size_y].fill(v);
                        }
                    }
                }
            }
            CompiledOp::BlendOffset => {
                if !ctx.hook.has_blender() {
                    out.fill(0.0);
                } else {
                    for iz in 0..volume.size_z {
                        let bz = volume.block_z(iz);
                        for ix in 0..volume.size_x {
                            let bx = volume.block_x(ix);
                            let v = ctx.hook.blend_offset(bx, bz);
                            let start = volume.index_unchecked(ix, 0, iz);
                            out[start..start + volume.size_y].fill(v);
                        }
                    }
                }
            }
            CompiledOp::BlendDensity { input } => {
                self.eval_volume(ctx, input, volume, out);
                if ctx.hook.has_blender() {
                    let mut idx = 0_usize;
                    for iz in 0..volume.size_z {
                        let bz = volume.block_z(iz);
                        for ix in 0..volume.size_x {
                            let bx = volume.block_x(ix);
                            for iy in 0..volume.size_y {
                                let by = volume.block_y(iy);
                                out[idx] = ctx.hook.blend_density(bx, by, bz, out[idx]);
                                idx += 1;
                            }
                        }
                    }
                }
            }
            CompiledOp::Beardifier => {
                if !ctx.hook.has_beardifier() {
                    out.fill(0.0);
                    return;
                }
                let mut idx = 0_usize;
                for iz in 0..volume.size_z {
                    let bz = volume.block_z(iz);
                    for ix in 0..volume.size_x {
                        let bx = volume.block_x(ix);
                        for iy in 0..volume.size_y {
                            let by = volume.block_y(iy);
                            out[idx] = ctx.hook.beardifier(bx, by, bz);
                            idx += 1;
                        }
                    }
                }
            }
        }
    }

    fn fill_gradient_volume(
        &self,
        axis: Axis,
        volume: DensityVolume,
        out: &mut [f32],
        compute: impl Fn(i32) -> f32,
    ) {
        match axis {
            Axis::X => {
                for ix in 0..volume.size_x {
                    let val = compute(volume.block_x(ix));
                    for iz in 0..volume.size_z {
                        let start = volume.index_unchecked(ix, 0, iz);
                        out[start..start + volume.size_y].fill(val);
                    }
                }
            }
            Axis::Y => {
                for iy in 0..volume.size_y {
                    let val = compute(volume.block_y(iy));
                    for iz in 0..volume.size_z {
                        for ix in 0..volume.size_x {
                            out[volume.index_unchecked(ix, iy, iz)] = val;
                        }
                    }
                }
            }
            Axis::Z => {
                for iz in 0..volume.size_z {
                    let val = compute(volume.block_z(iz));
                    let start = volume.index_unchecked(0, 0, iz);
                    let len = volume.size_x * volume.size_y;
                    out[start..start + len].fill(val);
                }
            }
        }
    }

    fn eval_spline_volume(
        &self,
        ctx: &mut SamplerContext<'_>,
        sp_idx: usize,
        coords_start: usize,
        coord_bufs: &mut [Option<Vec<f32>>],
        volume: DensityVolume,
        elem_idx: usize,
    ) -> f32 {
        match self.splines[sp_idx] {
            CompiledSpline::Constant(v) => v,
            CompiledSpline::Multipoint {
                coord_slot,
                points_start,
                points_len,
            } => {
                if coord_bufs[coord_slot].is_none() {
                    let mut buf = ctx.acquire_buffer(volume.size());
                    let op = self.spline_coords[coords_start + coord_slot];
                    self.eval_volume(ctx, op, volume, &mut buf);
                    coord_bufs[coord_slot] = Some(buf);
                }
                let input = coord_bufs[coord_slot]
                    .as_ref()
                    .and_then(|b| b.get(elem_idx).copied())
                    .unwrap_or(0.0);
                let pts = &self.spline_points[points_start..points_start + points_len];
                let start = Self::find_spline_interval(pts, input);
                let last = pts.len() - 1;
                if start < 0 {
                    let val = self.eval_spline_volume(
                        ctx,
                        pts[0].value,
                        coords_start,
                        coord_bufs,
                        volume,
                        elem_idx,
                    );
                    let d = pts[0].derivative;
                    if d == 0.0 {
                        val
                    } else {
                        val + d * (input - pts[0].location)
                    }
                } else if start as usize == last {
                    let val = self.eval_spline_volume(
                        ctx,
                        pts[last].value,
                        coords_start,
                        coord_bufs,
                        volume,
                        elem_idx,
                    );
                    let d = pts[last].derivative;
                    if d == 0.0 {
                        val
                    } else {
                        val + d * (input - pts[last].location)
                    }
                } else {
                    let s = start as usize;
                    let p1 = pts[s];
                    let p2 = pts[s + 1];
                    let t = (input - p1.location) / (p2.location - p1.location);
                    let y1 = self.eval_spline_volume(
                        ctx,
                        p1.value,
                        coords_start,
                        coord_bufs,
                        volume,
                        elem_idx,
                    );
                    let y2 = self.eval_spline_volume(
                        ctx,
                        p2.value,
                        coords_start,
                        coord_bufs,
                        volume,
                        elem_idx,
                    );
                    let dx = p2.location - p1.location;
                    let a = p1.derivative * dx - (y2 - y1);
                    let b = -p2.derivative * dx + (y2 - y1);
                    mth_lerp(t, y1, y2) + t * (1.0 - t) * mth_lerp(t, a, b)
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_interpolated_block_step(
        &self,
        ctx: &mut SamplerContext<'_>,
        input: usize,
        volume: DensityVolume,
        out: &mut [f32],
        cell_size_xz: i32,
        cell_size_y: i32,
        inv_xz: f32,
        inv_y: f32,
    ) {
        let min_cx = volume.min_x.div_euclid(cell_size_xz);
        let min_cy = volume.min_y.div_euclid(cell_size_y);
        let min_cz = volume.min_z.div_euclid(cell_size_xz);
        let max_cx = volume.max_block_x().div_euclid(cell_size_xz);
        let max_cy = volume.max_block_y().div_euclid(cell_size_y);
        let max_cz = volume.max_block_z().div_euclid(cell_size_xz);
        let count_x = (max_cx - min_cx + 1) as usize;
        let count_y = (max_cy - min_cy + 1) as usize;
        let count_z = (max_cz - min_cz + 1) as usize;

        let cell_vol = DensityVolume {
            size_x: if volume.max_block_x().rem_euclid(cell_size_xz) == 0 {
                count_x
            } else {
                count_x + 1
            },
            size_y: if volume.max_block_y().rem_euclid(cell_size_y) == 0 {
                count_y
            } else {
                count_y + 1
            },
            size_z: if volume.max_block_z().rem_euclid(cell_size_xz) == 0 {
                count_z
            } else {
                count_z + 1
            },
            min_x: min_cx * cell_size_xz,
            min_y: min_cy * cell_size_y,
            min_z: min_cz * cell_size_xz,
            step_x: cell_size_xz,
            step_y: cell_size_y,
            step_z: cell_size_xz,
        };
        let mut cell_buf = ctx.acquire_buffer(cell_vol.size());
        self.eval_volume(ctx, input, cell_vol, &mut cell_buf);
        if cell_size_xz == 4
            && cell_size_y == 8
            && volume.size_x == 16
            && volume.size_z == 16
            && volume.size_y != 0
            && volume.min_x == cell_vol.min_x
            && volume.min_y == cell_vol.min_y
            && volume.min_z == cell_vol.min_z
        {
            terrain::interpolate(&cell_buf, volume.size_y, out);
            ctx.release_buffer(cell_buf);
            return;
        }

        for cz in 0..count_z {
            let ncz = (cz + 1).min(cell_vol.size_z - 1);
            for cx in 0..count_x {
                let ncx = (cx + 1).min(cell_vol.size_x - 1);
                let mut v000 = cell_buf[cell_vol.index_unchecked(cx, 0, cz)];
                let mut v100 = cell_buf[cell_vol.index_unchecked(ncx, 0, cz)];
                let mut v001 = cell_buf[cell_vol.index_unchecked(cx, 0, ncz)];
                let mut v101 = cell_buf[cell_vol.index_unchecked(ncx, 0, ncz)];
                for cy in 0..count_y {
                    let ncy = (cy + 1).min(cell_vol.size_y - 1);
                    let v010 = cell_buf[cell_vol.index_unchecked(cx, ncy, cz)];
                    let v110 = cell_buf[cell_vol.index_unchecked(ncx, ncy, cz)];
                    let v011 = cell_buf[cell_vol.index_unchecked(cx, ncy, ncz)];
                    let v111 = cell_buf[cell_vol.index_unchecked(ncx, ncy, ncz)];

                    let cell_out_x = cell_vol.block_x(cx) - volume.min_x;
                    let cell_out_y = cell_vol.block_y(cy) - volume.min_y;
                    let cell_out_z = cell_vol.block_z(cz) - volume.min_z;
                    let x0 = (-cell_out_x).max(0);
                    let y0 = (-cell_out_y).max(0);
                    let z0 = (-cell_out_z).max(0);
                    let x1 = cell_size_xz.min(volume.size_x as i32 - cell_out_x) - 1;
                    let y1 = cell_size_y.min(volume.size_y as i32 - cell_out_y) - 1;
                    let z1 = cell_size_xz.min(volume.size_z as i32 - cell_out_z) - 1;

                    for z in z0..=z1 {
                        let oz = (cell_out_z + z) as usize;
                        let az = (z as f32) * inv_xz;
                        let v00_ = mth_lerp(az, v000, v001);
                        let v01_ = mth_lerp(az, v010, v011);
                        let v10_ = mth_lerp(az, v100, v101);
                        let v11_ = mth_lerp(az, v110, v111);
                        for x in x0..=x1 {
                            let ox = (cell_out_x + x) as usize;
                            let ax = (x as f32) * inv_xz;
                            let v_0_ = mth_lerp(ax, v00_, v10_);
                            let v_1_ = mth_lerp(ax, v01_, v11_);
                            let step = (v_1_ - v_0_) * inv_y;
                            let mut val = v_0_ + step * (y0 as f32);
                            let out_start =
                                volume.index_unchecked(ox, (cell_out_y + y0) as usize, oz);
                            let y_count = (y1 - y0 + 1) as usize;
                            for slot in &mut out[out_start..out_start + y_count] {
                                *slot = val;
                                val += step;
                            }
                        }
                    }
                    v000 = v010;
                    v100 = v110;
                    v001 = v011;
                    v101 = v111;
                }
            }
        }
        ctx.release_buffer(cell_buf);
    }
}

pub fn vanilla_static_view() -> DfAstView<'static> {
    DfAstView {
        nodes: &STATIC_NODES,
        splines: &STATIC_SPLINES,
        spline_points: &STATIC_SPLINE_POINTS,
        thresholds: &STATIC_THRESHOLDS,
        children: &STATIC_CHILDREN,
    }
}

impl DensityGraphId {
    #[inline]
    pub const fn as_index(self) -> usize {
        self as u8 as usize
    }

    #[inline]
    pub fn name(self) -> &'static str {
        DENSITY_GRAPH_ENTRIES[self.as_index()].1
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let idx = if name.contains(':') {
            DENSITY_GRAPH_ENTRIES
                .binary_search_by(|entry| entry.1.cmp(name))
                .ok()?
        } else {
            DENSITY_GRAPH_ENTRIES
                .iter()
                .position(|entry| entry.1.strip_prefix("minecraft:") == Some(name))?
        };
        Some(DENSITY_GRAPH_ENTRIES[idx].0)
    }
}

// ---------------------------------------------------------------------------
// Static MC 26.3 (`2b0e90a6`) 55 Named DensityFunction Graphs & Presets
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DensityGraphId {
    EndBase3dNoise = 0,
    EndIslands = 1,
    EndSlopedCheese = 2,
    NetherBase3dNoise = 3,
    OverworldBase3dNoise = 4,
    OverworldCavesEntrances = 5,
    OverworldCavesNoodle = 6,
    OverworldCavesPillars = 7,
    OverworldCavesSpaghetti2d = 8,
    OverworldCavesSpaghetti2dThicknessModulator = 9,
    OverworldCavesSpaghettiRoughnessFunction = 10,
    OverworldChunkSurfaceLevel = 11,
    OverworldContinents = 12,
    OverworldDepth = 13,
    OverworldErosion = 14,
    OverworldFactor = 15,
    OverworldFinalDensity = 16,
    OverworldJaggedness = 17,
    OverworldOffset = 18,
    OverworldOreVeinCopperDensity = 19,
    OverworldOreVeinGap = 20,
    OverworldOreVeinIronDensity = 21,
    OverworldOreVeinMask = 22,
    OverworldOreVeinRichness = 23,
    OverworldOreVeinToggle = 24,
    OverworldPreliminarySurfaceLevel = 25,
    OverworldRidges = 26,
    OverworldRidgesFolded = 27,
    OverworldSlopedCheese = 28,
    OverworldTemperature = 29,
    OverworldVegetation = 30,
    OverworldAmplifiedChunkSurfaceLevel = 31,
    OverworldAmplifiedDepth = 32,
    OverworldAmplifiedFactor = 33,
    OverworldAmplifiedFinalDensity = 34,
    OverworldAmplifiedJaggedness = 35,
    OverworldAmplifiedOffset = 36,
    OverworldAmplifiedPreliminarySurfaceLevel = 37,
    OverworldAmplifiedSlopedCheese = 38,
    OverworldLargeBiomesChunkSurfaceLevel = 39,
    OverworldLargeBiomesContinents = 40,
    OverworldLargeBiomesDepth = 41,
    OverworldLargeBiomesErosion = 42,
    OverworldLargeBiomesFactor = 43,
    OverworldLargeBiomesFinalDensity = 44,
    OverworldLargeBiomesJaggedness = 45,
    OverworldLargeBiomesOffset = 46,
    OverworldLargeBiomesPreliminarySurfaceLevel = 47,
    OverworldLargeBiomesSlopedCheese = 48,
    OverworldLargeBiomesTemperature = 49,
    OverworldLargeBiomesVegetation = 50,
    ShiftX = 51,
    ShiftZ = 52,
    Y = 53,
    Zero = 54,
}

pub const DENSITY_GRAPH_COUNT: usize = 55;

pub static DENSITY_GRAPH_ENTRIES: [(DensityGraphId, &str, u16); DENSITY_GRAPH_COUNT] = [
    (
        DensityGraphId::EndBase3dNoise,
        "minecraft:end/base_3d_noise",
        0,
    ),
    (DensityGraphId::EndIslands, "minecraft:end/islands", 12),
    (
        DensityGraphId::EndSlopedCheese,
        "minecraft:end/sloped_cheese",
        15,
    ),
    (
        DensityGraphId::NetherBase3dNoise,
        "minecraft:nether/base_3d_noise",
        16,
    ),
    (
        DensityGraphId::OverworldBase3dNoise,
        "minecraft:overworld/base_3d_noise",
        17,
    ),
    (
        DensityGraphId::OverworldCavesEntrances,
        "minecraft:overworld/caves/entrances",
        61,
    ),
    (
        DensityGraphId::OverworldCavesNoodle,
        "minecraft:overworld/caves/noodle",
        86,
    ),
    (
        DensityGraphId::OverworldCavesPillars,
        "minecraft:overworld/caves/pillars",
        99,
    ),
    (
        DensityGraphId::OverworldCavesSpaghetti2d,
        "minecraft:overworld/caves/spaghetti_2d",
        128,
    ),
    (
        DensityGraphId::OverworldCavesSpaghetti2dThicknessModulator,
        "minecraft:overworld/caves/spaghetti_2d_thickness_modulator",
        134,
    ),
    (
        DensityGraphId::OverworldCavesSpaghettiRoughnessFunction,
        "minecraft:overworld/caves/spaghetti_roughness_function",
        144,
    ),
    (
        DensityGraphId::OverworldChunkSurfaceLevel,
        "minecraft:overworld/chunk_surface_level",
        146,
    ),
    (
        DensityGraphId::OverworldContinents,
        "minecraft:overworld/continents",
        150,
    ),
    (
        DensityGraphId::OverworldDepth,
        "minecraft:overworld/depth",
        153,
    ),
    (
        DensityGraphId::OverworldErosion,
        "minecraft:overworld/erosion",
        155,
    ),
    (
        DensityGraphId::OverworldFactor,
        "minecraft:overworld/factor",
        164,
    ),
    (
        DensityGraphId::OverworldFinalDensity,
        "minecraft:overworld/final_density",
        207,
    ),
    (
        DensityGraphId::OverworldJaggedness,
        "minecraft:overworld/jaggedness",
        210,
    ),
    (
        DensityGraphId::OverworldOffset,
        "minecraft:overworld/offset",
        216,
    ),
    (
        DensityGraphId::OverworldOreVeinCopperDensity,
        "minecraft:overworld/ore_vein/copper_density",
        234,
    ),
    (
        DensityGraphId::OverworldOreVeinGap,
        "minecraft:overworld/ore_vein/gap",
        237,
    ),
    (
        DensityGraphId::OverworldOreVeinIronDensity,
        "minecraft:overworld/ore_vein/iron_density",
        251,
    ),
    (
        DensityGraphId::OverworldOreVeinMask,
        "minecraft:overworld/ore_vein/mask",
        264,
    ),
    (
        DensityGraphId::OverworldOreVeinRichness,
        "minecraft:overworld/ore_vein/richness",
        268,
    ),
    (
        DensityGraphId::OverworldOreVeinToggle,
        "minecraft:overworld/ore_vein/toggle",
        272,
    ),
    (
        DensityGraphId::OverworldPreliminarySurfaceLevel,
        "minecraft:overworld/preliminary_surface_level",
        292,
    ),
    (
        DensityGraphId::OverworldRidges,
        "minecraft:overworld/ridges",
        294,
    ),
    (
        DensityGraphId::OverworldRidgesFolded,
        "minecraft:overworld/ridges_folded",
        302,
    ),
    (
        DensityGraphId::OverworldSlopedCheese,
        "minecraft:overworld/sloped_cheese",
        315,
    ),
    (
        DensityGraphId::OverworldTemperature,
        "minecraft:overworld/temperature",
        316,
    ),
    (
        DensityGraphId::OverworldVegetation,
        "minecraft:overworld/vegetation",
        317,
    ),
    (
        DensityGraphId::OverworldAmplifiedChunkSurfaceLevel,
        "minecraft:overworld_amplified/chunk_surface_level",
        319,
    ),
    (
        DensityGraphId::OverworldAmplifiedDepth,
        "minecraft:overworld_amplified/depth",
        321,
    ),
    (
        DensityGraphId::OverworldAmplifiedFactor,
        "minecraft:overworld_amplified/factor",
        324,
    ),
    (
        DensityGraphId::OverworldAmplifiedFinalDensity,
        "minecraft:overworld_amplified/final_density",
        344,
    ),
    (
        DensityGraphId::OverworldAmplifiedJaggedness,
        "minecraft:overworld_amplified/jaggedness",
        347,
    ),
    (
        DensityGraphId::OverworldAmplifiedOffset,
        "minecraft:overworld_amplified/offset",
        351,
    ),
    (
        DensityGraphId::OverworldAmplifiedPreliminarySurfaceLevel,
        "minecraft:overworld_amplified/preliminary_surface_level",
        366,
    ),
    (
        DensityGraphId::OverworldAmplifiedSlopedCheese,
        "minecraft:overworld_amplified/sloped_cheese",
        376,
    ),
    (
        DensityGraphId::OverworldLargeBiomesChunkSurfaceLevel,
        "minecraft:overworld_large_biomes/chunk_surface_level",
        378,
    ),
    (
        DensityGraphId::OverworldLargeBiomesContinents,
        "minecraft:overworld_large_biomes/continents",
        380,
    ),
    (
        DensityGraphId::OverworldLargeBiomesDepth,
        "minecraft:overworld_large_biomes/depth",
        382,
    ),
    (
        DensityGraphId::OverworldLargeBiomesErosion,
        "minecraft:overworld_large_biomes/erosion",
        384,
    ),
    (
        DensityGraphId::OverworldLargeBiomesFactor,
        "minecraft:overworld_large_biomes/factor",
        389,
    ),
    (
        DensityGraphId::OverworldLargeBiomesFinalDensity,
        "minecraft:overworld_large_biomes/final_density",
        408,
    ),
    (
        DensityGraphId::OverworldLargeBiomesJaggedness,
        "minecraft:overworld_large_biomes/jaggedness",
        411,
    ),
    (
        DensityGraphId::OverworldLargeBiomesOffset,
        "minecraft:overworld_large_biomes/offset",
        415,
    ),
    (
        DensityGraphId::OverworldLargeBiomesPreliminarySurfaceLevel,
        "minecraft:overworld_large_biomes/preliminary_surface_level",
        430,
    ),
    (
        DensityGraphId::OverworldLargeBiomesSlopedCheese,
        "minecraft:overworld_large_biomes/sloped_cheese",
        440,
    ),
    (
        DensityGraphId::OverworldLargeBiomesTemperature,
        "minecraft:overworld_large_biomes/temperature",
        441,
    ),
    (
        DensityGraphId::OverworldLargeBiomesVegetation,
        "minecraft:overworld_large_biomes/vegetation",
        442,
    ),
    (DensityGraphId::ShiftX, "minecraft:shift_x", 444),
    (DensityGraphId::ShiftZ, "minecraft:shift_z", 446),
    (DensityGraphId::Y, "minecraft:y", 447),
    (DensityGraphId::Zero, "minecraft:zero", 18),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PresetGraphId {
    OverworldAquiferBarrier = 0,
    OverworldAquiferFloodedness = 1,
    OverworldAquiferSpread = 2,
    OverworldAquiferLava = 3,
    OverworldAquiferExclusion = 4,
    AmplifiedAquiferExclusion = 5,
    LargeBiomesAquiferExclusion = 6,
    NetherTemperature = 7,
    NetherVegetation = 8,
    NetherFinalDensity = 9,
    EndFinalDensity = 10,
    CavesFinalDensity = 11,
    FloatingIslandsFinalDensity = 12,
}

pub static PRESET_GRAPH_ROOTS: [u16; 13] = [
    448, 449, 450, 451, 457, 460, 464, 465, 466, 478, 490, 497, 505,
];

static STATIC_THRESHOLDS: [f32; 10] = [
    -0.5_f32, 0.0, 0.5_f32, -0.5_f32, 0.0, 0.5_f32, -0.75_f32, -0.5_f32, 0.5_f32, 0.75_f32,
];
static STATIC_CHILDREN: [u16; 13] = [29, 32, 35, 38, 42, 44, 46, 48, 103, 105, 107, 109, 112];

static STATIC_SPLINE_POINTS: [StaticSplinePoint; 1290] = [
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 11,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 13,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 3,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 5,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 6,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 7,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 8,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 9,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.35_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 12,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 14,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.62_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 23,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 25,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 17,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 18,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 19,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 20,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 21,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 22,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.35_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 24,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 26,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.62_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 35,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 37,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 29,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 30,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 31,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 32,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 33,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 34,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.35_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 36,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 38,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.62_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 47,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 48,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 50,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 48,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 52,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 53,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 55,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 53,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 41,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 42,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 43,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 44,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 45,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 46,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 49,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 51,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 54,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 56,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.58_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.19_f32,
        value: 0,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 15,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 27,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 39,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.06_f32,
        value: 57,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 62,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 64,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 65,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 66,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 64,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 65,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 68,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 63,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.78_f32,
        value: 67,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5775_f32,
        value: 69,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.375_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 71,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 72,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 74,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 76,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 73,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.78_f32,
        value: 75,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5775_f32,
        value: 77,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.375_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.11_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 70,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.65_f32,
        value: 78,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 83,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 84,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 86,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 87,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.75_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.65_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.5954547_f32,
        value: 89,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.6054547_f32,
        value: 89,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 90,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 92,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.1_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.06_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 85,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 88,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 91,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 95,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 97,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 98,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 101,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 83,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 84,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 86,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 87,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.75_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.65_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.5954547_f32,
        value: 89,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.6054547_f32,
        value: 89,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 90,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 92,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.1_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.06_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 103,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 104,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 105,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 106,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 107,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 108,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 109,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 83,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 84,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 86,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 87,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.75_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.65_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.5954547_f32,
        value: 89,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.6054547_f32,
        value: 89,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 90,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 114,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 117,
        derivative: 0.01_f32,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 118,
        derivative: 0.01_f32,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.094000004_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.12_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 111,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 112,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 113,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 115,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 119,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 123,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 124,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 126,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 127,
        derivative: 0.5138249_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 128,
        derivative: 0.5138249_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 130,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 131,
        derivative: 0.43317974_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 132,
        derivative: 0.43317974_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 130,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 134,
        derivative: 0.3917051_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 135,
        derivative: 0.3917051_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 114,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 137,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 137,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 137,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 138,
        derivative: 0.049000014_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 140,
        derivative: 0.07_f32,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 141,
        derivative: 0.07_f32,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 137,
        derivative: 0.658_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 138,
        derivative: 0.049000014_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 145,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 146,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 148,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 146,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.12_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 129,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 133,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 136,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 139,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 142,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 143,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 144,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 147,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 149,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.58_f32,
        value: 150,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 151,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 153,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 154,
        derivative: 0.5760369_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 155,
        derivative: 0.5760369_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 130,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 157,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 158,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 130,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 157,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 158,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 161,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 162,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 162,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 162,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 163,
        derivative: 0.070000015_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.099999994_f32,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 121,
        derivative: 0.099999994_f32,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 162,
        derivative: 0.94_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 163,
        derivative: 0.070000015_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 169,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 146,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 171,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 146,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.015_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 156,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 159,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 160,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 164,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 166,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 167,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 168,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 170,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 172,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.58_f32,
        value: 173,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 174,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.1_f32,
        value: 80,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.02_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.51_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.44_f32,
        value: 82,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.18_f32,
        value: 82,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.16_f32,
        value: 102,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 110,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 125,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.25_f32,
        value: 152,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 175,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 183,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 185,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 177,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 178,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 179,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 180,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 181,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 182,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.35_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 184,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 186,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.62_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 191,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 191,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 197,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 198,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 197,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 200,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 190,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 192,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 193,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 194,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 195,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 196,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.35_f32,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 199,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 201,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.62_f32,
        value: 189,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 191,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 191,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 197,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 210,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 197,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 212,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 204,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 205,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 206,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 207,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 208,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 209,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.35_f32,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 211,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 213,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.62_f32,
        value: 203,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 215,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 191,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 215,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 215,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 191,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 215,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 215,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 222,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 223,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 215,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 225,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 223,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 215,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 227,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 228,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 188,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 215,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 230,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 228,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 216,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 217,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 218,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 219,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 220,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 221,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 224,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 226,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 229,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 231,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.58_f32,
        value: 215,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.19_f32,
        value: 0,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 187,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 202,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 214,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.06_f32,
        value: 232,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 234,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 163,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 235,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 237,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 239,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 236,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.78_f32,
        value: 238,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5775_f32,
        value: 240,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.375_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 234,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 163,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 234,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 163,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 242,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 243,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 234,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 163,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 245,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 234,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 163,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 247,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 244,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.78_f32,
        value: 246,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5775_f32,
        value: 248,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.375_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.11_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 241,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.65_f32,
        value: 249,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 83,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 252,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 86,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 254,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.75_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.65_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.5954547_f32,
        value: 256,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.6054547_f32,
        value: 256,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 257,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 92,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 122,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 122,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 122,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 259,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 122,
        derivative: 0.1_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 259,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.06_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 253,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 255,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 258,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 260,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 261,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 262,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 263,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 83,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 252,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 86,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 254,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.75_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.65_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.5954547_f32,
        value: 256,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.6054547_f32,
        value: 256,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 257,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 92,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 122,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 122,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 122,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 259,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 122,
        derivative: 0.1_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 259,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.06_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 265,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 266,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 267,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 268,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 269,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 270,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 271,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 83,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 252,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 86,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 254,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.75_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.65_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.5954547_f32,
        value: 256,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.6054547_f32,
        value: 256,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 257,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 114,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 122,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 122,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 122,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 259,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 277,
        derivative: 0.01_f32,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 278,
        derivative: 0.01_f32,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 122,
        derivative: 0.094000004_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 259,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.12_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 273,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 274,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 275,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 276,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 279,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 282,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 283,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 285,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 286,
        derivative: 0.5138249_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 287,
        derivative: 0.5138249_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 289,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 290,
        derivative: 0.43317974_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 291,
        derivative: 0.43317974_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 289,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 293,
        derivative: 0.3917051_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 294,
        derivative: 0.3917051_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 114,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 296,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 296,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 296,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 297,
        derivative: 0.049000014_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 299,
        derivative: 0.07_f32,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 300,
        derivative: 0.07_f32,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 296,
        derivative: 0.658_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 297,
        derivative: 0.049000014_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 304,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 305,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 307,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 305,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.12_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 288,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 292,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 295,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 298,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 301,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 302,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 303,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 306,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 308,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.58_f32,
        value: 309,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 310,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 312,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 313,
        derivative: 0.5760369_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 314,
        derivative: 0.5760369_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 289,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 316,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 317,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 289,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 316,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 317,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 161,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 158,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 158,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 158,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 320,
        derivative: 0.070000015_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.099999994_f32,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 281,
        derivative: 0.099999994_f32,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 158,
        derivative: 0.94_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 320,
        derivative: 0.070000015_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 325,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 305,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 327,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 305,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.015_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 280,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 281,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 130,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 315,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 318,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 319,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 321,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 322,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 323,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 324,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 326,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 328,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.58_f32,
        value: 329,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 330,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.1_f32,
        value: 251,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.02_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.51_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.44_f32,
        value: 82,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.18_f32,
        value: 82,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.16_f32,
        value: 264,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 272,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 284,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.25_f32,
        value: 311,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 331,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 339,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 341,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 333,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 334,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 335,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 336,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 337,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 338,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.35_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 340,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 342,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.62_f32,
        value: 2,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 350,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 352,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 344,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 345,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 346,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 347,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 348,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 349,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.35_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 351,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 353,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.62_f32,
        value: 16,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 361,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.1_f32,
        value: 10,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.9_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.69_f32,
        value: 363,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 355,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 356,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 357,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 358,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 359,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 360,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.35_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 362,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 364,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.62_f32,
        value: 28,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.05_f32,
        value: 4,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 372,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 48,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 374,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 48,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 376,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 53,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.2_f32,
        value: 1,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 378,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 53,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.6_f32,
        value: 366,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5_f32,
        value: 367,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 368,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.25_f32,
        value: 369,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 370,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 371,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.05_f32,
        value: 373,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 375,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 377,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 379,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.58_f32,
        value: 40,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.19_f32,
        value: 0,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 343,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 354,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 365,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.06_f32,
        value: 380,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 382,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 64,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 65,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 384,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 64,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 65,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 386,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 383,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.78_f32,
        value: 385,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5775_f32,
        value: 387,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.375_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 389,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 390,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 392,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.01_f32,
        value: 60,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.01_f32,
        value: 61,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.19999999_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.44999996_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 394,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 391,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.78_f32,
        value: 393,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.5775_f32,
        value: 395,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.375_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.11_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.03_f32,
        value: 388,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.65_f32,
        value: 396,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 83,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 84,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 86,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 87,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.75_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.65_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.5954547_f32,
        value: 89,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.6054547_f32,
        value: 89,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 90,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 92,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.1_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.06_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 398,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 399,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 400,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 401,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 402,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 403,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 404,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 83,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 84,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 86,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 87,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.75_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.65_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.5954547_f32,
        value: 89,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.6054547_f32,
        value: 89,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 90,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 92,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.1_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 96,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 59,
        derivative: 0.06_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 406,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 407,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 408,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 409,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 410,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 411,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 412,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 83,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 84,
        derivative: 0.38940096_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 86,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 87,
        derivative: 0.37788022_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.75_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.65_f32,
        value: 59,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.5954547_f32,
        value: 89,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.6054547_f32,
        value: 89,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 90,
        derivative: 0.2534563_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 114,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 117,
        derivative: 0.01_f32,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 118,
        derivative: 0.01_f32,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 93,
        derivative: 0.094000004_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 94,
        derivative: 0.007000001_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.12_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 414,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 415,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 416,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 417,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 418,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 419,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 420,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 126,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 127,
        derivative: 0.5138249_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 128,
        derivative: 0.5138249_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 130,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 131,
        derivative: 0.43317974_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 132,
        derivative: 0.43317974_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 130,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 134,
        derivative: 0.3917051_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 135,
        derivative: 0.3917051_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 114,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 137,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 137,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 137,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 138,
        derivative: 0.049000014_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 140,
        derivative: 0.07_f32,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 141,
        derivative: 0.07_f32,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 137,
        derivative: 0.658_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 138,
        derivative: 0.049000014_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 429,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 146,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 431,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 146,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 116,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 100,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.12_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 422,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 423,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 424,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 425,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 426,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 427,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 428,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 430,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 432,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.58_f32,
        value: 433,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 434,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 153,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 154,
        derivative: 0.5760369_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 155,
        derivative: 0.5760369_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 130,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 157,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 158,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 130,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 157,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 158,
        derivative: 0.4608295_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 161,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 162,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 162,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 162,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 163,
        derivative: 0.070000015_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.099999994_f32,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 121,
        derivative: 0.099999994_f32,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 162,
        derivative: 0.94_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 163,
        derivative: 0.070000015_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 443,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 146,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 445,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 146,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 165,
        derivative: 0.5_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -1.0,
        value: 99,
        derivative: 0.015_f32,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.0,
        value: 120,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 121,
        derivative: 0.04_f32,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 122,
        derivative: 0.049_f32,
    },
    StaticSplinePoint {
        location: -0.85_f32,
        value: 436,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.7_f32,
        value: 437,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.4_f32,
        value: 438,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.35_f32,
        value: 439,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 440,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.2_f32,
        value: 441,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.4_f32,
        value: 442,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.45_f32,
        value: 444,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.55_f32,
        value: 446,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.58_f32,
        value: 447,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.7_f32,
        value: 448,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.1_f32,
        value: 80,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -1.02_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.51_f32,
        value: 81,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.44_f32,
        value: 82,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.18_f32,
        value: 82,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.16_f32,
        value: 405,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.15_f32,
        value: 413,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: -0.1_f32,
        value: 421,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 0.25_f32,
        value: 435,
        derivative: 0.0,
    },
    StaticSplinePoint {
        location: 1.0,
        value: 449,
        derivative: 0.0,
    },
];

static STATIC_SPLINES: [StaticSplineNode; 451] = [
    StaticSplineNode::Constant(3.95_f32),
    StaticSplineNode::Constant(6.3_f32),
    StaticSplineNode::Constant(6.25_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 0,
        points_len: 2,
    },
    StaticSplineNode::Constant(2.67_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 2,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 4,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 6,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 8,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 10,
        points_len: 2,
    },
    StaticSplineNode::Constant(0.625_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 12,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 14,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 16,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 18,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 20,
        points_len: 10,
    },
    StaticSplineNode::Constant(5.47_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 30,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 32,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 34,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 36,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 38,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 40,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 42,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 44,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 46,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 48,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 50,
        points_len: 10,
    },
    StaticSplineNode::Constant(5.08_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 60,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 62,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 64,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 66,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 68,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 70,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 72,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 74,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 76,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 78,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 80,
        points_len: 10,
    },
    StaticSplineNode::Constant(4.69_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 90,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 92,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 94,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 96,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 98,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 100,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 102,
        points_len: 2,
    },
    StaticSplineNode::Constant(1.56_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 104,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 106,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 108,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 110,
        points_len: 2,
    },
    StaticSplineNode::Constant(1.37_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 112,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 114,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 116,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 118,
        points_len: 11,
    },
    StaticSplineNode::Multipoint {
        coordinate: 158,
        points_start: 129,
        points_len: 5,
    },
    StaticSplineNode::Constant(0.0),
    StaticSplineNode::Constant(0.63_f32),
    StaticSplineNode::Constant(0.3_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 134,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 136,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.315_f32),
    StaticSplineNode::Constant(0.15_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 139,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 141,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 144,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 146,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 149,
        points_len: 4,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 153,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 155,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 157,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 160,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 162,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 165,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 167,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 170,
        points_len: 4,
    },
    StaticSplineNode::Multipoint {
        coordinate: 158,
        points_start: 174,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.044_f32),
    StaticSplineNode::Constant(-0.2222_f32),
    StaticSplineNode::Constant(-0.12_f32),
    StaticSplineNode::Constant(-0.08880186_f32),
    StaticSplineNode::Constant(0.69000006_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 177,
        points_len: 2,
    },
    StaticSplineNode::Constant(-0.115760356_f32),
    StaticSplineNode::Constant(0.6400001_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 179,
        points_len: 2,
    },
    StaticSplineNode::Constant(2.9802322e-08_f32),
    StaticSplineNode::Constant(0.100000024_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 181,
        points_len: 6,
    },
    StaticSplineNode::Constant(-0.3_f32),
    StaticSplineNode::Constant(0.05_f32),
    StaticSplineNode::Constant(0.060000002_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 187,
        points_len: 5,
    },
    StaticSplineNode::Constant(-0.15_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 192,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 197,
        points_len: 5,
    },
    StaticSplineNode::Constant(-0.02_f32),
    StaticSplineNode::Constant(-0.03_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 202,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 207,
        points_len: 7,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 214,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 216,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 218,
        points_len: 6,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 224,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 229,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 234,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 239,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 244,
        points_len: 7,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 251,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 253,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 255,
        points_len: 6,
    },
    StaticSplineNode::Constant(-0.25_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 261,
        points_len: 5,
    },
    StaticSplineNode::Constant(-0.1_f32),
    StaticSplineNode::Constant(0.001_f32),
    StaticSplineNode::Constant(0.003_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 266,
        points_len: 5,
    },
    StaticSplineNode::Constant(0.01_f32),
    StaticSplineNode::Constant(0.03_f32),
    StaticSplineNode::Constant(0.1_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 271,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 276,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 281,
        points_len: 7,
    },
    StaticSplineNode::Constant(0.20235021_f32),
    StaticSplineNode::Constant(0.7161751_f32),
    StaticSplineNode::Constant(1.23_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 288,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.2_f32),
    StaticSplineNode::Constant(0.44682026_f32),
    StaticSplineNode::Constant(0.88_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 291,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.30829495_f32),
    StaticSplineNode::Constant(0.70000005_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 294,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.35_f32),
    StaticSplineNode::Constant(0.42000002_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 297,
        points_len: 5,
    },
    StaticSplineNode::Constant(0.0069999998_f32),
    StaticSplineNode::Constant(0.021_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 302,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 307,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 312,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 317,
        points_len: 5,
    },
    StaticSplineNode::Constant(0.17_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 322,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 325,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 330,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 333,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 338,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 343,
        points_len: 11,
    },
    StaticSplineNode::Constant(0.34792626_f32),
    StaticSplineNode::Constant(0.9239631_f32),
    StaticSplineNode::Constant(1.5_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 354,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.5391705_f32),
    StaticSplineNode::Constant(1.0),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 357,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 360,
        points_len: 3,
    },
    StaticSplineNode::Constant(-0.2_f32),
    StaticSplineNode::Constant(0.5_f32),
    StaticSplineNode::Constant(0.6_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 363,
        points_len: 5,
    },
    StaticSplineNode::Constant(-0.05_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 368,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 373,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 378,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 383,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 388,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 391,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 396,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 399,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 404,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 409,
        points_len: 11,
    },
    StaticSplineNode::Multipoint {
        coordinate: 158,
        points_start: 420,
        points_len: 10,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 430,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 432,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 434,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 436,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 438,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 440,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 442,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 444,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 446,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 448,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 450,
        points_len: 10,
    },
    StaticSplineNode::Constant(0.6969027_f32),
    StaticSplineNode::Constant(0.6530563_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 460,
        points_len: 2,
    },
    StaticSplineNode::Constant(0.4351369_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 462,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 464,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 466,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 468,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 470,
        points_len: 2,
    },
    StaticSplineNode::Constant(0.13888884_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 472,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 474,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 476,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 478,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 480,
        points_len: 10,
    },
    StaticSplineNode::Constant(0.6299603_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 490,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 492,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 494,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 496,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 498,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 500,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 502,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 504,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 506,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 508,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 510,
        points_len: 10,
    },
    StaticSplineNode::Constant(0.6050052_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 520,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 522,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 524,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 526,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 528,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 530,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 532,
        points_len: 2,
    },
    StaticSplineNode::Constant(0.2972561_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 534,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 536,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 538,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 540,
        points_len: 2,
    },
    StaticSplineNode::Constant(0.2688383_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 542,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 544,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 546,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 548,
        points_len: 11,
    },
    StaticSplineNode::Multipoint {
        coordinate: 158,
        points_start: 559,
        points_len: 5,
    },
    StaticSplineNode::Constant(1.26_f32),
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 564,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 566,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 569,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 571,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 574,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 576,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 579,
        points_len: 4,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 583,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 585,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 587,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 590,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 592,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 595,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 597,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 600,
        points_len: 4,
    },
    StaticSplineNode::Multipoint {
        coordinate: 158,
        points_start: 604,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.088_f32),
    StaticSplineNode::Constant(1.3800001_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 607,
        points_len: 2,
    },
    StaticSplineNode::Constant(1.2800002_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 609,
        points_len: 2,
    },
    StaticSplineNode::Constant(5.9604645e-08_f32),
    StaticSplineNode::Constant(0.20000005_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 611,
        points_len: 6,
    },
    StaticSplineNode::Constant(0.120000005_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 617,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 622,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 627,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 632,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 637,
        points_len: 7,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 644,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 646,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 648,
        points_len: 6,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 654,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 659,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 664,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 669,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 674,
        points_len: 7,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 681,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 683,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 685,
        points_len: 6,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 691,
        points_len: 5,
    },
    StaticSplineNode::Constant(0.002_f32),
    StaticSplineNode::Constant(0.006_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 696,
        points_len: 5,
    },
    StaticSplineNode::Constant(0.02_f32),
    StaticSplineNode::Constant(0.06_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 701,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 706,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 711,
        points_len: 7,
    },
    StaticSplineNode::Constant(0.40470043_f32),
    StaticSplineNode::Constant(1.4323502_f32),
    StaticSplineNode::Constant(2.46_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 718,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.4_f32),
    StaticSplineNode::Constant(0.8936405_f32),
    StaticSplineNode::Constant(1.76_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 721,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.6165899_f32),
    StaticSplineNode::Constant(1.4000001_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 724,
        points_len: 3,
    },
    StaticSplineNode::Constant(0.7_f32),
    StaticSplineNode::Constant(0.84000003_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 727,
        points_len: 5,
    },
    StaticSplineNode::Constant(0.0139999995_f32),
    StaticSplineNode::Constant(0.042_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 732,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 737,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 742,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 747,
        points_len: 5,
    },
    StaticSplineNode::Constant(0.34_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 752,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 755,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 760,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 763,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 768,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 773,
        points_len: 11,
    },
    StaticSplineNode::Constant(0.6958525_f32),
    StaticSplineNode::Constant(1.8479263_f32),
    StaticSplineNode::Constant(3.0),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 784,
        points_len: 3,
    },
    StaticSplineNode::Constant(1.078341_f32),
    StaticSplineNode::Constant(2.0),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 787,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 790,
        points_len: 3,
    },
    StaticSplineNode::Constant(1.2_f32),
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 793,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 798,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 803,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 808,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 813,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 818,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 821,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 826,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 829,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 834,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 159,
        points_start: 839,
        points_len: 11,
    },
    StaticSplineNode::Multipoint {
        coordinate: 158,
        points_start: 850,
        points_len: 10,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 860,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 862,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 864,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 866,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 868,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 870,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 872,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 874,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 876,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 878,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 880,
        points_len: 10,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 890,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 892,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 894,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 896,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 898,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 900,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 902,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 904,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 906,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 908,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 910,
        points_len: 10,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 920,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 922,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 924,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 926,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 928,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 930,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 932,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 934,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 936,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 938,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 940,
        points_len: 10,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 950,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 952,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 954,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 956,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 958,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 960,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 962,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 964,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 966,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 968,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 970,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 972,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 974,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 976,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 978,
        points_len: 11,
    },
    StaticSplineNode::Multipoint {
        coordinate: 385,
        points_start: 989,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 994,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 996,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 999,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1001,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 1004,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1006,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 1009,
        points_len: 4,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 1013,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 1015,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1017,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 1020,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1022,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 160,
        points_start: 1025,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1027,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 1030,
        points_len: 4,
    },
    StaticSplineNode::Multipoint {
        coordinate: 385,
        points_start: 1034,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1037,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1039,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1041,
        points_len: 6,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1047,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1052,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1057,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1062,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 1067,
        points_len: 7,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1074,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1076,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1078,
        points_len: 6,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1084,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1089,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1094,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1099,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 1104,
        points_len: 7,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1111,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1113,
        points_len: 2,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1115,
        points_len: 6,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1121,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1126,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1131,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1136,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 1141,
        points_len: 7,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1148,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1151,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1154,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1157,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1162,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1167,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1172,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1177,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1182,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1185,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1190,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1193,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1198,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 1203,
        points_len: 11,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1214,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1217,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1220,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1223,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1228,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1233,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1238,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1243,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1248,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1251,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1256,
        points_len: 3,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1259,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 161,
        points_start: 1264,
        points_len: 5,
    },
    StaticSplineNode::Multipoint {
        coordinate: 386,
        points_start: 1269,
        points_len: 11,
    },
    StaticSplineNode::Multipoint {
        coordinate: 385,
        points_start: 1280,
        points_len: 10,
    },
];

static STATIC_NODES: [StaticDfNode; 506] = [
    StaticDfNode::OldBlendedNoise {
        xz_scale: 0.25,
        y_scale: 0.25,
        xz_factor: 80.0,
        y_factor: 160.0,
        smear_scale_multiplier: 4.0,
    },
    StaticDfNode::Constant(100.0),
    StaticDfNode::DistanceToPoint {
        point: [0, 0, 0],
        metric: DistanceMetric::Euclidean,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 1,
        right: 2,
    },
    StaticDfNode::Clamp {
        input: 3,
        min: -100.0,
        max: 80.0,
    },
    StaticDfNode::Constant(8.0),
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 4,
        right: 5,
    },
    StaticDfNode::Constant(0.0078125_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 6,
        right: 7,
    },
    StaticDfNode::Slice {
        axis: Axis::Y,
        coordinate: 0,
        input: 8,
    },
    StaticDfNode::EndOuterIslands,
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 9,
        right: 10,
    },
    StaticDfNode::Cache(11),
    StaticDfNode::Ref(DensityGraphId::EndIslands),
    StaticDfNode::Ref(DensityGraphId::EndBase3dNoise),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 13,
        right: 14,
    },
    StaticDfNode::OldBlendedNoise {
        xz_scale: 0.25,
        y_scale: 0.375,
        xz_factor: 80.0,
        y_factor: 60.0,
        smear_scale_multiplier: 8.0,
    },
    StaticDfNode::OldBlendedNoise {
        xz_scale: 0.25,
        y_scale: 0.125,
        xz_factor: 80.0,
        y_factor: 160.0,
        smear_scale_multiplier: 8.0,
    },
    StaticDfNode::Constant(0.0),
    StaticDfNode::Noise {
        noise: NoiseKey::CaveEntrance,
        xz_scale: 0.75,
        y_scale: 0.5,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(0.37_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 19,
        right: 20,
    },
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: -10,
        to_coord: 30,
        from_value: 0.3_f32,
        to_value: 0.0,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 21,
        right: 22,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldCavesSpaghettiRoughnessFunction),
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3dRarity,
        xz_scale: 2.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Cache(25),
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3d1,
        xz_scale: 1.3333333333333333,
        y_scale: 1.3333333333333333,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(0.75_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 27,
        right: 28,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3d1,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(1.0),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 30,
        right: 31,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3d1,
        xz_scale: 0.6666666666666666,
        y_scale: 0.6666666666666666,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(1.5_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 33,
        right: 34,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3d1,
        xz_scale: 0.5,
        y_scale: 0.5,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(2.0),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 36,
        right: 37,
    },
    StaticDfNode::IntervalSelect {
        input: 26,
        thresholds_start: 0,
        thresholds_len: 3,
        functions_start: 0,
        functions_len: 4,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 39,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3d2,
        xz_scale: 1.3333333333333333,
        y_scale: 1.3333333333333333,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 41,
        right: 28,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3d2,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 43,
        right: 31,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3d2,
        xz_scale: 0.6666666666666666,
        y_scale: 0.6666666666666666,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 45,
        right: 34,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3d2,
        xz_scale: 0.5,
        y_scale: 0.5,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 47,
        right: 37,
    },
    StaticDfNode::IntervalSelect {
        input: 26,
        thresholds_start: 3,
        thresholds_len: 3,
        functions_start: 4,
        functions_len: 4,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 49,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 40,
        right: 50,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti3dThickness,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(-0.011500001_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 52,
        right: 53,
    },
    StaticDfNode::Constant(-0.0765_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 54,
        right: 55,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 51,
        right: 56,
    },
    StaticDfNode::Clamp {
        input: 57,
        min: -1.0,
        max: 1.0,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 24,
        right: 58,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 23,
        right: 59,
    },
    StaticDfNode::Cache(60),
    StaticDfNode::Ref(DensityGraphId::Y),
    StaticDfNode::Noise {
        noise: NoiseKey::Noodle,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(-1.0),
    StaticDfNode::RangeChoice {
        input: 62,
        min_inclusive: -60.0,
        max_exclusive: 321.0,
        when_in_range: 63,
        when_out_of_range: 64,
    },
    StaticDfNode::Interpolated {
        input: 65,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Constant(64.0),
    StaticDfNode::Noise {
        noise: NoiseKey::NoodleThickness,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(-0.025_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 68,
        right: 69,
    },
    StaticDfNode::Constant(-0.075_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 70,
        right: 71,
    },
    StaticDfNode::RangeChoice {
        input: 62,
        min_inclusive: -60.0,
        max_exclusive: 321.0,
        when_in_range: 72,
        when_out_of_range: 18,
    },
    StaticDfNode::Interpolated {
        input: 73,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::NoodleRidgeA,
        xz_scale: 2.6666666666666665,
        y_scale: 2.6666666666666665,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::RangeChoice {
        input: 62,
        min_inclusive: -60.0,
        max_exclusive: 321.0,
        when_in_range: 75,
        when_out_of_range: 18,
    },
    StaticDfNode::Interpolated {
        input: 76,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 77,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::NoodleRidgeB,
        xz_scale: 2.6666666666666665,
        y_scale: 2.6666666666666665,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::RangeChoice {
        input: 62,
        min_inclusive: -60.0,
        max_exclusive: 321.0,
        when_in_range: 79,
        when_out_of_range: 18,
    },
    StaticDfNode::Interpolated {
        input: 80,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 81,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 78,
        right: 82,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 83,
        right: 34,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 74,
        right: 84,
    },
    StaticDfNode::RangeChoice {
        input: 66,
        min_inclusive: -1000000.0,
        max_exclusive: 0.0,
        when_in_range: 67,
        when_out_of_range: 85,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Pillar,
        xz_scale: 25.0,
        y_scale: 0.3,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 87,
        right: 37,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::PillarRareness,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 89,
        right: 64,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 90,
        right: 64,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 88,
        right: 91,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::PillarThickness,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(0.55_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 93,
        right: 94,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 95,
        right: 94,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Cube,
        input: 96,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 92,
        right: 97,
    },
    StaticDfNode::Cache(98),
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti2dModulator,
        xz_scale: 2.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti2d,
        xz_scale: 2.0,
        y_scale: 2.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(0.5_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 101,
        right: 102,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti2d,
        xz_scale: 1.3333333333333333,
        y_scale: 1.3333333333333333,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 104,
        right: 28,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti2d,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 106,
        right: 31,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti2d,
        xz_scale: 0.5,
        y_scale: 0.5,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 108,
        right: 37,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti2d,
        xz_scale: 0.3333333333333333,
        y_scale: 0.3333333333333333,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(3.0),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 110,
        right: 111,
    },
    StaticDfNode::IntervalSelect {
        input: 100,
        thresholds_start: 6,
        thresholds_len: 4,
        functions_start: 8,
        functions_len: 5,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 113,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldCavesSpaghetti2dThicknessModulator),
    StaticDfNode::Constant(0.083_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 115,
        right: 116,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 114,
        right: 117,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti2dElevation,
        xz_scale: 1.0,
        y_scale: 0.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 119,
        right: 5,
    },
    StaticDfNode::Cache(120),
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: -64,
        to_coord: 320,
        from_value: 8.0,
        to_value: -40.0,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 121,
        right: 122,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 123,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 124,
        right: 115,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Cube,
        input: 125,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 118,
        right: 126,
    },
    StaticDfNode::Clamp {
        input: 127,
        min: -1.0,
        max: 1.0,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Spaghetti2dThickness,
        xz_scale: 2.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(-0.34999996_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 129,
        right: 130,
    },
    StaticDfNode::Constant(-0.95_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 131,
        right: 132,
    },
    StaticDfNode::Cache(133),
    StaticDfNode::Noise {
        noise: NoiseKey::SpaghettiRoughnessModulator,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(-0.05_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 135,
        right: 136,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 137,
        right: 136,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::SpaghettiRoughness,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 139,
    },
    StaticDfNode::Constant(-0.4_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 140,
        right: 141,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 138,
        right: 142,
    },
    StaticDfNode::Cache(143),
    StaticDfNode::Ref(DensityGraphId::OverworldPreliminarySurfaceLevel),
    StaticDfNode::Interpolated {
        input: 145,
        cell_size_xz: 16,
        cell_size_y: 1,
    },
    StaticDfNode::Ref(DensityGraphId::ShiftX),
    StaticDfNode::Ref(DensityGraphId::ShiftZ),
    StaticDfNode::Noise {
        noise: NoiseKey::Continentalness,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 147,
        shift_y: 18,
        shift_z: 148,
    },
    StaticDfNode::Cache(149),
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: -64,
        to_coord: 320,
        from_value: 1.5_f32,
        to_value: -1.5_f32,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldOffset),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 151,
        right: 152,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Erosion,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 147,
        shift_y: 18,
        shift_z: 148,
    },
    StaticDfNode::Cache(154),
    StaticDfNode::BlendAlpha,
    StaticDfNode::Constant(10.0),
    StaticDfNode::Ref(DensityGraphId::OverworldContinents),
    StaticDfNode::Ref(DensityGraphId::OverworldErosion),
    StaticDfNode::Ref(DensityGraphId::OverworldRidges),
    StaticDfNode::Ref(DensityGraphId::OverworldRidgesFolded),
    StaticDfNode::Spline(58),
    StaticDfNode::Lerp {
        alpha: 156,
        first: 157,
        second: 162,
    },
    StaticDfNode::Cache(163),
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: -64,
        to_coord: -40,
        from_value: 0.0,
        to_value: 1.0,
    },
    StaticDfNode::Constant(0.1171875_f32),
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: 240,
        to_coord: 256,
        from_value: 1.0,
        to_value: 0.0,
    },
    StaticDfNode::Constant(-0.078125_f32),
    StaticDfNode::Ref(DensityGraphId::OverworldSlopedCheese),
    StaticDfNode::Ref(DensityGraphId::OverworldCavesEntrances),
    StaticDfNode::Constant(5.0),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 170,
        right: 171,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 169,
        right: 172,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::CaveLayer,
        xz_scale: 1.0,
        y_scale: 8.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Square,
        input: 174,
    },
    StaticDfNode::Constant(4.0),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 175,
        right: 176,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::CaveCheese,
        xz_scale: 1.0,
        y_scale: 0.6666666666666666,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(0.27_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 178,
        right: 179,
    },
    StaticDfNode::Clamp {
        input: 180,
        min: -1.0,
        max: 1.0,
    },
    StaticDfNode::Constant(-0.64_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 169,
        right: 182,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 183,
        right: 34,
    },
    StaticDfNode::Clamp {
        input: 184,
        min: 0.0,
        max: 0.5_f32,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 181,
        right: 185,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 177,
        right: 186,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 187,
        right: 170,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldCavesSpaghetti2d),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 189,
        right: 24,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 188,
        right: 190,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldCavesPillars),
    StaticDfNode::Constant(-1000000.0),
    StaticDfNode::RangeChoice {
        input: 192,
        min_inclusive: -1000000.0,
        max_exclusive: 0.03_f32,
        when_in_range: 193,
        when_out_of_range: 192,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 191,
        right: 194,
    },
    StaticDfNode::RangeChoice {
        input: 169,
        min_inclusive: -1000000.0,
        max_exclusive: 1.5625_f32,
        when_in_range: 173,
        when_out_of_range: 195,
    },
    StaticDfNode::Lerp {
        alpha: 167,
        first: 168,
        second: 196,
    },
    StaticDfNode::Lerp {
        alpha: 165,
        first: 166,
        second: 197,
    },
    StaticDfNode::BlendDensity(198),
    StaticDfNode::Constant(0.64_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 199,
        right: 200,
    },
    StaticDfNode::Interpolated {
        input: 201,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Squeeze,
        input: 202,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldCavesNoodle),
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 203,
        right: 204,
    },
    StaticDfNode::Beardifier,
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 205,
        right: 206,
    },
    StaticDfNode::Spline(79),
    StaticDfNode::Lerp {
        alpha: 156,
        first: 18,
        second: 208,
    },
    StaticDfNode::Cache(209),
    StaticDfNode::BlendOffset,
    StaticDfNode::Constant(-0.50375_f32),
    StaticDfNode::Spline(176),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 212,
        right: 213,
    },
    StaticDfNode::Lerp {
        alpha: 156,
        first: 211,
        second: 214,
    },
    StaticDfNode::Cache(215),
    StaticDfNode::Ref(DensityGraphId::OverworldOreVeinMask),
    StaticDfNode::Ref(DensityGraphId::OverworldOreVeinToggle),
    StaticDfNode::Constant(0.4_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 218,
        right: 219,
    },
    StaticDfNode::Constant(50.0),
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 221,
        right: 62,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 62,
        right: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 222,
        right: 223,
    },
    StaticDfNode::Clamp {
        input: 224,
        min: 0.0,
        max: 20.0,
    },
    StaticDfNode::Constant(0.01_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 225,
        right: 226,
    },
    StaticDfNode::Constant(-0.2_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 227,
        right: 228,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 220,
        right: 229,
    },
    StaticDfNode::Constant(0.7_f32),
    StaticDfNode::RangeChoice {
        input: 230,
        min_inclusive: 0.0,
        max_exclusive: 1000000.0,
        when_in_range: 231,
        when_out_of_range: 64,
    },
    StaticDfNode::RangeChoice {
        input: 217,
        min_inclusive: 0.0,
        max_exclusive: 1000000.0,
        when_in_range: 232,
        when_out_of_range: 64,
    },
    StaticDfNode::RangeChoice {
        input: 62,
        min_inclusive: 0.0,
        max_exclusive: 50.0,
        when_in_range: 233,
        when_out_of_range: 64,
    },
    StaticDfNode::Constant(-0.3_f32),
    StaticDfNode::Noise {
        noise: NoiseKey::OreGap,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 235,
        right: 236,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Negate,
        input: 218,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 238,
        right: 219,
    },
    StaticDfNode::Constant(-8.0),
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 240,
        right: 62,
    },
    StaticDfNode::Constant(-60.0),
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 62,
        right: 242,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 241,
        right: 243,
    },
    StaticDfNode::Clamp {
        input: 244,
        min: 0.0,
        max: 20.0,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 245,
        right: 226,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 246,
        right: 228,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 239,
        right: 247,
    },
    StaticDfNode::RangeChoice {
        input: 248,
        min_inclusive: 0.0,
        max_exclusive: 1000000.0,
        when_in_range: 231,
        when_out_of_range: 64,
    },
    StaticDfNode::RangeChoice {
        input: 217,
        min_inclusive: 0.0,
        max_exclusive: 1000000.0,
        when_in_range: 249,
        when_out_of_range: 64,
    },
    StaticDfNode::RangeChoice {
        input: 62,
        min_inclusive: -60.0,
        max_exclusive: -8.0,
        when_in_range: 250,
        when_out_of_range: 64,
    },
    StaticDfNode::Constant(0.08_f32),
    StaticDfNode::Noise {
        noise: NoiseKey::OreVeinA,
        xz_scale: 4.0,
        y_scale: 4.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::RangeChoice {
        input: 62,
        min_inclusive: -64.0,
        max_exclusive: 57.0,
        when_in_range: 253,
        when_out_of_range: 31,
    },
    StaticDfNode::Interpolated {
        input: 254,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 255,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::OreVeinB,
        xz_scale: 4.0,
        y_scale: 4.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::RangeChoice {
        input: 62,
        min_inclusive: -64.0,
        max_exclusive: 57.0,
        when_in_range: 257,
        when_out_of_range: 31,
    },
    StaticDfNode::Interpolated {
        input: 258,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 259,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 256,
        right: 260,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 252,
        right: 261,
    },
    StaticDfNode::RangeChoice {
        input: 218,
        min_inclusive: -0.4_f32,
        max_exclusive: 0.4_f32,
        when_in_range: 64,
        when_out_of_range: 262,
    },
    StaticDfNode::Cache(263),
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 218,
    },
    StaticDfNode::Clamp {
        input: 265,
        min: 0.4_f32,
        max: 0.6_f32,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 266,
        right: 31,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 267,
        right: 235,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::OreVeininess,
        xz_scale: 1.5,
        y_scale: 1.5,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::RangeChoice {
        input: 62,
        min_inclusive: -64.0,
        max_exclusive: 57.0,
        when_in_range: 269,
        when_out_of_range: 18,
    },
    StaticDfNode::Interpolated {
        input: 270,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Cache(271),
    StaticDfNode::Ref(DensityGraphId::OverworldFactor),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 153,
        right: 273,
    },
    StaticDfNode::Unary {
        op: UnaryOp::QuarterNegative,
        input: 274,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 275,
        right: 176,
    },
    StaticDfNode::Constant(-0.703125_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 276,
        right: 277,
    },
    StaticDfNode::Clamp {
        input: 278,
        min: -64.0,
        max: 64.0,
    },
    StaticDfNode::Lerp {
        alpha: 167,
        first: 168,
        second: 279,
    },
    StaticDfNode::Lerp {
        alpha: 165,
        first: 166,
        second: 280,
    },
    StaticDfNode::Constant(-0.390625_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 281,
        right: 282,
    },
    StaticDfNode::Constant(0.2734375_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Div,
        left: 284,
        right: 273,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 285,
        right: 152,
    },
    StaticDfNode::Constant(-128.0),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 286,
        right: 287,
    },
    StaticDfNode::Constant(128.0),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 288,
        right: 289,
    },
    StaticDfNode::Clamp {
        input: 290,
        min: -40.0,
        max: 320.0,
    },
    StaticDfNode::FindTopSurface {
        density: 283,
        upper_bound: 291,
        lower_bound: -64,
        cell_height: 8,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Ridge,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 147,
        shift_y: 18,
        shift_z: 148,
    },
    StaticDfNode::Cache(293),
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 160,
    },
    StaticDfNode::Constant(-0.6666667_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 295,
        right: 296,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Abs,
        input: 297,
    },
    StaticDfNode::Constant(-0.33333334_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 298,
        right: 299,
    },
    StaticDfNode::Constant(-3.0),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 300,
        right: 301,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldDepth),
    StaticDfNode::Ref(DensityGraphId::OverworldJaggedness),
    StaticDfNode::Noise {
        noise: NoiseKey::Jagged,
        xz_scale: 1500.0,
        y_scale: 0.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Unary {
        op: UnaryOp::HalfNegative,
        input: 305,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 304,
        right: 306,
    },
    StaticDfNode::Cache(307),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 303,
        right: 308,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 309,
        right: 273,
    },
    StaticDfNode::Unary {
        op: UnaryOp::QuarterNegative,
        input: 310,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 311,
        right: 176,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldBase3dNoise),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 312,
        right: 313,
    },
    StaticDfNode::Cache(314),
    StaticDfNode::Noise {
        noise: NoiseKey::Temperature,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 147,
        shift_y: 18,
        shift_z: 148,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::Vegetation,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 147,
        shift_y: 18,
        shift_z: 148,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldAmplifiedPreliminarySurfaceLevel),
    StaticDfNode::Interpolated {
        input: 318,
        cell_size_xz: 16,
        cell_size_y: 1,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldAmplifiedOffset),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 151,
        right: 320,
    },
    StaticDfNode::Spline(233),
    StaticDfNode::Lerp {
        alpha: 156,
        first: 157,
        second: 322,
    },
    StaticDfNode::Cache(323),
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: 304,
        to_coord: 320,
        from_value: 1.0,
        to_value: 0.0,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldAmplifiedSlopedCheese),
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 326,
        right: 172,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 326,
        right: 182,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 328,
        right: 34,
    },
    StaticDfNode::Clamp {
        input: 329,
        min: 0.0,
        max: 0.5_f32,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 181,
        right: 330,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 177,
        right: 331,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 332,
        right: 170,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 333,
        right: 190,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 334,
        right: 194,
    },
    StaticDfNode::RangeChoice {
        input: 326,
        min_inclusive: -1000000.0,
        max_exclusive: 1.5625_f32,
        when_in_range: 327,
        when_out_of_range: 335,
    },
    StaticDfNode::Lerp {
        alpha: 325,
        first: 168,
        second: 336,
    },
    StaticDfNode::Lerp {
        alpha: 165,
        first: 219,
        second: 337,
    },
    StaticDfNode::BlendDensity(338),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 339,
        right: 200,
    },
    StaticDfNode::Interpolated {
        input: 340,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Squeeze,
        input: 341,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 342,
        right: 204,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 343,
        right: 206,
    },
    StaticDfNode::Spline(250),
    StaticDfNode::Lerp {
        alpha: 156,
        first: 18,
        second: 345,
    },
    StaticDfNode::Cache(346),
    StaticDfNode::Spline(332),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 212,
        right: 348,
    },
    StaticDfNode::Lerp {
        alpha: 156,
        first: 211,
        second: 349,
    },
    StaticDfNode::Cache(350),
    StaticDfNode::Ref(DensityGraphId::OverworldAmplifiedFactor),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 321,
        right: 352,
    },
    StaticDfNode::Unary {
        op: UnaryOp::QuarterNegative,
        input: 353,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 354,
        right: 176,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 355,
        right: 277,
    },
    StaticDfNode::Clamp {
        input: 356,
        min: -64.0,
        max: 64.0,
    },
    StaticDfNode::Lerp {
        alpha: 325,
        first: 168,
        second: 357,
    },
    StaticDfNode::Lerp {
        alpha: 165,
        first: 219,
        second: 358,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 359,
        right: 282,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Div,
        left: 284,
        right: 352,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 361,
        right: 320,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 362,
        right: 287,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 363,
        right: 289,
    },
    StaticDfNode::Clamp {
        input: 364,
        min: -40.0,
        max: 320.0,
    },
    StaticDfNode::FindTopSurface {
        density: 360,
        upper_bound: 365,
        lower_bound: -64,
        cell_height: 8,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldAmplifiedDepth),
    StaticDfNode::Ref(DensityGraphId::OverworldAmplifiedJaggedness),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 368,
        right: 306,
    },
    StaticDfNode::Cache(369),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 367,
        right: 370,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 371,
        right: 352,
    },
    StaticDfNode::Unary {
        op: UnaryOp::QuarterNegative,
        input: 372,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 373,
        right: 176,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 374,
        right: 313,
    },
    StaticDfNode::Cache(375),
    StaticDfNode::Ref(DensityGraphId::OverworldLargeBiomesPreliminarySurfaceLevel),
    StaticDfNode::Interpolated {
        input: 377,
        cell_size_xz: 16,
        cell_size_y: 1,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::ContinentalnessLarge,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 147,
        shift_y: 18,
        shift_z: 148,
    },
    StaticDfNode::Cache(379),
    StaticDfNode::Ref(DensityGraphId::OverworldLargeBiomesOffset),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 151,
        right: 381,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::ErosionLarge,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 147,
        shift_y: 18,
        shift_z: 148,
    },
    StaticDfNode::Cache(383),
    StaticDfNode::Ref(DensityGraphId::OverworldLargeBiomesContinents),
    StaticDfNode::Ref(DensityGraphId::OverworldLargeBiomesErosion),
    StaticDfNode::Spline(381),
    StaticDfNode::Lerp {
        alpha: 156,
        first: 157,
        second: 387,
    },
    StaticDfNode::Cache(388),
    StaticDfNode::Ref(DensityGraphId::OverworldLargeBiomesSlopedCheese),
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 390,
        right: 172,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 390,
        right: 182,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 392,
        right: 34,
    },
    StaticDfNode::Clamp {
        input: 393,
        min: 0.0,
        max: 0.5_f32,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 181,
        right: 394,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 177,
        right: 395,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 396,
        right: 170,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 397,
        right: 190,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 398,
        right: 194,
    },
    StaticDfNode::RangeChoice {
        input: 390,
        min_inclusive: -1000000.0,
        max_exclusive: 1.5625_f32,
        when_in_range: 391,
        when_out_of_range: 399,
    },
    StaticDfNode::Lerp {
        alpha: 167,
        first: 168,
        second: 400,
    },
    StaticDfNode::Lerp {
        alpha: 165,
        first: 166,
        second: 401,
    },
    StaticDfNode::BlendDensity(402),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 403,
        right: 200,
    },
    StaticDfNode::Interpolated {
        input: 404,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Squeeze,
        input: 405,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 406,
        right: 204,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 407,
        right: 206,
    },
    StaticDfNode::Spline(397),
    StaticDfNode::Lerp {
        alpha: 156,
        first: 18,
        second: 409,
    },
    StaticDfNode::Cache(410),
    StaticDfNode::Spline(450),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 212,
        right: 412,
    },
    StaticDfNode::Lerp {
        alpha: 156,
        first: 211,
        second: 413,
    },
    StaticDfNode::Cache(414),
    StaticDfNode::Ref(DensityGraphId::OverworldLargeBiomesFactor),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 382,
        right: 416,
    },
    StaticDfNode::Unary {
        op: UnaryOp::QuarterNegative,
        input: 417,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 418,
        right: 176,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 419,
        right: 277,
    },
    StaticDfNode::Clamp {
        input: 420,
        min: -64.0,
        max: 64.0,
    },
    StaticDfNode::Lerp {
        alpha: 167,
        first: 168,
        second: 421,
    },
    StaticDfNode::Lerp {
        alpha: 165,
        first: 166,
        second: 422,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 423,
        right: 282,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Div,
        left: 284,
        right: 416,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 425,
        right: 381,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 426,
        right: 287,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 427,
        right: 289,
    },
    StaticDfNode::Clamp {
        input: 428,
        min: -40.0,
        max: 320.0,
    },
    StaticDfNode::FindTopSurface {
        density: 424,
        upper_bound: 429,
        lower_bound: -64,
        cell_height: 8,
    },
    StaticDfNode::Ref(DensityGraphId::OverworldLargeBiomesDepth),
    StaticDfNode::Ref(DensityGraphId::OverworldLargeBiomesJaggedness),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 432,
        right: 306,
    },
    StaticDfNode::Cache(433),
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 431,
        right: 434,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 435,
        right: 416,
    },
    StaticDfNode::Unary {
        op: UnaryOp::QuarterNegative,
        input: 436,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 437,
        right: 176,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 438,
        right: 313,
    },
    StaticDfNode::Cache(439),
    StaticDfNode::Noise {
        noise: NoiseKey::TemperatureLarge,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 147,
        shift_y: 18,
        shift_z: 148,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::VegetationLarge,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 147,
        shift_y: 18,
        shift_z: 148,
    },
    StaticDfNode::ShiftA(NoiseKey::Offset),
    StaticDfNode::Cache(443),
    StaticDfNode::ShiftB(NoiseKey::Offset),
    StaticDfNode::Cache(445),
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: -4064,
        to_coord: 4062,
        from_value: -4064.0,
        to_value: 4062.0,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::AquiferBarrier,
        xz_scale: 1.0,
        y_scale: 0.5,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::AquiferFluidLevelFloodedness,
        xz_scale: 1.0,
        y_scale: 0.67,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::AquiferFluidLevelSpread,
        xz_scale: 1.0,
        y_scale: 0.7142857142857143,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::AquiferLava,
        xz_scale: 1.0,
        y_scale: 1.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Constant(-0.225_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 452,
        right: 159,
    },
    StaticDfNode::Constant(0.9_f32),
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 303,
        right: 454,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 455,
        right: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 453,
        right: 456,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 367,
        right: 454,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 458,
        right: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 453,
        right: 459,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 452,
        right: 386,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Sub,
        left: 431,
        right: 454,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Max,
        left: 462,
        right: 18,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Min,
        left: 461,
        right: 463,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::NetherTemperature,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Noise {
        noise: NoiseKey::NetherVegetation,
        xz_scale: 0.25,
        y_scale: 0.0,
        shift_x: 18,
        shift_y: 18,
        shift_z: 18,
    },
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: -8,
        to_coord: 24,
        from_value: 0.0,
        to_value: 1.0,
    },
    StaticDfNode::Constant(2.5_f32),
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: 104,
        to_coord: 128,
        from_value: 1.0,
        to_value: 0.0,
    },
    StaticDfNode::Constant(0.9375_f32),
    StaticDfNode::Ref(DensityGraphId::NetherBase3dNoise),
    StaticDfNode::Lerp {
        alpha: 469,
        first: 470,
        second: 471,
    },
    StaticDfNode::Lerp {
        alpha: 467,
        first: 468,
        second: 472,
    },
    StaticDfNode::BlendDensity(473),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 474,
        right: 200,
    },
    StaticDfNode::Interpolated {
        input: 475,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Squeeze,
        input: 476,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 477,
        right: 206,
    },
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: 4,
        to_coord: 32,
        from_value: 0.0,
        to_value: 1.0,
    },
    StaticDfNode::Constant(-0.234375_f32),
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: 56,
        to_coord: 312,
        from_value: 1.0,
        to_value: 0.0,
    },
    StaticDfNode::Constant(-23.4375_f32),
    StaticDfNode::Ref(DensityGraphId::EndSlopedCheese),
    StaticDfNode::Lerp {
        alpha: 481,
        first: 482,
        second: 483,
    },
    StaticDfNode::Lerp {
        alpha: 479,
        first: 480,
        second: 484,
    },
    StaticDfNode::BlendDensity(485),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 486,
        right: 200,
    },
    StaticDfNode::Interpolated {
        input: 487,
        cell_size_xz: 8,
        cell_size_y: 4,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Squeeze,
        input: 488,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 489,
        right: 206,
    },
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: -72,
        to_coord: -40,
        from_value: 0.0,
        to_value: 1.0,
    },
    StaticDfNode::Lerp {
        alpha: 491,
        first: 468,
        second: 472,
    },
    StaticDfNode::BlendDensity(492),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 493,
        right: 200,
    },
    StaticDfNode::Interpolated {
        input: 494,
        cell_size_xz: 4,
        cell_size_y: 8,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Squeeze,
        input: 495,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 496,
        right: 206,
    },
    StaticDfNode::Gradient {
        axis: Axis::Y,
        tiling: TilingMode::ClampToEdge,
        from_coord: 184,
        to_coord: 440,
        from_value: 1.0,
        to_value: 0.0,
    },
    StaticDfNode::Lerp {
        alpha: 498,
        first: 482,
        second: 14,
    },
    StaticDfNode::Lerp {
        alpha: 479,
        first: 480,
        second: 499,
    },
    StaticDfNode::BlendDensity(500),
    StaticDfNode::Binary {
        op: BinaryOp::Mul,
        left: 501,
        right: 200,
    },
    StaticDfNode::Interpolated {
        input: 502,
        cell_size_xz: 8,
        cell_size_y: 4,
    },
    StaticDfNode::Unary {
        op: UnaryOp::Squeeze,
        input: 503,
    },
    StaticDfNode::Binary {
        op: BinaryOp::Add,
        left: 504,
        right: 206,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn all_55_named_graphs_and_13_presets_compile_and_eval_deterministically()
    -> Result<(), DensityError> {
        let mut rng_state = VanillaRandomState::new(42, false);
        let mut arena = CompiledDensityArena::new();

        for idx in 0..DENSITY_GRAPH_COUNT {
            let (id, name, _) = DENSITY_GRAPH_ENTRIES[idx];
            assert_eq!(id.as_index(), idx);
            assert_eq!(DensityGraphId::from_name(name), Some(id));
            if let Some(short) = name.strip_prefix("minecraft:") {
                assert_eq!(DensityGraphId::from_name(short), Some(id));
            }
            if idx > 0 {
                assert!(DENSITY_GRAPH_ENTRIES[idx - 1].1 < name);
            }

            let compiled = arena.compile_named(id, &mut rng_state)?;
            let mut ctx = SamplerContext::cached();
            let v1 = arena.sample_value(&mut ctx, compiled, 17, 64, -31);
            let mut uncached = SamplerContext::uncached();
            let v2 = arena.sample_value(&mut uncached, compiled, 17, 64, -31);
            assert!(v1.is_finite(), "graph {name} returned non-finite {v1}");
            assert!(
                approx_eq(v1, v2, 1.0e-6),
                "cached vs uncached mismatch for {name}: {v1} vs {v2}"
            );
        }

        let presets = [
            PresetGraphId::OverworldAquiferBarrier,
            PresetGraphId::OverworldAquiferFloodedness,
            PresetGraphId::OverworldAquiferSpread,
            PresetGraphId::OverworldAquiferLava,
            PresetGraphId::OverworldAquiferExclusion,
            PresetGraphId::AmplifiedAquiferExclusion,
            PresetGraphId::LargeBiomesAquiferExclusion,
            PresetGraphId::NetherTemperature,
            PresetGraphId::NetherVegetation,
            PresetGraphId::NetherFinalDensity,
            PresetGraphId::EndFinalDensity,
            PresetGraphId::CavesFinalDensity,
            PresetGraphId::FloatingIslandsFinalDensity,
        ];
        for preset in presets {
            let compiled = arena.compile_preset(preset, &mut rng_state)?;
            let mut ctx = SamplerContext::cached();
            let v = arena.sample_value(&mut ctx, compiled, -24, 48, 91);
            assert!(v.is_finite(), "preset {preset:?} returned non-finite {v}");
        }

        Ok(())
    }

    #[test]
    fn volume_and_scalar_match_on_overworld_nether_end_final_density() -> Result<(), DensityError> {
        let mut rng_state = VanillaRandomState::new(1234567, false);
        let mut arena = CompiledDensityArena::new();

        let cases = [
            (
                arena.compile_named(DensityGraphId::OverworldFinalDensity, &mut rng_state)?,
                DensityVolume::block_grid(4, 16, 4, 16, -8, -32),
            ),
            (
                arena.compile_preset(PresetGraphId::NetherFinalDensity, &mut rng_state)?,
                DensityVolume::block_grid(4, 16, 4, 0, 16, 0),
            ),
            (
                arena.compile_preset(PresetGraphId::EndFinalDensity, &mut rng_state)?,
                DensityVolume::block_grid(8, 8, 8, 64, 32, -64),
            ),
        ];

        for (compiled, vol) in cases {
            let mut out = vec![0.0_f32; vol.size()];
            let mut vol_ctx = SamplerContext::cached();
            arena.sample_volume_into(&mut vol_ctx, compiled, vol, &mut out)?;

            let mut scalar_ctx = SamplerContext::uncached();
            for iz in 0..vol.size_z {
                for ix in 0..vol.size_x {
                    for iy in 0..vol.size_y {
                        let bx = vol.block_x(ix);
                        let by = vol.block_y(iy);
                        let bz = vol.block_z(iz);
                        let expected = arena.sample_value(&mut scalar_ctx, compiled, bx, by, bz);
                        let got = out[vol.index_unchecked(ix, iy, iz)];
                        assert!(
                            approx_eq(got, expected, 1.0e-5),
                            "mismatch at ({bx},{by},{bz}): volume={got} scalar={expected}"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn custom_ast_exercises_all_33_ops_and_matches_scalar_vs_volume() -> Result<(), DensityError> {
        let mut rng_state = VanillaRandomState::new(-987654321, false);
        let mut arena = CompiledDensityArena::new();

        // Build nodes exercising custom ops not used together in a single preset:
        // distance_to_point, interval_select, find_top_surface, gradient modes,
        // div, old_blended_noise, shift_a/b, slice, beardifier, blend_alpha/offset/density.
        let mut ast = CustomDfAst::new();
        let c_two = ast.constant(2.0);
        let c_neg = ast.constant(-4.0);
        let c_hi = ast.constant(10.0);
        let grad_repeat = ast.gradient(Axis::Y, TilingMode::Repeat, 0, 16, -1.0, 1.0);
        let grad_mirror = ast.gradient(Axis::X, TilingMode::MirroredRepeat, 0, 8, 0.0, 4.0);
        let dist = ast.push(StaticDfNode::DistanceToPoint {
            point: [2, 4, -2],
            metric: DistanceMetric::Euclidean,
        });
        let div = ast.binary(BinaryOp::Div, grad_mirror, c_two);
        let half_neg = ast.unary(UnaryOp::HalfNegative, c_neg);
        let quarter_neg = ast.unary(UnaryOp::QuarterNegative, c_neg);
        let square = ast.unary(UnaryOp::Square, c_two);
        let cube = ast.unary(UnaryOp::Cube, c_two);
        let sqz = ast.unary(UnaryOp::Squeeze, c_two);
        let clamp = ast.clamp(c_hi, -1.0, 1.5);
        let shift_a = ast.push(StaticDfNode::ShiftA(NoiseKey::Offset));
        let shift_b = ast.push(StaticDfNode::ShiftB(NoiseKey::Offset));
        let old_blend = ast.push(StaticDfNode::OldBlendedNoise {
            xz_scale: 1.0,
            y_scale: 1.0,
            xz_factor: 80.0,
            y_factor: 160.0,
            smear_scale_multiplier: 8.0,
        });
        let sliced = ast.push(StaticDfNode::Slice {
            axis: Axis::Y,
            coordinate: 5,
            input: grad_repeat,
        });
        let fts = ast.push(StaticDfNode::FindTopSurface {
            density: grad_repeat,
            upper_bound: c_hi,
            lower_bound: -16,
            cell_height: 4,
        });
        let interval = ast.interval_select(grad_repeat, &[0.0], &[half_neg, quarter_neg]);
        let beard = ast.push(StaticDfNode::Beardifier);
        let b_alpha = ast.push(StaticDfNode::BlendAlpha);
        let b_offset = ast.push(StaticDfNode::BlendOffset);
        let b_density = ast.push(StaticDfNode::BlendDensity(square));
        let cached = ast.cache(cube);
        let sum_a = ast.binary(BinaryOp::Add, dist, div);
        let sum_b = ast.binary(BinaryOp::Add, sqz, clamp);
        let sum_c = ast.binary(BinaryOp::Add, shift_a, shift_b);
        let sum_d = ast.binary(BinaryOp::Add, old_blend, sliced);
        let sum_e = ast.binary(BinaryOp::Add, fts, interval);
        let sum_f = ast.binary(BinaryOp::Add, beard, b_alpha);
        let sum_g = ast.binary(BinaryOp::Add, b_offset, b_density);
        let sum_h = ast.binary(BinaryOp::Add, cached, sum_a);
        let sum_1 = ast.binary(BinaryOp::Add, sum_b, sum_c);
        let sum_2 = ast.binary(BinaryOp::Add, sum_d, sum_e);
        let sum_3 = ast.binary(BinaryOp::Add, sum_f, sum_g);
        let sum_4 = ast.binary(BinaryOp::Add, sum_h, sum_1);
        let sum_5 = ast.binary(BinaryOp::Add, sum_2, sum_3);
        let root = ast.binary(BinaryOp::Add, sum_4, sum_5);

        let compiled = arena.compile_view(ast.view(), root.into(), &mut rng_state)?;
        let vol = DensityVolume::block_grid(4, 8, 4, -2, 0, -2);
        let mut out = vec![0.0_f32; vol.size()];
        let mut vctx = SamplerContext::cached();
        arena.sample_volume_into(&mut vctx, compiled, vol, &mut out)?;

        let mut sctx = SamplerContext::uncached();
        for iz in 0..vol.size_z {
            for ix in 0..vol.size_x {
                for iy in 0..vol.size_y {
                    let bx = vol.block_x(ix);
                    let by = vol.block_y(iy);
                    let bz = vol.block_z(iz);
                    let scalar = arena.sample_value(&mut sctx, compiled, bx, by, bz);
                    let volume = out[vol.index_unchecked(ix, iy, iz)];
                    assert!(
                        approx_eq(scalar, volume, 1.0e-5),
                        "custom AST mismatch at ({bx},{by},{bz}): scalar={scalar} volume={volume}"
                    );
                }
            }
        }
        Ok(())
    }
}
