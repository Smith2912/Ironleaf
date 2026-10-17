//! Host operations below are fixture source only; compile but never execute here.
use ironleaf_integration::{
    checkpoint::{CheckpointError, checkpoint, load_editor},
    edit_owner::{ChunkEditor, EditError},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{BlockCommand, BlockOutcome};
use ironleaf_storage::{
    RecordLimits,
    host::{Durability, HostError, HostStore},
};
use ironleaf_world::ChunkSnapshot;
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct FixtureRoot(PathBuf);
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ironleaf-integration-m6-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir(&path).map_err(|e| e.to_string())?;
        Ok(Self(path))
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn empty() -> ChunkSnapshot {
    ChunkSnapshot {
        position: ChunkPos { x: -1, z: 0 },
        default_state: BlockState(0),
        entries: vec![],
    }
}
const LIMITS: RecordLimits = RecordLimits {
    maximum_bytes: 1024,
    maximum_entries: 4,
};

#[test]
fn original_edit_checkpoint_reload_and_stale_generation_slice() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(&root.0, LIMITS).map_err(|e| format!("{e:?}"))?;
    assert!(
        load_editor(&store, empty().position, 4)
            .map_err(|e| format!("{e:?}"))?
            .is_none()
    );
    let mut editor = ChunkEditor::new(empty(), 4).map_err(|e| format!("{e:?}"))?;
    let position = BlockPos {
        x: -1,
        y: -64,
        z: 0,
    };
    let event = editor
        .apply(BlockCommand {
            position,
            expected: BlockState(0),
            replacement: BlockState(7),
        })
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        event.outcome,
        BlockOutcome::Applied {
            previous: BlockState(0),
            current: BlockState(7)
        }
    );
    assert_eq!(editor.revision(), 1);
    let prepared = editor.prepare_checkpoint().map_err(|e| format!("{e:?}"))?;
    let report = checkpoint(&mut editor, &prepared, &mut store).map_err(|e| format!("{e:?}"))?;
    assert_eq!(report.generation, 1);
    assert_eq!(editor.persisted_generation(), Some(1));
    assert_eq!(
        editor.is_dirty(),
        report.durability == Durability::DirectoryUnconfirmed
    );
    let mut reloaded = load_editor(&store, empty().position, 4)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("missing committed record")?;
    assert_eq!(reloaded.block(position), Ok(BlockState(7)));
    let stale_disk = reloaded
        .prepare_checkpoint()
        .map_err(|e| format!("{e:?}"))?;
    editor
        .apply(BlockCommand {
            position,
            expected: BlockState(7),
            replacement: BlockState(8),
        })
        .map_err(|e| format!("{e:?}"))?;
    let next = editor.prepare_checkpoint().map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        checkpoint(&mut editor, &next, &mut store)
            .map_err(|e| format!("{e:?}"))?
            .generation,
        2
    );
    assert!(matches!(
        checkpoint(&mut reloaded, &stale_disk, &mut store),
        Err(CheckpointError::Host(HostError::GenerationConflict {
            expected: Some(1),
            actual: Some(2)
        }))
    ));
    assert_eq!(reloaded.persisted_generation(), Some(1));
    let stale_owner = editor.prepare_checkpoint().map_err(|e| format!("{e:?}"))?;
    editor
        .apply(BlockCommand {
            position,
            expected: BlockState(8),
            replacement: BlockState(9),
        })
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        checkpoint(&mut editor, &stale_owner, &mut store),
        Err(CheckpointError::Owner(EditError::StaleCheckpoint))
    ));
    assert!(editor.is_dirty());
    assert_eq!(
        store
            .read(empty().position)
            .map_err(|e| format!("{e:?}"))?
            .ok_or("missing")?
            .generation,
        2
    );
    assert_eq!(
        load_editor(&store, empty().position, 4)
            .map_err(|e| format!("{e:?}"))?
            .ok_or("missing")?
            .block(position),
        Ok(BlockState(8))
    );
    drop(store); // release cooperating-writer lock before reopening.
    let reopened = HostStore::open(&root.0, LIMITS).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        load_editor(&reopened, empty().position, 4)
            .map_err(|e| format!("{e:?}"))?
            .ok_or("missing")?
            .persisted_generation(),
        Some(2)
    );
    Ok(())
}
