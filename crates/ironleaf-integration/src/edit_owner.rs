//! Original resident edit ownership and one-chunk checkpoint contracts.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, RwLock},
};

use ironleaf_model::{
    BlockEntityRecord, BlockEntityTypeId, BlockPos, BlockState, BlockWorld, ChunkPos,
    DimensionGeometry, VanillaBlockState, WorldError,
};
use ironleaf_nbt::{
    NbtLimits, RootMode,
    views::{ValueView, view_exact},
};
use ironleaf_sim::{AdvanceError, BlockCommand, BlockEvent, BlockOutcome, Simulation};
use ironleaf_storage::{
    actors::{StoredStack, StoredToolWear},
    region_checkpoint::{StoredContainerKind, StoredContainerRecord},
};
use ironleaf_wire::frame::FrameLimits;
use ironleaf_world::{
    CHUNK_SECTION_COUNT, ChunkSectionView, ChunkSnapshot, ChunkStore, SnapshotCaptureError,
    SnapshotError,
    chunk_light::{BlockLightProps, BlockLightShapeProps, ChunkLightData},
    chunk_position,
};

pub const MAXIMUM_STAGED_WORLD_ENTRIES: usize = 4096;
pub const FULL_DEPTH_REGION_ENTRIES: usize =
    ironleaf_world::normal_block_interpolation::NORMAL_BLOCK_COUNT;
pub const MAX_CHUNK_BLOCK_ENTITIES: usize = 4096;
const DISPOSABLE_REGION_CHUNKS: usize = 9;
const MAX_REGION_DELTAS: usize = 262_144;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagedEditError {
    InvalidLimit,
    StageCapacity,
    Conflict {
        expected: BlockState,
        actual: BlockState,
    },
    NoChange,
    World(WorldError),
    Edit(EditError),
    Snapshot(SnapshotCaptureError),
    Invariant,
}

#[derive(Debug)]
pub(crate) struct StagedEditorEdit {
    candidate: ChunkEditor,
    event: BlockEvent,
    previous_entries: usize,
    entries: usize,
}
impl StagedEditorEdit {
    pub(crate) fn into_parts(self) -> (ChunkEditor, BlockEvent, usize, usize) {
        (
            self.candidate,
            self.event,
            self.previous_entries,
            self.entries,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    Restore(SnapshotError),
    Simulation(AdvanceError),
    WrongChunk,
    InvalidRegion,
    PersistenceDisabled,
    RevisionOverflow,
    InvalidGeneration,
    GenerationOverflow,
    GenerationMismatch { expected: u64, actual: u64 },
    StaleCheckpoint,
    SnapshotUnavailable,
    SnapshotCapture(SnapshotCaptureError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedCheckpoint {
    snapshot: ChunkSnapshot,
    revision: u64,
    expected_generation: Option<u64>,
}

impl PreparedCheckpoint {
    pub fn snapshot(&self) -> &ChunkSnapshot {
        &self.snapshot
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn expected_generation(&self) -> Option<u64> {
        self.expected_generation
    }
    pub(crate) fn into_snapshot(self) -> ChunkSnapshot {
        self.snapshot
    }
}

#[derive(Debug, Clone)]
struct CachedWirePayload {
    revision: u64,
    context_key: Option<u128>,
    payload: Arc<[u8]>,
}

#[derive(Debug, Clone)]
struct CachedCompressedFrame {
    revision: u64,
    context_key: Option<u128>,
    raw_len: usize,
    maximum_body_bytes: usize,
    maximum_length_prefix_bytes: usize,
    frame: Arc<[u8]>,
}

#[derive(Debug, Clone)]
struct CachedChunkLight {
    revision: u64,
    light: Arc<ChunkLightData>,
}

/// Owns one checkpointable chunk or one disposable 3x3 region. All mutable
/// resident state shares this owner's edit revision and simulation clock.
#[derive(Debug)]
pub struct ChunkEditor {
    world: ChunkStore,
    simulation: Simulation,
    position: ChunkPos,
    revision: u64,
    persisted_generation: Option<u64>,
    dirty: bool,
    maximum_entries: usize,
    disposable_region: bool,
    streaming_radius: Option<i32>,
    persisted_deltas: Arc<BTreeMap<ChunkPos, Arc<BTreeMap<BlockPos, BlockState>>>>,
    persisted_delta_count: usize,
    region_breakable_count: u64,
    vanilla_ids: bool,
    block_entities: BTreeMap<ChunkPos, BTreeMap<BlockPos, BlockEntityRecord>>,
    wire_payload_cache: RwLock<BTreeMap<ChunkPos, CachedWirePayload>>,
    compressed_frame_cache: RwLock<BTreeMap<(ChunkPos, usize), CachedCompressedFrame>>,
    light_cache: RwLock<BTreeMap<ChunkPos, CachedChunkLight>>,
}

impl ChunkEditor {
    pub fn new(snapshot: ChunkSnapshot, maximum_entries: usize) -> Result<Self, EditError> {
        Self::construct_with_geometry(
            DimensionGeometry::OVERWORLD,
            snapshot,
            None,
            maximum_entries,
            true,
            false,
        )
    }

    pub fn new_with_geometry(
        geometry: DimensionGeometry,
        snapshot: ChunkSnapshot,
        maximum_entries: usize,
    ) -> Result<Self, EditError> {
        Self::construct_with_geometry(geometry, snapshot, None, maximum_entries, true, false)
    }

    /// Admit exactly the center and its eight resident neighbors in RAM.
    /// Every chunk shares a default state and the normal per-chunk edit cap.
    pub fn new_disposable_region(
        center: ChunkPos,
        snapshots: Vec<ChunkSnapshot>,
        maximum_entries: usize,
    ) -> Result<Self, EditError> {
        if maximum_entries > MAXIMUM_STAGED_WORLD_ENTRIES {
            return Err(EditError::InvalidRegion);
        }
        Self::construct_disposable_region_with_geometry(
            DimensionGeometry::OVERWORLD,
            center,
            snapshots,
            maximum_entries,
        )
    }

    pub fn new_disposable_region_with_geometry(
        geometry: DimensionGeometry,
        center: ChunkPos,
        snapshots: Vec<ChunkSnapshot>,
        maximum_entries: usize,
    ) -> Result<Self, EditError> {
        if maximum_entries > MAXIMUM_STAGED_WORLD_ENTRIES {
            return Err(EditError::InvalidRegion);
        }
        Self::construct_disposable_region_with_geometry(
            geometry,
            center,
            snapshots,
            maximum_entries,
        )
    }

    /// Full-height disposable uploads use a separate cap; stored and legacy
    /// editors retain their entry budgets.
    pub(crate) fn new_full_depth_region(
        center: ChunkPos,
        snapshots: Vec<ChunkSnapshot>,
    ) -> Result<Self, EditError> {
        if snapshots.len() != DISPOSABLE_REGION_CHUNKS {
            return Err(EditError::InvalidRegion);
        }
        validate_snapshots_for_geometry(DimensionGeometry::OVERWORLD, &snapshots)?;
        Self::construct_disposable_region_with_geometry(
            DimensionGeometry::OVERWORLD,
            center,
            snapshots,
            FULL_DEPTH_REGION_ENTRIES,
        )
    }

    /// Admit a `(2 * radius + 1) x (2 * radius + 1)` full-height streaming window
    /// around `center` with sparse delta persistence across unload/reload.
    pub fn new_streaming_overworld(
        center: ChunkPos,
        radius: i32,
        snapshots: Vec<ChunkSnapshot>,
    ) -> Result<Self, EditError> {
        Self::new_streaming_with_geometry_mode(
            DimensionGeometry::OVERWORLD,
            center,
            radius,
            snapshots,
            false,
        )
    }

    pub fn new_streaming_with_geometry(
        geometry: DimensionGeometry,
        center: ChunkPos,
        radius: i32,
        snapshots: Vec<ChunkSnapshot>,
    ) -> Result<Self, EditError> {
        Self::new_streaming_with_geometry_mode(geometry, center, radius, snapshots, false)
    }

    /// Admit a `(2 * radius + 1) x (2 * radius + 1)` streaming window for canonical
    /// MC 26.3 `VanillaBlockState(0..=35722)` IDs under any `DimensionGeometry`.
    pub fn new_vanilla_streaming_with_geometry(
        geometry: DimensionGeometry,
        center: ChunkPos,
        radius: i32,
        snapshots: Vec<ChunkSnapshot>,
    ) -> Result<Self, EditError> {
        Self::new_streaming_with_geometry_mode(geometry, center, radius, snapshots, true)
    }

    fn new_streaming_with_geometry_mode(
        geometry: DimensionGeometry,
        center: ChunkPos,
        radius: i32,
        snapshots: Vec<ChunkSnapshot>,
        vanilla_ids: bool,
    ) -> Result<Self, EditError> {
        let (radius_u32, expected_len) = streaming_window_bounds(center, radius)?;
        if snapshots.len() != expected_len {
            return Err(EditError::InvalidRegion);
        }
        validate_snapshots_for_geometry(geometry, &snapshots)?;
        let mut world = ChunkStore::new_with_geometry(
            geometry,
            snapshots[0].default_state,
            expected_len,
            FULL_DEPTH_REGION_ENTRIES,
        );
        let mut region_breakable_count = 0_u64;
        for snapshot in snapshots {
            let position = snapshot.position;
            if center.x.abs_diff(position.x) > radius_u32
                || center.z.abs_diff(position.z) > radius_u32
                || world.is_loaded(position)
            {
                return Err(EditError::InvalidRegion);
            }
            region_breakable_count = region_breakable_count
                .checked_add(count_snapshot_region_breakable(&snapshot)?)
                .ok_or(EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
            world.restore_chunk(&snapshot).map_err(EditError::Restore)?;
        }
        Ok(Self::streaming_store(
            world,
            center,
            radius,
            region_breakable_count,
            vanilla_ids,
        ))
    }

    /// The dimension already owns validated sections. Share the initial
    /// window until an edit on either side detaches the affected section.
    pub(crate) fn from_loaded_vanilla_window(
        source: &ChunkStore,
        center: ChunkPos,
        radius: i32,
    ) -> Result<Self, EditError> {
        let (_, capacity) = streaming_window_bounds(center, radius)?;
        if capacity > source.loaded_chunks() {
            return Err(EditError::InvalidRegion);
        }
        let mut world = ChunkStore::new_with_geometry(
            source.geometry(),
            source.default_state(),
            capacity,
            FULL_DEPTH_REGION_ENTRIES,
        );
        let mut count = 0_u64;
        for z in center.z - radius..=center.z + radius {
            for x in center.x - radius..=center.x + radius {
                let pos = ChunkPos { x, z };
                if source.chunk_has_extra_entries(pos) != Some(false)
                    || !world.share_loaded_chunk(source, pos)
                {
                    return Err(EditError::InvalidRegion);
                }
                let entries =
                    count_chunk_breakable_materials(source, pos, FULL_DEPTH_REGION_ENTRIES)?;
                count = count
                    .checked_add(entries)
                    .ok_or(EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
            }
        }
        Ok(Self::streaming_store(world, center, radius, count, true))
    }

    fn streaming_store(
        world: ChunkStore,
        center: ChunkPos,
        radius: i32,
        region_breakable_count: u64,
        vanilla_ids: bool,
    ) -> Self {
        Self {
            world,
            simulation: Simulation::new(1),
            position: center,
            revision: 0,
            persisted_generation: None,
            dirty: true,
            maximum_entries: FULL_DEPTH_REGION_ENTRIES,
            disposable_region: true,
            streaming_radius: Some(radius),
            persisted_deltas: Arc::default(),
            persisted_delta_count: 0,
            region_breakable_count,
            vanilla_ids,
            block_entities: BTreeMap::new(),
            wire_payload_cache: RwLock::new(BTreeMap::new()),
            compressed_frame_cache: RwLock::new(BTreeMap::new()),
            light_cache: RwLock::new(BTreeMap::new()),
        }
    }

    fn construct_disposable_region_with_geometry(
        geometry: DimensionGeometry,
        center: ChunkPos,
        snapshots: Vec<ChunkSnapshot>,
        maximum_entries: usize,
    ) -> Result<Self, EditError> {
        if snapshots.len() != DISPOSABLE_REGION_CHUNKS {
            return Err(EditError::InvalidRegion);
        }
        let radius_u32 = valid_window_bounds(center, 1)?;
        let mut world = ChunkStore::new_with_geometry(
            geometry,
            snapshots[0].default_state,
            DISPOSABLE_REGION_CHUNKS,
            maximum_entries,
        );
        let mut region_breakable_count = 0_u64;
        for snapshot in snapshots {
            let position = snapshot.position;
            if center.x.abs_diff(position.x) > radius_u32
                || center.z.abs_diff(position.z) > radius_u32
                || world.is_loaded(position)
            {
                return Err(EditError::InvalidRegion);
            }
            region_breakable_count = region_breakable_count
                .checked_add(count_snapshot_region_breakable(&snapshot)?)
                .ok_or(EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
            world.restore_chunk(&snapshot).map_err(EditError::Restore)?;
        }
        Ok(Self {
            world,
            simulation: Simulation::new(1),
            position: center,
            revision: 0,
            persisted_generation: None,
            dirty: true,
            maximum_entries,
            disposable_region: true,
            streaming_radius: None,
            persisted_deltas: Arc::default(),
            persisted_delta_count: 0,
            region_breakable_count,
            vanilla_ids: false,
            block_entities: BTreeMap::new(),
            wire_payload_cache: RwLock::new(BTreeMap::new()),
            compressed_frame_cache: RwLock::new(BTreeMap::new()),
            light_cache: RwLock::new(BTreeMap::new()),
        })
    }

    pub fn from_stored(
        snapshot: ChunkSnapshot,
        generation: u64,
        maximum_entries: usize,
    ) -> Result<Self, EditError> {
        if generation == 0 {
            return Err(EditError::InvalidGeneration);
        }
        Self::construct_with_geometry(
            DimensionGeometry::OVERWORLD,
            snapshot,
            Some(generation),
            maximum_entries,
            false,
            false,
        )
    }

    fn construct_with_geometry(
        geometry: DimensionGeometry,
        snapshot: ChunkSnapshot,
        generation: Option<u64>,
        maximum_entries: usize,
        dirty: bool,
        vanilla_ids: bool,
    ) -> Result<Self, EditError> {
        let position = snapshot.position;
        let region_breakable_count = count_snapshot_region_breakable(&snapshot)?;
        let mut world =
            ChunkStore::new_with_geometry(geometry, snapshot.default_state, 1, maximum_entries);
        world.restore_chunk(&snapshot).map_err(EditError::Restore)?;
        Ok(Self {
            world,
            simulation: Simulation::new(1),
            position,
            revision: 0,
            persisted_generation: generation,
            dirty,
            maximum_entries,
            disposable_region: false,
            streaming_radius: None,
            persisted_deltas: Arc::default(),
            persisted_delta_count: 0,
            region_breakable_count,
            vanilla_ids,
            block_entities: BTreeMap::new(),
            wire_payload_cache: RwLock::new(BTreeMap::new()),
            compressed_frame_cache: RwLock::new(BTreeMap::new()),
            light_cache: RwLock::new(BTreeMap::new()),
        })
    }

    pub fn position(&self) -> ChunkPos {
        self.position
    }
    #[inline]
    pub fn geometry(&self) -> DimensionGeometry {
        self.world.geometry()
    }
    #[inline]
    pub fn chunk_store(&self) -> &ChunkStore {
        &self.world
    }
    #[inline]
    pub fn is_vanilla_ids(&self) -> bool {
        self.vanilla_ids
    }
    pub fn is_disposable_region(&self) -> bool {
        self.disposable_region
    }
    pub fn is_streaming_overworld(&self) -> bool {
        self.streaming_radius.is_some()
    }
    pub fn streaming_radius(&self) -> Option<i32> {
        self.streaming_radius
    }
    pub fn deltas_for_chunk(&self, chunk: ChunkPos) -> Option<&BTreeMap<BlockPos, BlockState>> {
        self.persisted_deltas.get(&chunk).map(Arc::as_ref)
    }
    pub fn streaming_deltas(&self) -> Vec<(BlockPos, BlockState)> {
        let mut deltas: Vec<(BlockPos, BlockState)> = self
            .persisted_deltas
            .values()
            .flat_map(|chunk| chunk.iter().map(|(&pos, &state)| (pos, state)))
            .collect();
        deltas.sort_unstable_by_key(|(pos, _)| (pos.x, pos.y, pos.z));
        deltas
    }
    pub(crate) fn entry_ceiling(&self) -> usize {
        if self.disposable_region && self.maximum_entries == FULL_DEPTH_REGION_ENTRIES {
            FULL_DEPTH_REGION_ENTRIES
        } else {
            MAXIMUM_STAGED_WORLD_ENTRIES
        }
    }
    pub fn contains_chunk(&self, chunk: ChunkPos) -> bool {
        self.world.is_loaded(chunk)
    }
    fn resident_positions(&self) -> impl Iterator<Item = ChunkPos> {
        let center = self.position;
        let radius = self
            .streaming_radius
            .unwrap_or_else(|| i32::from(self.disposable_region));
        (-radius..=radius).flat_map(move |dx| {
            (-radius..=radius).map(move |dz| ChunkPos {
                x: center.x + dx,
                z: center.z + dz,
            })
        })
    }
    pub fn default_state(&self) -> BlockState {
        self.world.default_state()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn persisted_generation(&self) -> Option<u64> {
        self.persisted_generation
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        self.world.block(position)
    }

    /// Zero-allocation borrow of one 16x16x16 section (`0..24`, covering `y = -64..320`).
    pub fn chunk_section(
        &self,
        chunk: ChunkPos,
        section_index: usize,
    ) -> Option<ChunkSectionView<'_>> {
        self.world.chunk_section(chunk, section_index)
    }

    /// Zero-allocation borrow of all 24 standard sections (`y = -64..320`).
    pub fn chunk_sections(
        &self,
        chunk: ChunkPos,
    ) -> Option<[ChunkSectionView<'_>; CHUNK_SECTION_COUNT]> {
        self.world.chunk_sections(chunk)
    }

    /// Borrow all sections for any dimension geometry (`16` Nether/End or `24` Overworld).
    pub fn chunk_section_views(&self, chunk: ChunkPos) -> Option<Vec<ChunkSectionView<'_>>> {
        self.world.chunk_section_views(chunk)
    }

    /// Returns a resident `BlockEntityRecord` at `pos`, if present.
    pub fn block_entity(&self, pos: BlockPos) -> Option<&BlockEntityRecord> {
        let chunk = chunk_position(pos);
        self.block_entities.get(&chunk)?.get(&pos)
    }

    /// Returns all resident `BlockEntityRecord`s inside `chunk` ordered by `BlockPos`.
    pub fn chunk_block_entities(&self, chunk: ChunkPos) -> Vec<&BlockEntityRecord> {
        self.block_entities
            .get(&chunk)
            .map_or_else(Vec::new, |map| map.values().collect())
    }

    /// Inserts or replaces a `BlockEntityRecord` inside a resident chunk, bumping
    /// revision and invalidating cached chunk wire payloads.
    pub fn set_block_entity(&mut self, record: BlockEntityRecord) -> Result<(), EditError> {
        let chunk = chunk_position(record.pos);
        if !self.contains_chunk(chunk) || !self.geometry().contains_y(record.pos.y) {
            return Err(EditError::WrongChunk);
        }
        if !record.be_type.is_valid() {
            return Err(EditError::InvalidRegion);
        }
        let next_revision = self
            .revision
            .checked_add(1)
            .ok_or(EditError::RevisionOverflow)?;
        let already_present = self
            .block_entities
            .get(&chunk)
            .is_some_and(|m| m.contains_key(&record.pos));
        if !already_present
            && self
                .block_entities
                .get(&chunk)
                .is_some_and(|m| m.len() >= MAX_CHUNK_BLOCK_ENTITIES)
        {
            return Err(EditError::SnapshotCapture(SnapshotCaptureError::Capacity));
        }
        self.block_entities
            .entry(chunk)
            .or_default()
            .insert(record.pos, record);
        self.revision = next_revision;
        self.dirty = true;
        self.clear_payload_caches();
        Ok(())
    }

    /// Removes a `BlockEntityRecord` at `pos` if present, bumping revision and
    /// invalidating cached chunk wire payloads.
    pub fn remove_block_entity(&mut self, pos: BlockPos) -> Option<BlockEntityRecord> {
        let chunk = chunk_position(pos);
        let removed = self.block_entities.get_mut(&chunk)?.remove(&pos)?;
        if self
            .block_entities
            .get(&chunk)
            .is_some_and(BTreeMap::is_empty)
        {
            self.block_entities.remove(&chunk);
        }
        self.revision = self.revision.saturating_add(1);
        self.dirty = true;
        self.clear_payload_caches();
        Some(removed)
    }

    /// Legacy `StoredContainerRecord` (`Chest`/`Furnace`) compatibility: encodes into a
    /// canonical `BlockEntityRecord` with valid MC 26.3 network NBT compound payload.
    pub fn set_stored_container(
        &mut self,
        container: &StoredContainerRecord,
    ) -> Result<(), EditError> {
        let record = stored_container_to_block_entity(container)?;
        self.set_block_entity(record)
    }

    /// Legacy `StoredContainerRecord` (`Chest`/`Furnace`) compatibility: decodes from a
    /// stored `BlockEntityRecord` if present and compatible.
    pub fn stored_container(&self, pos: BlockPos) -> Option<StoredContainerRecord> {
        let record = self.block_entity(pos)?;
        block_entity_to_stored_container(record)
    }

    /// Returns whether the resident chunk contains non-default entries outside `-64..320`.
    pub fn chunk_has_extra_entries(&self, chunk: ChunkPos) -> Option<bool> {
        self.world.chunk_has_extra_entries(chunk)
    }

    /// Returns the resident chunk's non-default entry count in O(1).
    pub fn chunk_entry_count(&self, chunk: ChunkPos) -> Option<usize> {
        self.world.entry_count(chunk)
    }

    /// Exact resident heap byte footprint of the world store, persisted deltas,
    /// and cached wire payloads.
    pub fn resident_memory_bytes(&self) -> usize {
        const BTREE_ENTRY_OVERHEAD: usize = 8;
        const ARC_HEADER_BYTES: usize = 2 * core::mem::size_of::<usize>();

        let mut total = self.world.resident_memory_bytes();
        if !self.persisted_deltas.is_empty() {
            total += ARC_HEADER_BYTES
                + core::mem::size_of::<BTreeMap<ChunkPos, Arc<BTreeMap<BlockPos, BlockState>>>>();
            for chunk_deltas in self.persisted_deltas.values() {
                total += core::mem::size_of::<ChunkPos>()
                    + core::mem::size_of::<Arc<BTreeMap<BlockPos, BlockState>>>()
                    + BTREE_ENTRY_OVERHEAD
                    + ARC_HEADER_BYTES
                    + core::mem::size_of::<BTreeMap<BlockPos, BlockState>>()
                    + chunk_deltas.len()
                        * (core::mem::size_of::<BlockPos>()
                            + core::mem::size_of::<BlockState>()
                            + BTREE_ENTRY_OVERHEAD);
            }
        }
        if let Ok(guard) = self.wire_payload_cache.read() {
            for entry in guard.values() {
                total += core::mem::size_of::<ChunkPos>()
                    + core::mem::size_of::<CachedWirePayload>()
                    + BTREE_ENTRY_OVERHEAD
                    + ARC_HEADER_BYTES
                    + entry.payload.len();
            }
        }
        if let Ok(guard) = self.compressed_frame_cache.read() {
            for entry in guard.values() {
                total += core::mem::size_of::<(ChunkPos, usize)>()
                    + core::mem::size_of::<CachedCompressedFrame>()
                    + BTREE_ENTRY_OVERHEAD
                    + ARC_HEADER_BYTES
                    + entry.frame.len();
            }
        }
        if let Ok(guard) = self.light_cache.read() {
            for entry in guard.values() {
                total += core::mem::size_of::<ChunkPos>()
                    + core::mem::size_of::<CachedChunkLight>()
                    + BTREE_ENTRY_OVERHEAD
                    + ARC_HEADER_BYTES
                    + core::mem::size_of::<ChunkLightData>()
                    + entry.light.resident_memory_bytes();
            }
        }
        for chunk_be in self.block_entities.values() {
            total += core::mem::size_of::<ChunkPos>()
                + core::mem::size_of::<BTreeMap<BlockPos, BlockEntityRecord>>()
                + BTREE_ENTRY_OVERHEAD;
            for record in chunk_be.values() {
                total += core::mem::size_of::<BlockPos>()
                    + core::mem::size_of::<BlockEntityRecord>()
                    + BTREE_ENTRY_OVERHEAD
                    + record.nbt_payload.capacity();
            }
        }
        total
    }

    /// Returns a cached wire payload for `(chunk, self.revision)` if present.
    pub fn cached_wire_payload(&self, chunk: ChunkPos) -> Option<Arc<[u8]>> {
        if !self.contains_chunk(chunk) {
            return None;
        }
        let guard = self.wire_payload_cache.read().ok()?;
        let entry = guard.get(&chunk)?;
        (entry.revision == self.revision).then(|| Arc::clone(&entry.payload))
    }

    /// Stores a wire payload for `(chunk, self.revision)` in the resident cache.
    pub fn cache_wire_payload(&self, chunk: ChunkPos, payload: Arc<[u8]>) {
        if !self.contains_chunk(chunk) {
            return;
        }
        if let Ok(mut guard) = self.wire_payload_cache.write() {
            guard.insert(
                chunk,
                CachedWirePayload {
                    revision: self.revision,
                    context_key: None,
                    payload,
                },
            );
        }
    }

    pub(crate) fn cached_wire_payload_for_context(
        &self,
        chunk: ChunkPos,
        context_key: u128,
    ) -> Option<Arc<[u8]>> {
        if !self.contains_chunk(chunk) {
            return None;
        }
        let guard = self.wire_payload_cache.read().ok()?;
        let entry = guard.get(&chunk)?;
        (entry.revision == self.revision && entry.context_key == Some(context_key))
            .then(|| Arc::clone(&entry.payload))
    }

    pub(crate) fn cache_wire_payload_for_context(
        &self,
        chunk: ChunkPos,
        context_key: u128,
        payload: Arc<[u8]>,
    ) {
        if !self.contains_chunk(chunk) {
            return;
        }
        if let Ok(mut guard) = self.wire_payload_cache.write() {
            guard.insert(
                chunk,
                CachedWirePayload {
                    revision: self.revision,
                    context_key: Some(context_key),
                    payload,
                },
            );
        }
    }

    /// Returns a cached pre-compressed wire frame for `(chunk, self.revision, threshold)`
    /// if present and valid under `limits`.
    pub fn cached_compressed_frame(
        &self,
        chunk: ChunkPos,
        threshold: usize,
        limits: FrameLimits,
    ) -> Option<Arc<[u8]>> {
        self.lookup_compressed_frame(chunk, threshold, None, usize::MAX, limits)
    }

    /// Stores a pre-compressed wire frame for `(chunk, self.revision, threshold)`.
    pub fn cache_compressed_frame(
        &self,
        chunk: ChunkPos,
        threshold: usize,
        limits: FrameLimits,
        frame: Arc<[u8]>,
    ) {
        self.store_compressed_frame(chunk, threshold, None, 0, limits, frame);
    }

    pub(crate) fn cached_compressed_frame_for_context(
        &self,
        chunk: ChunkPos,
        threshold: usize,
        context_key: u128,
        maximum_raw_bytes: usize,
        limits: FrameLimits,
    ) -> Option<Arc<[u8]>> {
        self.lookup_compressed_frame(
            chunk,
            threshold,
            Some(context_key),
            maximum_raw_bytes,
            limits,
        )
    }

    pub(crate) fn cache_compressed_frame_for_context(
        &self,
        chunk: ChunkPos,
        threshold: usize,
        context_key: u128,
        raw_len: usize,
        limits: FrameLimits,
        frame: Arc<[u8]>,
    ) {
        self.store_compressed_frame(chunk, threshold, Some(context_key), raw_len, limits, frame);
    }

    fn lookup_compressed_frame(
        &self,
        chunk: ChunkPos,
        threshold: usize,
        context_key: Option<u128>,
        maximum_raw_bytes: usize,
        limits: FrameLimits,
    ) -> Option<Arc<[u8]>> {
        if !self.contains_chunk(chunk) {
            return None;
        }
        let guard = self.compressed_frame_cache.read().ok()?;
        let entry = guard.get(&(chunk, threshold))?;
        (entry.revision == self.revision
            && entry.context_key == context_key
            && entry.raw_len <= maximum_raw_bytes
            && limits.maximum_body_bytes >= entry.maximum_body_bytes
            && limits.maximum_length_prefix_bytes.min(5)
                >= entry.maximum_length_prefix_bytes.min(5))
        .then(|| Arc::clone(&entry.frame))
    }

    fn store_compressed_frame(
        &self,
        chunk: ChunkPos,
        threshold: usize,
        context_key: Option<u128>,
        raw_len: usize,
        limits: FrameLimits,
        frame: Arc<[u8]>,
    ) {
        if !self.contains_chunk(chunk) {
            return;
        }
        if let Ok(mut guard) = self.compressed_frame_cache.write() {
            guard.insert(
                (chunk, threshold),
                CachedCompressedFrame {
                    revision: self.revision,
                    context_key,
                    raw_len,
                    maximum_body_bytes: limits.maximum_body_bytes,
                    maximum_length_prefix_bytes: limits.maximum_length_prefix_bytes,
                    frame,
                },
            );
        }
    }

    /// Returns a cached `Arc<ChunkLightData>` for `(chunk, self.revision)` if present.
    pub fn cached_chunk_light(&self, chunk: ChunkPos) -> Option<Arc<ChunkLightData>> {
        if !self.contains_chunk(chunk) {
            return None;
        }
        let guard = self.light_cache.read().ok()?;
        let entry = guard.get(&chunk)?;
        (entry.revision == self.revision).then(|| Arc::clone(&entry.light))
    }

    /// Stores an `Arc<ChunkLightData>` for `(chunk, self.revision)` in the resident cache.
    pub fn cache_chunk_light(&self, chunk: ChunkPos, light: Arc<ChunkLightData>) {
        if !self.contains_chunk(chunk) {
            return;
        }
        if let Ok(mut guard) = self.light_cache.write() {
            guard.insert(
                chunk,
                CachedChunkLight {
                    revision: self.revision,
                    light,
                },
            );
        }
    }

    /// Returns cached `(chunk, self.revision)` lighting or computes and caches it via `props_fn`.
    pub fn chunk_light_or_compute(
        &self,
        chunk: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Option<Arc<ChunkLightData>> {
        if let Some(cached) = self.cached_chunk_light(chunk) {
            return Some(cached);
        }
        let computed = Arc::new(ChunkLightData::compute_from_chunk(
            &self.world,
            chunk,
            props_fn,
        )?);
        self.cache_chunk_light(chunk, Arc::clone(&computed));
        Some(computed)
    }

    /// Returns `true` if at least one of the 8 neighbor chunks surrounding `chunk` is resident.
    pub fn has_loaded_neighbors(&self, chunk: ChunkPos) -> bool {
        for dz in -1_i32..=1 {
            for dx in -1_i32..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                if self.contains_chunk(ChunkPos {
                    x: chunk.x + dx,
                    z: chunk.z + dz,
                }) {
                    return true;
                }
            }
        }
        false
    }

    /// Returns cached `(chunk, self.revision)` lighting or computes and caches it
    /// using 3x3 cross-chunk `ChunkLightData::compute_with_neighbors` when neighbor
    /// chunks are resident, falling back to isolated single-chunk light otherwise.
    pub fn chunk_light_with_neighbors(
        &self,
        chunk: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Option<Arc<ChunkLightData>> {
        if let Some(cached) = self.cached_chunk_light(chunk) {
            return Some(cached);
        }
        let computed = if self.has_loaded_neighbors(chunk) {
            ChunkLightData::compute_with_neighbors(&self.world, chunk, props_fn)?
        } else {
            ChunkLightData::compute_from_chunk(&self.world, chunk, props_fn)?
        };
        let arc = Arc::new(computed);
        self.cache_chunk_light(chunk, Arc::clone(&arc));
        Some(arc)
    }

    /// Shape-aware variant of `chunk_light_with_neighbors` using `BlockLightShapeProps`
    /// for directional `VoxelShape` 6-face light occlusion (`D2`).
    pub fn chunk_light_with_neighbors_with_shapes(
        &self,
        chunk: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> Option<Arc<ChunkLightData>> {
        if let Some(cached) = self.cached_chunk_light(chunk) {
            return Some(cached);
        }
        let computed = if self.has_loaded_neighbors(chunk) {
            ChunkLightData::compute_with_neighbors_with_shapes(&self.world, chunk, props_fn)?
        } else {
            ChunkLightData::compute_from_chunk_with_shapes(&self.world, chunk, props_fn)?
        };
        let arc = Arc::new(computed);
        self.cache_chunk_light(chunk, Arc::clone(&arc));
        Some(arc)
    }

    /// Returns resident chunks whose lighting is affected by a block edit at `pos`
    /// (center chunk + adjacent chunks within 15 blocks of `(local_x, local_z)`).
    pub fn affected_resident_light_chunks(&self, pos: BlockPos) -> Vec<ChunkPos> {
        affected_light_chunks_for_edit(pos)
            .into_iter()
            .filter(|&chunk| self.contains_chunk(chunk))
            .collect()
    }

    fn clear_payload_caches(&self) {
        if let Ok(mut guard) = self.wire_payload_cache.write() {
            guard.clear();
        }
        if let Ok(mut guard) = self.compressed_frame_cache.write() {
            guard.clear();
        }
    }

    fn clear_wire_caches(&self) {
        self.clear_payload_caches();
        if let Ok(mut guard) = self.light_cache.write() {
            guard.clear();
        }
    }

    /// Return the exact count of breakable region blocks across all resident chunks
    /// in O(1) using the maintained incremental counter, after validating resident
    /// availability and entry-count caps.
    pub fn count_full_depth_region_breakable_entries(
        &self,
        maximum_entries: usize,
    ) -> Result<u64, SnapshotCaptureError> {
        if maximum_entries > self.entry_ceiling() {
            return Err(SnapshotCaptureError::Capacity);
        }
        for chunk in self.resident_positions() {
            let len = self
                .world
                .entry_count(chunk)
                .ok_or(SnapshotCaptureError::Unavailable)?;
            if len > maximum_entries {
                return Err(SnapshotCaptureError::Capacity);
            }
        }
        Ok(self.region_breakable_count)
    }

    /// Bounded nonallocating count of matching explicit world entries. Implicit
    /// default cells are not counted; callers must not treat this as their volume.
    pub fn count_state_entries(
        &self,
        state: BlockState,
        maximum_entries: usize,
    ) -> Result<usize, SnapshotCaptureError> {
        if maximum_entries > self.entry_ceiling() {
            return Err(SnapshotCaptureError::Capacity);
        }
        self.resident_positions().try_fold(0, |total, chunk| {
            self.world
                .count_state_entries(chunk, state, maximum_entries)
                .map(|count| total + count)
        })
    }

    /// Bounded nonallocating count of breakable region blocks within one resident
    /// chunk of this editor.
    pub fn count_chunk_region_breakable(
        &self,
        chunk: ChunkPos,
        maximum_entries: usize,
    ) -> Result<usize, SnapshotCaptureError> {
        if maximum_entries > self.entry_ceiling() {
            return Err(SnapshotCaptureError::Capacity);
        }
        if !self.contains_chunk(chunk) {
            return Err(SnapshotCaptureError::Unavailable);
        }
        self.world.count_entries_matching(
            chunk,
            maximum_entries,
            crate::normal_region::is_region_breakable,
        )
    }

    /// Bounded nonallocating count of explicit entries matching `state` within
    /// one resident chunk of this editor.
    pub fn count_chunk_state_entries(
        &self,
        chunk: ChunkPos,
        state: BlockState,
        maximum_entries: usize,
    ) -> Result<usize, SnapshotCaptureError> {
        if maximum_entries > self.entry_ceiling() {
            return Err(SnapshotCaptureError::Capacity);
        }
        if !self.contains_chunk(chunk) {
            return Err(SnapshotCaptureError::Unavailable);
        }
        self.world
            .count_state_entries(chunk, state, maximum_entries)
    }

    /// Bounded immutable source capture for projection preflight. This does not
    /// acknowledge a checkpoint or certify a persisted generation as durable.
    pub fn capture_projection_source(
        &self,
        maximum_entries: usize,
    ) -> Result<ChunkSnapshot, SnapshotCaptureError> {
        self.capture_resident_projection_source(self.position, maximum_entries)
    }

    /// Capture one resident for projection under the ordinary per-chunk bound.
    pub fn capture_resident_projection_source(
        &self,
        chunk: ChunkPos,
        maximum_entries: usize,
    ) -> Result<ChunkSnapshot, SnapshotCaptureError> {
        if maximum_entries > self.entry_ceiling() {
            return Err(SnapshotCaptureError::Capacity);
        }
        self.world.try_snapshot_chunk(chunk, maximum_entries)
    }

    /// Complete private staging; all returned errors preserve the original editor.
    pub(crate) fn stage_changed(
        &self,
        command: BlockCommand,
        maximum_staged_entries: usize,
    ) -> Result<StagedEditorEdit, StagedEditError> {
        if maximum_staged_entries > self.entry_ceiling() {
            return Err(StagedEditError::InvalidLimit);
        }
        let target_chunk = chunk_position(command.position);
        if !self.contains_chunk(target_chunk) {
            return Err(StagedEditError::Edit(EditError::WrongChunk));
        }
        let actual = self
            .block(command.position)
            .map_err(StagedEditError::World)?;
        if actual != command.expected {
            return Err(StagedEditError::Conflict {
                expected: command.expected,
                actual,
            });
        }
        if actual == command.replacement {
            return Err(StagedEditError::NoChange);
        }
        self.revision
            .checked_add(1)
            .ok_or(StagedEditError::Edit(EditError::RevisionOverflow))?;
        self.simulation
            .tick()
            .checked_add(1)
            .ok_or(StagedEditError::Edit(EditError::Simulation(
                AdvanceError::TickOverflow,
            )))?;
        let mut previous_entries = 0;
        for chunk in self.resident_positions() {
            let length = self
                .world
                .entry_count(chunk)
                .ok_or(StagedEditError::Snapshot(SnapshotCaptureError::Unavailable))?;
            if length > maximum_staged_entries {
                return Err(StagedEditError::Snapshot(SnapshotCaptureError::Capacity));
            }
            if chunk == target_chunk {
                previous_entries = length;
            }
        }
        let default = self.default_state();
        let entries = if actual == default {
            previous_entries
                .checked_add(1)
                .ok_or(StagedEditError::StageCapacity)?
        } else if command.replacement == default {
            previous_entries
                .checked_sub(1)
                .ok_or(StagedEditError::Invariant)?
        } else {
            previous_entries
        };
        if entries > maximum_staged_entries || entries > self.maximum_entries {
            return Err(StagedEditError::StageCapacity);
        }
        if self.streaming_radius.is_some()
            && !self.has_persisted_delta(command.position)
            && self.persisted_delta_count >= MAX_REGION_DELTAS
        {
            return Err(StagedEditError::Edit(EditError::SnapshotCapture(
                SnapshotCaptureError::Capacity,
            )));
        }
        // The staged write forks only the target chunk's entries. Other
        // residents share immutable storage until a candidate writes to them.
        let mut candidate = Self {
            world: self.world.clone(),
            simulation: Simulation::at_tick(self.simulation.tick(), 1),
            position: self.position,
            revision: self.revision,
            persisted_generation: self.persisted_generation,
            dirty: self.dirty,
            maximum_entries: self.maximum_entries,
            disposable_region: self.disposable_region,
            streaming_radius: self.streaming_radius,
            persisted_deltas: Arc::clone(&self.persisted_deltas),
            persisted_delta_count: self.persisted_delta_count,
            region_breakable_count: self.region_breakable_count,
            vanilla_ids: self.vanilla_ids,
            block_entities: self.block_entities.clone(),
            wire_payload_cache: RwLock::new(BTreeMap::new()),
            compressed_frame_cache: RwLock::new(BTreeMap::new()),
            light_cache: RwLock::new(BTreeMap::new()),
        };
        let event = candidate.apply(command).map_err(StagedEditError::Edit)?;
        if !matches!(event.outcome, BlockOutcome::Applied { previous, current } if previous == actual && current == command.replacement && previous != current)
        {
            return Err(StagedEditError::Invariant);
        }
        Ok(StagedEditorEdit {
            candidate,
            event,
            previous_entries,
            entries,
        })
    }

    /// Conservative revision overflow rejection precedes even a conflict/no-op.
    /// Accepted commands advance the logical tick; only changed successful writes
    /// advance the edit revision and mark dirty. World failures remain events.
    pub fn apply(&mut self, command: BlockCommand) -> Result<BlockEvent, EditError> {
        let target_chunk = chunk_position(command.position);
        if !self.contains_chunk(target_chunk)
            || (self.disposable_region && !self.geometry().contains_y(command.position.y))
        {
            return Err(EditError::WrongChunk);
        }
        let next_revision = self
            .revision
            .checked_add(1)
            .ok_or(EditError::RevisionOverflow)?;
        if self.streaming_radius.is_some()
            && command.expected != command.replacement
            && !self.has_persisted_delta(command.position)
            && self.persisted_delta_count >= MAX_REGION_DELTAS
        {
            return Err(EditError::SnapshotCapture(SnapshotCaptureError::Capacity));
        }
        let events = self
            .simulation
            .advance(&mut self.world, &[command])
            .map_err(EditError::Simulation)?;
        // Simulation returns exactly one event for this single-command batch.
        let event = events[0];
        if let BlockOutcome::Applied { previous, current } = event.outcome
            && previous != current
        {
            self.region_breakable_count =
                adjust_region_breakable_count(self.region_breakable_count, previous, current)?;
            if current == self.default_state()
                && let Some(chunk_be) = self.block_entities.get_mut(&target_chunk)
            {
                chunk_be.remove(&command.position);
                if chunk_be.is_empty() {
                    self.block_entities.remove(&target_chunk);
                }
            }
            if self.streaming_radius.is_some() {
                self.record_persisted_delta(command.position, command.replacement)?;
            }
            self.revision = next_revision;
            self.dirty = true;
            self.clear_wire_caches();
        }
        Ok(event)
    }

    fn has_persisted_delta(&self, position: BlockPos) -> bool {
        self.persisted_deltas
            .get(&chunk_position(position))
            .is_some_and(|chunk_deltas| chunk_deltas.contains_key(&position))
    }

    fn record_persisted_delta(
        &mut self,
        position: BlockPos,
        state: BlockState,
    ) -> Result<(), EditError> {
        if !self.has_persisted_delta(position) && self.persisted_delta_count >= MAX_REGION_DELTAS {
            return Err(EditError::SnapshotCapture(SnapshotCaptureError::Capacity));
        }
        self.insert_checked_delta(position, state);
        Ok(())
    }

    fn insert_checked_delta(&mut self, position: BlockPos, state: BlockState) {
        let chunk = chunk_position(position);
        let chunk_map = Arc::make_mut(
            Arc::make_mut(&mut self.persisted_deltas)
                .entry(chunk)
                .or_default(),
        );
        if chunk_map.insert(position, state).is_none() {
            self.persisted_delta_count += 1;
        }
    }

    /// Captures a sorted owned snapshot. Existing ChunkStore snapshot allocation
    /// uses standard infallible allocation behavior, not recoverable OOM errors.
    pub fn prepare_checkpoint(&self) -> Result<PreparedCheckpoint, EditError> {
        if self.disposable_region {
            return Err(EditError::PersistenceDisabled);
        }
        let snapshot = self
            .world
            .snapshot_chunk(self.position)
            .ok_or(EditError::SnapshotUnavailable)?;
        Ok(PreparedCheckpoint {
            snapshot,
            revision: self.revision,
            expected_generation: self.persisted_generation,
        })
    }

    /// Fallible bounded capture for a combined owner; legacy checkpoint unchanged.
    pub(crate) fn prepare_coherent_checkpoint(&self) -> Result<PreparedCheckpoint, EditError> {
        if self.disposable_region {
            return Err(EditError::PersistenceDisabled);
        }
        let snapshot = self
            .world
            .try_snapshot_chunk(
                self.position,
                self.maximum_entries.min(MAXIMUM_STAGED_WORLD_ENTRIES),
            )
            .map_err(EditError::SnapshotCapture)?;
        Ok(PreparedCheckpoint {
            snapshot,
            revision: self.revision,
            expected_generation: self.persisted_generation,
        })
    }

    /// Pre-I/O check under exclusive combined-owner custody, using bounded capture.
    pub(crate) fn validate_coherent_checkpoint(
        &self,
        checkpoint: &PreparedCheckpoint,
    ) -> Result<(), EditError> {
        if self.disposable_region {
            return Err(EditError::PersistenceDisabled);
        }
        if checkpoint.snapshot.position != self.position
            || checkpoint.revision != self.revision
            || checkpoint.expected_generation != self.persisted_generation
        {
            return Err(EditError::StaleCheckpoint);
        }
        let current = self.prepare_coherent_checkpoint()?;
        if checkpoint.snapshot != current.snapshot {
            return Err(EditError::StaleCheckpoint);
        }
        Ok(())
    }

    /// Infallible post-publication acknowledgement. Caller must prevalidate all
    /// owners and the nonzero shared generation, retaining exclusive custody
    /// through I/O. This does not touch legacy per-record storage or allocate.
    pub(crate) fn acknowledge_coherent_checkpoint(&mut self, generation: u64, durable: bool) {
        if !self.disposable_region {
            self.persisted_generation = Some(generation);
            self.dirty = !durable;
        }
    }

    /// Call before external I/O. Content equality also rejects tokens from an
    /// editor with equal position/revision/generation but different block data.
    pub fn validate_checkpoint(&self, checkpoint: &PreparedCheckpoint) -> Result<(), EditError> {
        if self.disposable_region {
            return Err(EditError::PersistenceDisabled);
        }
        if checkpoint.snapshot.position != self.position
            || checkpoint.revision != self.revision
            || checkpoint.expected_generation != self.persisted_generation
        {
            return Err(EditError::StaleCheckpoint);
        }
        let current = self
            .world
            .snapshot_chunk(self.position)
            .ok_or(EditError::SnapshotUnavailable)?;
        if checkpoint.snapshot != current {
            return Err(EditError::StaleCheckpoint);
        }
        Ok(())
    }

    /// Records caller-reported visibility and durability only after revalidation.
    /// An unconfirmed visible generation advances but leaves the editor dirty.
    pub fn accept_checkpoint(
        &mut self,
        checkpoint: &PreparedCheckpoint,
        new_generation: u64,
        durable: bool,
    ) -> Result<(), EditError> {
        self.validate_checkpoint(checkpoint)?;
        if new_generation == 0 {
            return Err(EditError::InvalidGeneration);
        }
        let expected = checkpoint
            .expected_generation
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(EditError::GenerationOverflow)?;
        if new_generation != expected {
            return Err(EditError::GenerationMismatch {
                expected,
                actual: new_generation,
            });
        }
        self.persisted_generation = Some(new_generation);
        self.dirty = !durable;
        Ok(())
    }

    /// Compute canonical sparse deltas across all 9 chunks against a generated base region.
    pub fn diff_region_from_base(
        &self,
        base: &ChunkEditor,
    ) -> Result<Vec<(BlockPos, BlockState)>, EditError> {
        if !self.disposable_region
            || !base.disposable_region
            || self.position != base.position
            || self.default_state() != base.default_state()
        {
            return Err(EditError::InvalidRegion);
        }
        let default_state = self.default_state();
        let mut deltas = Vec::new();
        let push_delta = |out: &mut Vec<(BlockPos, BlockState)>,
                          chunk: ChunkPos,
                          local: ironleaf_world::LocalBlockPos,
                          state: BlockState|
         -> Result<(), EditError> {
            if out.len() >= MAX_REGION_DELTAS {
                return Err(EditError::SnapshotCapture(SnapshotCaptureError::Capacity));
            }
            out.push((
                BlockPos {
                    x: chunk.x * 16 + i32::from(local.x),
                    y: local.y,
                    z: chunk.z * 16 + i32::from(local.z),
                },
                state,
            ));
            Ok(())
        };
        for chunk in self.resident_positions() {
            let current = self
                .world
                .snapshot_chunk(chunk)
                .ok_or(EditError::SnapshotUnavailable)?;
            let original = base
                .world
                .snapshot_chunk(chunk)
                .ok_or(EditError::SnapshotUnavailable)?;
            let mut i = 0;
            let mut j = 0;
            while i < current.entries.len() && j < original.entries.len() {
                let (cp, cs) = current.entries[i];
                let (bp, bs) = original.entries[j];
                match cp.cmp(&bp) {
                    std::cmp::Ordering::Less => {
                        push_delta(&mut deltas, chunk, cp, cs)?;
                        i += 1;
                    }
                    std::cmp::Ordering::Greater => {
                        push_delta(&mut deltas, chunk, bp, default_state)?;
                        j += 1;
                    }
                    std::cmp::Ordering::Equal => {
                        if cs != bs {
                            push_delta(&mut deltas, chunk, cp, cs)?;
                        }
                        i += 1;
                        j += 1;
                    }
                }
            }
            while i < current.entries.len() {
                let (cp, cs) = current.entries[i];
                push_delta(&mut deltas, chunk, cp, cs)?;
                i += 1;
            }
            while j < original.entries.len() {
                let (bp, _) = original.entries[j];
                push_delta(&mut deltas, chunk, bp, default_state)?;
                j += 1;
            }
        }
        deltas.sort_unstable_by_key(|(pos, _)| (pos.x, pos.y, pos.z));
        Ok(deltas)
    }

    /// Atomically apply canonical saved deltas onto a base region and bind its generation.
    pub fn apply_region_deltas(
        &mut self,
        deltas: &[(BlockPos, BlockState)],
        generation: u64,
    ) -> Result<(), EditError> {
        if !self.disposable_region {
            return Err(EditError::InvalidRegion);
        }
        if generation == 0 {
            return Err(EditError::InvalidGeneration);
        }
        validate_canonical_deltas(deltas, self.default_state())?;
        for &(pos, _) in deltas {
            let chunk = chunk_position(pos);
            if self.position.x.abs_diff(chunk.x) > 1
                || self.position.z.abs_diff(chunk.z) > 1
                || !self.contains_chunk(chunk)
            {
                return Err(EditError::WrongChunk);
            }
        }
        let mut candidate_world = self.world.clone();
        let mut candidate_breakable_count = self.region_breakable_count;
        for &(pos, state) in deltas {
            let previous = candidate_world
                .set_block(pos, state)
                .map_err(|_| EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
            candidate_breakable_count =
                adjust_region_breakable_count(candidate_breakable_count, previous, state)?;
        }
        self.world = candidate_world;
        self.region_breakable_count = candidate_breakable_count;
        self.persisted_generation = Some(generation);
        self.dirty = false;
        self.clear_wire_caches();
        Ok(())
    }

    /// Atomically restore canonical saved deltas across a streaming overworld,
    /// applying resident deltas immediately and retaining out-of-window deltas
    /// for future window shifts.
    pub fn apply_streaming_deltas(
        &mut self,
        deltas: &[(BlockPos, BlockState)],
        generation: u64,
    ) -> Result<(), EditError> {
        if self.streaming_radius.is_none() {
            return Err(EditError::InvalidRegion);
        }
        if generation == 0 {
            return Err(EditError::InvalidGeneration);
        }
        validate_canonical_deltas(deltas, self.default_state())?;
        let mut candidate_world = self.world.clone();
        let mut candidate_breakable_count = self.region_breakable_count;
        let mut candidate_deltas: BTreeMap<ChunkPos, BTreeMap<BlockPos, BlockState>> =
            BTreeMap::new();
        for &(pos, state) in deltas {
            let chunk = chunk_position(pos);
            candidate_deltas
                .entry(chunk)
                .or_default()
                .insert(pos, state);
            if candidate_world.is_loaded(chunk) {
                let previous = candidate_world
                    .set_block(pos, state)
                    .map_err(|_| EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
                candidate_breakable_count =
                    adjust_region_breakable_count(candidate_breakable_count, previous, state)?;
            }
        }
        self.world = candidate_world;
        self.region_breakable_count = candidate_breakable_count;
        self.persisted_deltas = Arc::new(
            candidate_deltas
                .into_iter()
                .map(|(chunk, map)| (chunk, Arc::new(map)))
                .collect(),
        );
        self.persisted_delta_count = deltas.len();
        self.persisted_generation = Some(generation);
        self.dirty = false;
        self.clear_wire_caches();
        Ok(())
    }

    /// Apply a live batch without flattening and replaying the dimension's
    /// entire edit history. The last write at each position wins, including
    /// explicit air. Validate capacity and stage resident edits before
    /// publishing any changes to the copy-on-write checkpoint maps.
    pub(crate) fn merge_vanilla_streaming_deltas(
        &mut self,
        deltas: &[(BlockPos, VanillaBlockState)],
        generation: u64,
    ) -> Result<(), EditError> {
        if self.streaming_radius.is_none() {
            return Err(EditError::InvalidRegion);
        }
        if generation == 0 {
            return Err(EditError::InvalidGeneration);
        }
        let mut updates = BTreeMap::new();
        let mut count = self.persisted_delta_count;
        for &(pos, state) in deltas {
            if updates.insert(pos, state).is_none() && !self.has_persisted_delta(pos) {
                count += 1;
                if count > MAX_REGION_DELTAS {
                    return Err(EditError::SnapshotCapture(SnapshotCaptureError::Capacity));
                }
            }
        }
        let geometry = self.geometry();
        let mut resident = self.world.clone();
        for (&pos, &state) in &updates {
            if !geometry.contains_y(pos.y) || !state.is_valid() {
                return Err(EditError::InvalidRegion);
            }
            if resident.is_loaded(chunk_position(pos)) {
                resident
                    .set_block(pos, state.as_block_state())
                    .map_err(|_| EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
            }
        }
        for (pos, state) in updates {
            self.insert_checked_delta(pos, state.as_block_state());
        }
        self.world = resident;
        self.persisted_generation = Some(generation);
        self.dirty = false;
        self.clear_wire_caches();
        Ok(())
    }

    /// Atomically restore canonical `VanillaBlockState(0..=35722)` deltas across a
    /// dimension-geometry-aware streaming editor.
    pub fn apply_vanilla_streaming_deltas(
        &mut self,
        deltas: &[(BlockPos, VanillaBlockState)],
        generation: u64,
    ) -> Result<(), EditError> {
        if self.streaming_radius.is_none() {
            return Err(EditError::InvalidRegion);
        }
        if generation == 0 {
            return Err(EditError::InvalidGeneration);
        }
        let geometry = self.geometry();
        if deltas.len() > MAX_REGION_DELTAS {
            return Err(EditError::SnapshotCapture(SnapshotCaptureError::Capacity));
        }
        let mut prev_key: Option<(i32, i32, i32)> = None;
        for &(pos, state) in deltas {
            let key = (pos.x, pos.y, pos.z);
            if prev_key.is_some_and(|prev| prev >= key) {
                return Err(EditError::InvalidRegion);
            }
            prev_key = Some(key);
            if !geometry.contains_y(pos.y) || !state.is_valid() {
                return Err(EditError::InvalidRegion);
            }
        }
        let mut candidate_world = self.world.clone();
        let mut candidate_deltas: BTreeMap<ChunkPos, BTreeMap<BlockPos, BlockState>> =
            BTreeMap::new();
        for &(pos, state) in deltas {
            let chunk = chunk_position(pos);
            let bs = state.as_block_state();
            candidate_deltas.entry(chunk).or_default().insert(pos, bs);
            if candidate_world.is_loaded(chunk) {
                candidate_world
                    .set_block(pos, bs)
                    .map_err(|_| EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
            }
        }
        self.world = candidate_world;
        self.persisted_deltas = Arc::new(
            candidate_deltas
                .into_iter()
                .map(|(chunk, map)| (chunk, Arc::new(map)))
                .collect(),
        );
        self.persisted_delta_count = deltas.len();
        self.persisted_generation = Some(generation);
        self.dirty = false;
        self.clear_wire_caches();
        Ok(())
    }

    /// Atomically unload leaving chunks and admit entering chunks (replaying
    /// any stored streaming deltas onto entering chunks). Returns
    /// `(removed_materials, added_materials)` for resource conservation.
    pub fn shift_streaming_window(
        &mut self,
        new_center: ChunkPos,
        leaving: &[ChunkPos],
        entering: Vec<ChunkSnapshot>,
    ) -> Result<(u64, u64), EditError> {
        let Some(radius) = self.streaming_radius else {
            return Err(EditError::InvalidRegion);
        };
        let radius_u32 = valid_window_bounds(new_center, radius)?;
        if new_center == self.position {
            if !leaving.is_empty() || !entering.is_empty() {
                return Err(EditError::InvalidRegion);
            }
            return Ok((0, 0));
        }
        let in_window = |center: ChunkPos, pos: ChunkPos| {
            center.x.abs_diff(pos.x) <= radius_u32 && center.z.abs_diff(pos.z) <= radius_u32
        };
        let expected_leaving_count = self
            .resident_positions()
            .filter(|&chunk| !in_window(new_center, chunk))
            .count();
        if leaving.len() != expected_leaving_count || entering.len() != expected_leaving_count {
            return Err(EditError::InvalidRegion);
        }
        let mut seen_leaving = BTreeSet::new();
        for &chunk in leaving {
            if !self.contains_chunk(chunk)
                || in_window(new_center, chunk)
                || !seen_leaving.insert(chunk)
            {
                return Err(EditError::InvalidRegion);
            }
        }
        validate_snapshots_for_geometry(self.geometry(), &entering)?;
        let mut seen_entering = BTreeSet::new();
        for snapshot in &entering {
            if !in_window(new_center, snapshot.position)
                || in_window(self.position, snapshot.position)
                || self.contains_chunk(snapshot.position)
                || snapshot.default_state != self.default_state()
                || !seen_entering.insert(snapshot.position)
            {
                return Err(EditError::InvalidRegion);
            }
        }
        let ceiling = self.entry_ceiling();
        let mut removed_materials = 0_u64;
        for &chunk in leaving {
            let count = count_chunk_breakable_materials(&self.world, chunk, ceiling)?;
            removed_materials = removed_materials
                .checked_add(count)
                .ok_or(EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
        }
        let mut candidate_world = self.world.clone();
        for &chunk in leaving {
            if !candidate_world.unload_chunk(chunk) {
                return Err(EditError::InvalidRegion);
            }
        }
        for snapshot in &entering {
            candidate_world
                .restore_chunk(snapshot)
                .map_err(EditError::Restore)?;
            if let Some(chunk_deltas) = self.persisted_deltas.get(&snapshot.position) {
                for (&pos, &state) in chunk_deltas.iter() {
                    candidate_world
                        .set_block(pos, state)
                        .map_err(|_| EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
                }
            }
        }
        let mut added_materials = 0_u64;
        for snapshot in &entering {
            let count =
                count_chunk_breakable_materials(&candidate_world, snapshot.position, ceiling)?;
            added_materials = added_materials
                .checked_add(count)
                .ok_or(EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
        }
        let next_breakable_count = self
            .region_breakable_count
            .checked_sub(removed_materials)
            .and_then(|v| v.checked_add(added_materials))
            .ok_or(EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
        self.world = candidate_world;
        self.position = new_center;
        self.region_breakable_count = next_breakable_count;
        if let Ok(mut guard) = self.wire_payload_cache.write() {
            for &chunk in leaving {
                guard.remove(&chunk);
            }
        }
        if let Ok(mut guard) = self.compressed_frame_cache.write() {
            guard.retain(|(chunk, _), _| !seen_leaving.contains(chunk));
        }
        if let Ok(mut guard) = self.light_cache.write() {
            for &chunk in leaving {
                guard.remove(&chunk);
            }
        }
        for &chunk in leaving {
            self.block_entities.remove(&chunk);
        }
        Ok((removed_materials, added_materials))
    }
}

/// Returns the center chunk containing `pos` plus every adjacent chunk within
/// 15 blocks (Manhattan distance) of `(local_x, local_z)` so border block edits
/// trigger `0x31` `LightUpdate` packets for already-sent neighbor chunks.
pub fn affected_light_chunks_for_edit(pos: BlockPos) -> Vec<ChunkPos> {
    let center = chunk_position(pos);
    let local_x = pos.x.rem_euclid(16);
    let local_z = pos.z.rem_euclid(16);
    let mut affected = Vec::with_capacity(9);
    affected.push(center);
    for dz in -1_i32..=1 {
        let dist_z = match dz {
            -1 => local_z + 1,
            0 => 0,
            _ => 16 - local_z,
        };
        for dx in -1_i32..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            let dist_x = match dx {
                -1 => local_x + 1,
                0 => 0,
                _ => 16 - local_x,
            };
            if dist_x + dist_z <= 15 {
                affected.push(ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                });
            }
        }
    }
    affected
}

fn push_nbt_string_bytes(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes[..usize::from(len)]);
}

fn push_nbt_int(out: &mut Vec<u8>, name: &str, value: i32) {
    out.push(3);
    push_nbt_string_bytes(out, name);
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_nbt_byte(out: &mut Vec<u8>, name: &str, value: i8) {
    out.push(1);
    push_nbt_string_bytes(out, name);
    out.push(value as u8);
}

fn push_nbt_str(out: &mut Vec<u8>, name: &str, value: &str) {
    out.push(8);
    push_nbt_string_bytes(out, name);
    push_nbt_string_bytes(out, value);
}

fn stored_container_to_block_entity(
    container: &StoredContainerRecord,
) -> Result<BlockEntityRecord, EditError> {
    let (be_type, type_name) = match container.kind {
        StoredContainerKind::Chest => (BlockEntityTypeId(1), "minecraft:chest"),
        StoredContainerKind::Furnace => (BlockEntityTypeId(0), "minecraft:furnace"),
    };
    let mut nbt = Vec::with_capacity(64 + container.slots.len() * 32);
    nbt.push(0x0a); // UnnamedNetwork TAG_Compound root
    push_nbt_str(&mut nbt, "id", type_name);
    push_nbt_int(&mut nbt, "x", container.position.x);
    push_nbt_int(&mut nbt, "y", container.position.y);
    push_nbt_int(&mut nbt, "z", container.position.z);
    if container.kind == StoredContainerKind::Furnace {
        ironleaf_storage::region_checkpoint::append_furnace_fields(
            &mut nbt,
            container.burn_time,
            container.cook_time,
        );
    }
    push_nbt_int(&mut nbt, "SlotCount", container.slots.len() as i32);

    let non_empty: Vec<(usize, &StoredStack)> = container
        .slots
        .iter()
        .enumerate()
        .filter_map(|(idx, slot)| slot.as_ref().map(|s| (idx, s)))
        .collect();
    nbt.push(9); // TAG_List
    push_nbt_string_bytes(&mut nbt, "Items");
    if non_empty.is_empty() {
        nbt.push(0); // TAG_End element type for empty list
        nbt.extend_from_slice(&0_i32.to_be_bytes());
    } else {
        nbt.push(10); // TAG_Compound elements
        nbt.extend_from_slice(&(non_empty.len() as i32).to_be_bytes());
        for (slot_idx, stack) in non_empty {
            push_nbt_byte(&mut nbt, "Slot", slot_idx as i8);
            push_nbt_int(&mut nbt, "item", stack.item as i32);
            push_nbt_int(&mut nbt, "count", stack.count as i32);
            if let Some(wear) = stack.wear {
                push_nbt_int(&mut nbt, "Damage", wear.damage as i32);
                push_nbt_int(&mut nbt, "MaxDamage", wear.maximum as i32);
            }
            nbt.push(0); // TAG_End for item compound
        }
    }
    nbt.push(0); // TAG_End for root compound
    Ok(BlockEntityRecord {
        pos: container.position,
        be_type,
        nbt_payload: nbt,
    })
}

fn block_entity_to_stored_container(record: &BlockEntityRecord) -> Option<StoredContainerRecord> {
    let kind = match record.be_type.0 {
        0 => StoredContainerKind::Furnace,
        1 => StoredContainerKind::Chest,
        _ => return None,
    };
    let limits = NbtLimits {
        maximum_bytes: 32_768,
        maximum_depth: 8,
        maximum_tags: 2048,
        maximum_collection_length: 256,
        maximum_string_bytes: 256,
    };
    let root = view_exact(&record.nbt_payload, RootMode::UnnamedNetwork, limits).ok()?;
    let ValueView::Compound(compound) = root.value else {
        return None;
    };
    let (burn_time, cook_time) = if kind == StoredContainerKind::Furnace {
        let fields = ironleaf_storage::region_checkpoint::parse_furnace_block_entity_nbt(
            &record.nbt_payload,
        )?;
        (
            u16::try_from(fields.lit_time_remaining).ok()?,
            u16::try_from(fields.cooking_time_spent).ok()?,
        )
    } else {
        (0, 0)
    };
    let mut slot_count = match kind {
        StoredContainerKind::Chest => 27_usize,
        StoredContainerKind::Furnace => 3_usize,
    };
    let mut parsed_items: Vec<(usize, StoredStack)> = Vec::new();
    for entry in compound.entries() {
        let entry = entry.ok()?;
        match entry.name {
            b"SlotCount" => {
                if let ValueView::Int(v) = entry.value
                    && (0..=54).contains(&v)
                {
                    slot_count = v as usize;
                }
            }
            b"Items" => {
                if let ValueView::List(list) = entry.value {
                    for elem in list.iter() {
                        let ValueView::Compound(item_cmp) = elem.ok()? else {
                            continue;
                        };
                        let mut slot_idx: Option<usize> = None;
                        let mut item_id: Option<u32> = None;
                        let mut count: Option<u32> = None;
                        let mut damage: Option<u32> = None;
                        let mut max_damage: Option<u32> = None;
                        for field in item_cmp.entries() {
                            let field = field.ok()?;
                            match field.name {
                                b"Slot" => {
                                    if let ValueView::Byte(b) = field.value
                                        && b >= 0
                                    {
                                        slot_idx = Some(b as usize);
                                    }
                                }
                                b"item" => {
                                    if let ValueView::Int(v) = field.value
                                        && v >= 0
                                    {
                                        item_id = Some(v as u32);
                                    }
                                }
                                b"count" => {
                                    if let ValueView::Int(v) = field.value
                                        && v >= 0
                                    {
                                        count = Some(v as u32);
                                    }
                                }
                                b"Damage" => {
                                    if let ValueView::Int(v) = field.value
                                        && v >= 0
                                    {
                                        damage = Some(v as u32);
                                    }
                                }
                                b"MaxDamage" => {
                                    if let ValueView::Int(v) = field.value
                                        && v >= 0
                                    {
                                        max_damage = Some(v as u32);
                                    }
                                }
                                _ => {}
                            }
                        }
                        if let (Some(idx), Some(item), Some(cnt)) = (slot_idx, item_id, count) {
                            let wear = match (damage, max_damage) {
                                (Some(dmg), Some(max)) => Some(StoredToolWear {
                                    damage: dmg,
                                    maximum: max,
                                }),
                                _ => None,
                            };
                            parsed_items.push((
                                idx,
                                StoredStack {
                                    item,
                                    count: cnt,
                                    wear,
                                },
                            ));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let mut slots = vec![None; slot_count];
    for (idx, stack) in parsed_items {
        if let Some(dst) = slots.get_mut(idx) {
            *dst = Some(stack);
        }
    }
    Some(StoredContainerRecord {
        position: record.pos,
        kind,
        burn_time,
        cook_time,
        slots,
    })
}

pub(crate) fn streaming_window_bounds(
    center: ChunkPos,
    radius: i32,
) -> Result<(u32, usize), EditError> {
    let r = valid_window_bounds(center, radius)?;
    // Block-coordinate validation bounds the side to less than 2^29.
    let side = usize::try_from(2 * r + 1).map_err(|_| EditError::InvalidRegion)?;
    let area = side.checked_mul(side).ok_or(EditError::InvalidRegion)?;
    Ok((r, area))
}

fn valid_window_bounds(center: ChunkPos, radius: i32) -> Result<u32, EditError> {
    let radius_u32 = u32::try_from(radius).map_err(|_| EditError::InvalidRegion)?;
    for axis in [center.x, center.z] {
        if axis
            .checked_sub(radius)
            .and_then(|n| n.checked_mul(16))
            .is_none()
            || axis
                .checked_add(radius)
                .and_then(|n| n.checked_mul(16))
                .and_then(|n| n.checked_add(15))
                .is_none()
        {
            return Err(EditError::InvalidRegion);
        }
    }
    Ok(radius_u32)
}

fn validate_snapshots_for_geometry(
    geometry: DimensionGeometry,
    snapshots: &[ChunkSnapshot],
) -> Result<(), EditError> {
    if snapshots.iter().any(|snapshot| {
        snapshot.entries.len() > FULL_DEPTH_REGION_ENTRIES
            || snapshot
                .entries
                .iter()
                .any(|(pos, _)| !geometry.contains_y(pos.y))
    }) {
        return Err(EditError::InvalidRegion);
    }
    Ok(())
}

fn count_snapshot_region_breakable(snapshot: &ChunkSnapshot) -> Result<u64, EditError> {
    let count = snapshot
        .entries
        .iter()
        .filter(|&&(_, state)| crate::normal_region::is_region_breakable(state))
        .count();
    u64::try_from(count).map_err(|_| EditError::SnapshotCapture(SnapshotCaptureError::Capacity))
}

fn adjust_region_breakable_count(
    mut count: u64,
    previous: BlockState,
    current: BlockState,
) -> Result<u64, EditError> {
    if previous == current {
        return Ok(count);
    }
    if crate::normal_region::is_region_breakable(previous) {
        count = count
            .checked_sub(1)
            .ok_or(EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
    }
    if crate::normal_region::is_region_breakable(current) {
        count = count
            .checked_add(1)
            .ok_or(EditError::SnapshotCapture(SnapshotCaptureError::Capacity))?;
    }
    Ok(count)
}

fn count_chunk_breakable_materials(
    world: &ChunkStore,
    chunk: ChunkPos,
    maximum_entries: usize,
) -> Result<u64, EditError> {
    let count = world
        .count_entries_matching(
            chunk,
            maximum_entries,
            crate::normal_region::is_region_breakable,
        )
        .map_err(EditError::SnapshotCapture)?;
    u64::try_from(count).map_err(|_| EditError::SnapshotCapture(SnapshotCaptureError::Capacity))
}

fn validate_canonical_deltas(
    deltas: &[(BlockPos, BlockState)],
    default_state: BlockState,
) -> Result<(), EditError> {
    if deltas.len() > MAX_REGION_DELTAS {
        return Err(EditError::SnapshotCapture(SnapshotCaptureError::Capacity));
    }
    let mut prev_key: Option<(i32, i32, i32)> = None;
    for &(pos, state) in deltas {
        let key = (pos.x, pos.y, pos.z);
        if prev_key.is_some_and(|prev| prev >= key) {
            return Err(EditError::InvalidRegion);
        }
        prev_key = Some(key);
        if !(-64..320).contains(&pos.y)
            || (state != default_state && !crate::normal_region::is_valid_region_block_state(state))
        {
            return Err(EditError::InvalidRegion);
        }
    }
    Ok(())
}

#[cfg(test)]
mod boundary_source {
    use super::*;

    #[test]
    fn staged_changed_counter_exhaustion_preserves_clean_editor() -> Result<(), EditError> {
        let mut owner = ChunkEditor::from_stored(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![],
            },
            7,
            2,
        )?;
        let command = BlockCommand {
            position: BlockPos { x: 0, y: 0, z: 0 },
            expected: BlockState(0),
            replacement: BlockState(1),
        };
        owner.revision = u64::MAX;
        let before = owner.prepare_checkpoint()?;
        assert!(matches!(
            owner.stage_changed(command, 2),
            Err(StagedEditError::Edit(EditError::RevisionOverflow))
        ));
        assert_eq!(owner.prepare_checkpoint()?, before);
        assert_eq!(owner.simulation.tick(), 0);
        owner.revision = 0;
        owner.simulation = Simulation::at_tick(u64::MAX, 1);
        let before = owner.prepare_checkpoint()?;
        assert!(matches!(
            owner.stage_changed(command, 2),
            Err(StagedEditError::Edit(EditError::Simulation(
                AdvanceError::TickOverflow
            )))
        ));
        assert_eq!(owner.prepare_checkpoint()?, before);
        assert!(!owner.is_dirty());
        assert_eq!(owner.persisted_generation(), Some(7));
        Ok(())
    }

    #[test]
    fn staged_growth_limit_drop_and_private_candidate_preserve_source() -> Result<(), EditError> {
        let owner = ChunkEditor::from_stored(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![],
            },
            3,
            8192,
        )?;
        let command = BlockCommand {
            position: BlockPos { x: 0, y: 0, z: 0 },
            expected: BlockState(0),
            replacement: BlockState(1),
        };
        let before = owner.prepare_checkpoint()?;
        assert!(matches!(
            owner.stage_changed(command, 0),
            Err(StagedEditError::StageCapacity)
        ));
        assert!(matches!(
            owner.stage_changed(command, MAXIMUM_STAGED_WORLD_ENTRIES + 1),
            Err(StagedEditError::InvalidLimit)
        ));
        {
            let staged = owner
                .stage_changed(command, 1)
                .map_err(|_| EditError::SnapshotUnavailable)?;
            let (candidate, event, previous_entries, entries) = staged.into_parts();
            assert_eq!((previous_entries, entries), (0, 1));
            assert_eq!(candidate.maximum_entries, 8192);
            assert_eq!((candidate.revision(), candidate.simulation.tick()), (1, 1));
            assert_eq!(candidate.persisted_generation(), Some(3));
            assert!(candidate.is_dirty());
            assert!(matches!(
                event.outcome,
                BlockOutcome::Applied {
                    previous: BlockState(0),
                    current: BlockState(1)
                }
            ));
        }
        assert_eq!(owner.prepare_checkpoint()?, before);
        assert_eq!((owner.revision(), owner.simulation.tick()), (0, 0));
        assert!(!owner.is_dirty());
        Ok(())
    }

    #[test]
    fn exhausted_revision_and_tick_reject_before_edit_mutation() -> Result<(), EditError> {
        let snapshot = ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries: vec![],
        };
        let mut owner = ChunkEditor::from_stored(snapshot, 1, 1)?;
        let command = BlockCommand {
            position: BlockPos { x: 0, y: 0, z: 0 },
            expected: BlockState(1),
            replacement: BlockState(2),
        };
        // Private test-only setup reaches a boundary unavailable through short
        // public edit sequences. There is no production counter setter.
        owner.revision = u64::MAX;
        let token = owner.prepare_checkpoint()?;
        assert_eq!(owner.apply(command), Err(EditError::RevisionOverflow));
        assert_eq!(owner.simulation.tick(), 0);
        assert_eq!(owner.prepare_checkpoint()?, token);
        assert!(!owner.is_dirty());
        owner.revision = 0;
        owner.simulation = Simulation::at_tick(u64::MAX, 1);
        let token = owner.prepare_checkpoint()?;
        assert_eq!(
            owner.apply(command),
            Err(EditError::Simulation(AdvanceError::TickOverflow))
        );
        assert_eq!(owner.prepare_checkpoint()?, token);
        assert_eq!(owner.revision(), 0);
        assert!(!owner.is_dirty());
        Ok(())
    }
}

#[cfg(test)]
mod disposable_region_tests {
    use super::*;
    use ironleaf_world::LocalBlockPos;

    const CENTER: ChunkPos = ChunkPos { x: -1, z: 0 };
    const AIR: BlockState = BlockState(0);
    const SOLID: BlockState = BlockState(1);

    fn snapshots() -> Vec<ChunkSnapshot> {
        (-2..=0)
            .flat_map(|x| (-1..=1).map(move |z| ChunkPos { x, z }))
            .rev()
            .map(|position| ChunkSnapshot {
                position,
                default_state: AIR,
                entries: vec![(LocalBlockPos { x: 0, y: 60, z: 0 }, SOLID)],
            })
            .collect()
    }

    #[test]
    fn loaded_vanilla_window_preserves_counts_and_isolates_writes() -> Result<(), EditError> {
        let mut original = ChunkEditor::new_vanilla_streaming_with_geometry(
            DimensionGeometry::NETHER,
            CENTER,
            1,
            snapshots(),
        )?;
        let mut shared = ChunkEditor::from_loaded_vanilla_window(&original.world, CENTER, 1)?;
        assert_eq!(
            shared.region_breakable_count,
            original.region_breakable_count
        );
        for chunk in snapshots() {
            assert_eq!(shared.world.snapshot_chunk(chunk.position), Some(chunk));
        }
        let here = BlockPos {
            x: -16,
            y: 60,
            z: 0,
        };
        let next = BlockPos { x: 0, ..here };
        assert!(shared.world.set_block(here, AIR).is_ok());
        assert_eq!(original.world.block(here), Ok(SOLID));
        assert!(original.world.set_block(next, AIR).is_ok());
        assert_eq!(shared.world.block(next), Ok(SOLID));
        assert!(ChunkEditor::from_loaded_vanilla_window(&original.world, CENTER, 2).is_err());
        assert!(ChunkEditor::from_loaded_vanilla_window(&original.world, CENTER, -1).is_err());
        let outside = BlockPos { y: 256, ..here };
        assert!(original.world.set_block(outside, SOLID).is_ok());
        assert!(ChunkEditor::from_loaded_vanilla_window(&original.world, CENTER, 1).is_err());
        Ok(())
    }

    #[test]
    fn live_delta_merge_is_atomic_and_shares_untouched_chunks() -> Result<(), EditError> {
        let mut editor = ChunkEditor::new_vanilla_streaming_with_geometry(
            DimensionGeometry::NETHER,
            CENTER,
            1,
            snapshots(),
        )?;
        let here = BlockPos {
            x: -16,
            y: 60,
            z: 0,
        };
        let far = BlockPos { x: 513, ..here };
        let solid = VanillaBlockState(1);
        let air = VanillaBlockState::AIR;
        editor.apply_vanilla_streaming_deltas(&[(here, solid), (far, solid)], 1)?;
        let saved = Arc::clone(&editor.persisted_deltas);
        editor.merge_vanilla_streaming_deltas(&[(here, solid), (here, air)], 2)?;
        let remote = chunk_position(far);
        let untouched = &editor.persisted_deltas[&remote];
        assert!(Arc::ptr_eq(&saved[&remote], untouched));
        assert_eq!(saved[&CENTER][&here], SOLID);
        assert_eq!(editor.persisted_delta_count, 2);
        assert_eq!(editor.world.block(here), Ok(AIR));
        let invalid = BlockPos { y: 256, ..far };
        assert_eq!(
            editor.merge_vanilla_streaming_deltas(&[(here, solid), (invalid, air)], 3),
            Err(EditError::InvalidRegion)
        );
        assert_eq!(editor.world.block(here), Ok(AIR));
        assert_eq!(editor.streaming_deltas(), vec![(here, AIR), (far, SOLID)]);
        assert_eq!(editor.persisted_generation(), Some(2));
        Ok(())
    }

    #[test]
    fn regional_edits_stage_neighbors_and_share_revision_and_tick() -> Result<(), String> {
        let show = |error: EditError| format!("{error:?}");
        let east = ChunkPos { x: 0, z: 0 };
        let outside = ChunkPos { x: 1, z: 0 };
        let mut region =
            ChunkEditor::new_disposable_region(CENTER, snapshots(), 2).map_err(show)?;
        assert!(region.is_disposable_region());
        assert!(region.contains_chunk(east));
        assert!(!region.contains_chunk(outside));
        assert_eq!(
            region.capture_resident_projection_source(outside, 2),
            Err(SnapshotCaptureError::Unavailable)
        );
        assert_eq!(region.count_state_entries(SOLID, 1), Ok(9));
        assert_eq!(
            region.count_state_entries(SOLID, 0),
            Err(SnapshotCaptureError::Capacity)
        );
        let center_before = region.capture_projection_source(2);
        let command = BlockCommand {
            position: BlockPos { x: 0, y: 61, z: 0 },
            expected: AIR,
            replacement: SOLID,
        };
        assert!(matches!(
            region.stage_changed(command, 1),
            Err(StagedEditError::StageCapacity)
        ));
        let (candidate, _, previous_entries, entries) = region
            .stage_changed(command, 2)
            .map_err(|error| format!("{error:?}"))?
            .into_parts();
        assert_eq!((previous_entries, entries), (1, 2));
        assert_eq!(region.block(command.position), Ok(AIR));
        assert_eq!(region.revision(), 0);
        assert_eq!(region.simulation.tick(), 0);
        assert_eq!(candidate.capture_projection_source(2), center_before);
        assert_eq!(candidate.block(command.position), Ok(SOLID));
        assert_eq!(candidate.count_state_entries(SOLID, 2), Ok(10));
        assert_eq!(
            candidate.count_state_entries(SOLID, 1),
            Err(SnapshotCaptureError::Capacity)
        );
        assert_eq!(candidate.world.loaded_chunks(), DISPOSABLE_REGION_CHUNKS);
        assert_eq!(candidate.revision(), 1);
        assert_eq!(candidate.simulation.tick(), 1);

        region = candidate;
        let west = BlockPos {
            x: -32,
            y: 60,
            z: -16,
        };
        region
            .apply(BlockCommand {
                position: west,
                expected: SOLID,
                replacement: AIR,
            })
            .map_err(show)?;
        assert_eq!(region.block(west), Ok(AIR));
        assert_eq!(region.block(command.position), Ok(SOLID));
        assert_eq!(region.count_state_entries(SOLID, 2), Ok(9));
        assert_eq!(region.revision(), 2);
        assert_eq!(region.simulation.tick(), 2);
        assert_eq!(
            region.apply(BlockCommand {
                position: BlockPos { x: 16, ..west },
                expected: AIR,
                replacement: SOLID
            }),
            Err(EditError::WrongChunk)
        );
        assert_eq!(region.revision(), 2);
        assert_eq!(region.simulation.tick(), 2);
        Ok(())
    }

    #[test]
    fn region_requires_exact_residents_caps_and_common_default() {
        let mut missing = snapshots();
        missing.pop();
        let mut duplicate = snapshots();
        duplicate[1].position = duplicate[0].position;
        let mut outside = snapshots();
        outside[0].position.x += 2;
        for invalid in [missing, duplicate, outside] {
            assert!(matches!(
                ChunkEditor::new_disposable_region(CENTER, invalid, 1),
                Err(EditError::InvalidRegion)
            ));
        }
        assert!(matches!(
            ChunkEditor::new_disposable_region(
                CENTER,
                snapshots(),
                MAXIMUM_STAGED_WORLD_ENTRIES + 1
            ),
            Err(EditError::InvalidRegion)
        ));
        assert!(matches!(
            ChunkEditor::new_disposable_region(CENTER, snapshots(), 0),
            Err(EditError::Restore(SnapshotError::World(
                WorldError::Capacity
            )))
        ));
        let mut mismatched = snapshots();
        mismatched[5].default_state = BlockState(3);
        assert!(matches!(
            ChunkEditor::new_disposable_region(CENTER, mismatched, 1),
            Err(EditError::Restore(
                SnapshotError::DefaultStateMismatch { .. }
            ))
        ));
    }

    #[test]
    fn region_refuses_persistence_even_with_matching_center_snapshot() -> Result<(), EditError> {
        let snapshots = snapshots();
        let index = snapshots
            .iter()
            .position(|snapshot| snapshot.position == CENTER)
            .ok_or(EditError::InvalidRegion)?;
        let legacy = ChunkEditor::new(snapshots[index].clone(), 1)?;
        let token = legacy.prepare_checkpoint()?;
        let mut region = ChunkEditor::new_disposable_region(CENTER, snapshots, 1)?;
        assert_eq!(
            region.capture_projection_source(1).as_ref(),
            Ok(token.snapshot())
        );
        assert_eq!(
            region.prepare_checkpoint(),
            Err(EditError::PersistenceDisabled)
        );
        assert_eq!(
            region.prepare_coherent_checkpoint(),
            Err(EditError::PersistenceDisabled)
        );
        assert_eq!(
            region.validate_coherent_checkpoint(&token),
            Err(EditError::PersistenceDisabled)
        );
        assert_eq!(
            region.accept_checkpoint(&token, 1, true),
            Err(EditError::PersistenceDisabled)
        );
        region.acknowledge_coherent_checkpoint(1, true);
        assert!(region.is_dirty());
        assert_eq!(region.persisted_generation(), None);
        Ok(())
    }

    #[test]
    fn incremental_breakable_count_matches_brute_force_across_all_paths() -> Result<(), EditError> {
        use crate::normal_region::{
            AIR, BEDROCK, CRAFTING_TABLE, DIRT, FULL_DEPTH_BREAKABLE_STATES, GRASS, OAK_LEAVES,
            OAK_LOG, OAK_PLANKS, SHORT_GRASS, STONE, SURFACE,
        };
        use ironleaf_world::LocalBlockPos;

        let brute_force = |editor: &ChunkEditor| -> Result<u64, SnapshotCaptureError> {
            let mut total = 0_u64;
            for state in FULL_DEPTH_BREAKABLE_STATES {
                total +=
                    u64::try_from(editor.count_state_entries(state, FULL_DEPTH_REGION_ENTRIES)?)
                        .map_err(|_| SnapshotCaptureError::Capacity)?;
            }
            Ok(total)
        };
        let make_chunk = |position: ChunkPos| ChunkSnapshot {
            position,
            default_state: AIR,
            entries: vec![
                (LocalBlockPos { x: 0, y: 0, z: 0 }, BEDROCK),
                (LocalBlockPos { x: 0, y: 1, z: 0 }, STONE),
                (LocalBlockPos { x: 1, y: 1, z: 0 }, GRASS),
                (LocalBlockPos { x: 2, y: 1, z: 0 }, DIRT),
                (LocalBlockPos { x: 3, y: 1, z: 0 }, OAK_LOG),
                (LocalBlockPos { x: 4, y: 1, z: 0 }, OAK_LEAVES),
                (LocalBlockPos { x: 5, y: 1, z: 0 }, SHORT_GRASS),
                (LocalBlockPos { x: 6, y: 1, z: 0 }, SURFACE),
            ],
        };

        let origin = ChunkPos { x: 0, z: 0 };
        // 1. Single-chunk + 3x3 full-depth + apply + apply_region_deltas.
        let single = ChunkEditor::new(make_chunk(origin), FULL_DEPTH_REGION_ENTRIES)?;
        assert_eq!(single.region_breakable_count, 7);

        let region_snaps: Vec<_> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dz| make_chunk(ChunkPos { x: dx, z: dz })))
            .collect();
        let mut region = ChunkEditor::new_full_depth_region(origin, region_snaps)?;
        assert_eq!(
            region
                .count_full_depth_region_breakable_entries(FULL_DEPTH_REGION_ENTRIES)
                .map_err(EditError::SnapshotCapture)?,
            brute_force(&region).map_err(EditError::SnapshotCapture)?
        );
        region.apply(BlockCommand {
            position: BlockPos { x: 8, y: 5, z: 8 },
            expected: AIR,
            replacement: OAK_PLANKS,
        })?;
        assert_eq!(
            region
                .count_full_depth_region_breakable_entries(FULL_DEPTH_REGION_ENTRIES)
                .map_err(EditError::SnapshotCapture)?,
            brute_force(&region).map_err(EditError::SnapshotCapture)?
        );
        let mut region_deltas = vec![
            (BlockPos { x: 0, y: 1, z: 0 }, AIR),
            (BlockPos { x: 7, y: 1, z: 0 }, CRAFTING_TABLE),
            (BlockPos { x: 0, y: 0, z: 0 }, DIRT),
        ];
        region_deltas.sort_unstable_by_key(|(pos, _)| (pos.x, pos.y, pos.z));
        region.apply_region_deltas(&region_deltas, 1)?;
        assert_eq!(
            region
                .count_full_depth_region_breakable_entries(FULL_DEPTH_REGION_ENTRIES)
                .map_err(EditError::SnapshotCapture)?,
            brute_force(&region).map_err(EditError::SnapshotCapture)?
        );

        // 2. Streaming overworld + apply + apply_streaming_deltas (resident + off-window) + shift.
        let stream_snaps: Vec<_> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dz| make_chunk(ChunkPos { x: dx, z: dz })))
            .collect();
        let mut stream = ChunkEditor::new_streaming_overworld(origin, 1, stream_snaps)?;
        assert_eq!(
            stream
                .count_full_depth_region_breakable_entries(FULL_DEPTH_REGION_ENTRIES)
                .map_err(EditError::SnapshotCapture)?,
            brute_force(&stream).map_err(EditError::SnapshotCapture)?
        );
        stream.apply(BlockCommand {
            position: BlockPos { x: 0, y: 1, z: 0 },
            expected: STONE,
            replacement: AIR,
        })?;
        assert_eq!(
            stream
                .count_full_depth_region_breakable_entries(FULL_DEPTH_REGION_ENTRIES)
                .map_err(EditError::SnapshotCapture)?,
            brute_force(&stream).map_err(EditError::SnapshotCapture)?
        );

        let mut stream_deltas = vec![
            (BlockPos { x: 1, y: 1, z: 0 }, AIR),
            (BlockPos { x: 35, y: 5, z: 0 }, OAK_PLANKS),
        ];
        stream_deltas.sort_unstable_by_key(|(pos, _)| (pos.x, pos.y, pos.z));
        stream.apply_streaming_deltas(&stream_deltas, 1)?;
        assert_eq!(
            stream
                .count_full_depth_region_breakable_entries(FULL_DEPTH_REGION_ENTRIES)
                .map_err(EditError::SnapshotCapture)?,
            brute_force(&stream).map_err(EditError::SnapshotCapture)?
        );

        let leaving = vec![
            ChunkPos { x: -1, z: -1 },
            ChunkPos { x: -1, z: 0 },
            ChunkPos { x: -1, z: 1 },
        ];
        let entering = vec![
            make_chunk(ChunkPos { x: 2, z: -1 }),
            make_chunk(ChunkPos { x: 2, z: 0 }),
            make_chunk(ChunkPos { x: 2, z: 1 }),
        ];
        stream.shift_streaming_window(ChunkPos { x: 1, z: 0 }, &leaving, entering)?;
        assert_eq!(
            stream
                .count_full_depth_region_breakable_entries(FULL_DEPTH_REGION_ENTRIES)
                .map_err(EditError::SnapshotCapture)?,
            brute_force(&stream).map_err(EditError::SnapshotCapture)?
        );
        Ok(())
    }

    #[test]
    fn compressed_frame_cache_tracks_revision_threshold_limits_deltas_and_unload()
    -> Result<(), EditError> {
        use crate::normal_region::{AIR, BEDROCK, STONE};
        use ironleaf_world::LocalBlockPos;

        let make_chunk = |position: ChunkPos| ChunkSnapshot {
            position,
            default_state: AIR,
            entries: vec![(LocalBlockPos { x: 0, y: 0, z: 0 }, BEDROCK)],
        };
        let origin = ChunkPos { x: 0, z: 0 };
        let stream_snaps: Vec<_> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dz| make_chunk(ChunkPos { x: dx, z: dz })))
            .collect();
        let mut stream = ChunkEditor::new_streaming_overworld(origin, 1, stream_snaps)?;
        let baseline_mem = stream.resident_memory_bytes();

        let limits = FrameLimits {
            maximum_body_bytes: 262_144,
            maximum_length_prefix_bytes: 5,
        };
        let looser_limits = FrameLimits {
            maximum_body_bytes: 524_288,
            maximum_length_prefix_bytes: 5,
        };
        let tighter_limits = FrameLimits {
            maximum_body_bytes: 1024,
            maximum_length_prefix_bytes: 5,
        };
        let pos_leave = ChunkPos { x: -1, z: 0 };
        let pos_keep = ChunkPos { x: 1, z: 0 };

        let frame_256: Arc<[u8]> = Arc::from(vec![1_u8; 64]);
        let frame_512: Arc<[u8]> = Arc::from(vec![2_u8; 96]);
        let frame_keep: Arc<[u8]> = Arc::from(vec![3_u8; 80]);

        stream.cache_compressed_frame(pos_leave, 256, limits, Arc::clone(&frame_256));
        stream.cache_compressed_frame(pos_leave, 512, limits, Arc::clone(&frame_512));
        stream.cache_compressed_frame(pos_keep, 256, limits, Arc::clone(&frame_keep));

        let hit_256 = stream
            .cached_compressed_frame(pos_leave, 256, limits)
            .ok_or(EditError::InvalidRegion)?;
        assert!(Arc::ptr_eq(&frame_256, &hit_256));
        assert!(Arc::ptr_eq(
            &frame_256,
            &stream
                .cached_compressed_frame(pos_leave, 256, looser_limits)
                .ok_or(EditError::InvalidRegion)?
        ));
        assert!(
            stream
                .cached_compressed_frame(pos_leave, 256, tighter_limits)
                .is_none()
        );
        assert!(Arc::ptr_eq(
            &frame_512,
            &stream
                .cached_compressed_frame(pos_leave, 512, limits)
                .ok_or(EditError::InvalidRegion)?
        ));
        assert!(stream.resident_memory_bytes() > baseline_mem + 64 + 96 + 80);

        // No-op apply must preserve cached compressed frames.
        stream.apply(BlockCommand {
            position: BlockPos { x: 16, y: 0, z: 0 },
            expected: BEDROCK,
            replacement: BEDROCK,
        })?;
        assert!(
            stream
                .cached_compressed_frame(pos_keep, 256, limits)
                .is_some()
        );

        // Real edit bumps revision and clears all thresholds.
        stream.apply(BlockCommand {
            position: BlockPos { x: 16, y: 1, z: 0 },
            expected: AIR,
            replacement: STONE,
        })?;
        assert!(
            stream
                .cached_compressed_frame(pos_leave, 256, limits)
                .is_none()
        );
        assert!(
            stream
                .cached_compressed_frame(pos_leave, 512, limits)
                .is_none()
        );
        assert!(
            stream
                .cached_compressed_frame(pos_keep, 256, limits)
                .is_none()
        );

        // Re-populate, then verify apply_streaming_deltas (which does not bump revision) clears cache.
        stream.cache_compressed_frame(pos_keep, 256, limits, Arc::clone(&frame_keep));
        stream.apply_streaming_deltas(&[(BlockPos { x: 16, y: 2, z: 0 }, STONE)], 1)?;
        assert!(
            stream
                .cached_compressed_frame(pos_keep, 256, limits)
                .is_none()
        );

        // Re-populate both leaving & kept chunks, then verify shift_streaming_window evicts only leaving.
        stream.cache_compressed_frame(pos_leave, 256, limits, Arc::clone(&frame_256));
        stream.cache_compressed_frame(pos_keep, 256, limits, Arc::clone(&frame_keep));
        let leaving = vec![
            ChunkPos { x: -1, z: -1 },
            ChunkPos { x: -1, z: 0 },
            ChunkPos { x: -1, z: 1 },
        ];
        let entering = vec![
            make_chunk(ChunkPos { x: 2, z: -1 }),
            make_chunk(ChunkPos { x: 2, z: 0 }),
            make_chunk(ChunkPos { x: 2, z: 1 }),
        ];
        stream.shift_streaming_window(ChunkPos { x: 1, z: 0 }, &leaving, entering)?;
        assert!(
            stream
                .cached_compressed_frame(pos_leave, 256, limits)
                .is_none()
        );
        let mem_with_keep = stream.resident_memory_bytes();
        let kept = stream
            .cached_compressed_frame(pos_keep, 256, limits)
            .ok_or(EditError::InvalidRegion)?;
        assert!(Arc::ptr_eq(&frame_keep, &kept));

        // Unloading x=0/1 leaves pos_keep evicted cleanly too.
        let leaving_2 = vec![
            ChunkPos { x: 0, z: -1 },
            ChunkPos { x: 0, z: 0 },
            ChunkPos { x: 0, z: 1 },
            ChunkPos { x: 1, z: -1 },
            ChunkPos { x: 1, z: 0 },
            ChunkPos { x: 1, z: 1 },
        ];
        let entering_2 = vec![
            make_chunk(ChunkPos { x: 3, z: -1 }),
            make_chunk(ChunkPos { x: 3, z: 0 }),
            make_chunk(ChunkPos { x: 3, z: 1 }),
            make_chunk(ChunkPos { x: 4, z: -1 }),
            make_chunk(ChunkPos { x: 4, z: 0 }),
            make_chunk(ChunkPos { x: 4, z: 1 }),
        ];
        stream.shift_streaming_window(ChunkPos { x: 3, z: 0 }, &leaving_2, entering_2)?;
        assert!(
            stream
                .cached_compressed_frame(pos_keep, 256, limits)
                .is_none()
        );
        let after_mem = stream.resident_memory_bytes();
        assert!(after_mem < mem_with_keep);
        Ok(())
    }

    #[test]
    fn dimension_geometry_block_entities_and_border_light_invalidation() -> Result<(), String> {
        use ironleaf_world::LocalBlockPos;
        let show = |e: EditError| format!("{e:?}");

        // 16-section Nether streaming editor (`0..256`).
        let center = ChunkPos { x: 0, z: 0 };
        let snaps: Vec<ChunkSnapshot> = (-1..=1)
            .flat_map(|dx| {
                (-1..=1).map(move |dz| ChunkSnapshot {
                    position: ChunkPos { x: dx, z: dz },
                    default_state: BlockState(0),
                    entries: vec![(LocalBlockPos { x: 0, y: 10, z: 0 }, BlockState(8667))],
                })
            })
            .collect();
        let mut nether = ChunkEditor::new_vanilla_streaming_with_geometry(
            DimensionGeometry::NETHER,
            center,
            1,
            snaps,
        )
        .map_err(show)?;
        assert_eq!(nether.geometry(), DimensionGeometry::NETHER);
        assert_eq!(
            nether.chunk_section_views(center).map(|views| views.len()),
            Some(16)
        );
        assert!(nether.chunk_sections(center).is_none());

        // Reject out-of-geometry Y edits in Nether (`y = -1` or `y = 256`).
        assert_eq!(
            nether.apply(BlockCommand {
                position: BlockPos { x: 0, y: -1, z: 0 },
                expected: BlockState(0),
                replacement: BlockState(1),
            }),
            Err(EditError::WrongChunk)
        );
        assert_eq!(
            nether.apply(BlockCommand {
                position: BlockPos { x: 0, y: 256, z: 0 },
                expected: BlockState(0),
                replacement: BlockState(1),
            }),
            Err(EditError::WrongChunk)
        );

        // Generic BlockEntityRecord + legacy StoredContainerRecord round-trip.
        let chest_pos = BlockPos { x: 4, y: 64, z: 7 };
        let mut slots = vec![None; 27];
        slots[0] = Some(StoredStack {
            item: 62,
            count: 16,
            wear: None,
        });
        slots[2] = Some(StoredStack {
            item: 1047,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 12,
                maximum: 250,
            }),
        });
        let container = StoredContainerRecord {
            position: chest_pos,
            kind: StoredContainerKind::Chest,
            burn_time: 0,
            cook_time: 0,
            slots,
        };
        nether.set_stored_container(&container).map_err(show)?;
        assert_eq!(nether.stored_container(chest_pos), Some(container));
        assert_eq!(nether.chunk_block_entities(center).len(), 1);
        let be = nether
            .block_entity(chest_pos)
            .ok_or_else(|| "missing block entity".to_owned())?;
        assert_eq!(be.be_type, BlockEntityTypeId(1));
        assert_eq!(be.nbt_payload[0], 0x0a);

        // Border-aware affected_light_chunks_for_edit.
        let corner = affected_light_chunks_for_edit(BlockPos { x: 0, y: 64, z: 0 });
        assert!(corner.contains(&ChunkPos { x: 0, z: 0 }));
        assert!(corner.contains(&ChunkPos { x: -1, z: 0 }));
        assert!(corner.contains(&ChunkPos { x: 0, z: -1 }));
        assert!(corner.contains(&ChunkPos { x: -1, z: -1 }));
        assert!(!corner.contains(&ChunkPos { x: 1, z: 0 }));
        assert!(!corner.contains(&ChunkPos { x: 0, z: 1 }));

        let east_edge = affected_light_chunks_for_edit(BlockPos { x: 15, y: 64, z: 8 });
        assert!(east_edge.contains(&ChunkPos { x: 0, z: 0 }));
        assert!(east_edge.contains(&ChunkPos { x: 1, z: 0 }));
        assert!(!east_edge.contains(&ChunkPos { x: -1, z: 0 }));

        // Cross-chunk light propagation across x=15 -> x=16 border.
        let torch_pos = BlockPos { x: 15, y: 30, z: 8 };
        nether
            .apply(BlockCommand {
                position: torch_pos,
                expected: BlockState(0),
                replacement: BlockState(4926), // torch
            })
            .map_err(show)?;
        let east_chunk = ChunkPos { x: 1, z: 0 };
        let east_light = nether
            .chunk_light_with_neighbors(east_chunk, |state| {
                if state.0 == 4926 {
                    BlockLightProps {
                        opacity: 0,
                        emission: 14,
                    }
                } else {
                    BlockLightProps::TRANSPARENT
                }
            })
            .ok_or_else(|| "expected east light".to_owned())?;
        assert_eq!(east_light.block_light(0, 30, 8), 13);
        Ok(())
    }
}
