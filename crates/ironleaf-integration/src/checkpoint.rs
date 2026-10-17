//! Synchronous original host checkpoint boundary. No vanilla world semantics.
use crate::edit_owner::{ChunkEditor, EditError, PreparedCheckpoint};
use ironleaf_model::ChunkPos;
use ironleaf_storage::host::{CommitReport, Durability, HostError, HostStore};

#[derive(Debug)]
pub enum CheckpointError {
    Owner(EditError),
    Host(HostError),
    /// Disk replacement already occurred. Never retry as if no write happened.
    CommittedOwnerRejection {
        report: CommitReport,
        error: EditError,
    },
}

/// Missing is explicit; parse/I/O failure never creates an empty replacement.
pub fn load_editor(
    store: &HostStore,
    position: ChunkPos,
    maximum_entries: usize,
) -> Result<Option<ChunkEditor>, CheckpointError> {
    let Some(stored) = store.read(position).map_err(CheckpointError::Host)? else {
        return Ok(None);
    };
    ChunkEditor::from_stored(stored.snapshot, stored.generation, maximum_entries)
        .map(Some)
        .map_err(CheckpointError::Owner)
}

/// Exclusive mutable access serializes edits and commit acknowledgement.
/// Stale tokens are rejected before touching host storage. Successful visibility
/// advances disk generation; dirty clears only on file-and-directory sync API ack.
pub fn checkpoint(
    editor: &mut ChunkEditor,
    prepared: &PreparedCheckpoint,
    store: &mut HostStore,
) -> Result<CommitReport, CheckpointError> {
    editor
        .validate_checkpoint(prepared)
        .map_err(CheckpointError::Owner)?;
    let report = store
        .commit(prepared.snapshot(), prepared.expected_generation())
        .map_err(CheckpointError::Host)?;
    let durable = report.durability == Durability::FileAndDirectorySynced;
    if let Err(error) = editor.accept_checkpoint(prepared, report.generation, durable) {
        return Err(CheckpointError::CommittedOwnerRejection { report, error });
    }
    Ok(report)
}
