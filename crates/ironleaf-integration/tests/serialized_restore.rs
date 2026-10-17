use ironleaf_integration::{IntegrationError, restore_internal_snapshot};
use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos};
use ironleaf_sim::{BlockCommand, BlockCommandQueue, Simulation};
use ironleaf_world::{
    ChunkSnapshot, ChunkStore, LocalBlockPos, SnapshotError,
    snapshot::{CodecError, SnapshotLimits, encode_snapshot},
};

fn limits() -> SnapshotLimits {
    SnapshotLimits {
        maximum_bytes: 128,
        maximum_entries: 4,
    }
}

fn snapshot(default_state: BlockState) -> ChunkSnapshot {
    ChunkSnapshot {
        position: ChunkPos { x: -1, z: -1 },
        default_state,
        entries: vec![(
            LocalBlockPos {
                x: 15,
                y: -64,
                z: 15,
            },
            BlockState(7),
        )],
    }
}

#[test]
fn decoded_restore_supplies_state_to_a_queued_step() -> Result<(), String> {
    let bytes =
        encode_snapshot(&snapshot(BlockState(0)), limits()).map_err(|e| format!("{e:?}"))?;
    let mut world = ChunkStore::new(BlockState(0), 1, 4);
    let mut queue = BlockCommandQueue::new(1).map_err(|e| format!("{e:?}"))?;
    let mut simulation = Simulation::new(1);
    let position = BlockPos {
        x: -1,
        y: -64,
        z: -1,
    };
    queue
        .push(BlockCommand {
            position,
            expected: BlockState(7),
            replacement: BlockState(8),
        })
        .map_err(|e| format!("{e:?}"))?;
    restore_internal_snapshot(&bytes, limits(), &mut world).map_err(|e| format!("{e:?}"))?;
    assert_eq!(simulation.tick(), 0);
    assert_eq!(queue.len(), 1);
    assert_eq!(world.block(position), Ok(BlockState(7)));
    let events = queue
        .advance(&mut simulation, &mut world)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(events.len(), 1);
    assert!(queue.is_empty());
    assert_eq!(simulation.tick(), 1);
    assert_eq!(world.block(position), Ok(BlockState(8)));
    Ok(())
}

#[test]
fn decode_and_restore_rejections_preserve_resident_state() -> Result<(), String> {
    let position = BlockPos {
        x: -1,
        y: -64,
        z: -1,
    };
    let mut world = ChunkStore::new(BlockState(0), 1, 4);
    world
        .load_chunk(ChunkPos { x: -1, z: -1 })
        .map_err(|e| format!("{e:?}"))?;
    world
        .set_block(position, BlockState(9))
        .map_err(|e| format!("{e:?}"))?;
    let bytes =
        encode_snapshot(&snapshot(BlockState(0)), limits()).map_err(|e| format!("{e:?}"))?;
    let mut malformed = bytes.clone();
    malformed.push(0);
    assert!(matches!(
        restore_internal_snapshot(&malformed, limits(), &mut world),
        Err(IntegrationError::SnapshotCodec(
            CodecError::LengthMismatch { .. }
        ))
    ));
    assert_eq!(world.block(position), Ok(BlockState(9)));
    let other_default =
        encode_snapshot(&snapshot(BlockState(1)), limits()).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        restore_internal_snapshot(&other_default, limits(), &mut world),
        Err(IntegrationError::SnapshotRestore(
            SnapshotError::DefaultStateMismatch { .. }
        ))
    ));
    assert_eq!(world.loaded_chunks(), 1);
    assert_eq!(world.block(position), Ok(BlockState(9)));
    Ok(())
}
