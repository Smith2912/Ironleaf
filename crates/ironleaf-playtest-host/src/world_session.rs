//! Explicit source persistence operations. Probe/close are never sync receipts.
//! These APIs do not grant launch, identity, session or I/O containment authority.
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
pub const LIMITS: PlayableLimits = PlayableLimits {
    maximum_bytes: 65536,
    maximum_identities: 0,
    world: SnapshotLimits {
        maximum_bytes: 65500,
        maximum_entries: 264,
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
            maximum_entries: 264,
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
            maximum_entries: 264,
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
}
