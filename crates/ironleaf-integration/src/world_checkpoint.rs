//! One original durable chunk; actor, inventory and connection state are excluded.
//! Explicit caller namespace/epoch and existing strict load barriers are required.
//! No root provisioning, session handback, authentication or recovery is performed.
//! The caller owns semantic mapping/context validation before any session assembly.

use crate::edit_owner::{ChunkEditor, EditError, StagedEditError};
use ironleaf_model::ChunkPos;
use ironleaf_sim::{BlockCommand, BlockEvent};
use ironleaf_storage::{
    actors::ActorRecord,
    host::{
        Durability, HostStore,
        playable::{PlayableHostError, PlayableReceipt},
    },
    playable::{
        MAXIMUM_PLAYABLE_BYTES, PlayableError, PlayableLimits, PlayableRecord,
        validate_playable_record,
    },
};

#[derive(Debug)]
pub enum WorldCheckpointError {
    InvalidLimits,
    ExistingGeneration,
    GenerationMismatch,
    GenerationOverflow,
    WrongChunk,
    SessionStatePresent,
    Frozen,
    Unconfirmed,
    Edit(EditError),
    StagedEdit(StagedEditError),
    Record(PlayableError),
    Host(PlayableHostError),
}

/// Failed fresh admission returns the complete editor and still-lock-owning store.
#[derive(Debug)]
pub struct WorldAdmission {
    pub store: HostStore,
    pub editor: ChunkEditor,
}
#[must_use]
#[derive(Debug)]
pub struct WorldAdmissionFailure {
    pub incoming: WorldAdmission,
    pub error: WorldCheckpointError,
}
/// A refused load never deletes or regenerates the checkpoint or loses its lock.
#[must_use]
#[derive(Debug)]
pub struct WorldLoadFailure {
    pub store: HostStore,
    pub error: WorldCheckpointError,
}
#[must_use]
#[derive(Debug)]
pub struct WorldFinishBlocked {
    pub owner: WorldCheckpointOwner,
    pub error: WorldCheckpointError,
}
/// Clean ownership transfer only; this is not a session or authentication grant.
#[derive(Debug)]
pub struct WorldCheckpointParts {
    pub store: HostStore,
    pub editor: ChunkEditor,
    pub world_id: [u8; 16],
    pub generation: u64,
    pub limits: PlayableLimits,
}

#[must_use = "checkpoint explicitly and finish; dropping this owner does not save"]
#[derive(Debug)]
pub struct WorldCheckpointOwner {
    store: HostStore,
    editor: ChunkEditor,
    world_id: [u8; 16],
    limits: PlayableLimits,
    generation: Option<u64>,
    confirmed: bool,
    frozen: bool,
}

fn check_limits(limits: PlayableLimits) -> Result<(), WorldCheckpointError> {
    // Zero actor/identity allowances reject session-bearing records during decode,
    // before construction. The empty actor body still needs its nine-byte header.
    if limits.maximum_identities != 0
        || limits.actors.maximum_actors != 0
        || limits.actors.maximum_slots_per_actor != 0
        || limits.actors.maximum_total_slots != 0
        || limits.actors.maximum_bytes < 9
        || limits.actors.maximum_bytes > MAXIMUM_PLAYABLE_BYTES
        || limits.maximum_bytes > MAXIMUM_PLAYABLE_BYTES
        || limits.world.maximum_bytes > MAXIMUM_PLAYABLE_BYTES
        || limits.world.maximum_entries > 4096
    {
        return Err(WorldCheckpointError::InvalidLimits);
    }
    Ok(())
}

fn capture(
    editor: &ChunkEditor,
    world_id: [u8; 16],
    limits: PlayableLimits,
) -> Result<PlayableRecord, WorldCheckpointError> {
    let prepared = editor
        .prepare_coherent_checkpoint()
        .map_err(WorldCheckpointError::Edit)?;
    editor
        .validate_coherent_checkpoint(&prepared)
        .map_err(WorldCheckpointError::Edit)?;
    let record = PlayableRecord {
        world_id,
        world: prepared.into_snapshot(),
        actors: ActorRecord {
            entries: Vec::new(),
        },
        identities: Vec::new(),
        resources: None,
        motions: Vec::new(),
    };
    validate_playable_record(&record, limits).map_err(WorldCheckpointError::Record)?;
    Ok(record)
}

impl WorldCheckpointOwner {
    pub fn retain_reconciliation_marker(&mut self) {
        self.store.retain_reconciliation_marker();
    }
    /// Reclaim a stopped session editor under the same caller-owned store and
    /// expected epoch. Matching metadata supplies no load/durability receipt:
    /// confirmation is cleared and a real checkpoint is required before finish.
    #[allow(clippy::result_large_err)]
    pub fn reclaim(
        incoming: WorldAdmission,
        world_id: [u8; 16],
        generation: Option<u64>,
        limits: PlayableLimits,
    ) -> Result<Self, WorldAdmissionFailure> {
        let checked = (|| {
            check_limits(limits)?;
            if incoming.editor.position() != (ChunkPos { x: 0, z: 0 }) {
                return Err(WorldCheckpointError::WrongChunk);
            }
            if incoming.editor.persisted_generation() != generation {
                return Err(WorldCheckpointError::GenerationMismatch);
            }
            capture(&incoming.editor, world_id, limits)?;
            Ok(())
        })();
        if let Err(error) = checked {
            return Err(WorldAdmissionFailure { incoming, error });
        }
        Ok(Self {
            store: incoming.store,
            editor: incoming.editor,
            world_id,
            limits,
            generation,
            confirmed: false,
            frozen: false,
        })
    }
    /// Validate fresh in-memory custody without I/O. Initial target absence is
    /// established by the first commit's expected None, not by this constructor.
    #[allow(clippy::result_large_err)]
    pub fn create(
        incoming: WorldAdmission,
        world_id: [u8; 16],
        limits: PlayableLimits,
    ) -> Result<Self, WorldAdmissionFailure> {
        let checked = (|| {
            check_limits(limits)?;
            if incoming.editor.persisted_generation().is_some() {
                return Err(WorldCheckpointError::ExistingGeneration);
            }
            capture(&incoming.editor, world_id, limits)?;
            Ok(())
        })();
        if let Err(error) = checked {
            return Err(WorldAdmissionFailure { incoming, error });
        }
        Ok(Self {
            store: incoming.store,
            editor: incoming.editor,
            world_id,
            limits,
            generation: None,
            confirmed: false,
            frozen: false,
        })
    }

    /// Explicit namespace/epoch plus fresh file/directory sync, never a fallback
    /// from missing or malformed data. Editor clock/revision reset process-locally.
    #[allow(clippy::result_large_err)]
    pub fn load(
        store: HostStore,
        world_id: [u8; 16],
        generation: u64,
        expected_position: ChunkPos,
        limits: PlayableLimits,
    ) -> Result<Self, WorldLoadFailure> {
        let staged = (|| {
            check_limits(limits)?;
            let loaded = store
                .load_playable(world_id, generation, limits)
                .map_err(WorldCheckpointError::Host)?;
            let (record, _receipt) = loaded.into_parts();
            if !record.actors.entries.is_empty() || !record.identities.is_empty() {
                return Err(WorldCheckpointError::SessionStatePresent);
            }
            if record.world.position != expected_position {
                return Err(WorldCheckpointError::WrongChunk);
            }
            ChunkEditor::from_stored(record.world, generation, limits.world.maximum_entries)
                .map_err(WorldCheckpointError::Edit)
        })();
        match staged {
            Ok(editor) => Ok(Self {
                store,
                editor,
                world_id,
                limits,
                generation: Some(generation),
                confirmed: true,
                frozen: false,
            }),
            Err(error) => Err(WorldLoadFailure { store, error }),
        }
    }

    pub fn editor(&self) -> &ChunkEditor {
        &self.editor
    }
    pub fn world_id(&self) -> [u8; 16] {
        self.world_id
    }
    pub fn generation(&self) -> Option<u64> {
        self.generation
    }
    pub fn is_frozen(&self) -> bool {
        self.frozen
    }
    pub fn is_confirmed(&self) -> bool {
        self.confirmed && !self.frozen && !self.editor.is_dirty()
    }
    fn writable(&self) -> Result<(), WorldCheckpointError> {
        if self.frozen {
            return Err(WorldCheckpointError::Frozen);
        }
        if self.generation == Some(u64::MAX) {
            return Err(WorldCheckpointError::GenerationOverflow);
        }
        if self.editor.persisted_generation() != self.generation {
            return Err(WorldCheckpointError::GenerationMismatch);
        }
        Ok(())
    }

    /// Changed edits only. Stage and validate complete byte/count policy before
    /// replacing live custody; conflicts/no-ops are errors without live effects.
    pub fn apply_changed(
        &mut self,
        command: BlockCommand,
    ) -> Result<BlockEvent, WorldCheckpointError> {
        self.writable()?;
        let staged = self
            .editor
            .stage_changed(command, self.limits.world.maximum_entries)
            .map_err(WorldCheckpointError::StagedEdit)?;
        let (candidate, event, _, _) = staged.into_parts();
        capture(&candidate, self.world_id, self.limits)?;
        self.editor = candidate;
        Ok(event)
    }

    /// Exclusive capture, validation, publication and infallible editor ack.
    /// A host error freezes this owner; no cleanup, retry or recovery is attempted.
    pub fn checkpoint(&mut self) -> Result<PlayableReceipt, WorldCheckpointError> {
        self.writable()?;
        let record = capture(&self.editor, self.world_id, self.limits)?;
        match self
            .store
            .commit_playable(&record, self.generation, self.limits)
        {
            Ok(receipt) => {
                self.acknowledge(receipt.generation(), receipt.durability());
                Ok(receipt)
            }
            Err(error) => Err(self.reject_host(error)),
        }
    }
    fn reject_host(&mut self, error: PlayableHostError) -> WorldCheckpointError {
        self.frozen = true;
        self.confirmed = false;
        WorldCheckpointError::Host(error)
    }
    fn acknowledge(&mut self, generation: u64, durability: Durability) {
        let durable = durability == Durability::FileAndDirectorySynced;
        self.editor
            .acknowledge_coherent_checkpoint(generation, durable);
        self.generation = Some(generation);
        self.confirmed = durable;
        self.frozen = !durable;
    }

    /// Return clean custody without saving or dropping the lock. A blocked finish
    /// returns this entire owner, including all dirty data and its writer lock.
    #[allow(clippy::result_large_err)]
    pub fn finish(self) -> Result<WorldCheckpointParts, WorldFinishBlocked> {
        if !self.is_confirmed() {
            let error = if self.frozen {
                WorldCheckpointError::Frozen
            } else {
                WorldCheckpointError::Unconfirmed
            };
            return Err(WorldFinishBlocked { owner: self, error });
        }
        let Some(generation) = self.generation else {
            return Err(WorldFinishBlocked {
                owner: self,
                error: WorldCheckpointError::Unconfirmed,
            });
        };
        Ok(WorldCheckpointParts {
            store: self.store,
            editor: self.editor,
            world_id: self.world_id,
            generation,
            limits: self.limits,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::{BlockPos, BlockState};
    use ironleaf_storage::{RecordLimits, actors::ActorRecordLimits, host::HostError};
    use ironleaf_world::{ChunkSnapshot, snapshot::SnapshotLimits};
    use std::{
        fs, io,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    const LIMITS: PlayableLimits = PlayableLimits {
        maximum_bytes: 256,
        maximum_identities: 0,
        world: SnapshotLimits {
            maximum_bytes: 128,
            maximum_entries: 4,
        },
        actors: ActorRecordLimits {
            maximum_bytes: 9,
            maximum_actors: 0,
            maximum_slots_per_actor: 0,
            maximum_total_slots: 0,
        },
    };
    const POSITION: ChunkPos = ChunkPos { x: 0, z: 0 };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Result<Self, String> {
            let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
            for _ in 0..32 {
                let path = parent.join(format!(
                    "ironleaf-world-owner-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Ok(Self(path)),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(show(error)),
                }
            }
            Err("synthetic root acquisition exhausted".into())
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
        fn owner(&self) -> Result<WorldCheckpointOwner, String> {
            WorldCheckpointOwner::create(
                WorldAdmission {
                    store: self.store()?,
                    editor: editor()?,
                },
                [3; 16],
                LIMITS,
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
    fn editor() -> Result<ChunkEditor, String> {
        ChunkEditor::new(
            ChunkSnapshot {
                position: POSITION,
                default_state: BlockState(0),
                entries: Vec::new(),
            },
            4,
        )
        .map_err(show)
    }
    fn command(x: i32) -> BlockCommand {
        BlockCommand {
            position: BlockPos { x, y: 1, z: 0 },
            expected: BlockState(0),
            replacement: BlockState(9),
        }
    }

    #[cfg(unix)]
    #[test]
    fn changed_world_roundtrips_without_session_records() -> Result<(), String> {
        let root = Root::new()?;
        let mut owner = root.owner()?;
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(!owner.is_confirmed());
        owner.apply_changed(command(1)).map_err(show)?;
        let receipt = owner.checkpoint().map_err(show)?;
        assert_eq!(receipt.generation(), 1);
        assert_eq!(receipt.durability(), Durability::FileAndDirectorySynced);
        let parts = owner.finish().map_err(show)?;
        let loaded = parts
            .store
            .load_playable([3; 16], 1, LIMITS)
            .map_err(show)?;
        assert!(loaded.record().actors.entries.is_empty());
        assert!(loaded.record().identities.is_empty());
        drop(parts);
        let owner = WorldCheckpointOwner::load(root.store()?, [3; 16], 1, POSITION, LIMITS)
            .map_err(show)?;
        assert!(owner.is_confirmed());
        assert_eq!(owner.editor().revision(), 0);
        assert_eq!(
            owner.editor().block(command(1).position).map_err(show)?,
            BlockState(9)
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn blocked_finish_preserves_dirty_owner_and_lock() -> Result<(), String> {
        let root = Root::new()?;
        let owner = root.owner()?;
        let blocked = owner.finish().err().ok_or("finish unexpectedly allowed")?;
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert!(root.store().is_err());
        assert!(matches!(blocked.error, WorldCheckpointError::Unconfirmed));
        let mut recovered = blocked.owner;
        recovered.checkpoint().map_err(show)?;
        assert!(recovered.is_confirmed());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn retained_temp_freezes_save_mutation_and_finish() -> Result<(), String> {
        let root = Root::new()?;
        let mut owner = root.owner()?;
        owner.checkpoint().map_err(show)?;
        owner.apply_changed(command(1)).map_err(show)?;
        let before = fs::read(root.0.join("playable.ilpf")).map_err(show)?;
        fs::write(root.0.join("playable.ilpf.tmp"), b"retain me").map_err(show)?;
        assert!(matches!(
            owner.checkpoint(),
            Err(WorldCheckpointError::Host(PlayableHostError::Host(
                HostError::TempExists
            )))
        ));
        assert!(owner.is_frozen());
        assert!(matches!(
            owner.apply_changed(command(2)),
            Err(WorldCheckpointError::Frozen)
        ));
        assert!(matches!(
            owner.checkpoint(),
            Err(WorldCheckpointError::Frozen)
        ));
        let blocked = owner.finish().err().ok_or("finish unexpectedly allowed")?;
        assert!(matches!(blocked.error, WorldCheckpointError::Frozen));
        assert!(blocked.owner.is_frozen());
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert_eq!(
            fs::read(root.0.join("playable.ilpf")).map_err(show)?,
            before
        );
        assert_eq!(
            fs::read(root.0.join("playable.ilpf.tmp")).map_err(show)?,
            b"retain me"
        );
        Ok(())
    }

    #[test]
    fn failed_load_returns_store_and_never_regenerates() -> Result<(), String> {
        let root = Root::new()?;
        let failure = WorldCheckpointOwner::load(root.store()?, [3; 16], 1, POSITION, LIMITS)
            .err()
            .ok_or("missing load allowed")?;
        assert!(matches!(
            failure.error,
            WorldCheckpointError::Host(PlayableHostError::Missing)
        ));
        assert!(!root.0.join("playable.ilpf").exists());
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        drop(failure);
        fs::write(root.0.join("playable.ilpf"), b"malformed").map_err(show)?;
        let failure = WorldCheckpointOwner::load(root.store()?, [3; 16], 1, POSITION, LIMITS)
            .err()
            .ok_or("malformed load allowed")?;
        assert!(matches!(failure.error, WorldCheckpointError::Host(_)));
        assert_eq!(
            fs::read(root.0.join("playable.ilpf")).map_err(show)?,
            b"malformed"
        );
        Ok(())
    }

    #[test]
    fn invalid_admission_and_edit_limits_preserve_custody() -> Result<(), String> {
        let root = Root::new()?;
        let mut limits = LIMITS;
        limits.maximum_identities = 1;
        let failure = WorldCheckpointOwner::create(
            WorldAdmission {
                store: root.store()?,
                editor: editor()?,
            },
            [3; 16],
            limits,
        )
        .err()
        .ok_or("invalid limits allowed")?;
        assert!(matches!(failure.error, WorldCheckpointError::InvalidLimits));
        assert!(failure.incoming.editor.is_dirty());
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        drop(failure);
        limits = LIMITS;
        limits.world.maximum_entries = 0;
        let mut owner = WorldCheckpointOwner::create(
            WorldAdmission {
                store: root.store()?,
                editor: editor()?,
            },
            [3; 16],
            limits,
        )
        .map_err(show)?;
        assert!(owner.apply_changed(command(1)).is_err());
        assert_eq!(owner.editor().revision(), 0);
        assert_eq!(
            owner.editor().block(command(1).position).map_err(show)?,
            BlockState(0)
        );
        assert!(!root.0.join("playable.ilpf").exists());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn simulated_uncertain_and_unconfirmed_outcomes_block_reuse() -> Result<(), String> {
        let root = Root::new()?;
        let mut owner = root.owner()?;
        owner.checkpoint().map_err(show)?;
        // Owner-state simulation only; no ambiguous filesystem rename is claimed.
        owner.reject_host(PlayableHostError::OutcomeUncertain(io::Error::other(
            "synthetic uncertainty",
        )));
        assert!(owner.is_frozen());
        assert!(matches!(
            owner.checkpoint(),
            Err(WorldCheckpointError::Frozen)
        ));
        drop(owner);
        let mut owner = WorldCheckpointOwner::load(root.store()?, [3; 16], 1, POSITION, LIMITS)
            .map_err(show)?;
        // Simulates visible publication acknowledgement, not actual directory loss.
        owner.acknowledge(2, Durability::DirectoryUnconfirmed);
        assert_eq!(owner.generation(), Some(2));
        assert!(owner.editor().is_dirty());
        assert!(!owner.is_confirmed());
        assert!(matches!(
            owner.apply_changed(command(1)),
            Err(WorldCheckpointError::Frozen)
        ));
        Ok(())
    }

    #[test]
    fn namespace_epoch_and_position_mismatches_preserve_target() -> Result<(), String> {
        let root = Root::new()?;
        let mut owner = root.owner()?;
        owner.checkpoint().map_err(show)?;
        drop(owner);
        let before = fs::read(root.0.join("playable.ilpf")).map_err(show)?;
        for (id, epoch, position) in [
            ([4; 16], 1, POSITION),
            ([3; 16], 2, POSITION),
            ([3; 16], 1, ChunkPos { x: 1, z: 0 }),
        ] {
            let failure = WorldCheckpointOwner::load(root.store()?, id, epoch, position, LIMITS)
                .err()
                .ok_or("mismatch allowed")?;
            assert!(matches!(
                failure.error,
                WorldCheckpointError::Host(_) | WorldCheckpointError::WrongChunk
            ));
            assert!(root.0.join(".ironleaf-writer.lock").exists());
            assert_eq!(
                fs::read(root.0.join("playable.ilpf")).map_err(show)?,
                before
            );
            drop(failure);
        }
        Ok(())
    }

    #[test]
    fn existing_target_is_never_overwritten_by_fresh_admission() -> Result<(), String> {
        let root = Root::new()?;
        let mut owner = root.owner()?;
        owner.checkpoint().map_err(show)?;
        drop(owner);
        let before = fs::read(root.0.join("playable.ilpf")).map_err(show)?;
        let mut fresh = root.owner()?;
        assert!(matches!(
            fresh.checkpoint(),
            Err(WorldCheckpointError::Host(_))
        ));
        assert!(fresh.is_frozen());
        assert_eq!(
            fs::read(root.0.join("playable.ilpf")).map_err(show)?,
            before
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn terminal_epoch_is_readable_but_refuses_mutation_and_save() -> Result<(), String> {
        let root = Root::new()?;
        let mut owner = root.owner()?;
        owner.checkpoint().map_err(show)?;
        drop(owner);
        let path = root.0.join("playable.ilpf");
        let mut bytes = fs::read(&path).map_err(show)?;
        bytes[5..13].copy_from_slice(&u64::MAX.to_be_bytes());
        fs::write(&path, &bytes).map_err(show)?;
        let mut owner =
            WorldCheckpointOwner::load(root.store()?, [3; 16], u64::MAX, POSITION, LIMITS)
                .map_err(show)?;
        assert!(owner.is_confirmed());
        assert!(matches!(
            owner.apply_changed(command(1)),
            Err(WorldCheckpointError::GenerationOverflow)
        ));
        assert!(matches!(
            owner.checkpoint(),
            Err(WorldCheckpointError::GenerationOverflow)
        ));
        assert_eq!(owner.editor().revision(), 0);
        assert_eq!(fs::read(path).map_err(show)?, bytes);
        owner.finish().map_err(show)?;
        Ok(())
    }

    #[test]
    fn session_bearing_checkpoint_is_refused_without_discarding_records() -> Result<(), String> {
        let root = Root::new()?;
        let mut store = root.store()?;
        let mut permissive = LIMITS;
        permissive.maximum_identities = 1;
        permissive.actors.maximum_actors = 1;
        permissive.actors.maximum_bytes = 64;
        let record = PlayableRecord {
            world_id: [3; 16],
            world: ChunkSnapshot {
                position: POSITION,
                default_state: BlockState(0),
                entries: Vec::new(),
            },
            actors: ActorRecord {
                entries: vec![ironleaf_storage::actors::StoredActor {
                    slot: 0,
                    revision: 0,
                    position: BlockPos { x: 1, y: 1, z: 0 },
                    maximum_stack_count: 8,
                    inventory: Vec::new(),
                }],
            },
            identities: vec![ironleaf_storage::playable::IdentityEntry {
                key: [9; 16],
                slot: 0,
                revision: 0,
            }],
            resources: None,
            motions: Vec::new(),
        };
        store
            .commit_playable(&record, None, permissive)
            .map_err(show)?;
        drop(store);
        let before = fs::read(root.0.join("playable.ilpf")).map_err(show)?;
        let failed = WorldCheckpointOwner::load(root.store()?, [3; 16], 1, POSITION, LIMITS)
            .err()
            .ok_or("session-bearing load allowed")?;
        assert!(matches!(
            failed.error,
            WorldCheckpointError::Host(PlayableHostError::Codec(_))
        ));
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert_eq!(
            fs::read(root.0.join("playable.ilpf")).map_err(show)?,
            before
        );
        assert!(!root.0.join("playable.ilpf.tmp").exists());
        Ok(())
    }
    /// Actual publication is visible, but Windows has no directory durability
    /// confirmation. Neither its epoch nor bytes authorize clean handback.
    #[cfg(windows)]
    #[test]
    fn windows_published_unconfirmed_checkpoint_retains_dirty_frozen_world_and_writer()
    -> Result<(), String> {
        let root = Root::new()?;
        let mut owner = root.owner()?;
        owner.apply_changed(command(1)).map_err(show)?;
        let snapshot = owner
            .editor()
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .clone();
        let revision = owner.editor().revision();
        let lock = fs::read(root.0.join(".ironleaf-writer.lock")).map_err(show)?;
        let blocked = owner.finish().err().ok_or("unsaved finish allowed")?;
        assert!(matches!(blocked.error, WorldCheckpointError::Unconfirmed));
        let mut owner = blocked.owner;
        let receipt = owner.checkpoint().map_err(show)?;
        assert_eq!(receipt.generation(), 1);
        assert_eq!(receipt.durability(), Durability::DirectoryUnconfirmed);
        assert_eq!(owner.generation(), Some(1));
        assert_eq!(owner.editor().persisted_generation(), Some(1));
        assert!(owner.editor().is_dirty());
        assert!(owner.is_frozen());
        assert!(!owner.is_confirmed());
        assert_eq!(owner.editor().revision(), revision);
        assert_eq!(
            owner
                .editor()
                .prepare_checkpoint()
                .map_err(show)?
                .snapshot(),
            &snapshot
        );
        let bytes = fs::read(root.0.join("playable.ilpf")).map_err(show)?;
        let visible = owner
            .store
            .probe_playable(LIMITS)
            .map_err(show)?
            .ok_or("published checkpoint missing")?;
        assert_eq!(visible.world_id(), [3; 16]);
        assert_eq!(visible.generation(), 1);
        assert!(!root.0.join("playable.ilpf.tmp").exists());
        assert!(matches!(
            HostStore::open(
                &root.0,
                RecordLimits {
                    maximum_bytes: 256,
                    maximum_entries: 4
                }
            ),
            Err(HostError::AlreadyLocked)
        ));
        assert!(matches!(
            owner.apply_changed(command(2)),
            Err(WorldCheckpointError::Frozen)
        ));
        assert!(matches!(
            owner.checkpoint(),
            Err(WorldCheckpointError::Frozen)
        ));
        let blocked = owner
            .finish()
            .err()
            .ok_or("unconfirmed published finish allowed")?;
        assert!(matches!(blocked.error, WorldCheckpointError::Frozen));
        assert_eq!(
            blocked
                .owner
                .editor()
                .prepare_checkpoint()
                .map_err(show)?
                .snapshot(),
            &snapshot
        );
        assert_eq!(fs::read(root.0.join("playable.ilpf")).map_err(show)?, bytes);
        assert_eq!(
            fs::read(root.0.join(".ironleaf-writer.lock")).map_err(show)?,
            lock
        );
        // Explicit release supplies no durability. A fresh strict load must
        // refuse and return its newly owned store, without regenerating data.
        drop(blocked);
        let mut failed = WorldCheckpointOwner::load(root.store()?, [3; 16], 1, POSITION, LIMITS)
            .err()
            .ok_or("unconfirmed strict load allowed")?;
        assert!(matches!(
            failed.error,
            WorldCheckpointError::Host(PlayableHostError::DirectoryUnconfirmed)
        ));
        let visible = failed
            .store
            .probe_playable(LIMITS)
            .map_err(show)?
            .ok_or("published checkpoint lost")?;
        assert_eq!(visible.world_id(), [3; 16]);
        assert_eq!(visible.generation(), 1);
        assert!(root.store().is_err());
        assert_eq!(fs::read(root.0.join("playable.ilpf")).map_err(show)?, bytes);
        failed.store.retain_reconciliation_marker();
        drop(failed);
        assert!(root.0.join(".ironleaf-writer.lock").exists());
        assert!(root.store().is_err());
        assert_eq!(fs::read(root.0.join("playable.ilpf")).map_err(show)?, bytes);
        Ok(())
    }
}
