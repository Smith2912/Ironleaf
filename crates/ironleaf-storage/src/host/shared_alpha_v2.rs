//! Isolated v2 owner under the existing SharedAlpha root/marker namespace.
//! This is a new capability; it never upgrades or rewrites v1 records.
use super::*;
use crate::shared_alpha_v2::{
    AlphaV2Error, AlphaWorldPolicyV2, SharedAlphaRecordV2, decode_v2, encode_v2, validate_v2,
};

#[derive(Debug)]
pub enum SharedV2Error {
    Shared(SharedError),
    Codec(AlphaV2Error),
    PolicyMismatch,
}
impl From<SharedError> for SharedV2Error {
    fn from(value: SharedError) -> Self {
        Self::Shared(value)
    }
}
impl From<AlphaV2Error> for SharedV2Error {
    fn from(value: AlphaV2Error) -> Self {
        Self::Codec(value)
    }
}
#[derive(Debug)]
pub struct SharedV2Inputs {
    pub shared: SharedOpenInputs,
    pub policy: AlphaWorldPolicyV2,
}
#[derive(Debug)]
pub struct SharedV2OpenFailure {
    pub inputs: SharedV2Inputs,
    pub store: Option<HostStore>,
    pub error: SharedV2Error,
}
#[derive(Debug)]
#[must_use = "retain the full proposed V2 record for reconciliation"]
pub struct SharedV2WriteFailure {
    /// Exact owning proposal, including policy and resident ticks. A failed
    /// publication may have changed disk; do not reconstruct or retry from v1.
    pub proposed: SharedAlphaRecordV2,
    pub error: SharedV2Error,
}
#[derive(Debug)]
#[must_use]
pub struct SharedV2FreshFailure {
    owner: V2Store,
    proposed: SharedAlphaRecordV2,
    error: SharedV2Error,
}
impl SharedV2FreshFailure {
    pub fn error(&self) -> &SharedV2Error {
        &self.error
    }
    pub fn proposed(&self) -> &SharedAlphaRecordV2 {
        &self.proposed
    }
}
impl Drop for SharedV2FreshFailure {
    fn drop(&mut self) {
        self.owner.store.retain_reconciliation_marker();
    }
}
#[derive(Debug)]
struct V2Store {
    store: HostStore,
    inputs: SharedV2Inputs,
    generation: Option<u64>,
    frozen: bool,
}
impl Drop for V2Store {
    fn drop(&mut self) {
        self.store.retain_reconciliation_marker();
    }
}
#[derive(Debug)]
#[must_use]
pub struct FreshSharedV2 {
    owner: V2Store,
}
#[derive(Debug)]
#[must_use]
pub struct ResumeBundleV2 {
    owner: V2Store,
    record: SharedAlphaRecordV2,
    receipt: SharedReceipt,
}

fn check(inputs: &SharedV2Inputs, record: &SharedAlphaRecordV2) -> Result<(), SharedV2Error> {
    inputs.policy.validate()?;
    validate_v2(record, inputs.shared.record_limits)?;
    if record.policy != inputs.policy {
        return Err(SharedV2Error::PolicyMismatch);
    }
    inputs
        .shared
        .binding
        .check(&record.record, inputs.shared.record_limits)?;
    Ok(())
}
type V2Opened = (fs::File, u64, SharedAlphaRecordV2, Vec<u8>);
// The returned store and optional loaded record stay together by move.
type V2Loaded = Option<(SharedAlphaRecordV2, SharedReceipt)>;
type V2OpenResult = Result<(V2Store, V2Loaded), Box<SharedV2OpenFailure>>;
fn read_open(
    root: &Path,
    inputs: &SharedV2Inputs,
    sync: bool,
) -> Result<Option<V2Opened>, SharedV2Error> {
    let Some((file, bytes)) = checkpoint_io::open(
        root,
        Namespace::SharedAlpha,
        bound(inputs.shared.record_limits)?,
        sync,
    )
    .map_err(SharedError::from)?
    else {
        return Ok(None);
    };
    let named = fs::symlink_metadata(root.join(TARGET)).map_err(SharedError::from)?;
    if fingerprint(&file.metadata().map_err(SharedError::from)?)? != fingerprint(&named)? {
        return Err(SharedError::TargetChanged.into());
    }
    let (generation, body) =
        checkpoint_io::envelope(&bytes, Namespace::SharedAlpha).map_err(SharedError::from)?;
    let record = decode_v2(body, inputs.shared.record_limits)?;
    check(inputs, &record)?;
    Ok(Some((file, generation, record, bytes)))
}
impl V2Store {
    fn open(inputs: SharedV2Inputs, epoch: Option<u64>) -> V2OpenResult {
        let pre = (|| -> Result<_, SharedV2Error> {
            supported_host()?;
            inputs.policy.validate()?;
            inputs
                .shared
                .binding
                .validate(inputs.shared.record_limits)?;
            if inputs.policy.world_id != inputs.shared.binding.world_id
                || inputs.shared.protected_roots.len() > 32
                || epoch == Some(0)
            {
                return Err(SharedError::InvalidBinding.into());
            }
            let roots: Vec<&Path> = inputs
                .shared
                .protected_roots
                .iter()
                .map(PathBuf::as_path)
                .collect();
            let root = if epoch.is_some() {
                validate_root_path(&inputs.shared.root, &roots)
            } else {
                validate_fresh_root(&inputs.shared.root, &roots)
            }
            .map_err(|_| SharedError::Root)?;
            let before = inspect(&root, false, epoch.is_some())?;
            // Refuse absent/v1/mismatched record before HostStore creates a marker.
            let preflight_bytes = if let Some(expected) = epoch {
                let (_, actual, _, bytes) =
                    read_open(&root, &inputs, false)?.ok_or(SharedError::Missing)?;
                if actual != expected {
                    return Err(SharedError::GenerationMismatch.into());
                }
                Some(bytes)
            } else {
                None
            };
            Ok((root, before, preflight_bytes))
        })();
        let (root, before, preflight_bytes) = match pre {
            Ok(value) => value,
            Err(error) => {
                return Err(Box::new(SharedV2OpenFailure {
                    inputs,
                    store: None,
                    error,
                }));
            }
        };
        let mut store = match HostStore::open(&root, inputs.shared.host_limits) {
            Ok(value) => value,
            Err(error) => {
                return Err(Box::new(SharedV2OpenFailure {
                    inputs,
                    store: None,
                    error: SharedError::from(error).into(),
                }));
            }
        };
        let checked = (|| -> Result<_, SharedV2Error> {
            if inspect(&root, true, epoch.is_some())? != before {
                return Err(SharedError::TargetChanged.into());
            }
            verify_marker(&store)?;
            let loaded = if let Some(expected) = epoch {
                let (file, generation, record, bytes) =
                    read_open(&root, &inputs, true)?.ok_or(SharedError::Missing)?;
                if generation != expected {
                    return Err(SharedError::GenerationMismatch.into());
                }
                if preflight_bytes.as_ref() != Some(&bytes) {
                    return Err(SharedError::TargetChanged.into());
                }
                file.sync_all().map_err(SharedError::from)?;
                let durability = directory_durability(&root);
                if durability != Durability::FileAndDirectorySynced {
                    return Err(SharedError::DirectoryUnconfirmed.into());
                }
                if inspect(&root, true, true)? != before {
                    return Err(SharedError::TargetChanged.into());
                }
                verify_marker(&store)?;
                Some((
                    record,
                    SharedReceipt {
                        world_id: inputs.shared.binding.world_id,
                        report: CommitReport {
                            generation,
                            durability,
                        },
                    },
                ))
            } else {
                None
            };
            Ok(loaded)
        })();
        match checked {
            Ok(loaded) => {
                store.retain_reconciliation_marker();
                Ok((
                    Self {
                        store,
                        inputs,
                        generation: epoch,
                        frozen: false,
                    },
                    loaded,
                ))
            }
            Err(error) => {
                store.retain_reconciliation_marker();
                Err(Box::new(SharedV2OpenFailure {
                    inputs,
                    store: Some(store),
                    error,
                }))
            }
        }
    }
    fn commit(
        &mut self,
        record: &SharedAlphaRecordV2,
        expected: Option<u64>,
    ) -> Result<SharedReceipt, SharedV2Error> {
        self.commit_inner(record, expected, Fault::None)
    }
    fn commit_inner(
        &mut self,
        record: &SharedAlphaRecordV2,
        expected: Option<u64>,
        fault: Fault,
    ) -> Result<SharedReceipt, SharedV2Error> {
        if self.frozen {
            return Err(SharedError::Frozen.into());
        }
        let outcome = (|| -> Result<_, SharedV2Error> {
            check(&self.inputs, record)?;
            if self.generation != expected {
                return Err(SharedError::GenerationMismatch.into());
            }
            verify_marker(&self.store)?;
            inspect(&self.store.root, true, expected.is_some())?;
            let mut current = read_open(&self.store.root, &self.inputs, false)?;
            let actual = current.as_ref().map(|(_, generation, _, _)| *generation);
            if actual != expected {
                return Err(SharedError::GenerationMismatch.into());
            }
            let identity = current
                .as_ref()
                .map(|(file, _, _, _)| {
                    file.metadata()
                        .map_err(SharedError::from)
                        .and_then(|m| fingerprint(&m))
                })
                .transpose()?;
            let generation = actual
                .unwrap_or(0)
                .checked_add(1)
                .ok_or(SharedError::InvalidGeneration)?;
            let body = encode_v2(record, self.inputs.shared.record_limits)?;
            verify_marker(&self.store)?;
            if inspect(&self.store.root, true, expected.is_some())? != identity {
                return Err(SharedError::TargetChanged.into());
            }
            if let Some((file, _, _, original)) = current.as_mut() {
                let observed = checkpoint_io::reread(
                    file,
                    bound(self.inputs.shared.record_limits)?,
                    Namespace::SharedAlpha,
                )
                .map_err(SharedError::from)?;
                if observed.as_slice() != original.as_slice() {
                    return Err(SharedError::TargetChanged.into());
                }
                verify_marker(&self.store)?;
                if inspect(&self.store.root, true, true)? != identity {
                    return Err(SharedError::TargetChanged.into());
                }
            }
            self.store.retain_reconciliation_marker();
            let report = checkpoint_io::publish(
                &self.store.root,
                Namespace::SharedAlpha,
                generation,
                &body,
                fault,
            )
            .map_err(SharedError::from)?;
            if report.durability != Durability::FileAndDirectorySynced {
                return Err(SharedError::DirectoryUnconfirmed.into());
            }
            inspect(&self.store.root, true, true)?;
            verify_marker(&self.store)?;
            let (_, published_generation, published, _) =
                read_open(&self.store.root, &self.inputs, false)?.ok_or(SharedError::Missing)?;
            if published_generation != generation || &published != record {
                return Err(SharedError::TargetChanged.into());
            }
            Ok(SharedReceipt {
                world_id: self.inputs.shared.binding.world_id,
                report,
            })
        })();
        match outcome {
            Ok(receipt) => {
                self.generation = Some(receipt.generation());
                Ok(receipt)
            }
            Err(error) => {
                self.frozen = true;
                self.store.retain_reconciliation_marker();
                Err(error)
            }
        }
    }
}

pub fn open_fresh_v2(inputs: SharedV2Inputs) -> Result<FreshSharedV2, Box<SharedV2OpenFailure>> {
    V2Store::open(inputs, None).map(|(owner, _)| FreshSharedV2 { owner })
}
#[derive(Debug)]
#[must_use]
pub struct SharedV2ResumeFailure {
    open: Option<Box<SharedV2OpenFailure>>,
    missing_owner: Option<V2Store>,
}
impl SharedV2ResumeFailure {
    pub fn open_error(&self) -> Option<&SharedV2OpenFailure> {
        self.open.as_deref()
    }
    pub fn missing_record(&self) -> bool {
        self.missing_owner.is_some()
    }
}
pub fn open_resume_v2(
    inputs: SharedV2Inputs,
    epoch: u64,
) -> Result<ResumeBundleV2, Box<SharedV2ResumeFailure>> {
    let (owner, loaded) = V2Store::open(inputs, Some(epoch)).map_err(|error| {
        Box::new(SharedV2ResumeFailure {
            open: Some(error),
            missing_owner: None,
        })
    })?;
    match loaded {
        Some((record, receipt)) => Ok(ResumeBundleV2 {
            owner,
            record,
            receipt,
        }),
        None => Err(Box::new(SharedV2ResumeFailure {
            open: None,
            missing_owner: Some(owner),
        })),
    }
}
impl FreshSharedV2 {
    pub fn initialize(
        mut self,
        proposed: SharedAlphaRecordV2,
    ) -> Result<ResumeBundleV2, Box<SharedV2FreshFailure>> {
        match self.owner.commit(&proposed, None) {
            Ok(receipt) => Ok(ResumeBundleV2 {
                owner: self.owner,
                record: proposed,
                receipt,
            }),
            Err(error) => Err(Box::new(SharedV2FreshFailure {
                owner: self.owner,
                proposed,
                error,
            })),
        }
    }
}
impl ResumeBundleV2 {
    pub fn record(&self) -> &SharedAlphaRecordV2 {
        &self.record
    }
    pub fn generation(&self) -> u64 {
        self.receipt.generation()
    }
    /// Sample this retained owner's current state and named checkpoint.
    /// Success means the owner was not frozen, its in-memory generation and
    /// receipt agreed, the exact writer marker was observed, and the bounded
    /// named V2 record matched this bundle during this check. This is not a
    /// durability, future availability, exclusive-access, native or readiness
    /// guarantee; filesystem state can change immediately after observation.
    /// Failure returns the actual error without altering this bundle or its marker.
    pub fn observe_current(&self) -> Result<(), SharedV2Error> {
        if self.owner.frozen {
            return Err(SharedError::Frozen.into());
        }
        let expected = self.receipt.generation();
        if self.owner.generation != Some(expected) {
            return Err(SharedError::GenerationMismatch.into());
        }
        verify_marker(&self.owner.store)?;
        let before = inspect(&self.owner.store.root, true, true)?;
        let (mut file, generation, record, original) =
            read_open(&self.owner.store.root, &self.owner.inputs, false)?
                .ok_or(SharedError::Missing)?;
        if generation != expected || record != self.record {
            return Err(SharedError::TargetChanged.into());
        }
        let observed = checkpoint_io::reread(
            &mut file,
            bound(self.owner.inputs.shared.record_limits)?,
            Namespace::SharedAlpha,
        )
        .map_err(SharedError::from)?;
        if observed != original || inspect(&self.owner.store.root, true, true)? != before {
            return Err(SharedError::TargetChanged.into());
        }
        verify_marker(&self.owner.store)?;
        Ok(())
    }
    /// Low-level bound storage only. A live owner must derive proposals under
    /// its own authority; this does not authenticate or authorize actions.
    /// On any returned failure the exact owning V2 proposal is returned and
    /// this bundle stays frozen at its prior in-memory record/generation.
    /// Disk may contain an incomplete or newly published record; neither a
    /// retry, fresh fallback nor baseline acknowledgement follows from failure.
    pub fn persist(
        &mut self,
        proposed: SharedAlphaRecordV2,
        expected: u64,
    ) -> Result<SharedReceipt, Box<SharedV2WriteFailure>> {
        self.persist_inner(proposed, expected, Fault::None)
    }
    fn persist_inner(
        &mut self,
        proposed: SharedAlphaRecordV2,
        expected: u64,
        fault: Fault,
    ) -> Result<SharedReceipt, Box<SharedV2WriteFailure>> {
        match self.owner.commit_inner(&proposed, Some(expected), fault) {
            Ok(receipt) => {
                self.record = proposed;
                self.receipt = SharedReceipt {
                    world_id: receipt.world_id,
                    report: receipt.report,
                };
                Ok(receipt)
            }
            Err(error) => Err(Box::new(SharedV2WriteFailure { proposed, error })),
        }
    }
}

#[cfg(all(test, unix))]
mod failure_custody_tests {
    use super::*;
    use crate::{
        actors::{ActorRecord, StoredActor, StoredStack, StoredToolWear},
        playable::{IdentityEntry, MotionEntry, PlayableRecord},
        resources::{StoredGroundItem, StoredGroundState},
        shared_alpha_record::{MaterialUnits, SurvivalLedger, SurvivalProfile, ToolBudget},
        shared_alpha_v2::{AlphaBiomeV2, AlphaDimensionV2, OriginalGenerationV2, ResidentTickV2},
    };
    use ironleaf_model::{BlockPos, BlockState, ChunkPos};
    use ironleaf_world::ChunkSnapshot;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn fixture() -> SharedAlphaRecordV2 {
        let stack = |item, count| StoredStack {
            item,
            count,
            wear: None,
        };
        let mut inventory = vec![None; 42];
        inventory[0] = Some(StoredStack {
            item: 106,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 3,
                maximum: 11,
            }),
        });
        inventory[41] = Some(stack(103, 2));
        let mut table = [None; 9];
        table[0] = Some(stack(103, 2));
        SharedAlphaRecordV2 {
            policy: AlphaWorldPolicyV2 {
                world_id: [5; 16],
                policy_id: [6; 16],
                protocol_version: 777,
                dimension: AlphaDimensionV2::Overworld,
                biome: AlphaBiomeV2::Plains,
                dimension_id: 0,
                biome_id: 0,
                minimum_y: -64,
                height: 384,
                sea_level: 63,
                join_seed: 73,
                generation_kind: OriginalGenerationV2::FixedYardV1,
                generation_seed: Some(42),
                generation_settings: [8; 32],
                motion_profile_bits: [0.42f64, 0.08, 0.98, 1.2].map(f64::to_bits),
                scheduler_version: 1,
            },
            resident_ticks: vec![ResidentTickV2 {
                identity: [1; 16],
                actor_slot: 0,
                tick: 9,
            }],
            record: SharedAlphaRecord {
                playable: PlayableRecord {
                    world_id: [5; 16],
                    world: ChunkSnapshot {
                        position: ChunkPos { x: 0, z: 0 },
                        default_state: BlockState(0),
                        entries: vec![],
                    },
                    actors: ActorRecord {
                        entries: vec![StoredActor {
                            slot: 0,
                            revision: 0,
                            position: BlockPos { x: 0, y: 1, z: 0 },
                            maximum_stack_count: 64,
                            inventory,
                        }],
                    },
                    identities: vec![IdentityEntry {
                        key: [1; 16],
                        slot: 0,
                        revision: 0,
                    }],
                    motions: vec![MotionEntry {
                        slot: 0,
                        revision: 0,
                        position_bits: [0.5f64, 1.0, 0.5].map(f64::to_bits),
                        vertical_velocity_bits: 0f64.to_bits(),
                        flags: 1,
                        jump_delay: 0,
                    }],
                    resources: None,
                },
                profile: SurvivalProfile {
                    binding: [1; 16],
                    items: [101, 102, 103, 104, 105, 106, 107],
                    states: [0, 11, 12, 13, 14, 15].map(BlockState),
                    tool_durability: [11, 19],
                    stack_limit: 64,
                    protected: vec![],
                },
                ledger: SurvivalLedger {
                    revision: 4,
                    source: MaterialUnits { wood: 12, stone: 3 },
                    destroyed: MaterialUnits::default(),
                    tools: [
                        ToolBudget {
                            issued: 1,
                            broken: 0,
                            issued_wear: 11,
                            spent_wear: 3,
                        },
                        ToolBudget::default(),
                    ],
                },
                table,
                table_owner: Some([1; 16]),
                ground: StoredGroundState {
                    revision: 2,
                    tick: 9,
                    next_id: 2,
                    entries: vec![StoredGroundItem {
                        id: 1,
                        position: BlockPos { x: 0, y: 1, z: 0 },
                        stack: stack(105, 3),
                        available_at: 10,
                    }],
                },
            },
        }
    }

    fn proposal(initial: &SharedAlphaRecordV2) -> Result<SharedAlphaRecordV2, String> {
        let mut proposed = initial.clone();
        proposed.resident_ticks[0].tick += 1;
        proposed.record.ground.tick += 1;
        proposed.record.ground.revision += 1;
        proposed.record.ground.entries[0].available_at += 1;
        let actor = &mut proposed.record.playable.actors.entries[0];
        actor.inventory[41]
            .as_mut()
            .ok_or("missing cursor fixture")?
            .count -= 1;
        actor.inventory[0]
            .as_mut()
            .and_then(|stack| stack.wear.as_mut())
            .ok_or("missing worn tool fixture")?
            .damage += 1;
        proposed.record.table[0]
            .as_mut()
            .ok_or("missing table fixture")?
            .count += 1;
        proposed.record.ledger.tools[0].spent_wear += 1;
        proposed.record.ledger.revision += 1;
        Ok(proposed)
    }

    fn fresh() -> Result<(PathBuf, SharedV2Inputs), String> {
        let root = std::env::temp_dir().join(format!(
            "ironleaf-v2-failure-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).map_err(|e| e.to_string())?;
        let value = fixture();
        let inputs = SharedV2Inputs {
            shared: SharedOpenInputs {
                root: root.clone(),
                protected_roots: vec![],
                binding: SharedBinding {
                    world_id: value.record.playable.world_id,
                    identities: vec![[1; 16]],
                    chunk: value.record.playable.world.position,
                    profile: value.record.profile.clone(),
                    source: value.record.ledger.source,
                    protected_positions: vec![],
                },
                host_limits: crate::RecordLimits {
                    maximum_bytes: 65536,
                    maximum_entries: 1024,
                },
                record_limits: limits(),
            },
            policy: value.policy,
        };
        Ok((root, inputs))
    }

    fn limits() -> crate::shared_alpha_record::SurvivalLimits {
        use crate::{actors::ActorRecordLimits, playable::PlayableLimits};
        use ironleaf_world::snapshot::SnapshotLimits;
        crate::shared_alpha_record::SurvivalLimits {
            maximum_bytes: 65536,
            maximum_ground_items: 16,
            maximum_tool_durability: 100,
            playable: PlayableLimits {
                maximum_bytes: 64000,
                maximum_identities: 2,
                world: SnapshotLimits {
                    maximum_bytes: 16000,
                    maximum_entries: 1024,
                },
                actors: ActorRecordLimits {
                    maximum_bytes: 4096,
                    maximum_actors: 2,
                    maximum_slots_per_actor: 42,
                    maximum_total_slots: 84,
                },
            },
        }
    }

    fn cleanup(root: &Path) -> Result<(), String> {
        // Exact synthetic files only, after every retained owner is dropped.
        for name in [
            ".ironleaf-writer.lock",
            "shared-alpha.ilxf",
            "shared-alpha.ilxf.tmp",
        ] {
            let path = root.join(name);
            if path.exists() {
                fs::remove_file(path).map_err(|e| e.to_string())?;
            }
        }
        fs::remove_dir(root).map_err(|e| e.to_string())
    }

    #[test]
    fn partial_unknown_and_unconfirmed_persist_return_complete_v2_proposal() -> Result<(), String> {
        for (index, fault) in [
            Fault::PartialTemp,
            Fault::RenameUncertain,
            Fault::Unconfirmed,
        ]
        .into_iter()
        .enumerate()
        {
            let (root, inputs) = fresh()?;
            let initial = fixture();
            let proposed = proposal(&initial)?;
            validate_v2(&proposed, limits()).map_err(|e| format!("{e:?}"))?;
            let mut bundle = open_fresh_v2(inputs)
                .map_err(|e| format!("{e:?}"))?
                .initialize(initial.clone())
                .map_err(|e| format!("{e:?}"))?;
            let original = fs::read(root.join(TARGET)).map_err(|e| e.to_string())?;
            let failure = bundle
                .persist_inner(proposed.clone(), 1, fault)
                .err()
                .ok_or("injected persistence fault accepted")?;
            match index {
                0 => assert!(matches!(
                    &failure.error,
                    SharedV2Error::Shared(SharedError::Host(_))
                )),
                1 => assert!(matches!(
                    &failure.error,
                    SharedV2Error::Shared(SharedError::PublicationUncertain)
                )),
                2 => assert!(matches!(
                    &failure.error,
                    SharedV2Error::Shared(SharedError::DirectoryUnconfirmed)
                )),
                _ => return Err("unexpected fault index".into()),
            }
            assert_eq!(failure.proposed, proposed);
            assert_eq!(bundle.record(), &initial);
            assert_eq!(bundle.generation(), 1);
            assert_eq!(bundle.owner.generation, Some(1));
            assert!(bundle.owner.frozen);
            assert!(root.join(".ironleaf-writer.lock").is_file());
            let target = fs::read(root.join(TARGET)).map_err(|e| e.to_string())?;
            let temporary = root.join("shared-alpha.ilxf.tmp");
            if index == 2 {
                // Rename happened, but no verified durable receipt was returned.
                let (generation, body) = checkpoint_io::envelope(&target, Namespace::SharedAlpha)
                    .map_err(|e| format!("{e:?}"))?;
                assert_eq!(generation, 2);
                assert_eq!(
                    decode_v2(body, limits()).map_err(|e| format!("{e:?}"))?,
                    proposed
                );
                assert!(!temporary.exists());
            } else {
                // RenameUncertain is the existing simulation: no actual rename.
                assert_eq!(target, original);
                let pending = fs::read(&temporary).map_err(|e| e.to_string())?;
                if index == 0 {
                    assert_eq!(pending, b"ILXF\x01");
                } else {
                    let (generation, body) =
                        checkpoint_io::envelope(&pending, Namespace::SharedAlpha)
                            .map_err(|e| format!("{e:?}"))?;
                    assert_eq!(generation, 2);
                    assert_eq!(
                        decode_v2(body, limits()).map_err(|e| format!("{e:?}"))?,
                        proposed
                    );
                }
            }
            let pending = fs::read(&temporary).ok();
            let retry = bundle
                .persist(proposed.clone(), 1)
                .err()
                .ok_or("frozen owner retried publication")?;
            assert!(matches!(
                &retry.error,
                SharedV2Error::Shared(SharedError::Frozen)
            ));
            assert_eq!(retry.proposed, proposed);
            assert_eq!(
                fs::read(root.join(TARGET)).map_err(|e| e.to_string())?,
                target
            );
            assert_eq!(fs::read(&temporary).ok(), pending);
            drop(bundle);
            assert!(root.join(".ironleaf-writer.lock").is_file());
            cleanup(&root)?;
        }
        Ok(())
    }

    #[test]
    fn refused_proposals_retain_full_fields_and_freeze_without_publication() -> Result<(), String> {
        use crate::resources::ResourceRecordError;
        use crate::shared_alpha_record::SurvivalError;

        for case in 0..6 {
            let (root, inputs) = fresh()?;
            let initial = fixture();
            let mut proposed = proposal(&initial)?;
            let mut bundle = open_fresh_v2(inputs)
                .map_err(|e| format!("{e:?}"))?
                .initialize(initial.clone())
                .map_err(|e| format!("{e:?}"))?;
            let expected = if case == 5 { 2 } else { 1 };
            match case {
                0 => proposed.policy.join_seed += 1,
                1 => proposed.resident_ticks[0].tick = proposed.record.ground.tick + 1,
                2 => proposed.resident_ticks[0].identity = [2; 16],
                3 => {
                    bundle
                        .owner
                        .inputs
                        .shared
                        .record_limits
                        .maximum_ground_items = 0
                }
                4 => proposed.record.ledger.destroyed.wood += 1,
                _ => {}
            }
            let original = fs::read(root.join(TARGET)).map_err(|e| e.to_string())?;
            let failure = bundle
                .persist(proposed.clone(), expected)
                .err()
                .ok_or("invalid proposal accepted")?;
            match case {
                0 => assert!(matches!(&failure.error, SharedV2Error::PolicyMismatch)),
                1 => assert!(matches!(
                    &failure.error,
                    SharedV2Error::Codec(AlphaV2Error::Tick)
                )),
                2 => assert!(matches!(
                    &failure.error,
                    SharedV2Error::Codec(AlphaV2Error::Identity)
                )),
                3 => assert!(matches!(
                    &failure.error,
                    SharedV2Error::Codec(AlphaV2Error::Record(SurvivalError::Resource(
                        ResourceRecordError::GroundLimit
                    )))
                )),
                4 => assert!(matches!(
                    &failure.error,
                    SharedV2Error::Codec(AlphaV2Error::Record(SurvivalError::Resource(
                        ResourceRecordError::MaterialBudget
                    )))
                )),
                5 => assert!(matches!(
                    &failure.error,
                    SharedV2Error::Shared(SharedError::GenerationMismatch)
                )),
                _ => return Err("unexpected refusal case".into()),
            }
            assert_eq!(failure.proposed, proposed);
            assert_eq!(bundle.record(), &initial);
            assert_eq!(bundle.generation(), 1);
            assert!(bundle.owner.frozen);
            assert_eq!(
                fs::read(root.join(TARGET)).map_err(|e| e.to_string())?,
                original
            );
            assert!(!root.join("shared-alpha.ilxf.tmp").exists());
            let retry = bundle
                .persist(initial.clone(), 1)
                .err()
                .ok_or("refused proposal did not freeze owner")?;
            assert!(matches!(
                &retry.error,
                SharedV2Error::Shared(SharedError::Frozen)
            ));
            assert_eq!(retry.proposed, initial);
            drop(bundle);
            assert!(root.join(".ironleaf-writer.lock").is_file());
            cleanup(&root)?;
        }
        Ok(())
    }
}
