//! Original fixed normal-Overworld terrain-offset spline, not a spline registry.
//! Selected 26.3 construction facts and f32 evaluation are documented in the
//! handoff. No amplified mode, historical blending or genuine Java oracle.

pub const MAX_TERRAIN_CURVES: usize = 41;
pub const MAX_TERRAIN_KNOTS: usize = 256;
pub const MAX_TERRAIN_DEPTH: usize = 5;
pub const MAX_TERRAIN_VISITS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainCoordinate {
    Continents,
    Erosion,
    RidgesFolded,
}
impl TerrainCoordinate {
    fn index(self) -> usize {
        match self {
            Self::Continents => 0,
            Self::Erosion => 1,
            Self::RidgesFolded => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainBuildError {
    AllocationCapacity,
    CurveLimit,
    KnotLimit,
    InvalidKnot,
    ForwardReference,
    DepthLimit,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainSampleError<E> {
    Coordinate(E),
    VisitLimit,
    DepthLimit,
    NonFinite,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainSplineSample {
    pub value: f32,
    pub visits: usize,
    pub coordinate_samples: usize,
}

#[derive(Debug, Clone, Copy)]
enum Value {
    Constant(f32),
    Curve(usize),
}
#[derive(Debug, Clone, Copy)]
struct Knot {
    location: f32,
    value: Value,
    derivative: f32,
}
impl Knot {
    fn constant(location: f32, value: f32, derivative: f32) -> Self {
        Self {
            location,
            value: Value::Constant(value),
            derivative,
        }
    }
    fn curve(location: f32, index: usize) -> Self {
        Self {
            location,
            value: Value::Curve(index),
            derivative: 0.0,
        }
    }
}
#[derive(Debug)]
struct Curve {
    coordinate: TerrainCoordinate,
    start: usize,
    count: usize,
    depth: usize,
}

#[derive(Debug)]
pub struct NormalTerrainOffsetSpline {
    curves: Vec<Curve>,
    knots: Vec<Knot>,
    root: usize,
}

fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + t * (b - a)
}
fn maximum(a: f32, b: f32) -> f32 {
    if a == 0.0 && b == 0.0 {
        f32::from_bits(a.to_bits() & b.to_bits())
    } else if a > b {
        a
    } else {
        b
    }
}
fn minimum(a: f32, b: f32) -> f32 {
    if a == 0.0 && b == 0.0 {
        f32::from_bits(a.to_bits() | b.to_bits())
    } else if a < b {
        a
    } else {
        b
    }
}

/// Selected ConstAddSampler seam: spline float first, float literal second.
/// This deliberately does not widen a decimal -0.50375 to f64 before adding.
pub fn unblended_offset(spline: f32) -> f32 {
    spline + (-0.50375_f32)
}

impl NormalTerrainOffsetSpline {
    /// Fixed selected construction, bounded and fallible; no per-sample build.
    pub fn new() -> Result<Self, TerrainBuildError> {
        let mut curves = Vec::new();
        curves
            .try_reserve_exact(MAX_TERRAIN_CURVES)
            .map_err(|_| TerrainBuildError::AllocationCapacity)?;
        let mut knots = Vec::new();
        knots
            .try_reserve_exact(MAX_TERRAIN_KNOTS)
            .map_err(|_| TerrainBuildError::AllocationCapacity)?;
        let mut result = Self {
            curves,
            knots,
            root: 0,
        };
        let beach = result.band([-0.15, 0.0, 0.0, 0.1, 0.0, -0.03], false)?;
        let low = result.band([-0.1, 0.03, 0.1, 0.1, 0.01, -0.03], false)?;
        let middle = result.band([-0.1, 0.03, 0.1, 0.7, 0.01, -0.03], true)?;
        let high = result.band([-0.05, 0.03, 0.1, 1.0, 0.01, 0.01], true)?;
        result.root = result.push(
            TerrainCoordinate::Continents,
            &[
                Knot::constant(-1.1, 0.044, 0.0),
                Knot::constant(-1.02, -0.2222, 0.0),
                Knot::constant(-0.51, -0.2222, 0.0),
                Knot::constant(-0.44, -0.12, 0.0),
                Knot::constant(-0.18, -0.12, 0.0),
                Knot::curve(-0.16, beach),
                Knot::curve(-0.15, beach),
                Knot::curve(-0.1, low),
                Knot::curve(0.25, middle),
                Knot::curve(1.0, high),
            ],
        )?;
        Ok(result)
    }

    pub fn curve_count(&self) -> usize {
        self.curves.len()
    }
    pub fn knot_count(&self) -> usize {
        self.knots.len()
    }
    pub fn maximum_depth(&self) -> usize {
        self.curves[self.root].depth
    }

    fn push(
        &mut self,
        coordinate: TerrainCoordinate,
        points: &[Knot],
    ) -> Result<usize, TerrainBuildError> {
        if self.curves.len() >= MAX_TERRAIN_CURVES {
            return Err(TerrainBuildError::CurveLimit);
        }
        if self.knots.len() + points.len() > MAX_TERRAIN_KNOTS {
            return Err(TerrainBuildError::KnotLimit);
        }
        if points.is_empty() {
            return Err(TerrainBuildError::InvalidKnot);
        }
        let mut depth = 1;
        for (index, point) in points.iter().enumerate() {
            if !point.location.is_finite()
                || !point.derivative.is_finite()
                || (index > 0 && point.location <= points[index - 1].location)
            {
                return Err(TerrainBuildError::InvalidKnot);
            }
            let child_depth = match point.value {
                Value::Constant(value) if value.is_finite() => 1,
                Value::Constant(_) => return Err(TerrainBuildError::InvalidKnot),
                Value::Curve(child) => {
                    self.curves
                        .get(child)
                        .ok_or(TerrainBuildError::ForwardReference)?
                        .depth
                }
            };
            depth = depth.max(child_depth + 1);
        }
        if depth > MAX_TERRAIN_DEPTH {
            return Err(TerrainBuildError::DepthLimit);
        }
        let index = self.curves.len();
        self.curves.push(Curve {
            coordinate,
            start: self.knots.len(),
            count: points.len(),
            depth,
        });
        self.knots.extend_from_slice(points);
        Ok(index)
    }

    fn ridge(&mut self, values: [f32; 5], minimum_slope: f32) -> Result<usize, TerrainBuildError> {
        let [valley, low, middle, high, peak] = values;
        let first = maximum(0.5 * (low - valley), minimum_slope);
        let second = 5.0 * (middle - low);
        self.push(
            TerrainCoordinate::RidgesFolded,
            &[
                Knot::constant(-1.0, valley, first),
                Knot::constant(-0.4, low, minimum(first, second)),
                Knot::constant(0.0, middle, second),
                Knot::constant(0.4, high, 2.0 * (high - middle)),
                Knot::constant(1.0, peak, 0.7 * (peak - high)),
            ],
        )
    }

    fn mountain_value(ridge: f32, modulation: f32) -> f32 {
        let slope = 1.0 - (1.0 - modulation) * 0.5;
        let intercept = 0.5 * (1.0 - modulation);
        let height = (ridge + 1.17) * 0.46082947;
        let value = height * slope - intercept;
        if ridge < -0.7 {
            maximum(value, -0.2222)
        } else {
            maximum(value, 0.0)
        }
    }

    fn mountain(&mut self, modulation: f32, saddle: bool) -> Result<usize, TerrainBuildError> {
        let low = Self::mountain_value(-1.0, modulation);
        let high = Self::mountain_value(1.0, modulation);
        let slope = 1.0 - (1.0 - modulation) * 0.5;
        let intercept = 0.5 * (1.0 - modulation);
        let zero = intercept / (0.46082947 * slope) - 1.17;
        if -0.65 < zero && zero < 1.0 {
            let river_low = Self::mountain_value(-0.75, modulation);
            let river_high = Self::mountain_value(-0.65, modulation);
            let zero_height = Self::mountain_value(zero, modulation);
            let low_derivative = (river_low - low) / (-0.75 - (-1.0));
            let high_derivative = (high - zero_height) / (1.0 - zero);
            self.push(
                TerrainCoordinate::RidgesFolded,
                &[
                    Knot::constant(-1.0, low, low_derivative),
                    Knot::constant(-0.75, river_low, 0.0),
                    Knot::constant(-0.65, river_high, 0.0),
                    Knot::constant(zero - 0.01, zero_height, 0.0),
                    Knot::constant(zero, zero_height, high_derivative),
                    Knot::constant(1.0, high, high_derivative),
                ],
            )
        } else {
            let derivative = (high - low) / (1.0 - (-1.0));
            if saddle {
                self.push(
                    TerrainCoordinate::RidgesFolded,
                    &[
                        Knot::constant(-1.0, maximum(0.2, low), 0.0),
                        Knot::constant(0.0, lerp(0.5, low, high), derivative),
                        Knot::constant(1.0, high, derivative),
                    ],
                )
            } else {
                self.push(
                    TerrainCoordinate::RidgesFolded,
                    &[
                        Knot::constant(-1.0, low, derivative),
                        Knot::constant(1.0, high, derivative),
                    ],
                )
            }
        }
    }

    fn band(&mut self, parameters: [f32; 6], rugged: bool) -> Result<usize, TerrainBuildError> {
        let [valley, hill, tall_hill, mountain, plain, swamp] = parameters;
        let high_mountains = self.mountain(lerp(mountain, 0.6, 1.5), rugged)?;
        let low_mountains = self.mountain(lerp(mountain, 0.6, 1.0), rugged)?;
        let mountains = self.mountain(mountain, rugged)?;
        let broad_plateau = self.ridge(
            [
                valley - 0.15,
                0.5 * mountain,
                lerp(0.5, 0.5, 0.5) * mountain,
                0.5 * mountain,
                0.6 * mountain,
            ],
            0.5,
        )?;
        let narrow_plateau = self.ridge(
            [
                valley,
                plain * mountain,
                hill * mountain,
                0.5 * mountain,
                0.6 * mountain,
            ],
            0.5,
        )?;
        let plains = self.ridge([valley, plain, plain, hill, tall_hill], 0.5)?;
        let inland_plains = self.ridge([valley, plain, plain, hill, tall_hill], 0.5)?;
        let hills = self.push(
            TerrainCoordinate::RidgesFolded,
            &[
                Knot::constant(-1.0, valley, 0.0),
                Knot::curve(-0.4, plains),
                Knot::constant(0.0, tall_hill + 0.07, 0.0),
            ],
        )?;
        let swamps = self.ridge([-0.02, swamp, swamp, hill, tall_hill], 0.0)?;
        let mut points = [Knot::constant(0.0, 0.0, 0.0); 11];
        points[..6].copy_from_slice(&[
            Knot::curve(-0.85, high_mountains),
            Knot::curve(-0.7, low_mountains),
            Knot::curve(-0.4, mountains),
            Knot::curve(-0.35, broad_plateau),
            Knot::curve(-0.1, narrow_plateau),
            Knot::curve(0.2, plains),
        ]);
        let last = if rugged {
            points[6..10].copy_from_slice(&[
                Knot::curve(0.4, inland_plains),
                Knot::curve(0.45, hills),
                Knot::curve(0.55, hills),
                Knot::curve(0.58, inland_plains),
            ]);
            10
        } else {
            6
        };
        points[last] = Knot::curve(0.7, swamps);
        self.push(TerrainCoordinate::Erosion, &points[..=last])
    }

    /// Lazy coordinate reads are memoized per point, in selected-branch order.
    /// The fixed tree is immutable. Work/error policy is bounded original Rust
    /// behavior; it is not a Java exception or process-budget emulation.
    pub fn sample<E>(
        &self,
        coordinate: impl FnMut(TerrainCoordinate) -> Result<f32, E>,
        maximum_visits: usize,
    ) -> Result<TerrainSplineSample, TerrainSampleError<E>> {
        let mut context = SampleContext {
            coordinate,
            cached: [None; 3],
            visits: 0,
            coordinate_samples: 0,
            maximum: maximum_visits.min(MAX_TERRAIN_VISITS),
        };
        let value = self.value(Value::Curve(self.root), 1, &mut context)?;
        Ok(TerrainSplineSample {
            value,
            visits: context.visits,
            coordinate_samples: context.coordinate_samples,
        })
    }

    fn value<E, F: FnMut(TerrainCoordinate) -> Result<f32, E>>(
        &self,
        value: Value,
        depth: usize,
        context: &mut SampleContext<F>,
    ) -> Result<f32, TerrainSampleError<E>> {
        if context.visits == context.maximum {
            return Err(TerrainSampleError::VisitLimit);
        }
        if depth > MAX_TERRAIN_DEPTH {
            return Err(TerrainSampleError::DepthLimit);
        }
        context.visits += 1;
        let result = match value {
            Value::Constant(value) => value,
            Value::Curve(index) => {
                let curve = &self.curves[index];
                let coordinate_index = curve.coordinate.index();
                let input = if let Some(value) = context.cached[coordinate_index] {
                    value
                } else {
                    let value = (context.coordinate)(curve.coordinate)
                        .map_err(TerrainSampleError::Coordinate)?;
                    if !value.is_finite() {
                        return Err(TerrainSampleError::NonFinite);
                    }
                    context.cached[coordinate_index] = Some(value);
                    context.coordinate_samples += 1;
                    value
                };
                let points = &self.knots[curve.start..curve.start + curve.count];
                // First knot strictly greater than input. Equal selects the
                // interval beginning at that knot and still samples both ends.
                let mut first = 0;
                let mut end = points.len();
                while first < end {
                    let middle = first + (end - first) / 2;
                    if input < points[middle].location {
                        end = middle;
                    } else {
                        first = middle + 1;
                    }
                }
                if first == 0 || first == points.len() {
                    let point = if first == 0 {
                        points[0]
                    } else {
                        points[points.len() - 1]
                    };
                    let sampled = self.value(point.value, depth + 1, context)?;
                    if point.derivative == 0.0 {
                        sampled
                    } else {
                        sampled + point.derivative * (input - point.location)
                    }
                } else {
                    let a = points[first - 1];
                    let b = points[first];
                    let t = (input - a.location) / (b.location - a.location);
                    let left = self.value(a.value, depth + 1, context)?;
                    let right = self.value(b.value, depth + 1, context)?;
                    let low = a.derivative * (b.location - a.location) - (right - left);
                    let high = -b.derivative * (b.location - a.location) + (right - left);
                    lerp(t, left, right) + t * (1.0 - t) * lerp(t, low, high)
                }
            }
        };
        if !result.is_finite() {
            return Err(TerrainSampleError::NonFinite);
        }
        Ok(result)
    }
}

struct SampleContext<F> {
    coordinate: F,
    cached: [Option<f32>; 3],
    visits: usize,
    coordinate_samples: usize,
    maximum: usize,
}
