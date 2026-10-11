use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos, WorldError};
use ironleaf_world::{ChunkSnapshot, ChunkStore, LocalBlockPos, SnapshotError};

fn local(x: u8, y: i32, z: u8) -> LocalBlockPos {
    LocalBlockPos { x, y, z }
}

fn snapshot(position: ChunkPos, entries: Vec<(LocalBlockPos, BlockState)>) -> ChunkSnapshot {
    ChunkSnapshot {
        position,
        default_state: BlockState(0),
        entries,
    }
}

#[test]
fn hostile_snapshot_errors_preserve_resident_and_other_chunks() -> Result<(), WorldError> {
    let mut store = ChunkStore::new(BlockState(0), 2, 3);
    let target = ChunkPos { x: 0, z: 0 };
    let other = ChunkPos { x: -1, z: -1 };
    store.load_chunk(target)?;
    store.load_chunk(other)?;
    store.set_block(BlockPos { x: 0, y: 0, z: 0 }, BlockState(1))?;
    store.set_block(BlockPos { x: -1, y: 0, z: -1 }, BlockState(2))?;
    let target_before = store.snapshot_chunk(target);
    let other_before = store.snapshot_chunk(other);
    let valid = (local(1, 1, 1), BlockState(3));
    let duplicate = local(1, 1, 1);
    let bad_x = local(16, 0, 0);
    let bad_z = local(0, 0, u8::MAX);
    let redundant = local(2, 0, 0);
    let cases = [
        (
            snapshot(target, vec![valid, (bad_x, BlockState(4))]),
            SnapshotError::InvalidLocalCoordinate { position: bad_x },
        ),
        (
            snapshot(target, vec![valid, (bad_z, BlockState(4))]),
            SnapshotError::InvalidLocalCoordinate { position: bad_z },
        ),
        (
            snapshot(target, vec![valid, (duplicate, BlockState(5))]),
            SnapshotError::DuplicateEntry {
                position: duplicate,
            },
        ),
        (
            snapshot(target, vec![valid, (redundant, BlockState(0))]),
            SnapshotError::RedundantDefaultEntry {
                position: redundant,
            },
        ),
        (
            ChunkSnapshot {
                default_state: BlockState(8),
                ..snapshot(target, vec![valid])
            },
            SnapshotError::DefaultStateMismatch {
                expected: BlockState(0),
                actual: BlockState(8),
            },
        ),
        (
            snapshot(target, vec![valid, valid, valid, valid]),
            SnapshotError::World(WorldError::Capacity),
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(store.restore_chunk(&input), Err(expected));
        assert_eq!(store.snapshot_chunk(target), target_before);
        assert_eq!(store.snapshot_chunk(other), other_before);
        assert_eq!(store.loaded_chunks(), 2);
    }
    Ok(())
}

#[test]
fn replacement_at_full_capacity_is_ordered_and_independent() -> Result<(), SnapshotError> {
    let mut store = ChunkStore::new(BlockState(0), 1, 2);
    let target = ChunkPos { x: -1, z: -1 };
    let initial = snapshot(target, vec![(local(0, 0, 0), BlockState(1))]);
    store.restore_chunk(&initial)?;
    let input = snapshot(
        target,
        vec![
            (local(15, i32::MAX, 15), BlockState(u32::MAX)),
            (local(1, i32::MIN, 1), BlockState(4)),
        ],
    );
    store.restore_chunk(&input)?;
    let restored = store
        .snapshot_chunk(target)
        .ok_or(SnapshotError::World(WorldError::Unavailable))?;
    assert_eq!(restored.entries, vec![input.entries[1], input.entries[0]]);
    assert_eq!(
        store.block(BlockPos {
            x: -1,
            y: i32::MAX,
            z: -1
        }),
        Ok(BlockState(u32::MAX))
    );
    assert_eq!(
        store.block(BlockPos {
            x: -16,
            y: 0,
            z: -16
        }),
        Ok(BlockState(0))
    );
    let new_chunk = snapshot(ChunkPos { x: 0, z: 0 }, vec![]);
    assert_eq!(
        store.restore_chunk(&new_chunk),
        Err(SnapshotError::World(WorldError::Capacity))
    );
    assert_eq!(store.snapshot_chunk(target), Some(restored));
    assert!(!store.is_loaded(new_chunk.position));
    Ok(())
}

#[test]
fn empty_restore_obeys_zero_limits_and_replaces_contents() -> Result<(), SnapshotError> {
    let target = ChunkPos { x: 0, z: 0 };
    let empty = snapshot(target, vec![]);
    let mut no_chunks = ChunkStore::new(BlockState(0), 0, 0);
    assert_eq!(
        no_chunks.restore_chunk(&empty),
        Err(SnapshotError::World(WorldError::Capacity))
    );
    let mut no_entries = ChunkStore::new(BlockState(0), 1, 0);
    no_entries.restore_chunk(&empty)?;
    assert_eq!(no_entries.snapshot_chunk(target), Some(empty.clone()));
    assert_eq!(
        no_entries.restore_chunk(&snapshot(target, vec![(local(0, 0, 0), BlockState(1))])),
        Err(SnapshotError::World(WorldError::Capacity))
    );
    assert_eq!(no_entries.snapshot_chunk(target), Some(empty.clone()));
    let mut store = ChunkStore::new(BlockState(0), 1, 1);
    store.restore_chunk(&snapshot(target, vec![(local(0, 0, 0), BlockState(1))]))?;
    store.restore_chunk(&empty)?;
    assert_eq!(store.snapshot_chunk(target), Some(empty));
    assert_eq!(store.loaded_chunks(), 1);
    Ok(())
}

#[test]
fn invalid_new_snapshot_does_not_load_a_partial_chunk() {
    let target = ChunkPos { x: 0, z: 0 };
    let duplicate = local(0, 0, 0);
    let mut store = ChunkStore::new(BlockState(0), 1, 2);
    let input = snapshot(
        target,
        vec![(duplicate, BlockState(1)), (duplicate, BlockState(2))],
    );
    assert_eq!(
        store.restore_chunk(&input),
        Err(SnapshotError::DuplicateEntry {
            position: duplicate
        })
    );
    assert_eq!(store.loaded_chunks(), 0);
    assert_eq!(store.snapshot_chunk(target), None);
}

#[test]
fn exported_snapshot_can_be_restored_to_matching_store() -> Result<(), SnapshotError> {
    let target = ChunkPos { x: 1, z: -2 };
    let mut source = ChunkStore::new(BlockState(9), 1, 1);
    source.load_chunk(target).map_err(SnapshotError::World)?;
    source
        .set_block(
            BlockPos {
                x: 17,
                y: -123,
                z: -31,
            },
            BlockState(10),
        )
        .map_err(SnapshotError::World)?;
    let exported = source
        .snapshot_chunk(target)
        .ok_or(SnapshotError::World(WorldError::Unavailable))?;
    let mut destination = ChunkStore::new(BlockState(9), 1, 1);
    destination.restore_chunk(&exported)?;
    assert_eq!(destination.snapshot_chunk(target), Some(exported));
    Ok(())
}
