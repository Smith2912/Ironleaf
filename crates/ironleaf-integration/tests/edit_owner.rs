//! Independent contract fixtures; compile only, no filesystem/runtime execution.
use ironleaf_integration::edit_owner::{ChunkEditor, EditError};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{BlockCommand, BlockOutcome, WorldOperation};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, SnapshotError};

const POSITION: BlockPos = BlockPos {
    x: -1,
    y: i32::MIN,
    z: 16,
};
const CHUNK: ChunkPos = ChunkPos { x: -1, z: 1 };
fn snapshot() -> ChunkSnapshot {
    ChunkSnapshot {
        position: CHUNK,
        default_state: BlockState(0),
        entries: vec![],
    }
}
fn command(expected: u32, replacement: u32) -> BlockCommand {
    BlockCommand {
        position: POSITION,
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    }
}

#[test]
fn new_and_loaded_owners_have_explicit_initial_state() -> Result<(), EditError> {
    let fresh = ChunkEditor::new(snapshot(), 1)?;
    assert_eq!(fresh.position(), CHUNK);
    assert_eq!(fresh.revision(), 0);
    assert_eq!(fresh.persisted_generation(), None);
    assert!(fresh.is_dirty());
    assert_eq!(fresh.block(POSITION), Ok(BlockState(0)));
    let loaded = ChunkEditor::from_stored(snapshot(), 3, 1)?;
    assert_eq!(loaded.revision(), 0);
    assert_eq!(loaded.persisted_generation(), Some(3));
    assert!(!loaded.is_dirty());
    assert!(matches!(
        ChunkEditor::from_stored(snapshot(), 0, 1),
        Err(EditError::InvalidGeneration)
    ));
    let mut invalid = snapshot();
    invalid
        .entries
        .push((LocalBlockPos { x: 16, y: 0, z: 0 }, BlockState(1)));
    assert!(matches!(
        ChunkEditor::new(invalid, 1),
        Err(EditError::Restore(
            SnapshotError::InvalidLocalCoordinate { .. }
        ))
    ));
    Ok(())
}

#[test]
fn changed_writes_revision_dirty_while_conflicts_and_noops_only_tick() -> Result<(), EditError> {
    let mut owner = ChunkEditor::from_stored(snapshot(), 1, 1)?;
    let conflict = owner.apply(command(1, 2))?;
    assert_eq!(conflict.tick, 1);
    assert_eq!(
        conflict.outcome,
        BlockOutcome::Conflict {
            expected: BlockState(1),
            actual: BlockState(0)
        }
    );
    assert_eq!(owner.revision(), 0);
    assert!(!owner.is_dirty());
    let no_change = owner.apply(command(0, 0))?;
    assert_eq!(no_change.tick, 2);
    assert_eq!(owner.revision(), 0);
    assert!(!owner.is_dirty());
    let applied = owner.apply(command(0, 1))?;
    assert_eq!(applied.tick, 3);
    assert_eq!(applied.command_index, 0);
    assert_eq!(
        applied.outcome,
        BlockOutcome::Applied {
            previous: BlockState(0),
            current: BlockState(1)
        }
    );
    assert_eq!(owner.revision(), 1);
    assert!(owner.is_dirty());
    assert_eq!(owner.persisted_generation(), Some(1));
    owner.apply(command(1, 0))?;
    assert_eq!(owner.revision(), 2);
    assert_eq!(owner.prepare_checkpoint()?.snapshot().entries, vec![]);
    Ok(())
}

#[test]
fn wrong_chunk_and_capacity_failure_preserve_owner_edit_state() -> Result<(), EditError> {
    let mut owner = ChunkEditor::from_stored(snapshot(), 1, 0)?;
    let before = owner.prepare_checkpoint()?;
    let wrong = BlockCommand {
        position: BlockPos { x: 0, ..POSITION },
        ..command(0, 1)
    };
    assert_eq!(owner.apply(wrong), Err(EditError::WrongChunk));
    let failed = owner.apply(command(0, 1))?;
    assert_eq!(failed.tick, 1);
    assert_eq!(
        failed.outcome,
        BlockOutcome::WorldFailure {
            operation: WorldOperation::Write,
            error: WorldError::Capacity
        }
    );
    assert_eq!(owner.revision(), 0);
    assert!(!owner.is_dirty());
    assert_eq!(owner.prepare_checkpoint()?, before);
    assert_eq!(owner.block(POSITION), Ok(BlockState(0)));
    assert_eq!(owner.block(wrong.position), Err(WorldError::Unavailable));
    Ok(())
}

#[test]
fn prepared_tokens_stale_after_edits_and_returned_state_is_unchanged() -> Result<(), EditError> {
    let mut owner = ChunkEditor::new(snapshot(), 1)?;
    let old = owner.prepare_checkpoint()?;
    assert_eq!(old.revision(), 0);
    assert_eq!(old.expected_generation(), None);
    assert_eq!(owner.validate_checkpoint(&old), Ok(()));
    owner.apply(command(0, 1))?;
    let current = owner.prepare_checkpoint()?;
    assert_eq!(
        owner.validate_checkpoint(&old),
        Err(EditError::StaleCheckpoint)
    );
    assert_eq!(
        owner.accept_checkpoint(&old, 1, true),
        Err(EditError::StaleCheckpoint)
    );
    assert_eq!(owner.prepare_checkpoint()?, current);
    assert!(owner.is_dirty());
    assert_eq!(owner.persisted_generation(), None);
    Ok(())
}

#[test]
fn visible_ack_keeps_dirty_and_durable_ack_clears_it() -> Result<(), EditError> {
    let mut owner = ChunkEditor::new(snapshot(), 1)?;
    let token = owner.prepare_checkpoint()?;
    let clone = token.clone();
    assert_eq!(owner.validate_checkpoint(&clone), Ok(()));
    owner.accept_checkpoint(&token, 1, false)?;
    assert_eq!(owner.persisted_generation(), Some(1));
    assert!(owner.is_dirty());
    assert_eq!(
        owner.validate_checkpoint(&token),
        Err(EditError::StaleCheckpoint)
    );
    let next = owner.prepare_checkpoint()?;
    owner.accept_checkpoint(&next, 2, true)?;
    assert_eq!(owner.persisted_generation(), Some(2));
    assert!(!owner.is_dirty());
    assert_eq!(owner.revision(), 0);
    Ok(())
}

#[test]
fn invalid_and_overflowing_generation_acknowledgments_are_atomic() -> Result<(), EditError> {
    let mut owner = ChunkEditor::new(snapshot(), 1)?;
    let token = owner.prepare_checkpoint()?;
    assert_eq!(
        owner.accept_checkpoint(&token, 0, true),
        Err(EditError::InvalidGeneration)
    );
    assert_eq!(
        owner.accept_checkpoint(&token, 2, true),
        Err(EditError::GenerationMismatch {
            expected: 1,
            actual: 2
        })
    );
    assert_eq!(owner.prepare_checkpoint()?, token);
    assert!(owner.is_dirty());
    let mut owner = ChunkEditor::from_stored(snapshot(), u64::MAX, 1)?;
    let token = owner.prepare_checkpoint()?;
    assert_eq!(
        owner.accept_checkpoint(&token, 1, true),
        Err(EditError::GenerationOverflow)
    );
    assert_eq!(owner.prepare_checkpoint()?, token);
    assert!(!owner.is_dirty());
    Ok(())
}

#[test]
fn cross_editor_equal_metadata_different_content_cannot_acknowledge() -> Result<(), EditError> {
    let first = ChunkEditor::new(snapshot(), 1)?;
    let foreign = first.prepare_checkpoint()?;
    let mut altered = snapshot();
    altered.entries.push((
        LocalBlockPos {
            x: 15,
            y: i32::MIN,
            z: 0,
        },
        BlockState(1),
    ));
    let mut other = ChunkEditor::new(altered, 1)?;
    assert_eq!(other.revision(), foreign.revision());
    assert_eq!(other.persisted_generation(), foreign.expected_generation());
    assert_eq!(other.position(), foreign.snapshot().position);
    let before = other.prepare_checkpoint()?;
    assert_eq!(
        other.validate_checkpoint(&foreign),
        Err(EditError::StaleCheckpoint)
    );
    assert_eq!(
        other.accept_checkpoint(&foreign, 1, true),
        Err(EditError::StaleCheckpoint)
    );
    assert_eq!(other.prepare_checkpoint()?, before);
    assert!(other.is_dirty());
    Ok(())
}

#[test]
fn prepared_snapshot_is_canonical_even_with_unordered_initial_entries() -> Result<(), EditError> {
    let mut input = snapshot();
    input.entries = vec![
        (LocalBlockPos { x: 15, y: 7, z: 15 }, BlockState(1)),
        (LocalBlockPos { x: 0, y: -1, z: 0 }, BlockState(2)),
    ];
    let owner = ChunkEditor::new(input, 2)?;
    let token = owner.prepare_checkpoint()?;
    assert_eq!(
        token.snapshot().entries[0].0,
        LocalBlockPos { x: 0, y: -1, z: 0 }
    );
    assert_eq!(
        token.snapshot().entries[1].0,
        LocalBlockPos { x: 15, y: 7, z: 15 }
    );
    assert_eq!(owner.validate_checkpoint(&token), Ok(()));
    Ok(())
}
