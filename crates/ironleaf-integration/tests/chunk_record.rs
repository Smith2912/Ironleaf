use ironleaf_integration::{
    IntegrationError, decode_internal_nbt_view_frame, restore_internal_chunk_record,
};
use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos};
use ironleaf_nbt::{NbtLimits, RootMode, views::ValueView};
use ironleaf_sim::{BlockCommand, BlockCommandQueue, BlockOutcome, Simulation};
use ironleaf_storage::{RecordLimits, write_chunk_record};
use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};
use ironleaf_world::{ChunkSnapshot, ChunkStore, LocalBlockPos, SnapshotError};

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
const LIMITS: RecordLimits = RecordLimits {
    maximum_bytes: 256,
    maximum_entries: 2,
};

#[test]
fn record_frame_restore_and_queued_mutation_compose() -> Result<(), String> {
    for mode in [RootMode::NamedFile, RootMode::UnnamedNetwork] {
        let mut output = [0x55; 256];
        let written = write_chunk_record(&snapshot(BlockState(0)), mode, LIMITS, &mut output)
            .map_err(|e| format!("{e:?}"))?;
        assert!(output[written..].iter().all(|&value| value == 0x55));
        let frame_limits = FrameLimits {
            maximum_body_bytes: 257,
            maximum_length_prefix_bytes: 3,
        };
        let frame = encode_uncompressed(1, &output[..written], frame_limits)
            .map_err(|e| format!("{e:?}"))?;
        let viewed = decode_internal_nbt_view_frame(
            &frame,
            frame_limits,
            mode,
            NbtLimits {
                maximum_bytes: 256,
                maximum_depth: 4,
                maximum_tags: 16,
                maximum_collection_length: 5,
                maximum_string_bytes: 13,
            },
        )
        .map_err(|e| format!("{e:?}"))?
        .ok_or("complete frame missing")?;
        assert_eq!(viewed.consumed, frame.len());
        let ValueView::Compound(root) = viewed.root.value else {
            return Err("root type".into());
        };
        assert!(matches!(
            root.find_unique(b"schemaVersion"),
            Ok(Some(ValueView::Int(1)))
        ));
        let mut world = ChunkStore::new(BlockState(0), 1, 2);
        let position = BlockPos {
            x: -1,
            y: -64,
            z: -1,
        };
        let mut queue = BlockCommandQueue::new(1).map_err(|e| format!("{e:?}"))?;
        queue
            .push(BlockCommand {
                position,
                expected: BlockState(7),
                replacement: BlockState(8),
            })
            .map_err(|e| format!("{e:?}"))?;
        let mut simulation = Simulation::new(1);
        restore_internal_chunk_record(&output[..written], mode, LIMITS, &mut world)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(simulation.tick(), 0);
        assert_eq!(queue.len(), 1);
        assert_eq!(world.block(position), Ok(BlockState(7)));
        let events = queue
            .advance(&mut simulation, &mut world)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].outcome,
            BlockOutcome::Applied {
                previous: BlockState(7),
                current: BlockState(8)
            }
        );
        assert_eq!(world.block(position), Ok(BlockState(8)));
        assert_eq!(simulation.tick(), 1);
        assert!(queue.is_empty());
    }
    Ok(())
}

#[test]
fn malformed_record_and_default_mismatch_preserve_world() -> Result<(), String> {
    let mut world = ChunkStore::new(BlockState(0), 1, 2);
    world
        .restore_chunk(&snapshot(BlockState(0)))
        .map_err(|e| format!("{e:?}"))?;
    let before = world
        .snapshot_chunk(ChunkPos { x: -1, z: -1 })
        .ok_or("resident chunk missing")?;
    let mut output = [0; 256];
    let written = write_chunk_record(
        &snapshot(BlockState(0)),
        RootMode::NamedFile,
        LIMITS,
        &mut output,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        restore_internal_chunk_record(
            &output[..written - 1],
            RootMode::NamedFile,
            LIMITS,
            &mut world
        ),
        Err(IntegrationError::Record(_))
    ));
    assert_eq!(
        world.snapshot_chunk(ChunkPos { x: -1, z: -1 }),
        Some(before.clone())
    );
    let written = write_chunk_record(
        &snapshot(BlockState(1)),
        RootMode::NamedFile,
        LIMITS,
        &mut output,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        restore_internal_chunk_record(&output[..written], RootMode::NamedFile, LIMITS, &mut world),
        Err(IntegrationError::SnapshotRestore(
            SnapshotError::DefaultStateMismatch { .. }
        ))
    ));
    assert_eq!(
        world.snapshot_chunk(ChunkPos { x: -1, z: -1 }),
        Some(before)
    );
    Ok(())
}
