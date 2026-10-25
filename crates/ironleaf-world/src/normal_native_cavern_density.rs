//! Original native base-cave-density subtree, before cave subtractions/slides.
use crate::{
    normal_corner_coordinates::CornerBindingWork,
    normal_corner_volume::{
        CornerFrame, NormalCornerError, NormalCornerLimits, NormalCornerWork, NormalNoiseLattice,
    },
    normal_native_sloped_cheese::{
        BoundNormalNativeSlopedCheese, NativeSlopedCheeseVolume, NativeSlopedError,
        NativeSlopedMemory, NativeSlopedWork,
    },
    normal_planar_terrain::PlanarTerrainContext,
    world_random_state::StateError,
};
use core::mem::size_of;
use ironleaf_model::ChunkPos;
const N: usize = 1225;
const NB: usize = 4900;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CavernLimit {
    Requests,
    ReturnedValues,
    LeafCalls,
    SlopedCalls,
    LeafLayers,
    TotalLayers,
    Operators,
    Semantics,
    Vectors,
    FloatBytes,
    MetadataBytes,
    ResidentBytes,
}
const LIMITS: [CavernLimit; 12] = [
    CavernLimit::Requests,
    CavernLimit::ReturnedValues,
    CavernLimit::LeafCalls,
    CavernLimit::SlopedCalls,
    CavernLimit::LeafLayers,
    CavernLimit::TotalLayers,
    CavernLimit::Operators,
    CavernLimit::Semantics,
    CavernLimit::Vectors,
    CavernLimit::FloatBytes,
    CavernLimit::MetadataBytes,
    CavernLimit::ResidentBytes,
];
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CavernStage {
    #[default]
    Idle,
    LayerInput,
    LayerCopy,
    Square,
    TimesFour,
    CheeseInput,
    CheeseCopy,
    CheeseBias,
    CheeseClamp,
    SlopedInput,
    SlopedScale,
    SlopedBias,
    SlopedClamp,
    CheeseAdd,
    RootAdd,
    Complete,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeCavernError {
    Context,
    Frame(NormalCornerError),
    Sloped(NativeSlopedError),
    State(StateError),
    Native(NormalCornerError),
    InvalidLimit(CavernLimit),
    Budget(CavernLimit),
    Scope,
    NonFinite { stage: CavernStage, index: usize },
    AllocationCapacity,
    ArithmeticOverflow,
    FailedCarrier,
}
impl NativeCavernError {
    pub fn limit(self) -> Option<CavernLimit> {
        match self {
            Self::InvalidLimit(v) | Self::Budget(v) => Some(v),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeCavernMemory {
    pub existing_owner: usize,
    pub private_metadata_upper: usize,
    pub cold_staging: usize,
    pub nested_float_upper: usize,
    pub outer_float_upper: usize,
    pub logical_resident_upper: usize,
}
impl NativeCavernMemory {
    pub fn normal_overworld() -> Result<Self, NativeCavernError> {
        let old = NativeSlopedMemory::normal_overworld().map_err(NativeCavernError::Sloped)?;
        let prefix = old
            .private_metadata_upper
            .checked_sub(size_of::<BoundNormalNativeSlopedCheese<'_>>())
            .ok_or(NativeCavernError::ArithmeticOverflow)?;
        let h = [
            prefix,
            size_of::<BoundNormalNativeCavernDensity<'_>>(),
            size_of::<[NativeCavernDensityVolume; 2]>(),
            size_of::<[Vec<f32>; 2]>(),
            size_of::<NormalNoiseLattice>(),
            size_of::<NativeSlopedCheeseVolume>(),
            size_of::<[CanonicalCavernLeaf; 2]>(),
        ]
        .into_iter()
        .try_fold(0_usize, |a, b| a.checked_add(b))
        .ok_or(NativeCavernError::ArithmeticOverflow)?;
        if h > 32768 {
            #[cfg(test)]
            eprintln!("cavern guard=memory-H actual={h} max=32768");
            return Err(NativeCavernError::Scope);
        }
        let float = 40100_usize
            .checked_add(5 * NB)
            .and_then(|v| v.checked_add(1280))
            .ok_or(NativeCavernError::ArithmeticOverflow)?;
        let expected_owner = 654304_usize
            .checked_add(if cfg!(test) {
                size_of::<[[f32; 2]; 7]>()
            } else {
                0
            })
            .ok_or(NativeCavernError::ArithmeticOverflow)?;
        if old.existing_owner != expected_owner
            || old.base_phase != 40100
            || old.cold_staging != 36608
            || float != 65880
        {
            #[cfg(test)]
            eprintln!(
                "cavern guard=memory-profile owner={} expected={expected_owner} base={} expected=40100 cold={} expected=36608 float={float} expected=65880",
                old.existing_owner, old.base_phase, old.cold_staging
            );
            return Err(NativeCavernError::Scope);
        }
        let resident = old
            .existing_owner
            .checked_add(h)
            .and_then(|v| v.checked_add(old.cold_staging.max(float)))
            .ok_or(NativeCavernError::ArithmeticOverflow)?;
        if resident > 752952 {
            #[cfg(test)]
            eprintln!("cavern guard=memory-R actual={resident} max=752952");
            return Err(NativeCavernError::Scope);
        }
        Ok(Self {
            existing_owner: old.existing_owner,
            private_metadata_upper: h,
            cold_staging: old.cold_staging,
            nested_float_upper: 40100,
            outer_float_upper: float,
            logical_resident_upper: resident,
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeCavernLimits {
    pub maximum_requests: usize,
    pub maximum_returned_values: usize,
    pub maximum_leaf_calls: usize,
    pub maximum_sloped_calls: usize,
    pub maximum_leaf_layer_samples: usize,
    pub maximum_total_layer_reservation: usize,
    pub maximum_operator_values: usize,
    pub maximum_semantic_values: usize,
    pub maximum_vector_attempts: usize,
    pub maximum_charged_float_bytes: usize,
    pub maximum_private_metadata_bytes: usize,
    pub maximum_logical_resident_bytes: usize,
}
impl NativeCavernLimits {
    fn hard(m: NativeCavernMemory) -> Self {
        Self {
            maximum_requests: 2,
            maximum_returned_values: 2 * N,
            maximum_leaf_calls: 4,
            maximum_sloped_calls: 2,
            maximum_leaf_layer_samples: 39200,
            maximum_total_layer_reservation: 90100,
            maximum_operator_values: 18 * N,
            maximum_semantic_values: 22 * N,
            maximum_vector_attempts: 55,
            maximum_charged_float_bytes: 65880,
            maximum_private_metadata_bytes: m.private_metadata_upper,
            maximum_logical_resident_bytes: m.logical_resident_upper,
        }
    }
    pub fn maximum() -> Result<Self, NativeCavernError> {
        Ok(Self::hard(NativeCavernMemory::normal_overworld()?))
    }
    fn values(self) -> [usize; 12] {
        [
            self.maximum_requests,
            self.maximum_returned_values,
            self.maximum_leaf_calls,
            self.maximum_sloped_calls,
            self.maximum_leaf_layer_samples,
            self.maximum_total_layer_reservation,
            self.maximum_operator_values,
            self.maximum_semantic_values,
            self.maximum_vector_attempts,
            self.maximum_charged_float_bytes,
            self.maximum_private_metadata_bytes,
            self.maximum_logical_resident_bytes,
        ]
    }
}
pub(crate) fn preflight(
    position: ChunkPos,
    context: PlanarTerrainContext,
    limits: NativeCavernLimits,
) -> Result<NativeCavernMemory, NativeCavernError> {
    if context != PlanarTerrainContext::UnblendedCacheEnabled {
        return Err(NativeCavernError::Context);
    }
    CornerFrame::main(position).map_err(NativeCavernError::Frame)?;
    let memory = NativeCavernMemory::normal_overworld()?;
    let hard = NativeCavernLimits::hard(memory).values();
    let minimum = [
        1,
        N,
        2,
        1,
        19600,
        70500,
        9 * N,
        11 * N,
        49,
        65880,
        memory.private_metadata_upper,
        memory.logical_resident_upper,
    ];
    for (i, value) in limits.values().into_iter().enumerate() {
        if value < minimum[i] || value > hard[i] {
            return Err(NativeCavernError::InvalidLimit(LIMITS[i]));
        }
    }
    Ok(memory)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CavernLeaf {
    Layer,
    Cheese,
}
impl CavernLeaf {
    pub(crate) fn layers(self) -> usize {
        match self {
            Self::Layer => 2,
            Self::Cheese => 14,
        }
    }
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Layer => "minecraft:cave_layer",
            Self::Cheese => "minecraft:cave_cheese",
        }
    }
    pub(crate) fn y_scale(self) -> f64 {
        match self {
            Self::Layer => 8.0,
            Self::Cheese => 0.6666666666666666,
        }
    }
    pub(crate) fn limits(self) -> NormalCornerLimits {
        let l = self.layers();
        NormalCornerLimits {
            maximum_output_values: N,
            maximum_layer_samples: N * l,
            maximum_parameter_sets: l,
            maximum_coordinate_admissions: 6 * l + 3 * N * l,
            maximum_weighted_additions: N * l,
            maximum_output_payload_bytes: NB,
        }
    }
    fn expected(self) -> NormalCornerWork {
        let l = self.layers();
        NormalCornerWork {
            output_values: N,
            layer_samples: N * l,
            parameter_sets: l,
            coordinate_admissions: 6 * l + 3 * N * l,
            weighted_additions: N * l,
        }
    }
}
pub(crate) struct CanonicalCavernLeaf {
    pub(crate) seed: i64,
    pub(crate) position: ChunkPos,
    pub(crate) leaf: CavernLeaf,
    pub(crate) lattice: NormalNoiseLattice,
}
#[derive(Debug)]
pub struct NativeCavernDensityVolume {
    seed: i64,
    position: ChunkPos,
    frame: CornerFrame,
    values: Vec<f32>,
}
impl NativeCavernDensityVolume {
    pub const fn phase(&self) -> &'static str {
        "ironleaf:overworld/native_unblended_cavern_density_pre_subtractions"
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
        self.frame.sizes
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
            None
        } else {
            Some(self.frame.point(x as usize, y as usize, z as usize))
        }
    }
    pub fn value(&self, x: u8, y: u8, z: u8) -> Option<f32> {
        self.coordinate(x, y, z)
            .map(|_| self.values[self.frame.index(x as usize, y as usize, z as usize)])
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CavernWorkProvenance {
    #[default]
    CanonicalNativeComposite,
    SyntheticOperators,
    SharedCanonicalContext,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CavernInputWork {
    pub provenance: CavernWorkProvenance,
    pub nested: Option<NativeSlopedWork>,
    pub leaves: [NormalCornerWork; 2],
    pub completed_owner_hits: usize,
    pub canonical_layer_points: usize,
    pub synthetic_modeled_layer_points: usize,
    pub source_bound_vector_attempts: usize,
    pub failed_native_layer_upper: usize,
    pub failed_nested_layer_upper: usize,
    pub failed_owner_lookup_upper: usize,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NativeCavernWork {
    pub attempted_requests: usize,
    pub admitted_requests: usize,
    pub completed_requests: usize,
    pub returned_values: usize,
    pub leaf_calls: usize,
    pub sloped_calls: usize,
    pub leaf_layer_reservation: usize,
    pub total_layer_reservation: usize,
    pub operator_reservation: usize,
    pub semantic_reservation: usize,
    pub vector_reservation: usize,
    pub operator_values: [usize; 9],
    pub leaf_copy_values: usize,
    pub semantic_values: usize,
    pub own_vector_attempts: usize,
    pub charged_float_peak: usize,
    pub active_stage: CavernStage,
    pub failed_stage_remaining_upper: usize,
    pub inputs: CavernInputWork,
}
impl NativeCavernWork {
    pub fn source_bound_vector_attempts(&self) -> usize {
        self.own_vector_attempts + self.inputs.source_bound_vector_attempts
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    Layer,
    Cheese,
    Sloped,
}
trait Source {
    type Buffer;
    fn seed(&self) -> i64;
    fn position(&self) -> ChunkPos;
    fn admit(&self) -> Result<(), NativeCavernError>;
    fn field(&mut self, input: Input) -> Result<Self::Buffer, NativeCavernError>;
    fn values(buffer: &Self::Buffer) -> &[f32];
    fn valid(&self, buffer: &Self::Buffer, input: Input) -> bool;
    fn report(&self) -> CavernInputWork;
    fn event(&mut self, stage: CavernStage, bits: u32) -> Result<(), NativeCavernError>;
}
enum CanonicalBuffer {
    Leaf(CanonicalCavernLeaf),
    Sloped(NativeSlopedCheeseVolume),
}
struct CanonicalSource<'a> {
    inner: BoundNormalNativeSlopedCheese<'a>,
    leaves: [NormalCornerWork; 2],
    leaf_attempts: usize,
    hits: usize,
    failed_native: usize,
    failed_nested: usize,
    failed_lookup: usize,
}
impl Source for CanonicalSource<'_> {
    type Buffer = CanonicalBuffer;
    fn seed(&self) -> i64 {
        self.inner.seed()
    }
    fn position(&self) -> ChunkPos {
        self.inner.position()
    }
    fn admit(&self) -> Result<(), NativeCavernError> {
        if self.inner.failed() || self.inner.work().attempted_requests != 0 {
            return Err(NativeCavernError::Scope);
        }
        Ok(())
    }
    fn field(&mut self, input: Input) -> Result<CanonicalBuffer, NativeCavernError> {
        if input == Input::Sloped {
            self.failed_nested = if self.inner.work().completed_requests == 0 {
                50900
            } else {
                0
            };
            let result = self.inner.fill_main().map_err(NativeCavernError::Sloped)?;
            self.failed_nested = 0;
            Ok(CanonicalBuffer::Sloped(result))
        } else {
            let which = if input == Input::Layer {
                CavernLeaf::Layer
            } else {
                CavernLeaf::Cheese
            };
            fill_leaf(
                LeafCounters {
                    leaves: &mut self.leaves,
                    attempts: &mut self.leaf_attempts,
                    hits: &mut self.hits,
                    failed_native: &mut self.failed_native,
                    failed_lookup: &mut self.failed_lookup,
                },
                which,
                |leaf| self.inner.cavern_leaf(leaf),
            )
            .map(CanonicalBuffer::Leaf)
        }
    }
    fn values(buffer: &CanonicalBuffer) -> &[f32] {
        match buffer {
            CanonicalBuffer::Leaf(v) => v.lattice.values(),
            CanonicalBuffer::Sloped(v) => v.values(),
        }
    }
    fn valid(&self, buffer: &CanonicalBuffer, input: Input) -> bool {
        let Ok(f) = CornerFrame::main(self.position()) else {
            return false;
        };
        match buffer {
            CanonicalBuffer::Leaf(v) => {
                input != Input::Sloped
                    && v.seed == self.seed()
                    && v.position == self.position()
                    && v.leaf
                        == (if input == Input::Layer {
                            CavernLeaf::Layer
                        } else {
                            CavernLeaf::Cheese
                        })
                    && v.lattice.layout()
                        == crate::normal_corner_volume::NormalCornerLayout::MainCorners
                    && v.lattice.position() == self.position()
                    && v.lattice.origin() == f.origin
                    && v.lattice.sizes() == f.sizes
                    && v.lattice.steps() == [4, 8, 4]
            }
            CanonicalBuffer::Sloped(v) => {
                input == Input::Sloped
                    && v.seed() == self.seed()
                    && v.position() == self.position()
                    && v.origin() == f.origin
                    && v.sizes() == f.sizes
                    && v.steps() == [4, 8, 4]
            }
        }
    }
    fn report(&self) -> CavernInputWork {
        let nested = self.inner.work();
        CavernInputWork {
            provenance: CavernWorkProvenance::CanonicalNativeComposite,
            nested: Some(nested),
            leaves: self.leaves,
            completed_owner_hits: self.hits,
            canonical_layer_points: nested.inputs.canonical_layer_points
                + self.leaves.iter().map(|w| w.layer_samples).sum::<usize>(),
            synthetic_modeled_layer_points: 0,
            source_bound_vector_attempts: nested.source_bound_vector_attempts()
                + self.leaf_attempts,
            failed_native_layer_upper: self.failed_native,
            failed_nested_layer_upper: self.failed_nested,
            failed_owner_lookup_upper: self.failed_lookup,
        }
    }
    fn event(&mut self, _stage: CavernStage, _bits: u32) -> Result<(), NativeCavernError> {
        Ok(())
    }
}

struct LeafCounters<'a> {
    leaves: &'a mut [NormalCornerWork; 2],
    attempts: &'a mut usize,
    hits: &'a mut usize,
    failed_native: &'a mut usize,
    failed_lookup: &'a mut usize,
}
fn fill_leaf(
    counters: LeafCounters<'_>,
    which: CavernLeaf,
    call: impl FnOnce(CavernLeaf) -> Result<CanonicalCavernLeaf, NativeCavernError>,
) -> Result<CanonicalCavernLeaf, NativeCavernError> {
    let index = if matches!(which, CavernLeaf::Layer) {
        0
    } else {
        1
    };
    *counters.attempts += 1;
    *counters.failed_native = N * which.layers();
    *counters.failed_lookup = 1;
    let result = call(which)?;
    let w = result.lattice.work();
    if w != which.expected() {
        return Err(NativeCavernError::Scope);
    }
    counters.leaves[index].output_values += w.output_values;
    counters.leaves[index].layer_samples += w.layer_samples;
    counters.leaves[index].parameter_sets += w.parameter_sets;
    counters.leaves[index].coordinate_admissions += w.coordinate_admissions;
    counters.leaves[index].weighted_additions += w.weighted_additions;
    *counters.hits += 1;
    *counters.failed_native = 0;
    *counters.failed_lookup = 0;
    Ok(result)
}
pub(crate) fn shared_leaf_handle_bytes() -> usize {
    size_of::<LeafCounters<'_>>()
}

fn clamp(value: f32, minimum: f32, maximum: f32) -> f32 {
    if value < minimum {
        minimum
    } else {
        crate::overworld_cave_entrances::lo(value, maximum)
    }
}
struct Engine<S: Source, const SHARED: bool = false> {
    source: S,
    frame: CornerFrame,
    limits: NativeCavernLimits,
    memory: NativeCavernMemory,
    work: NativeCavernWork,
    failed: bool,
}
impl<S: Source, const SHARED: bool> Engine<S, SHARED> {
    fn new(
        source: S,
        limits: NativeCavernLimits,
        memory: NativeCavernMemory,
    ) -> Result<Self, NativeCavernError> {
        source.admit()?;
        let frame = CornerFrame::main(source.position()).map_err(NativeCavernError::Frame)?;
        Ok(Self {
            source,
            frame,
            limits,
            memory,
            work: NativeCavernWork::default(),
            failed: false,
        })
    }
    fn reserve(&mut self) -> Result<(), NativeCavernError> {
        let second = self.work.admitted_requests != 0;
        let additions = [
            1,
            N,
            2,
            1,
            19600,
            if second { 19600 } else { 70500 },
            9 * N,
            11 * N,
            if SHARED {
                51
            } else if second {
                6
            } else {
                49
            },
            0,
            0,
            0,
        ];
        let current = [
            self.work.admitted_requests,
            self.work.returned_values,
            self.work.leaf_calls,
            self.work.sloped_calls,
            self.work.leaf_layer_reservation,
            self.work.total_layer_reservation,
            self.work.operator_reservation,
            self.work.semantic_reservation,
            self.work.vector_reservation,
            0,
            0,
            0,
        ];
        for (i, (a, b)) in current.into_iter().zip(additions).enumerate() {
            if a.checked_add(b)
                .ok_or(NativeCavernError::ArithmeticOverflow)?
                > self.limits.values()[i]
            {
                return Err(NativeCavernError::Budget(LIMITS[i]));
            }
        }
        self.work.admitted_requests += 1;
        self.work.leaf_layer_reservation += 19600;
        self.work.total_layer_reservation += additions[5];
        self.work.operator_reservation += 9 * N;
        self.work.semantic_reservation += 11 * N;
        self.work.vector_reservation += additions[8];
        self.work.charged_float_peak = self.memory.outer_float_upper;
        Ok(())
    }
    fn allocate(&mut self) -> Result<Vec<f32>, NativeCavernError> {
        self.work.own_vector_attempts += 1;
        if self.work.own_vector_attempts > if SHARED { 3 } else { 6 } {
            return Err(NativeCavernError::Budget(CavernLimit::Vectors));
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(N)
            .map_err(|_| NativeCavernError::AllocationCapacity)?;
        values.resize(N, 0.0);
        Ok(values)
    }
    fn input(&mut self, input: Input, stage: CavernStage) -> Result<S::Buffer, NativeCavernError> {
        self.work.active_stage = stage;
        self.work.failed_stage_remaining_upper = N;
        self.source.event(stage, 0)?;
        if input == Input::Sloped {
            self.work.sloped_calls += 1;
        } else {
            self.work.leaf_calls += 1;
        }
        let buffer = self.source.field(input)?;
        if S::values(&buffer).len() != N || !self.source.valid(&buffer, input) {
            #[cfg(test)]
            eprintln!(
                "cavern guard=input-scope input={input:?} stage={:?} length={} expected={N}",
                self.work.active_stage,
                S::values(&buffer).len()
            );
            return Err(NativeCavernError::Scope);
        }
        self.work.failed_stage_remaining_upper = 0;
        Ok(buffer)
    }
    fn copy(
        &mut self,
        out: &mut [f32],
        input: &[f32],
        stage: CavernStage,
    ) -> Result<(), NativeCavernError> {
        self.work.active_stage = stage;
        out.copy_from_slice(input);
        self.work.leaf_copy_values += N;
        self.work.semantic_values += N;
        self.source.event(stage, out[0].to_bits())
    }
    fn pass(
        &mut self,
        out: &mut [f32],
        stage: CavernStage,
        slot: usize,
        mut op: impl FnMut(usize, f32) -> f32,
    ) -> Result<(), NativeCavernError> {
        self.work.active_stage = stage;
        for (index, v) in out.iter_mut().enumerate() {
            self.work.failed_stage_remaining_upper = N - index;
            let next = op(index, *v);
            if !next.is_finite() {
                return Err(NativeCavernError::NonFinite { stage, index });
            }
            *v = next;
            self.work.operator_values[slot] += 1;
            self.work.semantic_values += 1;
        }
        self.work.failed_stage_remaining_upper = 0;
        self.source.event(stage, out[0].to_bits())
    }
    fn fill_inner(&mut self) -> Result<NativeCavernDensityVolume, NativeCavernError> {
        self.reserve()?;
        let mut root = self.allocate()?;
        let layer = self.input(Input::Layer, CavernStage::LayerInput)?;
        self.copy(&mut root, S::values(&layer), CavernStage::LayerCopy)?;
        drop(layer);
        self.pass(&mut root, CavernStage::Square, 0, |_, v| v * v)?;
        self.pass(&mut root, CavernStage::TimesFour, 1, |_, v| v * 4.0_f32)?;
        let mut cheese = self.allocate()?;
        let source = self.input(Input::Cheese, CavernStage::CheeseInput)?;
        self.copy(&mut cheese, S::values(&source), CavernStage::CheeseCopy)?;
        drop(source);
        self.pass(&mut cheese, CavernStage::CheeseBias, 2, |_, v| v + 0.27_f32)?;
        self.pass(&mut cheese, CavernStage::CheeseClamp, 3, |_, v| {
            clamp(v, -1.0, 1.0)
        })?;
        let mut sloped = self.allocate()?;
        let input = self.input(Input::Sloped, CavernStage::SlopedInput)?;
        self.pass(&mut sloped, CavernStage::SlopedScale, 4, |i, _| {
            S::values(&input)[i] * (-0.64_f32)
        })?;
        drop(input);
        self.pass(&mut sloped, CavernStage::SlopedBias, 5, |_, v| v + 1.5_f32)?;
        self.pass(&mut sloped, CavernStage::SlopedClamp, 6, |_, v| {
            clamp(v, 0.0, 0.5)
        })?;
        self.pass(&mut cheese, CavernStage::CheeseAdd, 7, |i, v| v + sloped[i])?;
        drop(sloped);
        self.pass(&mut root, CavernStage::RootAdd, 8, |i, v| v + cheese[i])?;
        drop(cheese);
        let report = self.source.report();
        let layer_upper = if SHARED { 70500 } else { 90100 };
        let vector_upper = if SHARED { 51 } else { 55 };
        if report.canonical_layer_points > layer_upper
            || report.synthetic_modeled_layer_points > layer_upper
            || self.work.own_vector_attempts + report.source_bound_vector_attempts > vector_upper
        {
            #[cfg(test)]
            eprintln!(
                "cavern guard=final-work canonical={} synthetic={} max={layer_upper} vectors={} max={vector_upper}",
                report.canonical_layer_points,
                report.synthetic_modeled_layer_points,
                self.work.own_vector_attempts + report.source_bound_vector_attempts
            );
            return Err(NativeCavernError::Scope);
        }
        self.work.active_stage = CavernStage::Complete;
        self.source
            .event(CavernStage::Complete, root[0].to_bits())?;
        self.work.completed_requests += 1;
        self.work.returned_values += N;
        Ok(NativeCavernDensityVolume {
            seed: self.source.seed(),
            position: self.source.position(),
            frame: self.frame,
            values: root,
        })
    }
    fn fill(&mut self) -> Result<NativeCavernDensityVolume, NativeCavernError> {
        if self.failed {
            return Err(NativeCavernError::FailedCarrier);
        }
        self.work.attempted_requests += 1;
        let result = self.fill_inner();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn snapshot(&self) -> NativeCavernWork {
        let mut work = self.work;
        work.inputs = self.source.report();
        work
    }
}
pub struct BoundNormalNativeCavernDensity<'a> {
    engine: Engine<CanonicalSource<'a>>,
}
impl<'a> BoundNormalNativeCavernDensity<'a> {
    pub(crate) fn from_parts(
        inner: BoundNormalNativeSlopedCheese<'a>,
        limits: NativeCavernLimits,
        memory: NativeCavernMemory,
    ) -> Result<Self, NativeCavernError> {
        Ok(Self {
            engine: Engine::new(
                CanonicalSource {
                    inner,
                    leaves: [NormalCornerWork::default(); 2],
                    leaf_attempts: 0,
                    hits: 0,
                    failed_native: 0,
                    failed_nested: 0,
                    failed_lookup: 0,
                },
                limits,
                memory,
            )?,
        })
    }
    pub fn fill_main(&mut self) -> Result<NativeCavernDensityVolume, NativeCavernError> {
        self.engine.fill()
    }
    pub fn work(&self) -> NativeCavernWork {
        self.engine.snapshot()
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
    pub fn binding_work(&self) -> CornerBindingWork {
        self.engine.source.inner.binding_work()
    }
    pub fn memory_plan(&self) -> NativeCavernMemory {
        self.engine.memory
    }
}

// Only this closed bridge can select the private shared profile.
enum SharedState<'a> {
    Cold(Option<BoundNormalNativeSlopedCheese<'a>>),
    Warm(crate::normal_native_sloped_cheese::SharedSlopedCache<'a>),
}
struct SharedSource<'a> {
    seed: i64,
    position: ChunkPos,
    binding: CornerBindingWork,
    state: SharedState<'a>,
    leaves: [NormalCornerWork; 2],
    leaf_attempts: usize,
    hits: usize,
    failed_native: usize,
    failed_lookup: usize,
}
impl SharedSource<'_> {
    fn legacy(&self) -> Option<NativeSlopedWork> {
        match &self.state {
            SharedState::Cold(v) => v.as_ref().map(|v| v.work()),
            SharedState::Warm(v) => Some(v.legacy()),
        }
    }
    fn cache_work(&self) -> crate::normal_native_caves_context::NativeCavesCacheWork {
        match &self.state {
            SharedState::Cold(_) => Default::default(),
            SharedState::Warm(v) => v.work(),
        }
    }
    fn surface(&mut self) -> Result<NativeSlopedCheeseVolume, NativeCavernError> {
        let SharedState::Cold(slot) = &mut self.state else {
            return Err(NativeCavernError::Scope);
        };
        let inner = slot.as_mut().ok_or(NativeCavernError::Scope)?;
        let output = inner.fill_main().map_err(NativeCavernError::Sloped)?;
        // Closed Sloped helper validates before taking Cold; consuming move is private.
        let cache = BoundNormalNativeSlopedCheese::handoff_shared(slot)
            .map_err(NativeCavernError::Sloped)?;
        self.state = SharedState::Warm(cache);
        Ok(output)
    }
    fn cached(&mut self) -> Result<NativeSlopedCheeseVolume, NativeCavernError> {
        let SharedState::Warm(v) = &mut self.state else {
            return Err(NativeCavernError::Scope);
        };
        v.copy().map_err(NativeCavernError::Sloped)
    }
    fn binding_work(&self) -> crate::normal_corner_coordinates::CornerBindingWork {
        match &self.state {
            SharedState::Cold(Some(v)) => v.binding_work(),
            SharedState::Warm(v) => v.binding_work(),
            SharedState::Cold(None) => self.binding,
        }
    }
}
impl Source for SharedSource<'_> {
    type Buffer = CanonicalBuffer;
    fn seed(&self) -> i64 {
        self.seed
    }
    fn position(&self) -> ChunkPos {
        self.position
    }
    fn admit(&self) -> Result<(), NativeCavernError> {
        match &self.state {
            SharedState::Cold(Some(v)) if !v.failed() && v.work().attempted_requests == 0 => Ok(()),
            _ => Err(NativeCavernError::Scope),
        }
    }
    fn field(&mut self, input: Input) -> Result<CanonicalBuffer, NativeCavernError> {
        if input == Input::Sloped {
            return self.cached().map(CanonicalBuffer::Sloped);
        }
        let SharedState::Warm(cache) = &mut self.state else {
            return Err(NativeCavernError::Scope);
        };
        let which = if input == Input::Layer {
            CavernLeaf::Layer
        } else {
            CavernLeaf::Cheese
        };
        fill_leaf(
            LeafCounters {
                leaves: &mut self.leaves,
                attempts: &mut self.leaf_attempts,
                hits: &mut self.hits,
                failed_native: &mut self.failed_native,
                failed_lookup: &mut self.failed_lookup,
            },
            which,
            |leaf| cache.cavern_leaf(leaf),
        )
        .map(CanonicalBuffer::Leaf)
    }
    fn values(buffer: &CanonicalBuffer) -> &[f32] {
        CanonicalSource::values(buffer)
    }
    fn valid(&self, buffer: &CanonicalBuffer, input: Input) -> bool {
        let Ok(f) = CornerFrame::main(self.position()) else {
            return false;
        };
        match buffer {
            CanonicalBuffer::Leaf(v) => {
                input != Input::Sloped
                    && v.seed == self.seed()
                    && v.position == self.position()
                    && v.leaf
                        == (if input == Input::Layer {
                            CavernLeaf::Layer
                        } else {
                            CavernLeaf::Cheese
                        })
                    && v.lattice.layout()
                        == crate::normal_corner_volume::NormalCornerLayout::MainCorners
                    && v.lattice.position() == self.position()
                    && v.lattice.origin() == f.origin
                    && v.lattice.sizes() == f.sizes
                    && v.lattice.steps() == [4, 8, 4]
            }
            CanonicalBuffer::Sloped(v) => {
                input == Input::Sloped
                    && v.seed() == self.seed()
                    && v.position() == self.position()
                    && v.origin() == f.origin
                    && v.sizes() == f.sizes
                    && v.steps() == [4, 8, 4]
            }
        }
    }
    fn report(&self) -> CavernInputWork {
        let legacy = self.legacy();
        let cache = self.cache_work();
        CavernInputWork {
            provenance: CavernWorkProvenance::SharedCanonicalContext,
            nested: legacy,
            leaves: self.leaves,
            completed_owner_hits: self.hits,
            canonical_layer_points: legacy.map_or(0, |w| w.inputs.canonical_layer_points)
                + self.leaves.iter().map(|w| w.layer_samples).sum::<usize>(),
            synthetic_modeled_layer_points: 0,
            source_bound_vector_attempts: legacy.map_or(0, |w| w.source_bound_vector_attempts())
                + cache.vector_attempts
                + self.leaf_attempts,
            failed_native_layer_upper: self.failed_native,
            failed_nested_layer_upper: match &self.state {
                SharedState::Cold(Some(v)) if v.failed() => 50900,
                _ => 0,
            },
            failed_owner_lookup_upper: self.failed_lookup,
        }
    }
    fn event(&mut self, _stage: CavernStage, _bits: u32) -> Result<(), NativeCavernError> {
        Ok(())
    }
}
pub(crate) struct SharedCavernBridge<'a> {
    engine: Engine<SharedSource<'a>, true>,
}
impl<'a> SharedCavernBridge<'a> {
    pub(crate) fn new(
        inner: BoundNormalNativeSlopedCheese<'a>,
        memory: crate::normal_native_caves_context::NativeCavesMemory,
    ) -> Result<Self, NativeCavernError> {
        let limits = NativeCavernLimits {
            maximum_requests: 1,
            maximum_returned_values: N,
            maximum_leaf_calls: 2,
            maximum_sloped_calls: 1,
            maximum_leaf_layer_samples: 19600,
            maximum_total_layer_reservation: 70500,
            maximum_operator_values: 9 * N,
            maximum_semantic_values: 11 * N,
            maximum_vector_attempts: 51,
            maximum_charged_float_bytes: 65880,
            maximum_private_metadata_bytes: memory.private_metadata_upper,
            maximum_logical_resident_bytes: memory.logical_resident_upper,
        };
        let memory = NativeCavernMemory {
            existing_owner: memory.existing_owner,
            private_metadata_upper: memory.private_metadata_upper,
            cold_staging: memory.cold_staging,
            nested_float_upper: 40100,
            outer_float_upper: memory.float_payload_upper,
            logical_resident_upper: memory.logical_resident_upper,
        };
        let seed = inner.seed();
        let position = inner.position();
        let binding = inner.binding_work();
        Ok(Self {
            engine: Engine::new(
                SharedSource {
                    seed,
                    position,
                    binding,
                    state: SharedState::Cold(Some(inner)),
                    leaves: [NormalCornerWork::default(); 2],
                    leaf_attempts: 0,
                    hits: 0,
                    failed_native: 0,
                    failed_lookup: 0,
                },
                limits,
                memory,
            )?,
        })
    }
    pub(crate) fn surface(&mut self) -> Result<NativeSlopedCheeseVolume, NativeCavernError> {
        self.engine.source.surface()
    }
    pub(crate) fn selector(&mut self) -> Result<NativeSlopedCheeseVolume, NativeCavernError> {
        self.engine.source.cached()
    }
    pub(crate) fn cavern(&mut self) -> Result<NativeCavernDensityVolume, NativeCavernError> {
        self.engine.fill()
    }
    pub(crate) fn seed(&self) -> i64 {
        self.engine.source.seed()
    }
    pub(crate) fn position(&self) -> ChunkPos {
        self.engine.source.position()
    }
    pub(crate) fn work(&self) -> NativeCavernWork {
        self.engine.snapshot()
    }
    pub(crate) fn cache_work(&self) -> crate::normal_native_caves_context::NativeCavesCacheWork {
        self.engine.source.cache_work()
    }
    pub(crate) fn binding_work(&self) -> crate::normal_corner_coordinates::CornerBindingWork {
        self.engine.source.binding_work()
    }
}

impl SharedCavernBridge<'_> {
    pub(crate) fn roughness_leaf(
        &mut self,
        which: crate::normal_native_spaghetti_roughness::RoughnessLeaf,
    ) -> Result<
        crate::normal_native_spaghetti_roughness::CanonicalRoughnessLeaf,
        crate::normal_native_spaghetti_roughness::NativeRoughnessError,
    > {
        let SharedState::Warm(cache) = &mut self.engine.source.state else {
            return Err(crate::normal_native_spaghetti_roughness::NativeRoughnessError::Scope);
        };
        if self.engine.failed {
            return Err(crate::normal_native_spaghetti_roughness::NativeRoughnessError::Scope);
        }
        cache.roughness_leaf(which)
    }
}

impl SharedCavernBridge<'_> {
    pub(crate) fn spaghetti3d_leaf(
        &mut self,
        which: crate::normal_native_spaghetti3d::Spaghetti3dLeaf,
    ) -> Result<
        crate::normal_native_spaghetti3d::CanonicalSpaghetti3dLeaf,
        crate::normal_native_spaghetti3d::NativeSpaghetti3dError,
    > {
        if self.engine.failed {
            return Err(crate::normal_native_spaghetti3d::NativeSpaghetti3dError::Scope);
        }
        let SharedState::Warm(cache) = &mut self.engine.source.state else {
            return Err(crate::normal_native_spaghetti3d::NativeSpaghetti3dError::Scope);
        };
        cache.spaghetti3d_leaf(which)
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
        Layer,
        Cheese,
        Sloped,
        NonFinite,
        Scope,
        Length,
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
        calls: [usize; 3],
        allocations: usize,
        events: Vec<Event>,
        failed_native: usize,
        failed_nested: usize,
    }
    impl Source for Fake {
        type Buffer = Buffer;
        fn seed(&self) -> i64 {
            0
        }
        fn position(&self) -> ChunkPos {
            ChunkPos { x: -1, z: -1 }
        }
        fn admit(&self) -> Result<(), NativeCavernError> {
            Ok(())
        }
        fn field(&mut self, input: Input) -> Result<Buffer, NativeCavernError> {
            self.calls[input as usize] += 1;
            if input == Input::Sloped {
                self.failed_nested = if self.calls[2] == 1 { 50900 } else { 0 };
            } else {
                self.failed_native = if input == Input::Layer { 2450 } else { 17150 };
            }
            if matches!(
                (self.fault, input),
                (Fault::Layer, Input::Layer)
                    | (Fault::Cheese, Input::Cheese)
                    | (Fault::Sloped, Input::Sloped)
            ) {
                return Err(NativeCavernError::Scope);
            }
            let mut values = Vec::new();
            self.allocations += 1;
            values
                .try_reserve_exact(N)
                .map_err(|_| NativeCavernError::AllocationCapacity)?;
            let value = match input {
                Input::Layer => {
                    if self.tiny {
                        -f32::from_bits(1)
                    } else {
                        -0.0
                    }
                }
                Input::Cheese => -0.27_f32,
                Input::Sloped => {
                    if self.tiny {
                        f32::from_bits(1)
                    } else {
                        0.0
                    }
                }
            };
            values.resize(N, value);
            if self.fault == Fault::NonFinite && input == Input::Cheese {
                values[0] = f32::NAN;
            }
            if self.fault == Fault::Length {
                values.pop();
            }
            self.failed_native = 0;
            self.failed_nested = 0;
            Ok(Buffer {
                seed: if self.fault == Fault::Scope { 1 } else { 0 },
                position: self.position(),
                input,
                values,
            })
        }
        fn values(v: &Buffer) -> &[f32] {
            &v.values
        }
        fn valid(&self, v: &Buffer, input: Input) -> bool {
            v.seed == self.seed() && v.position == self.position() && v.input == input
        }
        fn report(&self) -> CavernInputWork {
            let pairs = self.calls[0].min(self.calls[1]);
            let nested = if self.calls[2] > 0 && self.fault != Fault::Sloped {
                50900
            } else {
                0
            };
            CavernInputWork {
                provenance: CavernWorkProvenance::SyntheticOperators,
                synthetic_modeled_layer_points: pairs * 19600 + nested,
                source_bound_vector_attempts: self.allocations,
                failed_native_layer_upper: self.failed_native,
                failed_nested_layer_upper: self.failed_nested,
                ..CavernInputWork::default()
            }
        }
        fn event(&mut self, stage: CavernStage, bits: u32) -> Result<(), NativeCavernError> {
            if self.events.len() >= 64 {
                return Err(NativeCavernError::Scope);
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
        limits: NativeCavernLimits,
        tiny: bool,
        fault: Fault,
        run: impl FnOnce(&mut Engine<Fake>) -> Result<(), NativeCavernError>,
    ) -> Result<(), NativeCavernError> {
        let memory = preflight(
            ChunkPos { x: -1, z: -1 },
            PlanarTerrainContext::UnblendedCacheEnabled,
            limits,
        )?;
        let metadata = size_of::<Engine<Fake>>()
            + size_of::<[NativeCavernDensityVolume; 2]>()
            + size_of::<[NativeCavernWork; 2]>()
            + size_of::<Buffer>()
            + size_of::<[u64; 4]>()
            + size_of::<[u16; 32]>();
        if metadata > 8192 || size_of::<Event>() != 8 {
            #[cfg(test)]
            eprintln!(
                "cavern guard=fixture-metadata actual={metadata} max=8192 event={} expected=8",
                size_of::<Event>()
            );
            return Err(NativeCavernError::Scope);
        }
        let auxiliary = 65880 + 32768 + 512 + 2 * NB + metadata;
        if auxiliary > 131072 {
            #[cfg(test)]
            eprintln!("cavern guard=fixture-auxiliary actual={auxiliary} max=131072");
            return Err(NativeCavernError::Scope);
        }
        let mut events = Vec::new();
        events
            .try_reserve_exact(64)
            .map_err(|_| NativeCavernError::AllocationCapacity)?;
        let source = Fake {
            tiny,
            fault,
            calls: [0; 3],
            allocations: 0,
            events,
            failed_native: 0,
            failed_nested: 0,
        };
        let mut engine = Engine::new(source, limits, memory)?;
        run(&mut engine)
    }
    fn hash(v: &NativeCavernDensityVolume) -> u64 {
        v.values().iter().fold(0_u64, |a, v| {
            a.wrapping_mul(31).wrapping_add(u64::from(v.to_bits()))
        })
    }
    #[test]
    fn normal_native_cavern_density_order_numeric_and_recompute() -> Result<(), NativeCavernError> {
        assert_eq!(clamp(-0.0, 0.0, 0.5).to_bits(), 0x80000000);
        assert_eq!(clamp(-f32::from_bits(1), 0.0, 0.5).to_bits(), 0);
        assert_eq!(clamp(0.5, 0.0, 0.5).to_bits(), 0.5_f32.to_bits());
        assert_eq!(
            clamp(f32::from_bits(0x3f000001), 0.0, 0.5).to_bits(),
            0.5_f32.to_bits()
        );
        for tiny in [false, true] {
            fixture(NativeCavernLimits::maximum()?, tiny, Fault::None, |e| {
                let first = e.fill()?;
                assert!(
                    first
                        .values()
                        .iter()
                        .all(|v| v.to_bits() == 0.5_f32.to_bits())
                );
                let before = e.snapshot();
                let old = hash(&first);
                let stages = [
                    CavernStage::LayerInput,
                    CavernStage::LayerCopy,
                    CavernStage::Square,
                    CavernStage::TimesFour,
                    CavernStage::CheeseInput,
                    CavernStage::CheeseCopy,
                    CavernStage::CheeseBias,
                    CavernStage::CheeseClamp,
                    CavernStage::SlopedInput,
                    CavernStage::SlopedScale,
                    CavernStage::SlopedBias,
                    CavernStage::SlopedClamp,
                    CavernStage::CheeseAdd,
                    CavernStage::RootAdd,
                    CavernStage::Complete,
                ];
                assert_eq!(e.source.events.len(), stages.len());
                for (event, stage) in e.source.events.iter().zip(stages) {
                    assert_eq!(event.stage, stage as u16);
                    assert_eq!(event.padding, 0);
                    if stage == CavernStage::Square {
                        assert_eq!(event.bits, 0);
                    }
                    if stage == CavernStage::SlopedScale {
                        assert_eq!(event.bits, if tiny { 0x80000001 } else { 0x80000000 });
                    }
                }
                let second = e.fill()?;
                assert_eq!(hash(&first), old);
                assert_eq!(hash(&second), old);
                assert_ne!(first.values().as_ptr(), second.values().as_ptr());
                assert_eq!(e.source.calls, [2; 3]);
                assert_eq!(e.source.events.len(), 2 * stages.len());
                for (event, stage) in e.source.events[stages.len()..].iter().zip(stages) {
                    assert_eq!(event.stage, stage as u16);
                }
                let after = e.snapshot();
                assert_eq!(before.operator_values, [N; 9]);
                assert_eq!(after.operator_values, [2 * N; 9]);
                assert_eq!(after.leaf_copy_values, 4 * N);
                assert_eq!(
                    (
                        after.completed_requests,
                        after.leaf_calls,
                        after.sloped_calls,
                        after.returned_values
                    ),
                    (2, 4, 2, 2 * N)
                );
                assert_eq!(after.total_layer_reservation, 90100);
                assert_eq!(after.semantic_values, 26950);
                assert_eq!(after.inputs.canonical_layer_points, 0);
                assert_eq!(after.inputs.synthetic_modeled_layer_points, 90100);
                assert_eq!(
                    after.inputs.provenance,
                    CavernWorkProvenance::SyntheticOperators
                );
                assert!(after.source_bound_vector_attempts() <= 55);
                assert_eq!(after.vector_reservation, 55);
                assert_eq!(after.charged_float_peak, 65880);
                Ok(())
            })?;
        }
        Ok(())
    }
    fn cap(l: &mut NativeCavernLimits, index: usize, value: usize) {
        match index {
            0 => l.maximum_requests = value,
            1 => l.maximum_returned_values = value,
            2 => l.maximum_leaf_calls = value,
            3 => l.maximum_sloped_calls = value,
            4 => l.maximum_leaf_layer_samples = value,
            5 => l.maximum_total_layer_reservation = value,
            6 => l.maximum_operator_values = value,
            7 => l.maximum_semantic_values = value,
            8 => l.maximum_vector_attempts = value,
            9 => l.maximum_charged_float_bytes = value,
            10 => l.maximum_private_metadata_bytes = value,
            _ => l.maximum_logical_resident_bytes = value,
        }
    }
    #[test]
    fn normal_native_cavern_density_caps_faults_and_custody() -> Result<(), NativeCavernError> {
        let maximum = NativeCavernLimits::maximum()?;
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
                            Err(v) => {
                                error = Some(v);
                                break;
                            }
                        }
                    }
                    let error = error.ok_or(NativeCavernError::Scope)?;
                    assert_eq!(error.limit(), Some(limit));
                    let before = e.snapshot();
                    let calls = e.source.calls;
                    assert!(e.failed);
                    assert_eq!(e.fill().err(), Some(NativeCavernError::FailedCarrier));
                    assert_eq!(e.snapshot(), before);
                    assert_eq!(e.source.calls, calls);
                    assert!(
                        outputs
                            .iter()
                            .all(|v| v.values().iter().all(|x| x.to_bits() == 0.5_f32.to_bits()))
                    );
                    Ok(())
                });
                if let Err(error) = result {
                    assert_eq!(error.limit(), Some(limit));
                }
            }
        }
        for fault in [
            Fault::Layer,
            Fault::Cheese,
            Fault::Sloped,
            Fault::NonFinite,
            Fault::Scope,
            Fault::Length,
        ] {
            fixture(maximum, false, fault, |e| {
                let error = e.fill().err().ok_or(NativeCavernError::Scope)?;
                assert_eq!(
                    error,
                    if fault == Fault::NonFinite {
                        NativeCavernError::NonFinite {
                            stage: CavernStage::CheeseBias,
                            index: 0,
                        }
                    } else {
                        NativeCavernError::Scope
                    }
                );
                assert_eq!(e.snapshot().completed_requests, 0);
                if fault == Fault::Sloped {
                    assert_eq!(e.source.calls, [1; 3]);
                    assert_eq!(e.source.failed_nested, 50900);
                }
                let before = e.snapshot();
                let events = e.source.events.len();
                assert_eq!(e.fill().err(), Some(NativeCavernError::FailedCarrier));
                assert_eq!(e.snapshot(), before);
                assert_eq!(e.source.events.len(), events);
                Ok(())
            })?;
        }
        fixture(maximum, true, Fault::None, |e| {
            let first = e.fill()?;
            let old = hash(&first);
            let second = e.fill()?;
            assert_eq!(hash(&second), old);
            assert_eq!(
                e.fill().err(),
                Some(NativeCavernError::Budget(CavernLimit::Requests))
            );
            let stopped = e.snapshot();
            let calls = e.source.calls;
            assert_eq!(e.fill().err(), Some(NativeCavernError::FailedCarrier));
            assert_eq!(e.snapshot(), stopped);
            assert_eq!(e.source.calls, calls);
            assert_eq!(hash(&first), old);
            Ok(())
        })?;
        Ok(())
    }
}
