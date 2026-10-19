//! Explicit source persistence operations. Probe/close are never sync receipts.
//! These APIs do not grant launch, identity, session or I/O containment authority.
//! Legacy world-only checkpoints remain explicit here. Native session entrypoints
//! use session_custody::SessionStore to save actor/cursor/identity coherently.
use ironleaf_host::session_custody::MAXIMUM_WORLD_ENTRIES;
use ironleaf_integration::{
    edit_owner::ChunkEditor,
    world_checkpoint::{
        WorldAdmission, WorldAdmissionFailure, WorldCheckpointError, WorldCheckpointOwner,
        WorldCheckpointParts, WorldFinishBlocked, WorldLoadFailure,
    },
};
use ironleaf_model::ChunkPos;
use ironleaf_storage::{
    RecordLimits,
    actors::ActorRecordLimits,
    host::{HostError, HostStore},
    playable::PlayableLimits,
};
use ironleaf_world::snapshot::SnapshotLimits;
use std::{path::Path, time::Instant};
pub type TerminalStore = HostStore;
pub const LIMITS: PlayableLimits = PlayableLimits {
    maximum_bytes: 65536,
    maximum_identities: 0,
    world: SnapshotLimits {
        maximum_bytes: 65500,
        maximum_entries: MAXIMUM_WORLD_ENTRIES,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 9,
        maximum_actors: 0,
        maximum_slots_per_actor: 0,
        maximum_total_slots: 0,
    },
};
#[derive(Debug)]
pub enum OpenWorldError {
    Fresh(ironleaf_storage::fresh_root::FreshRootError),
    Resume(ironleaf_storage::resume_root::ResumeRootError),
    Store(HostError),
    Probe(ironleaf_storage::host::playable::PlayableHostError),
    ExpectedEpoch,
}
#[derive(Debug)]
pub struct ResumeBlocked {
    pub store: HostStore,
    pub error: OpenWorldError,
}
/// Existing empty root only; provisioning is a separate exclusive operation.
pub fn open_fresh(root: &Path, protected: &[&Path]) -> Result<HostStore, OpenWorldError> {
    ironleaf_storage::fresh_root::validate_fresh_root(root, protected)
        .map_err(OpenWorldError::Fresh)?;
    HostStore::open(
        root,
        RecordLimits {
            maximum_bytes: 65536,
            maximum_entries: MAXIMUM_WORLD_ENTRIES,
        },
    )
    .map_err(OpenWorldError::Store)
}
/// Preflight, locked content-only probe, explicit comparison, then strict load
/// with its actual new sync barrier. No missing-data regeneration or epoch guess.
#[allow(clippy::result_large_err)]
pub fn open_resume(
    root: &Path,
    protected: &[&Path],
    namespace: [u8; 16],
    epoch: u64,
) -> Result<WorldCheckpointOwner, ResumeFailure> {
    ironleaf_storage::resume_root::validate_resume_root(root, protected)
        .map_err(|error| ResumeFailure::Preflight(OpenWorldError::Resume(error)))?;
    let store = HostStore::open(
        root,
        RecordLimits {
            maximum_bytes: 65536,
            maximum_entries: MAXIMUM_WORLD_ENTRIES,
        },
    )
    .map_err(|error| ResumeFailure::Preflight(OpenWorldError::Store(error)))?;
    let checked = (|| {
        let visible = store
            .probe_playable(LIMITS)
            .map_err(OpenWorldError::Probe)?
            .ok_or(OpenWorldError::ExpectedEpoch)?;
        if epoch == 0 || visible.world_id() != namespace || visible.generation() != epoch {
            return Err(OpenWorldError::ExpectedEpoch);
        }
        Ok(())
    })();
    if let Err(error) = checked {
        return Err(ResumeFailure::Locked(ResumeBlocked { store, error }));
    }
    WorldCheckpointOwner::load(store, namespace, epoch, ChunkPos { x: 0, z: 0 }, LIMITS)
        .map_err(ResumeFailure::Load)
}
#[derive(Debug)]
pub enum ResumeFailure {
    Preflight(OpenWorldError),
    Locked(ResumeBlocked),
    Load(WorldLoadFailure),
}
#[derive(Debug)]
pub enum TerminalBlocked {
    Admission(WorldAdmissionFailure),
    Owner {
        owner: WorldCheckpointOwner,
        error: WorldCheckpointError,
    },
    Finish(WorldFinishBlocked),
    Deadline(WorldCheckpointOwner),
}
impl TerminalBlocked {
    /// Retain the already-owned disk fence, not an unsaved-data durability claim.
    pub fn retain_reconciliation_marker(&mut self) {
        match self {
            Self::Owner { owner, .. } | Self::Deadline(owner) => {
                owner.retain_reconciliation_marker()
            }
            Self::Finish(blocked) => blocked.owner.retain_reconciliation_marker(),
            Self::Admission(blocked) => blocked.incoming.store.retain_reconciliation_marker(),
        }
    }
    /// Only actual owner acknowledgement can confirm sync; failure/close/probe
    /// or an editor generation alone never supplies confirmation.
    pub fn confirmed_sync(&self) -> bool {
        match self {
            Self::Owner { owner, .. } | Self::Deadline(owner) => owner.is_confirmed(),
            Self::Finish(blocked) => blocked.owner.is_confirmed(),
            Self::Admission(_) => false,
        }
    }
}
/// Return the terminal editor to its original lock/namespace/epoch. Reclaim does
/// not infer durability; only the next actual checkpoint receipt can confirm it.
#[allow(clippy::result_large_err)]
pub fn checkpoint_terminal(
    store: HostStore,
    editor: ChunkEditor,
    namespace: [u8; 16],
    epoch: Option<u64>,
    deadline: Instant,
) -> Result<WorldCheckpointParts, TerminalBlocked> {
    let mut owner =
        WorldCheckpointOwner::reclaim(WorldAdmission { store, editor }, namespace, epoch, LIMITS)
            .map_err(TerminalBlocked::Admission)?;
    if Instant::now() >= deadline {
        return Err(TerminalBlocked::Deadline(owner));
    }
    if let Err(error) = owner.checkpoint() {
        return Err(TerminalBlocked::Owner { owner, error });
    }
    // Cooperative expiry after blocking I/O is still a failure for this session.
    // Any real receipt already obtained remains recorded in this owned object;
    // it does not extend the deadline or establish host I/O containment.
    if Instant::now() >= deadline {
        return Err(TerminalBlocked::Deadline(owner));
    }
    owner.finish().map_err(TerminalBlocked::Finish)
}

#[derive(Debug)]
pub enum ResumeStageBlocked {
    Preview {
        owner: WorldCheckpointOwner,
        error: String,
    },
    Finish(WorldFinishBlocked),
}
/// Holds original loaded world/lock while rendering a bounded preview. Failure
/// returns that entire owner. Success transfers one equivalent world to gameplay
/// and keeps its original store/epoch; no player state is loaded from disk.
#[allow(clippy::result_large_err)]
pub fn stage_resume(
    owner: WorldCheckpointOwner,
) -> Result<
    (
        ironleaf_java::configuration_exchange::ConfigurationExchange,
        ironleaf_host::candidate_bootstrap::CandidateBootstrap,
        HostStore,
        u64,
    ),
    ResumeStageBlocked,
> {
    if !owner.is_confirmed() {
        return Err(ResumeStageBlocked::Preview {
            owner,
            error: "loaded world not confirmed".into(),
        });
    }
    let (configuration, bootstrap) = match crate::assembly::assemble_from_world(owner.editor()) {
        Ok(value) => value,
        Err(error) => return Err(ResumeStageBlocked::Preview { owner, error }),
    };
    let parts = owner.finish().map_err(ResumeStageBlocked::Finish)?;
    drop(parts.editor); // equivalent preview accepted; only its editor becomes live
    Ok((configuration, bootstrap, parts.store, parts.generation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::{BlockPos, BlockState};
    use ironleaf_sim::BlockCommand;
    use ironleaf_world::ChunkSnapshot;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
        time::Duration,
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Result<Self, String> {
            let base = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
            for _ in 0..32 {
                let path = base.join(format!(
                    "ironleaf-terminal-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Ok(Self(path)),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(show(e)),
                }
            }
            Err("owned fixture limit".into())
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn show(e: impl std::fmt::Debug) -> String {
        format!("{e:?}")
    }
    fn editor() -> Result<ChunkEditor, String> {
        ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(2),
                entries: Vec::new(),
            },
            264,
        )
        .map_err(show)
    }
    fn command() -> BlockCommand {
        BlockCommand {
            position: BlockPos { x: 1, y: 1, z: 1 },
            expected: BlockState(2),
            replacement: BlockState(9),
        }
    }
    #[cfg(unix)]
    #[test]
    fn terminal_save_and_strict_resume_preserve_only_world_with_actual_barrier()
    -> Result<(), String> {
        let root = Root::new()?;
        let store = open_fresh(&root.0, &[]).map_err(show)?;
        let parts = checkpoint_terminal(
            store,
            editor()?,
            [7; 16],
            None,
            Instant::now() + Duration::from_secs(1),
        )
        .map_err(show)?;
        assert_eq!(parts.generation, 1);
        drop(parts);
        let mut owner = open_resume(&root.0, &[], [7; 16], 1).map_err(show)?;
        owner.apply_changed(command()).map_err(show)?;
        owner.checkpoint().map_err(show)?;
        let parts = owner.finish().map_err(show)?;
        assert_eq!(parts.generation, 2);
        let record = parts
            .store
            .load_playable([7; 16], 2, LIMITS)
            .map_err(show)?;
        assert!(record.record().actors.entries.is_empty());
        assert!(record.record().identities.is_empty());
        drop(record);
        let store = parts.store;
        let edited = parts.editor;
        // Matching generation alone is not confirmation; terminal reclaim saves
        // anew and must return epoch3 with another real publication barrier.
        let parts = checkpoint_terminal(
            store,
            edited,
            [7; 16],
            Some(2),
            Instant::now() + Duration::from_secs(1),
        )
        .map_err(show)?;
        assert_eq!(parts.generation, 3);
        assert_eq!(
            parts.editor.block(command().position).map_err(show)?,
            BlockState(9)
        );
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn wrong_epoch_namespace_unknown_temp_and_deadline_do_not_overwrite() -> Result<(), String> {
        let root = Root::new()?;
        let store = open_fresh(&root.0, &[]).map_err(show)?;
        let parts = checkpoint_terminal(
            store,
            editor()?,
            [7; 16],
            None,
            Instant::now() + Duration::from_secs(1),
        )
        .map_err(show)?;
        drop(parts);
        let before = fs::read(root.0.join("playable.ilpf")).map_err(show)?;
        for (namespace, epoch) in [([8; 16], 1), ([7; 16], 2)] {
            let failed = open_resume(&root.0, &[], namespace, epoch)
                .err()
                .ok_or("mismatch accepted")?;
            assert!(matches!(failed, ResumeFailure::Locked(_)));
            assert!(root.0.join(".ironleaf-writer.lock").exists());
            drop(failed);
            assert_eq!(
                fs::read(root.0.join("playable.ilpf")).map_err(show)?,
                before
            );
        }
        fs::write(root.0.join("playable.ilpf.tmp"), b"preserve").map_err(show)?;
        assert!(matches!(
            open_resume(&root.0, &[], [7; 16], 1),
            Err(ResumeFailure::Preflight(_))
        ));
        assert_eq!(
            fs::read(root.0.join("playable.ilpf.tmp")).map_err(show)?,
            b"preserve"
        );
        let fresh = Root::new()?;
        let store = open_fresh(&fresh.0, &[]).map_err(show)?;
        let failure = checkpoint_terminal(store, editor()?, [7; 16], None, Instant::now())
            .err()
            .ok_or("expired save ran")?;
        assert!(matches!(failure, TerminalBlocked::Deadline(_)));
        assert!(fresh.0.join(".ironleaf-writer.lock").exists());
        assert!(!fresh.0.join("playable.ilpf").exists());
        Ok(())
    }
    #[test]
    fn storage_error_retains_frozen_dirty_owner_and_lock() -> Result<(), String> {
        let root = Root::new()?;
        let store = open_fresh(&root.0, &[]).map_err(show)?;
        fs::write(root.0.join("playable.ilpf.tmp"), b"uncertain sentinel").map_err(show)?;
        let failure = checkpoint_terminal(
            store,
            editor()?,
            [7; 16],
            None,
            Instant::now() + Duration::from_secs(1),
        )
        .err()
        .ok_or("temp replaced")?;
        let TerminalBlocked::Owner { owner, .. } = failure else {
            return Err("owner not returned".into());
        };
        assert!(owner.is_frozen());
        assert!(owner.editor().is_dirty());
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert_eq!(
            fs::read(root.0.join("playable.ilpf.tmp")).map_err(show)?,
            b"uncertain sentinel"
        );
        assert!(owner.finish().is_err());
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn resumed_staging_preserves_saved_edits_and_selects_supported_disposable_spawn()
    -> Result<(), String> {
        let root = Root::new()?;
        let (_, bootstrap) = crate::assembly::assemble()?;
        let store = open_fresh(&root.0, &[]).map_err(show)?;
        let parts = checkpoint_terminal(
            store,
            bootstrap.into_world_editor().map_err(show)?,
            crate::config::WORLD_NAMESPACE,
            None,
            Instant::now() + Duration::from_secs(2),
        )
        .map_err(show)?;
        drop(parts);
        let mut owner =
            open_resume(&root.0, &[], crate::config::WORLD_NAMESPACE, 1).map_err(show)?;
        owner
            .apply_changed(BlockCommand {
                position: BlockPos { x: 8, y: 1, z: 8 },
                expected: BlockState(2),
                replacement: BlockState(9),
            })
            .map_err(show)?;
        owner.checkpoint().map_err(show)?;
        drop(owner);
        let owner = open_resume(&root.0, &[], crate::config::WORLD_NAMESPACE, 2).map_err(show)?;
        let before = owner.editor().prepare_checkpoint().map_err(show)?;
        let (_, bootstrap, store, epoch) = stage_resume(owner).map_err(show)?;
        assert_eq!(epoch, 2);
        assert_eq!(bootstrap.gameplay().host().position(), [1.0, 1.0, 1.0]);
        ironleaf_sim::ground_locomotion::GroundMotionState::new(
            bootstrap.gameplay().host().position(),
            0,
        )
        .map_err(show)?
        .validate_body(|cell| bootstrap.gameplay().host().editor().block(cell) != Ok(BlockState(2)))
        .map_err(show)?;
        assert_eq!(
            bootstrap
                .gameplay()
                .host()
                .editor()
                .prepare_checkpoint()
                .map_err(show)?,
            before
        );
        assert_eq!(
            bootstrap
                .gameplay()
                .host()
                .actor()
                .map_err(show)?
                .inventory
                .slots()[0]
                .ok_or("starter")?
                .count(),
            8
        );
        assert_eq!(bootstrap.gameplay().accepted_inputs(), 0);
        let parts = checkpoint_terminal(
            store,
            bootstrap.into_world_editor().map_err(show)?,
            crate::config::WORLD_NAMESPACE,
            Some(2),
            Instant::now() + Duration::from_secs(2),
        )
        .map_err(show)?;
        assert_eq!(parts.generation, 3);
        assert_eq!(
            parts
                .editor
                .block(BlockPos { x: 8, y: 1, z: 8 })
                .map_err(show)?,
            BlockState(9)
        );
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn no_supported_spawn_retains_original_confirmed_world_and_writer() -> Result<(), String> {
        let root = Root::new()?;
        let store = open_fresh(&root.0, &[]).map_err(show)?;
        // Empty default-air chunk has no supported y1 cell. Never add a slab.
        let parts = checkpoint_terminal(
            store,
            editor()?,
            crate::config::WORLD_NAMESPACE,
            None,
            Instant::now() + Duration::from_secs(2),
        )
        .map_err(show)?;
        drop(parts);
        let owner = open_resume(&root.0, &[], crate::config::WORLD_NAMESPACE, 1).map_err(show)?;
        let failed = stage_resume(owner)
            .err()
            .ok_or("unsupported world regenerated")?;
        let ResumeStageBlocked::Preview { owner, .. } = failed else {
            return Err("custody missing".into());
        };
        assert!(owner.is_confirmed());
        assert_eq!(
            owner
                .editor()
                .prepare_checkpoint()
                .map_err(show)?
                .snapshot()
                .entries
                .len(),
            0
        );
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert!(open_fresh(&root.0, &[]).is_err());
        Ok(())
    }
    #[test]
    fn wrong_chunk_refuses_publication_and_returns_full_custody() -> Result<(), String> {
        let root = Root::new()?;
        let store = open_fresh(&root.0, &[]).map_err(show)?;
        let editor = ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 1, z: 0 },
                default_state: BlockState(2),
                entries: Vec::new(),
            },
            264,
        )
        .map_err(show)?;
        let blocked = checkpoint_terminal(
            store,
            editor,
            [7; 16],
            None,
            Instant::now() + Duration::from_secs(2),
        )
        .err()
        .ok_or("unresumable checkpoint published")?;
        let TerminalBlocked::Admission(failure) = blocked else {
            return Err("admission custody missing".into());
        };
        assert!(matches!(failure.error, WorldCheckpointError::WrongChunk));
        assert_eq!(failure.incoming.editor.position(), ChunkPos { x: 1, z: 0 });
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert!(!root.0.join("playable.ilpf").exists());
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn saved_unsupported_mapping_is_not_replaced_or_regenerated() -> Result<(), String> {
        let root = Root::new()?;
        let store = open_fresh(&root.0, &[]).map_err(show)?;
        let editor = ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(99),
                entries: Vec::new(),
            },
            264,
        )
        .map_err(show)?;
        let parts = checkpoint_terminal(
            store,
            editor,
            crate::config::WORLD_NAMESPACE,
            None,
            Instant::now() + Duration::from_secs(2),
        )
        .map_err(show)?;
        drop(parts);
        let before = fs::read(root.0.join("playable.ilpf")).map_err(show)?;
        let owner = open_resume(&root.0, &[], crate::config::WORLD_NAMESPACE, 1).map_err(show)?;
        let failure = stage_resume(owner)
            .err()
            .ok_or("unsupported mapping silently replaced")?;
        assert!(matches!(failure, ResumeStageBlocked::Preview { .. }));
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert_eq!(
            fs::read(root.0.join("playable.ilpf")).map_err(show)?,
            before
        );
        Ok(())
    }
    #[test]
    fn unconfirmed_cli_failure_can_keep_existing_reconciliation_fence_on_drop() -> Result<(), String>
    {
        let root = Root::new()?;
        let store = open_fresh(&root.0, &[]).map_err(show)?;
        let mut failure = checkpoint_terminal(store, editor()?, [7; 16], None, Instant::now())
            .err()
            .ok_or("expired commit ran")?;
        assert!(!failure.confirmed_sync());
        failure.retain_reconciliation_marker();
        drop(failure);
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(open_fresh(&root.0, &[]).is_err());
        assert!(open_resume(&root.0, &[], [7; 16], 1).is_err());
        Ok(())
    }
    /// Real Windows publication is retained as unconfirmed custody; this is a
    /// refusal/fence regression, never successful native persistence support.
    #[cfg(windows)]
    #[test]
    fn windows_terminal_publication_and_strict_load_preserve_unconfirmed_custody_and_fence()
    -> Result<(), String> {
        use ironleaf_storage::host::playable::PlayableHostError;
        use ironleaf_storage::resume_root::ResumeRootError;
        let root = Root::new()?;
        let store = open_fresh(&root.0, &[]).map_err(show)?;
        let mut edited = editor()?;
        edited.apply(command()).map_err(show)?;
        let snapshot = edited
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .clone();
        let mut failure = checkpoint_terminal(
            store,
            edited,
            [7; 16],
            None,
            Instant::now() + Duration::from_secs(2),
        )
        .err()
        .ok_or("Windows publication claimed confirmed")?;
        assert!(!failure.confirmed_sync());
        let TerminalBlocked::Finish(blocked) = &mut failure else {
            return Err("published unconfirmed owner missing at finish boundary".into());
        };
        assert!(matches!(blocked.error, WorldCheckpointError::Frozen));
        assert_eq!(blocked.owner.generation(), Some(1));
        assert_eq!(blocked.owner.editor().persisted_generation(), Some(1));
        assert!(blocked.owner.editor().is_dirty());
        assert!(blocked.owner.is_frozen());
        assert!(!blocked.owner.is_confirmed());
        assert_eq!(
            blocked
                .owner
                .editor()
                .prepare_checkpoint()
                .map_err(show)?
                .snapshot(),
            &snapshot
        );
        assert!(matches!(
            blocked.owner.apply_changed(command()),
            Err(WorldCheckpointError::Frozen)
        ));
        assert!(matches!(
            blocked.owner.checkpoint(),
            Err(WorldCheckpointError::Frozen)
        ));
        let bytes = fs::read(root.0.join("playable.ilpf")).map_err(show)?;
        let lock = fs::read(root.0.join(".ironleaf-writer.lock")).map_err(show)?;
        assert!(!root.0.join("playable.ilpf.tmp").exists());
        assert!(matches!(
            HostStore::open(
                &root.0,
                RecordLimits {
                    maximum_bytes: 65536,
                    maximum_entries: MAXIMUM_WORLD_ENTRIES
                }
            ),
            Err(HostError::AlreadyLocked)
        ));
        assert!(!failure.confirmed_sync());
        failure.retain_reconciliation_marker();
        drop(failure);
        assert_eq!(fs::read(root.0.join("playable.ilpf")).map_err(show)?, bytes);
        assert_eq!(
            fs::read(root.0.join(".ironleaf-writer.lock")).map_err(show)?,
            lock
        );
        assert!(open_fresh(&root.0, &[]).is_err());
        assert!(matches!(
            open_resume(&root.0, &[], [7; 16], 1),
            Err(ResumeFailure::Preflight(OpenWorldError::Resume(
                ResumeRootError::WriterMarker
            )))
        ));

        // A second bounded fixture explicitly releases the first terminal owner
        // without claiming sync, so the real strict-load boundary is exercised.
        let resume_root = Root::new()?;
        let store = open_fresh(&resume_root.0, &[]).map_err(show)?;
        let mut edited = editor()?;
        edited.apply(command()).map_err(show)?;
        let failure = checkpoint_terminal(
            store,
            edited,
            [7; 16],
            None,
            Instant::now() + Duration::from_secs(2),
        )
        .err()
        .ok_or("Windows publication claimed confirmed")?;
        assert!(matches!(&failure, TerminalBlocked::Finish(_)));
        assert!(!failure.confirmed_sync());
        let bytes = fs::read(resume_root.0.join("playable.ilpf")).map_err(show)?;
        drop(failure);
        assert!(!resume_root.0.join(".ironleaf-writer.lock").exists());
        let failure = open_resume(&resume_root.0, &[], [7; 16], 1)
            .err()
            .ok_or("unconfirmed strict resume allowed")?;
        let ResumeFailure::Load(mut failed) = failure else {
            return Err("strict-load store custody missing".into());
        };
        assert!(matches!(
            failed.error,
            WorldCheckpointError::Host(PlayableHostError::DirectoryUnconfirmed)
        ));
        let visible = failed
            .store
            .probe_playable(LIMITS)
            .map_err(show)?
            .ok_or("visible checkpoint missing")?;
        assert_eq!(visible.world_id(), [7; 16]);
        assert_eq!(visible.generation(), 1);
        assert_eq!(
            fs::read(resume_root.0.join("playable.ilpf")).map_err(show)?,
            bytes
        );
        assert!(!resume_root.0.join("playable.ilpf.tmp").exists());
        assert!(matches!(
            HostStore::open(
                &resume_root.0,
                RecordLimits {
                    maximum_bytes: 65536,
                    maximum_entries: MAXIMUM_WORLD_ENTRIES
                }
            ),
            Err(HostError::AlreadyLocked)
        ));
        failed.store.retain_reconciliation_marker();
        drop(failed);
        assert!(matches!(
            open_resume(&resume_root.0, &[], [7; 16], 1),
            Err(ResumeFailure::Preflight(OpenWorldError::Resume(
                ResumeRootError::WriterMarker
            )))
        ));
        assert!(open_fresh(&resume_root.0, &[]).is_err());
        assert_eq!(
            fs::read(resume_root.0.join("playable.ilpf")).map_err(show)?,
            bytes
        );
        Ok(())
    }
}
