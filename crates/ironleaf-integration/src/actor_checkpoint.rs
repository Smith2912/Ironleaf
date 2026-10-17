//! Original actor persistence acknowledgement boundary; no identity authority.
use crate::actors::{ActorError, Actors};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordError, ActorRecordLimits},
    host::{CommitReport, Durability, HostActorError, HostStore},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorCheckpointError {
    Actor(ActorError),
    Record(ActorRecordError),
    StaleCheckpoint,
    GenerationOverflow,
    InvalidGeneration,
    GenerationMismatch { expected: u64, actual: u64 },
    AllocationCapacity,
}

/// Fields remain private; tokens belong to one process-local actor owner.
#[derive(Debug)]
pub struct PreparedActorsCheckpoint {
    pub(crate) owner: u64,
    pub(crate) change_revision: u64,
    pub(crate) expected_generation: Option<u64>,
    pub(crate) record: ActorRecord,
}
impl PreparedActorsCheckpoint {
    pub fn record(&self) -> &ActorRecord {
        &self.record
    }
    pub fn change_revision(&self) -> u64 {
        self.change_revision
    }
    pub fn expected_generation(&self) -> Option<u64> {
        self.expected_generation
    }
}

#[derive(Debug)]
pub enum ActorHostCheckpointError {
    Owner(ActorCheckpointError),
    Host(HostActorError),
    /// Replacement is visible already; this receipt must not be treated as no write.
    CommittedOwnerRejection {
        report: CommitReport,
        error: ActorCheckpointError,
    },
}

pub fn checkpoint_actors(
    actors: &mut Actors,
    prepared: &PreparedActorsCheckpoint,
    store: &mut HostStore,
    limits: ActorRecordLimits,
) -> Result<CommitReport, ActorHostCheckpointError> {
    actors
        .validate_checkpoint(prepared, limits)
        .map_err(ActorHostCheckpointError::Owner)?;
    let report = store
        .commit_actors(prepared.record(), prepared.expected_generation(), limits)
        .map_err(ActorHostCheckpointError::Host)?;
    if let Err(error) = actors.accept_checkpoint(
        prepared,
        report.generation,
        report.durability == Durability::FileAndDirectorySynced,
        limits,
    ) {
        return Err(ActorHostCheckpointError::CommittedOwnerRejection { report, error });
    }
    Ok(report)
}
