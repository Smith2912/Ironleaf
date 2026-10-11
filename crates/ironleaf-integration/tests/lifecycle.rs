//! Independent lifecycle fixtures. Compile only: never execute filesystem bodies.
use ironleaf_integration::{
    checkpoint::CheckpointError,
    edit_owner::{ChunkEditor, EditError},
    lifecycle::{HostLifecycle, LifecycleError, UnloadPolicy},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{BlockCommand, BlockOutcome, WorldOperation};
use ironleaf_storage::{
    RecordLimits,
    host::{Durability, HostError, HostStore},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const CHUNK: ChunkPos = ChunkPos { x: -1, z: 1 };
const POSITION: BlockPos = BlockPos {
    x: -1,
    y: -64,
    z: 16,
};
const LIMITS: RecordLimits = RecordLimits {
    maximum_bytes: 4096,
    maximum_entries: 8,
};

struct FixtureRoot(PathBuf);
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let parent = std::env::temp_dir();
        for attempt in 0..32 {
            let candidate = parent.join(format!(
                "ironleaf-lifecycle-m7-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&candidate) {
                Ok(()) => return Ok(Self(candidate)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.to_string()),
            }
        }
        Err("fixture collision retry bound exhausted".into())
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn target(&self, chunk: ChunkPos) -> PathBuf {
        self.0.join(format!("chunk_{}_{}.ilcf", chunk.x, chunk.z))
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        // Only a directory this fixture successfully created is ever owned.
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn command(expected: u32, replacement: u32) -> BlockCommand {
    BlockCommand {
        position: POSITION,
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    }
}
fn open(root: &FixtureRoot, maximum_entries: usize) -> Result<HostLifecycle, String> {
    let store = HostStore::open(root.path(), LIMITS).map_err(show)?;
    Ok(HostLifecycle::new(store, maximum_entries))
}

#[test]
fn absent_operations_missing_load_and_blocked_finish_preserve_ownership() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root, 8)?;
    assert!(lifecycle.resident().is_none());
    assert!(matches!(
        lifecycle.apply(command(0, 1)),
        Err(LifecycleError::NoResident)
    ));
    assert!(matches!(
        lifecycle.prepare_checkpoint(),
        Err(LifecycleError::NoResident)
    ));
    let empty = ChunkSnapshot {
        position: CHUNK,
        default_state: BlockState(0),
        entries: vec![],
    };
    let standalone = ChunkEditor::new(empty, 8)
        .map_err(show)?
        .prepare_checkpoint()
        .map_err(show)?;
    assert!(matches!(
        lifecycle.checkpoint(&standalone),
        Err(LifecycleError::NoResident)
    ));
    assert!(matches!(
        lifecycle.unload(UnloadPolicy::RequireClean),
        Err(LifecycleError::NoResident)
    ));
    assert!(matches!(
        lifecycle.load(CHUNK),
        Err(LifecycleError::MissingChunk)
    ));
    assert!(lifecycle.resident().is_none());
    lifecycle.create_empty(CHUNK, BlockState(0)).map_err(show)?;
    lifecycle.apply(command(0, 7)).map_err(show)?;
    let prepared = lifecycle.prepare_checkpoint().map_err(show)?;
    // Move the entire lifecycle out of the blocked finish result for recovery.
    let mut lifecycle = match lifecycle.finish() {
        Err(blocked) => blocked.lifecycle,
        Ok(_) => return Err("dirty finish unexpectedly succeeded".into()),
    };
    let owner = lifecycle.resident().ok_or("lost blocked resident")?;
    assert_eq!(owner.position(), CHUNK);
    assert!(owner.is_dirty());
    assert_eq!(owner.revision(), 1);
    assert_eq!(owner.block(POSITION), Ok(BlockState(7)));
    assert_eq!(owner.persisted_generation(), None);
    assert!(matches!(
        HostStore::open(root.path(), LIMITS),
        Err(HostError::AlreadyLocked)
    ));
    assert_eq!(lifecycle.prepare_checkpoint().map_err(show)?, prepared);
    assert_eq!(lifecycle.apply(command(7, 8)).map_err(show)?.tick, 2);
    let report = lifecycle.unload(UnloadPolicy::DiscardDirty).map_err(show)?;
    assert_eq!(report.position, CHUNK);
    assert!(report.discarded_dirty);
    assert!(lifecycle.resident().is_none());
    assert!(!root.target(CHUNK).exists());
    match lifecycle.finish() {
        Ok(store) => assert!(store.read(CHUNK).map_err(show)?.is_none()),
        Err(blocked) => {
            let _recovered = blocked.lifecycle;
            return Err("absent finish unexpectedly blocked".into());
        }
    }
    Ok(())
}

#[test]
fn create_edit_stale_checkpoint_visibility_unload_and_reload_connect() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root, 8)?;
    lifecycle.create_empty(CHUNK, BlockState(0)).map_err(show)?;
    let stale = lifecycle.prepare_checkpoint().map_err(show)?;
    let event = lifecycle.apply(command(0, 7)).map_err(show)?;
    assert_eq!(event.tick, 1);
    assert!(matches!(
        event.outcome,
        BlockOutcome::Applied {
            current: BlockState(7),
            ..
        }
    ));
    assert!(matches!(
        lifecycle.checkpoint(&stale),
        Err(LifecycleError::Checkpoint(CheckpointError::Owner(
            EditError::StaleCheckpoint
        )))
    ));
    assert!(!root.target(CHUNK).exists());
    let prepared = lifecycle.prepare_checkpoint().map_err(show)?;
    let report = lifecycle.checkpoint(&prepared).map_err(show)?;
    assert_eq!(report.generation, 1);
    let owner = lifecycle.resident().ok_or("missing resident")?;
    assert_eq!(owner.persisted_generation(), Some(1));
    assert_eq!(
        owner.is_dirty(),
        report.durability == Durability::DirectoryUnconfirmed
    );
    if report.durability == Durability::DirectoryUnconfirmed {
        assert!(matches!(
            lifecycle.unload(UnloadPolicy::RequireClean),
            Err(LifecycleError::DirtyResident)
        ));
        assert_eq!(
            lifecycle
                .resident()
                .ok_or("lost dirty resident")?
                .block(POSITION),
            Ok(BlockState(7))
        );
        let unloaded = lifecycle.unload(UnloadPolicy::DiscardDirty).map_err(show)?;
        assert!(unloaded.discarded_dirty);
    } else {
        let unloaded = lifecycle.unload(UnloadPolicy::RequireClean).map_err(show)?;
        assert!(!unloaded.discarded_dirty);
    }
    assert!(root.target(CHUNK).exists());
    lifecycle.load(CHUNK).map_err(show)?;
    let loaded = lifecycle.resident().ok_or("missing reloaded chunk")?;
    assert!(!loaded.is_dirty());
    assert_eq!(loaded.revision(), 0);
    assert_eq!(loaded.persisted_generation(), Some(1));
    assert_eq!(loaded.block(POSITION), Ok(BlockState(7)));
    match lifecycle.finish() {
        Ok(store) => assert_eq!(
            store
                .read(CHUNK)
                .map_err(show)?
                .ok_or("missing stored chunk")?
                .generation,
            1
        ),
        Err(blocked) => {
            let _recovered = blocked.lifecycle;
            return Err("loaded clean finish unexpectedly blocked".into());
        }
    }
    Ok(())
}

#[test]
fn dirty_unload_rejection_and_explicit_discard_never_publish_or_delete() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root, 8)?;
    lifecycle.create_empty(CHUNK, BlockState(0)).map_err(show)?;
    lifecycle.apply(command(0, 1)).map_err(show)?;
    let before = lifecycle.prepare_checkpoint().map_err(show)?;
    assert!(matches!(
        lifecycle.unload(UnloadPolicy::RequireClean),
        Err(LifecycleError::DirtyResident)
    ));
    assert_eq!(lifecycle.prepare_checkpoint().map_err(show)?, before);
    assert!(!root.target(CHUNK).exists());
    assert!(
        lifecycle
            .unload(UnloadPolicy::DiscardDirty)
            .map_err(show)?
            .discarded_dirty
    );
    assert!(!root.target(CHUNK).exists());
    lifecycle.create_empty(CHUNK, BlockState(0)).map_err(show)?;
    let token = lifecycle.prepare_checkpoint().map_err(show)?;
    lifecycle.checkpoint(&token).map_err(show)?;
    let disk = fs::read(root.target(CHUNK)).map_err(show)?;
    lifecycle.apply(command(0, 9)).map_err(show)?;
    assert!(
        lifecycle
            .unload(UnloadPolicy::DiscardDirty)
            .map_err(show)?
            .discarded_dirty
    );
    assert_eq!(fs::read(root.target(CHUNK)).map_err(show)?, disk);
    lifecycle.load(CHUNK).map_err(show)?;
    assert_eq!(
        lifecycle
            .resident()
            .ok_or("missing reloaded resident")?
            .block(POSITION),
        Ok(BlockState(0))
    );
    lifecycle.unload(UnloadPolicy::RequireClean).map_err(show)?;
    Ok(())
}

#[test]
fn existing_and_corrupt_disk_records_are_preserved_on_create_and_load_errors() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(root.path(), LIMITS).map_err(show)?;
    let snapshot = ChunkSnapshot {
        position: CHUNK,
        default_state: BlockState(0),
        entries: vec![],
    };
    store.commit(&snapshot, None).map_err(show)?;
    let original = fs::read(root.target(CHUNK)).map_err(show)?;
    let mut lifecycle = HostLifecycle::new(store, 8);
    assert!(matches!(
        lifecycle.create_empty(CHUNK, BlockState(8)),
        Err(LifecycleError::ExistingChunk)
    ));
    assert!(lifecycle.resident().is_none());
    assert_eq!(fs::read(root.target(CHUNK)).map_err(show)?, original);
    let corrupt = ChunkPos { x: 1, z: 0 };
    let corrupt_bytes = b"authored invalid record";
    fs::write(root.target(corrupt), corrupt_bytes).map_err(show)?;
    assert!(matches!(
        lifecycle.load(corrupt),
        Err(LifecycleError::Host(_))
    ));
    assert!(matches!(
        lifecycle.create_empty(corrupt, BlockState(0)),
        Err(LifecycleError::Host(_))
    ));
    assert!(lifecycle.resident().is_none());
    assert_eq!(fs::read(root.target(corrupt)).map_err(show)?, corrupt_bytes);
    Ok(())
}

#[test]
fn occupied_rejection_precedes_io_and_retains_resident_for_corrupt_other_chunk()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root, 8)?;
    lifecycle.create_empty(CHUNK, BlockState(0)).map_err(show)?;
    lifecycle.apply(command(0, 7)).map_err(show)?;
    let before = lifecycle.prepare_checkpoint().map_err(show)?;
    let other = ChunkPos { x: 1, z: 0 };
    let corrupt = b"authored malformed record";
    fs::write(root.target(other), corrupt).map_err(show)?;
    assert!(matches!(
        lifecycle.load(other),
        Err(LifecycleError::ResidentPresent)
    ));
    assert!(matches!(
        lifecycle.create_empty(other, BlockState(0)),
        Err(LifecycleError::ResidentPresent)
    ));
    assert_eq!(lifecycle.prepare_checkpoint().map_err(show)?, before);
    assert_eq!(
        lifecycle
            .resident()
            .ok_or("lost occupied resident")?
            .block(POSITION),
        Ok(BlockState(7))
    );
    assert_eq!(fs::read(root.target(other)).map_err(show)?, corrupt);
    lifecycle.unload(UnloadPolicy::DiscardDirty).map_err(show)?;
    Ok(())
}

#[test]
fn zero_entry_policy_reports_write_failure_and_rejects_oversized_load_without_resident()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(root.path(), LIMITS).map_err(show)?;
    let loaded_chunk = ChunkPos { x: 1, z: 0 };
    let snapshot = ChunkSnapshot {
        position: loaded_chunk,
        default_state: BlockState(0),
        entries: vec![(LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(1))],
    };
    store.commit(&snapshot, None).map_err(show)?;
    let original = fs::read(root.target(loaded_chunk)).map_err(show)?;
    let mut lifecycle = HostLifecycle::new(store, 0);
    assert!(matches!(
        lifecycle.load(loaded_chunk),
        Err(LifecycleError::Edit(EditError::Restore(_)))
    ));
    assert!(lifecycle.resident().is_none());
    lifecycle.create_empty(CHUNK, BlockState(0)).map_err(show)?;
    let event = lifecycle.apply(command(0, 1)).map_err(show)?;
    assert_eq!(
        event.outcome,
        BlockOutcome::WorldFailure {
            operation: WorldOperation::Write,
            error: WorldError::Capacity
        }
    );
    let owner = lifecycle.resident().ok_or("missing zero-policy owner")?;
    assert_eq!(owner.revision(), 0);
    assert!(owner.is_dirty());
    assert_eq!(owner.block(POSITION), Ok(BlockState(0)));
    lifecycle.unload(UnloadPolicy::DiscardDirty).map_err(show)?;
    assert_eq!(fs::read(root.target(loaded_chunk)).map_err(show)?, original);
    Ok(())
}
