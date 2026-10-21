//! Explicit, inactive survival checkpoint IO under the existing HostStore lock.
//! Binding values are trusted caller assertions, not authentication/provenance.
use super::checkpoint_io::{self, CheckpointError, Fault, HEADER, Namespace};
use super::{CommitReport, Durability, HostError, HostStore, directory_durability};
use crate::survival_record::{
    MaterialUnits, SurvivalError, SurvivalLimits, SurvivalProfile, SurvivalRecord,
    decode_survival_record, encode_survival_record, validate_survival_record,
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::LocalBlockPos;
use std::{fs::File, io};

/// Immutable external admission policy. No constructor derives this from a save.
/// Local positions use the existing snapshot ordering and admitted chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurvivalStoreBinding {
    pub world_id: [u8; 16],
    pub identity_key: [u8; 16],
    pub chunk: ChunkPos,
    pub profile: SurvivalProfile,
    pub source: MaterialUnits,
    pub protected_positions: Vec<(LocalBlockPos, BlockState)>,
}
#[derive(Debug)]
pub enum SurvivalHostError {
    Host(HostError),
    Codec(SurvivalError),
    InvalidBinding,
    BindingMismatch,
    Missing,
    InvalidGeneration,
    DirectoryUnconfirmed,
    AttemptLimit,
    LoadSync(io::Error),
    /// Publication may have changed the visible generation. Reconcile explicitly.
    OutcomeUncertain(io::Error),
}
impl From<HostError> for SurvivalHostError {
    fn from(e: HostError) -> Self {
        Self::Host(e)
    }
}
impl From<SurvivalError> for SurvivalHostError {
    fn from(e: SurvivalError) -> Self {
        Self::Codec(e)
    }
}
impl From<CheckpointError> for SurvivalHostError {
    fn from(e: CheckpointError) -> Self {
        match e {
            CheckpointError::Host(e) => Self::Host(e),
            CheckpointError::InvalidGeneration => Self::InvalidGeneration,
            CheckpointError::AttemptLimit => Self::AttemptLimit,
            CheckpointError::OutcomeUncertain(e) => Self::OutcomeUncertain(e),
        }
    }
}
/// A file publication/sync result; never permission to release live custody.
#[derive(Debug)]
pub struct SurvivalReceipt {
    world_id: [u8; 16],
    report: CommitReport,
}
impl SurvivalReceipt {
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
pub struct LoadedSurvival {
    record: SurvivalRecord,
    receipt: SurvivalReceipt,
}
impl LoadedSurvival {
    pub fn record(&self) -> &SurvivalRecord {
        &self.record
    }
    pub fn receipt(&self) -> &SurvivalReceipt {
        &self.receipt
    }
    pub fn into_parts(self) -> (SurvivalRecord, SurvivalReceipt) {
        (self.record, self.receipt)
    }
}
/// Fully decoded and policy-checked observation; no sync or generation reservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleSurvival {
    world_id: [u8; 16],
    generation: u64,
}
impl VisibleSurvival {
    pub fn world_id(&self) -> [u8; 16] {
        self.world_id
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

fn bound(limits: SurvivalLimits) -> Result<usize, SurvivalHostError> {
    if limits.maximum_bytes > 1_048_576
        || limits.playable.world.maximum_entries > 4096
        || limits.playable.maximum_bytes > limits.maximum_bytes
        || limits.maximum_ground_items > 256
        || limits.maximum_tool_durability == 0
    {
        return Err(SurvivalError::InvalidLimits.into());
    }
    limits
        .maximum_bytes
        .checked_add(HEADER)
        .and_then(|n| n.checked_add(1))
        .ok_or(HostError::LimitsOverflow.into())
}
impl SurvivalStoreBinding {
    fn validate(&self, limits: SurvivalLimits) -> Result<(), SurvivalHostError> {
        bound(limits)?;
        let p = &self.profile;
        // Validate the external policy even when the namespace is absent. Record
        // validation remains exclusively the accepted ILSR validator below.
        if p.binding == [0; 16]
            || !(4..=64).contains(&p.stack_limit)
            || p.items
                .iter()
                .enumerate()
                .any(|(i, v)| p.items[..i].contains(v))
            || p.states
                .iter()
                .enumerate()
                .any(|(i, v)| p.states[..i].contains(v))
            || p.tool_durability
                .iter()
                .any(|&v| v == 0 || v > limits.maximum_tool_durability)
            || p.protected.len() > 8
            || p.protected
                .iter()
                .enumerate()
                .any(|(i, v)| p.states.contains(v) || p.protected[..i].contains(v))
        {
            return Err(SurvivalHostError::InvalidBinding);
        }
        if self.protected_positions.len() > limits.playable.world.maximum_entries {
            return Err(SurvivalHostError::InvalidBinding);
        }
        let mut previous = None;
        for &(position, state) in &self.protected_positions {
            if position.x >= 16
                || position.z >= 16
                || previous.is_some_and(|p| p >= position)
                || !self.profile.protected.contains(&state)
            {
                return Err(SurvivalHostError::InvalidBinding);
            }
            previous = Some(position);
        }
        Ok(())
    }
    fn check(
        &self,
        record: &SurvivalRecord,
        limits: SurvivalLimits,
    ) -> Result<(), SurvivalHostError> {
        self.validate(limits)?;
        // Reuse the one original codec validator for shape, identity associations,
        // complete profile, canonical world positions and material/tool equations.
        validate_survival_record(record, limits)?;
        if record.playable.world_id != self.world_id
            || record.playable.world.position != self.chunk
            || record.playable.identities[0].key != self.identity_key
            || record.profile != self.profile
            || record.ledger.source != self.source
        {
            return Err(SurvivalHostError::BindingMismatch);
        }
        let mut expected = self.protected_positions.iter();
        for entry in record
            .playable
            .world
            .entries
            .iter()
            .filter(|(_, state)| self.profile.protected.contains(state))
        {
            if expected.next() != Some(entry) {
                return Err(SurvivalHostError::BindingMismatch);
            }
        }
        if expected.next().is_some() {
            return Err(SurvivalHostError::BindingMismatch);
        }
        Ok(())
    }
}
impl HostStore {
    fn open_survival(
        &self,
        binding: &SurvivalStoreBinding,
        limits: SurvivalLimits,
        for_sync: bool,
    ) -> Result<Option<(File, u64, SurvivalRecord)>, SurvivalHostError> {
        let maximum = bound(limits)?;
        binding.validate(limits)?;
        let Some((file, bytes)) =
            checkpoint_io::open(&self.root, Namespace::Survival, maximum, for_sync)?
        else {
            return Ok(None);
        };
        let (generation, body) = checkpoint_io::envelope(&bytes, Namespace::Survival)?;
        let record = decode_survival_record(body, limits)?;
        binding.check(&record, limits)?;
        Ok(Some((file, generation, record)))
    }
    pub fn probe_survival(
        &self,
        binding: &SurvivalStoreBinding,
        limits: SurvivalLimits,
    ) -> Result<Option<VisibleSurvival>, SurvivalHostError> {
        Ok(self
            .open_survival(binding, limits, false)?
            .map(|(_, generation, _)| VisibleSurvival {
                world_id: binding.world_id,
                generation,
            }))
    }
    /// Requires a positive expected generation and independent file/directory sync.
    pub fn load_survival(
        &self,
        binding: &SurvivalStoreBinding,
        expected_generation: u64,
        limits: SurvivalLimits,
    ) -> Result<LoadedSurvival, SurvivalHostError> {
        if expected_generation == 0 {
            return Err(SurvivalHostError::InvalidGeneration);
        }
        let (file, generation, record) = self
            .open_survival(binding, limits, true)?
            .ok_or(SurvivalHostError::Missing)?;
        if generation != expected_generation {
            return Err(HostError::GenerationConflict {
                expected: Some(expected_generation),
                actual: Some(generation),
            }
            .into());
        }
        file.sync_all().map_err(SurvivalHostError::LoadSync)?;
        let durability = directory_durability(&self.root);
        if durability != Durability::FileAndDirectorySynced {
            return Err(SurvivalHostError::DirectoryUnconfirmed);
        }
        Ok(LoadedSurvival {
            record,
            receipt: SurvivalReceipt {
                world_id: binding.world_id,
                report: CommitReport {
                    generation,
                    durability,
                },
            },
        })
    }
    /// None means explicit first publication of this provided record only.
    /// Every outcome retains borrowed source custody and any failure evidence.
    pub fn commit_survival(
        &mut self,
        record: &SurvivalRecord,
        binding: &SurvivalStoreBinding,
        expected_generation: Option<u64>,
        limits: SurvivalLimits,
    ) -> Result<SurvivalReceipt, SurvivalHostError> {
        self.commit_survival_inner(record, binding, expected_generation, limits, Fault::None)
    }
    fn commit_survival_inner(
        &mut self,
        record: &SurvivalRecord,
        binding: &SurvivalStoreBinding,
        expected: Option<u64>,
        limits: SurvivalLimits,
        fault: Fault,
    ) -> Result<SurvivalReceipt, SurvivalHostError> {
        let existing = self.open_survival(binding, limits, false)?;
        let actual = existing.as_ref().map(|(_, generation, _)| *generation);
        if expected != actual {
            return Err(HostError::GenerationConflict { expected, actual }.into());
        }
        let generation = actual
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(HostError::GenerationOverflow)?;
        binding.check(record, limits)?;
        let body = encode_survival_record(record, limits)?;
        let report =
            checkpoint_io::publish(&self.root, Namespace::Survival, generation, &body, fault)?;
        Ok(SurvivalReceipt {
            world_id: binding.world_id,
            report,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Fault;
    use crate::{
        RecordLimits,
        actors::{ActorRecord, ActorRecordLimits, StoredActor},
        host::{Durability, HostError, HostStore, survival::*},
        playable::{IdentityEntry, PlayableLimits, PlayableRecord},
        resources::StoredGroundState,
        survival_record::*,
    };
    use ironleaf_model::{BlockPos, BlockState, ChunkPos};
    use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};
    use std::{
        fs, io,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    fn show(e: impl core::fmt::Debug) -> String {
        format!("{e:?}")
    }
    fn limits() -> SurvivalLimits {
        SurvivalLimits {
            maximum_bytes: 65536,
            maximum_ground_items: 16,
            maximum_tool_durability: 100,
            playable: PlayableLimits {
                maximum_bytes: 64000,
                maximum_identities: 1,
                world: SnapshotLimits {
                    maximum_bytes: 16000,
                    maximum_entries: 1024,
                },
                actors: ActorRecordLimits {
                    maximum_bytes: 2048,
                    maximum_actors: 1,
                    maximum_slots_per_actor: 42,
                    maximum_total_slots: 42,
                },
            },
        }
    }
    fn fixture() -> SurvivalRecord {
        SurvivalRecord {
            playable: PlayableRecord {
                world_id: [5; 16],
                world: ChunkSnapshot {
                    position: ChunkPos { x: -1, z: 2 },
                    default_state: BlockState(0),
                    entries: vec![
                        (LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(11)),
                        (LocalBlockPos { x: 1, y: 0, z: 0 }, BlockState(12)),
                        (LocalBlockPos { x: 2, y: 0, z: 0 }, BlockState(16)),
                    ],
                },
                actors: ActorRecord {
                    entries: vec![StoredActor {
                        slot: 0,
                        revision: 7,
                        position: BlockPos {
                            x: -16,
                            y: 1,
                            z: 32,
                        },
                        maximum_stack_count: 64,
                        inventory: vec![None; 42],
                    }],
                },
                identities: vec![IdentityEntry {
                    key: [9; 16],
                    slot: 0,
                    revision: 7,
                }],
                motions: vec![],
                resources: None,
            },
            profile: SurvivalProfile {
                binding: [1; 16],
                items: [101, 102, 103, 104, 105, 106, 107],
                states: [0, 11, 12, 13, 14, 15].map(BlockState),
                tool_durability: [11, 19],
                stack_limit: 64,
                protected: vec![BlockState(16)],
            },
            ledger: SurvivalLedger {
                revision: 4,
                source: MaterialUnits { wood: 8, stone: 1 },
                destroyed: MaterialUnits::default(),
                tools: [ToolBudget::default(); 2],
            },
            table: [None; 9],
            ground: StoredGroundState {
                revision: 2,
                tick: 9,
                next_id: 1,
                entries: vec![],
            },
        }
    }

    static SERIAL: AtomicU64 = AtomicU64::new(1);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Result<Self, String> {
            let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
            for _ in 0..32 {
                let n = SERIAL.fetch_add(1, Ordering::Relaxed);
                let path = parent.join(format!(
                    "ironleaf-survival-store-{}-{n}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Ok(Self(path)),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(show(e)),
                }
            }
            Err("bounded fixture allocation".into())
        }
        fn store(&self) -> Result<HostStore, String> {
            HostStore::open(
                &self.0,
                RecordLimits {
                    maximum_bytes: 65536,
                    maximum_entries: 1024,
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
    fn binding() -> SurvivalStoreBinding {
        SurvivalStoreBinding {
            world_id: [5; 16],
            identity_key: [9; 16],
            chunk: ChunkPos { x: -1, z: 2 },
            profile: SurvivalProfile {
                binding: [1; 16],
                items: [101, 102, 103, 104, 105, 106, 107],
                states: [0, 11, 12, 13, 14, 15].map(BlockState),
                tool_durability: [11, 19],
                stack_limit: 64,
                protected: vec![BlockState(16)],
            },
            source: MaterialUnits { wood: 8, stone: 1 },
            protected_positions: vec![(LocalBlockPos { x: 2, y: 0, z: 0 }, BlockState(16))],
        }
    }

    #[test]
    fn prepublication_faults_keep_target_source_and_temp_evidence() -> Result<(), String> {
        for fault in [
            Fault::PartialTemp,
            Fault::BeforeRename,
            Fault::RenameUncertain,
        ] {
            let root = Root::new()?;
            let mut store = root.store()?;
            let r = fixture();
            let before = r.clone();
            let b = binding();
            let l = limits();
            store.commit_survival(&r, &b, None, l).map_err(show)?;
            let old = fs::read(root.0.join("survival.ilpf")).map_err(show)?;
            let outcome = store.commit_survival_inner(&r, &b, Some(1), l, fault);
            assert!(outcome.is_err());
            assert_eq!(r, before);
            assert_eq!(fs::read(root.0.join("survival.ilpf")).map_err(show)?, old);
            let temp = fs::read(root.0.join("survival.ilpf.tmp")).map_err(show)?;
            assert!(
                temp == b"ILSF\x01"
                    || (temp.len() == old.len() && &temp[..13] == b"ILSF\x01\0\0\0\0\0\0\0\x02")
            );
            assert!(matches!(
                store.probe_survival(&b, l),
                Err(SurvivalHostError::Host(HostError::TempExists))
            ));
        }
        Ok(())
    }
    #[test]
    fn unconfirmed_publication_is_visible_not_rollback_or_clean_custody() -> Result<(), String> {
        let root = Root::new()?;
        let mut store = root.store()?;
        let r = fixture();
        let before = r.clone();
        let b = binding();
        let l = limits();
        let receipt = store
            .commit_survival_inner(&r, &b, None, l, Fault::Unconfirmed)
            .map_err(show)?;
        assert_eq!(receipt.durability(), Durability::DirectoryUnconfirmed);
        assert_eq!(receipt.generation(), 1);
        assert_eq!(r, before);
        assert_eq!(
            store
                .probe_survival(&b, l)
                .map_err(show)?
                .ok_or("missing")?
                .generation(),
            1
        );
        assert!(!root.0.join("survival.ilpf.tmp").exists());
        assert!(matches!(
            store.commit_survival(&r, &b, None, l),
            Err(SurvivalHostError::Host(HostError::GenerationConflict {
                expected: None,
                actual: Some(1)
            }))
        ));
        #[cfg(unix)]
        assert_eq!(
            store
                .load_survival(&b, 1, l)
                .map_err(show)?
                .receipt()
                .durability(),
            Durability::FileAndDirectorySynced
        );
        #[cfg(windows)]
        assert!(matches!(
            store.load_survival(&b, 1, l),
            Err(SurvivalHostError::DirectoryUnconfirmed)
        ));
        Ok(())
    }
}
