//! Closed inputs for one cold unpruned native caves round, not final density.
//! Compilation pruning and upstream final-root geometry remain unqualified.
use crate::{
    normal_corner_coordinates::CornerBindingWork,
    normal_corner_volume::{CornerFrame, NormalCornerError},
    normal_native_cavern_density::{
        BoundNormalNativeCavernDensity, NativeCavernDensityVolume, NativeCavernError,
        NativeCavernMemory, NativeCavernWork, SharedCavernBridge, shared_leaf_handle_bytes,
    },
    normal_native_sloped_cheese::{
        BoundNormalNativeSlopedCheese, NativeSlopedCheeseVolume, NativeSlopedError,
        NativeSlopedWork, SharedSlopedCache,
    },
    normal_planar_terrain::PlanarTerrainContext,
};
use core::mem::size_of;
use ironleaf_model::ChunkPos;
const N: usize = 1225;
const FLOAT: usize = 65880;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CavesConsumer {
    SurfaceLeft,
    Selector,
    Cavern,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CavesLimit {
    Consumers,
    ReturnedValues,
    CacheLookups,
    CacheFills,
    CacheCopies,
    CavernFills,
    Layers,
    SemanticValues,
    Vectors,
    FloatBytes,
    MetadataBytes,
    ResidentBytes,
}
const LIMITS: [CavesLimit; 12] = [
    CavesLimit::Consumers,
    CavesLimit::ReturnedValues,
    CavesLimit::CacheLookups,
    CavesLimit::CacheFills,
    CavesLimit::CacheCopies,
    CavesLimit::CavernFills,
    CavesLimit::Layers,
    CavesLimit::SemanticValues,
    CavesLimit::Vectors,
    CavesLimit::FloatBytes,
    CavesLimit::MetadataBytes,
    CavesLimit::ResidentBytes,
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeCavesError {
    Context,
    Frame(NormalCornerError),
    InvalidLimit(CavesLimit),
    Sloped(NativeSlopedError),
    Cavern(NativeCavernError),
    Order {
        expected: Option<CavesConsumer>,
        requested: CavesConsumer,
    },
    Scope,
    ArithmeticOverflow,
    FailedCarrier,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeCavesMemory {
    pub existing_owner: usize,
    pub private_metadata_upper: usize,
    pub pending_handoff_upper: usize,
    pub leaf_handle_bytes: usize,
    pub cold_staging: usize,
    pub float_payload_upper: usize,
    pub logical_resident_upper: usize,
}
impl NativeCavesMemory {
    pub fn normal_overworld() -> Result<Self, NativeCavesError> {
        let old = NativeCavernMemory::normal_overworld().map_err(NativeCavesError::Cavern)?;
        let pending = size_of::<SharedSlopedCache<'_>>();
        let handle = shared_leaf_handle_bytes();
        let prefix = old
            .private_metadata_upper
            .checked_sub(size_of::<BoundNormalNativeCavernDensity<'_>>())
            .ok_or(NativeCavesError::ArithmeticOverflow)?;
        let h = [
            prefix,
            size_of::<BoundNormalNativeCavesContext<'_>>(),
            size_of::<[NativeSlopedCheeseVolume; 2]>(),
            pending,
            handle,
        ]
        .into_iter()
        .try_fold(0_usize, |a, b| a.checked_add(b))
        .ok_or(NativeCavesError::ArithmeticOverflow)?;
        let resident = old
            .existing_owner
            .checked_add(h)
            .and_then(|v| v.checked_add(old.cold_staging.max(FLOAT)))
            .ok_or(NativeCavesError::ArithmeticOverflow)?;
        let guard = old
            .existing_owner
            .checked_add(32768)
            .and_then(|v| v.checked_add(FLOAT))
            .ok_or(NativeCavesError::ArithmeticOverflow)?;
        if h > 32768
            || resident > guard
            || old.outer_float_upper != FLOAT
            || old.nested_float_upper != 40100
            || old.cold_staging != 36608
        {
            return Err(NativeCavesError::Scope);
        }
        Ok(Self {
            existing_owner: old.existing_owner,
            private_metadata_upper: h,
            pending_handoff_upper: pending,
            leaf_handle_bytes: handle,
            cold_staging: old.cold_staging,
            float_payload_upper: FLOAT,
            logical_resident_upper: resident,
        })
    }
}
/// Caps in CavesLimit order; every minimum equals its hard full-round maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeCavesLimits {
    pub maxima: [usize; 12],
}
impl NativeCavesLimits {
    fn hard(m: NativeCavesMemory) -> Self {
        Self {
            maxima: [
                3,
                3 * N,
                3,
                1,
                3 * N,
                1,
                70500,
                21 * N,
                51,
                FLOAT,
                m.private_metadata_upper,
                m.logical_resident_upper,
            ],
        }
    }
    pub fn maximum() -> Result<Self, NativeCavesError> {
        Ok(Self::hard(NativeCavesMemory::normal_overworld()?))
    }
}
pub(crate) fn preflight(
    position: ChunkPos,
    context: PlanarTerrainContext,
    limits: NativeCavesLimits,
) -> Result<NativeCavesMemory, NativeCavesError> {
    if context != PlanarTerrainContext::UnblendedCacheEnabled {
        return Err(NativeCavesError::Context);
    }
    CornerFrame::main(position).map_err(NativeCavesError::Frame)?;
    let memory = NativeCavesMemory::normal_overworld()?;
    validate_limits(limits, memory)?;
    Ok(memory)
}
fn validate_limits(
    limits: NativeCavesLimits,
    memory: NativeCavesMemory,
) -> Result<(), NativeCavesError> {
    for (i, (a, b)) in limits
        .maxima
        .into_iter()
        .zip(NativeCavesLimits::hard(memory).maxima)
        .enumerate()
    {
        if a != b {
            return Err(NativeCavesError::InvalidLimit(LIMITS[i]));
        }
    }
    Ok(())
}

/// Only the two post-handoff reads. Legacy first MISS/copy stays in legacy work.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NativeCavesCacheWork {
    pub handoffs: usize,
    pub moved_values: usize,
    pub cache_identity_preserved: bool,
    pub handoff_copy_values: usize,
    pub handoff_vector_attempts: usize,
    pub attempted_copies: usize,
    pub completed_copies: usize,
    pub cache_lookups: usize,
    pub cache_hits: usize,
    pub copied_values: usize,
    pub vector_attempts: usize,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NativeCavesInputs {
    pub legacy: Option<NativeSlopedWork>,
    pub shared: NativeCavesCacheWork,
    pub cavern: NativeCavernWork,
    pub synthetic_modeled_layers: usize,
    pub synthetic_semantic_values: usize,
    pub synthetic_vectors: usize,
}
impl NativeCavesInputs {
    pub fn canonical_layer_points(&self) -> usize {
        self.legacy.map_or(0, |w| w.inputs.canonical_layer_points)
            + self
                .cavern
                .inputs
                .leaves
                .iter()
                .map(|w| w.layer_samples)
                .sum::<usize>()
    }
    pub fn fresh_cavern_layer_points(&self) -> usize {
        self.cavern
            .inputs
            .leaves
            .iter()
            .map(|w| w.layer_samples)
            .sum()
    }
    pub fn semantic_values(&self) -> usize {
        self.legacy.map_or(0, |w| w.semantic_charges)
            + self.shared.copied_values
            + self.cavern.semantic_values
            + self.synthetic_semantic_values
    }
    pub fn vector_attempts(&self) -> usize {
        // Cavern report includes retained Sloped, shared outputs and leaf attempts.
        self.cavern.source_bound_vector_attempts() + self.synthetic_vectors
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NativeCavesWork {
    pub attempted_calls: usize,
    pub admitted_calls: usize,
    pub completed_calls: usize,
    pub returned_values: usize,
    pub reserved_layers: usize,
    pub reserved_semantic_values: usize,
    pub reserved_vectors: usize,
    pub charged_float_peak: usize,
    pub active_consumer: Option<CavesConsumer>,
    pub inputs: NativeCavesInputs,
}
trait Source {
    type Sloped;
    type Cavern;
    const CANONICAL: bool;
    fn surface(&mut self) -> Result<Self::Sloped, NativeCavesError>;
    fn selector(&mut self) -> Result<Self::Sloped, NativeCavesError>;
    fn cavern(&mut self) -> Result<Self::Cavern, NativeCavesError>;
    fn valid_sloped(&self, buffer: &Self::Sloped) -> bool;
    fn valid_cavern(&self, buffer: &Self::Cavern) -> bool;
    fn report(&self) -> NativeCavesInputs;
}
impl Source for SharedCavernBridge<'_> {
    type Sloped = NativeSlopedCheeseVolume;
    type Cavern = NativeCavernDensityVolume;
    const CANONICAL: bool = true;
    fn surface(&mut self) -> Result<Self::Sloped, NativeCavesError> {
        SharedCavernBridge::surface(self).map_err(NativeCavesError::Cavern)
    }
    fn selector(&mut self) -> Result<Self::Sloped, NativeCavesError> {
        SharedCavernBridge::selector(self).map_err(NativeCavesError::Cavern)
    }
    fn cavern(&mut self) -> Result<Self::Cavern, NativeCavesError> {
        SharedCavernBridge::cavern(self).map_err(NativeCavesError::Cavern)
    }
    fn valid_sloped(&self, v: &Self::Sloped) -> bool {
        let Ok(f) = CornerFrame::main(self.position()) else {
            return false;
        };
        v.seed() == self.seed()
            && v.position() == self.position()
            && v.origin() == f.origin
            && v.sizes() == f.sizes
            && v.steps() == [4, 8, 4]
            && v.values().len() == N
    }
    fn valid_cavern(&self, v: &Self::Cavern) -> bool {
        let Ok(f) = CornerFrame::main(self.position()) else {
            return false;
        };
        v.seed() == self.seed()
            && v.position() == self.position()
            && v.origin() == f.origin
            && v.sizes() == f.sizes
            && v.steps() == [4, 8, 4]
            && v.values().len() == N
    }
    fn report(&self) -> NativeCavesInputs {
        let cavern = self.work();
        NativeCavesInputs {
            legacy: cavern.inputs.nested,
            shared: self.cache_work(),
            cavern,
            ..Default::default()
        }
    }
}
// Retain only call counters. A full input report belongs to each returned snapshot,
// not to this record as an additional permanently blank copy.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Calls {
    attempted_calls: usize,
    admitted_calls: usize,
    completed_calls: usize,
    returned_values: usize,
    reserved_layers: usize,
    reserved_semantic_values: usize,
    reserved_vectors: usize,
    charged_float_peak: usize,
    active_consumer: Option<CavesConsumer>,
}
struct Controller<S: Source> {
    source: S,
    work: Calls,
    memory: NativeCavesMemory,
    failed: bool,
}
impl<S: Source> Controller<S> {
    fn new(
        source: S,
        limits: NativeCavesLimits,
        memory: NativeCavesMemory,
    ) -> Result<Self, NativeCavesError> {
        validate_limits(limits, memory)?;
        Ok(Self {
            source,
            work: Calls::default(),
            memory,
            failed: false,
        })
    }
    fn expected(&self) -> Option<CavesConsumer> {
        match self.work.completed_calls {
            0 => Some(CavesConsumer::SurfaceLeft),
            1 => Some(CavesConsumer::Selector),
            2 => Some(CavesConsumer::Cavern),
            _ => None,
        }
    }
    fn begin(&mut self, requested: CavesConsumer) -> Result<(), NativeCavesError> {
        if self.failed {
            return Err(NativeCavesError::FailedCarrier);
        }
        self.work.attempted_calls += 1;
        if self.expected() != Some(requested) {
            self.failed = true;
            return Err(NativeCavesError::Order {
                expected: self.expected(),
                requested,
            });
        }
        self.work.admitted_calls += 1;
        self.work.active_consumer = Some(requested);
        self.work.reserved_layers = 70500;
        self.work.reserved_semantic_values = 21 * N;
        self.work.reserved_vectors = 51;
        self.work.charged_float_peak = self.memory.float_payload_upper;
        Ok(())
    }
    fn finish<T>(&mut self, result: Result<T, NativeCavesError>) -> Result<T, NativeCavesError> {
        match result {
            Ok(v) => {
                let inputs = self.source.report();
                if inputs.canonical_layer_points() > 70500
                    || inputs.synthetic_modeled_layers > 70500
                    || inputs.semantic_values() > 21 * N
                    || inputs.vector_attempts() > 51
                {
                    self.failed = true;
                    return Err(NativeCavesError::Scope);
                }
                if S::CANONICAL
                    && self.work.completed_calls == 2
                    && (inputs.legacy.is_none_or(|legacy| {
                        inputs.canonical_layer_points()
                            != legacy.inputs.canonical_layer_points + 19600
                            || inputs.vector_attempts() != legacy.source_bound_vector_attempts() + 7
                    }) || inputs.semantic_values() != 21 * N
                        || inputs.shared.completed_copies != 2
                        || inputs.shared.handoffs != 1
                        || !inputs.shared.cache_identity_preserved
                        || inputs.shared.handoff_copy_values != 0
                        || inputs.shared.handoff_vector_attempts != 0)
                {
                    self.failed = true;
                    return Err(NativeCavesError::Scope);
                }
                self.work.completed_calls += 1;
                self.work.returned_values += N;
                Ok(v)
            }
            Err(e) => {
                self.failed = true;
                Err(e)
            }
        }
    }
    fn sloped(&mut self, consumer: CavesConsumer) -> Result<S::Sloped, NativeCavesError> {
        self.begin(consumer)?;
        let result = match consumer {
            CavesConsumer::SurfaceLeft => self.source.surface(),
            CavesConsumer::Selector => self.source.selector(),
            CavesConsumer::Cavern => Err(NativeCavesError::Scope),
        }
        .and_then(|v| {
            if self.source.valid_sloped(&v) {
                Ok(v)
            } else {
                Err(NativeCavesError::Scope)
            }
        });
        self.finish(result)
    }
    fn cavern(&mut self) -> Result<S::Cavern, NativeCavesError> {
        self.begin(CavesConsumer::Cavern)?;
        let result = self.source.cavern().and_then(|v| {
            if self.source.valid_cavern(&v) {
                Ok(v)
            } else {
                Err(NativeCavesError::Scope)
            }
        });
        self.finish(result)
    }
    fn snapshot(&self) -> NativeCavesWork {
        NativeCavesWork {
            attempted_calls: self.work.attempted_calls,
            admitted_calls: self.work.admitted_calls,
            completed_calls: self.work.completed_calls,
            returned_values: self.work.returned_values,
            reserved_layers: self.work.reserved_layers,
            reserved_semantic_values: self.work.reserved_semantic_values,
            reserved_vectors: self.work.reserved_vectors,
            charged_float_peak: self.work.charged_float_peak,
            active_consumer: self.work.active_consumer,
            inputs: self.source.report(),
        }
    }
}
pub struct BoundNormalNativeCavesContext<'a> {
    controller: Controller<SharedCavernBridge<'a>>,
}
impl<'a> BoundNormalNativeCavesContext<'a> {
    pub(crate) fn from_parts(
        inner: BoundNormalNativeSlopedCheese<'a>,
        limits: NativeCavesLimits,
        memory: NativeCavesMemory,
    ) -> Result<Self, NativeCavesError> {
        if memory != NativeCavesMemory::normal_overworld()? {
            return Err(NativeCavesError::Scope);
        }
        validate_limits(limits, memory)?;
        let source = SharedCavernBridge::new(inner, memory).map_err(NativeCavesError::Cavern)?;
        Ok(Self {
            controller: Controller::new(source, limits, memory)?,
        })
    }
    pub fn surface_input(&mut self) -> Result<NativeSlopedCheeseVolume, NativeCavesError> {
        self.controller.sloped(CavesConsumer::SurfaceLeft)
    }
    pub fn selector_input(&mut self) -> Result<NativeSlopedCheeseVolume, NativeCavesError> {
        self.controller.sloped(CavesConsumer::Selector)
    }
    pub fn cavern_density(&mut self) -> Result<NativeCavernDensityVolume, NativeCavesError> {
        self.controller.cavern()
    }
    pub fn seed(&self) -> i64 {
        self.controller.source.seed()
    }
    pub fn position(&self) -> ChunkPos {
        self.controller.source.position()
    }
    pub fn failed(&self) -> bool {
        self.controller.failed
    }
    pub fn work(&self) -> NativeCavesWork {
        self.controller.snapshot()
    }
    pub fn binding_work(&self) -> CornerBindingWork {
        self.controller.source.binding_work()
    }
    pub fn memory_plan(&self) -> NativeCavesMemory {
        self.controller.memory
    }
}

impl BoundNormalNativeCavesContext<'_> {
    pub(crate) fn roughness_leaf(
        &mut self,
        which: crate::normal_native_spaghetti_roughness::RoughnessLeaf,
    ) -> Result<
        crate::normal_native_spaghetti_roughness::CanonicalRoughnessLeaf,
        crate::normal_native_spaghetti_roughness::NativeRoughnessError,
    > {
        if self.failed() || self.controller.work.completed_calls != 1 {
            return Err(crate::normal_native_spaghetti_roughness::NativeRoughnessError::Scope);
        }
        self.controller.source.roughness_leaf(which)
    }
}

impl BoundNormalNativeCavesContext<'_> {
    pub(crate) fn spaghetti3d_leaf(
        &mut self,
        which: crate::normal_native_spaghetti3d::Spaghetti3dLeaf,
    ) -> Result<
        crate::normal_native_spaghetti3d::CanonicalSpaghetti3dLeaf,
        crate::normal_native_spaghetti3d::NativeSpaghetti3dError,
    > {
        if self.failed() || self.controller.work.completed_calls != 1 {
            return Err(crate::normal_native_spaghetti3d::NativeSpaghetti3dError::Scope);
        }
        self.controller.source.spaghetti3d_leaf(which)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Event {
        role: u32,
        tag: u32,
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Fault {
        None,
        Surface,
        Selector,
        Cavern,
        Identity,
        Length,
    }
    struct Buffer {
        role: CavesConsumer,
        tag: u32,
        values: Vec<f32>,
    }
    struct Fake {
        fault: Fault,
        tag: u32,
        calls: [usize; 3],
        allocations: usize,
        shared: NativeCavesCacheWork,
        modeled_layers: usize,
        modeled_semantic: usize,
        modeled_vectors: usize,
        events: [Event; 64],
        event_count: usize,
    }
    impl Fake {
        fn new(fault: Fault, tag: u32) -> Self {
            Self {
                fault,
                tag,
                calls: [0; 3],
                allocations: 0,
                shared: NativeCavesCacheWork::default(),
                modeled_layers: 0,
                modeled_semantic: 0,
                modeled_vectors: 0,
                events: [Event::default(); 64],
                event_count: 0,
            }
        }
        fn issue(&mut self, role: CavesConsumer) -> Result<Buffer, NativeCavesError> {
            let index = match role {
                CavesConsumer::SurfaceLeft => 0,
                CavesConsumer::Selector => 1,
                CavesConsumer::Cavern => 2,
            };
            self.calls[index] += 1;
            assert!(self.event_count < 64);
            self.events[self.event_count] = Event {
                role: index as u32,
                tag: self.tag,
            };
            self.event_count += 1;
            if (role == CavesConsumer::SurfaceLeft && self.fault == Fault::Surface)
                || (role == CavesConsumer::Selector && self.fault == Fault::Selector)
                || (role == CavesConsumer::Cavern && self.fault == Fault::Cavern)
            {
                return Err(NativeCavesError::Scope);
            }
            self.allocations += 1;
            let mut values = Vec::new();
            values
                .try_reserve_exact(N)
                .map_err(|_| NativeCavesError::Scope)?;
            values.resize(N, self.tag as f32);
            if index == 0 {
                self.modeled_layers = 50900;
                self.modeled_semantic = 8 * N;
                self.modeled_vectors = 44;
                self.shared.handoffs = 1;
                self.shared.moved_values = N;
                self.shared.cache_identity_preserved = true;
            } else {
                self.shared.attempted_copies += 1;
                self.shared.completed_copies += 1;
                self.shared.cache_lookups += 1;
                self.shared.cache_hits += 1;
                self.shared.copied_values += N;
                self.shared.vector_attempts += 1;
                self.modeled_vectors += if index == 1 { 1 } else { 6 };
                if index == 2 {
                    self.modeled_layers += 19600;
                    self.modeled_semantic += 11 * N;
                }
            }
            if self.fault == Fault::Length {
                let _ = values.pop();
            }
            Ok(Buffer {
                role,
                tag: if self.fault == Fault::Identity {
                    self.tag + 1
                } else {
                    self.tag
                },
                values,
            })
        }
    }
    impl Source for Fake {
        type Sloped = Buffer;
        type Cavern = Buffer;
        const CANONICAL: bool = false;
        fn surface(&mut self) -> Result<Buffer, NativeCavesError> {
            self.issue(CavesConsumer::SurfaceLeft)
        }
        fn selector(&mut self) -> Result<Buffer, NativeCavesError> {
            self.issue(CavesConsumer::Selector)
        }
        fn cavern(&mut self) -> Result<Buffer, NativeCavesError> {
            self.issue(CavesConsumer::Cavern)
        }
        fn valid_sloped(&self, v: &Buffer) -> bool {
            v.tag == self.tag
                && v.values.len() == N
                && matches!(v.role, CavesConsumer::SurfaceLeft | CavesConsumer::Selector)
        }
        fn valid_cavern(&self, v: &Buffer) -> bool {
            v.tag == self.tag && v.values.len() == N && v.role == CavesConsumer::Cavern
        }
        fn report(&self) -> NativeCavesInputs {
            NativeCavesInputs { shared:self.shared,
                cavern:NativeCavernWork {
                    inputs:crate::normal_native_cavern_density::CavernInputWork {
                        provenance:crate::normal_native_cavern_density::CavernWorkProvenance::SyntheticOperators,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                synthetic_modeled_layers:self.modeled_layers,
                synthetic_semantic_values:self.modeled_semantic,
                synthetic_vectors:self.modeled_vectors,
                ..Default::default() }
        }
    }
    fn fixture(fault: Fault, tag: u32) -> Result<Controller<Fake>, NativeCavesError> {
        let memory = NativeCavesMemory::normal_overworld()?;
        Controller::new(
            Fake::new(fault, tag),
            NativeCavesLimits::hard(memory),
            memory,
        )
    }
    fn metadata_and_aux() -> Result<(), NativeCavesError> {
        let memory = NativeCavesMemory::normal_overworld()?;
        let metadata = size_of::<Controller<Fake>>()
            + size_of::<[Buffer; 3]>()
            + size_of::<[NativeCavesWork; 2]>()
            + size_of::<NativeCavesInputs>();
        // Trace is embedded in Fake once; charge two full snapshots plus one
        // temporary source report, independently of compiler stack reuse.
        assert!(metadata <= 8192, "private metadata={metadata}");
        assert_eq!(size_of::<Event>(), 8);
        assert_eq!(size_of::<[Event; 64]>(), 512);
        let auxiliary = FLOAT + 32768 + 2 * 4900 + 8192;
        assert_eq!(auxiliary, 116640);
        assert!(auxiliary <= 131072);
        assert!(memory.private_metadata_upper <= 32768);
        assert_eq!(
            memory.logical_resident_upper,
            memory.existing_owner + memory.private_metadata_upper + FLOAT
        );
        eprintln!(
            "native caves private sizeof: {memory:?}; fixture metadata={metadata}; auxiliary={auxiliary}"
        );
        Ok(())
    }
    fn run_success(tag: u32) -> Result<Controller<Fake>, NativeCavesError> {
        let mut c = fixture(Fault::None, tag)?;
        let surface = c.sloped(CavesConsumer::SurfaceLeft)?;
        {
            let first = c.snapshot();
            assert_eq!(first.inputs.synthetic_modeled_layers, 50900);
            assert_eq!(
                (
                    first.reserved_layers,
                    first.reserved_semantic_values,
                    first.reserved_vectors
                ),
                (70500, 25725, 51)
            );
        }
        let selector = c.sloped(CavesConsumer::Selector)?;
        let cavern = c.cavern()?;
        assert_eq!(surface.values, selector.values);
        assert_eq!(surface.values, cavern.values);
        assert_ne!(surface.values.as_ptr(), selector.values.as_ptr());
        assert_ne!(selector.values.as_ptr(), cavern.values.as_ptr());
        let mut frozen = c.snapshot();
        assert_eq!((frozen.completed_calls, frozen.returned_values), (3, 3 * N));
        assert_eq!(frozen.inputs.canonical_layer_points(), 0);
        assert_eq!(frozen.inputs.synthetic_modeled_layers, 70500);
        assert_eq!(frozen.inputs.semantic_values(), 25725);
        assert_eq!(frozen.inputs.vector_attempts(), 51);
        assert_eq!(frozen.inputs.shared.handoffs, 1);
        assert_eq!(frozen.inputs.shared.handoff_copy_values, 0);
        assert_eq!(frozen.inputs.shared.handoff_vector_attempts, 0);
        assert_eq!(frozen.inputs.shared.completed_copies, 2);
        assert_eq!(c.source.calls, [1; 3]);
        assert_eq!(c.source.allocations, 3);
        assert_eq!(c.source.event_count, 3);
        for (i, event) in c.source.events[..3].iter().enumerate() {
            assert_eq!((event.role, event.tag), (i as u32, tag));
        }
        let prior = surface.values[0].to_bits();
        assert_eq!(
            c.sloped(CavesConsumer::SurfaceLeft).err(),
            Some(NativeCavesError::Order {
                expected: None,
                requested: CavesConsumer::SurfaceLeft
            })
        );
        frozen.attempted_calls += 1;
        assert_eq!(c.snapshot(), frozen);
        assert_eq!(c.cavern().err(), Some(NativeCavesError::FailedCarrier));
        assert_eq!(c.snapshot(), frozen);
        assert_eq!(surface.values[0].to_bits(), prior);
        Ok(c)
    }
    #[test]
    fn native_caves_shared_context_order_handoff_and_custody() -> Result<(), NativeCavesError> {
        metadata_and_aux()?;
        for tag in [1, 7] {
            let _closed = run_success(tag)?;
        }
        Ok(())
    }
    #[test]
    fn native_caves_shared_context_limits_faults_and_terminal() -> Result<(), NativeCavesError> {
        metadata_and_aux()?;
        let memory = NativeCavesMemory::normal_overworld()?;
        let caps = NativeCavesLimits::hard(memory);
        let mut fixtures = 2; // Two successful fixtures in the companion case.
        {
            let _baseline = run_success(2)?;
        }
        fixtures += 1;
        for (i, hard) in caps.maxima.into_iter().enumerate() {
            for value in [0, hard - 1] {
                let mut bad = caps;
                bad.maxima[i] = value;
                assert_eq!(
                    preflight(
                        ChunkPos { x: 0, z: 0 },
                        PlanarTerrainContext::UnblendedCacheEnabled,
                        bad
                    )
                    .err(),
                    Some(NativeCavesError::InvalidLimit(LIMITS[i]))
                );
                // Outer preflight occurs before canonical binding; no Source or payload.
                fixtures += 1;
            }
        }
        for mode in 0..8 {
            let fault = match mode {
                3 => Fault::Surface,
                4 => Fault::Selector,
                5 => Fault::Cavern,
                6 => Fault::Identity,
                7 => Fault::Length,
                _ => Fault::None,
            };
            let mut c = fixture(fault, 3)?;
            let mut prior = None;
            let error = match mode {
                0 => c.sloped(CavesConsumer::Selector).err(),
                1 => {
                    prior = Some(c.sloped(CavesConsumer::SurfaceLeft)?);
                    c.cavern().err()
                }
                2 => {
                    prior = Some(c.sloped(CavesConsumer::SurfaceLeft)?);
                    c.sloped(CavesConsumer::SurfaceLeft).err()
                }
                3 | 6 | 7 => c.sloped(CavesConsumer::SurfaceLeft).err(),
                4 => {
                    prior = Some(c.sloped(CavesConsumer::SurfaceLeft)?);
                    c.sloped(CavesConsumer::Selector).err()
                }
                _ => {
                    prior = Some(c.sloped(CavesConsumer::SurfaceLeft)?);
                    let _selector = c.sloped(CavesConsumer::Selector)?;
                    c.cavern().err()
                }
            };
            assert!(error.is_some());
            assert!(c.failed);
            let frozen = c.snapshot();
            let calls = c.source.calls;
            let alloc = c.source.allocations;
            assert_eq!(
                c.sloped(CavesConsumer::SurfaceLeft).err(),
                Some(NativeCavesError::FailedCarrier)
            );
            assert_eq!(
                c.sloped(CavesConsumer::Selector).err(),
                Some(NativeCavesError::FailedCarrier)
            );
            assert_eq!(c.cavern().err(), Some(NativeCavesError::FailedCarrier));
            assert_eq!(c.snapshot(), frozen);
            assert_eq!(c.source.calls, calls);
            assert_eq!(c.source.allocations, alloc);
            if let Some(prior) = prior {
                assert_eq!(prior.values[0], 3.0);
            }
            if mode == 3 {
                assert_eq!(c.source.calls, [1, 0, 0]);
                assert_eq!(frozen.completed_calls, 0);
            }
            fixtures += 1;
        }
        let _terminal = run_success(4)?;
        fixtures += 1;
        assert_eq!(fixtures, 36);
        assert_eq!(fixtures * 3 * N, 132300);
        assert_eq!(fixtures * 21 * N, 926100);
        Ok(())
    }
}
