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

use crate::terrain_spline_core::{FixedTerrainSpline, Knot, SplineAxis, SplineLimits};
pub use crate::terrain_spline_core::{TerrainBuildError, TerrainSampleError, TerrainSplineSample};
#[derive(Debug)]
pub struct NormalTerrainOffsetSpline {
    core: FixedTerrainSpline,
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
        let mut result = Self {
            core: FixedTerrainSpline::new(SplineLimits {
                curves: MAX_TERRAIN_CURVES,
                knots: MAX_TERRAIN_KNOTS,
                depth: MAX_TERRAIN_DEPTH,
                visits: MAX_TERRAIN_VISITS,
                coordinates: 3,
            })?,
        };
        let beach = result.band([-0.15, 0.0, 0.0, 0.1, 0.0, -0.03], false)?;
        let low = result.band([-0.1, 0.03, 0.1, 0.1, 0.01, -0.03], false)?;
        let middle = result.band([-0.1, 0.03, 0.1, 0.7, 0.01, -0.03], true)?;
        let high = result.band([-0.05, 0.03, 0.1, 1.0, 0.01, 0.01], true)?;
        let root = result.push(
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
        result.core.set_root(root);
        Ok(result)
    }

    pub fn curve_count(&self) -> usize {
        self.core.curve_count()
    }
    pub fn knot_count(&self) -> usize {
        self.core.knot_count()
    }
    pub fn maximum_depth(&self) -> usize {
        self.core.maximum_depth()
    }
    fn push(
        &mut self,
        coordinate: TerrainCoordinate,
        points: &[Knot],
    ) -> Result<usize, TerrainBuildError> {
        let axis = match coordinate {
            TerrainCoordinate::Continents => SplineAxis::Continents,
            TerrainCoordinate::Erosion => SplineAxis::Erosion,
            TerrainCoordinate::RidgesFolded => SplineAxis::RidgesFolded,
        };
        self.core.push(axis, points)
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

    /// The same lazy three-coordinate offset API and fixed work limit.
    pub fn sample<E>(
        &self,
        mut coordinate: impl FnMut(TerrainCoordinate) -> Result<f32, E>,
        maximum_visits: usize,
    ) -> Result<TerrainSplineSample, TerrainSampleError<E>> {
        // Admission restricts this tree to axes0..3; raw ridges cannot enter it.
        let axes = [
            TerrainCoordinate::Continents,
            TerrainCoordinate::Erosion,
            TerrainCoordinate::RidgesFolded,
        ];
        self.core
            .sample(|axis| coordinate(axes[axis.index()]), maximum_visits)
    }
}
