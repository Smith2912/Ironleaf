//! Original fixed normal, unblended Factor and unscaled Jaggedness splines.
//! Selected finite 26.3 facts are recorded in the handoff; no amplified or
//! blending modes, imported registry, or Java oracle are supplied here.

use crate::{
    terrain_offset::{TerrainBuildError, TerrainSampleError, TerrainSplineSample},
    terrain_spline_core::{FixedTerrainSpline, Knot, SplineAxis as Axis, SplineLimits},
};

pub const MAX_FACTOR_CURVES: usize = 25;
pub const MAX_FACTOR_KNOTS: usize = 96;
pub const MAX_JAGGEDNESS_CURVES: usize = 12;
pub const MAX_JAGGEDNESS_KNOTS: usize = 40;
pub const MAX_SHAPE_DEPTH: usize = 5;
pub const MAX_SHAPE_VISITS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalTerrainShapeKind {
    Factor,
    UnscaledJaggedness,
}

#[derive(Debug)]
pub struct NormalTerrainShapeSpline {
    core: FixedTerrainSpline,
}

impl NormalTerrainShapeSpline {
    pub fn new(kind: NormalTerrainShapeKind) -> Result<Self, TerrainBuildError> {
        let (curves, knots) = match kind {
            NormalTerrainShapeKind::Factor => (MAX_FACTOR_CURVES, MAX_FACTOR_KNOTS),
            NormalTerrainShapeKind::UnscaledJaggedness => {
                (MAX_JAGGEDNESS_CURVES, MAX_JAGGEDNESS_KNOTS)
            }
        };
        let mut result = Self {
            core: FixedTerrainSpline::new(SplineLimits {
                curves,
                knots,
                depth: MAX_SHAPE_DEPTH,
                visits: MAX_SHAPE_VISITS,
                coordinates: 4,
            })?,
        };
        let root = match kind {
            NormalTerrainShapeKind::Factor => {
                let coast = result.factor_region(6.25, true)?;
                let near = result.factor_region(5.47, true)?;
                let middle = result.factor_region(5.08, true)?;
                let inland = result.factor_region(4.69, false)?;
                result.core.push(
                    Axis::Continents,
                    &[
                        Knot::constant(-0.19, 3.95, 0.0),
                        Knot::curve(-0.15, coast),
                        Knot::curve(-0.1, near),
                        Knot::curve(0.03, middle),
                        Knot::curve(0.06, inland),
                    ],
                )?
            }
            NormalTerrainShapeKind::UnscaledJaggedness => {
                let near = result.jagged_region([1.0, 0.5, 0.0, 0.0])?;
                let inland = result.jagged_region([1.0, 1.0, 1.0, 0.0])?;
                result.core.push(
                    Axis::Continents,
                    &[
                        Knot::constant(-0.11, 0.0, 0.0),
                        Knot::curve(0.03, near),
                        Knot::curve(0.65, inland),
                    ],
                )?
            }
        };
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

    /// Controlled input order: continents, erosion, RAW ridges, FOLDED ridges.
    /// Only coordinates selected by the fixed tree are checked and memoized.
    /// Production density evaluation uses the same lazy core through sample_with.
    pub fn sample(
        &self,
        coordinates: [f32; 4],
        maximum_visits: usize,
    ) -> Result<TerrainSplineSample, TerrainSampleError<std::convert::Infallible>> {
        self.sample_with(
            |axis| {
                Ok(coordinates[match axis {
                    Axis::Continents => 0,
                    Axis::Erosion => 1,
                    Axis::RawRidges => 2,
                    Axis::RidgesFolded => 3,
                }])
            },
            maximum_visits,
        )
    }

    pub(crate) fn sample_with<E>(
        &self,
        coordinate: impl FnMut(Axis) -> Result<f32, E>,
        maximum_visits: usize,
    ) -> Result<TerrainSplineSample, TerrainSampleError<E>> {
        self.core.sample(coordinate, maximum_visits)
    }

    fn raw_pair(&mut self, x: [f32; 2], y: [f32; 2]) -> Result<usize, TerrainBuildError> {
        self.core.push(
            Axis::RawRidges,
            &[
                Knot::constant(x[0], y[0], 0.0),
                Knot::constant(x[1], y[1], 0.0),
            ],
        )
    }

    fn factor_region(&mut self, base: f32, shattered: bool) -> Result<usize, TerrainBuildError> {
        let ordinary = self.raw_pair([-0.2, 0.2], [6.3, base])?;
        let trough = self.raw_pair([-0.05, 0.05], [6.3, 2.67])?;
        let crest = self.raw_pair([-0.05, 0.05], [2.67, 6.3])?;
        let mut points = [Knot::constant(0.0, 0.0, 0.0); 11];
        points[..6].copy_from_slice(&[
            Knot::curve(-0.6, ordinary),
            Knot::curve(-0.5, trough),
            Knot::curve(-0.35, ordinary),
            Knot::curve(-0.25, ordinary),
            Knot::curve(-0.1, crest),
            Knot::curve(0.03, ordinary),
        ]);
        let count = if shattered {
            let raw = self.raw_pair([0.0, 0.1], [base, 0.625])?;
            let folded = self.core.push(
                Axis::RidgesFolded,
                &[Knot::constant(-0.9, base, 0.0), Knot::curve(-0.69, raw)],
            )?;
            points[6..10].copy_from_slice(&[
                Knot::constant(0.35, base, 0.0),
                Knot::curve(0.45, folded),
                Knot::curve(0.55, folded),
                Knot::constant(0.62, base, 0.0),
            ]);
            10
        } else {
            let lower = self.core.push(
                Axis::RidgesFolded,
                &[
                    Knot::curve(-0.7, ordinary),
                    Knot::constant(-0.15, 1.37, 0.0),
                ],
            )?;
            let upper = self.core.push(
                Axis::RidgesFolded,
                &[Knot::curve(0.45, ordinary), Knot::constant(0.7, 1.56, 0.0)],
            )?;
            points[6..11].copy_from_slice(&[
                Knot::curve(0.05, upper),
                Knot::curve(0.4, upper),
                Knot::curve(0.45, lower),
                Knot::curve(0.55, lower),
                Knot::constant(0.58, base, 0.0),
            ]);
            11
        };
        self.core.push(Axis::Erosion, &points[..count])
    }

    fn jagged_raw(&mut self, factor: f32) -> Result<usize, TerrainBuildError> {
        self.raw_pair([-0.01, 0.01], [0.63_f32 * factor, 0.3_f32 * factor])
    }

    fn jagged_ridge(&mut self, peak: f32, high: f32) -> Result<usize, TerrainBuildError> {
        // Preserve ordered f32 construction, including computed middle knot.
        let fold = |raw: f32| -((raw.abs() - 0.6666667_f32).abs() - 0.33333334_f32) * 3.0_f32;
        let start = fold(0.4);
        let end = fold(0.56666666);
        let middle = (start + end) / 2.0_f32;
        let high_knot = if high > 0.0 {
            Knot::curve(middle, self.jagged_raw(high)?)
        } else {
            Knot::constant(middle, 0.0, 0.0)
        };
        let peak_knot = if peak > 0.0 {
            Knot::curve(1.0, self.jagged_raw(peak)?)
        } else {
            Knot::constant(1.0, 0.0, 0.0)
        };
        self.core.push(
            Axis::RidgesFolded,
            &[Knot::constant(start, 0.0, 0.0), high_knot, peak_knot],
        )
    }

    fn jagged_region(&mut self, factors: [f32; 4]) -> Result<usize, TerrainBuildError> {
        let first = self.jagged_ridge(factors[0], factors[2])?;
        let second = self.jagged_ridge(factors[1], factors[3])?;
        self.core.push(
            Axis::Erosion,
            &[
                Knot::curve(-1.0, first),
                Knot::curve(-0.78, second),
                Knot::curve(-0.5775, second),
                Knot::constant(-0.375, 0.0, 0.0),
            ],
        )
    }
}
