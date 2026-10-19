//! One combined original checkpoint namespace under the existing trusted-root lock.
//! Sync acknowledgements establish no crash recovery, authentication or parity.
use super::{
    CommitReport, Durability, HostError, HostStore, IoStage, check_file_bound,
    directory_durability, io_error,
};
use crate::playable::{
    PlayableError, PlayableLimits, PlayableRecord, decode_playable_record, encode_playable_record,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

const MAGIC: &[u8; 5] = b"ILPF\x01";
const HEADER: usize = 13;
const ATTEMPTS: usize = 128;
const TARGET: &str = "playable.ilpf";
const TEMP: &str = "playable.ilpf.tmp";

#[derive(Debug)]
pub enum PlayableHostError {
    Host(HostError),
    Codec(PlayableError),
    Missing,
    InvalidGeneration,
    WorldMismatch,
    DirectoryUnconfirmed,
    AttemptLimit,
    LoadSync(io::Error),
    /// Rename was attempted; reconcile manually rather than assuming no change.
    OutcomeUncertain(io::Error),
}
impl From<HostError> for PlayableHostError {
    fn from(error: HostError) -> Self {
        Self::Host(error)
    }
}
impl From<PlayableError> for PlayableHostError {
    fn from(error: PlayableError) -> Self {
        Self::Codec(error)
    }
}

/// Issued only by this combined file owner after actual publication or load sync.
#[derive(Debug)]
pub struct PlayableReceipt {
    world_id: [u8; 16],
    report: CommitReport,
}
impl PlayableReceipt {
    pub fn world_id(&self) -> [u8; 16] {
        self.world_id
    }
    pub fn generation(&self) -> u64 {
        self.report.generation
    }
    pub fn durability(&self) -> Durability {
        self.report.durability
    }
}
#[derive(Debug)]
pub struct LoadedPlayable {
    record: PlayableRecord,
    receipt: PlayableReceipt,
}
impl LoadedPlayable {
    pub fn record(&self) -> &PlayableRecord {
        &self.record
    }
    pub fn receipt(&self) -> &PlayableReceipt {
        &self.receipt
    }
    pub fn into_parts(self) -> (PlayableRecord, PlayableReceipt) {
        (self.record, self.receipt)
    }
}

/// Namespace and epoch observed in a fully decoded visible checkpoint.
/// This is not a durability receipt, load authority or freshness reservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisiblePlayable {
    world_id: [u8; 16],
    generation: u64,
}
impl VisiblePlayable {
    pub fn world_id(&self) -> [u8; 16] {
        self.world_id
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

enum Fault {
    None,
    #[cfg(test)]
    PartialTemp,
    #[cfg(test)]
    BeforeRename,
    #[cfg(test)]
    Unconfirmed,
    #[cfg(test)]
    RenameUncertain,
}

fn absent_temp(path: &Path) -> Result<(), PlayableHostError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(HostError::UnsafePath.into())
        }
        Ok(_) => Err(HostError::TempExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_error(IoStage::TempMetadata, error).into()),
    }
}
fn bound(limits: PlayableLimits) -> Result<usize, PlayableHostError> {
    if limits.maximum_bytes > 1_048_576 {
        return Err(PlayableError::InvalidLimits.into());
    }
    limits
        .maximum_bytes
        .checked_add(HEADER)
        .and_then(|v| v.checked_add(1))
        .ok_or(HostError::LimitsOverflow.into())
}
fn read_opened(file: &mut File, maximum: usize) -> Result<Vec<u8>, PlayableHostError> {
    check_file_bound(
        &file
            .metadata()
            .map_err(|e| io_error(IoStage::OpenedMetadata, e))?,
        maximum - 1,
    )?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(maximum)
        .map_err(|_| HostError::AllocationCapacity)?;
    bytes.resize(maximum, 0);
    let mut used = 0;
    for _ in 0..ATTEMPTS {
        match file.read(&mut bytes[used..]) {
            Ok(0) => {
                bytes.truncate(used);
                return Ok(bytes);
            }
            Ok(count) => {
                used += count;
                if used == maximum {
                    return Err(HostError::FileLimit.into());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io_error(IoStage::TargetRead, e).into()),
        }
    }
    Err(PlayableHostError::AttemptLimit)
}
fn decode(
    bytes: &[u8],
    limits: PlayableLimits,
) -> Result<(u64, PlayableRecord), PlayableHostError> {
    if bytes.len() < HEADER {
        return Err(HostError::Envelope(super::EnvelopeError::Truncated).into());
    }
    if &bytes[..5] != MAGIC {
        return Err(HostError::Envelope(super::EnvelopeError::InvalidMagic).into());
    }
    let mut epoch = [0; 8];
    epoch.copy_from_slice(&bytes[5..HEADER]);
    let generation = u64::from_be_bytes(epoch);
    if generation == 0 {
        return Err(PlayableHostError::InvalidGeneration);
    }
    Ok((
        generation,
        decode_playable_record(&bytes[HEADER..], limits)?,
    ))
}

impl HostStore {
    /// Decode the visible target under the writer lock without writing or syncing.
    /// Uses the same bounded strict reader and leftover-temp refusal as load.
    /// Missing is explicit; malformed/unsafe files are never replaced or repaired.
    /// Root artifact preflight is separate; this does not inventory unknown files.
    /// Compare namespace against trusted policy, then call `load_playable` with
    /// the observed epoch. That call revalidates and supplies its own sync barrier;
    /// this probe neither constructs a receipt nor replaces strict load checks.
    pub fn probe_playable(
        &self,
        limits: PlayableLimits,
    ) -> Result<Option<VisiblePlayable>, PlayableHostError> {
        Ok(self
            .open_playable(limits)?
            .map(|(_file, generation, record)| VisiblePlayable {
                world_id: record.world_id,
                generation,
            }))
    }

    fn open_playable(
        &self,
        limits: PlayableLimits,
    ) -> Result<Option<(File, u64, PlayableRecord)>, PlayableHostError> {
        self.open_playable_with_access(limits, false)
    }

    fn open_playable_with_access(
        &self,
        limits: PlayableLimits,
        _for_sync: bool,
    ) -> Result<Option<(File, u64, PlayableRecord)>, PlayableHostError> {
        let maximum = bound(limits)?;
        absent_temp(&self.root.join(TEMP))?;
        let target = self.root.join(TARGET);
        let metadata = match fs::symlink_metadata(&target) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io_error(IoStage::TargetMetadata, e).into()),
        };
        check_file_bound(&metadata, maximum - 1)?;
        // Windows regular-file sync requires write access. Probe and commit
        // preflight remain read-only. Open once, never create/truncate/reopen.
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        options.write(_for_sync);
        let mut file = options
            .open(target)
            .map_err(|e| io_error(IoStage::TargetOpen, e))?;
        let bytes = read_opened(&mut file, maximum)?;
        let (generation, record) = decode(&bytes, limits)?;
        Ok(Some((file, generation, record)))
    }

    /// No fallback to legacy independent records. Expected identity and epoch are
    /// explicit trusted host inputs; fresh file+directory sync precedes receipt.
    pub fn load_playable(
        &self,
        world_id: [u8; 16],
        expected_generation: u64,
        limits: PlayableLimits,
    ) -> Result<LoadedPlayable, PlayableHostError> {
        if expected_generation == 0 {
            return Err(PlayableHostError::InvalidGeneration);
        }
        let (file, generation, record) = self
            .open_playable_with_access(limits, true)?
            .ok_or(PlayableHostError::Missing)?;
        if record.world_id != world_id {
            return Err(PlayableHostError::WorldMismatch);
        }
        if generation != expected_generation {
            return Err(HostError::GenerationConflict {
                expected: Some(expected_generation),
                actual: Some(generation),
            }
            .into());
        }
        file.sync_all().map_err(PlayableHostError::LoadSync)?;
        let durability = directory_durability(&self.root);
        if durability != Durability::FileAndDirectorySynced {
            return Err(PlayableHostError::DirectoryUnconfirmed);
        }
        Ok(LoadedPlayable {
            record,
            receipt: PlayableReceipt {
                world_id,
                report: CommitReport {
                    generation,
                    durability,
                },
            },
        })
    }

    pub fn commit_playable(
        &mut self,
        record: &PlayableRecord,
        expected_generation: Option<u64>,
        limits: PlayableLimits,
    ) -> Result<PlayableReceipt, PlayableHostError> {
        self.commit_playable_inner(record, expected_generation, limits, Fault::None)
    }
    fn commit_playable_inner(
        &mut self,
        record: &PlayableRecord,
        expected: Option<u64>,
        limits: PlayableLimits,
        fault: Fault,
    ) -> Result<PlayableReceipt, PlayableHostError> {
        let existing = self.open_playable(limits)?;
        let actual = existing.as_ref().map(|(_, epoch, _)| *epoch);
        if expected != actual {
            return Err(HostError::GenerationConflict { expected, actual }.into());
        }
        if existing
            .as_ref()
            .is_some_and(|(_, _, prior)| prior.world_id != record.world_id)
        {
            return Err(PlayableHostError::WorldMismatch);
        }
        let generation = actual
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(HostError::GenerationOverflow)?;
        let body = encode_playable_record(record, limits)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(body.len() + HEADER)
            .map_err(|_| HostError::AllocationCapacity)?;
        output.extend_from_slice(MAGIC);
        output.extend_from_slice(&generation.to_be_bytes());
        output.extend_from_slice(&body);
        let temporary = self.root.join(TEMP);
        absent_temp(&temporary)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|e| io_error(IoStage::TempCreate, e))?;
        #[cfg(test)]
        if matches!(fault, Fault::PartialTemp) {
            file.write_all(&output[..5])
                .map_err(|e| io_error(IoStage::TempWrite, e))?;
            return Err(io_error(
                IoStage::TempWrite,
                io::Error::other("injected partial write"),
            )
            .into());
        }
        let mut written = 0;
        for _ in 0..ATTEMPTS {
            match file.write(&output[written..]) {
                Ok(0) => {
                    return Err(io_error(
                        IoStage::TempWrite,
                        io::Error::from(io::ErrorKind::WriteZero),
                    )
                    .into());
                }
                Ok(count) => {
                    written += count;
                    if written == output.len() {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(io_error(IoStage::TempWrite, e).into()),
            }
        }
        if written != output.len() {
            return Err(PlayableHostError::AttemptLimit);
        }
        file.flush().map_err(|e| io_error(IoStage::TempFlush, e))?;
        file.sync_all()
            .map_err(|e| io_error(IoStage::TempSync, e))?;
        drop(file);
        #[cfg(test)]
        if matches!(fault, Fault::BeforeRename) {
            return Err(io_error(
                IoStage::TempSync,
                io::Error::other("injected before rename"),
            )
            .into());
        }
        // Private simulation of an indeterminate rename result. This injected
        // path proves refusal and performs no rename or real FS ambiguity.
        #[cfg(test)]
        if matches!(fault, Fault::RenameUncertain) {
            return Err(PlayableHostError::OutcomeUncertain(io::Error::other(
                "simulated uncertain rename result",
            )));
        }
        fs::rename(&temporary, self.root.join(TARGET))
            .map_err(PlayableHostError::OutcomeUncertain)?;
        let durability = directory_durability(&self.root);
        #[cfg(test)]
        let durability = if matches!(fault, Fault::Unconfirmed) {
            Durability::DirectoryUnconfirmed
        } else {
            durability
        };
        #[cfg(not(test))]
        let _ = fault;
        Ok(PlayableReceipt {
            world_id: record.world_id,
            report: CommitReport {
                generation,
                durability,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        RecordLimits,
        actors::{ActorRecord, ActorRecordLimits},
    };
    use ironleaf_model::{BlockState, ChunkPos};
    use ironleaf_world::{ChunkSnapshot, snapshot::SnapshotLimits};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    const LIMITS: PlayableLimits = PlayableLimits {
        maximum_bytes: 256,
        maximum_identities: 1,
        world: SnapshotLimits {
            maximum_bytes: 64,
            maximum_entries: 4,
        },
        actors: ActorRecordLimits {
            maximum_bytes: 64,
            maximum_actors: 1,
            maximum_slots_per_actor: 1,
            maximum_total_slots: 1,
        },
    };
    static SERIAL: AtomicU64 = AtomicU64::new(1);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Result<Self, String> {
            let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
            for _ in 0..32 {
                let id = SERIAL.fetch_add(1, Ordering::Relaxed);
                let path = parent.join(format!(
                    "ironleaf-playable-host-{}-{id}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Ok(Self(path)),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(show(e)),
                }
            }
            Err("fixture creation bound exhausted".into())
        }
        fn store(&self) -> Result<HostStore, String> {
            HostStore::open(
                &self.0,
                RecordLimits {
                    maximum_bytes: 256,
                    maximum_entries: 4,
                },
            )
            .map_err(show)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn show(error: impl std::fmt::Debug) -> String {
        format!("{error:?}")
    }
    fn record() -> PlayableRecord {
        PlayableRecord {
            world_id: [3; 16],
            world: ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![],
            },
            actors: ActorRecord { entries: vec![] },
            identities: vec![],
            resources: None,
            motions: Vec::new(),
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_load_sync_reaches_directory_refusal_and_probe_remains_read_only()
    -> Result<(), String> {
        use crate::{
            actors::{StoredActor, StoredStack},
            playable::IdentityEntry,
        };
        use ironleaf_model::BlockPos;
        let mut limits = LIMITS;
        limits.maximum_bytes = 1024;
        limits.actors.maximum_bytes = 512;
        limits.actors.maximum_slots_per_actor = 37;
        limits.actors.maximum_total_slots = 37;
        let mut original = record();
        let mut inventory = vec![None; 37];
        inventory[0] = Some(StoredStack {
            item: 23,
            count: 3,
            wear: None,
        });
        inventory[36] = Some(StoredStack {
            item: 23,
            count: 1,
            wear: None,
        });
        original.actors.entries.push(StoredActor {
            slot: 0,
            revision: 7,
            position: BlockPos { x: 8, y: 1, z: 8 },
            maximum_stack_count: 8,
            inventory,
        });
        original.identities.push(IdentityEntry {
            key: [7; 16],
            slot: 0,
            revision: 7,
        });
        let root = Root::new()?;
        let mut store = root.store()?;
        let receipt = store
            .commit_playable(&original, None, limits)
            .map_err(show)?;
        assert_eq!(receipt.durability(), Durability::DirectoryUnconfirmed);
        let before = fs::read(root.0.join(TARGET)).map_err(show)?;
        let lock_before = fs::read(root.0.join(".ironleaf-writer.lock")).map_err(show)?;
        let visible = store
            .probe_playable(limits)
            .map_err(show)?
            .ok_or("missing probe")?;
        assert_eq!(visible.generation(), 1);
        assert_eq!(visible.world_id(), original.world_id);
        // This is the same read-only path used by probe and commit preflight.
        let (mut file, generation, decoded) = store
            .open_playable(limits)
            .map_err(show)?
            .ok_or("missing read-only target")?;
        assert_eq!(generation, 1);
        assert_eq!(decoded, original);
        let write_error = file
            .write(&[0])
            .err()
            .ok_or("read-only handle allowed write")?;
        assert_eq!(write_error.kind(), io::ErrorKind::PermissionDenied);
        drop(file);
        let refusal = store
            .load_playable(original.world_id, 1, limits)
            .err()
            .ok_or("Windows directory durability unexpectedly confirmed")?;
        assert!(
            matches!(refusal, PlayableHostError::DirectoryUnconfirmed),
            "{refusal:?}"
        );
        assert_eq!(fs::read(root.0.join(TARGET)).map_err(show)?, before);
        assert_eq!(
            fs::read(root.0.join(".ironleaf-writer.lock")).map_err(show)?,
            lock_before
        );
        assert!(!root.0.join(TEMP).exists());
        assert!(root.store().is_err()); // The original owner still holds its fence.
        let (_, _, retained) = store
            .open_playable(limits)
            .map_err(show)?
            .ok_or("lost checkpoint custody")?;
        assert_eq!(retained, original);
        assert_eq!(
            retained.actors.entries[0].inventory[36].map(|s| s.count),
            Some(1)
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn resource_v3_reopen_and_failed_temp_output_preserve_one_coherent_record() -> Result<(), String>
    {
        use crate::{
            actors::{StoredActor, StoredStack, StoredToolWear},
            playable::IdentityEntry,
            resources::{
                StoredGroundItem, StoredGroundState, StoredResourceLedger, StoredResourceProfile,
                StoredResources,
            },
        };
        use ironleaf_model::BlockPos;
        use ironleaf_world::LocalBlockPos;
        let limits = PlayableLimits {
            maximum_bytes: 1024,
            maximum_identities: 1,
            world: SnapshotLimits {
                maximum_bytes: 128,
                maximum_entries: 4,
            },
            actors: ActorRecordLimits {
                maximum_bytes: 512,
                maximum_actors: 1,
                maximum_slots_per_actor: 42,
                maximum_total_slots: 42,
            },
        };
        let mut original = record();
        original
            .world
            .entries
            .push((LocalBlockPos { x: 8, y: 0, z: 8 }, BlockState(9)));
        let mut inventory = vec![None; 42];
        inventory[0] = Some(StoredStack {
            item: 23,
            count: 2,
            wear: None,
        });
        inventory[1] = Some(StoredStack {
            item: 24,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 3,
                maximum: 10,
            }),
        });
        inventory[41] = Some(StoredStack {
            item: 23,
            count: 1,
            wear: None,
        });
        original.actors.entries.push(StoredActor {
            slot: 0,
            revision: 0,
            position: BlockPos { x: 8, y: 1, z: 8 },
            maximum_stack_count: 8,
            inventory,
        });
        original.identities.push(IdentityEntry {
            key: [7; 16],
            slot: 0,
            revision: 0,
        });
        original.resources = Some(StoredResources {
            profile: StoredResourceProfile {
                material: BlockState(9),
                resource: 23,
                resource_stack_limit: 8,
                tool: 24,
                tool_durability: 10,
            },
            ledger: StoredResourceLedger {
                revision: 7,
                material_budget: 7,
                destroyed_material: 0,
                tool_budget: 1,
                spent_wear: 3,
                broken_tools: 0,
            },
            ground: StoredGroundState {
                revision: 5,
                tick: 4,
                next_id: 2,
                entries: vec![StoredGroundItem {
                    id: 1,
                    position: BlockPos { x: 8, y: 1, z: 8 },
                    stack: StoredStack {
                        item: 23,
                        count: 3,
                        wear: None,
                    },
                    available_at: 10,
                }],
            },
        });
        let root = Root::new()?;
        let mut store = root.store()?;
        let receipt = store
            .commit_playable(&original, None, limits)
            .map_err(show)?;
        assert_eq!(receipt.durability(), Durability::FileAndDirectorySynced);
        let before = fs::read(root.0.join(TARGET)).map_err(show)?;
        drop(store);
        let mut store = root.store()?;
        let loaded = store
            .load_playable(original.world_id, 1, limits)
            .map_err(show)?;
        assert_eq!(loaded.record(), &original);
        drop(loaded);
        let mut candidate = original.clone();
        candidate
            .resources
            .as_mut()
            .ok_or("missing resources")?
            .ledger
            .revision += 1;
        assert!(
            store
                .commit_playable_inner(&candidate, Some(1), limits, Fault::PartialTemp)
                .is_err()
        );
        assert_eq!(fs::read(root.0.join(TARGET)).map_err(show)?, before);
        assert!(root.0.join(TEMP).is_file());
        assert!(matches!(
            store.load_playable(original.world_id, 1, limits),
            Err(PlayableHostError::Host(HostError::TempExists))
        ));
        assert_eq!(
            original
                .resources
                .as_ref()
                .ok_or("lost resources")?
                .ledger
                .revision,
            7
        );
        Ok(())
    }

    #[test]
    fn probe_observes_namespace_epoch_without_changing_bytes() -> Result<(), String> {
        let root = Root::new()?;
        let mut store = root.store()?;
        assert_eq!(store.probe_playable(LIMITS).map_err(show)?, None);
        store
            .commit_playable(&record(), None, LIMITS)
            .map_err(show)?;
        let before = fs::read(root.0.join(TARGET)).map_err(show)?;
        let visible = store
            .probe_playable(LIMITS)
            .map_err(show)?
            .ok_or("missing probe")?;
        assert_eq!(visible.world_id(), [3; 16]);
        assert_eq!(visible.generation(), 1);
        assert_eq!(fs::read(root.0.join(TARGET)).map_err(show)?, before);
        assert!(!root.0.join(TEMP).exists());
        assert!(matches!(
            store.load_playable([4; 16], visible.generation(), LIMITS),
            Err(PlayableHostError::WorldMismatch)
        ));
        store
            .commit_playable(&record(), Some(1), LIMITS)
            .map_err(show)?;
        assert!(matches!(
            store.load_playable(visible.world_id(), visible.generation(), LIMITS),
            Err(PlayableHostError::Host(
                HostError::GenerationConflict { .. }
            ))
        ));
        let current = store
            .probe_playable(LIMITS)
            .map_err(show)?
            .ok_or("missing current probe")?;
        assert_eq!(current.generation(), 2);
        #[cfg(unix)]
        {
            let loaded = store
                .load_playable(current.world_id(), current.generation(), LIMITS)
                .map_err(show)?;
            assert_eq!(
                loaded.receipt().durability(),
                Durability::FileAndDirectorySynced
            );
        }
        #[cfg(windows)]
        let verify_unconfirmed =
            |owner: &HostStore, visible: VisiblePlayable| -> Result<(), String> {
                let before = fs::read(root.0.join(TARGET)).map_err(show)?;
                let marker = fs::read(root.0.join(".ironleaf-writer.lock")).map_err(show)?;
                assert!(matches!(
                    owner.load_playable(visible.world_id(), visible.generation(), LIMITS),
                    Err(PlayableHostError::DirectoryUnconfirmed)
                ));
                assert_eq!(fs::read(root.0.join(TARGET)).map_err(show)?, before);
                assert_eq!(
                    fs::read(root.0.join(".ironleaf-writer.lock")).map_err(show)?,
                    marker
                );
                assert_eq!(owner.probe_playable(LIMITS).map_err(show)?, Some(visible));
                let (_, epoch, retained) = owner
                    .open_playable(LIMITS)
                    .map_err(show)?
                    .ok_or("lost visible checkpoint")?;
                assert_eq!(epoch, 2);
                assert_eq!(retained, record());
                assert!(!root.0.join(TEMP).exists());
                assert!(root.store().is_err());
                Ok(())
            };
        #[cfg(windows)]
        verify_unconfirmed(&store, current)?;
        drop(store);
        crate::resume_root::validate_resume_root(&root.0, &[]).map_err(show)?;
        let reopened = root.store()?;
        let observed = reopened
            .probe_playable(LIMITS)
            .map_err(show)?
            .ok_or("missing reopened probe")?;
        assert_eq!(observed, current);
        #[cfg(unix)]
        {
            let restored = reopened
                .load_playable([3; 16], observed.generation(), LIMITS)
                .map_err(show)?;
            assert_eq!(restored.record(), &record());
            assert_eq!(restored.receipt().generation(), 2);
        }
        #[cfg(windows)]
        verify_unconfirmed(&reopened, observed)?;
        Ok(())
    }

    #[test]
    fn probe_refuses_corruption_and_preserves_leftovers() -> Result<(), String> {
        let root = Root::new()?;
        let mut store = root.store()?;
        fs::write(root.0.join(TARGET), b"malformed checkpoint").map_err(show)?;
        assert!(store.probe_playable(LIMITS).is_err());
        assert_eq!(
            fs::read(root.0.join(TARGET)).map_err(show)?,
            b"malformed checkpoint"
        );
        // Only the exclusively owned synthetic fixture is changed between cases.
        fs::remove_file(root.0.join(TARGET)).map_err(show)?;
        store
            .commit_playable(&record(), None, LIMITS)
            .map_err(show)?;
        let before = fs::read(root.0.join(TARGET)).map_err(show)?;
        for offset in [0, HEADER] {
            let mut corrupt = before.clone();
            corrupt[offset] ^= 0xff;
            fs::write(root.0.join(TARGET), &corrupt).map_err(show)?;
            assert!(store.probe_playable(LIMITS).is_err());
            assert_eq!(fs::read(root.0.join(TARGET)).map_err(show)?, corrupt);
        }
        let mut zero_epoch = before.clone();
        zero_epoch[5..HEADER].fill(0);
        fs::write(root.0.join(TARGET), &zero_epoch).map_err(show)?;
        assert!(matches!(
            store.probe_playable(LIMITS),
            Err(PlayableHostError::InvalidGeneration)
        ));
        fs::write(root.0.join(TARGET), &before).map_err(show)?;
        fs::write(root.0.join(TEMP), b"retained partial").map_err(show)?;
        assert!(matches!(
            store.probe_playable(LIMITS),
            Err(PlayableHostError::Host(HostError::TempExists))
        ));
        assert_eq!(
            fs::read(root.0.join(TEMP)).map_err(show)?,
            b"retained partial"
        );
        assert_eq!(fs::read(root.0.join(TARGET)).map_err(show)?, before);
        Ok(())
    }

    #[test]
    fn probe_refuses_oversized_and_nonregular_targets() -> Result<(), String> {
        let root = Root::new()?;
        let store = root.store()?;
        fs::write(
            root.0.join(TARGET),
            vec![0; LIMITS.maximum_bytes + HEADER + 1],
        )
        .map_err(show)?;
        assert!(matches!(
            store.probe_playable(LIMITS),
            Err(PlayableHostError::Host(HostError::FileLimit))
        ));
        assert_eq!(
            fs::metadata(root.0.join(TARGET)).map_err(show)?.len() as usize,
            LIMITS.maximum_bytes + HEADER + 1
        );
        fs::remove_file(root.0.join(TARGET)).map_err(show)?;
        fs::create_dir(root.0.join(TARGET)).map_err(show)?;
        assert!(matches!(
            store.probe_playable(LIMITS),
            Err(PlayableHostError::Host(HostError::UnsafePath))
        ));
        assert!(root.0.join(TARGET).is_dir());
        Ok(())
    }

    #[test]
    fn combined_checkpoint_receipts_bind_content_epoch_and_namespace() -> Result<(), String> {
        let root = Root::new()?;
        let mut store = root.store()?;
        let original = record();
        assert!(matches!(
            store.load_playable(original.world_id, 1, LIMITS),
            Err(PlayableHostError::Missing)
        ));
        let receipt = store
            .commit_playable(&original, None, LIMITS)
            .map_err(show)?;
        assert_eq!(receipt.generation(), 1);
        let changed = PlayableRecord {
            world: ChunkSnapshot {
                default_state: BlockState(9),
                ..original.world.clone()
            },
            ..original.clone()
        };
        assert!(matches!(
            store.commit_playable(&changed, None, LIMITS),
            Err(PlayableHostError::Host(
                HostError::GenerationConflict { .. }
            ))
        ));
        assert!(matches!(
            store.commit_playable(
                &PlayableRecord {
                    world_id: [4; 16],
                    ..original.clone()
                },
                Some(1),
                LIMITS
            ),
            Err(PlayableHostError::WorldMismatch)
        ));
        assert!(matches!(
            store.load_playable([4; 16], 1, LIMITS),
            Err(PlayableHostError::WorldMismatch)
        ));
        assert!(matches!(
            store.load_playable(original.world_id, 0, LIMITS),
            Err(PlayableHostError::InvalidGeneration)
        ));
        assert!(matches!(
            store.load_playable(original.world_id, 2, LIMITS),
            Err(PlayableHostError::Host(
                HostError::GenerationConflict { .. }
            ))
        ));
        match store.load_playable(original.world_id, 1, LIMITS) {
            Ok(loaded) => {
                assert_eq!(loaded.record(), &original);
                assert_eq!(
                    loaded.receipt().durability(),
                    Durability::FileAndDirectorySynced
                );
                let (record, proof) = loaded.into_parts();
                assert_eq!(record, original);
                assert_eq!(proof.world_id(), record.world_id);
                assert_eq!(proof.generation(), 1);
            }
            // This fresh barrier is independent of the earlier commit barrier.
            Err(PlayableHostError::DirectoryUnconfirmed) => {}
            Err(e) => return Err(show(e)),
        }
        Ok(())
    }

    #[test]
    fn prepublication_faults_preserve_target_and_retained_temp_blocks_operations()
    -> Result<(), String> {
        for fault in [Fault::PartialTemp, Fault::BeforeRename] {
            let root = Root::new()?;
            let mut store = root.store()?;
            let original = record();
            store
                .commit_playable(&original, None, LIMITS)
                .map_err(show)?;
            let before = fs::read(root.0.join(TARGET)).map_err(show)?;
            assert!(
                store
                    .commit_playable_inner(&original, Some(1), LIMITS, fault)
                    .is_err()
            );
            assert_eq!(fs::read(root.0.join(TARGET)).map_err(show)?, before);
            assert!(root.0.join(TEMP).is_file());
            assert!(matches!(
                store.load_playable(original.world_id, 1, LIMITS),
                Err(PlayableHostError::Host(HostError::TempExists))
            ));
            assert!(matches!(
                store.commit_playable(&original, Some(1), LIMITS),
                Err(PlayableHostError::Host(HostError::TempExists))
            ));
        }
        Ok(())
    }

    #[test]
    fn unconfirmed_publication_exposes_visible_epoch_without_durable_receipt() -> Result<(), String>
    {
        let root = Root::new()?;
        let mut store = root.store()?;
        let original = record();
        let receipt = store
            .commit_playable_inner(&original, None, LIMITS, Fault::Unconfirmed)
            .map_err(show)?;
        assert_eq!(receipt.generation(), 1);
        assert_eq!(receipt.durability(), Durability::DirectoryUnconfirmed);
        assert!(!root.0.join(TEMP).exists());
        let bytes = fs::read(root.0.join(TARGET)).map_err(show)?;
        let (epoch, decoded) = decode(&bytes, LIMITS).map_err(show)?;
        assert_eq!(epoch, 1);
        assert_eq!(decoded, original);
        Ok(())
    }

    #[test]
    fn corrupt_and_unsafe_namespace_never_synthesizes_replacement() -> Result<(), String> {
        let root = Root::new()?;
        let mut store = root.store()?;
        let original = record();
        fs::write(root.0.join(TARGET), b"ILPF\x01\0").map_err(show)?;
        assert!(store.load_playable(original.world_id, 1, LIMITS).is_err());
        assert!(store.commit_playable(&original, None, LIMITS).is_err());
        assert_eq!(fs::read(root.0.join(TARGET)).map_err(show)?, b"ILPF\x01\0");
        fs::remove_file(root.0.join(TARGET)).map_err(show)?;
        fs::create_dir(root.0.join(TEMP)).map_err(show)?;
        assert!(matches!(
            store.commit_playable(&original, None, LIMITS),
            Err(PlayableHostError::Host(HostError::UnsafePath))
        ));
        assert!(!root.0.join(TARGET).exists());
        Ok(())
    }

    #[test]
    fn simulated_uncertain_rename_retains_temp_and_blocks_automatic_reload() -> Result<(), String> {
        let root = Root::new()?;
        let mut store = root.store()?;
        let original = record();
        store
            .commit_playable(&original, None, LIMITS)
            .map_err(show)?;
        let before = fs::read(root.0.join(TARGET)).map_err(show)?;
        assert!(matches!(
            store.commit_playable_inner(&original, Some(1), LIMITS, Fault::RenameUncertain),
            Err(PlayableHostError::OutcomeUncertain(_))
        ));
        assert_eq!(fs::read(root.0.join(TARGET)).map_err(show)?, before);
        assert!(root.0.join(TEMP).is_file());
        assert!(matches!(
            store.load_playable(original.world_id, 1, LIMITS),
            Err(PlayableHostError::Host(HostError::TempExists))
        ));
        Ok(())
    }
}
