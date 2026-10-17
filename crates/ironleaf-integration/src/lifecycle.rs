//! Explicit one-resident host lifecycle; no automatic load, save or dirty eviction.

use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::{BlockCommand, BlockEvent};
use ironleaf_storage::host::{CommitReport, HostError, HostStore};
use ironleaf_world::ChunkSnapshot;

use crate::{
    checkpoint::{self, CheckpointError},
    edit_owner::{ChunkEditor, EditError, PreparedCheckpoint},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnloadPolicy {
    RequireClean,
    DiscardDirty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnloadReport {
    pub position: ChunkPos,
    pub discarded_dirty: bool,
}

#[derive(Debug)]
pub enum LifecycleError {
    NoResident,
    ResidentPresent,
    MissingChunk,
    ExistingChunk,
    DirtyResident,
    Edit(EditError),
    Checkpoint(CheckpointError),
    Host(HostError),
}

/// Call finish and handle a blocked result rather than silently dropping dirty state.
#[must_use = "finish the lifecycle or explicitly unload its resident before dropping it"]
#[derive(Debug)]
pub struct HostLifecycle {
    store: HostStore,
    resident: Option<ChunkEditor>,
    maximum_entries: usize,
}

/// Returns the complete owner when finish is blocked, including its writer lock.
#[must_use = "recover the lifecycle from this blocked result; dropping it loses dirty state"]
#[derive(Debug)]
pub struct FinishBlocked {
    pub lifecycle: HostLifecycle,
}

impl HostLifecycle {
    pub fn new(store: HostStore, maximum_entries: usize) -> Self {
        Self {
            store,
            resident: None,
            maximum_entries,
        }
    }

    /// Read-only inspection; neither mutable editor nor host storage escapes.
    pub fn resident(&self) -> Option<&ChunkEditor> {
        self.resident.as_ref()
    }

    /// Reject any resident before performing host I/O, including the same chunk.
    /// Missing or corrupt files never cause implicit creation or replacement.
    pub fn load(&mut self, position: ChunkPos) -> Result<(), LifecycleError> {
        if self.resident.is_some() {
            return Err(LifecycleError::ResidentPresent);
        }
        let stored = self
            .store
            .read(position)
            .map_err(LifecycleError::Host)?
            .ok_or(LifecycleError::MissingChunk)?;
        let editor =
            ChunkEditor::from_stored(stored.snapshot, stored.generation, self.maximum_entries)
                .map_err(LifecycleError::Edit)?;
        self.resident = Some(editor);
        Ok(())
    }

    /// Creation is explicit and permitted only after a validated absent target.
    /// The new empty editor is dirty, at revision zero, with no disk generation.
    pub fn create_empty(
        &mut self,
        position: ChunkPos,
        default_state: BlockState,
    ) -> Result<(), LifecycleError> {
        if self.resident.is_some() {
            return Err(LifecycleError::ResidentPresent);
        }
        if self
            .store
            .read(position)
            .map_err(LifecycleError::Host)?
            .is_some()
        {
            return Err(LifecycleError::ExistingChunk);
        }
        let snapshot = ChunkSnapshot {
            position,
            default_state,
            entries: Vec::new(),
        };
        let editor =
            ChunkEditor::new(snapshot, self.maximum_entries).map_err(LifecycleError::Edit)?;
        self.resident = Some(editor);
        Ok(())
    }

    pub fn apply(&mut self, command: BlockCommand) -> Result<BlockEvent, LifecycleError> {
        self.resident
            .as_mut()
            .ok_or(LifecycleError::NoResident)?
            .apply(command)
            .map_err(LifecycleError::Edit)
    }

    pub fn prepare_checkpoint(&self) -> Result<PreparedCheckpoint, LifecycleError> {
        self.resident
            .as_ref()
            .ok_or(LifecycleError::NoResident)?
            .prepare_checkpoint()
            .map_err(LifecycleError::Edit)
    }

    /// Preserve coordinator error distinctions, including committed owner rejection.
    pub fn checkpoint(
        &mut self,
        prepared: &PreparedCheckpoint,
    ) -> Result<CommitReport, LifecycleError> {
        let editor = self.resident.as_mut().ok_or(LifecycleError::NoResident)?;
        checkpoint::checkpoint(editor, prepared, &mut self.store)
            .map_err(LifecycleError::Checkpoint)
    }

    /// Unload affects memory only; it never deletes, saves or reloads host files.
    pub fn unload(&mut self, policy: UnloadPolicy) -> Result<UnloadReport, LifecycleError> {
        let editor = self.resident.as_ref().ok_or(LifecycleError::NoResident)?;
        let discarded_dirty = editor.is_dirty();
        if discarded_dirty && policy == UnloadPolicy::RequireClean {
            return Err(LifecycleError::DirtyResident);
        }
        let report = UnloadReport {
            position: editor.position(),
            discarded_dirty,
        };
        self.resident = None;
        Ok(report)
    }

    /// Transfer the still-lock-owning HostStore without I/O, or return this complete
    /// lifecycle unchanged when dirty. Rust drop/termination is not a save barrier.
    // Return the dirty owner inline without a new allocation on blocked shutdown.
    #[allow(clippy::result_large_err)]
    pub fn finish(self) -> Result<HostStore, FinishBlocked> {
        if self.resident.as_ref().is_some_and(ChunkEditor::is_dirty) {
            return Err(FinishBlocked { lifecycle: self });
        }
        Ok(self.store)
    }
}
