//! Bounded persistence under an existing trusted directory; cooperating writers only.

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
    root: PathBuf,
    limits: RecordLimits,
    maximum_file_bytes: usize,
    lock_path: PathBuf,
    lock: Option<File>,
}

impl HostStore {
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
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(HostError::UnsafePath);
        }
        let maximum =
            u64::try_from(self.maximum_file_bytes).map_err(|_| HostError::LimitsOverflow)?;
        if metadata.len() > maximum {
            return Err(HostError::FileLimit);
        }
        Ok(())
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
        match fs::symlink_metadata(&temporary) {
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
            .open(&temporary)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    HostError::TempExists
                } else {
                    io_error(IoStage::TempCreate, error)
                }
            })?;
        let written = (|| {
            file.write_all(&output)
                .map_err(|error| io_error(IoStage::TempWrite, error))?;
            file.flush()
                .map_err(|error| io_error(IoStage::TempFlush, error))?;
            file.sync_all()
                .map_err(|error| io_error(IoStage::TempSync, error))?;
            Ok::<(), HostError>(())
        })();
        drop(file); // Close before rename, including on Windows sharing-sensitive paths.
        if let Err(error) = written {
            let _ = fs::remove_file(&temporary); // Only this operation's newly created file.
            return Err(error);
        }
        if let Err(error) = fs::rename(&temporary, &target) {
            let _ = fs::remove_file(&temporary);
            return Err(io_error(IoStage::TargetRename, error));
        }
        // Commit point passed: never turn directory sync uncertainty into failure.
        Ok(CommitReport {
            generation,
            durability: directory_durability(&self.root),
        })
    }
}

#[cfg(unix)]
fn directory_durability(root: &Path) -> Durability {
    match File::open(root).and_then(|directory| directory.sync_all()) {
        Ok(()) => Durability::FileAndDirectorySynced,
        Err(_) => Durability::DirectoryUnconfirmed,
    }
}
#[cfg(not(unix))]
fn directory_durability(_root: &Path) -> Durability {
    Durability::DirectoryUnconfirmed
}

impl Drop for HostStore {
    fn drop(&mut self) {
        drop(self.lock.take());
        let _ = fs::remove_file(&self.lock_path);
    }
}
