use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos, WorldError};
use ironleaf_world::{ChunkStore, chunk_position, local_position};

fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}

#[test]
fn euclidean_boundaries_and_extremes() {
    for (world, chunk, local) in [
        (i32::MIN, -134217728, 0),
        (-17, -2, 15),
        (-16, -1, 0),
        (-1, -1, 15),
        (0, 0, 0),
        (15, 0, 15),
        (16, 1, 0),
        (i32::MAX, 134217727, 15),
    ] {
        let position = pos(world, i32::MIN, world);
        assert_eq!(chunk_position(position), ChunkPos { x: chunk, z: chunk });
        assert_eq!(local_position(position).x, local);
        assert_eq!(local_position(position).z, local);
        assert_eq!(local_position(position).y, i32::MIN);
    }
}

#[test]
fn unavailable_reads_and_writes_do_not_load() {
    let mut store = ChunkStore::new(BlockState(7), 2, 2);
    assert_eq!(store.block(pos(-1, 0, 0)), Err(WorldError::Unavailable));
    assert_eq!(
        store.set_block(pos(-1, 0, 0), BlockState(9)),
        Err(WorldError::Unavailable)
    );
    assert_eq!(store.loaded_chunks(), 0);
    assert_eq!(store.snapshot_chunk(ChunkPos { x: -1, z: 0 }), None);
}

#[test]
fn loaded_absence_and_write_previous_state() -> Result<(), WorldError> {
    let mut store = ChunkStore::new(BlockState(7), 1, 2);
    store.load_chunk(ChunkPos { x: -1, z: 0 })?;
    let position = pos(-1, i32::MAX, 0);
    assert_eq!(store.block(position), Ok(BlockState(7)));
    assert_eq!(store.set_block(position, BlockState(9)), Ok(BlockState(7)));
    assert_eq!(store.set_block(position, BlockState(11)), Ok(BlockState(9)));
    assert_eq!(store.block(position), Ok(BlockState(11)));
    Ok(())
}

#[test]
fn chunk_capacity_failure_preserves_existing_contents() -> Result<(), WorldError> {
    let mut store = ChunkStore::new(BlockState(0), 1, 1);
    let first = ChunkPos { x: 0, z: 0 };
    let second = ChunkPos { x: 1, z: 0 };
    assert_eq!(store.load_chunk(first), Ok(true));
    store.set_block(pos(0, 0, 0), BlockState(3))?;
    let before = store.snapshot_chunk(first);
    assert_eq!(store.load_chunk(second), Err(WorldError::Capacity));
    assert_eq!(store.load_chunk(first), Ok(false));
    assert_eq!(store.snapshot_chunk(first), before);
    assert!(!store.is_loaded(second));
    assert_eq!(store.loaded_chunks(), 1);
    Ok(())
}

#[test]
fn entry_capacity_is_atomic_and_updates_or_removals_work_when_full() -> Result<(), WorldError> {
    let mut store = ChunkStore::new(BlockState(0), 1, 1);
    let chunk = ChunkPos { x: 0, z: 0 };
    store.load_chunk(chunk)?;
    store.set_block(pos(0, 0, 0), BlockState(3))?;
    let before = store.snapshot_chunk(chunk);
    assert_eq!(
        store.set_block(pos(1, 0, 0), BlockState(4)),
        Err(WorldError::Capacity)
    );
    assert_eq!(store.snapshot_chunk(chunk), before);
    assert_eq!(
        store.set_block(pos(0, 0, 0), BlockState(5)),
        Ok(BlockState(3))
    );
    assert_eq!(
        store.set_block(pos(1, 0, 0), BlockState(0)),
        Ok(BlockState(0))
    );
    assert_eq!(
        store.set_block(pos(0, 0, 0), BlockState(0)),
        Ok(BlockState(5))
    );
    assert_eq!(
        store
            .snapshot_chunk(chunk)
            .ok_or(WorldError::Unavailable)?
            .entries
            .len(),
        0
    );
    assert_eq!(
        store.set_block(pos(1, 0, 0), BlockState(4)),
        Ok(BlockState(0))
    );
    Ok(())
}

#[test]
fn per_chunk_limits_are_independent_and_unload_frees_capacity() -> Result<(), WorldError> {
    let mut store = ChunkStore::new(BlockState(0), 2, 1);
    let first = ChunkPos { x: -1, z: -1 };
    let second = ChunkPos { x: 0, z: 0 };
    store.load_chunk(first)?;
    store.load_chunk(second)?;
    store.set_block(pos(-1, -100, -1), BlockState(2))?;
    store.set_block(pos(0, 100, 0), BlockState(3))?;
    assert!(store.unload_chunk(first));
    assert!(!store.unload_chunk(first));
    assert_eq!(store.block(pos(-1, -100, -1)), Err(WorldError::Unavailable));
    store.load_chunk(first)?;
    assert_eq!(store.block(pos(-1, -100, -1)), Ok(BlockState(0)));
    assert_eq!(store.block(pos(0, 100, 0)), Ok(BlockState(3)));
    Ok(())
}

#[test]
fn zero_limits_have_explicit_behavior() -> Result<(), WorldError> {
    let chunk = ChunkPos { x: 0, z: 0 };
    let mut no_chunks = ChunkStore::new(BlockState(0), 0, 10);
    assert_eq!(no_chunks.load_chunk(chunk), Err(WorldError::Capacity));
    let mut no_entries = ChunkStore::new(BlockState(8), 1, 0);
    no_entries.load_chunk(chunk)?;
    assert_eq!(
        no_entries.set_block(pos(0, 0, 0), BlockState(9)),
        Err(WorldError::Capacity)
    );
    assert_eq!(
        no_entries.set_block(pos(0, 0, 0), BlockState(8)),
        Ok(BlockState(8))
    );
    assert_eq!(no_entries.block(pos(0, 0, 0)), Ok(BlockState(8)));
    Ok(())
}

#[test]
fn snapshots_are_ordered_owned_and_do_not_alias_mutations() -> Result<(), WorldError> {
    let mut store = ChunkStore::new(BlockState(0), 1, 2);
    let chunk = ChunkPos { x: 0, z: 0 };
    store.load_chunk(chunk)?;
    store.set_block(pos(2, 0, 1), BlockState(5))?;
    store.set_block(pos(1, 0, 2), BlockState(4))?;
    let snapshot = store.snapshot_chunk(chunk).ok_or(WorldError::Unavailable)?;
    assert_eq!(snapshot.entries[0].0.x, 1);
    assert_eq!(snapshot.entries[1].0.x, 2);
    store.set_block(pos(1, 0, 2), BlockState(6))?;
    assert_eq!(snapshot.entries[0].1, BlockState(4));
    Ok(())
}
