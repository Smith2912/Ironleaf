//! Bounded persistence under an existing trusted directory; cooperating writers only.

pub mod async_region;
mod checkpoint_io;
pub mod observation;
pub mod playable;
pub mod region;
pub mod shared_alpha;
pub mod survival;

use crate::actors::{
    ActorRecord, ActorRecordError, ActorRecordLimits, decode_actor_record, encode_actor_record,
};
use crate::{RecordError, RecordLimits, read_chunk_record, write_chunk_record};
use ironleaf_model::ChunkPos;
use ironleaf_nbt::RootMode;
use ironleaf_world::ChunkSnapshot;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAGIC: &[u8; 5] = b"ILCF\x01";
const HEADER_BYTES: usize = 13;
const LOCK_NAME: &str = ".ironleaf-writer.lock";
const ACTOR_MAGIC: &[u8; 5] = b"ILAF\x01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Durability {
    FileAndDirectorySynced,
    DirectoryUnconfirmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitReport {
    pub generation: u64,
    pub durability: Durability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredChunk {
    pub generation: u64,
    pub snapshot: ChunkSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredActors {
    pub generation: u64,
    pub record: ActorRecord,
}

#[derive(Debug)]
pub enum HostActorError {
    Host(HostError),
    Codec(ActorRecordError),
}
impl From<HostError> for HostActorError {
    fn from(error: HostError) -> Self {
        Self::Host(error)
    }
}
impl From<ActorRecordError> for HostActorError {
    fn from(error: ActorRecordError) -> Self {
        Self::Codec(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeError {
    Truncated,
    InvalidMagic,
    InvalidGeneration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoStage {
    RootMetadata,
    RootCanonicalize,
    LockCreate,
    TargetMetadata,
    TargetOpen,
    OpenedMetadata,
    TargetRead,
    TempMetadata,
    TempCreate,
    TempWrite,
    TempFlush,
    TempSync,
    TargetRename,
}

#[derive(Debug)]
pub enum HostError {
    Io {
        stage: IoStage,
        error: io::Error,
    },
    InvalidRoot,
    UnsafePath,
    AlreadyLocked,
    LimitsOverflow,
    AllocationCapacity,
    FileLimit,
    Envelope(EnvelopeError),
    Record(RecordError),
    CoordinateMismatch,
    GenerationConflict {
        expected: Option<u64>,
        actual: Option<u64>,
    },
    GenerationOverflow,
    TempExists,
}

fn io_error(stage: IoStage, error: io::Error) -> HostError {
    HostError::Io { stage, error }
}
fn file_limit(limits: RecordLimits) -> Result<usize, HostError> {
    limits
        .maximum_bytes
        .checked_add(HEADER_BYTES)
        .ok_or(HostError::LimitsOverflow)
}

fn actor_file_limit(limits: ActorRecordLimits) -> Result<usize, HostError> {
    limits
        .maximum_bytes
        .checked_add(HEADER_BYTES)
        .ok_or(HostError::LimitsOverflow)
}

/// Pure original actor envelope validation; no identity or host filename interpretation.
pub fn decode_actor_envelope(
    input: &[u8],
    limits: ActorRecordLimits,
) -> Result<StoredActors, HostActorError> {
    if input.len() > actor_file_limit(limits)? {
        return Err(HostError::FileLimit.into());
    }
    if input.len() < HEADER_BYTES {
        return Err(HostError::Envelope(EnvelopeError::Truncated).into());
    }
    if input.get(..5) != Some(&ACTOR_MAGIC[..]) {
        return Err(HostError::Envelope(EnvelopeError::InvalidMagic).into());
    }
    let mut bytes = [0; 8];
    bytes.copy_from_slice(&input[5..HEADER_BYTES]);
    let generation = u64::from_be_bytes(bytes);
    if generation == 0 {
        return Err(HostError::Envelope(EnvelopeError::InvalidGeneration).into());
    }
    let record = decode_actor_record(&input[HEADER_BYTES..], limits)?;
    Ok(StoredActors { generation, record })
}

/// Pure exact envelope validation; no file access or coordinate filename context.
pub fn decode_envelope(input: &[u8], limits: RecordLimits) -> Result<StoredChunk, HostError> {
    if input.len() > file_limit(limits)? {
        return Err(HostError::FileLimit);
    }
    if input.len() < HEADER_BYTES {
        return Err(HostError::Envelope(EnvelopeError::Truncated));
    }
    if input.get(..5) != Some(&MAGIC[..]) {
        return Err(HostError::Envelope(EnvelopeError::InvalidMagic));
    }
    let mut generation_bytes = [0; 8];
    generation_bytes.copy_from_slice(&input[5..HEADER_BYTES]);
    let generation = u64::from_be_bytes(generation_bytes);
    if generation == 0 {
        return Err(HostError::Envelope(EnvelopeError::InvalidGeneration));
    }
    let snapshot = read_chunk_record(&input[HEADER_BYTES..], RootMode::NamedFile, limits)
        .map_err(HostError::Record)?;
    Ok(StoredChunk {
        generation,
        snapshot,
    })
}

fn encode_envelope(
    snapshot: &ChunkSnapshot,
    generation: u64,
    limits: RecordLimits,
) -> Result<Vec<u8>, HostError> {
    let capacity = file_limit(limits)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(capacity)
        .map_err(|_| HostError::AllocationCapacity)?;
    output.resize(capacity, 0);
    let written = write_chunk_record(
        snapshot,
        RootMode::NamedFile,
        limits,
        &mut output[HEADER_BYTES..],
    )
    .map_err(HostError::Record)?;
    output[..5].copy_from_slice(MAGIC);
    output[5..HEADER_BYTES].copy_from_slice(&generation.to_be_bytes());
    output.truncate(HEADER_BYTES + written);
    Ok(output)
}

#[derive(Debug)]
pub struct HostStore {
    retain_marker: bool,
    root: PathBuf,
    limits: RecordLimits,
    maximum_file_bytes: usize,
    lock_path: PathBuf,
    lock: Option<File>,
}

impl HostStore {
    /// Retain this already-owned reconciliation fence on drop. No new receipt,
    /// I/O, retry or automatic recovery is performed; a later open must refuse.
    pub fn retain_reconciliation_marker(&mut self) {
        self.retain_marker = true;
    }
    /// Root and all ancestors must remain trusted and stable throughout use.
    /// This rejects a symlink root and requires an existing directory; it never
    /// creates directories or automatically removes stale locks or temporary files.
    pub fn open(root: &Path, limits: RecordLimits) -> Result<Self, HostError> {
        let maximum_file_bytes = file_limit(limits)?;
        maximum_file_bytes
            .checked_add(1)
            .ok_or(HostError::LimitsOverflow)?;
        let metadata =
            fs::symlink_metadata(root).map_err(|error| io_error(IoStage::RootMetadata, error))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(HostError::InvalidRoot);
        }
        let root =
            fs::canonicalize(root).map_err(|error| io_error(IoStage::RootCanonicalize, error))?;
        let lock_path = root.join(LOCK_NAME);
        let lock = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    HostError::AlreadyLocked
                } else {
                    io_error(IoStage::LockCreate, error)
                }
            })?;
        Ok(Self {
            retain_marker: false,
            root,
            limits,
            maximum_file_bytes,
            lock_path,
            lock: Some(lock),
        })
    }

    fn paths(&self, position: ChunkPos) -> (PathBuf, PathBuf) {
        // The entire filename is generated from signed i32 decimal values.
        let name = format!("chunk_{}_{}.ilcf", position.x, position.z);
        (self.root.join(&name), self.root.join(format!("{name}.tmp")))
    }

    /// Bounded validated read; corruption is returned and is never repaired.
    pub fn read(&self, position: ChunkPos) -> Result<Option<StoredChunk>, HostError> {
        let (target, _) = self.paths(position);
        let metadata = match fs::symlink_metadata(&target) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(io_error(IoStage::TargetMetadata, error)),
        };
        self.check_file(&metadata)?;
        let mut file = File::open(&target).map_err(|error| io_error(IoStage::TargetOpen, error))?;
        let opened = file
            .metadata()
            .map_err(|error| io_error(IoStage::OpenedMetadata, error))?;
        self.check_file(&opened)?;
        let bound = self
            .maximum_file_bytes
            .checked_add(1)
            .ok_or(HostError::LimitsOverflow)?;
        let mut input = Vec::new();
        input
            .try_reserve_exact(bound)
            .map_err(|_| HostError::AllocationCapacity)?;
        input.resize(bound, 0);
        let mut used = 0;
        while used < bound {
            match file.read(&mut input[used..]) {
                Ok(0) => break,
                Ok(read) => used += read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(io_error(IoStage::TargetRead, error)),
            }
        }
        if used > self.maximum_file_bytes {
            return Err(HostError::FileLimit);
        }
        input.truncate(used);
        let stored = decode_envelope(&input, self.limits)?;
        if stored.snapshot.position != position {
            return Err(HostError::CoordinateMismatch);
        }
        Ok(Some(stored))
    }

    fn check_file(&self, metadata: &fs::Metadata) -> Result<(), HostError> {
        check_file_bound(metadata, self.maximum_file_bytes)
    }

    fn actor_limits(&self, mut limits: ActorRecordLimits) -> ActorRecordLimits {
        limits.maximum_bytes = limits.maximum_bytes.min(self.limits.maximum_bytes);
        limits
    }

    /// Fixed actor namespace, bounded by the tighter actor/host body byte cap.
    pub fn read_actors(
        &self,
        limits: ActorRecordLimits,
    ) -> Result<Option<StoredActors>, HostActorError> {
        let limits = self.actor_limits(limits);
        let maximum = actor_file_limit(limits)?;
        let bound = maximum.checked_add(1).ok_or(HostError::LimitsOverflow)?;
        let target = self.root.join("actors.ilaf");
        let metadata = match fs::symlink_metadata(&target) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(io_error(IoStage::TargetMetadata, error).into()),
        };
        check_file_bound(&metadata, maximum)?;
        let mut file = File::open(&target).map_err(|error| io_error(IoStage::TargetOpen, error))?;
        let opened = file
            .metadata()
            .map_err(|error| io_error(IoStage::OpenedMetadata, error))?;
        check_file_bound(&opened, maximum)?;
        let mut input = Vec::new();
        input
            .try_reserve_exact(bound)
            .map_err(|_| HostError::AllocationCapacity)?;
        input.resize(bound, 0);
        let mut used = 0;
        while used < bound {
            match file.read(&mut input[used..]) {
                Ok(0) => break,
                Ok(read) => used += read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(io_error(IoStage::TargetRead, error).into()),
            }
        }
        if used > maximum {
            return Err(HostError::FileLimit.into());
        }
        input.truncate(used);
        Ok(Some(decode_actor_envelope(&input, limits)?))
    }

    /// Independent actor-record commit; not atomic with any chunk commit.
    pub fn commit_actors(
        &mut self,
        record: &ActorRecord,
        expected_generation: Option<u64>,
        limits: ActorRecordLimits,
    ) -> Result<CommitReport, HostActorError> {
        let limits = self.actor_limits(limits);
        let existing = self.read_actors(limits)?;
        let actual = existing.as_ref().map(|stored| stored.generation);
        if expected_generation != actual {
            return Err(HostError::GenerationConflict {
                expected: expected_generation,
                actual,
            }
            .into());
        }
        let generation = actual
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(HostError::GenerationOverflow)?;
        let body = encode_actor_record(record, limits)?;
        let size = HEADER_BYTES
            .checked_add(body.len())
            .ok_or(HostError::LimitsOverflow)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(size)
            .map_err(|_| HostError::AllocationCapacity)?;
        output.extend_from_slice(ACTOR_MAGIC);
        output.extend_from_slice(&generation.to_be_bytes());
        output.extend_from_slice(&body);
        let target = self.root.join("actors.ilaf");
        let temporary = self.root.join("actors.ilaf.tmp");
        Ok(self.replace_record(&target, &temporary, &output, generation)?)
    }

    /// Compare against a reread validated generation, then replace via same-root
    /// rename. None means the target must be absent. Errors before invoking rename
    /// preserve the target. A rename error requires inspection/reconciliation on
    /// unusual filesystems; an acknowledged rename always returns a commit report.
    pub fn commit(
        &mut self,
        snapshot: &ChunkSnapshot,
        expected: Option<u64>,
    ) -> Result<CommitReport, HostError> {
        let existing = self.read(snapshot.position)?;
        let actual = existing.as_ref().map(|stored| stored.generation);
        if expected != actual {
            return Err(HostError::GenerationConflict { expected, actual });
        }
        let generation = actual
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(HostError::GenerationOverflow)?;
        let output = encode_envelope(snapshot, generation, self.limits)?;
        let (target, temporary) = self.paths(snapshot.position);
        self.replace_record(&target, &temporary, &output, generation)
    }

    /// Owned temporary data is retained on failure for explicit recovery inspection.
    fn replace_record(
        &self,
        target: &Path,
        temporary: &Path,
        output: &[u8],
        generation: u64,
    ) -> Result<CommitReport, HostError> {
        match fs::symlink_metadata(temporary) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                return Err(HostError::UnsafePath);
            }
            Ok(_) => return Err(HostError::TempExists),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error(IoStage::TempMetadata, error)),
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(temporary)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    HostError::TempExists
                } else {
                    io_error(IoStage::TempCreate, error)
                }
            })?;
        let written = (|| {
            file.write_all(output)
                .map_err(|error| io_error(IoStage::TempWrite, error))?;
            file.flush()
                .map_err(|error| io_error(IoStage::TempFlush, error))?;
            file.sync_all()
                .map_err(|error| io_error(IoStage::TempSync, error))?;
            Ok::<(), HostError>(())
        })();
        drop(file); // Close before rename, including on Windows sharing-sensitive paths.
        written?;
        if let Err(error) = fs::rename(temporary, target) {
            return Err(io_error(IoStage::TargetRename, error));
        }
        // Commit point passed: never turn directory sync uncertainty into failure.
        Ok(CommitReport {
            generation,
            durability: directory_durability(&self.root),
        })
    }
}

fn check_file_bound(metadata: &fs::Metadata, maximum_file_bytes: usize) -> Result<(), HostError> {
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(HostError::UnsafePath);
    }
    let maximum = u64::try_from(maximum_file_bytes).map_err(|_| HostError::LimitsOverflow)?;
    if metadata.len() > maximum {
        return Err(HostError::FileLimit);
    }
    Ok(())
}

#[cfg(unix)]
pub(super) fn directory_durability(root: &Path) -> Durability {
    match File::open(root).and_then(|directory| directory.sync_all()) {
        Ok(()) => Durability::FileAndDirectorySynced,
        Err(_) => Durability::DirectoryUnconfirmed,
    }
}
#[cfg(not(unix))]
pub(super) fn directory_durability(_root: &Path) -> Durability {
    Durability::DirectoryUnconfirmed
}

impl Drop for HostStore {
    fn drop(&mut self) {
        drop(self.lock.take());
        if !self.retain_marker {
            let _ = fs::remove_file(&self.lock_path);
        }
    }
}
