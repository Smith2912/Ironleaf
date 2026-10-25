//! Original closed compiler-selected planar terrain inputs and Y0 expansion.
//! Explicit unblended cached context only; no final-density or chunk producer.
use crate::{
    density_program::{DensityError, NativeSplineTables},
    normal_corner_coordinates::{CornerBindingWork, CornerCoordinateError},
    normal_corner_volume::{
        CornerFrame, NormalCornerError, NormalCornerLayout, NormalCornerLimits, NormalCornerWork,
        NormalNoiseLattice,
    },
    normal_noise::NormalNoiseError,
    normal_spline_volume::{
        NativeSplineMemoryPlan, NativeSplineVolumeError, NormalRawSplineField, SplineEvaluator,
    },
    terrain_offset::{TerrainSampleError, unblended_offset},
    terrain_spline_core::SplineAxis,
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{ResourceKey, StateError, WorkCredits, WorldRandomState},
};
use ironleaf_model::ChunkPos;
const P: usize = 25;
const N: usize = 1225;
const PB: usize = P * core::mem::size_of::<f32>();
const NB: usize = N * core::mem::size_of::<f32>();
const KEYS: [&str; 5] = [
    "minecraft:offset",
    "minecraft:continentalness",
    "minecraft:erosion",
    "minecraft:ridge",
    "minecraft:jagged",
];
const LAYERS: [usize; 5] = [6, 18, 8, 6, 32];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanarTerrainContext {
    UnblendedCacheEnabled,
    BlendingRequested,
    UncachedRequested,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanarTerrainField {
    Offset,
    Factor,
    UnscaledJaggedness,
    Jaggedness,
}
impl PlanarTerrainField {
    fn cache(self) -> usize {
        match self {
            Self::Offset => 5,
            Self::Factor => 6,
            Self::UnscaledJaggedness => 7,
            Self::Jaggedness => 8,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanarLimit {
    Requests,
    ReturnedValues,
    CacheLookups,
    CacheFills,
    CacheBytes,
    FloatBytes,
    LayerPoints,
    SplineVisits,
    SplineCallbacks,
    JaggedSamples,
    SemanticValues,
    ResidentBytes,
}
const LIMITS: [PlanarLimit; 12] = [
    PlanarLimit::Requests,
    PlanarLimit::ReturnedValues,
    PlanarLimit::CacheLookups,
    PlanarLimit::CacheFills,
    PlanarLimit::CacheBytes,
    PlanarLimit::FloatBytes,
    PlanarLimit::LayerPoints,
    PlanarLimit::SplineVisits,
    PlanarLimit::SplineCallbacks,
    PlanarLimit::JaggedSamples,
    PlanarLimit::SemanticValues,
    PlanarLimit::ResidentBytes,
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanarTerrainError {
    Context,
    Frame(NormalCornerError),
    InvalidLimit(PlanarLimit),
    Budget(PlanarLimit),
    Binding(DensityError),
    BindingAccounting(CornerCoordinateError),
    State(StateError),
    Native(NormalCornerError),
    Noise(NormalNoiseError),
    Spline(NativeSplineVolumeError),
    Scope,
    NonFinite,
    AllocationCapacity,
    ArithmeticOverflow,
    FailedCarrier,
}
impl PlanarTerrainError {
    pub fn limit(self) -> Option<PlanarLimit> {
        match self {
            Self::InvalidLimit(l) | Self::Budget(l) => Some(l),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanarTerrainMemory {
    pub existing_owner: usize,
    pub private_metadata_upper: usize,
    pub cold_staging: usize,
    pub float_payload_upper: usize,
    pub coefficient_scratch: usize,
    pub logical_resident_upper: usize,
}
impl PlanarTerrainMemory {
    pub fn normal_overworld() -> Result<Self, PlanarTerrainError> {
        use core::mem::size_of;
        let old = NativeSplineMemoryPlan::normal_overworld().map_err(PlanarTerrainError::Spline)?;
        let terms = [
            size_of::<BoundNormalPlanarTerrainInputs<'_>>(),
            size_of::<[Vec<f32>; 9]>(),
            size_of::<[Vec<f32>; 11]>(),
            size_of::<NormalNoiseLattice>(),
            size_of::<[NormalSlicedTerrainVolume; 5]>(),
        ];
        let h = terms
            .into_iter()
            .try_fold(0_usize, |a, b| a.checked_add(b))
            .ok_or(PlanarTerrainError::ArithmeticOverflow)?;
        let active = 26500_usize
            .checked_add(1280)
            .ok_or(PlanarTerrainError::ArithmeticOverflow)?;
        let resident = old
            .existing_owner_upper
            .checked_add(h)
            .and_then(|n| n.checked_add(old.binding_staging_upper.max(active)))
            .ok_or(PlanarTerrainError::ArithmeticOverflow)?;
        Ok(Self {
            existing_owner: old.existing_owner_upper,
            private_metadata_upper: h,
            cold_staging: old.binding_staging_upper,
            float_payload_upper: 26500,
            coefficient_scratch: 1280,
            logical_resident_upper: resident,
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanarTerrainLimits {
    pub maximum_external_requests: usize,
    pub maximum_returned_values: usize,
    pub maximum_volume_cache_lookups: usize,
    pub maximum_volume_cache_fills: usize,
    pub maximum_retained_cache_f32_bytes: usize,
    pub maximum_charged_live_f32_bytes: usize,
    pub maximum_real_layer_point_reservation: usize,
    pub maximum_spline_visits_reserved: usize,
    pub maximum_spline_callbacks_reserved: usize,
    pub maximum_jagged_layer_samples: usize,
    pub maximum_non_kernel_semantic_value_visits: usize,
    pub maximum_logical_resident_bytes: usize,
}
impl PlanarTerrainLimits {
    pub fn maximum() -> Result<Self, PlanarTerrainError> {
        Ok(Self::hard(PlanarTerrainMemory::normal_overworld()?))
    }
    fn hard(memory: PlanarTerrainMemory) -> Self {
        Self {
            maximum_external_requests: 5,
            maximum_returned_values: 6125,
            maximum_volume_cache_lookups: 23,
            maximum_volume_cache_fills: 9,
            maximum_retained_cache_f32_bytes: 900,
            maximum_charged_live_f32_bytes: 26500,
            maximum_real_layer_point_reservation: 1900,
            maximum_spline_visits_reserved: 2400,
            maximum_spline_callbacks_reserved: 275,
            maximum_jagged_layer_samples: 800,
            maximum_non_kernel_semantic_value_visits: 7725,
            maximum_logical_resident_bytes: memory.logical_resident_upper,
        }
    }
    fn values(self) -> [usize; 12] {
        [
            self.maximum_external_requests,
            self.maximum_returned_values,
            self.maximum_volume_cache_lookups,
            self.maximum_volume_cache_fills,
            self.maximum_retained_cache_f32_bytes,
            self.maximum_charged_live_f32_bytes,
            self.maximum_real_layer_point_reservation,
            self.maximum_spline_visits_reserved,
            self.maximum_spline_callbacks_reserved,
            self.maximum_jagged_layer_samples,
            self.maximum_non_kernel_semantic_value_visits,
            self.maximum_logical_resident_bytes,
        ]
    }
}
pub(crate) fn preflight(
    position: ChunkPos,
    context: PlanarTerrainContext,
    limits: PlanarTerrainLimits,
) -> Result<(CornerFrame, CornerFrame, PlanarTerrainMemory), PlanarTerrainError> {
    if context != PlanarTerrainContext::UnblendedCacheEnabled {
        return Err(PlanarTerrainError::Context);
    }
    let main = CornerFrame::main(position).map_err(PlanarTerrainError::Frame)?;
    let plane = CornerFrame::planar_y0(position).map_err(PlanarTerrainError::Frame)?;
    let memory = PlanarTerrainMemory::normal_overworld()?;
    let minimum = [
        1,
        N,
        1,
        1,
        PB,
        26500,
        1900,
        P * 32,
        P * 3,
        800,
        1600 + N,
        memory.logical_resident_upper,
    ];
    for (i, (value, hard)) in limits
        .values()
        .into_iter()
        .zip(PlanarTerrainLimits::hard(memory).values())
        .enumerate()
    {
        if value < minimum[i] || value > hard {
            return Err(PlanarTerrainError::InvalidLimit(LIMITS[i]));
        }
    }
    Ok((main, plane, memory))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanarWorkProvenance {
    CanonicalPlanarNativeAndScalarTarget,
    SyntheticInjection,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanarTerrainWork {
    pub provenance: PlanarWorkProvenance,
    pub attempted_requests: usize,
    pub admitted_requests: usize,
    pub completed_requests: usize,
    pub returned_values: usize,
    pub cache_lookups: usize,
    pub cache_hits: usize,
    pub cache_fill_attempts: usize,
    pub cache_fills: usize,
    pub copied_cache_values: usize,
    pub coordinate_array_requests: usize,
    pub raw_spline_fills: usize,
    pub reserved_spline_visits: usize,
    pub reserved_spline_callbacks: usize,
    pub spline_points: usize,
    pub spline_visits: usize,
    pub spline_callbacks: usize,
    pub failed_point_visit_upper: usize,
    pub folded_values: usize,
    pub metadata_owner_attempts: usize,
    pub metadata_owner_hits: usize,
    pub sampling_owner_attempts: usize,
    pub sampling_owner_hits: usize,
    pub shift_leaf_work: [NormalCornerWork; 2],
    pub jagged_leaf_work: NormalCornerWork,
    pub canonical_native_layer_samples: usize,
    pub canonical_derived_target_layer_points: usize,
    pub synthetic_modeled_layer_points: usize,
    pub scalar_target_calls: usize,
    pub failed_native_layer_upper: usize,
    pub failed_target_layer_upper: usize,
    pub reserved_layer_points: usize,
    pub reserved_semantic_values: usize,
    pub semantic_values: usize,
    pub broadcast_values: usize,
    pub vector_allocation_attempts: usize,
    pub charged_float_peak: usize,
    pub scratch_plane_peak: usize,
}
impl PlanarTerrainWork {
    fn new(provenance: PlanarWorkProvenance) -> Self {
        Self {
            provenance,
            attempted_requests: 0,
            admitted_requests: 0,
            completed_requests: 0,
            returned_values: 0,
            cache_lookups: 0,
            cache_hits: 0,
            cache_fill_attempts: 0,
            cache_fills: 0,
            copied_cache_values: 0,
            coordinate_array_requests: 0,
            raw_spline_fills: 0,
            reserved_spline_visits: 0,
            reserved_spline_callbacks: 0,
            spline_points: 0,
            spline_visits: 0,
            spline_callbacks: 0,
            failed_point_visit_upper: 0,
            folded_values: 0,
            metadata_owner_attempts: 0,
            metadata_owner_hits: 0,
            sampling_owner_attempts: 0,
            sampling_owner_hits: 0,
            shift_leaf_work: [NormalCornerWork::default(); 2],
            jagged_leaf_work: NormalCornerWork::default(),
            canonical_native_layer_samples: 0,
            canonical_derived_target_layer_points: 0,
            synthetic_modeled_layer_points: 0,
            scalar_target_calls: 0,
            failed_native_layer_upper: 0,
            failed_target_layer_upper: 0,
            reserved_layer_points: 0,
            reserved_semantic_values: 0,
            semantic_values: 0,
            broadcast_values: 0,
            vector_allocation_attempts: 0,
            charged_float_peak: 0,
            scratch_plane_peak: 0,
        }
    }
    pub fn canonical_layer_points(&self) -> usize {
        self.canonical_native_layer_samples + self.canonical_derived_target_layer_points
    }
}
fn semantic(
    work: &mut PlanarTerrainWork,
    limits: PlanarTerrainLimits,
    count: usize,
) -> Result<(), PlanarTerrainError> {
    if work.semantic_values + count > limits.maximum_non_kernel_semantic_value_visits {
        return Err(PlanarTerrainError::Budget(PlanarLimit::SemanticValues));
    }
    work.semantic_values += count;
    Ok(())
}
/// Charged reservations, not allocator/RSS telemetry. A terminal failure can
/// retain a conservative charge for automatically dropped active temporaries.
#[derive(Default)]
struct Payload {
    cache_planes: usize,
    scratch_planes: usize,
    main_outputs: usize,
    events: usize,
    peak: usize,
    scratch_peak: usize,
}
impl Payload {
    fn begin(&mut self, role: u8, limits: PlanarTerrainLimits) -> Result<(), PlanarTerrainError> {
        let (c, s, m) = (
            self.cache_planes + usize::from(role == 0),
            self.scratch_planes + usize::from(role == 1),
            self.main_outputs + usize::from(role == 2),
        );
        if c * PB > limits.maximum_retained_cache_f32_bytes {
            return Err(PlanarTerrainError::Budget(PlanarLimit::CacheBytes));
        }
        let bytes = (c + s) * PB + m * NB;
        if bytes > limits.maximum_charged_live_f32_bytes {
            return Err(PlanarTerrainError::Budget(PlanarLimit::FloatBytes));
        }
        if c > 9 || s > 11 || m > 5 || self.events >= 43 {
            return Err(PlanarTerrainError::Scope);
        }
        self.cache_planes = c;
        self.scratch_planes = s;
        self.main_outputs = m;
        self.events += 1;
        self.peak = self.peak.max(bytes);
        self.scratch_peak = self.scratch_peak.max(s);
        Ok(())
    }
    fn end_scratch(&mut self) {
        self.scratch_planes -= 1;
    }
    fn allocate(
        &mut self,
        role: u8,
        limits: PlanarTerrainLimits,
    ) -> Result<Vec<f32>, PlanarTerrainError> {
        self.begin(role, limits)?;
        let count = if role == 2 { N } else { P };
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| PlanarTerrainError::AllocationCapacity)?;
        values.resize(count, 0.0);
        Ok(values)
    }
    fn release(&mut self, values: Vec<f32>) {
        drop(values);
        self.end_scratch();
    }
}
#[derive(Debug)]
pub struct NormalSlicedTerrainVolume {
    seed: i64,
    position: ChunkPos,
    field: PlanarTerrainField,
    main: CornerFrame,
    plane: CornerFrame,
    values: Vec<f32>,
}
impl NormalSlicedTerrainVolume {
    pub fn seed(&self) -> i64 {
        self.seed
    }
    pub fn position(&self) -> ChunkPos {
        self.position
    }
    pub fn field(&self) -> PlanarTerrainField {
        self.field
    }
    pub fn origin(&self) -> [i32; 3] {
        self.main.origin
    }
    pub fn sizes(&self) -> [usize; 3] {
        [5, 49, 5]
    }
    pub fn steps(&self) -> [i32; 3] {
        [4, 8, 4]
    }
    pub fn inclusive_max(&self) -> [i32; 3] {
        let p = self.main.last();
        [p[0] + 3, p[1] + 7, p[2] + 3]
    }
    pub fn source_origin(&self) -> [i32; 3] {
        self.plane.origin
    }
    pub fn source_sizes(&self) -> [usize; 3] {
        [5, 1, 5]
    }
    pub fn source_steps(&self) -> [i32; 3] {
        [4, 8, 4]
    }
    pub fn source_inclusive_max(&self) -> [i32; 3] {
        let p = self.plane.last();
        [p[0] + 3, 7, p[2] + 3]
    }
    pub fn values(&self) -> &[f32] {
        &self.values
    }
    pub fn coordinate(&self, x: u8, y: u8, z: u8) -> Option<[i32; 3]> {
        if x >= 5 || y >= 49 || z >= 5 {
            return None;
        }
        Some(
            self.main
                .point(usize::from(x), usize::from(y), usize::from(z)),
        )
    }
    pub fn value(&self, x: u8, y: u8, z: u8) -> Option<f32> {
        self.coordinate(x, y, z)?;
        self.values
            .get(
                self.main
                    .index(usize::from(x), usize::from(y), usize::from(z)),
            )
            .copied()
    }
}
#[derive(Clone, Copy)]
enum Leaf {
    ShiftA,
    ShiftB,
    Jagged,
}
impl Leaf {
    fn key(self) -> usize {
        if matches!(self, Self::Jagged) { 4 } else { 0 }
    }
    fn layers(self) -> usize {
        LAYERS[self.key()]
    }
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
fn key(i: usize) -> Result<ResourceKey, PlanarTerrainError> {
    ResourceKey::new(KEYS[i]).map_err(|_| PlanarTerrainError::Scope)
}
fn leaf_limits(layers: usize) -> NormalCornerLimits {
    NormalCornerLimits {
        maximum_output_values: P,
        maximum_layer_samples: P * layers,
        maximum_parameter_sets: layers,
        maximum_coordinate_admissions: 6 * layers + 3 * P * layers,
        maximum_weighted_additions: P * layers,
        maximum_output_payload_bytes: PB,
    }
}
fn expected_leaf(layers: usize) -> NormalCornerWork {
    NormalCornerWork {
        output_values: P,
        layer_samples: P * layers,
        parameter_sets: layers,
        coordinate_admissions: 6 * layers + 3 * P * layers,
        weighted_additions: P * layers,
    }
}
trait NoiseSource {
    fn seed(&self) -> i64;
    fn provenance(&self) -> PlanarWorkProvenance;
    fn admit(&mut self, work: &mut PlanarTerrainWork) -> Result<(), PlanarTerrainError>;
    fn event(&mut self, kind: u16, field: u16, index: u32) -> Result<(), PlanarTerrainError>;
    fn leaf(
        &mut self,
        which: Leaf,
        position: ChunkPos,
        out: &mut [f32],
        work: &mut PlanarTerrainWork,
        payload: &mut Payload,
        limits: PlanarTerrainLimits,
    ) -> Result<(), PlanarTerrainError>;
    fn target(
        &mut self,
        index: usize,
        plane: CornerFrame,
        shifts: [&[f32]; 2],
        out: &mut [f32],
        work: &mut PlanarTerrainWork,
        limits: PlanarTerrainLimits,
    ) -> Result<(), PlanarTerrainError>;
}
struct CanonicalNoise<'a> {
    state: &'a mut WorldRandomState,
    seed: i64,
}
impl NoiseSource for CanonicalNoise<'_> {
    fn seed(&self) -> i64 {
        self.seed
    }
    fn provenance(&self) -> PlanarWorkProvenance {
        PlanarWorkProvenance::CanonicalPlanarNativeAndScalarTarget
    }
    fn event(&mut self, _kind: u16, _field: u16, _index: u32) -> Result<(), PlanarTerrainError> {
        Ok(())
    }
    fn admit(&mut self, work: &mut PlanarTerrainWork) -> Result<(), PlanarTerrainError> {
        if self.state.seed() != self.seed || self.state.cached_noise_count() != 23 {
            return Err(PlanarTerrainError::Scope);
        }
        for (i, &layers) in LAYERS[..4].iter().enumerate() {
            work.metadata_owner_attempts += 1;
            let mut credits = zero();
            let owner = self
                .state
                .noise(key(i)?, &mut credits)
                .map_err(PlanarTerrainError::State)?;
            if credits != zero() || owner.sampler.layer_count() != layers {
                return Err(PlanarTerrainError::Scope);
            }
            work.metadata_owner_hits += 1;
        }
        Ok(())
    }
    fn leaf(
        &mut self,
        which: Leaf,
        position: ChunkPos,
        out: &mut [f32],
        work: &mut PlanarTerrainWork,
        payload: &mut Payload,
        limits: PlanarTerrainLimits,
    ) -> Result<(), PlanarTerrainError> {
        work.sampling_owner_attempts += 1;
        let before = self.state.cached_noise_count();
        let mut credits = zero();
        let owner = self
            .state
            .noise(key(which.key())?, &mut credits)
            .map_err(PlanarTerrainError::State)?;
        if credits != zero() || owner.sampler.layer_count() != which.layers() || before != 23 {
            return Err(PlanarTerrainError::Scope);
        }
        work.sampling_owner_hits += 1;
        payload.begin(1, limits)?;
        work.failed_native_layer_upper = P * which.layers();
        let native = match which {
            Leaf::ShiftA => owner
                .sampler
                .sample_planar_y0(position, 0.25, 0.0, leaf_limits(6)),
            Leaf::ShiftB => owner.sampler.sample_shift_b_input(position, leaf_limits(6)),
            Leaf::Jagged => owner
                .sampler
                .sample_planar_y0(position, 1500.0, 0.0, leaf_limits(32)),
        }
        .map_err(PlanarTerrainError::Native)?;
        let frame = if matches!(which, Leaf::ShiftB) {
            CornerFrame::shift_b(position)
        } else {
            CornerFrame::planar_y0(position)
        }
        .map_err(PlanarTerrainError::Frame)?;
        let layout = if matches!(which, Leaf::ShiftB) {
            NormalCornerLayout::ShiftBInput
        } else {
            NormalCornerLayout::PlanarY0
        };
        if native.position() != position
            || native.origin() != frame.origin
            || native.sizes() != frame.sizes
            || native.layout() != layout
            || native.steps()
                != if matches!(which, Leaf::ShiftB) {
                    [4, 4, 1]
                } else {
                    [4, 8, 4]
                }
            || native.values().len() != P
            || native.work() != expected_leaf(which.layers())
        {
            return Err(PlanarTerrainError::Scope);
        }
        semantic(work, limits, P)?;
        out.copy_from_slice(native.values());
        if matches!(which, Leaf::ShiftA) {
            semantic(work, limits, P)?;
            for v in &mut *out {
                *v *= 4.0_f32;
            }
        }
        semantic(work, limits, P)?;
        if out.iter().any(|v| !v.is_finite()) {
            return Err(PlanarTerrainError::NonFinite);
        }
        match which {
            Leaf::ShiftA => work.shift_leaf_work[0] = native.work(),
            Leaf::ShiftB => work.shift_leaf_work[1] = native.work(),
            Leaf::Jagged => work.jagged_leaf_work = native.work(),
        }
        work.canonical_native_layer_samples += native.work().layer_samples;
        work.failed_native_layer_upper = 0;
        drop(native);
        payload.end_scratch();
        if self.state.cached_noise_count() != before
            || self.state.seed() != self.seed
            || credits != zero()
        {
            return Err(PlanarTerrainError::Scope);
        }
        Ok(())
    }
    fn target(
        &mut self,
        index: usize,
        plane: CornerFrame,
        shifts: [&[f32]; 2],
        out: &mut [f32],
        work: &mut PlanarTerrainWork,
        limits: PlanarTerrainLimits,
    ) -> Result<(), PlanarTerrainError> {
        work.sampling_owner_attempts += 1;
        let mut credits = zero();
        let owner = self
            .state
            .noise(key(index)?, &mut credits)
            .map_err(PlanarTerrainError::State)?;
        if credits != zero() || owner.sampler.layer_count() != LAYERS[index] {
            return Err(PlanarTerrainError::Scope);
        }
        work.sampling_owner_hits += 1;
        semantic(work, limits, P)?;
        for (at, value) in out.iter_mut().enumerate() {
            let point = plane.point(at % 5, 0, at / 5);
            work.failed_target_layer_upper = LAYERS[index];
            *value = owner
                .sampler
                .sample([
                    f64::from(point[0]) * 0.25 + f64::from(shifts[0][at]),
                    f64::from(point[1]) * 0.0,
                    f64::from(point[2]) * 0.25 + f64::from(shifts[1][at]),
                ])
                .map_err(PlanarTerrainError::Noise)?;
            if !value.is_finite() {
                return Err(PlanarTerrainError::NonFinite);
            }
            work.scalar_target_calls += 1;
            work.canonical_derived_target_layer_points += LAYERS[index];
            work.failed_target_layer_upper = 0;
        }
        if credits != zero()
            || self.state.seed() != self.seed
            || self.state.cached_noise_count() != 23
        {
            return Err(PlanarTerrainError::Scope);
        }
        Ok(())
    }
}
struct Engine<S, T> {
    source: S,
    tables: T,
    position: ChunkPos,
    main: CornerFrame,
    plane: CornerFrame,
    limits: PlanarTerrainLimits,
    memory: PlanarTerrainMemory,
    binding: CornerBindingWork,
    caches: [Option<Vec<f32>>; 9],
    spare: Option<Vec<f32>>,
    payload: Payload,
    work: PlanarTerrainWork,
    failed: bool,
}
impl<S: NoiseSource, T: SplineEvaluator + Copy> Engine<S, T> {
    fn new(
        mut source: S,
        tables: T,
        position: ChunkPos,
        limits: PlanarTerrainLimits,
        memory: PlanarTerrainMemory,
        binding: CornerBindingWork,
    ) -> Result<Self, PlanarTerrainError> {
        let mut work = PlanarTerrainWork::new(source.provenance());
        source.admit(&mut work)?;
        Ok(Self {
            source,
            tables,
            position,
            main: CornerFrame::main(position).map_err(PlanarTerrainError::Frame)?,
            plane: CornerFrame::planar_y0(position).map_err(PlanarTerrainError::Frame)?,
            limits,
            memory,
            binding,
            caches: core::array::from_fn(|_| None),
            spare: None,
            payload: Payload::default(),
            work,
            failed: false,
        })
    }
    fn scratch(&mut self) -> Result<Vec<f32>, PlanarTerrainError> {
        self.payload.allocate(1, self.limits)
    }
    fn event(&mut self, kind: u16, id: usize) -> Result<(), PlanarTerrainError> {
        self.source.event(kind, id as u16, 0)
    }
    fn cache_into(&mut self, id: usize, out: &mut [f32]) -> Result<(), PlanarTerrainError> {
        if id >= 9 || out.len() != P {
            return Err(PlanarTerrainError::Scope);
        }
        if self.work.cache_lookups >= self.limits.maximum_volume_cache_lookups {
            return Err(PlanarTerrainError::Budget(PlanarLimit::CacheLookups));
        }
        self.work.cache_lookups += 1;
        self.event(0, id)?;
        if self.caches[id].is_none() {
            if self.work.cache_fill_attempts >= self.limits.maximum_volume_cache_fills {
                return Err(PlanarTerrainError::Budget(PlanarLimit::CacheFills));
            }
            self.work.cache_fill_attempts += 1;
            let mut values = self.payload.allocate(0, self.limits)?;
            self.fill_cache(id, &mut values)?;
            if values.len() != P {
                return Err(PlanarTerrainError::Scope);
            }
            semantic(&mut self.work, self.limits, P)?;
            if values.iter().any(|v| !v.is_finite()) {
                return Err(PlanarTerrainError::NonFinite);
            }
            self.caches[id] = Some(values);
            self.work.cache_fills += 1;
            self.event(1, id)?;
        } else {
            self.work.cache_hits += 1;
            self.event(2, id)?;
        }
        semantic(&mut self.work, self.limits, P)?;
        out.copy_from_slice(self.caches[id].as_ref().ok_or(PlanarTerrainError::Scope)?);
        self.work.copied_cache_values += P;
        self.event(3, id)?;
        Ok(())
    }
    fn fill_cache(&mut self, id: usize, out: &mut [f32]) -> Result<(), PlanarTerrainError> {
        match id {
            0..=1 => {
                self.event(4, id)?;
                self.source.leaf(
                    if id == 0 { Leaf::ShiftA } else { Leaf::ShiftB },
                    self.position,
                    out,
                    &mut self.work,
                    &mut self.payload,
                    self.limits,
                )?;
            }
            2..=4 => {
                let mut x = self.scratch()?;
                let mut z = self.scratch()?;
                self.cache_into(0, &mut x)?;
                self.cache_into(1, &mut z)?;
                self.source.target(
                    id - 1,
                    self.plane,
                    [&x, &z],
                    out,
                    &mut self.work,
                    self.limits,
                )?;
                self.payload.release(x);
                self.payload.release(z);
            }
            5..=7 => {
                // Context-bound alpha is sampled eagerly, not constant-folded.
                self.event(5, id)?;
                semantic(&mut self.work, self.limits, P)?;
                out.fill(1.0);
                let first = if id == 5 {
                    let mut b = self.scratch()?;
                    self.event(6, id)?;
                    semantic(&mut self.work, self.limits, P)?;
                    b.fill(0.0);
                    Some(b)
                } else {
                    None
                };
                let mut second = self.scratch()?;
                let field = match id {
                    5 => NormalRawSplineField::RawOffsetSpline,
                    6 => NormalRawSplineField::RawFactorSpline,
                    _ => NormalRawSplineField::RawUnscaledJaggednessSpline,
                };
                self.raw_spline(field, &mut second)?;
                if id == 5 {
                    semantic(&mut self.work, self.limits, P)?;
                    for v in &mut second {
                        *v = unblended_offset(*v);
                    }
                }
                self.event(7, id)?;
                semantic(&mut self.work, self.limits, P)?;
                for (at, v) in out.iter_mut().enumerate() {
                    if *v == 1.0 {
                        *v = second[at];
                    } else if *v == 0.0 {
                        *v = first
                            .as_ref()
                            .map_or(if id == 6 { 10.0 } else { 0.0 }, |b| b[at]);
                    } else {
                        return Err(PlanarTerrainError::Scope);
                    }
                }
                if let Some(b) = first {
                    self.payload.release(b);
                }
                // Move the dead unscaled-Lerp temporary into the later native
                // product's right buffer; no new vector or semantic cache.
                if id == 7 {
                    if self.spare.is_some() {
                        return Err(PlanarTerrainError::Scope);
                    }
                    self.spare = Some(second);
                } else {
                    self.payload.release(second);
                }
            }
            8 => {
                self.cache_into(7, out)?;
                let mut right = self.spare.take().ok_or(PlanarTerrainError::Scope)?;
                self.event(4, 8)?;
                self.source.leaf(
                    Leaf::Jagged,
                    self.position,
                    &mut right,
                    &mut self.work,
                    &mut self.payload,
                    self.limits,
                )?;
                semantic(&mut self.work, self.limits, P)?;
                for v in &mut right {
                    if *v <= 0.0 {
                        *v *= 0.5_f32;
                    }
                }
                self.event(8, 8)?;
                semantic(&mut self.work, self.limits, P)?;
                for (left, right) in out.iter_mut().zip(&right) {
                    *left *= *right;
                }
                self.payload.release(right);
            }
            _ => return Err(PlanarTerrainError::Scope),
        }
        Ok(())
    }
    fn coordinate(&mut self, axis: SplineAxis, out: &mut [f32]) -> Result<(), PlanarTerrainError> {
        if self.work.coordinate_array_requests >= 11 {
            return Err(PlanarTerrainError::Scope);
        }
        self.work.coordinate_array_requests += 1;
        let id = match axis {
            SplineAxis::Continents => 2,
            SplineAxis::Erosion => 3,
            SplineAxis::RidgesFolded | SplineAxis::RawRidges => 4,
        };
        self.cache_into(id, out)?;
        if axis == SplineAxis::RidgesFolded {
            semantic(&mut self.work, self.limits, P)?;
            for v in out {
                let a = v.abs();
                let b = a + (-0.6666667_f32);
                let c = b.abs();
                let d = c + (-0.33333334_f32);
                *v = d * (-3.0_f32);
            }
            self.work.folded_values += P;
        }
        Ok(())
    }
    fn raw_spline(
        &mut self,
        field: NormalRawSplineField,
        out: &mut [f32],
    ) -> Result<(), PlanarTerrainError> {
        let axes = if field == NormalRawSplineField::RawOffsetSpline {
            3
        } else {
            4
        };
        if self.work.reserved_spline_visits + P * 32 > self.limits.maximum_spline_visits_reserved {
            return Err(PlanarTerrainError::Budget(PlanarLimit::SplineVisits));
        }
        if self.work.reserved_spline_callbacks + P * axes
            > self.limits.maximum_spline_callbacks_reserved
        {
            return Err(PlanarTerrainError::Budget(PlanarLimit::SplineCallbacks));
        }
        self.work.reserved_spline_visits += P * 32;
        self.work.reserved_spline_callbacks += P * axes;
        self.work.raw_spline_fills += 1;
        self.event(9, field as usize)?;
        let tables = self.tables;
        let mut local: [Option<Vec<f32>>; 4] = core::array::from_fn(|_| None);
        semantic(&mut self.work, self.limits, P)?;
        for (at, value) in out.iter_mut().enumerate() {
            self.work.failed_point_visit_upper = 32;
            let before = self.work.spline_callbacks;
            let mut callback_error = None;
            let result = tables.sample(field, at, |axis| {
                self.work.spline_callbacks += 1;
                let mut run = || -> Result<f32, PlanarTerrainError> {
                    if field == NormalRawSplineField::RawOffsetSpline
                        && axis == SplineAxis::RawRidges
                    {
                        return Err(PlanarTerrainError::Scope);
                    }
                    let slot = axis.index();
                    if local[slot].is_none() {
                        let mut b = self.scratch()?;
                        self.coordinate(axis, &mut b)?;
                        local[slot] = Some(b);
                    }
                    local[slot]
                        .as_ref()
                        .and_then(|b| b.get(at))
                        .copied()
                        .ok_or(PlanarTerrainError::Scope)
                };
                match run() {
                    Ok(v) => Ok(v),
                    Err(e) => {
                        callback_error = Some(e);
                        Err(NativeSplineVolumeError::Scope)
                    }
                }
            });
            let sampled = match result {
                Ok(v) => v,
                Err(TerrainSampleError::Coordinate(e)) => {
                    return Err(callback_error.unwrap_or(PlanarTerrainError::Spline(e)));
                }
                Err(TerrainSampleError::VisitLimit) => {
                    return Err(PlanarTerrainError::Spline(
                        NativeSplineVolumeError::SplineVisitLimit,
                    ));
                }
                Err(TerrainSampleError::DepthLimit) => {
                    return Err(PlanarTerrainError::Spline(
                        NativeSplineVolumeError::SplineDepthLimit,
                    ));
                }
                Err(TerrainSampleError::NonFinite) => return Err(PlanarTerrainError::NonFinite),
            };
            if sampled.coordinate_samples != self.work.spline_callbacks - before
                || !sampled.value.is_finite()
            {
                return Err(PlanarTerrainError::Scope);
            }
            *value = sampled.value;
            self.work.spline_points += 1;
            self.work.spline_visits += sampled.visits;
            self.work.failed_point_visit_upper = 0;
        }
        for b in local.into_iter().flatten() {
            self.payload.release(b);
        }
        Ok(())
    }
    fn fill_inner(
        &mut self,
        field: PlanarTerrainField,
    ) -> Result<NormalSlicedTerrainVolume, PlanarTerrainError> {
        if self.work.admitted_requests >= self.limits.maximum_external_requests {
            return Err(PlanarTerrainError::Budget(PlanarLimit::Requests));
        }
        if (self.work.admitted_requests + 1) * N > self.limits.maximum_returned_values {
            return Err(PlanarTerrainError::Budget(PlanarLimit::ReturnedValues));
        }
        let reservation = 1600 + (self.work.admitted_requests + 1) * N;
        if reservation > self.limits.maximum_non_kernel_semantic_value_visits {
            return Err(PlanarTerrainError::Budget(PlanarLimit::SemanticValues));
        }
        self.work.admitted_requests += 1;
        self.work.reserved_semantic_values = reservation;
        self.work.reserved_layer_points = 1900;
        let mut output = self.payload.allocate(2, self.limits)?;
        let mut input = self.scratch()?;
        self.cache_into(field.cache(), &mut input)?;
        semantic(&mut self.work, self.limits, N)?;
        self.event(10, field.cache())?;
        for (column, value) in output.chunks_exact_mut(49).zip(&input) {
            column.fill(*value);
        }
        self.work.broadcast_values += N;
        self.payload.release(input);
        if self.payload.scratch_planes != usize::from(self.spare.is_some())
            || self.work.semantic_values > self.work.reserved_semantic_values
            || self.work.spline_visits > self.work.reserved_spline_visits
            || self.work.spline_callbacks > self.work.reserved_spline_callbacks
            || self.work.canonical_layer_points() + self.work.synthetic_modeled_layer_points > 1900
        {
            return Err(PlanarTerrainError::Scope);
        }
        self.work.completed_requests += 1;
        self.work.returned_values += N;
        Ok(NormalSlicedTerrainVolume {
            seed: self.source.seed(),
            position: self.position,
            field,
            main: self.main,
            plane: self.plane,
            values: output,
        })
    }
    fn fill(
        &mut self,
        field: PlanarTerrainField,
    ) -> Result<NormalSlicedTerrainVolume, PlanarTerrainError> {
        if self.failed {
            return Err(PlanarTerrainError::FailedCarrier);
        }
        self.work.attempted_requests += 1;
        let result = self.fill_inner(field);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn snapshot(&self) -> PlanarTerrainWork {
        let mut work = self.work;
        work.vector_allocation_attempts = self.payload.events;
        work.charged_float_peak = self.payload.peak;
        work.scratch_plane_peak = self.payload.scratch_peak;
        work
    }
}
/// Fixed semantic graph caches, unrelated to the state's noise-construction cache.
pub struct BoundNormalPlanarTerrainInputs<'a> {
    engine: Engine<CanonicalNoise<'a>, NativeSplineTables<'a>>,
}
impl<'a> BoundNormalPlanarTerrainInputs<'a> {
    pub(crate) fn from_parts(
        state: &'a mut WorldRandomState,
        tables: NativeSplineTables<'a>,
        position: ChunkPos,
        limits: PlanarTerrainLimits,
        memory: PlanarTerrainMemory,
        binding: CornerBindingWork,
    ) -> Result<Self, PlanarTerrainError> {
        let seed = state.seed();
        Ok(Self {
            engine: Engine::new(
                CanonicalNoise { state, seed },
                tables,
                position,
                limits,
                memory,
                binding,
            )?,
        })
    }
    pub fn fill_main(
        &mut self,
        field: PlanarTerrainField,
    ) -> Result<NormalSlicedTerrainVolume, PlanarTerrainError> {
        self.engine.fill(field)
    }
    pub fn work(&self) -> PlanarTerrainWork {
        self.engine.snapshot()
    }
    pub fn binding_work(&self) -> CornerBindingWork {
        self.engine.binding
    }
    pub fn memory_plan(&self) -> PlanarTerrainMemory {
        self.engine.memory
    }
    pub fn failed(&self) -> bool {
        self.engine.failed
    }
    pub fn seed(&self) -> i64 {
        self.engine.source.seed()
    }
    pub fn position(&self) -> ChunkPos {
        self.engine.position
    }
}

// Native cavern leaf access preserves this carrier's accepted work/cache state.
impl BoundNormalPlanarTerrainInputs<'_> {
    pub(crate) fn cavern_leaf(
        &mut self,
        which: crate::normal_native_cavern_density::CavernLeaf,
    ) -> Result<
        crate::normal_native_cavern_density::CanonicalCavernLeaf,
        crate::normal_native_cavern_density::NativeCavernError,
    > {
        use crate::normal_native_cavern_density::{CanonicalCavernLeaf, NativeCavernError};
        if self.engine.failed
            || self.engine.source.state.seed() != self.engine.source.seed
            || self.engine.source.state.cached_noise_count() != 23
        {
            return Err(NativeCavernError::Scope);
        }
        let seed = self.engine.source.seed;
        let position = self.engine.position;
        let mut credits = zero();
        let key = ResourceKey::new(which.key()).map_err(|_| NativeCavernError::Scope)?;
        let owner = self
            .engine
            .source
            .state
            .noise(key, &mut credits)
            .map_err(NativeCavernError::State)?;
        if credits != zero() || owner.sampler.layer_count() != which.layers() {
            return Err(NativeCavernError::Scope);
        }
        let lattice = owner
            .sampler
            .sample_normal_corners(position, 1.0, which.y_scale(), which.limits())
            .map_err(NativeCavernError::Native)?;
        if credits != zero()
            || self.engine.source.state.cached_noise_count() != 23
            || self.engine.source.state.seed() != seed
        {
            return Err(NativeCavernError::Scope);
        }
        Ok(CanonicalCavernLeaf {
            seed,
            position,
            leaf: which,
            lattice,
        })
    }
}

// Closed native roughness access retains all existing Planar work/cache ledgers.
impl BoundNormalPlanarTerrainInputs<'_> {
    pub(crate) fn roughness_leaf(
        &mut self,
        which: crate::normal_native_spaghetti_roughness::RoughnessLeaf,
    ) -> Result<
        crate::normal_native_spaghetti_roughness::CanonicalRoughnessLeaf,
        crate::normal_native_spaghetti_roughness::NativeRoughnessError,
    > {
        use crate::normal_native_spaghetti_roughness::{
            CanonicalRoughnessLeaf, NativeRoughnessError,
        };
        if self.engine.failed
            || self.engine.source.state.seed() != self.engine.source.seed
            || self.engine.source.state.cached_noise_count() != 23
        {
            return Err(NativeRoughnessError::Scope);
        }
        let seed = self.engine.source.seed;
        let position = self.engine.position;
        let mut credits = zero();
        let key = ResourceKey::new(which.key()).map_err(|_| NativeRoughnessError::Scope)?;
        let noise = self
            .engine
            .source
            .state
            .noise(key, &mut credits)
            .map_err(NativeRoughnessError::State)?;
        if credits != zero() || noise.sampler.layer_count() != 2 {
            return Err(NativeRoughnessError::Scope);
        }
        let lattice = noise
            .sampler
            .sample_normal_corners(position, 1.0, 1.0, which.limits())
            .map_err(NativeRoughnessError::Native)?;
        if credits != zero()
            || self.engine.source.state.seed() != seed
            || self.engine.source.state.cached_noise_count() != 23
        {
            return Err(NativeRoughnessError::Scope);
        }
        Ok(CanonicalRoughnessLeaf {
            seed,
            position,
            leaf: which,
            lattice,
        })
    }
}

// Fixed3D spaghetti access does not alter the accepted Planar ledger or state.
impl BoundNormalPlanarTerrainInputs<'_> {
    pub(crate) fn spaghetti3d_leaf(
        &mut self,
        which: crate::normal_native_spaghetti3d::Spaghetti3dLeaf,
    ) -> Result<
        crate::normal_native_spaghetti3d::CanonicalSpaghetti3dLeaf,
        crate::normal_native_spaghetti3d::NativeSpaghetti3dError,
    > {
        use crate::normal_native_spaghetti3d::{CanonicalSpaghetti3dLeaf, NativeSpaghetti3dError};
        if self.engine.failed
            || self.engine.source.state.seed() != self.engine.source.seed
            || self.engine.source.state.cached_noise_count() != 23
        {
            return Err(NativeSpaghetti3dError::Scope);
        }
        let seed = self.engine.source.seed;
        let position = self.engine.position;
        let (xz, y) = which.scales();
        let key = ResourceKey::new(which.key()).map_err(|_| NativeSpaghetti3dError::Scope)?;
        let mut credits = zero();
        let noise = self
            .engine
            .source
            .state
            .noise(key, &mut credits)
            .map_err(NativeSpaghetti3dError::State)?;
        if credits != zero() || noise.sampler.layer_count() != 2 {
            return Err(NativeSpaghetti3dError::Scope);
        }
        let lattice = noise
            .sampler
            .sample_normal_corners(position, xz, y, which.limits())
            .map_err(NativeSpaghetti3dError::Native)?;
        if credits != zero()
            || self.engine.source.state.seed() != seed
            || self.engine.source.state.cached_noise_count() != 23
        {
            return Err(NativeSpaghetti3dError::Scope);
        }
        Ok(CanonicalSpaghetti3dLeaf {
            seed,
            position,
            kind: which.index() as u32,
            lattice,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain_spline_core::{FixedTerrainSpline, Knot, SplineLimits};
    const REQUESTS: [PlanarTerrainField; 5] = [
        PlanarTerrainField::Offset,
        PlanarTerrainField::Jaggedness,
        PlanarTerrainField::Factor,
        PlanarTerrainField::UnscaledJaggedness,
        PlanarTerrainField::Jaggedness,
    ];
    #[repr(C)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Event {
        kind: u16,
        field: u16,
        index: u32,
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Fault {
        None,
        Jagged,
        Coordinate,
        NonFinite,
        Scope,
    }
    struct Synthetic {
        events: Vec<Event>,
        varying: bool,
        fault: Fault,
        jagged_calls: usize,
    }
    fn jagged(at: usize) -> f32 {
        [0.0, -0.0, -f32::from_bits(1), -1.0, 2.0][at % 5]
    }
    impl NoiseSource for Synthetic {
        fn seed(&self) -> i64 {
            0
        }
        fn provenance(&self) -> PlanarWorkProvenance {
            PlanarWorkProvenance::SyntheticInjection
        }
        fn admit(&mut self, _work: &mut PlanarTerrainWork) -> Result<(), PlanarTerrainError> {
            Ok(())
        }
        fn event(&mut self, kind: u16, field: u16, index: u32) -> Result<(), PlanarTerrainError> {
            if self.events.len() >= 256 {
                return Err(PlanarTerrainError::Scope);
            }
            self.events.push(Event { kind, field, index });
            if self.fault == Fault::Scope && kind == 0 && field == 6 {
                return Err(PlanarTerrainError::Scope);
            }
            Ok(())
        }
        fn leaf(
            &mut self,
            which: Leaf,
            _position: ChunkPos,
            out: &mut [f32],
            work: &mut PlanarTerrainWork,
            payload: &mut Payload,
            limits: PlanarTerrainLimits,
        ) -> Result<(), PlanarTerrainError> {
            self.event(11, which as u16, 0)?;
            payload.begin(1, limits)?;
            work.failed_native_layer_upper = P * which.layers();
            if matches!(which, Leaf::Jagged) {
                self.jagged_calls += 1;
                if self.fault == Fault::Jagged {
                    return Err(PlanarTerrainError::Scope);
                }
            }
            semantic(work, limits, P)?;
            for (at, v) in out.iter_mut().enumerate() {
                *v = if matches!(which, Leaf::Jagged) {
                    jagged(at)
                } else {
                    0.0
                };
            }
            if matches!(which, Leaf::ShiftA) {
                semantic(work, limits, P)?;
                for v in &mut *out {
                    *v *= 4.0;
                }
            }
            if matches!(which, Leaf::Jagged) && self.fault == Fault::NonFinite {
                out[0] = f32::NAN;
            }
            semantic(work, limits, P)?;
            if out.iter().any(|v| !v.is_finite()) {
                return Err(PlanarTerrainError::NonFinite);
            }
            match which {
                Leaf::ShiftA => work.shift_leaf_work[0] = expected_leaf(6),
                Leaf::ShiftB => work.shift_leaf_work[1] = expected_leaf(6),
                Leaf::Jagged => work.jagged_leaf_work = expected_leaf(32),
            }
            work.synthetic_modeled_layer_points += P * which.layers();
            work.failed_native_layer_upper = 0;
            payload.end_scratch();
            Ok(())
        }
        fn target(
            &mut self,
            index: usize,
            _plane: CornerFrame,
            _shifts: [&[f32]; 2],
            out: &mut [f32],
            work: &mut PlanarTerrainWork,
            limits: PlanarTerrainLimits,
        ) -> Result<(), PlanarTerrainError> {
            if self.fault == Fault::Coordinate && index == 2 {
                return Err(PlanarTerrainError::Scope);
            }
            semantic(work, limits, P)?;
            for (at, v) in out.iter_mut().enumerate() {
                *v = if index == 1 {
                    if self.varying {
                        [-1.0, 0.0, 0.5, 1.0, 2.0][at % 5]
                    } else {
                        0.0
                    }
                } else {
                    0.5
                };
            }
            work.scalar_target_calls += P;
            work.synthetic_modeled_layer_points += P * LAYERS[index];
            Ok(())
        }
    }
    fn toy(raw: bool) -> Result<FixedTerrainSpline, PlanarTerrainError> {
        let mut table = FixedTerrainSpline::new(SplineLimits {
            curves: if raw { 4 } else { 3 },
            knots: if raw { 8 } else { 6 },
            depth: 5,
            visits: 32,
            coordinates: 4,
        })
        .map_err(|_| PlanarTerrainError::Scope)?;
        let lower = if raw {
            let curve = table
                .push(
                    SplineAxis::RawRidges,
                    &[Knot::constant(0.0, 1.0, 0.0), Knot::constant(1.0, 3.0, 0.0)],
                )
                .map_err(|_| PlanarTerrainError::Scope)?;
            Knot::curve(0.0, curve)
        } else {
            Knot::constant(0.0, 2.0, 0.0)
        };
        let fold = table
            .push(
                SplineAxis::RidgesFolded,
                &[lower, Knot::constant(1.0, 4.0, 0.0)],
            )
            .map_err(|_| PlanarTerrainError::Scope)?;
        let erosion = table
            .push(
                SplineAxis::Erosion,
                &[Knot::curve(0.0, fold), Knot::constant(1.0, 6.0, 0.0)],
            )
            .map_err(|_| PlanarTerrainError::Scope)?;
        let root = table
            .push(
                SplineAxis::Continents,
                &[Knot::constant(0.0, -0.0, 0.0), Knot::curve(1.0, erosion)],
            )
            .map_err(|_| PlanarTerrainError::Scope)?;
        table.set_root(root);
        Ok(table)
    }
    struct Tables {
        offset: FixedTerrainSpline,
        shape: FixedTerrainSpline,
    }
    impl SplineEvaluator for &Tables {
        fn sample(
            &self,
            field: NormalRawSplineField,
            _at: usize,
            coordinate: impl FnMut(SplineAxis) -> Result<f32, NativeSplineVolumeError>,
        ) -> Result<
            crate::terrain_offset::TerrainSplineSample,
            TerrainSampleError<NativeSplineVolumeError>,
        > {
            if field == NormalRawSplineField::RawOffsetSpline {
                self.offset.sample(coordinate, 32)
            } else {
                self.shape.sample(coordinate, 32)
            }
        }
    }
    fn fixture(
        limits: PlanarTerrainLimits,
        varying: bool,
        fault: Fault,
        run: impl FnOnce(&mut Engine<Synthetic, &Tables>) -> Result<(), PlanarTerrainError>,
    ) -> Result<(), PlanarTerrainError> {
        let position = ChunkPos { x: -1, z: -1 };
        let (_, _, memory) = preflight(
            position,
            PlanarTerrainContext::UnblendedCacheEnabled,
            limits,
        )?;
        let table_bytes = FixedTerrainSpline::bounded_storage_bytes(7, 14)
            .ok_or(PlanarTerrainError::ArithmeticOverflow)?;
        let auxiliary = core::mem::size_of::<Engine<Synthetic, &Tables>>()
            + core::mem::size_of::<Tables>()
            + table_bytes
            + 256 * core::mem::size_of::<Event>()
            + memory.private_metadata_upper
            + 26500
            + 5 * core::mem::size_of::<NormalSlicedTerrainVolume>()
            + 49 * core::mem::size_of::<f32>()
            + 5 * core::mem::size_of::<u64>()
            + 2 * core::mem::size_of::<Vec<u64>>();
        if core::mem::size_of::<Event>() != 8 || auxiliary > 128 * 1024 {
            return Err(PlanarTerrainError::Scope);
        }
        let mut events = Vec::new();
        events
            .try_reserve_exact(256)
            .map_err(|_| PlanarTerrainError::AllocationCapacity)?;
        let source = Synthetic {
            events,
            varying,
            fault,
            jagged_calls: 0,
        };
        let tables = Tables {
            offset: toy(false)?,
            shape: toy(true)?,
        };
        let mut engine = Engine::new(
            source,
            &tables,
            position,
            limits,
            memory,
            CornerBindingWork::default(),
        )?;
        run(&mut engine)
    }
    fn hash(value: &NormalSlicedTerrainVolume) -> u64 {
        value.values().iter().fold(0_u64, |sum, v| {
            sum.wrapping_mul(31).wrapping_add(u64::from(v.to_bits()))
        })
    }
    #[test]
    fn normal_planar_terrain_order_slice_and_numeric_bits() -> Result<(), PlanarTerrainError> {
        for varying in [true, false] {
            fixture(
                PlanarTerrainLimits::maximum()?,
                varying,
                Fault::None,
                |engine| {
                    let mut outputs = Vec::with_capacity(5);
                    for field in REQUESTS {
                        outputs.push(engine.fill(field)?);
                    }
                    let prefix = [(0, 5), (5, 5), (6, 5), (9, 0)];
                    for (event, (kind, field)) in engine.source.events.iter().zip(prefix) {
                        assert_eq!((event.kind, event.field), (kind, field));
                    }
                    let left_done = engine
                        .source
                        .events
                        .iter()
                        .position(|e| e.kind == 3 && e.field == 7)
                        .ok_or(PlanarTerrainError::Scope)?;
                    let right_begin = engine
                        .source
                        .events
                        .iter()
                        .position(|e| e.kind == 4 && e.field == 8)
                        .ok_or(PlanarTerrainError::Scope)?;
                    let multiply = engine
                        .source
                        .events
                        .iter()
                        .position(|e| e.kind == 8 && e.field == 8)
                        .ok_or(PlanarTerrainError::Scope)?;
                    assert!(left_done < right_begin && right_begin < multiply);
                    assert_eq!(engine.source.jagged_calls, 1);
                    for output in &outputs {
                        for (at, value) in output.values().iter().enumerate() {
                            let column = at / 49;
                            let raw = if varying {
                                [-0.0, 0.0, 2.25, 4.5, 4.5][column % 5]
                            } else {
                                0.0
                            };
                            let expected = match output.field() {
                                PlanarTerrainField::Offset => unblended_offset(raw),
                                PlanarTerrainField::Factor
                                | PlanarTerrainField::UnscaledJaggedness => raw,
                                PlanarTerrainField::Jaggedness => {
                                    let v = jagged(column);
                                    raw * if v > 0.0 { v } else { v * 0.5_f32 }
                                }
                            };
                            assert_eq!(value.to_bits(), expected.to_bits());
                        }
                        assert_eq!(output.source_sizes(), [5, 1, 5]);
                        assert_eq!(output.source_steps(), [4, 8, 4]);
                        assert_eq!(output.source_origin(), [-16, 0, -16]);
                        assert_eq!(output.source_inclusive_max(), [3, 7, 3]);
                        assert_eq!(output.coordinate(0, 48, 0), Some([-16, 320, -16]));
                    }
                    assert_eq!(outputs[1].values()[49].to_bits(), 0x80000000);
                    assert_eq!(outputs[4].values()[49].to_bits(), 0x80000000);
                    let work = engine.snapshot();
                    assert_eq!(work.provenance, PlanarWorkProvenance::SyntheticInjection);
                    assert_eq!(
                        (
                            work.cache_lookups,
                            work.cache_fills,
                            work.cache_hits,
                            work.copied_cache_values
                        ),
                        (23, 9, 14, 575)
                    );
                    assert_eq!(
                        (
                            work.completed_requests,
                            work.broadcast_values,
                            work.returned_values
                        ),
                        (5, 6125, 6125)
                    );
                    assert_eq!(
                        (
                            work.reserved_spline_visits,
                            work.reserved_spline_callbacks,
                            work.coordinate_array_requests
                        ),
                        (2400, 275, 11)
                    );
                    assert_eq!(
                        (
                            work.canonical_layer_points(),
                            work.synthetic_modeled_layer_points
                        ),
                        (0, 1900)
                    );
                    assert!(
                        work.charged_float_peak <= 26500
                            && work.vector_allocation_attempts <= 43
                            && work.scratch_plane_peak <= 11
                            && work.semantic_values <= 7725
                    );
                    Ok(())
                },
            )?;
        }
        Ok(())
    }
    fn set_cap(limits: &mut PlanarTerrainLimits, index: usize, value: usize) {
        match index {
            0 => limits.maximum_external_requests = value,
            1 => limits.maximum_returned_values = value,
            2 => limits.maximum_volume_cache_lookups = value,
            3 => limits.maximum_volume_cache_fills = value,
            4 => limits.maximum_retained_cache_f32_bytes = value,
            5 => limits.maximum_charged_live_f32_bytes = value,
            6 => limits.maximum_real_layer_point_reservation = value,
            7 => limits.maximum_spline_visits_reserved = value,
            8 => limits.maximum_spline_callbacks_reserved = value,
            9 => limits.maximum_jagged_layer_samples = value,
            10 => limits.maximum_non_kernel_semantic_value_visits = value,
            _ => limits.maximum_logical_resident_bytes = value,
        }
    }
    #[test]
    fn normal_planar_terrain_limits_cache_and_failure_custody() -> Result<(), PlanarTerrainError> {
        let maximum = PlanarTerrainLimits::maximum()?;
        fixture(maximum, false, Fault::None, |engine| {
            let mut outputs = Vec::with_capacity(5);
            for field in REQUESTS {
                outputs.push(engine.fill(field)?);
            }
            assert_eq!(outputs.len(), 5);
            assert!(engine.snapshot().charged_float_peak <= 26500);
            Ok(())
        })?;
        for (index, &limit) in LIMITS.iter().enumerate() {
            for cap in [0, maximum.values()[index] - 1] {
                let mut limits = maximum;
                set_cap(&mut limits, index, cap);
                let result = fixture(limits, false, Fault::None, |engine| {
                    let mut outputs = Vec::with_capacity(5);
                    let mut error = None;
                    for field in REQUESTS {
                        match engine.fill(field) {
                            Ok(v) => outputs.push(v),
                            Err(e) => {
                                error = Some(e);
                                break;
                            }
                        }
                    }
                    let error = error.ok_or(PlanarTerrainError::Scope)?;
                    assert_eq!(error.limit(), Some(limit));
                    assert!(engine.failed);
                    let saved = engine.snapshot();
                    let events = engine.source.events.len();
                    assert_eq!(
                        engine.fill(PlanarTerrainField::Offset).err(),
                        Some(PlanarTerrainError::FailedCarrier)
                    );
                    assert_eq!(engine.snapshot(), saved);
                    assert_eq!(engine.source.events.len(), events);
                    Ok(())
                });
                if let Err(error) = result {
                    assert_eq!(error.limit(), Some(limit));
                }
            }
        }
        for fault in [
            Fault::Jagged,
            Fault::Coordinate,
            Fault::NonFinite,
            Fault::Scope,
        ] {
            fixture(maximum, false, fault, |engine| {
                if fault == Fault::Scope {
                    let mut malformed = vec![0.0; 24];
                    assert_eq!(
                        engine.cache_into(2, &mut malformed).err(),
                        Some(PlanarTerrainError::Scope)
                    );
                }
                let mut outputs = Vec::with_capacity(5);
                let mut hashes = Vec::with_capacity(5);
                let mut error = None;
                for field in REQUESTS {
                    match engine.fill(field) {
                        Ok(v) => {
                            hashes.push(hash(&v));
                            outputs.push(v);
                        }
                        Err(e) => {
                            error = Some(e);
                            break;
                        }
                    }
                }
                assert_eq!(
                    error,
                    Some(if fault == Fault::NonFinite {
                        PlanarTerrainError::NonFinite
                    } else {
                        PlanarTerrainError::Scope
                    })
                );
                assert!(engine.failed);
                let saved = engine.snapshot();
                let count = engine.source.events.len();
                assert_eq!(
                    engine.fill(PlanarTerrainField::Factor).err(),
                    Some(PlanarTerrainError::FailedCarrier)
                );
                assert_eq!(engine.snapshot(), saved);
                assert_eq!(engine.source.events.len(), count);
                for (value, old) in outputs.iter().zip(hashes) {
                    assert_eq!(hash(value), old);
                }
                Ok(())
            })?;
        }
        fixture(maximum, true, Fault::None, |engine| {
            let mut outputs = Vec::with_capacity(5);
            outputs.push(engine.fill(PlanarTerrainField::UnscaledJaggedness)?);
            assert!(engine.spare.is_some());
            assert_eq!(engine.payload.scratch_planes, 1);
            let saved_cache: [f32; P] = engine.caches[7]
                .as_ref()
                .ok_or(PlanarTerrainError::Scope)?
                .as_slice()
                .try_into()
                .map_err(|_| PlanarTerrainError::Scope)?;
            let saved_output = hash(&outputs[0]);
            outputs.push(engine.fill(PlanarTerrainField::Jaggedness)?);
            assert!(engine.spare.is_none());
            assert_eq!(engine.payload.scratch_planes, 0);
            assert_eq!(hash(&outputs[0]), saved_output);
            for (now, old) in engine.caches[7]
                .as_ref()
                .ok_or(PlanarTerrainError::Scope)?
                .iter()
                .zip(saved_cache)
            {
                assert_eq!(now.to_bits(), old.to_bits());
            }
            for (at, column) in outputs[1].values().chunks_exact(49).enumerate() {
                let raw = [-0.0, 0.0, 2.25, 4.5, 4.5][at % 5];
                let right = jagged(at);
                let expected = raw * if right > 0.0 { right } else { right * 0.5_f32 };
                for value in column {
                    assert_eq!(value.to_bits(), expected.to_bits());
                }
            }
            for field in [PlanarTerrainField::Offset, PlanarTerrainField::Factor] {
                outputs.push(engine.fill(field)?);
            }
            let before = engine.snapshot();
            outputs.push(engine.fill(PlanarTerrainField::Jaggedness)?);
            let after = engine.snapshot();
            assert_eq!(
                before.synthetic_modeled_layer_points,
                after.synthetic_modeled_layer_points
            );
            assert_eq!(before.spline_points, after.spline_points);
            assert_eq!(engine.source.jagged_calls, 1);
            let hashes: Vec<_> = outputs.iter().map(hash).collect();
            assert_eq!(
                engine.fill(PlanarTerrainField::Offset).err(),
                Some(PlanarTerrainError::Budget(PlanarLimit::Requests))
            );
            let saved = engine.snapshot();
            assert_eq!(
                engine.fill(PlanarTerrainField::Offset).err(),
                Some(PlanarTerrainError::FailedCarrier)
            );
            assert_eq!(engine.snapshot(), saved);
            for (v, old) in outputs.iter().zip(hashes) {
                assert_eq!(hash(v), old);
            }
            Ok(())
        })?;
        Ok(())
    }
}
