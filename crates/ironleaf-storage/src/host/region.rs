//! Atomic single-region checkpoint host persistence (`region.ilrg`).
//! Enforces strict root validation, non-blocking exclusive writer locking,
//! orphaned temp cleanup, fail-closed corruption handling, and atomic rename.

pub use super::async_region::{AsyncRegionError, AsyncRegionStatus, AsyncRegionWriter};
use crate::region_checkpoint::{
    MAX_REGION_CHECKPOINT_BYTES, RegionCheckpointError, RegionCheckpointV1, RegionCheckpointV2,
    RegionCheckpointV3, decode_region_checkpoint, decode_region_checkpoint_v2_or_upgrade,
    decode_region_checkpoint_v3, decode_region_checkpoint_v3_or_upgrade, encode_region_checkpoint,
    encode_region_checkpoint_v2, encode_region_checkpoint_v3,
};
use ironleaf_model::BlockState;
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

const LOCK_FILENAME: &str = ".ironleaf-region-writer.lock";
const TARGET_FILENAME: &str = "region.ilrg";
const TEMP_FILENAME: &str = "region.ilrg.tmp";
const SAFETY_FILENAME: &str = "region.ilrg.safety";
const RECOVERY_RECEIPT: &str = ".ironleaf-animal-recovery";
const HEADER_BYTES: usize = 21;
const MAX_REGION_FILE_BYTES: usize = MAX_REGION_CHECKPOINT_BYTES + HEADER_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionIoStage {
    RootMetadata,
    RootParentMetadata,
    RootParentCanonicalize,
    RootCreate,
    RootCanonicalize,
    LockMetadata,
    LockOpen,
    LockAcquire,
    TempMetadata,
    TempRemove,
    TempCreate,
    TempWrite,
    TempFlush,
    TempSync,
    TargetMetadata,
    TargetOpen,
    TargetOpenedMetadata,
    TargetRead,
    TargetRename,
    TargetDirectorySync,
    SafetyPublish,
    SafetySync,
    RecoveryPublish,
    RecoverySync,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyCopy {
    Created(u64),
    Retained(u64),
}

#[derive(Debug)]
pub enum RegionStoreError {
    Io {
        stage: RegionIoStage,
        error: io::Error,
    },
    InvalidRoot,
    UnsafePath,
    AlreadyLocked,
    TempExists,
    SafetyVerificationFailed,
    GenerationOverflow,
    GenerationConflict {
        expected: u64,
        actual: u64,
    },
    AllocationCapacity,
    Codec(RegionCheckpointError),
    Corrupt(RegionCheckpointError),
}

impl From<RegionCheckpointError> for RegionStoreError {
    fn from(error: RegionCheckpointError) -> Self {
        Self::Codec(error)
    }
}

fn io_err(stage: RegionIoStage, error: io::Error) -> RegionStoreError {
    RegionStoreError::Io { stage, error }
}

fn is_pumpkin_bytes(segment: &[u8]) -> bool {
    segment.eq_ignore_ascii_case(b"pumpkin")
}

fn has_dot_or_pumpkin_encoded_bytes(path: &Path) -> (bool, bool) {
    let mut has_dot = false;
    let mut has_pumpkin = false;
    for segment in path
        .as_os_str()
        .as_encoded_bytes()
        .split(|&byte| byte == b'/' || byte == b'\\')
    {
        if segment == b"." || segment == b".." {
            has_dot = true;
        }
        if is_pumpkin_bytes(segment) {
            has_pumpkin = true;
        }
    }
    (has_dot, has_pumpkin)
}

fn has_pumpkin_component(path: &Path) -> bool {
    let (_, bytes_pumpkin) = has_dot_or_pumpkin_encoded_bytes(path);
    if bytes_pumpkin {
        return true;
    }
    path.components().any(|component| match component {
        Component::Normal(part) => part
            .to_str()
            .is_some_and(|text| text.eq_ignore_ascii_case("pumpkin")),
        _ => false,
    })
}

fn validate_lexical_root(root: &Path) -> Result<(), RegionStoreError> {
    let (bytes_dot, bytes_pumpkin) = has_dot_or_pumpkin_encoded_bytes(root);
    if bytes_dot || bytes_pumpkin {
        return Err(RegionStoreError::UnsafePath);
    }
    if root
        .components()
        .any(|component| matches!(component, Component::CurDir | Component::ParentDir))
    {
        return Err(RegionStoreError::UnsafePath);
    }
    if has_pumpkin_component(root) {
        return Err(RegionStoreError::UnsafePath);
    }
    if !root.is_absolute() {
        return Err(RegionStoreError::InvalidRoot);
    }
    Ok(())
}

fn verify_regular_non_symlink(
    metadata: &fs::Metadata,
    check_nlink: bool,
) -> Result<(), RegionStoreError> {
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(RegionStoreError::UnsafePath);
    }
    #[cfg(unix)]
    if check_nlink {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return Err(RegionStoreError::UnsafePath);
        }
    }
    #[cfg(not(unix))]
    let _ = check_nlink;
    Ok(())
}

fn read_bounded_region_file(target_path: &Path) -> Result<Option<Vec<u8>>, RegionStoreError> {
    let metadata = match fs::symlink_metadata(target_path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_err(RegionIoStage::TargetMetadata, error)),
    };
    verify_regular_non_symlink(&metadata, true)?;
    if metadata.len() > MAX_REGION_FILE_BYTES as u64 {
        return Err(RegionStoreError::Corrupt(RegionCheckpointError::ByteLimit));
    }

    let mut file =
        File::open(target_path).map_err(|error| io_err(RegionIoStage::TargetOpen, error))?;
    let opened = file
        .metadata()
        .map_err(|error| io_err(RegionIoStage::TargetOpenedMetadata, error))?;
    verify_regular_non_symlink(&opened, true)?;
    if opened.len() > MAX_REGION_FILE_BYTES as u64 {
        return Err(RegionStoreError::Corrupt(RegionCheckpointError::ByteLimit));
    }

    let initial_cap = usize::try_from(opened.len())
        .unwrap_or(MAX_REGION_FILE_BYTES)
        .min(MAX_REGION_FILE_BYTES);
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(initial_cap)
        .map_err(|_| RegionStoreError::AllocationCapacity)?;

    let mut buf = [0u8; 8192];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => {
                if bytes.len().saturating_add(read) > MAX_REGION_FILE_BYTES {
                    return Err(RegionStoreError::Corrupt(RegionCheckpointError::ByteLimit));
                }
                bytes.extend_from_slice(&buf[..read]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(io_err(RegionIoStage::TargetRead, error)),
        }
    }
    Ok(Some(bytes))
}

#[derive(Debug)]
pub struct RegionStore {
    root: PathBuf,
    _lock: File,
    current_generation: u64,
    pub(super) committed_bytes: usize,
}

impl RegionStore {
    fn open_locked_and_read_bytes(
        root: &Path,
    ) -> Result<(PathBuf, File, Option<Vec<u8>>), RegionStoreError> {
        validate_lexical_root(root)?;

        match fs::symlink_metadata(root) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(RegionStoreError::InvalidRoot);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let parent = root.parent().ok_or(RegionStoreError::InvalidRoot)?;
                if has_pumpkin_component(parent) {
                    return Err(RegionStoreError::UnsafePath);
                }
                let parent_meta = fs::symlink_metadata(parent)
                    .map_err(|err| io_err(RegionIoStage::RootParentMetadata, err))?;
                if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
                    return Err(RegionStoreError::InvalidRoot);
                }
                let canonical_parent = fs::canonicalize(parent)
                    .map_err(|err| io_err(RegionIoStage::RootParentCanonicalize, err))?;
                if has_pumpkin_component(&canonical_parent) {
                    return Err(RegionStoreError::UnsafePath);
                }
                match fs::create_dir(root) {
                    Ok(()) => {}
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                        let meta = fs::symlink_metadata(root)
                            .map_err(|e| io_err(RegionIoStage::RootMetadata, e))?;
                        if meta.file_type().is_symlink() || !meta.is_dir() {
                            return Err(RegionStoreError::InvalidRoot);
                        }
                    }
                    Err(err) => return Err(io_err(RegionIoStage::RootCreate, err)),
                }
            }
            Err(error) => return Err(io_err(RegionIoStage::RootMetadata, error)),
        }

        let post_meta = fs::symlink_metadata(root)
            .map_err(|error| io_err(RegionIoStage::RootMetadata, error))?;
        if post_meta.file_type().is_symlink() || !post_meta.is_dir() {
            return Err(RegionStoreError::InvalidRoot);
        }
        let canonical_root = fs::canonicalize(root)
            .map_err(|error| io_err(RegionIoStage::RootCanonicalize, error))?;
        if has_pumpkin_component(&canonical_root) {
            return Err(RegionStoreError::UnsafePath);
        }

        let lock_path = canonical_root.join(LOCK_FILENAME);
        if let Ok(lock_meta) = fs::symlink_metadata(&lock_path) {
            verify_regular_non_symlink(&lock_meta, false)?;
        }
        let lock_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|error| io_err(RegionIoStage::LockOpen, error))?;
        let lock_meta = fs::symlink_metadata(&lock_path)
            .map_err(|error| io_err(RegionIoStage::LockMetadata, error))?;
        verify_regular_non_symlink(&lock_meta, false)?;
        #[allow(clippy::incompatible_msrv)]
        match lock_file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(RegionStoreError::AlreadyLocked),
            Err(TryLockError::Error(error)) => {
                return Err(io_err(RegionIoStage::LockAcquire, error));
            }
        }

        let temp_path = canonical_root.join(TEMP_FILENAME);
        match fs::symlink_metadata(&temp_path) {
            Ok(temp_meta) => {
                verify_regular_non_symlink(&temp_meta, false)?;
                fs::remove_file(&temp_path)
                    .map_err(|error| io_err(RegionIoStage::TempRemove, error))?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_err(RegionIoStage::TempMetadata, error)),
        }

        let target_path = canonical_root.join(TARGET_FILENAME);
        let bytes = read_bounded_region_file(&target_path)?;
        Ok((canonical_root, lock_file, bytes))
    }

    pub fn open_or_init(
        root: &Path,
    ) -> Result<(Self, Option<RegionCheckpointV1>), RegionStoreError> {
        let (canonical_root, lock_file, maybe_bytes) = Self::open_locked_and_read_bytes(root)?;
        let Some(bytes) = maybe_bytes else {
            return Ok((
                Self {
                    root: canonical_root,
                    _lock: lock_file,
                    current_generation: 0,
                    committed_bytes: 0,
                },
                None,
            ));
        };

        let checkpoint = decode_region_checkpoint(&bytes).map_err(RegionStoreError::Corrupt)?;
        let current_generation = checkpoint.generation;
        Ok((
            Self {
                root: canonical_root,
                _lock: lock_file,
                current_generation,
                committed_bytes: bytes.len(),
            },
            Some(checkpoint),
        ))
    }

    /// Open `root` and decode `ILRG\x02` directly, or losslessly upgrade
    /// an existing `ILRG\x01` file into [`RegionCheckpointV2`].
    pub fn load_v2_or_upgrade(
        root: &Path,
    ) -> Result<(Self, Option<RegionCheckpointV2>), RegionStoreError> {
        let (canonical_root, lock_file, maybe_bytes) = Self::open_locked_and_read_bytes(root)?;
        let Some(bytes) = maybe_bytes else {
            return Ok((
                Self {
                    root: canonical_root,
                    _lock: lock_file,
                    current_generation: 0,
                    committed_bytes: 0,
                },
                None,
            ));
        };

        let checkpoint =
            decode_region_checkpoint_v2_or_upgrade(&bytes).map_err(RegionStoreError::Corrupt)?;
        let current_generation = checkpoint.generation;
        Ok((
            Self {
                root: canonical_root,
                _lock: lock_file,
                current_generation,
                committed_bytes: bytes.len(),
            },
            Some(checkpoint),
        ))
    }

    /// Open `root` and decode `ILRG\x03` directly, or losslessly upgrade
    /// an existing `ILRG\x01` / `ILRG\x02` file into [`RegionCheckpointV3`].
    pub fn load_v3_or_upgrade(
        root: &Path,
        remap_block: impl Fn(BlockState) -> u32,
        remap_item: impl Fn(u32) -> u32,
    ) -> Result<(Self, Option<RegionCheckpointV3>), RegionStoreError> {
        let (canonical_root, lock_file, maybe_bytes) = Self::open_locked_and_read_bytes(root)?;
        let Some(bytes) = maybe_bytes else {
            return Ok((
                Self {
                    root: canonical_root,
                    _lock: lock_file,
                    current_generation: 0,
                    committed_bytes: 0,
                },
                None,
            ));
        };

        let checkpoint = decode_region_checkpoint_v3_or_upgrade(&bytes, remap_block, remap_item)
            .map_err(RegionStoreError::Corrupt)?;
        let current_generation = checkpoint.generation;
        Ok((
            Self {
                root: canonical_root,
                _lock: lock_file,
                current_generation,
                committed_bytes: bytes.len(),
            },
            Some(checkpoint),
        ))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn current_generation(&self) -> u64 {
        self.current_generation
    }

    pub fn next_generation(&self) -> Result<u64, RegionStoreError> {
        self.current_generation
            .checked_add(1)
            .ok_or(RegionStoreError::GenerationOverflow)
    }

    pub fn commit(&mut self, checkpoint: &RegionCheckpointV1) -> Result<u64, RegionStoreError> {
        let expected = self.next_generation()?;
        if checkpoint.generation != expected {
            return Err(RegionStoreError::GenerationConflict {
                expected,
                actual: checkpoint.generation,
            });
        }
        let encoded = encode_region_checkpoint(checkpoint)?;
        self.commit_encoded_bytes(checkpoint.generation, &encoded)
    }

    /// Commit a strictly newer checkpoint (`generation >= current_generation + 1`),
    /// allowing coalesced asynchronous snapshots to skip intermediate generations
    /// while preserving strict monotonicity.
    pub fn commit_monotonic(
        &mut self,
        checkpoint: &RegionCheckpointV1,
    ) -> Result<u64, RegionStoreError> {
        let minimum_expected = self.next_generation()?;
        if checkpoint.generation < minimum_expected {
            return Err(RegionStoreError::GenerationConflict {
                expected: minimum_expected,
                actual: checkpoint.generation,
            });
        }
        let encoded = encode_region_checkpoint(checkpoint)?;
        self.commit_encoded_bytes(checkpoint.generation, &encoded)
    }

    pub fn commit_v2(&mut self, checkpoint: &RegionCheckpointV2) -> Result<u64, RegionStoreError> {
        let expected = self.next_generation()?;
        if checkpoint.generation != expected {
            return Err(RegionStoreError::GenerationConflict {
                expected,
                actual: checkpoint.generation,
            });
        }
        let encoded = encode_region_checkpoint_v2(checkpoint)?;
        self.commit_encoded_bytes(checkpoint.generation, &encoded)
    }

    pub fn commit_v2_monotonic(
        &mut self,
        checkpoint: &RegionCheckpointV2,
    ) -> Result<u64, RegionStoreError> {
        let minimum_expected = self.next_generation()?;
        if checkpoint.generation < minimum_expected {
            return Err(RegionStoreError::GenerationConflict {
                expected: minimum_expected,
                actual: checkpoint.generation,
            });
        }
        let encoded = encode_region_checkpoint_v2(checkpoint)?;
        self.commit_encoded_bytes(checkpoint.generation, &encoded)
    }

    pub fn commit_v3(&mut self, checkpoint: &RegionCheckpointV3) -> Result<u64, RegionStoreError> {
        let expected = self.next_generation()?;
        if checkpoint.generation != expected {
            return Err(RegionStoreError::GenerationConflict {
                expected,
                actual: checkpoint.generation,
            });
        }
        let encoded = encode_region_checkpoint_v3(checkpoint)?;
        self.commit_encoded_bytes(checkpoint.generation, &encoded)
    }

    pub fn commit_v3_monotonic(
        &mut self,
        checkpoint: &RegionCheckpointV3,
    ) -> Result<u64, RegionStoreError> {
        let minimum_expected = self.next_generation()?;
        if checkpoint.generation < minimum_expected {
            return Err(RegionStoreError::GenerationConflict {
                expected: minimum_expected,
                actual: checkpoint.generation,
            });
        }
        let encoded = encode_region_checkpoint_v3(checkpoint)?;
        self.commit_encoded_bytes(checkpoint.generation, &encoded)
    }

    /// Keep one independent pre-play snapshot, never an alias of the active
    /// save. Caller holds the exclusive region lock. The reserved temp name
    /// is cleaned up on restart even if publication was interrupted.
    pub fn preserve_checkpoint_once(&self) -> Result<SafetyCopy, RegionStoreError> {
        let safety = self.root.join(SAFETY_FILENAME);
        if let Some(bytes) = read_bounded_region_file(&safety)? {
            let generation = crate::region_checkpoint::verified_generation(&bytes)
                .map_err(RegionStoreError::Corrupt)?;
            return Ok(SafetyCopy::Retained(generation));
        }
        let original = read_bounded_region_file(&self.root.join(TARGET_FILENAME))?
            .ok_or(RegionStoreError::SafetyVerificationFailed)?;
        let generation = crate::region_checkpoint::verified_generation(&original)
            .map_err(RegionStoreError::Corrupt)?;
        if generation != self.current_generation {
            return Err(RegionStoreError::GenerationConflict {
                expected: self.current_generation,
                actual: generation,
            });
        }

        let temp = self.write_synced_temp(&original)?;
        if read_bounded_region_file(&temp)?.as_ref() != Some(&original) {
            return Err(RegionStoreError::SafetyVerificationFailed);
        }
        // Atomic create-if-absent. Only the independent temp inode is linked.
        // A concurrent file or symlink at the destination is never replaced.
        fs::hard_link(&temp, &safety)
            .map_err(|error| io_err(RegionIoStage::SafetyPublish, error))?;
        fs::remove_file(&temp).map_err(|error| io_err(RegionIoStage::TempRemove, error))?;
        #[cfg(unix)]
        File::open(&self.root)
            .and_then(|dir| dir.sync_all())
            .map_err(|error| io_err(RegionIoStage::SafetySync, error))?;
        if read_bounded_region_file(&safety)?.as_ref() != Some(&original) {
            return Err(RegionStoreError::SafetyVerificationFailed);
        }
        Ok(SafetyCopy::Created(generation))
    }

    /// A recovery request names one existing, strictly older V3 copy.
    /// Never follow links or use a stale request on a replacement world.
    pub fn animal_recovery_source(
        &self,
        generation: u64,
    ) -> Result<Option<RegionCheckpointV3>, RegionStoreError> {
        if generation == 0 || generation >= self.current_generation {
            return Ok(None);
        }
        match fs::symlink_metadata(self.root.join(RECOVERY_RECEIPT)) {
            Ok(meta) => {
                verify_regular_non_symlink(&meta, false)?;
                return Ok(None);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err(RegionIoStage::TargetMetadata, e)),
        }
        let Some(bytes) = read_bounded_region_file(&self.root.join(SAFETY_FILENAME))? else {
            return Ok(None);
        };
        let source = decode_region_checkpoint_v3(&bytes).map_err(RegionStoreError::Corrupt)?;
        Ok((source.generation == generation).then_some(source))
    }

    /// Verify the active snapshot, then fence this one-shot operation before
    /// the atomic replacement. A crash in between leaves the active save
    /// intact and requires inspection, never a second automatic recovery.
    pub fn commit_animal_recovery(
        &mut self,
        source_generation: u64,
        original: &RegionCheckpointV3,
        updated: &RegionCheckpointV3,
    ) -> Result<(), RegionStoreError> {
        if original.generation != self.current_generation
            || updated.generation != self.next_generation()?
            || self
                .animal_recovery_source(source_generation)?
                .is_none_or(|s| s.seed != original.seed)
            || read_bounded_region_file(&self.root.join(TARGET_FILENAME))?
                != Some(encode_region_checkpoint_v3(original)?)
        {
            return Err(RegionStoreError::SafetyVerificationFailed);
        }
        // No existing record may vanish. For an animal still stalled on
        // disk only the landing position and motion fields may change.
        let mut check = updated.clone();
        check.generation = original.generation;
        for (before, after) in original.dimensions.iter().zip(&mut check.dimensions) {
            if before.dimension_key == ironleaf_model::DimensionId::Overworld.as_str() {
                after.entities.truncate(before.entities.len());
                for (old, new) in before.entities.iter().zip(&mut after.entities) {
                    if old != new {
                        new.position = old.position;
                        new.velocity = old.velocity;
                        if let (Some(a), Some(b)) = (&old.instance, &mut new.instance) {
                            b.on_ground = a.on_ground;
                            b.horizontal_collision = a.horizontal_collision;
                            b.vertical_collision = a.vertical_collision;
                            b.fall_distance = a.fall_distance;
                        }
                    }
                }
            }
        }
        if check != *original {
            return Err(RegionStoreError::SafetyVerificationFailed);
        }
        let encoded = encode_region_checkpoint_v3(updated)?;
        if decode_region_checkpoint_v3(&encoded)? != *updated {
            return Err(RegionStoreError::SafetyVerificationFailed);
        }
        let receipt = format!("source={source_generation} target={}\n", updated.generation);
        let temp = self.write_synced_temp(receipt.as_bytes())?;
        fs::hard_link(&temp, self.root.join(RECOVERY_RECEIPT))
            .map_err(|error| io_err(RegionIoStage::RecoveryPublish, error))?;
        fs::remove_file(&temp).map_err(|error| io_err(RegionIoStage::TempRemove, error))?;
        #[cfg(unix)]
        File::open(&self.root)
            .and_then(|dir| dir.sync_all())
            .map_err(|error| io_err(RegionIoStage::RecoverySync, error))?;
        self.commit_encoded_bytes(updated.generation, &encoded)?;
        if read_bounded_region_file(&self.root.join(TARGET_FILENAME))? != Some(encoded) {
            return Err(RegionStoreError::SafetyVerificationFailed);
        }
        Ok(())
    }

    fn write_synced_temp(&self, encoded: &[u8]) -> Result<PathBuf, RegionStoreError> {
        let temp_path = self.root.join(TEMP_FILENAME);
        match fs::symlink_metadata(&temp_path) {
            Ok(meta) => {
                verify_regular_non_symlink(&meta, false)?;
                return Err(RegionStoreError::TempExists);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_err(RegionIoStage::TempMetadata, error)),
        }

        let mut options = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    RegionStoreError::TempExists
                } else {
                    io_err(RegionIoStage::TempCreate, error)
                }
            })?;
        let write_result = (|| {
            file.write_all(encoded)
                .map_err(|error| io_err(RegionIoStage::TempWrite, error))?;
            file.flush()
                .map_err(|error| io_err(RegionIoStage::TempFlush, error))?;
            file.sync_all()
                .map_err(|error| io_err(RegionIoStage::TempSync, error))?;
            Ok::<(), RegionStoreError>(())
        })();
        drop(file);
        write_result?;
        Ok(temp_path)
    }

    fn commit_encoded_bytes(
        &mut self,
        generation: u64,
        encoded: &[u8],
    ) -> Result<u64, RegionStoreError> {
        let temp_path = self.write_synced_temp(encoded)?;
        let target_path = self.root.join(TARGET_FILENAME);
        fs::rename(&temp_path, &target_path)
            .map_err(|error| io_err(RegionIoStage::TargetRename, error))?;
        // The rename is already visible. Never roll it back or reuse its
        // generation if the directory sync fails. Report uncertainty to the
        // Railway worker so the supervisor cannot acknowledge a clean stop.
        self.current_generation = generation;
        self.committed_bytes = encoded.len();
        #[cfg(unix)]
        File::open(&self.root)
            .and_then(|dir| dir.sync_all())
            .map_err(|error| io_err(RegionIoStage::TargetDirectorySync, error))?;
        Ok(generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actors::{StoredStack, StoredToolWear};
    use crate::region_checkpoint::{
        REGION_INVENTORY_SLOTS, StoredRegionGround, StoredRegionGroundItem, StoredRegionLedger,
        StoredRegionMotion,
    };
    use ironleaf_model::{BlockPos, BlockState, ChunkPos};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Result<Self, String> {
            let parent = fs::canonicalize(std::env::temp_dir()).map_err(|e| e.to_string())?;
            for _ in 0..32 {
                let candidate = parent.join(format!(
                    "ironleaf-region-test-{label}-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&candidate) {
                    Ok(()) => return Ok(Self(candidate)),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.to_string()),
                }
            }
            Err("exhausted unique temp directory attempts".into())
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample_checkpoint(generation: u64) -> RegionCheckpointV1 {
        let mut slots = [None; REGION_INVENTORY_SLOTS];
        slots[0] = Some(StoredStack {
            item: 100,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 2,
                maximum: 32,
            }),
        });
        RegionCheckpointV1 {
            generation,
            seed: 42,
            center: ChunkPos { x: 0, z: 0 },
            world_revision: generation * 10,
            player_uuid: [7u8; 16],
            actor_position: BlockPos { x: 1, y: 64, z: 2 },
            selected_slot: 0,
            rotation: [90.0, -15.0],
            motion: Some(StoredRegionMotion {
                position: [1.5, 64.0, 2.5],
                vertical_velocity: 0.0,
                grounded: true,
                jump_held: false,
                jump_delay: 0,
                crouching: false,
                sprinting: false,
                jump_requested: false,
            }),
            inventory_max_count: 64,
            slots,
            cursor: None,
            ground: StoredRegionGround {
                revision: generation,
                tick: 120,
                next_id: 2,
                entries: vec![StoredRegionGroundItem {
                    id: 1,
                    position: BlockPos { x: 3, y: 64, z: 4 },
                    stack: StoredStack {
                        item: 55,
                        count: 1,
                        wear: None,
                    },
                    available_at: 130,
                }],
            },
            ledger: StoredRegionLedger {
                material_state: 5,
                resource_item: 55,
                resource_stack_limit: 64,
                tool_item: 100,
                tool_durability: 32,
                revision: generation,
                material_budget: 20,
                destroyed_material: 1,
                tool_budget: 32,
                spent_wear: 2,
                broken_tools: 0,
                issued_wear: 32,
                broken_wear: 0,
            },
            block_deltas: vec![(BlockPos { x: 0, y: 64, z: 0 }, BlockState(0))],
        }
    }

    #[test]
    fn rejects_relative_dot_and_pumpkin_paths() -> Result<(), String> {
        assert!(matches!(
            RegionStore::open_or_init(Path::new("relative/world")),
            Err(RegionStoreError::InvalidRoot)
        ));
        let dir = TempDir::new("paths")?;
        let dot_path = PathBuf::from(format!("{}/./sub", dir.0.display()));
        assert!(matches!(
            RegionStore::open_or_init(&dot_path),
            Err(RegionStoreError::UnsafePath)
        ));
        let parent_path = PathBuf::from(format!("{}/../sub", dir.0.display()));
        assert!(matches!(
            RegionStore::open_or_init(&parent_path),
            Err(RegionStoreError::UnsafePath)
        ));
        assert!(matches!(
            RegionStore::open_or_init(Path::new("/pumpkin")),
            Err(RegionStoreError::UnsafePath)
        ));
        assert!(matches!(
            RegionStore::open_or_init(Path::new("/pumpkin/plains")),
            Err(RegionStoreError::UnsafePath)
        ));
        assert!(matches!(
            RegionStore::open_or_init(&dir.0.join("Pumpkin").join("plains")),
            Err(RegionStoreError::UnsafePath)
        ));
        Ok(())
    }

    #[test]
    fn open_commit_reopen_roundtrip_and_single_level_create() -> Result<(), String> {
        let base = TempDir::new("roundtrip")?;
        let root = base.0.join("region-save");
        let (mut store, loaded) = RegionStore::open_or_init(&root).map_err(|e| format!("{e:?}"))?;
        assert!(loaded.is_none());
        assert_eq!(store.current_generation(), 0);
        assert_eq!(store.next_generation().map_err(|e| format!("{e:?}"))?, 1);

        let cp1 = sample_checkpoint(1);
        assert_eq!(store.commit(&cp1).map_err(|e| format!("{e:?}"))?, 1);
        assert_eq!(store.current_generation(), 1);
        assert!(matches!(
            store.commit(&cp1),
            Err(RegionStoreError::GenerationConflict {
                expected: 2,
                actual: 1
            })
        ));
        let cp2 = sample_checkpoint(2);
        assert_eq!(store.commit(&cp2).map_err(|e| format!("{e:?}"))?, 2);
        drop(store);

        let (reopened, loaded) = RegionStore::open_or_init(&root).map_err(|e| format!("{e:?}"))?;
        assert_eq!(reopened.current_generation(), 2);
        assert_eq!(loaded.as_ref(), Some(&cp2));
        Ok(())
    }

    #[test]
    fn safety_copy_keeps_original_bytes_across_commits_and_reopens() -> Result<(), String> {
        let dir = TempDir::new("safety-once")?;
        let show = |e| format!("{e:?}");
        let active = dir.0.join(TARGET_FILENAME);
        let safety = dir.0.join(SAFETY_FILENAME);
        let (mut store, _) = RegionStore::open_or_init(&dir.0).map_err(show)?;
        assert!(store.preserve_checkpoint_once().is_err());
        assert!(!safety.exists());
        let first = sample_checkpoint(1);
        store.commit(&first).map_err(show)?;
        let bytes = fs::read(&active).map_err(|e| e.to_string())?;
        assert_eq!(
            store.preserve_checkpoint_once().map_err(show)?,
            SafetyCopy::Created(1)
        );
        assert_eq!(fs::read(&safety).map_err(|e| e.to_string())?, bytes);
        assert_eq!(fs::read(&active).map_err(|e| e.to_string())?, bytes);
        assert!(!dir.0.join(TEMP_FILENAME).exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let original = fs::metadata(&active).map_err(|e| e.to_string())?;
            let copy = fs::metadata(&safety).map_err(|e| e.to_string())?;
            assert_ne!(original.ino(), copy.ino());
            assert_eq!((original.nlink(), copy.nlink()), (1, 1));
            assert_eq!(copy.mode() & 0o077, 0);
        }
        let second = sample_checkpoint(2);
        store.commit(&second).map_err(show)?;
        drop(store);
        // An interruption between publishing the copy and unlinking the
        // temporary name is recovered by the normal locked startup cleanup.
        fs::hard_link(&safety, dir.0.join(TEMP_FILENAME)).map_err(|e| e.to_string())?;
        let (store, loaded) = RegionStore::open_or_init(&dir.0).map_err(show)?;
        assert_eq!(loaded, Some(second));
        assert_eq!(
            store.preserve_checkpoint_once().map_err(show)?,
            SafetyCopy::Retained(1)
        );
        assert_eq!(fs::read(&safety).map_err(|e| e.to_string())?, bytes);
        assert_eq!(
            decode_region_checkpoint(&bytes).map_err(|e| format!("{e:?}"))?,
            first
        );
        Ok(())
    }

    #[test]
    fn safety_copy_rejects_a_damaged_or_unsafe_destination_without_overwrite() -> Result<(), String>
    {
        let dir = TempDir::new("safety-invalid")?;
        let show = |e| format!("{e:?}");
        let active = dir.0.join(TARGET_FILENAME);
        let safety = dir.0.join(SAFETY_FILENAME);
        let (mut store, _) = RegionStore::open_or_init(&dir.0).map_err(show)?;
        store.commit(&sample_checkpoint(1)).map_err(show)?;
        let bytes = fs::read(&active).map_err(|e| e.to_string())?;
        let mut damaged = bytes.clone();
        damaged[20] ^= 1;
        fs::write(&safety, &damaged).map_err(|e| e.to_string())?;
        assert!(matches!(
            store.preserve_checkpoint_once(),
            Err(RegionStoreError::Corrupt(_))
        ));
        assert_eq!(fs::read(&safety).map_err(|e| e.to_string())?, damaged);
        #[cfg(unix)]
        {
            fs::remove_file(&safety).map_err(|e| e.to_string())?;
            std::os::unix::fs::symlink(&active, &safety).map_err(|e| e.to_string())?;
            assert!(matches!(
                store.preserve_checkpoint_once(),
                Err(RegionStoreError::UnsafePath)
            ));
            assert!(safety.is_symlink());
        }
        assert_eq!(fs::read(&active).map_err(|e| e.to_string())?, bytes);
        assert!(!dir.0.join(TEMP_FILENAME).exists());
        Ok(())
    }

    #[test]
    fn concurrent_open_returns_already_locked() -> Result<(), String> {
        let dir = TempDir::new("lock")?;
        let (store, _) = RegionStore::open_or_init(&dir.0).map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            RegionStore::open_or_init(&dir.0),
            Err(RegionStoreError::AlreadyLocked)
        ));
        drop(store);
        let (_reopened, _) = RegionStore::open_or_init(&dir.0).map_err(|e| format!("{e:?}"))?;
        Ok(())
    }

    #[test]
    fn orphaned_temp_cleanup_preserves_valid_target() -> Result<(), String> {
        let dir = TempDir::new("temp-cleanup")?;
        let (mut store, _) = RegionStore::open_or_init(&dir.0).map_err(|e| format!("{e:?}"))?;
        let cp1 = sample_checkpoint(1);
        store.commit(&cp1).map_err(|e| format!("{e:?}"))?;
        drop(store);

        let temp_path = dir.0.join(TEMP_FILENAME);
        fs::write(&temp_path, b"partial orphaned temp").map_err(|e| e.to_string())?;
        assert!(temp_path.exists());

        let (reopened, loaded) = RegionStore::open_or_init(&dir.0).map_err(|e| format!("{e:?}"))?;
        assert!(!temp_path.exists());
        assert_eq!(reopened.current_generation(), 1);
        assert_eq!(loaded, Some(cp1));
        Ok(())
    }

    #[test]
    fn corrupt_target_fails_closed_without_deleting_file() -> Result<(), String> {
        let dir = TempDir::new("corrupt")?;
        let target_path = dir.0.join(TARGET_FILENAME);
        let garbage = b"corrupted region checkpoint payload";
        fs::write(&target_path, garbage).map_err(|e| e.to_string())?;

        assert!(matches!(
            RegionStore::open_or_init(&dir.0),
            Err(RegionStoreError::Corrupt(_))
        ));
        let preserved = fs::read(&target_path).map_err(|e| e.to_string())?;
        assert_eq!(preserved, garbage);
        Ok(())
    }

    #[test]
    fn load_v2_or_upgrade_losslessly_upgrades_v1_and_commits_v2() -> Result<(), String> {
        let dir = TempDir::new("v2-upgrade")?;
        let cp1 = sample_checkpoint(1);
        {
            let (mut store, loaded) =
                RegionStore::open_or_init(&dir.0).map_err(|e| format!("{e:?}"))?;
            assert!(loaded.is_none());
            store.commit(&cp1).map_err(|e| format!("{e:?}"))?;
        }

        let (mut store_v2, loaded_v2) =
            RegionStore::load_v2_or_upgrade(&dir.0).map_err(|e| format!("{e:?}"))?;
        let upgraded = loaded_v2.ok_or("expected upgraded v2 checkpoint")?;
        assert_eq!(upgraded, RegionCheckpointV2::from_v1(&cp1));
        assert_eq!(store_v2.current_generation(), 1);

        let mut cp2 = upgraded;
        cp2.generation = 2;
        cp2.world_time = 240;
        cp2.day_time = 1200;
        cp2.players[0].health = 15.0;
        store_v2.commit_v2(&cp2).map_err(|e| format!("{e:?}"))?;
        drop(store_v2);

        let (reopened, loaded_after) =
            RegionStore::load_v2_or_upgrade(&dir.0).map_err(|e| format!("{e:?}"))?;
        assert_eq!(reopened.current_generation(), 2);
        assert_eq!(loaded_after, Some(cp2));
        Ok(())
    }

    #[test]
    fn recovery_fence_keeps_safety_and_rejects_stale_or_unrelated_updates() -> Result<(), String> {
        let dir = TempDir::new("animal-recovery")?;
        let open = || RegionStore::load_v3_or_upgrade(&dir.0, |b| b.0, |i| i);
        let show = |e| format!("{e:?}");
        let (mut store, _) = open().map_err(show)?;
        let source = RegionCheckpointV3::from_v1(&sample_checkpoint(1), |b| b.0, |i| i);
        store.commit_v3(&source).map_err(show)?;
        store.preserve_checkpoint_once().map_err(show)?;
        assert!(store.animal_recovery_source(1).map_err(show)?.is_none());
        let mut current = source.clone();
        current.generation = 2;
        current.players[0].xp_level = 20;
        store.commit_v3(&current).map_err(show)?;
        assert!(store.animal_recovery_source(0).map_err(show)?.is_none());
        assert_eq!(
            store.animal_recovery_source(1).map_err(show)?,
            Some(source.clone())
        );
        let mut next = current.clone();
        next.generation = 3;
        next.players[0].xp_level = 0;
        assert!(store.commit_animal_recovery(1, &current, &next).is_err());
        next.players.clone_from(&current.players);
        let mut stale = current.clone();
        stale.world_time += 1;
        assert!(store.commit_animal_recovery(1, &stale, &next).is_err());
        assert!(store.commit_animal_recovery(2, &current, &next).is_err());
        assert!(!dir.0.join(RECOVERY_RECEIPT).exists());
        store
            .commit_animal_recovery(1, &current, &next)
            .map_err(show)?;
        drop(store);
        let (mut store, live) = open().map_err(show)?;
        assert_eq!(live, Some(next.clone()));
        assert!(store.animal_recovery_source(1).map_err(show)?.is_none());
        let mut repeat = next.clone();
        repeat.generation = 4;
        assert!(store.commit_animal_recovery(1, &next, &repeat).is_err());
        assert_eq!(store.current_generation(), 3);
        assert_eq!(
            fs::read(dir.0.join(SAFETY_FILENAME)).map_err(|e| e.to_string())?,
            encode_region_checkpoint_v3(&source).map_err(|e| format!("{e:?}"))?
        );
        Ok(())
    }

    #[test]
    fn load_v3_or_upgrade_losslessly_upgrades_v1_and_commits_v3() -> Result<(), String> {
        let dir = TempDir::new("v3-upgrade")?;
        let cp1 = sample_checkpoint(1);
        {
            let (mut store, loaded) =
                RegionStore::open_or_init(&dir.0).map_err(|e| format!("{e:?}"))?;
            assert!(loaded.is_none());
            store.commit(&cp1).map_err(|e| format!("{e:?}"))?;
        }

        let (mut store_v3, loaded_v3) = RegionStore::load_v3_or_upgrade(&dir.0, |b| b.0, |i| i)
            .map_err(|e| format!("{e:?}"))?;
        let upgraded = loaded_v3.ok_or("expected upgraded v3 checkpoint")?;
        assert_eq!(upgraded, RegionCheckpointV3::from_v1(&cp1, |b| b.0, |i| i));
        assert_eq!(store_v3.current_generation(), 1);

        let mut cp3 = upgraded;
        cp3.generation = 2;
        cp3.world_time = 600;
        cp3.day_time = 3000;
        cp3.players[0].xp_level = 5;
        store_v3.commit_v3(&cp3).map_err(|e| format!("{e:?}"))?;
        drop(store_v3);

        let (reopened, loaded_after) = RegionStore::load_v3_or_upgrade(&dir.0, |b| b.0, |i| i)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(reopened.current_generation(), 2);
        assert_eq!(loaded_after, Some(cp3));
        Ok(())
    }
}
