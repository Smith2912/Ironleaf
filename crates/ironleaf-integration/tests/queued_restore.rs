use ironleaf_integration::{IntegrationError, enqueue_internal_frame};
use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos};
use ironleaf_sim::{AdvanceError, BlockCommandQueue, BlockOutcome, QueueError, Simulation};
use ironleaf_wire::frame::FrameLimits;
use ironleaf_world::{ChunkSnapshot, ChunkStore, LocalBlockPos};

const LIMITS: FrameLimits = FrameLimits {
    maximum_body_bytes: 64,
    maximum_length_prefix_bytes: 3,
};
// Original internal bytes, not a captured Minecraft packet.
const COMMAND: [u8; 22] = [
    21, 0, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 9,
];

#[test]
fn restored_world_accepts_queued_validated_mutation() -> Result<(), QueueError> {
    let mut world = ChunkStore::new(BlockState(0), 1, 1);
    let snapshot = ChunkSnapshot {
        position: ChunkPos { x: -1, z: 0 },
        default_state: BlockState(0),
        entries: vec![(LocalBlockPos { x: 15, y: 0, z: 0 }, BlockState(7))],
    };
    assert_eq!(world.restore_chunk(&snapshot), Ok(()));
    let mut queue = BlockCommandQueue::new(1)?;
    assert_eq!(
        enqueue_internal_frame(&COMMAND, LIMITS, &mut queue),
        Ok(Some(COMMAND.len()))
    );
    let mut rejected_step = Simulation::new(0);
    assert_eq!(
        queue.advance(&mut rejected_step, &mut world),
        Err(AdvanceError::TooManyCommands {
            supplied: 1,
            maximum: 0
        })
    );
    assert_eq!(queue.len(), 1);
    assert_eq!(rejected_step.tick(), 0);
    let mut simulation = Simulation::new(1);
    let result = queue.advance(&mut simulation, &mut world);
    assert!(
        matches!(result, Ok(ref events) if events.len() == 1 && events[0].outcome == BlockOutcome::Applied { previous: BlockState(7), current: BlockState(9) })
    );
    assert!(queue.is_empty());
    assert_eq!(
        world.block(BlockPos { x: -1, y: 0, z: 0 }),
        Ok(BlockState(9))
    );
    Ok(())
}

#[test]
fn partial_bad_or_backpressured_frames_do_not_enqueue() -> Result<(), QueueError> {
    let mut queue = BlockCommandQueue::new(1)?;
    assert_eq!(
        enqueue_internal_frame(&COMMAND[..10], LIMITS, &mut queue),
        Ok(None)
    );
    assert!(queue.is_empty());
    let mut bad = COMMAND;
    bad[1] = 99;
    assert_eq!(
        enqueue_internal_frame(&bad, LIMITS, &mut queue),
        Err(IntegrationError::UnknownInternalCommand)
    );
    assert!(queue.is_empty());
    assert_eq!(
        enqueue_internal_frame(&COMMAND, LIMITS, &mut queue),
        Ok(Some(COMMAND.len()))
    );
    let before = queue.commands().to_vec();
    assert_eq!(
        enqueue_internal_frame(&COMMAND, LIMITS, &mut queue),
        Err(IntegrationError::Queue(QueueError::Full { maximum: 1 }))
    );
    assert_eq!(queue.commands(), before);
    Ok(())
}
