//! Original raw observation under an existing cooperating-writer lock.
//! No publication, recovery action, decoding or durability acknowledgement.
use super::HostStore;
use ironleaf_model::ChunkPos;
use std::{
    fmt::Write as _,
    fs::{self, File, Metadata},
    io::{self, Read},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Artifact {
    Chunk(ChunkPos),
    Actors,
    Plan(u64),
    Mark(u64),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservationLimits {
    pub maximum_file_bytes: usize,
    pub maximum_operations: usize,
    pub maximum_read_bytes: usize,
    pub maximum_read_calls: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservationCredits {
    pub operations: usize,
    pub read_bytes: usize,
    pub read_calls: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationError {
    InvalidLimits,
    LimitsOverflow,
    LockUnavailable,
    OwnerExhausted,
    InvalidTransaction,
    OperationLimit,
    ReadByteLimit,
    ReadCallLimit,
    AllocationCapacity,
    ForeignCapture,
    IncompleteCapture,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationIoStage {
    Metadata,
    Open,
    OpenedMetadata,
    Read,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationFailure {
    UnsafePath,
    FileLimit,
    ReadCallLimit,
    Io {
        stage: ObservationIoStage,
        kind: io::ErrorKind,
        raw_os_error: Option<i32>,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapturedState<'a> {
    Absent,
    Bytes(&'a [u8]),
    Failed {
        failure: ObservationFailure,
        prefix: &'a [u8],
    },
}
#[derive(Debug)]
enum OwnedState {
    Absent,
    Bytes(Vec<u8>),
    Failed {
        failure: ObservationFailure,
        prefix: Vec<u8>,
    },
}
/// Immutable evidence, privately associated with one process-local session.
#[derive(Debug)]
pub struct CapturedObservation {
    owner: u64,
    artifact: Artifact,
    state: OwnedState,
    read_calls: usize,
    read_bytes: usize,
}
impl CapturedObservation {
    pub fn artifact(&self) -> Artifact {
        self.artifact
    }
    pub fn state(&self) -> CapturedState<'_> {
        match &self.state {
            OwnedState::Absent => CapturedState::Absent,
            OwnedState::Bytes(bytes) => CapturedState::Bytes(bytes),
            OwnedState::Failed { failure, prefix } => CapturedState::Failed {
                failure: *failure,
                prefix,
            },
        }
    }
    pub fn read_calls(&self) -> usize {
        self.read_calls
    }
    pub fn read_bytes(&self) -> usize {
        self.read_bytes
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecheckStatus {
    Unchanged,
    Changed,
    Unknown,
}
#[derive(Debug)]
pub struct RecheckReport {
    pub status: RecheckStatus,
    pub current: CapturedObservation,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurabilityCapability {
    Unsupported,
}

/// The mutable borrow excludes other HostStore operations while this session lives.
#[derive(Debug)]
pub struct ObservationSession<'s> {
    store: &'s mut HostStore,
    owner: u64,
    maximum_file_bytes: usize,
    sentinel_bytes: usize,
    remaining: ObservationCredits,
}
impl<'s> ObservationSession<'s> {
    pub fn new(
        store: &'s mut HostStore,
        limits: ObservationLimits,
    ) -> Result<Self, ObservationError> {
        if limits.maximum_operations > 10 || limits.maximum_read_calls > 1024 {
            return Err(ObservationError::InvalidLimits);
        }
        let sentinel_bytes = limits
            .maximum_file_bytes
            .checked_add(1)
            .ok_or(ObservationError::LimitsOverflow)?;
        u64::try_from(limits.maximum_file_bytes).map_err(|_| ObservationError::LimitsOverflow)?;
        if store.lock.is_none() {
            return Err(ObservationError::LockUnavailable);
        }
        #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
        let owner = NEXT_OWNER
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                value.checked_add(1)
            })
            .map_err(|_| ObservationError::OwnerExhausted)?;
        Ok(Self {
            store,
            owner,
            maximum_file_bytes: limits.maximum_file_bytes,
            sentinel_bytes,
            remaining: ObservationCredits {
                operations: limits.maximum_operations,
                read_bytes: limits.maximum_read_bytes,
                read_calls: limits.maximum_read_calls,
            },
        })
    }
    pub fn remaining(&self) -> ObservationCredits {
        self.remaining
    }
    /// Read-only observation never provides the stronger publication capability.
    pub fn durability_capability(&self) -> DurabilityCapability {
        DurabilityCapability::Unsupported
    }

    pub fn capture(&mut self, artifact: Artifact) -> Result<CapturedObservation, ObservationError> {
        if matches!(artifact, Artifact::Plan(0) | Artifact::Mark(0)) {
            return Err(ObservationError::InvalidTransaction);
        }
        if self.remaining.operations == 0 {
            return Err(ObservationError::OperationLimit);
        }
        if self.remaining.read_bytes < self.sentinel_bytes {
            return Err(ObservationError::ReadByteLimit);
        }
        // Conservative preflight applies even to a path that might prove absent.
        if self.remaining.read_calls == 0 {
            return Err(ObservationError::ReadCallLimit);
        }
        self.remaining.operations -= 1;
        self.remaining.read_bytes -= self.sentinel_bytes;
        // All failures after this point retain the reserved operation/byte charge.
        let path = self.path(artifact)?;
        let before_calls = self.remaining.read_calls;
        let state = self.read_raw(&path)?;
        let read_calls = before_calls - self.remaining.read_calls;
        let read_bytes = match &state {
            OwnedState::Absent => 0,
            OwnedState::Bytes(bytes) => bytes.len(),
            OwnedState::Failed { prefix, .. } => prefix.len(),
        };
        Ok(CapturedObservation {
            owner: self.owner,
            artifact,
            state,
            read_calls,
            read_bytes,
        })
    }

    pub fn recheck(
        &mut self,
        captured: &CapturedObservation,
    ) -> Result<RecheckReport, ObservationError> {
        if captured.owner != self.owner {
            return Err(ObservationError::ForeignCapture);
        }
        if matches!(captured.state, OwnedState::Failed { .. }) {
            return Err(ObservationError::IncompleteCapture);
        }
        let current = self.capture(captured.artifact)?;
        let status = match (captured.state(), current.state()) {
            (_, CapturedState::Failed { .. }) => RecheckStatus::Unknown,
            (CapturedState::Absent, CapturedState::Absent) => RecheckStatus::Unchanged,
            (CapturedState::Bytes(a), CapturedState::Bytes(b)) if a == b => {
                RecheckStatus::Unchanged
            }
            _ => RecheckStatus::Changed,
        };
        Ok(RecheckReport { status, current })
    }

    fn path(&self, artifact: Artifact) -> Result<PathBuf, ObservationError> {
        // Maximum name is bounded signed coordinates or decimal u64, never caller text.
        let mut name = String::new();
        name.try_reserve_exact(64)
            .map_err(|_| ObservationError::AllocationCapacity)?;
        match artifact {
            Artifact::Chunk(position) => {
                write!(&mut name, "chunk_{}_{}.ilcf", position.x, position.z)
            }
            Artifact::Actors => write!(&mut name, "actors.ilaf"),
            Artifact::Plan(transaction) => write!(&mut name, "journal_{transaction}.iljm"),
            Artifact::Mark(transaction) => write!(&mut name, "journal_{transaction}.ilcm"),
        }
        .map_err(|_| ObservationError::AllocationCapacity)?;
        let size = self
            .store
            .root
            .as_os_str()
            .len()
            .checked_add(name.len())
            .and_then(|value| value.checked_add(1))
            .ok_or(ObservationError::LimitsOverflow)?;
        let mut path = PathBuf::new();
        path.try_reserve_exact(size)
            .map_err(|_| ObservationError::AllocationCapacity)?;
        path.push(&self.store.root);
        path.push(name);
        Ok(path)
    }

    fn read_raw(&mut self, path: &std::path::Path) -> Result<OwnedState, ObservationError> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(OwnedState::Absent),
            Err(error) => return Ok(failed_io(ObservationIoStage::Metadata, error, Vec::new())),
        };
        if let Some(failure) = self.check_metadata(&metadata) {
            return Ok(failed(failure, Vec::new()));
        }
        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(error) => return Ok(failed_io(ObservationIoStage::Open, error, Vec::new())),
        };
        let opened = match file.metadata() {
            Ok(metadata) => metadata,
            Err(error) => {
                return Ok(failed_io(
                    ObservationIoStage::OpenedMetadata,
                    error,
                    Vec::new(),
                ));
            }
        };
        if let Some(failure) = self.check_metadata(&opened) {
            return Ok(failed(failure, Vec::new()));
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(self.sentinel_bytes)
            .map_err(|_| ObservationError::AllocationCapacity)?;
        bytes.resize(self.sentinel_bytes, 0);
        let mut used = 0;
        loop {
            if used == self.sentinel_bytes {
                bytes.truncate(used);
                return Ok(failed(ObservationFailure::FileLimit, bytes));
            }
            if self.remaining.read_calls == 0 {
                bytes.truncate(used);
                return Ok(failed(ObservationFailure::ReadCallLimit, bytes));
            }
            self.remaining.read_calls -= 1;
            match file.read(&mut bytes[used..]) {
                Ok(0) => {
                    bytes.truncate(used);
                    return Ok(OwnedState::Bytes(bytes));
                }
                Ok(count) => used += count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => (),
                Err(error) => {
                    bytes.truncate(used);
                    return Ok(failed_io(ObservationIoStage::Read, error, bytes));
                }
            }
        }
    }
    fn check_metadata(&self, metadata: &Metadata) -> Option<ObservationFailure> {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            Some(ObservationFailure::UnsafePath)
        } else if metadata.len() > self.maximum_file_bytes as u64 {
            Some(ObservationFailure::FileLimit)
        } else {
            None
        }
    }
}
fn failed(failure: ObservationFailure, prefix: Vec<u8>) -> OwnedState {
    OwnedState::Failed { failure, prefix }
}
fn failed_io(stage: ObservationIoStage, error: io::Error, prefix: Vec<u8>) -> OwnedState {
    failed(
        ObservationFailure::Io {
            stage,
            kind: error.kind(),
            raw_os_error: error.raw_os_error(),
        },
        prefix,
    )
}
