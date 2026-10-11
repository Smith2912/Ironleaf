use ironleaf_integration::{IntegrationError, apply_internal_frame};
use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos, WorldError};
use ironleaf_sim::{BlockOutcome, Simulation};
use ironleaf_wire::{WireError, frame::FrameLimits};
use ironleaf_world::ChunkStore;

const LIMITS: FrameLimits = FrameLimits {
    maximum_body_bytes: 64,
    maximum_length_prefix_bytes: 3,
};
// Original envelope: body length 21, command 0, x=-1, y=0, z=0, expected=0, new=7.
const COMMAND: [u8; 22] = [
    21, 0, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7,
];

#[test]
fn framing_simulation_and_loaded_chunk_connect() -> Result<(), WorldError> {
    let mut world = ChunkStore::new(BlockState(0), 1, 1);
    world.load_chunk(ChunkPos { x: -1, z: 0 })?;
    let mut simulation = Simulation::new(1);
    let result = apply_internal_frame(&COMMAND, LIMITS, &mut simulation, &mut world);
    assert!(
        matches!(result, Ok(Some((22, ref events))) if matches!(events[0].outcome, BlockOutcome::Applied { previous: BlockState(0), current: BlockState(7) }))
    );
    assert_eq!(
        world.block(BlockPos { x: -1, y: 0, z: 0 }),
        Ok(BlockState(7))
    );
    assert_eq!(simulation.tick(), 1);
    let result = apply_internal_frame(&COMMAND, LIMITS, &mut simulation, &mut world);
    assert!(
        matches!(result, Ok(Some((22, ref events))) if matches!(events[0].outcome, BlockOutcome::Conflict { .. }))
    );
    assert_eq!(
        world.block(BlockPos { x: -1, y: 0, z: 0 }),
        Ok(BlockState(7))
    );
    Ok(())
}

#[test]
fn malformed_or_partial_envelope_does_not_advance_tick() {
    let mut world = ChunkStore::new(BlockState(0), 1, 1);
    let mut simulation = Simulation::new(1);
    assert_eq!(
        apply_internal_frame(&COMMAND[..10], LIMITS, &mut simulation, &mut world),
        Ok(None)
    );
    assert_eq!(simulation.tick(), 0);
    let mut bad = COMMAND;
    bad[0] = 20;
    assert_eq!(
        apply_internal_frame(&bad, LIMITS, &mut simulation, &mut world),
        Err(IntegrationError::Wire(WireError::Incomplete))
    );
    assert_eq!(simulation.tick(), 0);
}
