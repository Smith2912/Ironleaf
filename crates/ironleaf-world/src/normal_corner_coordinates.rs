//! Original closed native terrain-coordinate context. No spline/final terrain.
use crate::{
    density_program::DensityError,
    normal_corner_volume::{CornerFrame, NormalCornerError, NormalCornerLimits, NormalCornerWork},
    normal_noise::NormalNoiseError,
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{ResourceKey, StateError, WorkCredits, WorldRandomState},
};
use ironleaf_model::ChunkPos;

const N: usize = 1225;
const BYTES: usize = N * core::mem::size_of::<f32>();
const LAYERS: [usize; 4] = [6, 18, 8, 6];
const KEYS: [&str; 4] = [
    "minecraft:offset",
    "minecraft:continentalness",
    "minecraft:erosion",
    "minecraft:ridge",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalCornerCoordinate {
    Continents,
    Erosion,
    RawRidges,
    FoldedRidges,
}
impl NormalCornerCoordinate {
    fn target(self) -> usize {
        match self {
            Self::Continents => 1,
            Self::Erosion => 2,
            Self::RawRidges | Self::FoldedRidges => 3,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinateLimit {
    Requests,
    LayerPoints,
    ScalarCalls,
    VolumeLookups,
    VolumeFills,
    FoldValues,
    ReturnedValues,
    Payload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CornerCoordinateLimits {
    pub maximum_requests: usize,
    pub maximum_layer_points: usize,
    pub maximum_scalar_target_calls: usize,
    pub maximum_volume_lookups: usize,
    pub maximum_volume_fills: usize,
    pub maximum_fold_values: usize,
    pub maximum_returned_values: usize,
    pub maximum_live_f32_payload_bytes: usize,
}
impl CornerCoordinateLimits {
    pub const fn maximum() -> Self {
        Self {
            maximum_requests: 12,
            maximum_layer_points: 46700,
            maximum_scalar_target_calls: 3675,
            maximum_volume_lookups: 18,
            maximum_volume_fills: 5,
            maximum_fold_values: 14700,
            maximum_returned_values: 14700,
            maximum_live_f32_payload_bytes: 29400,
        }
    }
    fn values(self) -> [usize; 8] {
        [
            self.maximum_requests,
            self.maximum_layer_points,
            self.maximum_scalar_target_calls,
            self.maximum_volume_lookups,
            self.maximum_volume_fills,
            self.maximum_fold_values,
            self.maximum_returned_values,
            self.maximum_live_f32_payload_bytes,
        ]
    }
}
const LIMITS: [CoordinateLimit; 8] = [
    CoordinateLimit::Requests,
    CoordinateLimit::LayerPoints,
    CoordinateLimit::ScalarCalls,
    CoordinateLimit::VolumeLookups,
    CoordinateLimit::VolumeFills,
    CoordinateLimit::FoldValues,
    CoordinateLimit::ReturnedValues,
    CoordinateLimit::Payload,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerCoordinateError {
    Frame(NormalCornerError),
    InvalidLimits(CoordinateLimit),
    Budget(CoordinateLimit),
    Binding(DensityError),
    BindingAccounting,
    State(StateError),
    Native(NormalCornerError),
    Noise(NormalNoiseError),
    ScopeInvariant,
    AllocationCapacity,
    NonFinite { index: usize },
    FailedContext,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CornerBindingWork {
    pub existing_bind_calls: usize,
    /// Source-bound existing table counts, not new per-loop instrumentation.
    pub source_bound_program_binds: usize,
    pub source_bound_declarations: usize,
    pub source_bound_noise_lookups: usize,
    pub cache_entries_before: usize,
    pub cache_entries_after: usize,
    pub resource_hashes_consumed: usize,
    pub parent_draws_consumed: usize,
    pub child_draws_consumed: usize,
    pub named_hashes_consumed: usize,
}
impl CornerBindingWork {
    pub(crate) fn completed(
        before: WorkCredits,
        after: WorkCredits,
        first: usize,
        last: usize,
    ) -> Result<Self, CornerCoordinateError> {
        let difference = |a: usize, b: usize| {
            a.checked_sub(b)
                .ok_or(CornerCoordinateError::BindingAccounting)
        };
        let hashes = difference(before.resource_hashes, after.resource_hashes)?;
        if last != 23 || last.checked_sub(first) != Some(hashes) {
            return Err(CornerCoordinateError::BindingAccounting);
        }
        Ok(Self {
            existing_bind_calls: 1,
            source_bound_program_binds: 8,
            source_bound_declarations: 322,
            source_bound_noise_lookups: 88,
            cache_entries_before: first,
            cache_entries_after: last,
            resource_hashes_consumed: hashes,
            parent_draws_consumed: difference(
                before.construction.parent_draws,
                after.construction.parent_draws,
            )?,
            child_draws_consumed: difference(
                before.construction.child_draws,
                after.construction.child_draws,
            )?,
            named_hashes_consumed: difference(
                before.construction.named_hashes,
                after.construction.named_hashes,
            )?,
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinateWorkProvenance {
    CanonicalNativeAndDerivedScalar,
    SyntheticModel,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CornerCoordinateWork {
    pub provenance: CoordinateWorkProvenance,
    pub attempted_requests: usize,
    pub admitted_requests: usize,
    pub completed_requests: usize,
    pub metadata_owner_lookup_attempts: usize,
    pub metadata_owner_hits: usize,
    pub sampling_owner_lookup_attempts: usize,
    pub sampling_owner_hits: usize,
    pub volume_lookups: usize,
    pub volume_hits: usize,
    pub volume_fills: usize,
    pub native_layer_samples: usize,
    pub native_parameter_sets: usize,
    pub scalar_target_calls: usize,
    pub derived_scalar_layer_points: usize,
    pub shift_a_postmultiplies: usize,
    pub shift_b_broadcast_values: usize,
    pub folded_values: usize,
    pub returned_values: usize,
    pub peak_f32_payload_bytes: usize,
    /// Nonzero on an unexpected failed native leaf: reservation, not telemetry.
    pub failed_native_reserved_layer_upper: usize,
}
impl CornerCoordinateWork {
    fn new(provenance: CoordinateWorkProvenance) -> Self {
        Self {
            provenance,
            attempted_requests: 0,
            admitted_requests: 0,
            completed_requests: 0,
            metadata_owner_lookup_attempts: 0,
            metadata_owner_hits: 0,
            sampling_owner_lookup_attempts: 0,
            sampling_owner_hits: 0,
            volume_lookups: 0,
            volume_hits: 0,
            volume_fills: 0,
            native_layer_samples: 0,
            native_parameter_sets: 0,
            scalar_target_calls: 0,
            derived_scalar_layer_points: 0,
            shift_a_postmultiplies: 0,
            shift_b_broadcast_values: 0,
            folded_values: 0,
            returned_values: 0,
            peak_f32_payload_bytes: 0,
            failed_native_reserved_layer_upper: 0,
        }
    }
    pub fn layer_point_work(&self) -> usize {
        self.native_layer_samples + self.derived_scalar_layer_points
    }
}

pub(crate) fn validate_context(
    position: ChunkPos,
    limits: CornerCoordinateLimits,
) -> Result<CornerFrame, CornerCoordinateError> {
    let frame = CornerFrame::main(position).map_err(CornerCoordinateError::Frame)?;
    let min = [1, 14850, N, 3, 3, 0, N, BYTES * 4];
    for (i, (value, hard)) in limits
        .values()
        .into_iter()
        .zip(CornerCoordinateLimits::maximum().values())
        .enumerate()
    {
        if value < min[i] || value > hard {
            return Err(CornerCoordinateError::InvalidLimits(LIMITS[i]));
        }
    }
    Ok(frame)
}
fn zero() -> WorkCredits {
    WorkCredits {
        resource_hashes: 0,
        construction: ConstructionCredits {
            parent_draws: 0,
            child_draws: 0,
            named_hashes: 0,
        },
    }
}
fn allocate(n: usize) -> Result<Vec<f32>, CornerCoordinateError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(n)
        .map_err(|_| CornerCoordinateError::AllocationCapacity)?;
    result.resize(n, 0.0);
    Ok(result)
}
fn leaf_limits(raw_b: bool) -> NormalCornerLimits {
    let count = if raw_b { 25 } else { N };
    NormalCornerLimits {
        maximum_output_values: count,
        maximum_layer_samples: count * 6,
        maximum_parameter_sets: 6,
        maximum_coordinate_admissions: 6 * 6 + count * 6 * 3,
        maximum_weighted_additions: count * 6,
        maximum_output_payload_bytes: count * 4,
    }
}
fn native_work(
    work: &mut CornerCoordinateWork,
    got: NormalCornerWork,
    raw_b: bool,
) -> Result<(), CornerCoordinateError> {
    let count = if raw_b { 25 } else { N };
    if got.output_values != count
        || got.layer_samples != count * 6
        || got.parameter_sets != 6
        || got.coordinate_admissions != 6 * 6 + count * 6 * 3
        || got.weighted_additions != count * 6
    {
        return Err(CornerCoordinateError::ScopeInvariant);
    }
    work.native_layer_samples += got.layer_samples;
    work.native_parameter_sets += got.parameter_sets;
    work.failed_native_reserved_layer_upper = 0;
    Ok(())
}

// Private provider boundary exists to test connection arithmetic/traces without
// publishing arbitrary providers or confusing synthetic work with native work.
trait CoordinateSource {
    fn seed(&self) -> i64;
    fn provenance(&self) -> CoordinateWorkProvenance;
    fn admit(&mut self, work: &mut CornerCoordinateWork) -> Result<(), CornerCoordinateError>;
    fn shift_a<R>(
        &mut self,
        position: ChunkPos,
        work: &mut CornerCoordinateWork,
        consume: impl FnOnce(
            &[f32],
            NormalCornerWork,
            &mut CornerCoordinateWork,
        ) -> Result<R, CornerCoordinateError>,
    ) -> Result<R, CornerCoordinateError>;
    fn shift_b<R>(
        &mut self,
        position: ChunkPos,
        work: &mut CornerCoordinateWork,
        consume: impl FnOnce(
            &[f32],
            NormalCornerWork,
            &mut CornerCoordinateWork,
        ) -> Result<R, CornerCoordinateError>,
    ) -> Result<R, CornerCoordinateError>;
    fn target(
        &mut self,
        target: usize,
        frame: CornerFrame,
        x: &[f32],
        z: &[f32],
        output: &mut [f32],
        work: &mut CornerCoordinateWork,
    ) -> Result<(), CornerCoordinateError>;
}
struct OwnerSource<'a> {
    state: &'a mut WorldRandomState,
}
fn key(index: usize) -> Result<ResourceKey, CornerCoordinateError> {
    ResourceKey::new(KEYS[index]).map_err(|_| CornerCoordinateError::ScopeInvariant)
}
impl CoordinateSource for OwnerSource<'_> {
    fn seed(&self) -> i64 {
        self.state.seed()
    }
    fn provenance(&self) -> CoordinateWorkProvenance {
        CoordinateWorkProvenance::CanonicalNativeAndDerivedScalar
    }
    fn admit(&mut self, work: &mut CornerCoordinateWork) -> Result<(), CornerCoordinateError> {
        for (index, layers) in LAYERS.into_iter().enumerate() {
            work.metadata_owner_lookup_attempts += 1;
            let mut credits = zero();
            let owner = self
                .state
                .noise(key(index)?, &mut credits)
                .map_err(CornerCoordinateError::State)?;
            if credits != zero() || owner.sampler.layer_count() != layers {
                return Err(CornerCoordinateError::ScopeInvariant);
            }
            work.metadata_owner_hits += 1;
        }
        Ok(())
    }
    fn shift_a<R>(
        &mut self,
        position: ChunkPos,
        work: &mut CornerCoordinateWork,
        consume: impl FnOnce(
            &[f32],
            NormalCornerWork,
            &mut CornerCoordinateWork,
        ) -> Result<R, CornerCoordinateError>,
    ) -> Result<R, CornerCoordinateError> {
        work.sampling_owner_lookup_attempts += 1;
        let mut credits = zero();
        let owner = self
            .state
            .noise(key(0)?, &mut credits)
            .map_err(CornerCoordinateError::State)?;
        if credits != zero() {
            return Err(CornerCoordinateError::ScopeInvariant);
        }
        work.sampling_owner_hits += 1;
        let raw = owner
            .sampler
            .sample_normal_corners(position, 0.25, 0.0, leaf_limits(false))
            .map_err(CornerCoordinateError::Native)?;
        consume(raw.values(), raw.work(), work)
    }
    fn shift_b<R>(
        &mut self,
        position: ChunkPos,
        work: &mut CornerCoordinateWork,
        consume: impl FnOnce(
            &[f32],
            NormalCornerWork,
            &mut CornerCoordinateWork,
        ) -> Result<R, CornerCoordinateError>,
    ) -> Result<R, CornerCoordinateError> {
        work.sampling_owner_lookup_attempts += 1;
        let mut credits = zero();
        let owner = self
            .state
            .noise(key(0)?, &mut credits)
            .map_err(CornerCoordinateError::State)?;
        if credits != zero() {
            return Err(CornerCoordinateError::ScopeInvariant);
        }
        work.sampling_owner_hits += 1;
        let raw = owner
            .sampler
            .sample_shift_b_input(position, leaf_limits(true))
            .map_err(CornerCoordinateError::Native)?;
        consume(raw.values(), raw.work(), work)
    }
    fn target(
        &mut self,
        target: usize,
        frame: CornerFrame,
        x: &[f32],
        z: &[f32],
        output: &mut [f32],
        work: &mut CornerCoordinateWork,
    ) -> Result<(), CornerCoordinateError> {
        work.sampling_owner_lookup_attempts += 1;
        let mut credits = zero();
        let owner = self
            .state
            .noise(key(target)?, &mut credits)
            .map_err(CornerCoordinateError::State)?;
        if credits != zero() {
            return Err(CornerCoordinateError::ScopeInvariant);
        }
        work.sampling_owner_hits += 1;
        fill_target_points(frame, x, z, output, LAYERS[target], work, |point| {
            owner
                .sampler
                .sample(point)
                .map_err(CornerCoordinateError::Noise)
        })
    }
}
fn fill_target_points(
    frame: CornerFrame,
    shift_x: &[f32],
    shift_z: &[f32],
    output: &mut [f32],
    layers: usize,
    work: &mut CornerCoordinateWork,
    mut sample: impl FnMut([f64; 3]) -> Result<f32, CornerCoordinateError>,
) -> Result<(), CornerCoordinateError> {
    for z in 0..5 {
        for x in 0..5 {
            for y in 0..49 {
                let slot = frame.index(x, y, z);
                let p = frame.point(x, y, z);
                let point = [
                    f64::from(p[0]) * 0.25 + f64::from(shift_x[slot]),
                    f64::from(p[1]) * 0.0,
                    f64::from(p[2]) * 0.25 + f64::from(shift_z[slot]),
                ];
                work.scalar_target_calls += 1;
                let value = sample(point)?;
                work.derived_scalar_layer_points += layers;
                if !value.is_finite() {
                    return Err(CornerCoordinateError::NonFinite { index: slot });
                }
                output[slot] = value;
            }
        }
    }
    Ok(())
}

#[derive(Debug)]
pub struct CornerCoordinateVolume {
    position: ChunkPos,
    seed: i64,
    field: NormalCornerCoordinate,
    frame: CornerFrame,
    values: Vec<f32>,
}
impl CornerCoordinateVolume {
    pub fn position(&self) -> ChunkPos {
        self.position
    }
    pub fn seed(&self) -> i64 {
        self.seed
    }
    pub fn field(&self) -> NormalCornerCoordinate {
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
        let last = self.frame.last();
        [last[0] + 3, last[1] + 7, last[2] + 3]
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

struct CoordinateEngine<S> {
    source: S,
    position: ChunkPos,
    frame: CornerFrame,
    cache: [Option<Vec<f32>>; 5],
    limits: CornerCoordinateLimits,
    work: CornerCoordinateWork,
    failed: bool,
}
impl<S: CoordinateSource> CoordinateEngine<S> {
    fn new(
        mut source: S,
        position: ChunkPos,
        frame: CornerFrame,
        limits: CornerCoordinateLimits,
    ) -> Result<Self, CornerCoordinateError> {
        let mut work = CornerCoordinateWork::new(source.provenance());
        source.admit(&mut work)?;
        Ok(Self {
            source,
            position,
            frame,
            cache: core::array::from_fn(|_| None),
            limits,
            work,
            failed: false,
        })
    }
    fn retained_bytes(&self) -> usize {
        self.cache
            .iter()
            .flatten()
            .map(|v| core::mem::size_of_val(v.as_slice()))
            .sum()
    }
    fn preflight(&self, field: NormalCornerCoordinate) -> Result<(), CornerCoordinateError> {
        let target = field.target();
        let slot = target + 1;
        let miss = self.cache[slot].is_none();
        let a = usize::from(miss && self.cache[0].is_none());
        let b = usize::from(miss && self.cache[1].is_none());
        let misses = a + b + usize::from(miss);
        let layer_inc = a * N * 6 + b * 25 * 6 + usize::from(miss) * N * LAYERS[target];
        let total = [
            self.work.admitted_requests + 1,
            self.work.layer_point_work() + layer_inc,
            self.work.scalar_target_calls + usize::from(miss) * N,
            self.work.volume_lookups + if miss { 3 } else { 1 },
            self.work.volume_fills + misses,
            self.work.folded_values
                + usize::from(field == NormalCornerCoordinate::FoldedRidges) * N,
            self.work.returned_values + N,
            self.retained_bytes() + misses * BYTES + BYTES,
        ];
        for (i, (value, cap)) in total.into_iter().zip(self.limits.values()).enumerate() {
            if value > cap {
                return Err(CornerCoordinateError::Budget(LIMITS[i]));
            }
        }
        Ok(())
    }
    fn ensure_shift(&mut self, raw_b: bool) -> Result<(), CornerCoordinateError> {
        let slot = usize::from(raw_b);
        self.work.volume_lookups += 1;
        if self.cache[slot].is_some() {
            self.work.volume_hits += 1;
            return Ok(());
        }
        let retained = self.retained_bytes();
        let limit = self.limits.maximum_live_f32_payload_bytes;
        let consume = |raw: &[f32], got, work: &mut CornerCoordinateWork| {
            native_work(work, got, raw_b)?;
            if raw.len() != if raw_b { 25 } else { N } {
                return Err(CornerCoordinateError::ScopeInvariant);
            }
            work.peak_f32_payload_bytes = work
                .peak_f32_payload_bytes
                .max(retained + core::mem::size_of_val(raw));
            let mut output = allocate(N)?;
            let live = retained + core::mem::size_of_val(raw) + BYTES;
            if live > limit {
                return Err(CornerCoordinateError::ScopeInvariant);
            }
            work.peak_f32_payload_bytes = work.peak_f32_payload_bytes.max(live);
            for z in 0..5 {
                for x in 0..5 {
                    for y in 0..49 {
                        let index = y + (x + z * 5) * 49;
                        let value = if raw_b {
                            work.shift_b_broadcast_values += 1;
                            raw[x + z * 5]
                        } else {
                            work.shift_a_postmultiplies += 1;
                            raw[index] * 4.0_f32
                        };
                        if !value.is_finite() {
                            return Err(CornerCoordinateError::NonFinite { index });
                        }
                        output[index] = value;
                    }
                }
            }
            Ok(output)
        };
        self.work.failed_native_reserved_layer_upper = if raw_b { 150 } else { 7350 };
        let result = if raw_b {
            self.source
                .shift_b(self.position, &mut self.work, consume)?
        } else {
            self.source
                .shift_a(self.position, &mut self.work, consume)?
        };
        self.cache[slot] = Some(result);
        self.work.volume_fills += 1;
        Ok(())
    }
    fn ensure_target(&mut self, target: usize) -> Result<(), CornerCoordinateError> {
        let slot = target + 1;
        self.work.volume_lookups += 1;
        if self.cache[slot].is_some() {
            self.work.volume_hits += 1;
            return Ok(());
        }
        self.ensure_shift(false)?;
        self.ensure_shift(true)?;
        let mut result = allocate(N)?;
        self.work.peak_f32_payload_bytes = self
            .work
            .peak_f32_payload_bytes
            .max(self.retained_bytes() + BYTES);
        let x = self.cache[0]
            .as_ref()
            .ok_or(CornerCoordinateError::ScopeInvariant)?;
        let z = self.cache[1]
            .as_ref()
            .ok_or(CornerCoordinateError::ScopeInvariant)?;
        self.source
            .target(target, self.frame, x, z, &mut result, &mut self.work)?;
        self.cache[slot] = Some(result);
        self.work.volume_fills += 1;
        Ok(())
    }
    fn fill_inner(
        &mut self,
        field: NormalCornerCoordinate,
    ) -> Result<CornerCoordinateVolume, CornerCoordinateError> {
        self.preflight(field)?;
        self.work.admitted_requests += 1;
        self.ensure_target(field.target())?;
        let mut values = allocate(N)?;
        self.work.peak_f32_payload_bytes = self
            .work
            .peak_f32_payload_bytes
            .max(self.retained_bytes() + BYTES);
        let raw = self.cache[field.target() + 1]
            .as_ref()
            .ok_or(CornerCoordinateError::ScopeInvariant)?;
        if field == NormalCornerCoordinate::FoldedRidges {
            for (index, (out, ridge)) in values.iter_mut().zip(raw).enumerate() {
                let magnitude = ridge.abs();
                let shifted = magnitude + (-0.6666667_f32);
                let folded = shifted.abs();
                let centered = folded + (-0.33333334_f32);
                *out = centered * (-3.0_f32);
                self.work.folded_values += 1;
                if !out.is_finite() {
                    return Err(CornerCoordinateError::NonFinite { index });
                }
            }
        } else {
            values.copy_from_slice(raw);
        }
        self.work.returned_values += N;
        self.work.completed_requests += 1;
        Ok(CornerCoordinateVolume {
            position: self.position,
            seed: self.source.seed(),
            field,
            frame: self.frame,
            values,
        })
    }
    fn fill(
        &mut self,
        field: NormalCornerCoordinate,
    ) -> Result<CornerCoordinateVolume, CornerCoordinateError> {
        if self.failed {
            return Err(CornerCoordinateError::FailedContext);
        }
        self.work.attempted_requests += 1;
        let result = self.fill_inner(field);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}

/// Exclusive fixed-frame native coordinate phase; no scalar-density point API.
pub struct BoundCornerCoordinates<'a> {
    engine: CoordinateEngine<OwnerSource<'a>>,
    binding: CornerBindingWork,
}
impl<'a> BoundCornerCoordinates<'a> {
    pub(crate) fn from_bound_state(
        state: &'a mut WorldRandomState,
        position: ChunkPos,
        frame: CornerFrame,
        limits: CornerCoordinateLimits,
        binding: CornerBindingWork,
    ) -> Result<Self, CornerCoordinateError> {
        Ok(Self {
            engine: CoordinateEngine::new(OwnerSource { state }, position, frame, limits)?,
            binding,
        })
    }
    pub fn fill_coordinate(
        &mut self,
        field: NormalCornerCoordinate,
    ) -> Result<CornerCoordinateVolume, CornerCoordinateError> {
        self.engine.fill(field)
    }
    pub fn work(&self) -> CornerCoordinateWork {
        self.engine.work
    }
    pub fn binding_work(&self) -> CornerBindingWork {
        self.binding
    }
    pub fn failed(&self) -> bool {
        self.engine.failed
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CoordinateVolumeScope {
    pub seed: i64,
    pub position: ChunkPos,
    pub limits: CornerCoordinateLimits,
    pub retained_f32_bytes: usize,
}
impl BoundCornerCoordinates<'_> {
    /// Read-only phase metadata; no owner lookup, allocation or sample.
    pub(crate) fn volume_scope(&self) -> CoordinateVolumeScope {
        CoordinateVolumeScope {
            seed: self.engine.source.seed(),
            position: self.engine.position,
            limits: self.engine.limits,
            retained_f32_bytes: self.engine.retained_bytes(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEQUENCE: [NormalCornerCoordinate; 5] = [
        NormalCornerCoordinate::FoldedRidges,
        NormalCornerCoordinate::RawRidges,
        NormalCornerCoordinate::Erosion,
        NormalCornerCoordinate::Continents,
        NormalCornerCoordinate::FoldedRidges,
    ];
    #[derive(Default)]
    struct Synthetic {
        events: Vec<u8>,
        points: Vec<[u64; 3]>,
        fail_ninth: bool,
        missing: bool,
    }
    fn raw_work(raw_b: bool) -> NormalCornerWork {
        let count = if raw_b { 25 } else { N };
        NormalCornerWork {
            output_values: count,
            layer_samples: count * 6,
            parameter_sets: 6,
            coordinate_admissions: 36 + count * 18,
            weighted_additions: count * 6,
        }
    }
    impl CoordinateSource for Synthetic {
        fn seed(&self) -> i64 {
            0
        }
        fn provenance(&self) -> CoordinateWorkProvenance {
            CoordinateWorkProvenance::SyntheticModel
        }
        fn admit(&mut self, work: &mut CornerCoordinateWork) -> Result<(), CornerCoordinateError> {
            for index in 0..4 {
                self.events.push(index);
                work.metadata_owner_lookup_attempts += 1;
                if self.missing && index == 3 {
                    return Err(CornerCoordinateError::ScopeInvariant);
                }
                work.metadata_owner_hits += 1;
            }
            Ok(())
        }
        fn shift_a<R>(
            &mut self,
            _: ChunkPos,
            work: &mut CornerCoordinateWork,
            consume: impl FnOnce(
                &[f32],
                NormalCornerWork,
                &mut CornerCoordinateWork,
            ) -> Result<R, CornerCoordinateError>,
        ) -> Result<R, CornerCoordinateError> {
            self.events.push(10);
            work.sampling_owner_lookup_attempts += 1;
            work.sampling_owner_hits += 1;
            let raw: Vec<_> = (0..N)
                .map(|i| {
                    if i == 0 {
                        f32::from_bits(1)
                    } else {
                        (i / 49) as f32 * 0.125
                    }
                })
                .collect();
            let expected_work = raw_work(false);
            assert_eq!(expected_work.coordinate_admissions, 22086);
            consume(&raw, expected_work, work)
        }
        fn shift_b<R>(
            &mut self,
            _: ChunkPos,
            work: &mut CornerCoordinateWork,
            consume: impl FnOnce(
                &[f32],
                NormalCornerWork,
                &mut CornerCoordinateWork,
            ) -> Result<R, CornerCoordinateError>,
        ) -> Result<R, CornerCoordinateError> {
            self.events.push(11);
            work.sampling_owner_lookup_attempts += 1;
            work.sampling_owner_hits += 1;
            let raw: Vec<_> = (0..25)
                .map(|i| {
                    if i == 0 {
                        f32::from_bits(4)
                    } else {
                        1.0 + i as f32 * 0.25
                    }
                })
                .collect();
            let expected_work = raw_work(true);
            assert_eq!(expected_work.coordinate_admissions, 486);
            consume(&raw, expected_work, work)
        }
        fn target(
            &mut self,
            target: usize,
            frame: CornerFrame,
            x: &[f32],
            z: &[f32],
            output: &mut [f32],
            work: &mut CornerCoordinateWork,
        ) -> Result<(), CornerCoordinateError> {
            self.events.push(20 + target as u8);
            work.sampling_owner_lookup_attempts += 1;
            work.sampling_owner_hits += 1;
            let mut calls = 0;
            fill_target_points(frame, x, z, output, LAYERS[target], work, |point| {
                self.points.push(point.map(f64::to_bits));
                calls += 1;
                if self.fail_ninth && target == 3 && calls == 9 {
                    return Err(CornerCoordinateError::ScopeInvariant);
                }
                if target == 3 {
                    Ok([
                        0.0,
                        -0.0,
                        0.6666667,
                        -0.6666667,
                        1.0,
                        -1.0,
                        0.33333334,
                        -0.33333334,
                    ][(calls - 1) % 8])
                } else {
                    Ok((point[0] + point[2]) as f32)
                }
            })
        }
    }
    fn synthetic(
        source: Synthetic,
        limits: CornerCoordinateLimits,
    ) -> Result<CoordinateEngine<Synthetic>, CornerCoordinateError> {
        let pos = ChunkPos { x: -1, z: -1 };
        let frame = validate_context(pos, limits)?;
        CoordinateEngine::new(source, pos, frame, limits)
    }
    #[test]
    fn normal_corner_coordinates_native_axes_and_target_order() -> Result<(), CornerCoordinateError>
    {
        let mut context = synthetic(Synthetic::default(), CornerCoordinateLimits::maximum())?;
        let value = context.fill(NormalCornerCoordinate::Continents)?;
        assert_eq!(context.source.events, [0, 1, 2, 3, 10, 11, 21]);
        assert_eq!(context.source.points.len(), N);
        assert_eq!(
            context.source.points[0],
            [-4.0_f64, -0.0, -4.0].map(f64::to_bits)
        );
        // index547 -> local(1,8,2), world(-12,0,-8), shifts5.5/3.75.
        assert_eq!(
            context.source.points[547],
            [2.5_f64, 0.0, 1.75].map(f64::to_bits)
        );
        assert_eq!(value.values()[0].to_bits(), (-8.0_f32).to_bits());
        assert_eq!(value.values()[547].to_bits(), 4.25_f32.to_bits());
        assert_eq!(
            context.cache[0]
                .as_ref()
                .ok_or(CornerCoordinateError::ScopeInvariant)?[0]
                .to_bits(),
            4
        );
        assert_eq!(
            context.cache[1]
                .as_ref()
                .ok_or(CornerCoordinateError::ScopeInvariant)?[0]
                .to_bits(),
            4
        );
        let work = context.work;
        assert_eq!(work.provenance, CoordinateWorkProvenance::SyntheticModel);
        assert_eq!(
            (work.volume_lookups, work.volume_fills, work.volume_hits),
            (3, 3, 0)
        );
        assert_eq!(work.layer_point_work(), 29550);
        assert_eq!(
            (
                work.shift_a_postmultiplies,
                work.shift_b_broadcast_values,
                work.returned_values
            ),
            (N, N, N)
        );
        assert_eq!(work.peak_f32_payload_bytes, 19600);
        Ok(())
    }
    fn sequence_limits() -> CornerCoordinateLimits {
        CornerCoordinateLimits {
            maximum_requests: 5,
            maximum_layer_points: 46700,
            maximum_scalar_target_calls: 3675,
            maximum_volume_lookups: 11,
            maximum_volume_fills: 5,
            maximum_fold_values: 2450,
            maximum_returned_values: 6125,
            maximum_live_f32_payload_bytes: 29400,
        }
    }
    fn set_cap(limits: &mut CornerCoordinateLimits, index: usize, value: usize) {
        match index {
            0 => limits.maximum_requests = value,
            1 => limits.maximum_layer_points = value,
            2 => limits.maximum_scalar_target_calls = value,
            3 => limits.maximum_volume_lookups = value,
            4 => limits.maximum_volume_fills = value,
            5 => limits.maximum_fold_values = value,
            6 => limits.maximum_returned_values = value,
            _ => limits.maximum_live_f32_payload_bytes = value,
        }
    }
    #[test]
    fn normal_corner_coordinates_cache_limits_poison_trace() -> Result<(), CornerCoordinateError> {
        let mut context = synthetic(Synthetic::default(), sequence_limits())?;
        for field in SEQUENCE {
            let output = context.fill(field)?;
            if field == NormalCornerCoordinate::FoldedRidges {
                let expected = [
                    0xbf800000, 0xbf800000, 0x3f800000, 0x3f800000, 0x33c00000, 0x33c00000,
                    0x80000000, 0x80000000,
                ];
                assert_eq!(
                    output.values()[..8]
                        .iter()
                        .map(|v| v.to_bits())
                        .collect::<Vec<_>>(),
                    expected
                );
            }
        }
        assert_eq!(context.source.events, [0, 1, 2, 3, 10, 11, 23, 22, 21]);
        let w = context.work;
        assert_eq!(
            (
                w.attempted_requests,
                w.admitted_requests,
                w.completed_requests
            ),
            (5, 5, 5)
        );
        assert_eq!(
            (w.volume_lookups, w.volume_hits, w.volume_fills),
            (11, 6, 5)
        );
        assert_eq!(
            (
                w.layer_point_work(),
                w.scalar_target_calls,
                w.native_parameter_sets
            ),
            (46700, 3675, 12)
        );
        assert_eq!(
            (
                w.folded_values,
                w.returned_values,
                w.metadata_owner_hits,
                w.sampling_owner_hits
            ),
            (2450, 6125, 4, 5)
        );
        assert_eq!(w.peak_f32_payload_bytes, 29400);
        drop(context);
        for (index, &limit) in LIMITS.iter().enumerate() {
            for cap in [sequence_limits().values()[index] - 1, 0] {
                let mut limits = sequence_limits();
                set_cap(&mut limits, index, cap);
                match synthetic(Synthetic::default(), limits) {
                    Err(error) => {
                        assert_eq!(error, CornerCoordinateError::InvalidLimits(limit))
                    }
                    Ok(mut context) => {
                        let mut error = None;
                        if index == 5 && cap == 0 {
                            context.fill(NormalCornerCoordinate::RawRidges)?;
                            error = context.fill(NormalCornerCoordinate::FoldedRidges).err();
                        } else {
                            for field in SEQUENCE {
                                if let Err(e) = context.fill(field) {
                                    error = Some(e);
                                    break;
                                }
                            }
                        }
                        assert_eq!(error, Some(CornerCoordinateError::Budget(limit)));
                        assert!(context.failed);
                        let work = context.work;
                        let count = context.source.points.len();
                        assert_eq!(
                            context.fill(NormalCornerCoordinate::RawRidges).err(),
                            Some(CornerCoordinateError::FailedContext)
                        );
                        assert_eq!(context.work, work);
                        assert_eq!(context.source.points.len(), count);
                    }
                }
            }
        }
        let mut context = synthetic(Synthetic::default(), CornerCoordinateLimits::maximum())?;
        for _ in 0..12 {
            context.fill(NormalCornerCoordinate::RawRidges)?;
        }
        assert_eq!(
            context.fill(NormalCornerCoordinate::RawRidges).err(),
            Some(CornerCoordinateError::Budget(CoordinateLimit::Requests))
        );
        assert_eq!(context.work.attempted_requests, 13);
        assert_eq!(context.work.admitted_requests, 12);
        drop(context);
        let mut context = synthetic(
            Synthetic {
                fail_ninth: true,
                ..Synthetic::default()
            },
            CornerCoordinateLimits::maximum(),
        )?;
        assert_eq!(
            context.fill(NormalCornerCoordinate::FoldedRidges).err(),
            Some(CornerCoordinateError::ScopeInvariant)
        );
        assert_eq!(context.work.scalar_target_calls, 9);
        assert_eq!(context.work.volume_fills, 2);
        assert!(context.cache[4].is_none());
        assert!(context.failed);
        let saved = context.work;
        assert_eq!(
            context.fill(NormalCornerCoordinate::RawRidges).err(),
            Some(CornerCoordinateError::FailedContext)
        );
        assert_eq!(context.work, saved);
        drop(context);
        assert!(matches!(
            synthetic(
                Synthetic {
                    missing: true,
                    ..Synthetic::default()
                },
                CornerCoordinateLimits::maximum()
            ),
            Err(CornerCoordinateError::ScopeInvariant)
        ));
        for (chunk, ok) in [
            (134217726, true),
            (-134217728, true),
            (134217727, false),
            (-134217729, false),
        ] {
            for pos in [ChunkPos { x: chunk, z: 0 }, ChunkPos { x: 0, z: chunk }] {
                assert_eq!(
                    validate_context(pos, CornerCoordinateLimits::maximum()).is_ok(),
                    ok
                );
            }
        }
        Ok(())
    }
}
