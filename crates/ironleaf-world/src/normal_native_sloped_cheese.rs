//! Original native normal unblended sloped cheese, before caves/final density.
use crate::{
    blended_noise::{
        Base3dCornerError, Base3dCornerLimits, Base3dCornerVolume, Base3dCornerWork,
        NormalOverworldBase3d,
    },
    density_program::DensityError,
    normal_corner_coordinates::{CornerBindingWork, CornerCoordinateError},
    normal_corner_volume::{CornerFrame, NormalCornerError},
    normal_planar_terrain::{
        BoundNormalPlanarTerrainInputs, NormalSlicedTerrainVolume, PlanarTerrainContext,
        PlanarTerrainError, PlanarTerrainField, PlanarTerrainMemory, PlanarTerrainWork,
    },
};
use ironleaf_model::ChunkPos;
const N: usize = 1225;
const NB: usize = N * core::mem::size_of::<f32>();
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlopedLimit {
    Requests,
    ReturnedValues,
    CacheLookups,
    CacheFills,
    PlanarRequests,
    BaseLayers,
    TotalLayers,
    SemanticValues,
    FloatBytes,
    ResidentBytes,
}
const LIMITS: [SlopedLimit; 10] = [
    SlopedLimit::Requests,
    SlopedLimit::ReturnedValues,
    SlopedLimit::CacheLookups,
    SlopedLimit::CacheFills,
    SlopedLimit::PlanarRequests,
    SlopedLimit::BaseLayers,
    SlopedLimit::TotalLayers,
    SlopedLimit::SemanticValues,
    SlopedLimit::FloatBytes,
    SlopedLimit::ResidentBytes,
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlopedStage {
    Idle,
    Gradient,
    OffsetInput,
    DepthAdd,
    JaggedInput,
    JaggedAdd,
    FactorInput,
    Product,
    Quarter,
    TimesFour,
    BaseInput,
    BaseAdd,
    Copy,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeSlopedError {
    Context,
    Frame(NormalCornerError),
    InvalidLimit(SlopedLimit),
    Budget(SlopedLimit),
    Binding(DensityError),
    BindingAccounting(CornerCoordinateError),
    Planar(PlanarTerrainError),
    Base(Base3dCornerError),
    Scope,
    NonFinite { stage: SlopedStage, index: usize },
    AllocationCapacity,
    ArithmeticOverflow,
    FailedCarrier,
}
impl NativeSlopedError {
    pub fn limit(self) -> Option<SlopedLimit> {
        match self {
            Self::InvalidLimit(l) | Self::Budget(l) => Some(l),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSlopedMemory {
    pub existing_owner: usize,
    pub private_metadata_upper: usize,
    pub cold_staging: usize,
    pub inner_residual_charge: usize,
    pub child_phase: usize,
    pub base_phase: usize,
    pub hit_phase: usize,
    pub logical_resident_upper: usize,
}
impl NativeSlopedMemory {
    pub fn normal_overworld() -> Result<Self, NativeSlopedError> {
        use core::mem::size_of;
        let inner = PlanarTerrainMemory::normal_overworld().map_err(NativeSlopedError::Planar)?;
        let prefix = inner
            .private_metadata_upper
            .checked_sub(size_of::<BoundNormalPlanarTerrainInputs<'_>>())
            .ok_or(NativeSlopedError::ArithmeticOverflow)?;
        let h = [
            prefix,
            size_of::<BoundNormalNativeSlopedCheese<'_>>(),
            size_of::<Vec<f32>>(),
            size_of::<[NativeSlopedCheeseVolume; 2]>(),
            size_of::<CanonicalBuffer>(),
            size_of::<[Vec<f32>; 3]>(),
        ]
        .into_iter()
        .try_fold(0_usize, |a, b| a.checked_add(b))
        .ok_or(NativeSlopedError::ArithmeticOverflow)?;
        let residual = 900_usize
            .checked_add(3 * NB)
            .ok_or(NativeSlopedError::ArithmeticOverflow)?;
        let child = inner
            .float_payload_upper
            .checked_add(2 * NB)
            .and_then(|v| v.checked_add(inner.coefficient_scratch))
            .ok_or(NativeSlopedError::ArithmeticOverflow)?;
        let base = residual
            .checked_add(5 * NB)
            .ok_or(NativeSlopedError::ArithmeticOverflow)?;
        let hit = residual
            .checked_add(3 * NB)
            .ok_or(NativeSlopedError::ArithmeticOverflow)?;
        let resident = inner
            .existing_owner
            .checked_add(h)
            .and_then(|v| v.checked_add(inner.cold_staging.max(child).max(base).max(hit)))
            .ok_or(NativeSlopedError::ArithmeticOverflow)?;
        Ok(Self {
            existing_owner: inner.existing_owner,
            private_metadata_upper: h,
            cold_staging: inner.cold_staging,
            inner_residual_charge: residual,
            child_phase: child,
            base_phase: base,
            hit_phase: hit,
            logical_resident_upper: resident,
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSlopedLimits {
    pub maximum_requests: usize,
    pub maximum_returned_values: usize,
    pub maximum_cache_lookups: usize,
    pub maximum_cache_fills: usize,
    pub maximum_planar_requests: usize,
    pub maximum_base_layer_samples: usize,
    pub maximum_total_layer_reservation: usize,
    pub maximum_semantic_values: usize,
    pub maximum_charged_float_bytes: usize,
    pub maximum_logical_resident_bytes: usize,
}
impl NativeSlopedLimits {
    pub fn maximum() -> Result<Self, NativeSlopedError> {
        Ok(Self::hard(NativeSlopedMemory::normal_overworld()?))
    }
    fn hard(m: NativeSlopedMemory) -> Self {
        Self {
            maximum_requests: 2,
            maximum_returned_values: 2 * N,
            maximum_cache_lookups: 2,
            maximum_cache_fills: 1,
            maximum_planar_requests: 3,
            maximum_base_layer_samples: 49000,
            maximum_total_layer_reservation: 50900,
            maximum_semantic_values: 9 * N,
            maximum_charged_float_bytes: 40100,
            maximum_logical_resident_bytes: m.logical_resident_upper,
        }
    }
    fn values(self) -> [usize; 10] {
        [
            self.maximum_requests,
            self.maximum_returned_values,
            self.maximum_cache_lookups,
            self.maximum_cache_fills,
            self.maximum_planar_requests,
            self.maximum_base_layer_samples,
            self.maximum_total_layer_reservation,
            self.maximum_semantic_values,
            self.maximum_charged_float_bytes,
            self.maximum_logical_resident_bytes,
        ]
    }
}
pub(crate) fn preflight(
    position: ChunkPos,
    context: PlanarTerrainContext,
    limits: NativeSlopedLimits,
) -> Result<NativeSlopedMemory, NativeSlopedError> {
    if context != PlanarTerrainContext::UnblendedCacheEnabled {
        return Err(NativeSlopedError::Context);
    }
    CornerFrame::main(position).map_err(NativeSlopedError::Frame)?;
    let memory = NativeSlopedMemory::normal_overworld()?;
    let minimum = [
        1,
        N,
        1,
        1,
        3,
        49000,
        50900,
        8 * N,
        40100,
        memory.logical_resident_upper,
    ];
    for (index, (value, hard)) in limits
        .values()
        .into_iter()
        .zip(NativeSlopedLimits::hard(memory).values())
        .enumerate()
    {
        if value < minimum[index] || value > hard {
            return Err(NativeSlopedError::InvalidLimit(LIMITS[index]));
        }
    }
    Ok(memory)
}
#[derive(Debug)]
pub struct NativeSlopedCheeseVolume {
    seed: i64,
    position: ChunkPos,
    frame: CornerFrame,
    values: Vec<f32>,
}
impl NativeSlopedCheeseVolume {
    pub const fn phase() -> &'static str {
        "ironleaf:overworld/native_unblended_sloped_cheese_pre_caves"
    }
    pub fn seed(&self) -> i64 {
        self.seed
    }
    pub fn position(&self) -> ChunkPos {
        self.position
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlopedWorkProvenance {
    CanonicalNativeComposite,
    SyntheticOperators,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlopedInputWork {
    pub provenance: SlopedWorkProvenance,
    pub planar: Option<PlanarTerrainWork>,
    pub base: Option<Base3dCornerWork>,
    pub canonical_layer_points: usize,
    pub synthetic_modeled_layer_points: usize,
    pub source_bound_vector_attempts: usize,
    pub failed_base_layer_upper: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSlopedWork {
    pub attempted_requests: usize,
    pub admitted_requests: usize,
    pub completed_requests: usize,
    pub cache_lookups: usize,
    pub cache_hits: usize,
    pub cache_fill_attempts: usize,
    pub cache_fills: usize,
    pub copied_values: usize,
    pub returned_values: usize,
    pub gradient_computes: usize,
    pub gradient_writes: usize,
    pub operator_values: [usize; 6],
    pub planar_requests: usize,
    pub base_requests: usize,
    pub layer_reservation: usize,
    pub semantic_reservation: usize,
    pub semantic_charges: usize,
    pub own_vector_attempts: usize,
    pub charged_float_peak: usize,
    pub active_stage: SlopedStage,
    pub failed_stage_remaining_upper: usize,
    pub inputs: SlopedInputWork,
}
#[cfg(test)]
fn empty_inputs(provenance: SlopedWorkProvenance) -> SlopedInputWork {
    SlopedInputWork {
        provenance,
        planar: None,
        base: None,
        canonical_layer_points: 0,
        synthetic_modeled_layer_points: 0,
        source_bound_vector_attempts: 0,
        failed_base_layer_upper: 0,
    }
}
impl NativeSlopedWork {
    fn new(inputs: SlopedInputWork) -> Self {
        Self {
            attempted_requests: 0,
            admitted_requests: 0,
            completed_requests: 0,
            cache_lookups: 0,
            cache_hits: 0,
            cache_fill_attempts: 0,
            cache_fills: 0,
            copied_values: 0,
            returned_values: 0,
            gradient_computes: 0,
            gradient_writes: 0,
            operator_values: [0; 6],
            planar_requests: 0,
            base_requests: 0,
            layer_reservation: 0,
            semantic_reservation: 0,
            semantic_charges: 0,
            own_vector_attempts: 0,
            charged_float_peak: 0,
            active_stage: SlopedStage::Idle,
            failed_stage_remaining_upper: 0,
            inputs,
        }
    }
    pub fn source_bound_vector_attempts(&self) -> usize {
        self.own_vector_attempts + self.inputs.source_bound_vector_attempts
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    Offset,
    Jaggedness,
    Factor,
    Base,
}
trait Source {
    type Buffer;
    fn seed(&self) -> i64;
    fn position(&self) -> ChunkPos;
    fn admit(&self) -> Result<(), NativeSlopedError>;
    fn field(&mut self, input: Input) -> Result<Self::Buffer, NativeSlopedError>;
    fn values(buffer: &Self::Buffer) -> &[f32];
    fn valid(&self, buffer: &Self::Buffer, input: Input) -> bool;
    fn report(&self) -> SlopedInputWork;
    fn event(&mut self, stage: SlopedStage, bits: u32) -> Result<(), NativeSlopedError>;
}
enum CanonicalBuffer {
    Planar(NormalSlicedTerrainVolume),
    Base(Base3dCornerVolume),
}
struct CanonicalSource<'a> {
    planar: BoundNormalPlanarTerrainInputs<'a>,
    base: &'a NormalOverworldBase3d,
    base_work: Option<Base3dCornerWork>,
    failed_base: usize,
}
impl Source for CanonicalSource<'_> {
    type Buffer = CanonicalBuffer;
    fn seed(&self) -> i64 {
        self.planar.seed()
    }
    fn position(&self) -> ChunkPos {
        self.planar.position()
    }
    fn admit(&self) -> Result<(), NativeSlopedError> {
        if self.base.seed() != self.seed()
            || self.planar.failed()
            || self.planar.work().attempted_requests != 0
        {
            return Err(NativeSlopedError::Scope);
        }
        Ok(())
    }
    fn field(&mut self, input: Input) -> Result<CanonicalBuffer, NativeSlopedError> {
        if input == Input::Base {
            self.failed_base = 49000;
            let result = self
                .base
                .sample_normal_corners(
                    self.position(),
                    Base3dCornerLimits {
                        maximum_output_values: N,
                        maximum_layer_samples: 49000,
                        maximum_live_f32_payload_bytes: 3 * NB,
                    },
                )
                .map_err(NativeSlopedError::Base)?;
            if result.work()
                != (Base3dCornerWork {
                    output_values: N,
                    layer_samples: 49000,
                    parameter_sets: 40,
                    peak_f32_payload_bytes: 3 * NB,
                })
            {
                return Err(NativeSlopedError::Scope);
            }
            self.base_work = Some(result.work());
            self.failed_base = 0;
            Ok(CanonicalBuffer::Base(result))
        } else {
            let field = match input {
                Input::Offset => PlanarTerrainField::Offset,
                Input::Jaggedness => PlanarTerrainField::Jaggedness,
                Input::Factor => PlanarTerrainField::Factor,
                Input::Base => return Err(NativeSlopedError::Scope),
            };
            self.planar
                .fill_main(field)
                .map(CanonicalBuffer::Planar)
                .map_err(NativeSlopedError::Planar)
        }
    }
    fn values(buffer: &CanonicalBuffer) -> &[f32] {
        match buffer {
            CanonicalBuffer::Planar(v) => v.values(),
            CanonicalBuffer::Base(v) => v.values(),
        }
    }
    fn valid(&self, buffer: &CanonicalBuffer, input: Input) -> bool {
        let Ok(frame) = CornerFrame::main(self.position()) else {
            return false;
        };
        match buffer {
            CanonicalBuffer::Planar(v) => {
                v.seed() == self.seed()
                    && v.position() == self.position()
                    && v.origin() == frame.origin
                    && v.sizes() == frame.sizes
                    && v.steps() == [4, 8, 4]
                    && v.field()
                        == match input {
                            Input::Offset => PlanarTerrainField::Offset,
                            Input::Jaggedness => PlanarTerrainField::Jaggedness,
                            Input::Factor => PlanarTerrainField::Factor,
                            Input::Base => return false,
                        }
            }
            CanonicalBuffer::Base(v) => {
                input == Input::Base
                    && self.base.seed() == self.seed()
                    && v.position() == self.position()
                    && v.origin() == frame.origin
                    && v.sizes() == frame.sizes
                    && v.steps() == [4, 8, 4]
            }
        }
    }
    fn report(&self) -> SlopedInputWork {
        let p = self.planar.work();
        SlopedInputWork {
            provenance: SlopedWorkProvenance::CanonicalNativeComposite,
            planar: Some(p),
            base: self.base_work,
            canonical_layer_points: p.canonical_layer_points()
                + self.base_work.map_or(0, |b| b.layer_samples),
            synthetic_modeled_layer_points: 0,
            source_bound_vector_attempts: p.vector_allocation_attempts
                + if self.base_work.is_some() || self.failed_base != 0 {
                    3
                } else {
                    0
                },
            failed_base_layer_upper: self.failed_base,
        }
    }
    fn event(&mut self, _stage: SlopedStage, _bits: u32) -> Result<(), NativeSlopedError> {
        Ok(())
    }
}
struct Engine<S: Source> {
    source: S,
    frame: CornerFrame,
    limits: NativeSlopedLimits,
    memory: NativeSlopedMemory,
    cache: Option<Vec<f32>>,
    work: NativeSlopedWork,
    failed: bool,
}
impl<S: Source> Engine<S> {
    fn new(
        source: S,
        limits: NativeSlopedLimits,
        memory: NativeSlopedMemory,
    ) -> Result<Self, NativeSlopedError> {
        source.admit()?;
        let frame = CornerFrame::main(source.position()).map_err(NativeSlopedError::Frame)?;
        let work = NativeSlopedWork::new(source.report());
        Ok(Self {
            source,
            frame,
            limits,
            memory,
            cache: None,
            work,
            failed: false,
        })
    }
    fn allocate(&mut self) -> Result<Vec<f32>, NativeSlopedError> {
        if self.work.own_vector_attempts >= 3 {
            return Err(NativeSlopedError::Scope);
        }
        self.work.own_vector_attempts += 1;
        let mut values = Vec::new();
        values
            .try_reserve_exact(N)
            .map_err(|_| NativeSlopedError::AllocationCapacity)?;
        values.resize(N, 0.0);
        Ok(values)
    }
    fn peak(&mut self, bytes: usize) -> Result<(), NativeSlopedError> {
        if bytes > self.limits.maximum_charged_float_bytes {
            return Err(NativeSlopedError::Budget(SlopedLimit::FloatBytes));
        }
        self.work.charged_float_peak = self.work.charged_float_peak.max(bytes);
        Ok(())
    }
    fn charge(&mut self) -> Result<(), NativeSlopedError> {
        if self.work.semantic_charges + N > self.limits.maximum_semantic_values {
            return Err(NativeSlopedError::Budget(SlopedLimit::SemanticValues));
        }
        self.work.semantic_charges += N;
        Ok(())
    }
    fn gradient(&mut self, out: &mut [f32]) -> Result<(), NativeSlopedError> {
        self.work.active_stage = SlopedStage::Gradient;
        self.charge()?;
        let factor = (-1.5_f32 - 1.5_f32) / 384_f32;
        for y in 0..49 {
            let coordinate = self.frame.point(0, y, 0)[1];
            let relative = coordinate.clamp(-64, 320).wrapping_sub(-64);
            let scaled = relative as f32 * factor;
            let value = 1.5_f32 + scaled;
            self.work.gradient_computes += 1;
            for z in 0..5 {
                for x in 0..5 {
                    out[self.frame.index(x, y, z)] = value;
                    self.work.gradient_writes += 1;
                }
            }
        }
        self.source.event(SlopedStage::Gradient, out[0].to_bits())
    }
    fn operator(
        &mut self,
        stage: SlopedStage,
        out: &mut [f32],
        right: Option<&[f32]>,
    ) -> Result<(), NativeSlopedError> {
        self.work.active_stage = stage;
        self.work.failed_stage_remaining_upper = N;
        self.charge()?;
        let index = match stage {
            SlopedStage::DepthAdd => 0,
            SlopedStage::JaggedAdd => 1,
            SlopedStage::Product => 2,
            SlopedStage::Quarter => 3,
            SlopedStage::TimesFour => 4,
            SlopedStage::BaseAdd => 5,
            _ => return Err(NativeSlopedError::Scope),
        };
        if out.len() != N || right.is_some_and(|r| r.len() != N) {
            return Err(NativeSlopedError::Scope);
        }
        for (at, value) in out.iter_mut().enumerate() {
            let next = match stage {
                SlopedStage::DepthAdd | SlopedStage::JaggedAdd | SlopedStage::BaseAdd => {
                    *value + right.ok_or(NativeSlopedError::Scope)?[at]
                }
                SlopedStage::Product => *value * right.ok_or(NativeSlopedError::Scope)?[at],
                SlopedStage::Quarter => {
                    if *value > 0.0 {
                        *value
                    } else {
                        *value * 0.25_f32
                    }
                }
                SlopedStage::TimesFour => *value * 4.0_f32,
                _ => return Err(NativeSlopedError::Scope),
            };
            if !next.is_finite() {
                return Err(NativeSlopedError::NonFinite { stage, index: at });
            }
            *value = next;
            self.work.operator_values[index] += 1;
            self.work.failed_stage_remaining_upper -= 1;
        }
        self.source.event(stage, out[0].to_bits())
    }
    fn input(&mut self, input: Input, stage: SlopedStage) -> Result<S::Buffer, NativeSlopedError> {
        self.work.active_stage = stage;
        if input == Input::Base {
            if self.work.base_requests != 0 {
                return Err(NativeSlopedError::Scope);
            }
            self.work.base_requests += 1;
        } else {
            if self.work.planar_requests >= self.limits.maximum_planar_requests {
                return Err(NativeSlopedError::Budget(SlopedLimit::PlanarRequests));
            }
            self.work.planar_requests += 1;
        }
        self.source.event(stage, 0)?;
        let value = self.source.field(input)?;
        if !self.source.valid(&value, input) || S::values(&value).len() != N {
            return Err(NativeSlopedError::Scope);
        }
        Ok(value)
    }
    fn fill_cache(&mut self, out: &mut [f32]) -> Result<(), NativeSlopedError> {
        self.gradient(out)?;
        self.peak(self.memory.child_phase)?;
        for (input, read, operation) in [
            (
                Input::Offset,
                SlopedStage::OffsetInput,
                SlopedStage::DepthAdd,
            ),
            (
                Input::Jaggedness,
                SlopedStage::JaggedInput,
                SlopedStage::JaggedAdd,
            ),
            (
                Input::Factor,
                SlopedStage::FactorInput,
                SlopedStage::Product,
            ),
        ] {
            let value = self.input(input, read)?;
            self.operator(operation, out, Some(S::values(&value)))?;
            drop(value);
        }
        self.operator(SlopedStage::Quarter, out, None)?;
        self.operator(SlopedStage::TimesFour, out, None)?;
        self.peak(self.memory.base_phase)?;
        let base = self.input(Input::Base, SlopedStage::BaseInput)?;
        self.operator(SlopedStage::BaseAdd, out, Some(S::values(&base)))?;
        drop(base);
        let report = self.source.report();
        if report.canonical_layer_points + report.synthetic_modeled_layer_points
            > self.limits.maximum_total_layer_reservation
        {
            return Err(NativeSlopedError::Budget(SlopedLimit::TotalLayers));
        }
        if report
            .base
            .is_some_and(|b| b.layer_samples > self.limits.maximum_base_layer_samples)
        {
            return Err(NativeSlopedError::Budget(SlopedLimit::BaseLayers));
        }
        if report.planar.is_some_and(|p| {
            p.completed_requests != 3
                || p.vector_allocation_attempts > 39
                || p.cache_lookups > 21
                || p.cache_fills > 9
                || p.copied_cache_values > 525
        }) {
            return Err(NativeSlopedError::Scope);
        }
        if self.work.own_vector_attempts + report.source_bound_vector_attempts > 45 {
            return Err(NativeSlopedError::Scope);
        }
        Ok(())
    }
    fn fill_inner(&mut self) -> Result<NativeSlopedCheeseVolume, NativeSlopedError> {
        if self.work.admitted_requests >= self.limits.maximum_requests {
            return Err(NativeSlopedError::Budget(SlopedLimit::Requests));
        }
        if (self.work.admitted_requests + 1) * N > self.limits.maximum_returned_values {
            return Err(NativeSlopedError::Budget(SlopedLimit::ReturnedValues));
        }
        if self.work.cache_lookups >= self.limits.maximum_cache_lookups {
            return Err(NativeSlopedError::Budget(SlopedLimit::CacheLookups));
        }
        let reserve =
            self.work.semantic_reservation + N + if self.cache.is_none() { 7 * N } else { 0 };
        if reserve > self.limits.maximum_semantic_values {
            return Err(NativeSlopedError::Budget(SlopedLimit::SemanticValues));
        }
        self.work.semantic_reservation = reserve;
        self.work.admitted_requests += 1;
        self.work.cache_lookups += 1;
        self.peak(if self.cache.is_none() {
            2 * NB
        } else {
            self.memory.hit_phase
        })?;
        let mut output = self.allocate()?;
        if self.cache.is_none() {
            if self.work.cache_fill_attempts >= self.limits.maximum_cache_fills {
                return Err(NativeSlopedError::Budget(SlopedLimit::CacheFills));
            }
            self.work.cache_fill_attempts += 1;
            self.work.layer_reservation = 50900;
            let mut candidate = self.allocate()?;
            self.fill_cache(&mut candidate)?;
            self.cache = Some(candidate);
            self.work.cache_fills += 1;
        } else {
            self.work.cache_hits += 1;
            self.peak(self.memory.hit_phase)?;
        }
        self.work.active_stage = SlopedStage::Copy;
        self.charge()?;
        output.copy_from_slice(self.cache.as_ref().ok_or(NativeSlopedError::Scope)?);
        self.work.copied_values += N;
        self.source.event(SlopedStage::Copy, output[0].to_bits())?;
        self.work.completed_requests += 1;
        self.work.returned_values += N;
        Ok(NativeSlopedCheeseVolume {
            seed: self.source.seed(),
            position: self.source.position(),
            frame: self.frame,
            values: output,
        })
    }
    fn fill(&mut self) -> Result<NativeSlopedCheeseVolume, NativeSlopedError> {
        if self.failed {
            return Err(NativeSlopedError::FailedCarrier);
        }
        self.work.attempted_requests += 1;
        let result = self.fill_inner();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn snapshot(&self) -> NativeSlopedWork {
        let mut work = self.work;
        work.inputs = self.source.report();
        work
    }
}

/// Main-density cache retains the accepted nine planar cache identities.
pub struct BoundNormalNativeSlopedCheese<'a> {
    engine: Engine<CanonicalSource<'a>>,
}
impl<'a> BoundNormalNativeSlopedCheese<'a> {
    pub(crate) fn from_parts(
        planar: BoundNormalPlanarTerrainInputs<'a>,
        base: &'a NormalOverworldBase3d,
        limits: NativeSlopedLimits,
        memory: NativeSlopedMemory,
    ) -> Result<Self, NativeSlopedError> {
        Ok(Self {
            engine: Engine::new(
                CanonicalSource {
                    planar,
                    base,
                    base_work: None,
                    failed_base: 0,
                },
                limits,
                memory,
            )?,
        })
    }
    pub fn fill_main(&mut self) -> Result<NativeSlopedCheeseVolume, NativeSlopedError> {
        self.engine.fill()
    }
    pub fn work(&self) -> NativeSlopedWork {
        self.engine.snapshot()
    }
    pub fn binding_work(&self) -> CornerBindingWork {
        self.engine.source.planar.binding_work()
    }
    pub fn memory_plan(&self) -> NativeSlopedMemory {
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
}

// Forward only the two closed native cavern leaves; no state reference escapes.
impl BoundNormalNativeSlopedCheese<'_> {
    pub(crate) fn cavern_leaf(
        &mut self,
        which: crate::normal_native_cavern_density::CavernLeaf,
    ) -> Result<
        crate::normal_native_cavern_density::CanonicalCavernLeaf,
        crate::normal_native_cavern_density::NativeCavernError,
    > {
        if self.engine.failed {
            return Err(crate::normal_native_cavern_density::NativeCavernError::Scope);
        }
        self.engine.source.planar.cavern_leaf(which)
    }
}

// Closed consuming handoff. The first canonical fill already checked finiteness.
// No payload scan, allocation or copy is performed here.
impl<'a> BoundNormalNativeSlopedCheese<'a> {
    fn prepare_shared(&self) -> Result<(), NativeSlopedError> {
        let w = self.work();
        if self.failed()
            || self.engine.cache.as_ref().is_none_or(|v| v.len() != N)
            || w.attempted_requests != 1
            || w.admitted_requests != 1
            || w.completed_requests != 1
            || w.cache_lookups != 1
            || w.cache_fills != 1
            || w.cache_fill_attempts != 1
            || w.cache_hits != 0
            || w.copied_values != N
            || w.returned_values != N
            || w.gradient_computes != 49
            || w.gradient_writes != N
            || w.operator_values != [N; 6]
            || w.semantic_charges != 8 * N
            || w.inputs.canonical_layer_points > 50900
            || w.inputs.synthetic_modeled_layer_points != 0
            || w.source_bound_vector_attempts() > 44
        {
            return Err(NativeSlopedError::Scope);
        }
        Ok(())
    }
    // The slot retains Cold and its failure history through every fallible check.
    // Only this closed helper can invoke the private infallible consuming move.
    pub(crate) fn handoff_shared(
        slot: &mut Option<Self>,
    ) -> Result<SharedSlopedCache<'a>, NativeSlopedError> {
        slot.as_ref()
            .ok_or(NativeSlopedError::Scope)?
            .prepare_shared()?;
        let Some(inner) = slot.take() else {
            return Err(NativeSlopedError::Scope);
        };
        Ok(inner.into_shared())
    }
    fn into_shared(mut self) -> SharedSlopedCache<'a> {
        self.engine.work = self.work();
        let before = self.engine.cache.as_ref().map(|v| v.as_ptr());
        let Self { engine } = self;
        let same = before.is_some() && before == engine.cache.as_ref().map(|v| v.as_ptr());
        SharedSlopedCache {
            engine,
            work: crate::normal_native_caves_context::NativeCavesCacheWork {
                handoffs: 1,
                moved_values: N,
                cache_identity_preserved: same,
                ..Default::default()
            },
            failed: false,
        }
    }
}

pub(crate) struct SharedSlopedCache<'a> {
    engine: Engine<CanonicalSource<'a>>,
    work: crate::normal_native_caves_context::NativeCavesCacheWork,
    failed: bool,
}
impl SharedSlopedCache<'_> {
    pub(crate) fn seed(&self) -> i64 {
        self.engine.source.seed()
    }
    pub(crate) fn position(&self) -> ChunkPos {
        self.engine.source.position()
    }
    pub(crate) fn legacy(&self) -> NativeSlopedWork {
        self.engine.work
    }
    pub(crate) fn work(&self) -> crate::normal_native_caves_context::NativeCavesCacheWork {
        self.work
    }
    pub(crate) fn binding_work(&self) -> CornerBindingWork {
        self.engine.source.planar.binding_work()
    }
    pub(crate) fn copy(&mut self) -> Result<NativeSlopedCheeseVolume, NativeSlopedError> {
        if self.failed {
            return Err(NativeSlopedError::FailedCarrier);
        }
        self.work.attempted_copies += 1;
        let result = self.copy_inner();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn copy_inner(&mut self) -> Result<NativeSlopedCheeseVolume, NativeSlopedError> {
        if self.work.cache_lookups >= 2 || !self.work.cache_identity_preserved {
            return Err(NativeSlopedError::Scope);
        }
        self.work.cache_lookups += 1;
        self.work.vector_attempts += 1;
        let mut output = Vec::new();
        output
            .try_reserve_exact(N)
            .map_err(|_| NativeSlopedError::AllocationCapacity)?;
        output.resize(N, 0.0);
        self.work.cache_hits += 1;
        output.copy_from_slice(self.engine.cache.as_ref().ok_or(NativeSlopedError::Scope)?);
        self.work.copied_values += N;
        self.work.completed_copies += 1;
        Ok(NativeSlopedCheeseVolume {
            seed: self.seed(),
            position: self.position(),
            frame: self.engine.frame,
            values: output,
        })
    }
    pub(crate) fn cavern_leaf(
        &mut self,
        which: crate::normal_native_cavern_density::CavernLeaf,
    ) -> Result<
        crate::normal_native_cavern_density::CanonicalCavernLeaf,
        crate::normal_native_cavern_density::NativeCavernError,
    > {
        if self.failed {
            return Err(crate::normal_native_cavern_density::NativeCavernError::Scope);
        }
        self.engine.source.planar.cavern_leaf(which)
    }
}

impl SharedSlopedCache<'_> {
    pub(crate) fn roughness_leaf(
        &mut self,
        which: crate::normal_native_spaghetti_roughness::RoughnessLeaf,
    ) -> Result<
        crate::normal_native_spaghetti_roughness::CanonicalRoughnessLeaf,
        crate::normal_native_spaghetti_roughness::NativeRoughnessError,
    > {
        if self.failed {
            return Err(crate::normal_native_spaghetti_roughness::NativeRoughnessError::Scope);
        }
        self.engine.source.planar.roughness_leaf(which)
    }
}

impl SharedSlopedCache<'_> {
    pub(crate) fn spaghetti3d_leaf(
        &mut self,
        which: crate::normal_native_spaghetti3d::Spaghetti3dLeaf,
    ) -> Result<
        crate::normal_native_spaghetti3d::CanonicalSpaghetti3dLeaf,
        crate::normal_native_spaghetti3d::NativeSpaghetti3dError,
    > {
        if self.failed {
            return Err(crate::normal_native_spaghetti3d::NativeSpaghetti3dError::Scope);
        }
        self.engine.source.planar.spaghetti3d_leaf(which)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Event {
        stage: u16,
        padding: u16,
        bits: u32,
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Fault {
        None,
        Factor,
        Base,
        NonFinite,
        Scope,
    }
    struct Buffer {
        seed: i64,
        position: ChunkPos,
        input: Input,
        values: Vec<f32>,
    }
    struct Fake {
        tiny: bool,
        fault: Fault,
        events: Vec<Event>,
        calls: [usize; 4],
        allocations: usize,
        failed_base: usize,
    }
    impl Source for Fake {
        type Buffer = Buffer;
        fn seed(&self) -> i64 {
            0
        }
        fn position(&self) -> ChunkPos {
            ChunkPos { x: -1, z: -1 }
        }
        fn admit(&self) -> Result<(), NativeSlopedError> {
            Ok(())
        }
        fn field(&mut self, input: Input) -> Result<Buffer, NativeSlopedError> {
            self.calls[input as usize] += 1;
            if input == Input::Factor && self.fault == Fault::Factor {
                return Err(NativeSlopedError::Scope);
            }
            if input == Input::Base {
                self.failed_base = 49000;
                if self.fault == Fault::Base {
                    return Err(NativeSlopedError::Scope);
                }
            }
            self.allocations += 1;
            let mut values = Vec::new();
            values
                .try_reserve_exact(N)
                .map_err(|_| NativeSlopedError::AllocationCapacity)?;
            for at in 0..N {
                let v = match input {
                    Input::Offset => -(1.5_f32 - (at % 49) as f32 / 16.0_f32),
                    Input::Jaggedness => {
                        if self.tiny {
                            -f32::from_bits(1)
                        } else {
                            0.0
                        }
                    }
                    Input::Factor => {
                        if self.tiny {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    Input::Base => -0.0,
                };
                values.push(v);
            }
            if self.fault == Fault::NonFinite && input == Input::Jaggedness {
                values[0] = f32::NAN;
            }
            if input == Input::Base {
                self.failed_base = 0;
            }
            Ok(Buffer {
                seed: if self.fault == Fault::Scope { 1 } else { 0 },
                position: self.position(),
                input,
                values,
            })
        }
        fn values(b: &Buffer) -> &[f32] {
            &b.values
        }
        fn valid(&self, b: &Buffer, input: Input) -> bool {
            b.seed == self.seed() && b.position == self.position() && b.input == input
        }
        fn report(&self) -> SlopedInputWork {
            let mut r = empty_inputs(SlopedWorkProvenance::SyntheticOperators);
            r.synthetic_modeled_layer_points =
                if self.calls[..3].iter().all(|&n| n == 1) && self.fault != Fault::Factor {
                    1900
                } else {
                    0
                };
            if self.calls[3] != 0 && self.fault != Fault::Base {
                r.synthetic_modeled_layer_points += 49000;
            }
            r.source_bound_vector_attempts = self.allocations;
            r.failed_base_layer_upper = self.failed_base;
            r
        }
        fn event(&mut self, stage: SlopedStage, bits: u32) -> Result<(), NativeSlopedError> {
            if self.events.len() >= 64 {
                return Err(NativeSlopedError::Scope);
            }
            self.events.push(Event {
                stage: stage as u16,
                padding: 0,
                bits,
            });
            Ok(())
        }
    }
    fn fixture(
        limits: NativeSlopedLimits,
        tiny: bool,
        fault: Fault,
        run: impl FnOnce(&mut Engine<Fake>) -> Result<(), NativeSlopedError>,
    ) -> Result<(), NativeSlopedError> {
        let pos = ChunkPos { x: -1, z: -1 };
        let memory = preflight(pos, PlanarTerrainContext::UnblendedCacheEnabled, limits)?;
        let auxiliary = core::mem::size_of::<Engine<Fake>>()
            + memory.private_metadata_upper
            + 7 * NB
            + 64 * core::mem::size_of::<Event>()
            + core::mem::size_of::<[NativeSlopedCheeseVolume; 2]>()
            + 3 * core::mem::size_of::<Vec<u64>>()
            + 4 * core::mem::size_of::<u64>()
            + 4 * core::mem::size_of::<NativeSlopedWork>()
            + 12 * core::mem::size_of::<u16>();
        if core::mem::size_of::<Event>() != 8 || auxiliary > 128 * 1024 {
            return Err(NativeSlopedError::Scope);
        }
        let mut events = Vec::new();
        events
            .try_reserve_exact(64)
            .map_err(|_| NativeSlopedError::AllocationCapacity)?;
        let source = Fake {
            tiny,
            fault,
            events,
            calls: [0; 4],
            allocations: 0,
            failed_base: 0,
        };
        let mut engine = Engine::new(source, limits, memory)?;
        run(&mut engine)
    }
    fn hash(v: &NativeSlopedCheeseVolume) -> u64 {
        v.values().iter().fold(0_u64, |a, b| {
            a.wrapping_mul(31).wrapping_add(u64::from(b.to_bits()))
        })
    }
    #[test]
    fn normal_native_sloped_cheese_eager_order_and_numeric_bits() -> Result<(), NativeSlopedError> {
        for tiny in [false, true] {
            fixture(
                NativeSlopedLimits::maximum()?,
                tiny,
                Fault::None,
                |engine| {
                    let first = engine.fill()?;
                    assert!(first.values().iter().all(|v| v.to_bits() == 0x80000000));
                    let stages: Vec<_> = engine.source.events.iter().map(|e| e.stage).collect();
                    let expected = [
                        SlopedStage::Gradient,
                        SlopedStage::OffsetInput,
                        SlopedStage::DepthAdd,
                        SlopedStage::JaggedInput,
                        SlopedStage::JaggedAdd,
                        SlopedStage::FactorInput,
                        SlopedStage::Product,
                        SlopedStage::Quarter,
                        SlopedStage::TimesFour,
                        SlopedStage::BaseInput,
                        SlopedStage::BaseAdd,
                        SlopedStage::Copy,
                    ];
                    assert_eq!(stages, expected.map(|s| s as u16));
                    for stage in [
                        SlopedStage::Product,
                        SlopedStage::Quarter,
                        SlopedStage::TimesFour,
                    ] {
                        let event = engine
                            .source
                            .events
                            .iter()
                            .find(|e| e.stage == stage as u16)
                            .ok_or(NativeSlopedError::Scope)?;
                        assert_eq!(
                            event.bits,
                            if tiny && stage == SlopedStage::Product {
                                0x80000001
                            } else {
                                0x80000000
                            }
                        );
                        assert_eq!(event.padding, 0);
                    }
                    assert_eq!(engine.source.calls, [1; 4]);
                    let before = engine.snapshot();
                    let old = hash(&first);
                    let second = engine.fill()?;
                    assert_eq!(hash(&first), old);
                    assert_eq!(hash(&second), old);
                    assert_ne!(first.values().as_ptr(), second.values().as_ptr());
                    let after = engine.snapshot();
                    assert_eq!(before.inputs, after.inputs);
                    assert_eq!(before.operator_values, after.operator_values);
                    assert_eq!(after.cache_hits, 1);
                    assert_eq!(
                        (
                            after.cache_fills,
                            after.cache_lookups,
                            after.copied_values,
                            after.returned_values
                        ),
                        (1, 2, 2450, 2450)
                    );
                    assert_eq!(
                        (
                            after.gradient_computes,
                            after.gradient_writes,
                            after.operator_values
                        ),
                        (49, 1225, [1225; 6])
                    );
                    assert_eq!(after.semantic_charges, 11025);
                    assert_eq!(
                        after.inputs.provenance,
                        SlopedWorkProvenance::SyntheticOperators
                    );
                    assert_eq!(after.inputs.canonical_layer_points, 0);
                    assert_eq!(after.inputs.synthetic_modeled_layer_points, 50900);
                    assert!(after.source_bound_vector_attempts() <= 45);
                    assert!(after.charged_float_peak <= 40100);
                    Ok(())
                },
            )?;
        }
        Ok(())
    }
    fn cap(limits: &mut NativeSlopedLimits, index: usize, value: usize) {
        match index {
            0 => limits.maximum_requests = value,
            1 => limits.maximum_returned_values = value,
            2 => limits.maximum_cache_lookups = value,
            3 => limits.maximum_cache_fills = value,
            4 => limits.maximum_planar_requests = value,
            5 => limits.maximum_base_layer_samples = value,
            6 => limits.maximum_total_layer_reservation = value,
            7 => limits.maximum_semantic_values = value,
            8 => limits.maximum_charged_float_bytes = value,
            _ => limits.maximum_logical_resident_bytes = value,
        }
    }
    #[test]
    fn normal_native_sloped_cheese_limits_failure_and_cache_custody()
    -> Result<(), NativeSlopedError> {
        let maximum = NativeSlopedLimits::maximum()?;
        fixture(maximum, false, Fault::None, |e| {
            let _a = e.fill()?;
            let _b = e.fill()?;
            assert_eq!(e.snapshot().completed_requests, 2);
            Ok(())
        })?;
        for (index, &limit) in LIMITS.iter().enumerate() {
            for value in [0, maximum.values()[index] - 1] {
                let mut limits = maximum;
                cap(&mut limits, index, value);
                let result = fixture(limits, false, Fault::None, |e| {
                    let mut outputs = Vec::with_capacity(2);
                    let mut error = None;
                    for _ in 0..2 {
                        match e.fill() {
                            Ok(v) => outputs.push(v),
                            Err(f) => {
                                error = Some(f);
                                break;
                            }
                        }
                    }
                    let error = error.ok_or(NativeSlopedError::Scope)?;
                    assert_eq!(error.limit(), Some(limit));
                    let before = e.snapshot();
                    let calls = e.source.calls;
                    assert!(e.failed);
                    assert_eq!(e.fill().err(), Some(NativeSlopedError::FailedCarrier));
                    assert_eq!(e.snapshot(), before);
                    assert_eq!(e.source.calls, calls);
                    assert!(
                        outputs
                            .iter()
                            .all(|v| v.values().iter().all(|x| x.to_bits() == 0x80000000))
                    );
                    Ok(())
                });
                if let Err(error) = result {
                    assert_eq!(error.limit(), Some(limit));
                }
            }
        }
        for fault in [Fault::Factor, Fault::Base, Fault::NonFinite, Fault::Scope] {
            fixture(maximum, false, fault, |e| {
                let error = e.fill().err().ok_or(NativeSlopedError::Scope)?;
                assert_eq!(
                    error,
                    if fault == Fault::NonFinite {
                        NativeSlopedError::NonFinite {
                            stage: SlopedStage::JaggedAdd,
                            index: 0,
                        }
                    } else {
                        NativeSlopedError::Scope
                    }
                );
                if fault == Fault::Factor {
                    assert_eq!(e.source.calls[2], 1);
                }
                if fault == Fault::Base {
                    assert_eq!(e.source.calls, [1; 4]);
                    assert_eq!(e.source.failed_base, 49000);
                }
                assert!(e.cache.is_none());
                assert_eq!(e.snapshot().completed_requests, 0);
                let before = e.snapshot();
                let events = e.source.events.len();
                assert_eq!(e.fill().err(), Some(NativeSlopedError::FailedCarrier));
                assert_eq!(e.snapshot(), before);
                assert_eq!(e.source.events.len(), events);
                Ok(())
            })?;
        }
        fixture(maximum, true, Fault::None, |e| {
            let first = e.fill()?;
            let old = hash(&first);
            let before = e.snapshot();
            let second = e.fill()?;
            assert_eq!(hash(&second), old);
            assert_eq!(e.snapshot().inputs, before.inputs);
            assert_eq!(
                e.fill().err(),
                Some(NativeSlopedError::Budget(SlopedLimit::Requests))
            );
            let stopped = e.snapshot();
            let calls = e.source.calls;
            assert_eq!(e.fill().err(), Some(NativeSlopedError::FailedCarrier));
            assert_eq!(e.snapshot(), stopped);
            assert_eq!(e.source.calls, calls);
            assert_eq!(hash(&first), old);
            Ok(())
        })?;
        Ok(())
    }
}
