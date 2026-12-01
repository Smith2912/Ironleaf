//! Ordered per-record checkpoint receipts, never cross-record atomic durability.
use crate::{
    actor_checkpoint::{ActorHostCheckpointError, checkpoint_actors},
    actors::{ActorCheckpointError, Actors, PreparedActorsCheckpoint},
    checkpoint::CheckpointError,
    edit_owner::PreparedCheckpoint,
    session::{SessionError, WorldSession},
};
use ironleaf_model::ChunkPos;
use ironleaf_storage::{
    actors::ActorRecordLimits,
    host::{CommitReport, Durability},
};

#[derive(Debug)]
pub struct PreparedCoordinatedCheckpoint {
    session_owner: u64,
    chunks: Vec<PreparedCheckpoint>,
    actors: PreparedActorsCheckpoint,
}
impl PreparedCoordinatedCheckpoint {
    pub fn chunks(&self) -> &[PreparedCheckpoint] {
        &self.chunks
    }
    pub fn actors(&self) -> &PreparedActorsCheckpoint {
        &self.actors
    }
}
#[derive(Debug)]
pub enum CoordinatedCheckpointError {
    Session(SessionError),
    Actors(ActorCheckpointError),
    AllocationCapacity,
    ResidentSetChanged,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckpointRecord {
    Chunk(ChunkPos),
    Actors,
}
#[derive(Debug)]
pub enum RecordCheckpointError {
    World(SessionError),
    Actors(ActorHostCheckpointError),
}
#[derive(Debug)]
pub enum CheckpointStatus {
    Committed(CommitReport),
    Failed(RecordCheckpointError),
    NotAttempted,
}
#[derive(Debug)]
pub struct RecordCheckpointReport {
    pub record: CheckpointRecord,
    pub status: CheckpointStatus,
}
impl RecordCheckpointReport {
    /// Some means an acknowledged replacement, not necessarily directory durability.
    /// None on failure is not evidence of no write (notably a rename error).
    pub fn visible_receipt(&self) -> Option<CommitReport> {
        match &self.status {
            CheckpointStatus::Committed(report) => Some(*report),
            CheckpointStatus::Failed(RecordCheckpointError::World(SessionError::Checkpoint(
                CheckpointError::CommittedOwnerRejection { report, .. },
            ))) => Some(*report),
            CheckpointStatus::Failed(RecordCheckpointError::Actors(
                ActorHostCheckpointError::CommittedOwnerRejection { report, .. },
            )) => Some(*report),
            _ => None,
        }
    }
}
#[derive(Debug)]
pub struct CoordinatedReport {
    pub records: Vec<RecordCheckpointReport>,
}
impl CoordinatedReport {
    pub fn all_records_visible_acknowledged(&self) -> bool {
        self.records
            .iter()
            .all(|record| record.visible_receipt().is_some())
    }
    /// All per-record directory sync APIs acknowledged; still no cross-record atomicity.
    pub fn all_directory_acknowledged(&self) -> bool {
        self.records.iter().all(|record| {
            record
                .visible_receipt()
                .is_some_and(|receipt| receipt.durability == Durability::FileAndDirectorySynced)
        })
    }
}

pub fn prepare_coordinated(
    session: &WorldSession,
    actors: &Actors,
    limits: ActorRecordLimits,
) -> Result<PreparedCoordinatedCheckpoint, CoordinatedCheckpointError> {
    let actor_token = actors
        .prepare_checkpoint(limits)
        .map_err(CoordinatedCheckpointError::Actors)?;
    let mut chunks = Vec::new();
    chunks
        .try_reserve_exact(session.resident_count())
        .map_err(|_| CoordinatedCheckpointError::AllocationCapacity)?;
    for position in session.resident_positions() {
        chunks.push(
            session
                .prepare_checkpoint(position)
                .map_err(CoordinatedCheckpointError::Session)?,
        );
    }
    Ok(PreparedCoordinatedCheckpoint {
        session_owner: session.checkpoint_owner(),
        chunks,
        actors: actor_token,
    })
}

/// Entire logical preflight before the first I/O; stop on first returned error.
/// Prior record visibility is never rolled back. Original/temp bytes remain inspectable.
pub fn commit_coordinated(
    session: &mut WorldSession,
    actors: &mut Actors,
    prepared: &PreparedCoordinatedCheckpoint,
    limits: ActorRecordLimits,
) -> Result<CoordinatedReport, CoordinatedCheckpointError> {
    if session.checkpoint_owner() != prepared.session_owner
        || session.resident_count() != prepared.chunks.len()
        || !session.resident_positions().eq(prepared
            .chunks
            .iter()
            .map(|chunk| chunk.snapshot().position))
    {
        return Err(CoordinatedCheckpointError::ResidentSetChanged);
    }
    actors
        .validate_checkpoint(&prepared.actors, limits)
        .map_err(CoordinatedCheckpointError::Actors)?;
    for chunk in &prepared.chunks {
        session
            .validate_prepared_checkpoint(chunk)
            .map_err(CoordinatedCheckpointError::Session)?;
    }
    let count = prepared
        .chunks
        .len()
        .checked_add(1)
        .ok_or(CoordinatedCheckpointError::AllocationCapacity)?;
    let mut records = Vec::new();
    records
        .try_reserve_exact(count)
        .map_err(|_| CoordinatedCheckpointError::AllocationCapacity)?;
    let mut stopped = false;
    for chunk in &prepared.chunks {
        let position = chunk.snapshot().position;
        let status = if stopped {
            CheckpointStatus::NotAttempted
        } else {
            match session.checkpoint(position, chunk) {
                Ok(report) => CheckpointStatus::Committed(report),
                Err(error) => {
                    stopped = true;
                    CheckpointStatus::Failed(RecordCheckpointError::World(error))
                }
            }
        };
        records.push(RecordCheckpointReport {
            record: CheckpointRecord::Chunk(position),
            status,
        });
    }
    let status = if stopped {
        CheckpointStatus::NotAttempted
    } else {
        match session.actor_store() {
            Ok(store) => match checkpoint_actors(actors, &prepared.actors, store, limits) {
                Ok(report) => CheckpointStatus::Committed(report),
                Err(error) => CheckpointStatus::Failed(RecordCheckpointError::Actors(error)),
            },
            Err(error) => CheckpointStatus::Failed(RecordCheckpointError::World(error)),
        }
    };
    records.push(RecordCheckpointReport {
        record: CheckpointRecord::Actors,
        status,
    });
    Ok(CoordinatedReport { records })
}
