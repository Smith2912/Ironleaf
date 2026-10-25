//! Closed native3D spaghetti input envelope; not complete Entrances or chunks.
use crate::{
    normal_corner_coordinates::CornerBindingWork,
    normal_corner_volume::{
        CornerFrame, NormalCornerError, NormalCornerLayout, NormalCornerLimits, NormalCornerWork,
        NormalNoiseLattice,
    },
    normal_native_cavern_density::NativeCavernDensityVolume,
    normal_native_caves_context::NativeCavesWork,
    normal_native_sloped_cheese::NativeSlopedCheeseVolume,
    normal_native_spaghetti_roughness::{
        BoundNormalNativeSpaghettiRoughnessContext, NativeRoughnessError, NativeRoughnessMemory,
        NativeRoughnessWork, NativeSpaghettiRoughnessVolume,
    },
    normal_planar_terrain::PlanarTerrainContext,
    world_random_state::{ResourceKey, StateError},
};
use core::mem::{align_of, size_of};
use ironleaf_model::ChunkPos;

const N: usize = 1225;
const NB: usize = 4900;
const FLOAT: usize = 90380;
const FACTORS: [f32; 4] = [0.75, 1.0, 1.5, 2.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Role {
    Surface,
    EntranceRoughness,
    Spaghetti3d,
    Selector,
    Cavern,
    UndergroundRoughness,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeSpaghetti3dError {
    Context,
    Frame(NormalCornerError),
    Inner(NativeRoughnessError),
    State(StateError),
    Native(NormalCornerError),
    Scope,
    InvalidLimit(usize),
    Arithmetic,
    Allocation,
    FailedCarrier,
    Order { expected: u32, requested: Role },
    NonFinite { stage: u32, index: usize },
}
#[repr(usize)]
#[derive(Debug, Clone, Copy)]
pub enum Counter {
    Attempted,
    Admitted,
    Completed,
    Returned,
    FieldAttempts,
    FieldCompleted,
    RarityReads,
    RarityLookups,
    RarityFillAttempts,
    RarityFills,
    RarityHits,
    RarityCopies,
    NativeAttempts,
    NativeCompleted,
    LeafCopies,
    CanonicalLayers,
    ModeledLayers,
    Semantic,
    OwnVectors,
    FailedNativeUpper,
    FailedLookupUpper,
    FailedRemaining,
    FailedInnerUpper,
    LiveBranchPeak,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StageWork {
    pub counters: [usize; 24],
    pub leaves: [NormalCornerWork; 10],
    pub passes: [usize; 17],
    pub active_role: u32,
    pub active_stage: u32,
}
impl StageWork {
    pub fn count(&self, c: Counter) -> usize {
        self.counters[c as usize]
    }
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OldSummary {
    pub values: [usize; 12],
}
impl OldSummary {
    fn canonical(w: NativeRoughnessWork) -> Self {
        Self {
            values: [
                w.attempted_calls,
                w.admitted_calls,
                w.completed_calls,
                w.returned_values,
                w.canonical_layer_points(),
                w.modeled_layer_points(),
                w.semantic_values(),
                w.vector_attempts(),
                w.inner.sloped_fills,
                w.inner.sloped_hits,
                w.inner.sloped_copies,
                w.roughness.copied_values,
            ],
        }
    }
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NativeSpaghetti3dWork {
    pub stage: StageWork,
    pub old: OldSummary,
    /// Whole layer, semantic, vector and float reservations, before source work.
    pub reservations: [usize; 4],
    /// Bit0 failed; bit1 synthetic. Never canonical provenance for a Fake.
    pub flags: u64,
}
impl NativeSpaghetti3dWork {
    pub fn canonical_layers(&self) -> usize {
        self.old.values[4] + self.stage.count(Counter::CanonicalLayers)
    }
    pub fn modeled_layers(&self) -> usize {
        self.old.values[5] + self.stage.count(Counter::ModeledLayers)
    }
    pub fn semantic_values(&self) -> usize {
        self.old.values[6] + self.stage.count(Counter::Semantic)
    }
    pub fn vectors(&self) -> usize {
        self.old.values[7]
            + self.stage.count(Counter::OwnVectors)
            + self.stage.count(Counter::NativeAttempts)
    }
}
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSpaghetti3dMemory {
    pub existing_owner: usize,
    pub private_metadata_upper: usize,
    pub cold_staging: usize,
    pub float_payload_upper: usize,
    pub logical_resident_upper: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSpaghetti3dLimits {
    pub maxima: [usize; 14],
}
#[repr(C)]
#[derive(Debug)]
pub struct NativeSpaghetti3dVolume {
    seed: i64,
    position: ChunkPos,
    frame: CornerFrame,
    flags: u64,
    values: Vec<f32>,
}
impl NativeSpaghetti3dVolume {
    pub const fn phase() -> &'static str {
        "ironleaf:overworld/native_spaghetti3d_pre_entrances"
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
    pub fn canonical(&self) -> bool {
        self.flags == 0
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
/// Fixed ordinal domain: selector, fourC1, fourC2, thickness. No arbitrary scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Spaghetti3dLeaf(u8);
impl Spaghetti3dLeaf {
    fn at(index: usize) -> Result<Self, NativeSpaghetti3dError> {
        if index < 10 {
            Ok(Self(index as u8))
        } else {
            Err(NativeSpaghetti3dError::Scope)
        }
    }
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
    pub(crate) fn key(self) -> &'static str {
        match self.0 {
            0 => "minecraft:spaghetti_3d_rarity",
            1..=4 => "minecraft:spaghetti_3d_1",
            5..=8 => "minecraft:spaghetti_3d_2",
            _ => "minecraft:spaghetti_3d_thickness",
        }
    }
    pub(crate) fn scales(self) -> (f64, f64) {
        match self.0 {
            0 => (2.0, 1.0),
            9 => (1.0, 1.0),
            _ => {
                let scale = 1.0_f64 / f64::from(FACTORS[(self.index() - 1) % 4]);
                (scale, scale)
            }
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
#[repr(C)]
pub(crate) struct CanonicalSpaghetti3dLeaf {
    pub(crate) seed: i64,
    pub(crate) position: ChunkPos,
    pub(crate) kind: u32,
    pub(crate) lattice: NormalNoiseLattice,
}
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Begin,
    Old,
    Allocate,
    Native,
    LeafCopy,
    Read,
    CacheCopy,
    CachePublish,
    Pass,
    Group,
    Publish,
    Commit,
    Failure,
}
trait Source {
    type Sloped;
    type Rough;
    type Cavern;
    type Leaf;
    const CANONICAL: bool;
    fn seed(&self) -> i64;
    fn position(&self) -> ChunkPos;
    fn surface(&mut self) -> Result<Self::Sloped, NativeSpaghetti3dError>;
    fn entrance(&mut self) -> Result<Self::Rough, NativeSpaghetti3dError>;
    fn selector(&mut self) -> Result<Self::Sloped, NativeSpaghetti3dError>;
    fn cavern(&mut self) -> Result<Self::Cavern, NativeSpaghetti3dError>;
    fn underground(&mut self) -> Result<Self::Rough, NativeSpaghetti3dError>;
    fn valid_sloped(&self, v: &Self::Sloped, role: Role) -> bool;
    fn valid_rough(&self, v: &Self::Rough) -> bool;
    fn valid_cavern(&self, v: &Self::Cavern) -> bool;
    fn leaf(&mut self, kind: Spaghetti3dLeaf) -> Result<Self::Leaf, NativeSpaghetti3dError>;
    fn valid_leaf(&self, v: &Self::Leaf, kind: Spaghetti3dLeaf) -> bool;
    fn leaf_values(v: &Self::Leaf) -> &[f32];
    fn leaf_work(v: &Self::Leaf) -> NormalCornerWork;
    fn summary(&self) -> OldSummary;
    fn event(&mut self, event: Event, arg: u32) -> Result<(), NativeSpaghetti3dError>;
}
#[repr(transparent)]
struct CanonicalSource<'a>(BoundNormalNativeSpaghettiRoughnessContext<'a>);
impl Source for CanonicalSource<'_> {
    type Sloped = NativeSlopedCheeseVolume;
    type Rough = NativeSpaghettiRoughnessVolume;
    type Cavern = NativeCavernDensityVolume;
    type Leaf = CanonicalSpaghetti3dLeaf;
    const CANONICAL: bool = true;
    fn seed(&self) -> i64 {
        self.0.seed()
    }
    fn position(&self) -> ChunkPos {
        self.0.position()
    }
    fn surface(&mut self) -> Result<Self::Sloped, NativeSpaghetti3dError> {
        self.0
            .surface_input()
            .map_err(NativeSpaghetti3dError::Inner)
    }
    fn entrance(&mut self) -> Result<Self::Rough, NativeSpaghetti3dError> {
        self.0
            .entrance_roughness()
            .map_err(NativeSpaghetti3dError::Inner)
    }
    fn selector(&mut self) -> Result<Self::Sloped, NativeSpaghetti3dError> {
        self.0
            .selector_input()
            .map_err(NativeSpaghetti3dError::Inner)
    }
    fn cavern(&mut self) -> Result<Self::Cavern, NativeSpaghetti3dError> {
        self.0
            .cavern_density()
            .map_err(NativeSpaghetti3dError::Inner)
    }
    fn underground(&mut self) -> Result<Self::Rough, NativeSpaghetti3dError> {
        self.0
            .underground_roughness()
            .map_err(NativeSpaghetti3dError::Inner)
    }
    fn valid_sloped(&self, v: &Self::Sloped, _role: Role) -> bool {
        v.seed() == self.seed()
            && v.position() == self.position()
            && v.sizes() == [5, 49, 5]
            && v.steps() == [4, 8, 4]
            && v.values().len() == N
    }
    fn valid_rough(&self, v: &Self::Rough) -> bool {
        v.seed() == self.seed()
            && v.position() == self.position()
            && v.values().len() == N
            && v.sizes() == [5, 49, 5]
            && v.steps() == [4, 8, 4]
    }
    fn valid_cavern(&self, v: &Self::Cavern) -> bool {
        v.seed() == self.seed()
            && v.position() == self.position()
            && v.values().len() == N
            && v.sizes() == [5, 49, 5]
            && v.steps() == [4, 8, 4]
    }
    fn leaf(&mut self, kind: Spaghetti3dLeaf) -> Result<Self::Leaf, NativeSpaghetti3dError> {
        self.0.spaghetti3d_leaf(kind)
    }
    fn valid_leaf(&self, v: &Self::Leaf, kind: Spaghetti3dLeaf) -> bool {
        let Ok(frame) = CornerFrame::main(self.position()) else {
            return false;
        };
        v.seed == self.seed()
            && v.position == self.position()
            && v.kind == kind.index() as u32
            && v.lattice.layout() == NormalCornerLayout::MainCorners
            && v.lattice.position() == self.position()
            && v.lattice.origin() == frame.origin
            && v.lattice.sizes() == frame.sizes
            && v.lattice.steps() == [4, 8, 4]
    }
    fn leaf_values(v: &Self::Leaf) -> &[f32] {
        v.lattice.values()
    }
    fn leaf_work(v: &Self::Leaf) -> NormalCornerWork {
        v.lattice.work()
    }
    fn summary(&self) -> OldSummary {
        OldSummary::canonical(self.0.work())
    }
    fn event(&mut self, _event: Event, _arg: u32) -> Result<(), NativeSpaghetti3dError> {
        Ok(())
    }
}
#[repr(C)]
struct Tail {
    frame: CornerFrame,
    memory: NativeSpaghetti3dMemory,
    work: StageWork,
    cache: Option<Vec<f32>>,
    flags: u64,
}
#[repr(C)]
struct Engine<S: Source> {
    source: S,
    tail: Tail,
}
#[repr(transparent)]
pub struct BoundNormalNativeSpaghetti3dContext<'a> {
    engine: Engine<CanonicalSource<'a>>,
}

impl NativeSpaghetti3dMemory {
    pub fn normal_overworld() -> Result<Self, NativeSpaghetti3dError> {
        let old =
            NativeRoughnessMemory::normal_overworld().map_err(NativeSpaghetti3dError::Inner)?;
        let shapes = size_of::<usize>() == 8
            && size_of::<Vec<f32>>() == 24
            && size_of::<ResourceKey>() == 56
            && size_of::<NormalCornerWork>() == 40
            && size_of::<CornerFrame>() <= 80
            && size_of::<NormalNoiseLattice>() <= 160
            && size_of::<StageWork>() <= 736
            && size_of::<OldSummary>() <= 96
            && size_of::<NativeSpaghetti3dWork>() <= 896
            && size_of::<Tail>() <= 896
            && size_of::<NativeSpaghetti3dVolume>() <= 160
            && size_of::<CanonicalSpaghetti3dLeaf>() <= 192
            && size_of::<NativeRoughnessWork>() <= 512
            && size_of::<NativeCavesWork>() <= 4096
            && size_of::<NativeSpaghetti3dError>() <= 256
            && size_of::<Result<NativeSpaghetti3dVolume, NativeSpaghetti3dError>>() <= 320
            && size_of::<Option<NativeSpaghetti3dError>>() <= 264
            && size_of::<Option<NativeSpaghetti3dVolume>>() <= 176
            && align_of::<BoundNormalNativeSpaghettiRoughnessContext<'_>>() <= 8
            && align_of::<Tail>() <= 8
            && align_of::<CanonicalSpaghetti3dLeaf>() <= 8;
        let delta = size_of::<BoundNormalNativeSpaghetti3dContext<'_>>()
            .checked_sub(size_of::<BoundNormalNativeSpaghettiRoughnessContext<'_>>())
            .ok_or(NativeSpaghetti3dError::Arithmetic)?;
        if !shapes
            || delta > 912
            || old.private_metadata_upper > 12040
            || old.float_payload_upper != 80580
            || old.cold_staging != 36608
        {
            return Err(NativeSpaghetti3dError::Scope);
        }
        let h = [
            old.private_metadata_upper,
            delta,
            size_of::<NativeSpaghetti3dVolume>(),
            size_of::<[Vec<f32>; 4]>(),
            3 * size_of::<Vec<f32>>(),
            size_of::<CanonicalSpaghetti3dLeaf>(),
            2 * size_of::<NativeSpaghetti3dWork>(),
            size_of::<NativeRoughnessWork>(),
            2048,
        ]
        .into_iter()
        .try_fold(0_usize, |a, b| a.checked_add(b))
        .ok_or(NativeSpaghetti3dError::Arithmetic)?;
        let resident = old
            .existing_owner
            .checked_add(h)
            .and_then(|v| v.checked_add(FLOAT))
            .ok_or(NativeSpaghetti3dError::Arithmetic)?;
        let guard = old
            .existing_owner
            .checked_add(24576)
            .and_then(|v| v.checked_add(FLOAT))
            .ok_or(NativeSpaghetti3dError::Arithmetic)?;
        if h > 17824 || h > 24576 || resident > guard {
            return Err(NativeSpaghetti3dError::Scope);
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
impl NativeSpaghetti3dLimits {
    fn hard(m: NativeSpaghetti3dMemory) -> Self {
        Self {
            maxima: [
                6,
                6 * N,
                1,
                2,
                1,
                2 * N,
                10,
                20 * N,
                99900,
                59 * N,
                79,
                FLOAT,
                m.private_metadata_upper,
                m.logical_resident_upper,
            ],
        }
    }
    pub fn maximum() -> Result<Self, NativeSpaghetti3dError> {
        Ok(Self::hard(NativeSpaghetti3dMemory::normal_overworld()?))
    }
}
fn limits(
    l: NativeSpaghetti3dLimits,
    m: NativeSpaghetti3dMemory,
) -> Result<(), NativeSpaghetti3dError> {
    for (i, (got, hard)) in l
        .maxima
        .into_iter()
        .zip(NativeSpaghetti3dLimits::hard(m).maxima)
        .enumerate()
    {
        if got != hard {
            return Err(NativeSpaghetti3dError::InvalidLimit(i));
        }
    }
    Ok(())
}
pub(crate) fn preflight(
    position: ChunkPos,
    context: PlanarTerrainContext,
    l: NativeSpaghetti3dLimits,
) -> Result<NativeSpaghetti3dMemory, NativeSpaghetti3dError> {
    if context != PlanarTerrainContext::UnblendedCacheEnabled {
        return Err(NativeSpaghetti3dError::Context);
    }
    CornerFrame::main(position).map_err(NativeSpaghetti3dError::Frame)?;
    let m = NativeSpaghetti3dMemory::normal_overworld()?;
    limits(l, m)?;
    Ok(m)
}
fn native_max(a: f32, b: f32) -> f32 {
    if b > a { b } else { a }
}
fn interval(v: f32) -> usize {
    if v < -0.5 {
        0
    } else if v < 0.0 {
        1
    } else if v < 0.5 {
        2
    } else {
        3
    }
}

impl<S: Source> Engine<S> {
    fn new(
        source: S,
        l: NativeSpaghetti3dLimits,
        m: NativeSpaghetti3dMemory,
    ) -> Result<Self, NativeSpaghetti3dError> {
        limits(l, m)?;
        let frame = CornerFrame::main(source.position()).map_err(NativeSpaghetti3dError::Frame)?;
        if source.summary().values[0] != 0 {
            return Err(NativeSpaghetti3dError::Scope);
        }
        Ok(Self {
            source,
            tail: Tail {
                frame,
                memory: m,
                work: StageWork::default(),
                cache: None,
                flags: 0,
            },
        })
    }
    fn count(&self, c: Counter) -> usize {
        self.tail.work.count(c)
    }
    fn add(&mut self, c: Counter, n: usize) {
        self.tail.work.counters[c as usize] += n;
    }
    fn set(&mut self, c: Counter, n: usize) {
        self.tail.work.counters[c as usize] = n;
    }
    fn event(&mut self, e: Event, a: u32) -> Result<(), NativeSpaghetti3dError> {
        self.source.event(e, a)
    }
    fn expected(&self) -> u32 {
        self.count(Counter::Completed) as u32
    }
    fn begin(&mut self, role: Role) -> Result<(), NativeSpaghetti3dError> {
        if self.tail.flags & 1 != 0 {
            return Err(NativeSpaghetti3dError::FailedCarrier);
        }
        self.add(Counter::Attempted, 1);
        if self.expected() != role as u32 {
            self.tail.flags |= 1;
            let _ = self.event(Event::Failure, role as u32);
            return Err(NativeSpaghetti3dError::Order {
                expected: self.expected(),
                requested: role,
            });
        }
        self.add(Counter::Admitted, 1);
        self.tail.work.active_role = role as u32;
        let upper = match role {
            Role::Surface => 50900,
            Role::EntranceRoughness => 4900,
            Role::Cavern => 19600,
            _ => 0,
        };
        self.set(Counter::FailedInnerUpper, upper);
        if let Err(e) = self.event(Event::Begin, role as u32) {
            self.tail.flags |= 1;
            return Err(e);
        }
        Ok(())
    }
    fn finish<T>(
        &mut self,
        r: Result<T, NativeSpaghetti3dError>,
    ) -> Result<T, NativeSpaghetti3dError> {
        let r = r.and_then(|value| {
            let w = self.snapshot();
            if w.canonical_layers() > 99900
                || w.modeled_layers() > 99900
                || w.semantic_values() > 59 * N
                || w.vectors() > 79
            {
                return Err(NativeSpaghetti3dError::Scope);
            }
            if self.count(Counter::Completed) == 5
                && (w.old.values[2] != 5
                    || self.count(Counter::FieldCompleted) != 1
                    || self.count(Counter::RarityFills) != 1
                    || self.count(Counter::RarityHits) != 1
                    || self.count(Counter::RarityCopies) != 2 * N
                    || self.count(Counter::NativeCompleted) != 10
                    || self.count(Counter::LeafCopies) != 10 * N
                    || self.tail.work.passes != [N; 17]
                    || w.semantic_values() != 59 * N
                    || w.vectors() != w.old.values[7] + 22
                    || (S::CANONICAL && w.canonical_layers() != w.old.values[4] + 20 * N))
            {
                return Err(NativeSpaghetti3dError::Scope);
            }
            Ok(value)
        });
        match r {
            Ok(v) => {
                if let Err(e) = self.event(Event::Commit, self.expected()) {
                    self.tail.flags |= 1;
                    let _ = self.event(Event::Failure, 0);
                    return Err(e);
                }
                self.add(Counter::Completed, 1);
                self.add(Counter::Returned, N);
                self.set(Counter::FailedInnerUpper, 0);
                Ok(v)
            }
            Err(e) => {
                self.tail.flags |= 1;
                let _ = self.event(Event::Failure, self.tail.work.active_stage);
                Err(e)
            }
        }
    }
    fn sloped(&mut self, role: Role) -> Result<S::Sloped, NativeSpaghetti3dError> {
        self.begin(role)?;
        let r = self
            .event(Event::Old, role as u32)
            .and_then(|()| match role {
                Role::Surface => self.source.surface(),
                Role::Selector => self.source.selector(),
                _ => Err(NativeSpaghetti3dError::Scope),
            })
            .and_then(|v| {
                if self.source.valid_sloped(&v, role) {
                    Ok(v)
                } else {
                    Err(NativeSpaghetti3dError::Scope)
                }
            });
        self.finish(r)
    }
    fn rough(&mut self, role: Role) -> Result<S::Rough, NativeSpaghetti3dError> {
        self.begin(role)?;
        let r = self
            .event(Event::Old, role as u32)
            .and_then(|()| match role {
                Role::EntranceRoughness => self.source.entrance(),
                Role::UndergroundRoughness => self.source.underground(),
                _ => Err(NativeSpaghetti3dError::Scope),
            })
            .and_then(|v| {
                if self.source.valid_rough(&v) {
                    Ok(v)
                } else {
                    Err(NativeSpaghetti3dError::Scope)
                }
            });
        self.finish(r)
    }
    fn cavern(&mut self) -> Result<S::Cavern, NativeSpaghetti3dError> {
        self.begin(Role::Cavern)?;
        let r = self
            .event(Event::Old, Role::Cavern as u32)
            .and_then(|()| self.source.cavern())
            .and_then(|v| {
                if self.source.valid_cavern(&v) {
                    Ok(v)
                } else {
                    Err(NativeSpaghetti3dError::Scope)
                }
            });
        self.finish(r)
    }
    fn allocate(&mut self) -> Result<Vec<f32>, NativeSpaghetti3dError> {
        self.add(Counter::OwnVectors, 1);
        if self.count(Counter::OwnVectors) > 12 {
            return Err(NativeSpaghetti3dError::Scope);
        }
        self.event(Event::Allocate, self.count(Counter::OwnVectors) as u32)?;
        let mut v = Vec::new();
        v.try_reserve_exact(N)
            .map_err(|_| NativeSpaghetti3dError::Allocation)?;
        v.resize(N, 0.0);
        Ok(v)
    }
    fn leaf(&mut self, index: usize) -> Result<S::Leaf, NativeSpaghetti3dError> {
        let kind = Spaghetti3dLeaf::at(index)?;
        if self.count(Counter::NativeAttempts) != index {
            return Err(NativeSpaghetti3dError::Scope);
        }
        self.add(Counter::NativeAttempts, 1);
        self.set(Counter::FailedNativeUpper, 2 * N);
        self.set(Counter::FailedLookupUpper, 1);
        self.event(Event::Native, index as u32)?;
        let v = self.source.leaf(kind)?;
        if !self.source.valid_leaf(&v, kind)
            || S::leaf_values(&v).len() != N
            || S::leaf_work(&v) != kind.expected()
        {
            return Err(NativeSpaghetti3dError::Scope);
        }
        self.tail.work.leaves[index] = S::leaf_work(&v);
        self.add(Counter::NativeCompleted, 1);
        self.add(
            if S::CANONICAL {
                Counter::CanonicalLayers
            } else {
                Counter::ModeledLayers
            },
            2 * N,
        );
        self.set(Counter::FailedNativeUpper, 0);
        self.set(Counter::FailedLookupUpper, 0);
        Ok(v)
    }
    fn copy_leaf(
        &mut self,
        out: &mut [f32],
        v: &S::Leaf,
        index: usize,
    ) -> Result<(), NativeSpaghetti3dError> {
        self.tail.work.active_stage = 100 + index as u32;
        self.set(Counter::FailedRemaining, N);
        self.event(Event::LeafCopy, index as u32)?;
        for (i, (dst, src)) in out.iter_mut().zip(S::leaf_values(v)).enumerate() {
            if !src.is_finite() {
                return Err(NativeSpaghetti3dError::NonFinite {
                    stage: self.tail.work.active_stage,
                    index: i,
                });
            }
            *dst = *src;
            self.add(Counter::LeafCopies, 1);
            self.add(Counter::Semantic, 1);
            self.add_remaining();
        }
        Ok(())
    }
    fn add_remaining(&mut self) {
        self.tail.work.counters[Counter::FailedRemaining as usize] -= 1;
    }
    fn pass(
        &mut self,
        out: &mut [f32],
        slot: usize,
        mut f: impl FnMut(usize, f32) -> f32,
    ) -> Result<(), NativeSpaghetti3dError> {
        self.tail.work.active_stage = slot as u32;
        self.set(Counter::FailedRemaining, N);
        self.event(Event::Pass, slot as u32)?;
        for (i, v) in out.iter_mut().enumerate() {
            let next = f(i, *v);
            if !next.is_finite() {
                return Err(NativeSpaghetti3dError::NonFinite {
                    stage: slot as u32,
                    index: i,
                });
            }
            *v = next;
            self.tail.work.passes[slot] += 1;
            self.add(Counter::Semantic, 1);
            self.add_remaining();
        }
        Ok(())
    }
    fn rarity(&mut self, out: &mut [f32]) -> Result<(), NativeSpaghetti3dError> {
        self.add(Counter::RarityReads, 1);
        self.add(Counter::RarityLookups, 1);
        if self.count(Counter::RarityReads) > 2 {
            return Err(NativeSpaghetti3dError::Scope);
        }
        self.event(Event::Read, self.count(Counter::RarityReads) as u32)?;
        if self.tail.cache.is_none() {
            self.add(Counter::RarityFillAttempts, 1);
            let mut cache = self.allocate()?;
            let leaf = self.leaf(0)?;
            self.copy_leaf(&mut cache, &leaf, 0)?;
            drop(leaf);
            self.event(Event::CachePublish, 0)?;
            self.tail.cache = Some(cache);
            self.add(Counter::RarityFills, 1);
        } else {
            self.add(Counter::RarityHits, 1);
        }
        self.tail.work.active_stage = 200;
        self.set(Counter::FailedRemaining, N);
        self.event(Event::CacheCopy, self.count(Counter::RarityReads) as u32)?;
        out.copy_from_slice(
            self.tail
                .cache
                .as_ref()
                .ok_or(NativeSpaghetti3dError::Scope)?,
        );
        self.add(Counter::RarityCopies, N);
        self.add(Counter::Semantic, N);
        self.set(Counter::FailedRemaining, 0);
        Ok(())
    }
    fn interval(&mut self, second: bool) -> Result<Vec<f32>, NativeSpaghetti3dError> {
        let mut out = self.allocate()?;
        self.rarity(&mut out)?;
        self.event(Event::Group, u32::from(second) * 2)?;
        let mut branches: [Vec<f32>; 4] = core::array::from_fn(|_| Vec::new());
        for (branch, factor) in FACTORS.into_iter().enumerate() {
            let mut v = self.allocate()?;
            let index = 1 + branch + usize::from(second) * 4;
            let leaf = self.leaf(index)?;
            self.copy_leaf(&mut v, &leaf, index)?;
            drop(leaf);
            self.pass(&mut v, branch + usize::from(second) * 4, |_, value| {
                value * factor
            })?;
            branches[branch] = v;
            self.set(
                Counter::LiveBranchPeak,
                self.count(Counter::LiveBranchPeak).max(branch + 1),
            );
        }
        // D3D-CENSUS-01: all4 buffers live during select (79300A/84200B).
        self.pass(&mut out, 8 + usize::from(second), |i, value| {
            branches[interval(value)][i]
        })?;
        drop(branches);
        self.event(Event::Group, u32::from(second) * 2 + 1)?;
        self.pass(&mut out, 10 + usize::from(second), |_, v| v.abs())?;
        Ok(out)
    }
    fn field_inner(&mut self) -> Result<NativeSpaghetti3dVolume, NativeSpaghetti3dError> {
        self.add(Counter::FieldAttempts, 1);
        if self.count(Counter::FieldAttempts) != 1 {
            return Err(NativeSpaghetti3dError::Scope);
        }
        let mut a = self.interval(false)?;
        let b = self.interval(true)?;
        self.pass(&mut a, 12, |i, v| native_max(v, b[i]))?;
        drop(b);
        let mut thickness = self.allocate()?;
        let leaf = self.leaf(9)?;
        self.copy_leaf(&mut thickness, &leaf, 9)?;
        drop(leaf);
        let [factor, bias] = crate::overworld_cave_entrances::mapping(-1.0, 1.0, -0.065, -0.088);
        self.pass(&mut thickness, 13, |_, v| v * factor)?;
        self.pass(&mut thickness, 14, |_, v| v + bias)?;
        self.pass(&mut a, 15, |i, v| v + thickness[i])?;
        drop(thickness);
        self.pass(&mut a, 16, |_, v| {
            if v < -1.0 {
                -1.0
            } else if v > 1.0 {
                1.0
            } else {
                v
            }
        })?;
        self.event(Event::Publish, 0)?;
        self.add(Counter::FieldCompleted, 1);
        Ok(NativeSpaghetti3dVolume {
            seed: self.source.seed(),
            position: self.source.position(),
            frame: self.tail.frame,
            flags: u64::from(!S::CANONICAL),
            values: a,
        })
    }
    fn field(&mut self) -> Result<NativeSpaghetti3dVolume, NativeSpaghetti3dError> {
        self.begin(Role::Spaghetti3d)?;
        let r = self.field_inner();
        self.finish(r)
    }
    fn snapshot(&self) -> NativeSpaghetti3dWork {
        NativeSpaghetti3dWork {
            stage: self.tail.work,
            old: self.source.summary(),
            reservations: if self.count(Counter::Admitted) > 0 {
                [99900, 59 * N, 79, FLOAT]
            } else {
                [0; 4]
            },
            flags: self.tail.flags | if S::CANONICAL { 0 } else { 2 },
        }
    }
}
impl<'a> BoundNormalNativeSpaghetti3dContext<'a> {
    pub(crate) fn from_parts(
        inner: BoundNormalNativeSpaghettiRoughnessContext<'a>,
        l: NativeSpaghetti3dLimits,
        m: NativeSpaghetti3dMemory,
    ) -> Result<Self, NativeSpaghetti3dError> {
        if inner.failed()
            || inner.work().attempted_calls != 0
            || m != NativeSpaghetti3dMemory::normal_overworld()?
        {
            return Err(NativeSpaghetti3dError::Scope);
        }
        Ok(Self {
            engine: Engine::new(CanonicalSource(inner), l, m)?,
        })
    }
    pub fn surface_input(&mut self) -> Result<NativeSlopedCheeseVolume, NativeSpaghetti3dError> {
        self.engine.sloped(Role::Surface)
    }
    pub fn entrance_roughness(
        &mut self,
    ) -> Result<NativeSpaghettiRoughnessVolume, NativeSpaghetti3dError> {
        self.engine.rough(Role::EntranceRoughness)
    }
    pub fn spaghetti3d_input(&mut self) -> Result<NativeSpaghetti3dVolume, NativeSpaghetti3dError> {
        self.engine.field()
    }
    pub fn selector_input(&mut self) -> Result<NativeSlopedCheeseVolume, NativeSpaghetti3dError> {
        self.engine.sloped(Role::Selector)
    }
    pub fn cavern_density(&mut self) -> Result<NativeCavernDensityVolume, NativeSpaghetti3dError> {
        self.engine.cavern()
    }
    pub fn underground_roughness(
        &mut self,
    ) -> Result<NativeSpaghettiRoughnessVolume, NativeSpaghetti3dError> {
        self.engine.rough(Role::UndergroundRoughness)
    }
    pub fn seed(&self) -> i64 {
        self.engine.source.seed()
    }
    pub fn position(&self) -> ChunkPos {
        self.engine.source.position()
    }
    pub fn failed(&self) -> bool {
        self.engine.tail.flags & 1 != 0
    }
    pub fn work(&self) -> NativeSpaghetti3dWork {
        self.engine.snapshot()
    }
    pub fn old_work(&self) -> NativeRoughnessWork {
        self.engine.source.0.work()
    }
    pub fn binding_work(&self) -> CornerBindingWork {
        self.engine.source.0.binding_work()
    }
    pub fn memory_plan(&self) -> NativeSpaghetti3dMemory {
        self.engine.tail.memory
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Trace {
        tag: u32,
        arg: u32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Fault {
        kind: u32,
        arg: u32,
    }
    #[repr(C)]
    struct Buffer {
        kind: u32,
        tag: u32,
        values: Vec<f32>,
    }
    #[repr(C)]
    struct Fake {
        old: OldSummary,
        trace: [Trace; 128],
        calls: [usize; 5],
        leaves: [usize; 10],
        live: [usize; 4],
        tag: u64,
        fault: Fault,
        event_count: usize,
        allocations: usize,
    }
    const SELECTORS: [f32; 16] = [
        f32::from_bits(0xbf000001),
        -0.5,
        f32::from_bits(0xbeffffff),
        f32::from_bits(0x80000001),
        -0.0,
        0.0,
        f32::from_bits(1),
        f32::from_bits(0x3effffff),
        0.5,
        f32::from_bits(0x3f000001),
        -0.75,
        0.75,
        -1.0,
        1.0,
        -2.0,
        2.0,
    ];
    const INDICES: [usize; 16] = [0, 1, 1, 1, 2, 2, 2, 2, 3, 3, 0, 3, 0, 3, 0, 3];
    impl Fake {
        fn new(fault: Fault, tag: u64) -> Self {
            Self {
                old: OldSummary::default(),
                trace: [Trace::default(); 128],
                calls: [0; 5],
                leaves: [0; 10],
                live: [0; 4],
                tag,
                fault,
                event_count: 0,
                allocations: 0,
            }
        }
        fn buffer(&mut self, kind: u32) -> Result<Buffer, NativeSpaghetti3dError> {
            self.allocations += 1;
            let mut values = Vec::new();
            values
                .try_reserve_exact(N)
                .map_err(|_| NativeSpaghetti3dError::Allocation)?;
            values.resize(N, self.tag as f32);
            Ok(Buffer {
                kind,
                tag: self.tag as u32,
                values,
            })
        }
        fn old(&mut self, index: usize) -> Result<Buffer, NativeSpaghetti3dError> {
            self.calls[index] += 1;
            self.old.values[0] += 1;
            self.old.values[1] += 1;
            if self.fault.kind == 1 && self.fault.arg as usize == index {
                return Err(NativeSpaghetti3dError::Scope);
            }
            let v = self.buffer(index as u32)?;
            self.old.values[2] += 1;
            self.old.values[3] += N;
            let (layers, sem, vec) = match index {
                0 => (50900, 8 * N, 44),
                1 => (4900, 8 * N, 5),
                2 => (0, N, 1),
                3 => (19600, 12 * N, 6),
                _ => (0, N, 1),
            };
            self.old.values[5] += layers;
            self.old.values[6] += sem;
            self.old.values[7] += vec;
            if index == 0 {
                self.old.values[8] = 1;
            }
            if index == 2 || index == 3 {
                self.old.values[9] += 1;
            }
            if index == 0 || index == 2 || index == 3 {
                self.old.values[10] += N;
            } else {
                self.old.values[11] += N;
            }
            Ok(v)
        }
    }
    impl Source for Fake {
        type Sloped = Buffer;
        type Rough = Buffer;
        type Cavern = Buffer;
        type Leaf = Buffer;
        const CANONICAL: bool = false;
        fn seed(&self) -> i64 {
            self.tag as i64
        }
        fn position(&self) -> ChunkPos {
            ChunkPos { x: -1, z: 0 }
        }
        fn surface(&mut self) -> Result<Buffer, NativeSpaghetti3dError> {
            self.old(0)
        }
        fn entrance(&mut self) -> Result<Buffer, NativeSpaghetti3dError> {
            self.old(1)
        }
        fn selector(&mut self) -> Result<Buffer, NativeSpaghetti3dError> {
            self.old(2)
        }
        fn cavern(&mut self) -> Result<Buffer, NativeSpaghetti3dError> {
            self.old(3)
        }
        fn underground(&mut self) -> Result<Buffer, NativeSpaghetti3dError> {
            self.old(4)
        }
        fn valid_sloped(&self, v: &Buffer, r: Role) -> bool {
            v.tag == self.tag as u32
                && v.kind == (if r == Role::Surface { 0 } else { 2 })
                && v.values.len() == N
        }
        fn valid_rough(&self, v: &Buffer) -> bool {
            v.tag == self.tag as u32 && (v.kind == 1 || v.kind == 4) && v.values.len() == N
        }
        fn valid_cavern(&self, v: &Buffer) -> bool {
            v.tag == self.tag as u32 && v.kind == 3 && v.values.len() == N
        }
        fn leaf(&mut self, kind: Spaghetti3dLeaf) -> Result<Buffer, NativeSpaghetti3dError> {
            let index = kind.index();
            self.leaves[index] += 1;
            if self.fault.kind == 2 && self.fault.arg as usize == index {
                return Err(NativeSpaghetti3dError::Scope);
            }
            let mut v = self.buffer(100 + index as u32)?;
            for (i, value) in v.values.iter_mut().enumerate() {
                *value = match index {
                    0 => {
                        if self.fault.kind == 9 {
                            -0.25
                        } else {
                            SELECTORS[i % 16]
                        }
                    }
                    9 => {
                        if self.fault.kind == 9 {
                            if i == N / 2 { -f32::MAX } else { 0.0 }
                        } else {
                            self.tag as f32 * 0.125
                        }
                    }
                    1..=4 => {
                        if self.fault.kind == 9 {
                            if index == 2 && i == N / 2 {
                                f32::MAX
                            } else {
                                0.0
                            }
                        } else {
                            [0.25, -0.5, 0.75, -1.0][index - 1] + self.tag as f32 * 0.03125
                        }
                    }
                    _ => {
                        if self.fault.kind == 9 {
                            0.0
                        } else {
                            [-0.5, 0.25, -0.5, 0.75][index - 5] + self.tag as f32 * 0.03125
                        }
                    }
                };
            }
            if index == 1 {
                match self.fault.kind {
                    4 => v.tag += 1,
                    5 => {
                        let _ = v.values.pop();
                    }
                    6 => v.kind |= 0x10000,
                    _ => {}
                }
            }
            if self.fault.kind == 7 && index == 0 {
                v.values[N / 2] = f32::NAN;
            }
            if self.fault.kind == 8 && index == 4 {
                v.values[N / 2] = f32::MAX;
            }
            Ok(v)
        }
        fn valid_leaf(&self, v: &Buffer, kind: Spaghetti3dLeaf) -> bool {
            v.tag == self.tag as u32 && v.kind & 0xffff == 100 + kind.index() as u32
        }
        fn leaf_values(v: &Buffer) -> &[f32] {
            &v.values
        }
        fn leaf_work(v: &Buffer) -> NormalCornerWork {
            let mut w = Spaghetti3dLeaf(0).expected();
            if v.kind & 0x10000 != 0 {
                w.layer_samples -= 1;
            }
            w
        }
        fn summary(&self) -> OldSummary {
            self.old
        }
        fn event(&mut self, event: Event, arg: u32) -> Result<(), NativeSpaghetti3dError> {
            assert!(self.event_count < 128);
            self.trace[self.event_count] = Trace {
                tag: event as u32,
                arg,
            };
            self.event_count += 1;
            if (event == Event::Allocate && self.fault.kind == 3 && self.fault.arg == arg)
                || (event == Event::CacheCopy && self.fault.kind == 10 && self.fault.arg == arg)
            {
                return Err(NativeSpaghetti3dError::Allocation);
            }
            if event == Event::Group {
                if arg % 2 == 0 {
                    assert_eq!(self.live[0], 0);
                } else {
                    assert_eq!(self.live[0], 4);
                    self.live[0] = 0;
                    self.live[2] += 1;
                }
            }
            if event == Event::Allocate && ((3..=6).contains(&arg) || (8..=11).contains(&arg)) {
                self.live[0] += 1;
                self.live[1] = self.live[1].max(self.live[0]);
            }
            if event == Event::Pass && (arg == 8 || arg == 9) {
                assert_eq!(self.live[0], 4);
            }
            if event == Event::Pass && (arg == 10 || arg == 11 || arg == 12) {
                assert_eq!(self.live[0], 0);
            }
            Ok(())
        }
    }
    #[repr(C)]
    struct Held {
        old: [Option<Buffer>; 5],
        field: Option<NativeSpaghetti3dVolume>,
        issued: [Option<u64>; 6],
    }
    impl Held {
        fn empty() -> Self {
            Self {
                old: core::array::from_fn(|_| None),
                field: None,
                issued: [None; 6],
            }
        }
        fn keep_old(&mut self, index: usize, value: Buffer, tag: u64) {
            let slot = if index < 2 { index } else { index + 1 };
            // Independent synthetic input hash, established when issued without
            // reading its payload. Two later scans fit the unchanged12N budget.
            self.issued[slot] = Some((0..N).fold(0_u64, |h, _| {
                h.wrapping_mul(31)
                    .wrapping_add(u64::from((tag as f32).to_bits()))
            }));
            self.old[index] = Some(value);
        }
        fn keep_field(&mut self, value: NativeSpaghetti3dVolume, tag: u64) {
            // The independent expected function repeats every 16 selector lanes.
            // Compute those bits once; the full hash fold uses integer work only.
            let expected_bits: [u32; 16] =
                core::array::from_fn(|i| expected_value(i, tag).to_bits());
            self.issued[2] = Some((0..N).fold(0_u64, |h, i| {
                h.wrapping_mul(31)
                    .wrapping_add(u64::from(expected_bits[i % 16]))
            }));
            self.field = Some(value);
        }
        fn hashes(&self) -> [Option<u64>; 6] {
            [
                self.old[0].as_ref().map(|v| hash(&v.values)),
                self.old[1].as_ref().map(|v| hash(&v.values)),
                self.field.as_ref().map(|v| hash(v.values())),
                self.old[2].as_ref().map(|v| hash(&v.values)),
                self.old[3].as_ref().map(|v| hash(&v.values)),
                self.old[4].as_ref().map(|v| hash(&v.values)),
            ]
        }
    }
    fn hash(v: &[f32]) -> u64 {
        v.iter().fold(0_u64, |a, b| {
            a.wrapping_mul(31).wrapping_add(u64::from(b.to_bits()))
        })
    }
    fn fixture(fault: Fault, tag: u64) -> Result<Engine<Fake>, NativeSpaghetti3dError> {
        let m = NativeSpaghetti3dMemory::normal_overworld()?;
        Engine::new(Fake::new(fault, tag), NativeSpaghetti3dLimits::hard(m), m)
    }
    fn metadata() -> Result<(), NativeSpaghetti3dError> {
        let m = NativeSpaghetti3dMemory::normal_overworld()?;
        let bytes = size_of::<Engine<Fake>>()
            + size_of::<Held>()
            + size_of::<[Vec<f32>; 4]>()
            + 3 * size_of::<Vec<f32>>()
            + size_of::<Vec<f32>>()
            + size_of::<Buffer>()
            + 2 * size_of::<NativeSpaghetti3dWork>()
            + size_of::<OldSummary>()
            + size_of::<NativeRoughnessWork>()
            + size_of::<[Option<u64>; 6]>()
            + 19 * size_of::<usize>()
            + 1536;
        assert!(size_of::<Fake>() <= 1304);
        assert!(size_of::<Engine<Fake>>() <= 2216);
        assert!(size_of::<Buffer>() <= 32);
        assert!(size_of::<Option<Buffer>>() <= 48);
        assert!(size_of::<Held>() <= 512);
        assert!(bytes <= 7136);
        assert!(bytes <= 8192);
        assert_eq!(size_of::<Trace>(), 8);
        assert_eq!(size_of::<[Trace; 128]>(), 1024);
        assert!(
            size_of::<[usize; 17]>()
                + size_of::<[usize; 10]>()
                + size_of::<[usize; 5]>()
                + size_of::<NativeSpaghetti3dError>()
                + 40 * size_of::<usize>()
                + size_of::<[u32; 16]>()
                <= 1536
        );
        // Four full comparisons plus nine independent 16-value issued patterns.
        // Ten scalar multiply/add operations per expected_value, without CSE.
        assert_eq!(4 * N * 10 + 9 * 16 * 10, 50440);
        assert!(4 * N * 10 + 9 * 16 * 10 <= 128 * N);
        let aux = FLOAT + 24576 + NB + 8192;
        assert_eq!(aux, 128048);
        assert!(aux <= 131072);
        eprintln!(
            "native spaghetti3d private sizeof: {m:?}; fixture metadata={bytes}; auxiliary={aux}"
        );
        Ok(())
    }
    fn complete(
        e: &mut Engine<Fake>,
        h: &mut Held,
        tag: u64,
    ) -> Result<(), NativeSpaghetti3dError> {
        h.keep_old(0, e.sloped(Role::Surface)?, tag);
        h.keep_old(1, e.rough(Role::EntranceRoughness)?, tag);
        h.keep_field(e.field()?, tag);
        h.keep_old(2, e.sloped(Role::Selector)?, tag);
        h.keep_old(3, e.cavern()?, tag);
        h.keep_old(4, e.rough(Role::UndergroundRoughness)?, tag);
        Ok(())
    }
    fn terminal(e: &mut Engine<Fake>, held: &Held) {
        assert_eq!(
            held.hashes(),
            held.issued,
            "issued outputs changed during the failing call"
        );
        let frozen = e.snapshot();
        let calls = e.source.calls;
        let leaves = e.source.leaves;
        let events = e.source.event_count;
        let allocations = e.source.allocations;
        let live = e.source.live;
        let cache = e.tail.cache.as_ref().map(|v| v.as_ptr());
        assert_eq!(e.field().err(), Some(NativeSpaghetti3dError::FailedCarrier));
        assert_eq!(
            e.sloped(Role::Surface).err(),
            Some(NativeSpaghetti3dError::FailedCarrier)
        );
        assert_eq!(
            e.cavern().err(),
            Some(NativeSpaghetti3dError::FailedCarrier)
        );
        assert_eq!(e.snapshot(), frozen);
        assert_eq!(held.hashes(), held.issued);
        assert_eq!(e.source.calls, calls);
        assert_eq!(e.source.leaves, leaves);
        assert_eq!(e.source.event_count, events);
        assert_eq!(e.source.allocations, allocations);
        assert_eq!(e.source.live, live);
        assert_eq!(e.tail.cache.as_ref().map(|v| v.as_ptr()), cache);
    }
    const EXPECTED_FACTOR_BITS: [u32; 4] = [0x3f400000, 0x3f800000, 0x3fc00000, 0x40000000];
    fn expected_value(i: usize, tag: u64) -> f32 {
        let index = INDICES[i % 16];
        let factor = f32::from_bits(EXPECTED_FACTOR_BITS[index]);
        let l = ([0.25, -0.5, 0.75, -1.0][index] + tag as f32 * 0.03125) * factor;
        let r = ([-0.5, 0.25, -0.5, 0.75][index] + tag as f32 * 0.03125) * factor;
        let l = l.abs();
        let r = r.abs();
        let maximum = if r > l { r } else { l };
        let t = tag as f32 * 0.125;
        let t = t * f32::from_bits(0xbc3c6a80);
        let t = t + f32::from_bits(0xbd9cac08);
        let result = maximum + t;
        if result < -1.0 {
            -1.0
        } else if result > 1.0 {
            1.0
        } else {
            result
        }
    }
    fn success(tag: u64) -> Result<(), NativeSpaghetti3dError> {
        let mut e = fixture(Fault::default(), tag)?;
        let mut held = Held::empty();
        complete(&mut e, &mut held, tag)?;
        let field = held.field.as_ref().ok_or(NativeSpaghetti3dError::Scope)?;
        assert!(!field.canonical());
        assert_eq!(field.seed(), tag as i64);
        assert_eq!(field.sizes(), [5, 49, 5]);
        for (i, value) in field.values().iter().enumerate() {
            assert_eq!(value.to_bits(), expected_value(i, tag).to_bits());
        }
        assert_eq!(FACTORS.map(f32::to_bits), EXPECTED_FACTOR_BITS);
        let reciprocal_bits = [
            0x3ff5555555555555,
            0x3ff0000000000000,
            0x3fe5555555555555,
            0x3fe0000000000000,
        ];
        for (branch, bits) in reciprocal_bits.into_iter().enumerate() {
            for offset in [1, 5] {
                let scales = Spaghetti3dLeaf((branch + offset) as u8).scales();
                assert_eq!(scales.0.to_bits(), bits);
                assert_eq!(scales.1.to_bits(), bits);
            }
        }
        assert_eq!(Spaghetti3dLeaf(0).scales(), (2.0, 1.0));
        assert_eq!(Spaghetti3dLeaf(9).scales(), (1.0, 1.0));
        assert_eq!(native_max(-0.0, 0.0).to_bits(), (-0.0_f32).to_bits());
        assert_eq!(native_max(0.0, -0.0).to_bits(), 0.0_f32.to_bits());
        {
            let mut frozen = e.snapshot();
            assert_eq!(frozen.stage.count(Counter::Completed), 6);
            assert_eq!(frozen.stage.count(Counter::Returned), 6 * N);
            assert_eq!(frozen.reservations, [99900, 59 * N, 79, FLOAT]);
            assert_eq!(frozen.modeled_layers(), 99900);
            assert_eq!(frozen.canonical_layers(), 0);
            assert_eq!(frozen.semantic_values(), 59 * N);
            assert_eq!(frozen.vectors(), 79);
            assert_eq!(frozen.stage.count(Counter::FieldCompleted), 1);
            assert_eq!(frozen.stage.count(Counter::NativeCompleted), 10);
            assert_eq!(frozen.stage.count(Counter::OwnVectors), 12);
            assert_eq!(frozen.stage.count(Counter::RarityFills), 1);
            assert_eq!(frozen.stage.count(Counter::RarityHits), 1);
            assert_eq!(frozen.stage.count(Counter::RarityCopies), 2 * N);
            assert_eq!(frozen.stage.count(Counter::LeafCopies), 10 * N);
            assert_eq!(frozen.stage.count(Counter::Semantic), 29 * N);
            assert_eq!(frozen.stage.passes, [N; 17]);
            assert_eq!(frozen.stage.leaves, [Spaghetti3dLeaf(0).expected(); 10]);
            assert_eq!(e.source.calls, [1; 5]);
            assert_eq!(e.source.leaves, [1; 10]);
            assert_eq!(e.source.allocations, 15);
            assert_eq!(e.source.live[1], 4);
            assert_eq!(e.source.live[2], 2);
            assert_eq!(e.source.event_count, 76);
            assert!(e.field().is_err());
            frozen.stage.counters[Counter::Attempted as usize] += 1;
            frozen.flags |= 1;
            assert_eq!(e.snapshot(), frozen);
        }
        terminal(&mut e, &held);
        Ok(())
    }
    fn prefix_passes(native: usize) -> [usize; 17] {
        // Fixed native schedule: four A products/select/abs, four B
        // products/select/abs, then max and three thickness/final passes.
        let mut p = [0; 17];
        for branch in 0..4 {
            if native >= branch + 2 {
                p[branch] = N;
            }
            if native >= branch + 6 {
                p[branch + 4] = N;
            }
        }
        if native >= 5 {
            p[8] = N;
            p[10] = N;
        }
        if native >= 9 {
            p[9] = N;
            p[11] = N;
            p[12] = N;
        }
        p
    }
    fn fault_prefix(mode: u32, error: NativeSpaghetti3dError, e: &Engine<Fake>) {
        let wrong = mode < 6;
        let old_failure = (6..=10).contains(&mode);
        let full = matches!(mode, 3 | 4 | 8..=10);
        let field = full || mode >= 11;
        let completed = match mode {
            0 => 0,
            1 | 5 => 1,
            2 => 2,
            3 => 3,
            4 => 4,
            6 => 0,
            7 => 1,
            8 => 3,
            9 => 4,
            10 => 5,
            _ => 2,
        };
        let old_calls = match mode {
            0 => 0,
            1 | 5 => 1,
            2 | 3 => 2,
            4 => 3,
            6..=10 => (mode - 5) as usize,
            _ => 2,
        };
        let old_ok = old_calls - usize::from(old_failure);
        let native_ok = if full {
            10
        } else {
            match mode {
                11..=20 => (mode - 11) as usize,
                21..=32 => [0, 0, 1, 2, 3, 4, 5, 5, 6, 7, 8, 9][(mode - 21) as usize],
                33..=36 | 39 => 1,
                37 | 40 => 5,
                38 => 10,
                _ => 0,
            }
        };
        let native_failed = (11..=20).contains(&mode) || (33..=35).contains(&mode);
        let native_attempts = native_ok + usize::from(native_failed);
        let own = if full {
            12
        } else {
            match mode {
                11..=20 => [2, 3, 4, 5, 6, 8, 9, 10, 11, 12][(mode - 11) as usize],
                21..=32 => (mode - 20) as usize,
                33..=35 => 3,
                36 | 39 => 2,
                37 => 6,
                38 => 12,
                40 => 7,
                _ => 0,
            }
        };
        let reads = if !field {
            0
        } else if full {
            2
        } else {
            match mode {
                21 => 0,
                11..=15 | 22..=27 | 33..=37 | 39 => 1,
                _ => 2,
            }
        };
        let fills = usize::from(field && !matches!(mode, 11 | 21 | 22 | 36));
        let hits = usize::from(reads == 2);
        let copies = if fills == 0 || mode == 39 {
            0
        } else if mode == 40 {
            N
        } else {
            reads * N
        };
        let leaf_copies = if mode == 36 { N / 2 } else { native_ok * N };
        let remaining = match mode {
            36..=38 => N - N / 2,
            39 | 40 => N,
            _ => 0,
        };
        let stage = if full {
            16
        } else {
            match mode {
                11..=20 => [0, 200, 0, 1, 2, 200, 4, 5, 6, 12][(mode - 11) as usize],
                21..=32 => [0, 0, 200, 0, 1, 2, 10, 200, 4, 5, 6, 12][(mode - 21) as usize],
                33..=35 | 39 | 40 => 200,
                36 => 100,
                37 => 3,
                38 => 15,
                _ => 0,
            }
        };
        let role = match mode {
            0 | 1 | 5 | 6 => 0,
            2 | 7 => 1,
            4 | 8 => 3,
            9 => 4,
            10 => 5,
            _ => 2,
        };
        let expected_error = match mode {
            0..=5 => NativeSpaghetti3dError::Order {
                expected: completed as u32,
                requested: match mode {
                    0 => Role::EntranceRoughness,
                    1 => Role::Spaghetti3d,
                    2 => Role::Selector,
                    3 => Role::Cavern,
                    4 => Role::UndergroundRoughness,
                    _ => Role::Surface,
                },
            },
            21..=32 | 39 | 40 => NativeSpaghetti3dError::Allocation,
            36 => NativeSpaghetti3dError::NonFinite {
                stage: 100,
                index: N / 2,
            },
            37 => NativeSpaghetti3dError::NonFinite {
                stage: 3,
                index: N / 2,
            },
            38 => NativeSpaghetti3dError::NonFinite {
                stage: 15,
                index: N / 2,
            },
            _ => NativeSpaghetti3dError::Scope,
        };
        let mut passes = if full {
            [N; 17]
        } else {
            prefix_passes(native_ok)
        };
        if mode == 37 {
            passes[3] = N / 2;
            passes[8] = 0;
            passes[10] = 0;
        }
        if mode == 38 {
            passes[13] = N;
            passes[14] = N;
            passes[15] = N / 2;
        }
        let w = e.snapshot();
        assert_eq!(error, expected_error, "fault={mode}");
        assert_eq!(
            w.stage.count(Counter::Attempted),
            completed + 1,
            "fault={mode}"
        );
        let admitted = if wrong { completed } else { completed + 1 };
        assert_eq!(w.stage.count(Counter::Admitted), admitted, "fault={mode}");
        assert_eq!(w.stage.count(Counter::Completed), completed, "fault={mode}");
        assert_eq!(
            w.stage.count(Counter::Returned),
            completed * N,
            "fault={mode}"
        );
        assert_eq!(
            w.reservations,
            if admitted == 0 {
                [0; 4]
            } else {
                [99900, 59 * N, 79, 90380]
            }
        );
        assert_eq!(w.stage.active_role, role, "fault={mode}");
        assert_eq!(w.stage.active_stage, stage, "fault={mode}");
        assert_eq!(w.stage.count(Counter::FieldAttempts), usize::from(field));
        assert_eq!(w.stage.count(Counter::FieldCompleted), usize::from(full));
        assert_eq!(w.stage.count(Counter::NativeAttempts), native_attempts);
        assert_eq!(w.stage.count(Counter::NativeCompleted), native_ok);
        assert_eq!(w.stage.count(Counter::OwnVectors), own);
        assert_eq!(w.stage.count(Counter::RarityReads), reads);
        assert_eq!(w.stage.count(Counter::RarityLookups), reads);
        assert_eq!(
            w.stage.count(Counter::RarityFillAttempts),
            usize::from(reads != 0)
        );
        assert_eq!(w.stage.count(Counter::RarityFills), fills);
        assert_eq!(w.stage.count(Counter::RarityHits), hits);
        assert_eq!(w.stage.count(Counter::RarityCopies), copies);
        assert_eq!(w.stage.count(Counter::LeafCopies), leaf_copies);
        assert_eq!(w.stage.count(Counter::ModeledLayers), native_ok * 2 * N);
        assert_eq!(w.stage.count(Counter::CanonicalLayers), 0);
        assert_eq!(
            w.stage.count(Counter::Semantic),
            leaf_copies + copies + passes.iter().sum::<usize>()
        );
        assert_eq!(
            w.stage.count(Counter::FailedNativeUpper),
            if native_failed { 2 * N } else { 0 }
        );
        assert_eq!(
            w.stage.count(Counter::FailedLookupUpper),
            usize::from(native_failed)
        );
        assert_eq!(
            w.stage.count(Counter::FailedRemaining),
            remaining,
            "fault={mode}"
        );
        assert_eq!(
            w.stage.count(Counter::FailedInnerUpper),
            match mode {
                6 => 50900,
                7 => 4900,
                9 => 19600,
                _ => 0,
            }
        );
        assert_eq!(w.stage.passes, passes, "fault={mode}");
        let normal = NormalCornerWork {
            output_values: 1225,
            layer_samples: 2450,
            parameter_sets: 2,
            coordinate_admissions: 7362,
            weighted_additions: 2450,
        };
        for (i, work) in w.stage.leaves.into_iter().enumerate() {
            assert_eq!(
                work,
                if i < native_ok {
                    normal
                } else {
                    NormalCornerWork::default()
                }
            );
        }
        assert_eq!(
            e.source.calls,
            core::array::from_fn(|i| if i < old_calls { 1 } else { 0 })
        );
        assert_eq!(
            e.source.leaves,
            core::array::from_fn(|i| if i < native_attempts { 1 } else { 0 })
        );
        let native_buffers = if (33..=35).contains(&mode) {
            2
        } else {
            native_ok
        };
        assert_eq!(e.source.allocations, old_ok + native_buffers);
        assert_eq!(e.tail.cache.is_some(), fills != 0);
        let groups = usize::from(own >= 3)
            + usize::from(passes[8] == N)
            + usize::from(own >= 8)
            + usize::from(passes[9] == N);
        let field_events = if field {
            1 + own
                + reads
                + native_attempts
                + native_ok
                + passes.iter().filter(|v| **v != 0).count()
                + groups
                + fills
                + if fills != 0 { reads } else { 0 }
                + usize::from(full)
                + 1
        } else {
            0
        };
        assert_eq!(
            e.source.event_count,
            old_calls * 3 + field_events + usize::from(wrong),
            "fault={mode}"
        );
        if mode == 39 {
            assert_eq!((fills, hits, copies, native_ok), (1, 0, 0, 1));
        }
        if mode == 40 {
            assert_eq!((fills, hits, copies, native_ok), (1, 1, N, 5));
            assert_eq!(e.source.leaves[0], 1);
        }
    }
    #[test]
    fn native_spaghetti3d_order_threshold_math_custody() -> Result<(), NativeSpaghetti3dError> {
        metadata()?;
        for tag in [0, 7] {
            success(tag)?;
        }
        Ok(())
    }
    #[test]
    fn native_spaghetti3d_caps_faults_terminal() -> Result<(), NativeSpaghetti3dError> {
        metadata()?;
        let mut fixtures = 2;
        {
            success(2)?;
        }
        fixtures += 1;
        let m = NativeSpaghetti3dMemory::normal_overworld()?;
        let hard = NativeSpaghetti3dLimits::hard(m);
        for (index, value) in hard.maxima.into_iter().enumerate() {
            for wrong in [0, value - 1] {
                let mut bad = hard;
                bad.maxima[index] = wrong;
                assert_eq!(
                    preflight(
                        ChunkPos { x: 0, z: 0 },
                        PlanarTerrainContext::UnblendedCacheEnabled,
                        bad
                    )
                    .err(),
                    Some(NativeSpaghetti3dError::InvalidLimit(index))
                );
                fixtures += 1;
            }
        }
        for mode in 0..41 {
            let fault = match mode {
                6..=10 => Fault {
                    kind: 1,
                    arg: mode - 6,
                },
                11..=20 => Fault {
                    kind: 2,
                    arg: mode - 11,
                },
                21..=32 => Fault {
                    kind: 3,
                    arg: mode - 20,
                },
                33 => Fault { kind: 4, arg: 0 },
                34 => Fault { kind: 5, arg: 0 },
                35 => Fault { kind: 6, arg: 0 },
                36 => Fault { kind: 7, arg: 0 },
                37 => Fault { kind: 8, arg: 0 },
                38 => Fault { kind: 9, arg: 0 },
                39..=40 => Fault {
                    kind: 10,
                    arg: mode - 38,
                },
                _ => Fault::default(),
            };
            let mut e = fixture(fault, 3)?;
            let mut h = Held::empty();
            let error = if mode >= 6 {
                complete(&mut e, &mut h, 3).err()
            } else {
                match mode {
                    0 => e.rough(Role::EntranceRoughness).err(),
                    _ => {
                        h.keep_old(0, e.sloped(Role::Surface)?, 3);
                        if mode == 5 {
                            e.sloped(Role::Surface).err()
                        } else if mode == 1 {
                            e.field().err()
                        } else {
                            h.keep_old(1, e.rough(Role::EntranceRoughness)?, 3);
                            if mode == 2 {
                                e.sloped(Role::Selector).err()
                            } else {
                                h.keep_field(e.field()?, 3);
                                if mode == 3 {
                                    e.cavern().err()
                                } else {
                                    h.keep_old(2, e.sloped(Role::Selector)?, 3);
                                    e.rough(Role::UndergroundRoughness).err()
                                }
                            }
                        }
                    }
                }
            };
            let error = error.ok_or(NativeSpaghetti3dError::Scope)?;
            assert_eq!(e.tail.flags & 1, 1);
            fault_prefix(mode, error, &e);
            terminal(&mut e, &h);
            fixtures += 1;
        }
        success(4)?;
        fixtures += 1;
        assert_eq!(fixtures, 73);
        assert_eq!(fixtures * 12 * N, 1073100);
        assert_eq!(fixtures * 59 * N, 5276075);
        Ok(())
    }
}
