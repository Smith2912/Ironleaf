//! Original bounded two-resident world ownership and sequential edit routing.

use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{BlockCommand, BlockEvent, BlockOutcome};
use ironleaf_storage::host::{CommitReport, HostError, HostStore};
use ironleaf_world::{ChunkSnapshot, chunk_position};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_SESSION_OWNER: AtomicU64 = AtomicU64::new(1);

use crate::{
    checkpoint::{self, CheckpointError},
    edit_owner::{ChunkEditor, EditError, PreparedCheckpoint},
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
    Invariant,
    Edit(EditError),
    Host(HostError),
    Checkpoint(CheckpointError),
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

#[must_use = "finish the session or explicitly discard dirty residents before dropping it"]
#[derive(Debug)]
pub struct WorldSession {
    checkpoint_owner: u64,
    store: HostStore,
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
        let mut residents = Vec::new();
        residents
            .try_reserve_exact(limits.maximum_resident_chunks)
            .map_err(|_| SessionError::AllocationCapacity)?;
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

    pub(crate) fn actor_store(&mut self) -> &mut HostStore {
        &mut self.store
    }

    /// Explicit validated read; never repairs records or grants actor authority.
    pub fn read_stored_actors(
        &self,
        limits: ironleaf_storage::actors::ActorRecordLimits,
    ) -> Result<Option<ironleaf_storage::host::StoredActors>, ironleaf_storage::host::HostActorError>
    {
        self.store.read_actors(limits)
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
        if self
            .store
            .read(position)
            .map_err(SessionError::Host)?
            .is_some()
        {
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
        if self
            .store
            .read(position)
            .map_err(SessionError::Host)?
            .is_some()
        {
            return Err(SessionError::ExistingChunk);
        }
        self.residents.insert(index, Resident { editor, entries });
        self.total_entries = total;
        Ok(())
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
        checkpoint::checkpoint(&mut self.residents[index].editor, prepared, &mut self.store)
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
    pub fn finish(self) -> Result<HostStore, SessionFinishBlocked> {
        if self
            .residents
            .iter()
            .any(|resident| resident.editor.is_dirty())
        {
            return Err(SessionFinishBlocked { session: self });
        }
        Ok(self.store)
    }
}
