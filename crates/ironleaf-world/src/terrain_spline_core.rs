//! Private fixed-tree storage and ordered f32 evaluation shared by the selected
//! original normal terrain components. No external tree/registry admission API.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SplineAxis {
    Continents,
    Erosion,
    RidgesFolded,
    RawRidges,
}
impl SplineAxis {
    pub(crate) fn index(self) -> usize {
        match self {
            Self::Continents => 0,
            Self::Erosion => 1,
            Self::RidgesFolded => 2,
            Self::RawRidges => 3,
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub(crate) struct SplineLimits {
    pub curves: usize,
    pub knots: usize,
    pub depth: usize,
    pub visits: usize,
    pub coordinates: usize,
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
pub(crate) enum Value {
    Constant(f32),
    Curve(usize),
}
#[derive(Debug, Clone, Copy)]
pub(crate) struct Knot {
    location: f32,
    value: Value,
    derivative: f32,
}
impl Knot {
    pub(crate) fn constant(location: f32, value: f32, derivative: f32) -> Self {
        Self {
            location,
            value: Value::Constant(value),
            derivative,
        }
    }
    pub(crate) fn curve(location: f32, index: usize) -> Self {
        Self {
            location,
            value: Value::Curve(index),
            derivative: 0.0,
        }
    }
}
#[derive(Debug)]
struct Curve {
    coordinate: SplineAxis,
    start: usize,
    count: usize,
    depth: usize,
}

#[derive(Debug)]
pub(crate) struct FixedTerrainSpline {
    curves: Vec<Curve>,
    knots: Vec<Knot>,
    root: usize,
    limits: SplineLimits,
}
fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + t * (b - a)
}
impl FixedTerrainSpline {
    pub(crate) fn new(limits: SplineLimits) -> Result<Self, TerrainBuildError> {
        let mut curves = Vec::new();
        curves
            .try_reserve_exact(limits.curves)
            .map_err(|_| TerrainBuildError::AllocationCapacity)?;
        let mut knots = Vec::new();
        knots
            .try_reserve_exact(limits.knots)
            .map_err(|_| TerrainBuildError::AllocationCapacity)?;
        Ok(Self {
            curves,
            knots,
            root: 0,
            limits,
        })
    }
    pub(crate) fn set_root(&mut self, root: usize) {
        self.root = root;
    }
    pub(crate) fn curve_count(&self) -> usize {
        self.curves.len()
    }
    pub(crate) fn knot_count(&self) -> usize {
        self.knots.len()
    }
    pub(crate) fn maximum_depth(&self) -> usize {
        self.curves[self.root].depth
    }
    pub(crate) fn push(
        &mut self,
        coordinate: SplineAxis,
        points: &[Knot],
    ) -> Result<usize, TerrainBuildError> {
        if self.curves.len() >= self.limits.curves {
            return Err(TerrainBuildError::CurveLimit);
        }
        if self.knots.len() + points.len() > self.limits.knots {
            return Err(TerrainBuildError::KnotLimit);
        }
        if points.is_empty() || coordinate.index() >= self.limits.coordinates {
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
        if depth > self.limits.depth {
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

    /// Lazy coordinate reads are memoized per point, in selected-branch order.
    /// The fixed tree is immutable. Work/error policy is bounded original Rust
    /// behavior; it is not a Java exception or process-budget emulation.
    pub(crate) fn sample<E>(
        &self,
        coordinate: impl FnMut(SplineAxis) -> Result<f32, E>,
        maximum_visits: usize,
    ) -> Result<TerrainSplineSample, TerrainSampleError<E>> {
        let mut context = SampleContext {
            coordinate,
            cached: [None; 4],
            visits: 0,
            coordinate_samples: 0,
            maximum: maximum_visits.min(self.limits.visits),
        };
        let value = self.value(Value::Curve(self.root), 1, &mut context)?;
        Ok(TerrainSplineSample {
            value,
            visits: context.visits,
            coordinate_samples: context.coordinate_samples,
        })
    }

    fn value<E, F: FnMut(SplineAxis) -> Result<f32, E>>(
        &self,
        value: Value,
        depth: usize,
        context: &mut SampleContext<F>,
    ) -> Result<f32, TerrainSampleError<E>> {
        if context.visits == context.maximum {
            return Err(TerrainSampleError::VisitLimit);
        }
        if depth > self.limits.depth {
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
    cached: [Option<f32>; 4],
    visits: usize,
    coordinate_samples: usize,
    maximum: usize,
}

impl FixedTerrainSpline {
    /// Logical requested slot payload, not allocator capacity or stack frames.
    pub(crate) fn bounded_storage_bytes(curves: usize, knots: usize) -> Option<usize> {
        curves
            .checked_mul(core::mem::size_of::<Curve>())?
            .checked_add(knots.checked_mul(core::mem::size_of::<Knot>())?)
    }
}
