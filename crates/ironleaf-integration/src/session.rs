//! Bounded resident world ownership and sequential edit routing.

use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{BlockCommand, BlockEvent, BlockOutcome};
use ironleaf_storage::host::{CommitReport, HostError, HostStore};
use ironleaf_world::{ChunkSnapshot, chunk_position};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_SESSION_OWNER: AtomicU64 = AtomicU64::new(1);

use crate::{
    checkpoint::{self, CheckpointError},
    edit_owner::{
        ChunkEditor, EditError, MAXIMUM_STAGED_WORLD_ENTRIES, PreparedCheckpoint, StagedEditError,
    },
    lifecycle::{UnloadPolicy, UnloadReport},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionLimits {
    pub maximum_resident_chunks: usize,
    pub maximum_entries_per_chunk: usize,
    pub maximum_total_entries: usize,
    pub maximum_commands_per_step: usize,
}

#[derive(Debug)]
pub enum SessionError {
    OwnerExhausted,
    InvalidLimits,
    AllocationCapacity,
    ResidentCapacity,
    AlreadyResident,
    NotLoaded,
    MissingChunk,
    ExistingChunk,
    AggregateCapacity,
    TooManyCommands,
    StepOverflow,
    OutcomeCapacity,
    DirtyResident,
    PersistenceDisabled,
    Invariant,
    Edit(EditError),
    Host(HostError),
    Checkpoint(CheckpointError),
    Staging(StagedEditError),
}

#[derive(Debug)]
pub struct SessionCommandResult {
    pub step: u64,
    pub command_index: usize,
    pub result: Result<BlockEvent, SessionError>,
}

#[derive(Debug)]
pub struct ChunkCheckpointResult {
    pub position: ChunkPos,
    pub result: Result<CommitReport, SessionError>,
}

#[derive(Debug)]
struct Resident {
    editor: ChunkEditor,
    entries: usize,
}

/// Private lifetime custody prevents resident/step/accounting substitution.
#[must_use = "commit this staged change or drop it without changing the live session"]
#[derive(Debug)]
pub(crate) struct PreparedSessionEdit<'a> {
    resident: &'a mut Resident,
    neighbors_before: &'a [Resident],
    neighbors_after: &'a [Resident],
    total: &'a mut usize,
    step: &'a mut u64,
    candidate: ChunkEditor,
    event: BlockEvent,
    entries: usize,
    new_total: usize,
    new_step: u64,
}
impl PreparedSessionEdit<'_> {
    pub(crate) fn event(&self) -> BlockEvent {
        self.event
    }
    pub(crate) fn step(&self) -> u64 {
        self.new_step
    }
    /// Borrow the unchanged residents and overlay only the prepared edit.
    pub(crate) fn block_after(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        let chunk = chunk_position(position);
        match chunk.cmp(&self.candidate.position()) {
            std::cmp::Ordering::Equal => self.candidate.block(position),
            order => {
                let neighbors = if order.is_lt() {
                    self.neighbors_before
                } else {
                    self.neighbors_after
                };
                let index = neighbors
                    .binary_search_by_key(&chunk, |entry| entry.editor.position())
                    .map_err(|_| WorldError::Unavailable)?;
                neighbors[index].editor.block(position)
            }
        }
    }
    /// Direct refs, no indexes/queries/allocation/assertions after installation.
    pub(crate) fn commit(self) -> SessionCommandResult {
        self.resident.editor = self.candidate;
        self.resident.entries = self.entries;
        *self.total = self.new_total;
        *self.step = self.new_step;
        SessionCommandResult {
            step: self.new_step,
            command_index: 0,
            result: Ok(self.event),
        }
    }
}

#[must_use = "finish the session or explicitly discard dirty residents before dropping it"]
#[derive(Debug)]
pub struct WorldSession {
    checkpoint_owner: u64,
    store: Option<HostStore>,
    residents: Vec<Resident>,
    limits: SessionLimits,
    total_entries: usize,
    step: u64,
}

#[must_use = "recover the session from this blocked result; dropping loses dirty state"]
#[derive(Debug)]
pub struct SessionFinishBlocked {
    pub session: WorldSession,
}

impl WorldSession {
    pub fn new(store: HostStore, limits: SessionLimits) -> Result<Self, SessionError> {
        if limits.maximum_resident_chunks > 2 {
            return Err(SessionError::InvalidLimits);
        }
        Self::with_store(Some(store), limits)
    }

    /// Bounded RAM-only world for a disposable preview. Storage
    /// operations have no backing store to open or update.
    pub fn new_disposable(limits: SessionLimits) -> Result<Self, SessionError> {
        if limits.maximum_resident_chunks > 9
            || limits.maximum_entries_per_chunk > MAXIMUM_STAGED_WORLD_ENTRIES
            || limits.maximum_total_entries > 9 * MAXIMUM_STAGED_WORLD_ENTRIES
        {
            return Err(SessionError::InvalidLimits);
        }
        Self::with_store(None, limits)
    }

    fn with_store(store: Option<HostStore>, limits: SessionLimits) -> Result<Self, SessionError> {
        let mut residents = Vec::new();
        residents
            .try_reserve_exact(limits.maximum_resident_chunks)
            .map_err(|_| SessionError::AllocationCapacity)?;
        #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
        let checkpoint_owner = NEXT_SESSION_OWNER
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| SessionError::OwnerExhausted)?;
        Ok(Self {
            checkpoint_owner,
            store,
            residents,
            limits,
            total_entries: 0,
            step: 0,
        })
    }

    fn index(&self, position: ChunkPos) -> Result<usize, usize> {
        self.residents
            .binary_search_by_key(&position, |resident| resident.editor.position())
    }

    pub fn resident(&self, position: ChunkPos) -> Option<&ChunkEditor> {
        self.index(position)
            .ok()
            .map(|index| &self.residents[index].editor)
    }
    pub fn resident_count(&self) -> usize {
        self.residents.len()
    }
    pub fn total_entries(&self) -> usize {
        self.total_entries
    }
    pub fn step(&self) -> u64 {
        self.step
    }

    pub(crate) fn checkpoint_owner(&self) -> u64 {
        self.checkpoint_owner
    }

    pub fn resident_positions(&self) -> impl Iterator<Item = ChunkPos> + '_ {
        self.residents
            .iter()
            .map(|resident| resident.editor.position())
    }

    pub(crate) fn actor_store(&mut self) -> Result<&mut HostStore, SessionError> {
        self.store.as_mut().ok_or(SessionError::PersistenceDisabled)
    }

    /// Explicit validated read; never repairs records or grants actor authority.
    pub fn read_stored_actors(
        &self,
        limits: ironleaf_storage::actors::ActorRecordLimits,
    ) -> Result<Option<ironleaf_storage::host::StoredActors>, ironleaf_storage::host::HostActorError>
    {
        self.store
            .as_ref()
            .map(|store| store.read_actors(limits))
            .transpose()
            .map(Option::flatten)
    }

    pub(crate) fn validate_prepared_checkpoint(
        &self,
        prepared: &PreparedCheckpoint,
    ) -> Result<(), SessionError> {
        self.resident(prepared.snapshot().position)
            .ok_or(SessionError::NotLoaded)?
            .validate_checkpoint(prepared)
            .map_err(SessionError::Edit)
    }

    /// Unloaded reads never consult disk or implicitly load a chunk.
    pub fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        self.resident(chunk_position(position))
            .ok_or(WorldError::Unavailable)?
            .block(position)
    }

    fn vacant_index(&self, position: ChunkPos) -> Result<usize, SessionError> {
        let index = self
            .index(position)
            .err()
            .ok_or(SessionError::AlreadyResident)?;
        if self.residents.len() >= self.limits.maximum_resident_chunks {
            return Err(SessionError::ResidentCapacity);
        }
        Ok(index)
    }

    pub fn load(&mut self, position: ChunkPos) -> Result<(), SessionError> {
        let index = self.vacant_index(position)?;
        let stored = self
            .store
            .as_ref()
            .ok_or(SessionError::PersistenceDisabled)?
            .read(position)
            .map_err(SessionError::Host)?
            .ok_or(SessionError::MissingChunk)?;
        let entries = stored.snapshot.entries.len();
        let total = self
            .total_entries
            .checked_add(entries)
            .ok_or(SessionError::AggregateCapacity)?;
        if total > self.limits.maximum_total_entries {
            return Err(SessionError::AggregateCapacity);
        }
        let editor = ChunkEditor::from_stored(
            stored.snapshot,
            stored.generation,
            self.limits.maximum_entries_per_chunk,
        )
        .map_err(SessionError::Edit)?;
        self.residents.insert(index, Resident { editor, entries });
        self.total_entries = total;
        Ok(())
    }

    pub fn create_empty(
        &mut self,
        position: ChunkPos,
        default_state: BlockState,
    ) -> Result<(), SessionError> {
        let index = self.vacant_index(position)?;
        if self.stored_chunk_exists(position)? {
            return Err(SessionError::ExistingChunk);
        }
        let editor = ChunkEditor::new(
            ChunkSnapshot {
                position,
                default_state,
                entries: Vec::new(),
            },
            self.limits.maximum_entries_per_chunk,
        )
        .map_err(SessionError::Edit)?;
        self.residents
            .insert(index, Resident { editor, entries: 0 });
        Ok(())
    }

    /// Read-only admission capacity; does not prove absence on disk.
    pub fn creation_entry_capacity(&self, position: ChunkPos) -> Result<usize, SessionError> {
        self.vacant_index(position)?;
        let remaining = self
            .limits
            .maximum_total_entries
            .checked_sub(self.total_entries)
            .ok_or(SessionError::Invariant)?;
        Ok(self.limits.maximum_entries_per_chunk.min(remaining))
    }

    /// Validate a complete new snapshot before reading the host or changing custody.
    /// Existing disk chunks and residents are never implicitly replaced.
    pub fn create_snapshot(&mut self, snapshot: ChunkSnapshot) -> Result<(), SessionError> {
        let position = snapshot.position;
        let index = self.vacant_index(position)?;
        let entries = snapshot.entries.len();
        let total = self
            .total_entries
            .checked_add(entries)
            .ok_or(SessionError::AggregateCapacity)?;
        if total > self.limits.maximum_total_entries {
            return Err(SessionError::AggregateCapacity);
        }
        let editor = ChunkEditor::new(snapshot, self.limits.maximum_entries_per_chunk)
            .map_err(SessionError::Edit)?;
        if self.stored_chunk_exists(position)? {
            return Err(SessionError::ExistingChunk);
        }
        self.residents.insert(index, Resident { editor, entries });
        self.total_entries = total;
        Ok(())
    }

    fn stored_chunk_exists(&self, position: ChunkPos) -> Result<bool, SessionError> {
        match &self.store {
            Some(store) => store
                .read(position)
                .map(|entry| entry.is_some())
                .map_err(SessionError::Host),
            None => Ok(false),
        }
    }

    fn apply_one(&mut self, command: BlockCommand) -> Result<BlockEvent, SessionError> {
        let index = self
            .index(chunk_position(command.position))
            .map_err(|_| SessionError::NotLoaded)?;
        let resident = &self.residents[index];
        let actual = resident
            .editor
            .block(command.position)
            .map_err(|_| SessionError::Invariant)?;
        let default = resident.editor.default_state();
        let mut entries = resident.entries;
        let mut total = self.total_entries;
        // Compute all accounting before editing. Conflicts and no-ops need no capacity.
        if actual == command.expected && actual != command.replacement {
            if actual == default {
                entries = entries
                    .checked_add(1)
                    .ok_or(SessionError::AggregateCapacity)?;
                total = total
                    .checked_add(1)
                    .ok_or(SessionError::AggregateCapacity)?;
                if total > self.limits.maximum_total_entries {
                    return Err(SessionError::AggregateCapacity);
                }
            } else if command.replacement == default {
                entries = entries.checked_sub(1).ok_or(SessionError::Invariant)?;
                total = total.checked_sub(1).ok_or(SessionError::Invariant)?;
            }
        }
        let event = self.residents[index]
            .editor
            .apply(command)
            .map_err(SessionError::Edit)?;
        if matches!(event.outcome, BlockOutcome::Applied { previous, current } if previous != current)
        {
            self.residents[index].entries = entries;
            self.total_entries = total;
        }
        Ok(event)
    }

    /// Stage one exact changed CAS without touching any live editor or metadata.
    pub(crate) fn prepare_changed(
        &mut self,
        command: BlockCommand,
        maximum_staged_entries: usize,
    ) -> Result<PreparedSessionEdit<'_>, SessionError> {
        if maximum_staged_entries > MAXIMUM_STAGED_WORLD_ENTRIES {
            return Err(SessionError::Staging(StagedEditError::InvalidLimit));
        }
        if self.limits.maximum_commands_per_step == 0 {
            return Err(SessionError::TooManyCommands);
        }
        let new_step = self.step.checked_add(1).ok_or(SessionError::StepOverflow)?;
        let index = self
            .index(chunk_position(command.position))
            .map_err(|_| SessionError::NotLoaded)?;
        let resident = &self.residents[index];
        if resident.entries > self.limits.maximum_entries_per_chunk
            || resident.entries > self.total_entries
            || self.total_entries > self.limits.maximum_total_entries
        {
            return Err(SessionError::Invariant);
        }
        if resident.entries > maximum_staged_entries {
            return Err(SessionError::Staging(StagedEditError::StageCapacity));
        }
        let actual = resident
            .editor
            .block(command.position)
            .map_err(|_| SessionError::Invariant)?;
        if actual != command.expected {
            return Err(SessionError::Staging(StagedEditError::Conflict {
                expected: command.expected,
                actual,
            }));
        }
        if actual == command.replacement {
            return Err(SessionError::Staging(StagedEditError::NoChange));
        }
        let mut entries = resident.entries;
        let mut total = self.total_entries;
        if actual == resident.editor.default_state() {
            entries = entries
                .checked_add(1)
                .ok_or(SessionError::AggregateCapacity)?;
            total = total
                .checked_add(1)
                .ok_or(SessionError::AggregateCapacity)?;
        } else if command.replacement == resident.editor.default_state() {
            entries = entries.checked_sub(1).ok_or(SessionError::Invariant)?;
            total = total.checked_sub(1).ok_or(SessionError::Invariant)?;
        }
        if total > self.limits.maximum_total_entries {
            return Err(SessionError::AggregateCapacity);
        }
        if entries > maximum_staged_entries || entries > self.limits.maximum_entries_per_chunk {
            return Err(SessionError::Staging(StagedEditError::StageCapacity));
        }
        let staged = resident
            .editor
            .stage_changed(command, maximum_staged_entries)
            .map_err(SessionError::Staging)?;
        let (candidate, event, previous_entries, candidate_entries) = staged.into_parts();
        if previous_entries != resident.entries || candidate_entries != entries {
            return Err(SessionError::Invariant);
        }
        let (neighbors_before, edited_and_after) = self.residents.split_at_mut(index);
        let (resident, neighbors_after) = edited_and_after
            .split_first_mut()
            .ok_or(SessionError::Invariant)?;
        Ok(PreparedSessionEdit {
            resident,
            neighbors_before,
            neighbors_after,
            total: &mut self.total_entries,
            step: &mut self.step,
            candidate,
            event,
            entries,
            new_total: total,
            new_step,
        })
    }

    /// Whole-step preflight; accepted commands execute in order with independent results.
    pub fn apply_step(
        &mut self,
        commands: &[BlockCommand],
    ) -> Result<Vec<SessionCommandResult>, SessionError> {
        if commands.len() > self.limits.maximum_commands_per_step {
            return Err(SessionError::TooManyCommands);
        }
        let step = self.step.checked_add(1).ok_or(SessionError::StepOverflow)?;
        let mut results = Vec::new();
        results
            .try_reserve_exact(commands.len())
            .map_err(|_| SessionError::OutcomeCapacity)?;
        self.step = step;
        for (command_index, &command) in commands.iter().enumerate() {
            results.push(SessionCommandResult {
                step,
                command_index,
                result: self.apply_one(command),
            });
        }
        Ok(results)
    }

    pub fn prepare_checkpoint(
        &self,
        position: ChunkPos,
    ) -> Result<PreparedCheckpoint, SessionError> {
        if self.store.is_none() {
            return Err(SessionError::PersistenceDisabled);
        }
        self.resident(position)
            .ok_or(SessionError::NotLoaded)?
            .prepare_checkpoint()
            .map_err(SessionError::Edit)
    }

    pub fn checkpoint(
        &mut self,
        position: ChunkPos,
        prepared: &PreparedCheckpoint,
    ) -> Result<CommitReport, SessionError> {
        let index = self.index(position).map_err(|_| SessionError::NotLoaded)?;
        let store = self
            .store
            .as_mut()
            .ok_or(SessionError::PersistenceDisabled)?;
        checkpoint::checkpoint(&mut self.residents[index].editor, prepared, store)
            .map_err(SessionError::Checkpoint)
    }

    /// Sorted, independent commits; a later failure never rolls back earlier visibility.
    pub fn checkpoint_all(&mut self) -> Result<Vec<ChunkCheckpointResult>, SessionError> {
        let mut results = Vec::new();
        results
            .try_reserve_exact(self.residents.len())
            .map_err(|_| SessionError::OutcomeCapacity)?;
        for index in 0..self.residents.len() {
            let position = self.residents[index].editor.position();
            let result = self
                .prepare_checkpoint(position)
                .and_then(|prepared| self.checkpoint(position, &prepared));
            results.push(ChunkCheckpointResult { position, result });
        }
        Ok(results)
    }

    pub fn unload(
        &mut self,
        position: ChunkPos,
        policy: UnloadPolicy,
    ) -> Result<UnloadReport, SessionError> {
        let index = self.index(position).map_err(|_| SessionError::NotLoaded)?;
        let resident = &self.residents[index];
        let discarded_dirty = resident.editor.is_dirty();
        if discarded_dirty && policy == UnloadPolicy::RequireClean {
            return Err(SessionError::DirtyResident);
        }
        let total = self
            .total_entries
            .checked_sub(resident.entries)
            .ok_or(SessionError::Invariant)?;
        self.residents.remove(index);
        self.total_entries = total;
        Ok(UnloadReport {
            position,
            discarded_dirty,
        })
    }

    /// Return the complete dirty owner inline, without a shutdown allocation.
    #[allow(clippy::result_large_err)]
    pub fn finish(mut self) -> Result<HostStore, SessionFinishBlocked> {
        if self
            .residents
            .iter()
            .any(|resident| resident.editor.is_dirty())
        {
            return Err(SessionFinishBlocked { session: self });
        }
        self.store
            .take()
            .ok_or(SessionFinishBlocked { session: self })
    }
}
