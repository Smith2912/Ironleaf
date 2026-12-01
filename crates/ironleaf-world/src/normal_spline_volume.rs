//! Original borrowed raw native spline volumes; no outside density operations.
use crate::{
    blended_noise::BlendedLayer,
    density_program::{DensityError, DensityNode, NativeSplineTables},
    normal_corner_coordinates::{
        BoundCornerCoordinates, CornerBindingWork, CornerCoordinateError, CornerCoordinateLimits,
    },
    normal_corner_volume::CornerFrame,
    overworld_caves::NormalOverworldSlidCaves,
    terrain_offset::{TerrainCoordinate, TerrainSampleError, TerrainSplineSample},
    terrain_spline_core::{FixedTerrainSpline, SplineAxis},
};
use ironleaf_model::ChunkPos;
const N: usize = 1225;
const B: usize = N * core::mem::size_of::<f32>();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalRawSplineField {
    RawOffsetSpline,
    RawFactorSpline,
    RawUnscaledJaggednessSpline,
}
impl NormalRawSplineField {
    fn index(self) -> usize {
        match self {
            Self::RawOffsetSpline => 0,
            Self::RawFactorSpline => 1,
            Self::RawUnscaledJaggednessSpline => 2,
        }
    }
    fn axes(self) -> usize {
        if self == Self::RawOffsetSpline { 3 } else { 4 }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplineVolumeLimit {
    Outputs,
    Values,
    Visits,
    Callbacks,
    CoordinateArrays,
    FloatPayload,
    Resident,
}
const LIMITS: [SplineVolumeLimit; 7] = [
    SplineVolumeLimit::Outputs,
    SplineVolumeLimit::Values,
    SplineVolumeLimit::Visits,
    SplineVolumeLimit::Callbacks,
    SplineVolumeLimit::CoordinateArrays,
    SplineVolumeLimit::FloatPayload,
    SplineVolumeLimit::Resident,
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeSplineVolumeError {
    Binding(DensityError),
    Coordinate(CornerCoordinateError),
    InvalidLimit(SplineVolumeLimit),
    Budget(SplineVolumeLimit),
    Scope,
    ArithmeticOverflow,
    AllocationCapacity,
    DuplicateField,
    FailedProvider,
    SplineVisitLimit,
    SplineDepthLimit,
    NonFinite,
}

/// Logical sizeof-derived residency; allocator/spare capacity and stack are separate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSplineMemoryPlan {
    pub table_payload_upper: usize,
    pub exact_noise_entry_bytes: usize,
    pub existing_owner_upper: usize,
    pub binding_staging_upper: usize,
    pub inline_upper: usize,
    pub minimum_resident: usize,
    pub maximum_resident: usize,
}
impl NativeSplineMemoryPlan {
    pub fn normal_overworld() -> Result<Self, NativeSplineVolumeError> {
        use crate::{normal_noise::NormalOctave, unadjusted_normal_sampler::SuppliedPerlinPair};
        use core::mem::size_of;
        let error = NativeSplineVolumeError::ArithmeticOverflow;
        let table = FixedTerrainSpline::bounded_storage_bytes(78, 392).ok_or(error)?;
        let entry = crate::world_random_state::noise_entry_storage_bytes();
        let terms = [
            size_of::<NormalOverworldSlidCaves>(),
            23_usize.checked_mul(entry).ok_or(error)?,
            40_usize
                .checked_mul(size_of::<BlendedLayer>())
                .ok_or(error)?,
            322_usize
                .checked_mul(size_of::<DensityNode>())
                .ok_or(error)?,
            8_usize.checked_mul(table).ok_or(error)?,
        ];
        let sum = |values: &[usize]| {
            values
                .iter()
                .try_fold(0_usize, |n, value| n.checked_add(*value))
                .ok_or(error)
        };
        let owner = sum(&terms)?;
        let staging = sum(&[
            32_usize
                .checked_mul(size_of::<SuppliedPerlinPair>())
                .ok_or(error)?,
            32_usize
                .checked_mul(size_of::<NormalOctave>())
                .ok_or(error)?,
        ])?;
        let inline = sum(&[
            size_of::<BoundNativeSplineVolumes<'_>>(),
            size_of::<[Option<crate::normal_corner_coordinates::CornerCoordinateVolume>; 4]>(),
            3_usize
                .checked_mul(size_of::<NormalRawSplineVolume>())
                .ok_or(error)?,
            size_of::<Vec<f32>>(),
        ])?;
        let resident = |floats| {
            owner
                .checked_add(inline)
                .and_then(|n| n.checked_add(staging.max(floats)))
                .ok_or(error)
        };
        Ok(Self {
            table_payload_upper: table,
            exact_noise_entry_bytes: entry,
            existing_owner_upper: owner,
            binding_staging_upper: staging,
            inline_upper: inline,
            minimum_resident: resident(44100)?,
            maximum_resident: resident(58800)?,
        })
    }
    fn resident(self, floats: usize) -> usize {
        self.existing_owner_upper + self.inline_upper + self.binding_staging_upper.max(floats)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSplineVolumeLimits {
    pub maximum_outputs: usize,
    pub maximum_output_values: usize,
    pub maximum_reserved_visits: usize,
    pub maximum_reserved_callbacks: usize,
    pub maximum_reserved_coordinate_arrays: usize,
    pub maximum_charged_float_payload_bytes: usize,
    pub maximum_logical_resident_bytes: usize,
}
impl NativeSplineVolumeLimits {
    pub fn maximum() -> Result<Self, NativeSplineVolumeError> {
        Ok(Self::hard(NativeSplineMemoryPlan::normal_overworld()?))
    }
    fn hard(memory: NativeSplineMemoryPlan) -> Self {
        Self {
            maximum_outputs: 3,
            maximum_output_values: 3675,
            maximum_reserved_visits: 117600,
            maximum_reserved_callbacks: 13475,
            maximum_reserved_coordinate_arrays: 11,
            maximum_charged_float_payload_bytes: 58800,
            maximum_logical_resident_bytes: memory.maximum_resident,
        }
    }
    fn values(self) -> [usize; 7] {
        [
            self.maximum_outputs,
            self.maximum_output_values,
            self.maximum_reserved_visits,
            self.maximum_reserved_callbacks,
            self.maximum_reserved_coordinate_arrays,
            self.maximum_charged_float_payload_bytes,
            self.maximum_logical_resident_bytes,
        ]
    }
}
pub(crate) fn preflight(
    position: ChunkPos,
    limits: NativeSplineVolumeLimits,
) -> Result<(CornerFrame, NativeSplineMemoryPlan), NativeSplineVolumeError> {
    let frame = crate::normal_corner_coordinates::validate_context(
        position,
        CornerCoordinateLimits::maximum(),
    )
    .map_err(NativeSplineVolumeError::Coordinate)?;
    let memory = NativeSplineMemoryPlan::normal_overworld()?;
    let minimum = [1, N, 39200, 3675, 3, 44100, memory.minimum_resident];
    for (index, (value, hard)) in limits
        .values()
        .into_iter()
        .zip(NativeSplineVolumeLimits::hard(memory).values())
        .enumerate()
    {
        if value < minimum[index] || value > hard {
            return Err(NativeSplineVolumeError::InvalidLimit(LIMITS[index]));
        }
    }
    Ok((frame, memory))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplineWorkProvenance {
    CanonicalCoordinateDelegation,
    SyntheticFixture,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSplineVolumeWork {
    pub provenance: SplineWorkProvenance,
    pub attempted_fields: usize,
    pub admitted_fields: usize,
    pub completed_fields: usize,
    pub reserved_values: usize,
    pub reserved_visits: usize,
    pub reserved_callbacks: usize,
    pub reserved_coordinate_arrays: usize,
    pub actual_points: usize,
    pub actual_visits: usize,
    pub actual_callbacks: usize,
    pub coordinate_array_attempts: usize,
    pub coordinate_arrays_filled: usize,
    pub output_values: usize,
    pub charged_float_peak: usize,
    pub failed_point_visit_upper: usize,
}
impl NativeSplineVolumeWork {
    fn new(provenance: SplineWorkProvenance) -> Self {
        Self {
            provenance,
            attempted_fields: 0,
            admitted_fields: 0,
            completed_fields: 0,
            reserved_values: 0,
            reserved_visits: 0,
            reserved_callbacks: 0,
            reserved_coordinate_arrays: 0,
            actual_points: 0,
            actual_visits: 0,
            actual_callbacks: 0,
            coordinate_array_attempts: 0,
            coordinate_arrays_filled: 0,
            output_values: 0,
            charged_float_peak: 0,
            failed_point_visit_upper: 0,
        }
    }
}
#[derive(Debug)]
pub struct NormalRawSplineVolume {
    seed: i64,
    position: ChunkPos,
    field: NormalRawSplineField,
    frame: CornerFrame,
    values: Vec<f32>,
}
impl NormalRawSplineVolume {
    pub fn seed(&self) -> i64 {
        self.seed
    }
    pub fn position(&self) -> ChunkPos {
        self.position
    }
    pub fn field(&self) -> NormalRawSplineField {
        self.field
    }
    pub fn origin(&self) -> [i32; 3] {
        self.frame.origin
    }
    pub fn sizes(&self) -> [usize; 3] {
        [5, 49, 5]
    }
    pub fn steps(&self) -> [i32; 3] {
        [4, 8, 4]
    }
    pub fn inclusive_max(&self) -> [i32; 3] {
        let p = self.frame.last();
        [p[0] + 3, p[1] + 7, p[2] + 3]
    }
    pub fn values(&self) -> &[f32] {
        &self.values
    }
    pub fn coordinate(&self, x: u8, y: u8, z: u8) -> Option<[i32; 3]> {
        if x >= 5 || y >= 49 || z >= 5 {
            return None;
        }
        Some(
            self.frame
                .point(usize::from(x), usize::from(y), usize::from(z)),
        )
    }
    pub fn value(&self, x: u8, y: u8, z: u8) -> Option<f32> {
        self.coordinate(x, y, z)?;
        self.values
            .get(
                self.frame
                    .index(usize::from(x), usize::from(y), usize::from(z)),
            )
            .copied()
    }
}
fn coordinate_field(axis: SplineAxis) -> crate::normal_corner_coordinates::NormalCornerCoordinate {
    use crate::normal_corner_coordinates::NormalCornerCoordinate as C;
    match axis {
        SplineAxis::Continents => C::Continents,
        SplineAxis::Erosion => C::Erosion,
        SplineAxis::RidgesFolded => C::FoldedRidges,
        SplineAxis::RawRidges => C::RawRidges,
    }
}
trait CoordinateSource {
    type Buffer;
    fn seed(&self) -> i64;
    fn position(&self) -> ChunkPos;
    fn fresh(&self) -> bool;
    fn provenance(&self) -> SplineWorkProvenance;
    fn retained(&self) -> usize;
    fn child_peak(&self) -> usize;
    fn fill(
        &mut self,
        axis: SplineAxis,
        at: usize,
    ) -> Result<Self::Buffer, NativeSplineVolumeError>;
    fn values(buffer: &Self::Buffer) -> &[f32];
    fn valid(&self, buffer: &Self::Buffer, axis: SplineAxis, frame: CornerFrame) -> bool;
}
struct CanonicalSource<'a> {
    coordinates: BoundCornerCoordinates<'a>,
}
impl CoordinateSource for CanonicalSource<'_> {
    type Buffer = crate::normal_corner_coordinates::CornerCoordinateVolume;
    fn seed(&self) -> i64 {
        self.coordinates.volume_scope().seed
    }
    fn position(&self) -> ChunkPos {
        self.coordinates.volume_scope().position
    }
    fn fresh(&self) -> bool {
        let scope = self.coordinates.volume_scope();
        !self.coordinates.failed()
            && self.coordinates.work().attempted_requests == 0
            && scope.retained_f32_bytes == 0
            && scope.limits == CornerCoordinateLimits::maximum()
            && self.coordinates.binding_work().cache_entries_after == 23
    }
    fn provenance(&self) -> SplineWorkProvenance {
        SplineWorkProvenance::CanonicalCoordinateDelegation
    }
    fn retained(&self) -> usize {
        self.coordinates.volume_scope().retained_f32_bytes
    }
    fn child_peak(&self) -> usize {
        self.coordinates.work().peak_f32_payload_bytes
    }
    fn fill(
        &mut self,
        axis: SplineAxis,
        _: usize,
    ) -> Result<Self::Buffer, NativeSplineVolumeError> {
        self.coordinates
            .fill_coordinate(coordinate_field(axis))
            .map_err(NativeSplineVolumeError::Coordinate)
    }
    fn values(buffer: &Self::Buffer) -> &[f32] {
        buffer.values()
    }
    fn valid(&self, buffer: &Self::Buffer, axis: SplineAxis, frame: CornerFrame) -> bool {
        buffer.seed() == self.seed()
            && buffer.position() == self.position()
            && buffer.field() == coordinate_field(axis)
            && buffer.origin() == frame.origin
            && buffer.sizes() == [5, 49, 5]
            && buffer.steps() == [4, 8, 4]
            && buffer.values().len() == N
    }
}
pub(crate) trait SplineEvaluator {
    fn sample(
        &self,
        field: NormalRawSplineField,
        at: usize,
        coordinate: impl FnMut(SplineAxis) -> Result<f32, NativeSplineVolumeError>,
    ) -> Result<TerrainSplineSample, TerrainSampleError<NativeSplineVolumeError>>;
}
impl SplineEvaluator for NativeSplineTables<'_> {
    fn sample(
        &self,
        field: NormalRawSplineField,
        _: usize,
        mut coordinate: impl FnMut(SplineAxis) -> Result<f32, NativeSplineVolumeError>,
    ) -> Result<TerrainSplineSample, TerrainSampleError<NativeSplineVolumeError>> {
        match field {
            NormalRawSplineField::RawOffsetSpline => self.0.sample(
                |axis| {
                    coordinate(match axis {
                        TerrainCoordinate::Continents => SplineAxis::Continents,
                        TerrainCoordinate::Erosion => SplineAxis::Erosion,
                        TerrainCoordinate::RidgesFolded => SplineAxis::RidgesFolded,
                    })
                },
                32,
            ),
            NormalRawSplineField::RawFactorSpline => self.1.sample_with(coordinate, 32),
            NormalRawSplineField::RawUnscaledJaggednessSpline => self.2.sample_with(coordinate, 32),
        }
    }
}
fn allocate() -> Result<Vec<f32>, NativeSplineVolumeError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(N)
        .map_err(|_| NativeSplineVolumeError::AllocationCapacity)?;
    result.resize(N, 0.0);
    Ok(result)
}
struct SplineEngine<S: CoordinateSource, T> {
    source: S,
    tables: T,
    frame: CornerFrame,
    limits: NativeSplineVolumeLimits,
    memory: NativeSplineMemoryPlan,
    work: NativeSplineVolumeWork,
    mask: u8,
    failed: bool,
}
impl<S: CoordinateSource, T: SplineEvaluator> SplineEngine<S, T> {
    fn new(
        source: S,
        tables: T,
        frame: CornerFrame,
        limits: NativeSplineVolumeLimits,
        memory: NativeSplineMemoryPlan,
    ) -> Result<Self, NativeSplineVolumeError> {
        if !source.fresh() {
            return Err(NativeSplineVolumeError::Scope);
        }
        Ok(Self {
            work: NativeSplineVolumeWork::new(source.provenance()),
            source,
            tables,
            frame,
            limits,
            memory,
            mask: 0,
            failed: false,
        })
    }
    fn reserve(&mut self, field: NormalRawSplineField) -> Result<(), NativeSplineVolumeError> {
        if self.mask & (1 << field.index()) != 0 {
            return Err(NativeSplineVolumeError::DuplicateField);
        }
        let float_bound = (6 + field.axes() + self.work.completed_fields) * B;
        let totals = [
            self.work.admitted_fields + 1,
            self.work.reserved_values + N,
            self.work.reserved_visits + N * 32,
            self.work.reserved_callbacks + N * field.axes(),
            self.work.reserved_coordinate_arrays + field.axes(),
            float_bound,
            self.memory.resident(float_bound),
        ];
        for (index, (value, limit)) in totals.into_iter().zip(self.limits.values()).enumerate() {
            if value > limit {
                return Err(NativeSplineVolumeError::Budget(LIMITS[index]));
            }
        }
        self.work.admitted_fields += 1;
        self.work.reserved_values += N;
        self.work.reserved_visits += N * 32;
        self.work.reserved_callbacks += N * field.axes();
        self.work.reserved_coordinate_arrays += field.axes();
        Ok(())
    }
    fn fill_inner(
        &mut self,
        field: NormalRawSplineField,
    ) -> Result<NormalRawSplineVolume, NativeSplineVolumeError> {
        self.reserve(field)?;
        let seed = self.source.seed();
        let position = self.source.position();
        let issued = self.work.completed_fields * B;
        let mut output = allocate()?;
        let mut local: [Option<S::Buffer>; 4] = core::array::from_fn(|_| None);
        let Self {
            source,
            tables,
            work,
            frame,
            ..
        } = self;
        work.charged_float_peak = work.charged_float_peak.max(source.retained() + B + issued);
        for (at, out) in output.iter_mut().enumerate() {
            work.failed_point_visit_upper = 32;
            let before_callbacks = work.actual_callbacks;
            let sampled = tables
                .sample(field, at, |axis| {
                    if field == NormalRawSplineField::RawOffsetSpline
                        && axis == SplineAxis::RawRidges
                    {
                        return Err(NativeSplineVolumeError::Scope);
                    }
                    work.actual_callbacks += 1;
                    let slot = axis.index();
                    if local[slot].is_none() {
                        work.coordinate_array_attempts += 1;
                        let held: usize = local
                            .iter()
                            .flatten()
                            .map(|b| core::mem::size_of_val(S::values(b)))
                            .sum();
                        let buffer = source.fill(axis, at)?;
                        work.charged_float_peak = work
                            .charged_float_peak
                            .max(source.child_peak() + held + B + issued);
                        if !source.valid(&buffer, axis, *frame) || S::values(&buffer).len() != N {
                            return Err(NativeSplineVolumeError::Scope);
                        }
                        local[slot] = Some(buffer);
                        work.coordinate_arrays_filled += 1;
                    }
                    let held: usize = local
                        .iter()
                        .flatten()
                        .map(|b| core::mem::size_of_val(S::values(b)))
                        .sum();
                    work.charged_float_peak = work
                        .charged_float_peak
                        .max(source.retained() + held + B + issued);
                    Ok(S::values(local[slot].as_ref().ok_or(NativeSplineVolumeError::Scope)?)[at])
                })
                .map_err(|error| match error {
                    TerrainSampleError::Coordinate(error) => error,
                    TerrainSampleError::VisitLimit => NativeSplineVolumeError::SplineVisitLimit,
                    TerrainSampleError::DepthLimit => NativeSplineVolumeError::SplineDepthLimit,
                    TerrainSampleError::NonFinite => NativeSplineVolumeError::NonFinite,
                })?;
            if sampled.coordinate_samples != work.actual_callbacks - before_callbacks
                || !sampled.value.is_finite()
            {
                return Err(NativeSplineVolumeError::Scope);
            }
            *out = sampled.value;
            work.actual_visits += sampled.visits;
            work.actual_points += 1;
            work.failed_point_visit_upper = 0;
        }
        if work.actual_callbacks > work.reserved_callbacks
            || work.actual_visits > work.reserved_visits
            || work.coordinate_arrays_filled > work.reserved_coordinate_arrays
            || work.charged_float_peak > self.limits.maximum_charged_float_payload_bytes
        {
            return Err(NativeSplineVolumeError::Scope);
        }
        drop(local);
        work.completed_fields += 1;
        work.output_values += N;
        self.mask |= 1 << field.index();
        Ok(NormalRawSplineVolume {
            seed,
            position,
            field,
            frame: self.frame,
            values: output,
        })
    }
    fn fill(
        &mut self,
        field: NormalRawSplineField,
    ) -> Result<NormalRawSplineVolume, NativeSplineVolumeError> {
        if self.failed {
            return Err(NativeSplineVolumeError::FailedProvider);
        }
        self.work.attempted_fields += 1;
        let result = self.fill_inner(field);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
/// Owns an accepted coordinate phase and borrows existing canonical tables.
pub struct BoundNativeSplineVolumes<'a> {
    engine: SplineEngine<CanonicalSource<'a>, NativeSplineTables<'a>>,
}
impl<'a> BoundNativeSplineVolumes<'a> {
    pub(crate) fn from_parts(
        coordinates: BoundCornerCoordinates<'a>,
        tables: NativeSplineTables<'a>,
        frame: CornerFrame,
        limits: NativeSplineVolumeLimits,
        memory: NativeSplineMemoryPlan,
    ) -> Result<Self, NativeSplineVolumeError> {
        Ok(Self {
            engine: SplineEngine::new(
                CanonicalSource { coordinates },
                tables,
                frame,
                limits,
                memory,
            )?,
        })
    }
    pub fn fill_raw(
        &mut self,
        field: NormalRawSplineField,
    ) -> Result<NormalRawSplineVolume, NativeSplineVolumeError> {
        self.engine.fill(field)
    }
    pub fn work(&self) -> NativeSplineVolumeWork {
        self.engine.work
    }
    pub fn coordinate_work(&self) -> crate::normal_corner_coordinates::CornerCoordinateWork {
        self.engine.source.coordinates.work()
    }
    pub fn binding_work(&self) -> CornerBindingWork {
        self.engine.source.coordinates.binding_work()
    }
    pub fn memory_plan(&self) -> NativeSplineMemoryPlan {
        self.engine.memory
    }
    pub fn failed(&self) -> bool {
        self.engine.failed
    }
    pub fn seed(&self) -> i64 {
        self.engine.source.seed()
    }
    pub fn position(&self) -> ChunkPos {
        self.engine.source.position()
    }
    pub fn table_counts(&self) -> [[usize; 3]; 3] {
        let tables = self.engine.tables;
        [
            [
                tables.0.curve_count(),
                tables.0.knot_count(),
                tables.0.maximum_depth(),
            ],
            [
                tables.1.curve_count(),
                tables.1.knot_count(),
                tables.1.maximum_depth(),
            ],
            [
                tables.2.curve_count(),
                tables.2.knot_count(),
                tables.2.maximum_depth(),
            ],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain_spline_core::{Knot, SplineLimits};
    use std::{cell::RefCell, rc::Rc};
    const FIELDS: [NormalRawSplineField; 3] = [
        NormalRawSplineField::RawOffsetSpline,
        NormalRawSplineField::RawFactorSpline,
        NormalRawSplineField::RawUnscaledJaggednessSpline,
    ];
    const TRACE_CAP: usize = 7372;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Event {
        kind: u8,
        axis: u8,
        at: u16,
    }
    type Trace = Rc<RefCell<Vec<Event>>>;
    fn log(trace: &Trace, kind: u8, axis: u8, at: usize) -> Result<(), NativeSplineVolumeError> {
        let at = u16::try_from(at).map_err(|_| NativeSplineVolumeError::Scope)?;
        let mut events = trace.borrow_mut();
        if events.len() == TRACE_CAP {
            return Err(NativeSplineVolumeError::Scope);
        }
        events.push(Event { kind, axis, at });
        Ok(())
    }
    fn toy(raw: bool) -> Result<FixedTerrainSpline, NativeSplineVolumeError> {
        let mut spline = FixedTerrainSpline::new(SplineLimits {
            curves: if raw { 4 } else { 3 },
            knots: if raw { 8 } else { 6 },
            depth: 5,
            visits: 32,
            coordinates: 4,
        })
        .map_err(|_| NativeSplineVolumeError::Scope)?;
        let raw_curve = if raw {
            Some(
                spline
                    .push(
                        SplineAxis::RawRidges,
                        &[Knot::constant(0.0, 1.0, 0.0), Knot::constant(1.0, 3.0, 0.0)],
                    )
                    .map_err(|_| NativeSplineVolumeError::Scope)?,
            )
        } else {
            None
        };
        let lower = if let Some(index) = raw_curve {
            Knot::curve(0.0, index)
        } else {
            Knot::constant(0.0, 2.0, 0.0)
        };
        let folded = spline
            .push(
                SplineAxis::RidgesFolded,
                &[lower, Knot::constant(1.0, 4.0, 0.0)],
            )
            .map_err(|_| NativeSplineVolumeError::Scope)?;
        let erosion = spline
            .push(
                SplineAxis::Erosion,
                &[Knot::curve(0.0, folded), Knot::constant(1.0, 6.0, 0.0)],
            )
            .map_err(|_| NativeSplineVolumeError::Scope)?;
        let root = spline
            .push(
                SplineAxis::Continents,
                &[Knot::constant(0.0, -0.0, 0.0), Knot::curve(1.0, erosion)],
            )
            .map_err(|_| NativeSplineVolumeError::Scope)?;
        spline.set_root(root);
        Ok(spline)
    }
    struct ToyTables {
        offset: Option<FixedTerrainSpline>,
        shape: FixedTerrainSpline,
        trace: Trace,
    }
    impl SplineEvaluator for ToyTables {
        fn sample(
            &self,
            field: NormalRawSplineField,
            at: usize,
            coordinate: impl FnMut(SplineAxis) -> Result<f32, NativeSplineVolumeError>,
        ) -> Result<TerrainSplineSample, TerrainSampleError<NativeSplineVolumeError>> {
            log(&self.trace, 0, field.index() as u8, at).map_err(TerrainSampleError::Coordinate)?;
            let spline = if field == NormalRawSplineField::RawOffsetSpline {
                self.offset.as_ref().ok_or(TerrainSampleError::Coordinate(
                    NativeSplineVolumeError::Scope,
                ))?
            } else {
                &self.shape
            };
            let value = spline.sample(coordinate, 32);
            log(&self.trace, 1, field.index() as u8, at).map_err(TerrainSampleError::Coordinate)?;
            value
        }
    }
    struct Buffer {
        values: Vec<f32>,
        axis: SplineAxis,
    }
    struct SyntheticSource {
        trace: Trace,
        dummy_caches: [Vec<f32>; 5],
        fills: usize,
        varying: bool,
        fail_at: usize,
        invalid: bool,
    }
    impl CoordinateSource for SyntheticSource {
        type Buffer = Buffer;
        fn seed(&self) -> i64 {
            0
        }
        fn position(&self) -> ChunkPos {
            ChunkPos { x: -1, z: -1 }
        }
        fn fresh(&self) -> bool {
            self.fills == 0
        }
        fn provenance(&self) -> SplineWorkProvenance {
            SplineWorkProvenance::SyntheticFixture
        }
        fn retained(&self) -> usize {
            self.dummy_caches
                .iter()
                .map(|v| core::mem::size_of_val(v.as_slice()))
                .sum()
        }
        fn child_peak(&self) -> usize {
            self.retained() + B
        }
        fn fill(&mut self, axis: SplineAxis, at: usize) -> Result<Buffer, NativeSplineVolumeError> {
            self.fills += 1;
            log(&self.trace, 2, axis.index() as u8, at)?;
            if self.fills == self.fail_at {
                return Err(NativeSplineVolumeError::Scope);
            }
            let mut values = allocate()?;
            for (i, out) in values.iter_mut().enumerate() {
                *out = if self.varying && axis == SplineAxis::Continents {
                    [-1.0, 0.0, 0.5, 1.0, 2.0][i % 5]
                } else {
                    0.5
                };
            }
            if self.invalid {
                values.pop();
            }
            log(&self.trace, 3, axis.index() as u8, at)?;
            Ok(Buffer { values, axis })
        }
        fn values(buffer: &Buffer) -> &[f32] {
            &buffer.values
        }
        fn valid(&self, buffer: &Buffer, axis: SplineAxis, _: CornerFrame) -> bool {
            buffer.axis == axis && buffer.values.len() == N
        }
    }
    fn fixture(
        limits: NativeSplineVolumeLimits,
        varying: bool,
        fail_at: usize,
        invalid: bool,
    ) -> Result<SplineEngine<SyntheticSource, ToyTables>, NativeSplineVolumeError> {
        let pos = ChunkPos { x: -1, z: -1 };
        let (frame, memory) = preflight(pos, limits)?;
        let toy_bytes = FixedTerrainSpline::bounded_storage_bytes(7, 14)
            .ok_or(NativeSplineVolumeError::ArithmeticOverflow)?;
        let inline = core::mem::size_of::<SplineEngine<SyntheticSource, ToyTables>>()
            + core::mem::size_of::<[Option<Buffer>; 4]>()
            + 3 * core::mem::size_of::<NormalRawSplineVolume>()
            + core::mem::size_of::<RefCell<Vec<Event>>>();
        if TRACE_CAP * core::mem::size_of::<Event>() + 58800 + toy_bytes + inline > 128 * 1024 {
            return Err(NativeSplineVolumeError::Scope);
        }
        let mut events = Vec::new();
        events
            .try_reserve_exact(TRACE_CAP)
            .map_err(|_| NativeSplineVolumeError::AllocationCapacity)?;
        let trace = Rc::new(RefCell::new(events));
        let mut caches: [Vec<f32>; 5] = core::array::from_fn(|_| Vec::new());
        for cache in &mut caches {
            *cache = allocate()?;
        }
        let source = SyntheticSource {
            trace: Rc::clone(&trace),
            dummy_caches: caches,
            fills: 0,
            varying,
            fail_at,
            invalid,
        };
        let tables = ToyTables {
            offset: if varying { None } else { Some(toy(false)?) },
            shape: toy(true)?,
            trace,
        };
        SplineEngine::new(source, tables, frame, limits, memory)
    }
    #[test]
    fn normal_spline_volume_lazy_branch_order_and_numeric_bits()
    -> Result<(), NativeSplineVolumeError> {
        let mut engine = fixture(NativeSplineVolumeLimits::maximum()?, true, 0, false)?;
        // S1: the four-axis toy is explicitly a SHAPE field, never offset.
        let value = engine.fill(NormalRawSplineField::RawFactorSpline)?;
        let bits = [0x80000000_u32, 0, 0x40100000, 0x40900000, 0x40900000];
        for (index, actual) in value.values().iter().enumerate() {
            assert_eq!(actual.to_bits(), bits[index % 5]);
        }
        let prefix = [
            (0, 1, 0),
            (2, 0, 0),
            (3, 0, 0),
            (1, 1, 0),
            (0, 1, 1),
            (2, 1, 1),
            (3, 1, 1),
            (2, 2, 1),
            (3, 2, 1),
            (2, 3, 1),
            (3, 3, 1),
            (1, 1, 1),
        ];
        let trace = engine.source.trace.borrow();
        for (event, (kind, axis, at)) in trace.iter().zip(prefix) {
            assert_eq!(*event, Event { kind, axis, at });
        }
        assert_eq!(trace.len(), 2458);
        assert_eq!(
            (
                engine.work.actual_points,
                engine.work.actual_visits,
                engine.work.actual_callbacks
            ),
            (1225, 8820, 4165)
        );
        assert_eq!(engine.work.coordinate_arrays_filled, 4);
        assert_eq!(engine.work.charged_float_peak, 49000);
        assert_eq!(
            engine.work.provenance,
            SplineWorkProvenance::SyntheticFixture
        );
        Ok(())
    }
    fn cap(limits: &mut NativeSplineVolumeLimits, index: usize, value: usize) {
        match index {
            0 => limits.maximum_outputs = value,
            1 => limits.maximum_output_values = value,
            2 => limits.maximum_reserved_visits = value,
            3 => limits.maximum_reserved_callbacks = value,
            4 => limits.maximum_reserved_coordinate_arrays = value,
            5 => limits.maximum_charged_float_payload_bytes = value,
            _ => limits.maximum_logical_resident_bytes = value,
        }
    }
    #[test]
    fn normal_spline_volume_bounds_storage_and_failure_custody()
    -> Result<(), NativeSplineVolumeError> {
        let maximum = NativeSplineVolumeLimits::maximum()?;
        let mut engine = fixture(maximum, false, 0, false)?;
        let mut outputs = Vec::new();
        for field in FIELDS {
            outputs.push(engine.fill(field)?);
        }
        assert_eq!(engine.work.completed_fields, 3);
        assert_eq!(engine.work.reserved_visits, 117600);
        assert_eq!(engine.work.reserved_callbacks, 13475);
        assert_eq!(engine.work.reserved_coordinate_arrays, 11);
        assert_eq!(engine.work.actual_callbacks, 13475);
        assert_eq!(engine.work.coordinate_arrays_filled, 11);
        assert_eq!(engine.work.charged_float_peak, 58800);
        assert_eq!(outputs.len(), 3);
        assert_eq!(
            engine.fill(FIELDS[0]).err(),
            Some(NativeSplineVolumeError::DuplicateField)
        );
        let saved = engine.work;
        let trace_count = engine.source.trace.borrow().len();
        assert_eq!(
            engine.fill(FIELDS[1]).err(),
            Some(NativeSplineVolumeError::FailedProvider)
        );
        assert_eq!(engine.work, saved);
        assert_eq!(engine.source.trace.borrow().len(), trace_count);
        drop(outputs);
        drop(engine);
        for (index, &limit) in LIMITS.iter().enumerate() {
            for value in [maximum.values()[index] - 1, 0] {
                let mut limits = maximum;
                cap(&mut limits, index, value);
                match fixture(limits, false, 0, false) {
                    Err(error) => assert_eq!(error, NativeSplineVolumeError::InvalidLimit(limit)),
                    Ok(mut engine) => {
                        let mut error = None;
                        for field in FIELDS {
                            if let Err(e) = engine.fill(field) {
                                error = Some(e);
                                break;
                            }
                        }
                        assert_eq!(error, Some(NativeSplineVolumeError::Budget(limit)));
                        assert!(engine.failed);
                        let saved = engine.work;
                        let count = engine.source.fills;
                        assert_eq!(
                            engine.fill(FIELDS[0]).err(),
                            Some(NativeSplineVolumeError::FailedProvider)
                        );
                        assert_eq!(engine.work, saved);
                        assert_eq!(engine.source.fills, count);
                    }
                }
            }
        }
        let mut engine = fixture(maximum, false, 5, false)?;
        let first = engine.fill(FIELDS[0])?;
        let hash = first.values().iter().fold(0_u64, |sum, x| {
            sum.wrapping_mul(31).wrapping_add(u64::from(x.to_bits()))
        });
        assert_eq!(
            engine.fill(FIELDS[1]).err(),
            Some(NativeSplineVolumeError::Scope)
        );
        assert_eq!(engine.work.completed_fields, 1);
        assert_eq!(engine.source.fills, 5);
        assert!(engine.failed);
        assert_eq!(
            hash,
            first.values().iter().fold(0_u64, |sum, x| sum
                .wrapping_mul(31)
                .wrapping_add(u64::from(x.to_bits())))
        );
        let saved = engine.work;
        assert_eq!(
            engine.fill(FIELDS[2]).err(),
            Some(NativeSplineVolumeError::FailedProvider)
        );
        assert_eq!(engine.work, saved);
        drop(first);
        drop(engine);
        let mut engine = fixture(maximum, false, 0, true)?;
        assert_eq!(
            engine.fill(FIELDS[0]).err(),
            Some(NativeSplineVolumeError::Scope)
        );
        assert!(engine.failed);
        assert_eq!(engine.work.completed_fields, 0);
        Ok(())
    }
}
