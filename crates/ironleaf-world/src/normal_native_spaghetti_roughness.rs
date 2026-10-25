//! Closed cached native roughness inputs; not complete entrances or final density.
use crate::{
    normal_corner_coordinates::CornerBindingWork,
    normal_corner_volume::{
        CornerFrame, NormalCornerError, NormalCornerLayout, NormalCornerLimits, NormalCornerWork,
        NormalNoiseLattice,
    },
    normal_native_cavern_density::NativeCavernDensityVolume,
    normal_native_caves_context::{
        BoundNormalNativeCavesContext, NativeCavesError, NativeCavesMemory, NativeCavesWork,
    },
    normal_native_sloped_cheese::NativeSlopedCheeseVolume,
    normal_planar_terrain::PlanarTerrainContext,
    world_random_state::StateError,
};
use core::mem::size_of;
use ironleaf_model::ChunkPos;
const N: usize = 1225;
const NB: usize = 4900;
const FLOAT: usize = 80580;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoughnessRole {
    Surface,
    EntranceRoughness,
    Selector,
    Cavern,
    UndergroundRoughness,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoughnessStage {
    Idle,
    Modulator,
    MapScale,
    MapBias,
    Raw,
    Abs,
    RawBias,
    Product,
    Copy,
    Complete,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoughnessLimit {
    Services,
    Returns,
    Lookups,
    Fills,
    Copies,
    Leaves,
    RoughLayers,
    WholeLayers,
    Semantic,
    Vectors,
    Float,
    Metadata,
    Resident,
}
const LIMITS: [RoughnessLimit; 13] = [
    RoughnessLimit::Services,
    RoughnessLimit::Returns,
    RoughnessLimit::Lookups,
    RoughnessLimit::Fills,
    RoughnessLimit::Copies,
    RoughnessLimit::Leaves,
    RoughnessLimit::RoughLayers,
    RoughnessLimit::WholeLayers,
    RoughnessLimit::Semantic,
    RoughnessLimit::Vectors,
    RoughnessLimit::Float,
    RoughnessLimit::Metadata,
    RoughnessLimit::Resident,
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeRoughnessError {
    Context,
    Frame(NormalCornerError),
    Inner(NativeCavesError),
    State(StateError),
    Native(NormalCornerError),
    InvalidLimit(RoughnessLimit),
    Scope,
    ArithmeticOverflow,
    AllocationCapacity,
    FailedCarrier,
    Order {
        expected: Option<RoughnessRole>,
        requested: RoughnessRole,
    },
    NonFinite {
        stage: RoughnessStage,
        index: usize,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RoughnessLeaf {
    Modulator,
    Raw,
}
impl RoughnessLeaf {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Modulator => "minecraft:spaghetti_roughness_modulator",
            Self::Raw => "minecraft:spaghetti_roughness",
        }
    }
    pub(crate) fn limits(self) -> NormalCornerLimits {
        NormalCornerLimits {
            maximum_output_values: N,
            maximum_layer_samples: 2 * N,
            maximum_parameter_sets: 2,
            maximum_coordinate_admissions: 12 + 6 * N,
            maximum_weighted_additions: 2 * N,
            maximum_output_payload_bytes: NB,
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Modulator => 0,
            Self::Raw => 1,
        }
    }
    fn expected(self) -> NormalCornerWork {
        NormalCornerWork {
            output_values: N,
            layer_samples: 2 * N,
            parameter_sets: 2,
            coordinate_admissions: 12 + 6 * N,
            weighted_additions: 2 * N,
        }
    }
}
pub(crate) struct CanonicalRoughnessLeaf {
    pub(crate) seed: i64,
    pub(crate) position: ChunkPos,
    pub(crate) leaf: RoughnessLeaf,
    pub(crate) lattice: NormalNoiseLattice,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum RoughnessProvenance {
    #[default]
    CanonicalNative,
    SyntheticOperators,
}
#[derive(Debug)]
pub struct NativeSpaghettiRoughnessVolume {
    seed: i64,
    position: ChunkPos,
    frame: CornerFrame,
    provenance: RoughnessProvenance,
    values: Vec<f32>,
}
impl NativeSpaghettiRoughnessVolume {
    pub const fn phase() -> &'static str {
        "ironleaf:overworld/native_cached_spaghetti_roughness_pre_entrances"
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
    pub fn provenance(&self) -> RoughnessProvenance {
        self.provenance
    }
    pub fn values(&self) -> &[f32] {
        &self.values
    }
    pub fn value(&self, x: u8, y: u8, z: u8) -> Option<f32> {
        if x >= 5 || y >= 49 || z >= 5 {
            None
        } else {
            Some(self.values[self.frame.index(x as usize, y as usize, z as usize)])
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeRoughnessMemory {
    pub existing_owner: usize,
    pub private_metadata_upper: usize,
    pub cold_staging: usize,
    pub float_payload_upper: usize,
    pub logical_resident_upper: usize,
}
impl NativeRoughnessMemory {
    pub fn normal_overworld() -> Result<Self, NativeRoughnessError> {
        let old = NativeCavesMemory::normal_overworld().map_err(NativeRoughnessError::Inner)?;
        let prefix = old
            .private_metadata_upper
            .checked_sub(size_of::<BoundNormalNativeCavesContext<'_>>())
            .ok_or(NativeRoughnessError::ArithmeticOverflow)?;
        let h = [
            prefix,
            size_of::<BoundNormalNativeSpaghettiRoughnessContext<'_>>(),
            size_of::<[NativeSpaghettiRoughnessVolume; 2]>(),
            size_of::<Vec<f32>>(),
            size_of::<CanonicalRoughnessLeaf>(),
            size_of::<RoughnessWork>(),
            size_of::<NativeCavesWork>(),
        ]
        .into_iter()
        .try_fold(0_usize, |a, b| a.checked_add(b))
        .ok_or(NativeRoughnessError::ArithmeticOverflow)?;
        let resident = old
            .existing_owner
            .checked_add(h)
            .and_then(|v| v.checked_add(FLOAT.max(old.cold_staging)))
            .ok_or(NativeRoughnessError::ArithmeticOverflow)?;
        let guard = old
            .existing_owner
            .checked_add(24576)
            .and_then(|v| v.checked_add(FLOAT))
            .ok_or(NativeRoughnessError::ArithmeticOverflow)?;
        if h > 24576
            || resident > guard
            || old.float_payload_upper != 65880
            || old.cold_staging != 36608
        {
            return Err(NativeRoughnessError::Scope);
        }
        Ok(Self {
            existing_owner: old.existing_owner,
            private_metadata_upper: h,
            cold_staging: old.cold_staging,
            float_payload_upper: FLOAT,
            logical_resident_upper: resident,
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeRoughnessLimits {
    pub maxima: [usize; 13],
}
impl NativeRoughnessLimits {
    fn hard(m: NativeRoughnessMemory) -> Self {
        Self {
            maxima: [
                5,
                5 * N,
                2,
                1,
                2 * N,
                2,
                4 * N,
                75400,
                30 * N,
                57,
                FLOAT,
                m.private_metadata_upper,
                m.logical_resident_upper,
            ],
        }
    }
    pub fn maximum() -> Result<Self, NativeRoughnessError> {
        Ok(Self::hard(NativeRoughnessMemory::normal_overworld()?))
    }
}
fn validate_limits(
    limits: NativeRoughnessLimits,
    m: NativeRoughnessMemory,
) -> Result<(), NativeRoughnessError> {
    for (i, (actual, hard)) in limits
        .maxima
        .into_iter()
        .zip(NativeRoughnessLimits::hard(m).maxima)
        .enumerate()
    {
        if actual != hard {
            return Err(NativeRoughnessError::InvalidLimit(LIMITS[i]));
        }
    }
    Ok(())
}
pub(crate) fn preflight(
    position: ChunkPos,
    context: PlanarTerrainContext,
    limits: NativeRoughnessLimits,
) -> Result<NativeRoughnessMemory, NativeRoughnessError> {
    if context != PlanarTerrainContext::UnblendedCacheEnabled {
        return Err(NativeRoughnessError::Context);
    }
    CornerFrame::main(position).map_err(NativeRoughnessError::Frame)?;
    let m = NativeRoughnessMemory::normal_overworld()?;
    validate_limits(limits, m)?;
    Ok(m)
}
/// Compact retained-child summary; the full child report is available separately.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RoughnessInnerWork {
    pub attempted: usize,
    pub completed: usize,
    pub returned: usize,
    pub canonical_layers: usize,
    pub modeled_layers: usize,
    pub semantic_values: usize,
    pub vector_attempts: usize,
    pub sloped_fills: usize,
    pub sloped_hits: usize,
    pub sloped_copies: usize,
}
impl RoughnessInnerWork {
    fn canonical(w: NativeCavesWork) -> Self {
        let old = w.inputs.legacy;
        Self {
            attempted: w.attempted_calls,
            completed: w.completed_calls,
            returned: w.returned_values,
            canonical_layers: w.inputs.canonical_layer_points(),
            modeled_layers: 0,
            semantic_values: w.inputs.semantic_values(),
            vector_attempts: w.inputs.vector_attempts(),
            sloped_fills: old.map_or(0, |v| v.cache_fills),
            sloped_hits: old.map_or(0, |v| v.cache_hits) + w.inputs.shared.cache_hits,
            sloped_copies: old.map_or(0, |v| v.copied_values) + w.inputs.shared.copied_values,
        }
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RoughnessWork {
    pub attempted_reads: usize,
    pub admitted_reads: usize,
    pub completed_reads: usize,
    pub cache_lookups: usize,
    pub cache_fill_attempts: usize,
    pub cache_fills: usize,
    pub cache_hits: usize,
    pub copied_values: usize,
    pub leaf_calls: usize,
    pub leaves: [NormalCornerWork; 2],
    pub canonical_layer_points: usize,
    pub modeled_layer_points: usize,
    pub leaf_copy_values: usize,
    pub operator_values: [usize; 5],
    pub semantic_values: usize,
    pub own_vector_attempts: usize,
    pub failed_native_layer_upper: usize,
    pub failed_lookup_upper: usize,
    pub failed_remaining_values: usize,
    pub active_stage: Option<RoughnessStage>,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NativeRoughnessWork {
    pub attempted_calls: usize,
    pub admitted_calls: usize,
    pub completed_calls: usize,
    pub returned_values: usize,
    pub active_role: Option<RoughnessRole>,
    pub failed_inner_layer_upper: usize,
    pub reserved_layers: usize,
    pub reserved_semantic_values: usize,
    pub reserved_vectors: usize,
    pub charged_float_peak: usize,
    pub provenance: RoughnessProvenance,
    pub inner: RoughnessInnerWork,
    pub roughness: RoughnessWork,
}
impl NativeRoughnessWork {
    pub fn canonical_layer_points(&self) -> usize {
        self.inner.canonical_layers + self.roughness.canonical_layer_points
    }
    pub fn modeled_layer_points(&self) -> usize {
        self.inner.modeled_layers + self.roughness.modeled_layer_points
    }
    pub fn semantic_values(&self) -> usize {
        self.inner.semantic_values + self.roughness.semantic_values
    }
    pub fn vector_attempts(&self) -> usize {
        self.inner.vector_attempts + self.roughness.own_vector_attempts + self.roughness.leaf_calls
    }
}
trait Source {
    type Sloped;
    type Cavern;
    type Leaf;
    const CANONICAL: bool;
    fn seed(&self) -> i64;
    fn position(&self) -> ChunkPos;
    fn surface(&mut self) -> Result<Self::Sloped, NativeRoughnessError>;
    fn selector(&mut self) -> Result<Self::Sloped, NativeRoughnessError>;
    fn cavern(&mut self) -> Result<Self::Cavern, NativeRoughnessError>;
    fn valid_sloped(&self, v: &Self::Sloped) -> bool;
    fn valid_cavern(&self, v: &Self::Cavern) -> bool;
    fn leaf(&mut self, which: RoughnessLeaf) -> Result<Self::Leaf, NativeRoughnessError>;
    fn valid_leaf(&self, v: &Self::Leaf, which: RoughnessLeaf) -> bool;
    fn values(v: &Self::Leaf) -> &[f32];
    fn leaf_work(v: &Self::Leaf) -> NormalCornerWork;
    fn report(&self) -> RoughnessInnerWork;
    fn event(&mut self, stage: RoughnessStage) -> Result<(), NativeRoughnessError>;
}
struct CanonicalSource<'a> {
    inner: BoundNormalNativeCavesContext<'a>,
}
impl Source for CanonicalSource<'_> {
    type Sloped = NativeSlopedCheeseVolume;
    type Cavern = NativeCavernDensityVolume;
    type Leaf = CanonicalRoughnessLeaf;
    const CANONICAL: bool = true;
    fn seed(&self) -> i64 {
        self.inner.seed()
    }
    fn position(&self) -> ChunkPos {
        self.inner.position()
    }
    fn surface(&mut self) -> Result<Self::Sloped, NativeRoughnessError> {
        self.inner
            .surface_input()
            .map_err(NativeRoughnessError::Inner)
    }
    fn selector(&mut self) -> Result<Self::Sloped, NativeRoughnessError> {
        self.inner
            .selector_input()
            .map_err(NativeRoughnessError::Inner)
    }
    fn cavern(&mut self) -> Result<Self::Cavern, NativeRoughnessError> {
        self.inner
            .cavern_density()
            .map_err(NativeRoughnessError::Inner)
    }
    fn valid_sloped(&self, v: &Self::Sloped) -> bool {
        v.seed() == self.seed()
            && v.position() == self.position()
            && v.sizes() == [5, 49, 5]
            && v.steps() == [4, 8, 4]
            && v.values().len() == N
    }
    fn valid_cavern(&self, v: &Self::Cavern) -> bool {
        v.seed() == self.seed()
            && v.position() == self.position()
            && v.sizes() == [5, 49, 5]
            && v.steps() == [4, 8, 4]
            && v.values().len() == N
    }
    fn leaf(&mut self, which: RoughnessLeaf) -> Result<Self::Leaf, NativeRoughnessError> {
        self.inner.roughness_leaf(which)
    }
    fn valid_leaf(&self, v: &Self::Leaf, which: RoughnessLeaf) -> bool {
        let Ok(f) = CornerFrame::main(self.position()) else {
            return false;
        };
        v.seed == self.seed()
            && v.position == self.position()
            && v.leaf == which
            && v.lattice.layout() == NormalCornerLayout::MainCorners
            && v.lattice.position() == self.position()
            && v.lattice.origin() == f.origin
            && v.lattice.sizes() == f.sizes
            && v.lattice.steps() == [4, 8, 4]
    }
    fn values(v: &Self::Leaf) -> &[f32] {
        v.lattice.values()
    }
    fn leaf_work(v: &Self::Leaf) -> NormalCornerWork {
        v.lattice.work()
    }
    fn report(&self) -> RoughnessInnerWork {
        RoughnessInnerWork::canonical(self.inner.work())
    }
    fn event(&mut self, _stage: RoughnessStage) -> Result<(), NativeRoughnessError> {
        Ok(())
    }
}
#[derive(Default)]
struct Calls {
    attempted: usize,
    admitted: usize,
    completed: usize,
    returned: usize,
    active: Option<RoughnessRole>,
    failed_inner_layer_upper: usize,
}
struct Engine<S: Source> {
    source: S,
    frame: CornerFrame,
    memory: NativeRoughnessMemory,
    calls: Calls,
    rough: RoughnessWork,
    cache: Option<Vec<f32>>,
    failed: bool,
}
impl<S: Source> Engine<S> {
    fn new(
        source: S,
        limits: NativeRoughnessLimits,
        memory: NativeRoughnessMemory,
    ) -> Result<Self, NativeRoughnessError> {
        validate_limits(limits, memory)?;
        let frame = CornerFrame::main(source.position()).map_err(NativeRoughnessError::Frame)?;
        if source.report().attempted != 0 {
            return Err(NativeRoughnessError::Scope);
        }
        Ok(Self {
            source,
            frame,
            memory,
            calls: Calls::default(),
            rough: RoughnessWork::default(),
            cache: None,
            failed: false,
        })
    }
    fn expected(&self) -> Option<RoughnessRole> {
        match self.calls.completed {
            0 => Some(RoughnessRole::Surface),
            1 => Some(RoughnessRole::EntranceRoughness),
            2 => Some(RoughnessRole::Selector),
            3 => Some(RoughnessRole::Cavern),
            4 => Some(RoughnessRole::UndergroundRoughness),
            _ => None,
        }
    }
    fn begin(&mut self, role: RoughnessRole) -> Result<(), NativeRoughnessError> {
        if self.failed {
            return Err(NativeRoughnessError::FailedCarrier);
        }
        self.calls.attempted += 1;
        if self.expected() != Some(role) {
            self.failed = true;
            return Err(NativeRoughnessError::Order {
                expected: self.expected(),
                requested: role,
            });
        }
        self.calls.admitted += 1;
        self.calls.active = Some(role);
        self.calls.failed_inner_layer_upper = match role {
            RoughnessRole::Surface => 50900,
            RoughnessRole::Cavern => 19600,
            _ => 0,
        };
        Ok(())
    }
    fn finish<T>(
        &mut self,
        result: Result<T, NativeRoughnessError>,
    ) -> Result<T, NativeRoughnessError> {
        let result = result.and_then(|value| {
            let w = self.snapshot();
            if w.canonical_layer_points() > 75400
                || w.modeled_layer_points() > 75400
                || w.semantic_values() > 30 * N
                || w.vector_attempts() > 57
            {
                return Err(NativeRoughnessError::Scope);
            }
            if self.calls.completed == 4
                && (w.inner.completed != 3
                    || self.rough.completed_reads != 2
                    || self.rough.cache_fills != 1
                    || self.rough.cache_hits != 1
                    || self.rough.copied_values != 2 * N
                    || self.rough.operator_values != [N; 5]
                    || self.rough.leaf_copy_values != 2 * N
                    || w.semantic_values() != 30 * N
                    || w.vector_attempts() != w.inner.vector_attempts + 6
                    || (S::CANONICAL
                        && w.canonical_layer_points() != w.inner.canonical_layers + 4 * N))
            {
                return Err(NativeRoughnessError::Scope);
            }
            Ok(value)
        });
        match result {
            Ok(v) => {
                self.calls.completed += 1;
                self.calls.returned += N;
                self.calls.failed_inner_layer_upper = 0;
                Ok(v)
            }
            Err(e) => {
                self.failed = true;
                Err(e)
            }
        }
    }
    fn sloped(&mut self, role: RoughnessRole) -> Result<S::Sloped, NativeRoughnessError> {
        self.begin(role)?;
        let result = match role {
            RoughnessRole::Surface => self.source.surface(),
            RoughnessRole::Selector => self.source.selector(),
            _ => Err(NativeRoughnessError::Scope),
        }
        .and_then(|v| {
            if self.source.valid_sloped(&v) {
                Ok(v)
            } else {
                Err(NativeRoughnessError::Scope)
            }
        });
        self.finish(result)
    }
    fn cavern(&mut self) -> Result<S::Cavern, NativeRoughnessError> {
        self.begin(RoughnessRole::Cavern)?;
        let result = self.source.cavern().and_then(|v| {
            if self.source.valid_cavern(&v) {
                Ok(v)
            } else {
                Err(NativeRoughnessError::Scope)
            }
        });
        self.finish(result)
    }
    fn allocate(&mut self) -> Result<Vec<f32>, NativeRoughnessError> {
        self.rough.own_vector_attempts += 1;
        if self.rough.own_vector_attempts > 4 {
            return Err(NativeRoughnessError::Scope);
        }
        let mut v = Vec::new();
        v.try_reserve_exact(N)
            .map_err(|_| NativeRoughnessError::AllocationCapacity)?;
        v.resize(N, 0.0);
        Ok(v)
    }
    fn leaf(&mut self, which: RoughnessLeaf) -> Result<S::Leaf, NativeRoughnessError> {
        if self.rough.leaf_calls >= 2 {
            return Err(NativeRoughnessError::Scope);
        }
        self.rough.leaf_calls += 1;
        self.rough.active_stage = Some(if which == RoughnessLeaf::Modulator {
            RoughnessStage::Modulator
        } else {
            RoughnessStage::Raw
        });
        self.rough.failed_native_layer_upper = 2 * N;
        self.rough.failed_lookup_upper = 1;
        let v = self.source.leaf(which)?;
        if !self.source.valid_leaf(&v, which)
            || S::values(&v).len() != N
            || S::leaf_work(&v) != which.expected()
        {
            return Err(NativeRoughnessError::Scope);
        }
        self.rough.leaves[which.index()] = S::leaf_work(&v);
        if S::CANONICAL {
            self.rough.canonical_layer_points += 2 * N;
        } else {
            self.rough.modeled_layer_points += 2 * N;
        }
        self.rough.failed_native_layer_upper = 0;
        self.rough.failed_lookup_upper = 0;
        Ok(v)
    }
    fn copy_leaf(&mut self, out: &mut [f32], v: &S::Leaf) {
        out.copy_from_slice(S::values(v));
        self.rough.leaf_copy_values += N;
        self.rough.semantic_values += N;
    }
    fn pass(
        &mut self,
        out: &mut [f32],
        stage: RoughnessStage,
        slot: usize,
        mut op: impl FnMut(usize, f32) -> f32,
    ) -> Result<(), NativeRoughnessError> {
        self.rough.active_stage = Some(stage);
        self.rough.failed_remaining_values = N;
        self.source.event(stage)?;
        for (i, v) in out.iter_mut().enumerate() {
            let next = op(i, *v);
            if !next.is_finite() {
                return Err(NativeRoughnessError::NonFinite { stage, index: i });
            }
            *v = next;
            self.rough.operator_values[slot] += 1;
            self.rough.semantic_values += 1;
            self.rough.failed_remaining_values -= 1;
        }
        Ok(())
    }
    fn roughness(
        &mut self,
        role: RoughnessRole,
    ) -> Result<NativeSpaghettiRoughnessVolume, NativeRoughnessError> {
        self.begin(role)?;
        self.rough.attempted_reads += 1;
        let result = self.roughness_inner();
        self.finish(result)
    }
    fn roughness_inner(&mut self) -> Result<NativeSpaghettiRoughnessVolume, NativeRoughnessError> {
        if self.rough.cache_lookups >= 2 {
            return Err(NativeRoughnessError::Scope);
        }
        self.rough.cache_lookups += 1;
        self.rough.admitted_reads += 1;
        let mut out = self.allocate()?;
        if self.cache.is_none() {
            if self.rough.cache_fill_attempts != 0 {
                return Err(NativeRoughnessError::Scope);
            }
            self.rough.cache_fill_attempts += 1;
            let mut candidate = self.allocate()?;
            let source = self.leaf(RoughnessLeaf::Modulator)?;
            self.copy_leaf(&mut candidate, &source);
            drop(source);
            let [factor, bias] = crate::overworld_cave_entrances::mapping(-1.0, 1.0, 0.0, -0.1);
            self.pass(&mut candidate, RoughnessStage::MapScale, 0, |_, v| {
                v * factor
            })?;
            self.pass(&mut candidate, RoughnessStage::MapBias, 1, |_, v| v + bias)?;
            let mut work = self.allocate()?;
            let source = self.leaf(RoughnessLeaf::Raw)?;
            self.copy_leaf(&mut work, &source);
            drop(source);
            self.pass(&mut work, RoughnessStage::Abs, 2, |_, v| v.abs())?;
            self.pass(&mut work, RoughnessStage::RawBias, 3, |_, v| v + (-0.4_f32))?;
            self.pass(&mut candidate, RoughnessStage::Product, 4, |i, v| {
                v * work[i]
            })?;
            drop(work);
            self.cache = Some(candidate);
            self.rough.cache_fills += 1;
        } else {
            self.rough.cache_hits += 1;
        }
        self.rough.active_stage = Some(RoughnessStage::Copy);
        self.rough.failed_remaining_values = N;
        self.source.event(RoughnessStage::Copy)?;
        out.copy_from_slice(self.cache.as_ref().ok_or(NativeRoughnessError::Scope)?);
        self.rough.copied_values += N;
        self.rough.semantic_values += N;
        self.rough.completed_reads += 1;
        self.rough.failed_remaining_values = 0;
        self.rough.active_stage = Some(RoughnessStage::Complete);
        Ok(NativeSpaghettiRoughnessVolume {
            seed: self.source.seed(),
            position: self.source.position(),
            frame: self.frame,
            provenance: if S::CANONICAL {
                RoughnessProvenance::CanonicalNative
            } else {
                RoughnessProvenance::SyntheticOperators
            },
            values: out,
        })
    }
    fn snapshot(&self) -> NativeRoughnessWork {
        NativeRoughnessWork {
            attempted_calls: self.calls.attempted,
            admitted_calls: self.calls.admitted,
            completed_calls: self.calls.completed,
            returned_values: self.calls.returned,
            active_role: self.calls.active,
            failed_inner_layer_upper: self.calls.failed_inner_layer_upper,
            reserved_layers: if self.calls.admitted > 0 { 75400 } else { 0 },
            reserved_semantic_values: if self.calls.admitted > 0 { 30 * N } else { 0 },
            reserved_vectors: if self.calls.admitted > 0 { 57 } else { 0 },
            charged_float_peak: if self.calls.admitted > 0 {
                self.memory.float_payload_upper
            } else {
                0
            },
            provenance: if S::CANONICAL {
                RoughnessProvenance::CanonicalNative
            } else {
                RoughnessProvenance::SyntheticOperators
            },
            inner: self.source.report(),
            roughness: self.rough,
        }
    }
}
pub struct BoundNormalNativeSpaghettiRoughnessContext<'a> {
    engine: Engine<CanonicalSource<'a>>,
}
impl<'a> BoundNormalNativeSpaghettiRoughnessContext<'a> {
    pub(crate) fn from_parts(
        inner: BoundNormalNativeCavesContext<'a>,
        limits: NativeRoughnessLimits,
        memory: NativeRoughnessMemory,
    ) -> Result<Self, NativeRoughnessError> {
        if memory != NativeRoughnessMemory::normal_overworld()?
            || inner.failed()
            || inner.work().attempted_calls != 0
        {
            return Err(NativeRoughnessError::Scope);
        }
        Ok(Self {
            engine: Engine::new(CanonicalSource { inner }, limits, memory)?,
        })
    }
    pub fn surface_input(&mut self) -> Result<NativeSlopedCheeseVolume, NativeRoughnessError> {
        self.engine.sloped(RoughnessRole::Surface)
    }
    pub fn entrance_roughness(
        &mut self,
    ) -> Result<NativeSpaghettiRoughnessVolume, NativeRoughnessError> {
        self.engine.roughness(RoughnessRole::EntranceRoughness)
    }
    pub fn selector_input(&mut self) -> Result<NativeSlopedCheeseVolume, NativeRoughnessError> {
        self.engine.sloped(RoughnessRole::Selector)
    }
    pub fn cavern_density(&mut self) -> Result<NativeCavernDensityVolume, NativeRoughnessError> {
        self.engine.cavern()
    }
    pub fn underground_roughness(
        &mut self,
    ) -> Result<NativeSpaghettiRoughnessVolume, NativeRoughnessError> {
        self.engine.roughness(RoughnessRole::UndergroundRoughness)
    }
    pub fn seed(&self) -> i64 {
        self.engine.source.seed()
    }
    pub fn position(&self) -> ChunkPos {
        self.engine.source.position()
    }
    pub fn failed(&self) -> bool {
        self.engine.failed
    }
    pub fn work(&self) -> NativeRoughnessWork {
        self.engine.snapshot()
    }
    pub fn inner_work(&self) -> NativeCavesWork {
        self.engine.source.inner.work()
    }
    pub fn binding_work(&self) -> CornerBindingWork {
        self.engine.source.inner.binding_work()
    }
    pub fn memory_plan(&self) -> NativeRoughnessMemory {
        self.engine.memory
    }
}

impl BoundNormalNativeSpaghettiRoughnessContext<'_> {
    pub(crate) fn spaghetti3d_leaf(
        &mut self,
        which: crate::normal_native_spaghetti3d::Spaghetti3dLeaf,
    ) -> Result<
        crate::normal_native_spaghetti3d::CanonicalSpaghetti3dLeaf,
        crate::normal_native_spaghetti3d::NativeSpaghetti3dError,
    > {
        if self.failed() || self.engine.calls.completed != 2 {
            return Err(crate::normal_native_spaghetti3d::NativeSpaghetti3dError::Scope);
        }
        self.engine.source.inner.spaghetti3d_leaf(which)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Event {
        stage: u32,
        padding: u32,
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Fault {
        None,
        Surface,
        Modulator,
        Raw,
        Selector,
        Cavern,
        Hit,
        Identity,
        Length,
        NonFinite,
    }
    struct Buffer {
        kind: u8,
        tag: u32,
        values: Vec<f32>,
    }
    struct Fake {
        tag: u32,
        fault: Fault,
        inner: RoughnessInnerWork,
        calls: [usize; 3],
        leaves: [usize; 2],
        events: [Event; 64],
        event_count: usize,
        copy_events: usize,
        allocations: usize,
    }
    impl Fake {
        fn new(fault: Fault, tag: u32) -> Self {
            Self {
                tag,
                fault,
                inner: RoughnessInnerWork::default(),
                calls: [0; 3],
                leaves: [0; 2],
                events: [Event::default(); 64],
                event_count: 0,
                copy_events: 0,
                allocations: 0,
            }
        }
        fn values(which: RoughnessLeaf, index: usize) -> f32 {
            match which {
                RoughnessLeaf::Modulator => [-1.0, 1.0, 0.0, -2.0, 2.0, 0.5][index % 6],
                RoughnessLeaf::Raw => [0.4, -0.4, 0.0, 1.0, -1.0, 2.0][index % 6],
            }
        }
        fn buffer(&mut self, kind: u8) -> Result<Buffer, NativeRoughnessError> {
            self.allocations += 1;
            let mut values = Vec::new();
            values
                .try_reserve_exact(N)
                .map_err(|_| NativeRoughnessError::AllocationCapacity)?;
            values.resize(N, self.tag as f32);
            Ok(Buffer {
                kind,
                tag: self.tag,
                values,
            })
        }
        fn old(&mut self, index: usize) -> Result<Buffer, NativeRoughnessError> {
            self.calls[index] += 1;
            self.inner.attempted += 1;
            if (index == 0 && self.fault == Fault::Surface)
                || (index == 1 && self.fault == Fault::Selector)
                || (index == 2 && self.fault == Fault::Cavern)
            {
                return Err(NativeRoughnessError::Scope);
            }
            let v = self.buffer(index as u8)?;
            self.inner.completed += 1;
            self.inner.returned += N;
            self.inner.sloped_copies += N;
            if index == 0 {
                self.inner.modeled_layers = 50900;
                self.inner.vector_attempts = 44;
                self.inner.semantic_values = 8 * N;
                self.inner.sloped_fills = 1;
            } else {
                self.inner.sloped_hits += 1;
                self.inner.vector_attempts += if index == 1 { 1 } else { 6 };
                self.inner.semantic_values += if index == 1 { N } else { 12 * N };
                if index == 2 {
                    self.inner.modeled_layers += 19600;
                }
            }
            Ok(v)
        }
    }
    impl Source for Fake {
        type Sloped = Buffer;
        type Cavern = Buffer;
        type Leaf = Buffer;
        const CANONICAL: bool = false;
        fn seed(&self) -> i64 {
            i64::from(self.tag)
        }
        fn position(&self) -> ChunkPos {
            ChunkPos { x: -1, z: 0 }
        }
        fn surface(&mut self) -> Result<Buffer, NativeRoughnessError> {
            self.old(0)
        }
        fn selector(&mut self) -> Result<Buffer, NativeRoughnessError> {
            self.old(1)
        }
        fn cavern(&mut self) -> Result<Buffer, NativeRoughnessError> {
            self.old(2)
        }
        fn valid_sloped(&self, v: &Buffer) -> bool {
            v.tag == self.tag && v.kind < 2 && v.values.len() == N
        }
        fn valid_cavern(&self, v: &Buffer) -> bool {
            v.tag == self.tag && v.kind == 2 && v.values.len() == N
        }
        fn leaf(&mut self, which: RoughnessLeaf) -> Result<Buffer, NativeRoughnessError> {
            self.leaves[which.index()] += 1;
            if (which == RoughnessLeaf::Modulator && self.fault == Fault::Modulator)
                || (which == RoughnessLeaf::Raw && self.fault == Fault::Raw)
            {
                return Err(NativeRoughnessError::Scope);
            }
            let mut v = self.buffer(if which == RoughnessLeaf::Modulator {
                3
            } else {
                4
            })?;
            for (i, value) in v.values.iter_mut().enumerate() {
                *value = if self.fault == Fault::NonFinite {
                    f32::MAX
                } else {
                    Self::values(which, i)
                };
            }
            if self.fault == Fault::Identity {
                v.tag += 1;
            }
            if self.fault == Fault::Length {
                let _ = v.values.pop();
            }
            Ok(v)
        }
        fn valid_leaf(&self, v: &Buffer, which: RoughnessLeaf) -> bool {
            v.tag == self.tag
                && v.kind
                    == (if which == RoughnessLeaf::Modulator {
                        3
                    } else {
                        4
                    })
        }
        fn values(v: &Buffer) -> &[f32] {
            &v.values
        }
        fn leaf_work(_v: &Buffer) -> NormalCornerWork {
            RoughnessLeaf::Raw.expected()
        }
        fn report(&self) -> RoughnessInnerWork {
            self.inner
        }
        fn event(&mut self, stage: RoughnessStage) -> Result<(), NativeRoughnessError> {
            assert!(self.event_count < 64);
            self.events[self.event_count] = Event {
                stage: stage as u32,
                padding: 0,
            };
            self.event_count += 1;
            if stage == RoughnessStage::Copy {
                self.copy_events += 1;
                if self.fault == Fault::Hit && self.copy_events == 2 {
                    return Err(NativeRoughnessError::AllocationCapacity);
                }
            }
            Ok(())
        }
    }
    fn fixture(fault: Fault, tag: u32) -> Result<Engine<Fake>, NativeRoughnessError> {
        let m = NativeRoughnessMemory::normal_overworld()?;
        Engine::new(Fake::new(fault, tag), NativeRoughnessLimits::hard(m), m)
    }
    fn hash(v: &[f32]) -> u64 {
        v.iter().fold(0_u64, |a, b| {
            a.wrapping_mul(31).wrapping_add(u64::from(b.to_bits()))
        })
    }
    fn metadata() -> Result<(), NativeRoughnessError> {
        let m = NativeRoughnessMemory::normal_overworld()?;
        let h = size_of::<Engine<Fake>>()
            + size_of::<[Buffer; 3]>()
            + size_of::<[NativeSpaghettiRoughnessVolume; 2]>()
            + size_of::<[NativeRoughnessWork; 2]>()
            + size_of::<RoughnessInnerWork>()
            + size_of::<NativeCavesWork>()
            + size_of::<[Vec<f32>; 2]>()
            + size_of::<Buffer>()
            + size_of::<[[Option<u64>; 4]; 2]>();
        assert!(h <= 8192, "roughness private metadata={h}");
        assert_eq!(size_of::<Event>(), 8);
        assert_eq!(size_of::<[Event; 64]>(), 512);
        let aux = FLOAT + 24576 + 2 * NB + 8192;
        assert_eq!(aux, 123148);
        assert!(aux <= 131072);
        eprintln!("native roughness private sizeof: {m:?}; fixture metadata={h}; auxiliary={aux}");
        Ok(())
    }
    fn success(tag: u32) -> Result<(), NativeRoughnessError> {
        let mut e = fixture(Fault::None, tag)?;
        let surface = e.sloped(RoughnessRole::Surface)?;
        let first = e.roughness(RoughnessRole::EntranceRoughness)?;
        let before = e.rough;
        let selector = e.sloped(RoughnessRole::Selector)?;
        let cavern = e.cavern()?;
        let second = e.roughness(RoughnessRole::UndergroundRoughness)?;
        assert_eq!(first.provenance(), RoughnessProvenance::SyntheticOperators);
        assert_ne!(first.values().as_ptr(), second.values().as_ptr());
        assert_eq!(first.values(), second.values());
        for (i, v) in first.values().iter().enumerate() {
            let a = Fake::values(RoughnessLeaf::Modulator, i) * (-0.05_f32);
            let a = a + (-0.05_f32);
            let b = Fake::values(RoughnessLeaf::Raw, i).abs();
            let b = b + (-0.4_f32);
            assert_eq!(v.to_bits(), (a * b).to_bits());
        }
        assert_eq!(before.cache_fills, 1);
        assert_eq!(before.cache_hits, 0);
        assert_eq!(before.operator_values, [N; 5]);
        assert_eq!(before.leaves, [RoughnessLeaf::Raw.expected(); 2]);
        let mut frozen = e.snapshot();
        assert_eq!((frozen.completed_calls, frozen.returned_values), (5, 5 * N));
        assert_eq!(
            (
                frozen.reserved_layers,
                frozen.reserved_semantic_values,
                frozen.reserved_vectors
            ),
            (75400, 36750, 57)
        );
        assert_eq!(frozen.modeled_layer_points(), 75400);
        assert_eq!(frozen.canonical_layer_points(), 0);
        assert_eq!(frozen.semantic_values(), 36750);
        assert_eq!(frozen.vector_attempts(), 57);
        assert_eq!(frozen.roughness.own_vector_attempts, 4);
        assert_eq!(frozen.roughness.leaf_calls, 2);
        assert_eq!(frozen.roughness.cache_hits, 1);
        assert_eq!(frozen.roughness.copied_values, 2 * N);
        assert_eq!(frozen.roughness.operator_values, before.operator_values);
        assert_eq!(e.source.calls, [1; 3]);
        assert_eq!(e.source.leaves, [1; 2]);
        assert_eq!(e.source.allocations, 5);
        let stages = [
            RoughnessStage::MapScale,
            RoughnessStage::MapBias,
            RoughnessStage::Abs,
            RoughnessStage::RawBias,
            RoughnessStage::Product,
            RoughnessStage::Copy,
            RoughnessStage::Copy,
        ];
        assert_eq!(e.source.event_count, stages.len());
        for (event, stage) in e.source.events.iter().zip(stages) {
            assert_eq!(event.stage, stage as u32);
        }
        let prior = [
            hash(&surface.values),
            hash(first.values()),
            hash(&selector.values),
            hash(&cavern.values),
            hash(second.values()),
        ];
        assert!(e.roughness(RoughnessRole::UndergroundRoughness).is_err());
        frozen.attempted_calls += 1;
        assert_eq!(e.snapshot(), frozen);
        assert_eq!(
            e.sloped(RoughnessRole::Surface).err(),
            Some(NativeRoughnessError::FailedCarrier)
        );
        assert_eq!(e.snapshot(), frozen);
        assert_eq!(
            [
                hash(&surface.values),
                hash(first.values()),
                hash(&selector.values),
                hash(&cavern.values),
                hash(second.values())
            ],
            prior
        );
        Ok(())
    }
    #[test]
    fn native_spaghetti_roughness_order_math_cache_custody() -> Result<(), NativeRoughnessError> {
        metadata()?;
        for tag in [0, 7] {
            success(tag)?;
        }
        Ok(())
    }
    #[test]
    fn native_spaghetti_roughness_caps_faults_terminal() -> Result<(), NativeRoughnessError> {
        metadata()?;
        let m = NativeRoughnessMemory::normal_overworld()?;
        let limits = NativeRoughnessLimits::hard(m);
        let mut fixtures = 2; // Two successful fixtures in the companion case.
        {
            success(2)?;
        }
        fixtures += 1;
        for (i, hard) in limits.maxima.into_iter().enumerate() {
            for value in [0, hard - 1] {
                let mut bad = limits;
                bad.maxima[i] = value;
                assert_eq!(
                    preflight(
                        ChunkPos { x: 0, z: 0 },
                        PlanarTerrainContext::UnblendedCacheEnabled,
                        bad
                    )
                    .err(),
                    Some(NativeRoughnessError::InvalidLimit(LIMITS[i]))
                );
                fixtures += 1;
            }
        }
        for mode in 0..14 {
            let fault = match mode {
                5 => Fault::Surface,
                6 => Fault::Modulator,
                7 => Fault::Raw,
                8 => Fault::Selector,
                9 => Fault::Cavern,
                10 => Fault::Hit,
                11 => Fault::Identity,
                12 => Fault::Length,
                13 => Fault::NonFinite,
                _ => Fault::None,
            };
            let mut e = fixture(fault, 3)?;
            let mut prior = None;
            let mut prior_rough = None;
            let mut prior_selector = None;
            let mut prior_cavern = None;
            let error = if mode == 0 {
                e.roughness(RoughnessRole::EntranceRoughness).err()
            } else {
                match e.sloped(RoughnessRole::Surface) {
                    Err(err) => Some(err),
                    Ok(surface) => {
                        prior = Some(surface);
                        if mode == 1 {
                            e.sloped(RoughnessRole::Selector).err()
                        } else if mode == 4 {
                            e.sloped(RoughnessRole::Surface).err()
                        } else {
                            match e.roughness(RoughnessRole::EntranceRoughness) {
                                Err(err) => Some(err),
                                Ok(first) => {
                                    prior_rough = Some(first);
                                    if mode == 2 {
                                        e.cavern().err()
                                    } else {
                                        match e.sloped(RoughnessRole::Selector) {
                                            Err(err) => Some(err),
                                            Ok(selector) => {
                                                prior_selector = Some(selector);
                                                if mode == 3 {
                                                    e.roughness(RoughnessRole::UndergroundRoughness)
                                                        .err()
                                                } else {
                                                    match e.cavern() {
                                                        Err(err) => Some(err),
                                                        Ok(cavern) => {
                                                            prior_cavern = Some(cavern);
                                                            e.roughness(
                                                                RoughnessRole::UndergroundRoughness,
                                                            )
                                                            .err()
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            };
            assert!(error.is_some(), "fault mode={mode}");
            assert!(e.failed);
            let held = [
                prior.as_ref().map(|v| hash(&v.values)),
                prior_rough.as_ref().map(|v| hash(v.values())),
                prior_selector.as_ref().map(|v| hash(&v.values)),
                prior_cavern.as_ref().map(|v| hash(&v.values)),
            ];
            let frozen = e.snapshot();
            let calls = e.source.calls;
            let leaves = e.source.leaves;
            assert_eq!(
                e.sloped(RoughnessRole::Surface).err(),
                Some(NativeRoughnessError::FailedCarrier)
            );
            assert_eq!(
                e.roughness(RoughnessRole::EntranceRoughness).err(),
                Some(NativeRoughnessError::FailedCarrier)
            );
            assert_eq!(e.cavern().err(), Some(NativeRoughnessError::FailedCarrier));
            assert_eq!(e.snapshot(), frozen);
            assert_eq!(e.source.calls, calls);
            assert_eq!(e.source.leaves, leaves);
            assert_eq!(
                [
                    prior.as_ref().map(|v| { hash(&v.values) }),
                    prior_rough.as_ref().map(|v| { hash(v.values()) }),
                    prior_selector.as_ref().map(|v| { hash(&v.values) }),
                    prior_cavern.as_ref().map(|v| { hash(&v.values) })
                ],
                held
            );
            if let Some(prior) = prior {
                assert_eq!(prior.values[0], 3.0);
            }
            if mode == 5 {
                assert_eq!(frozen.failed_inner_layer_upper, 50900);
            }
            if mode == 9 {
                assert_eq!(frozen.failed_inner_layer_upper, 19600);
            }
            if mode == 6 || mode == 7 {
                assert_eq!(frozen.roughness.failed_native_layer_upper, 2 * N);
                assert_eq!(frozen.roughness.failed_lookup_upper, 1);
            }
            if mode == 13 {
                assert_eq!(frozen.roughness.cache_fills, 0);
                assert!(frozen.roughness.failed_remaining_values > 0);
            }
            fixtures += 1;
        }
        success(4)?;
        fixtures += 1;
        assert_eq!(fixtures, 44);
        assert_eq!(fixtures * 5 * N, 269500);
        assert_eq!(fixtures * 30 * N, 1617000);
        Ok(())
    }
}
