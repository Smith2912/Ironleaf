//! Authored queue assertions; compile only, never execute in this task.
use ironleaf_model::{BlockPos, BlockState, BlockWorld, WorldError};
use ironleaf_sim::{
    AdvanceError, BlockCommand, BlockCommandQueue, BlockOutcome, QueueError, Simulation,
};

const POSITION: BlockPos = BlockPos { x: -1, y: 0, z: 16 };

#[derive(Debug, PartialEq, Eq)]
struct World {
    state: BlockState,
    reads: std::cell::Cell<usize>,
    writes: usize,
}
impl World {
    fn new() -> Self {
        Self {
            state: BlockState(0),
            reads: std::cell::Cell::new(0),
            writes: 0,
        }
    }
}
impl BlockWorld for World {
    fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        assert_eq!(position, POSITION);
        self.reads.set(self.reads.get() + 1);
        Ok(self.state)
    }
    fn set_block(
        &mut self,
        position: BlockPos,
        replacement: BlockState,
    ) -> Result<BlockState, WorldError> {
        assert_eq!(position, POSITION);
        self.writes += 1;
        Ok(std::mem::replace(&mut self.state, replacement))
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
fn fifo_dependencies_are_applied_and_queue_is_reusable() -> Result<(), Box<dyn std::error::Error>> {
    // Error enums intentionally remain domain values rather than std::error types.
    let mut queue = match BlockCommandQueue::new(3) {
        Ok(queue) => queue,
        Err(error) => return Err(format!("unexpected constructor error: {error:?}").into()),
    };
    for entry in [command(0, 1), command(0, 99), command(1, 2)] {
        assert_eq!(queue.push(entry), Ok(()));
    }
    let mut simulation = Simulation::new(3);
    let mut world = World::new();
    let events = match queue.advance(&mut simulation, &mut world) {
        Ok(events) => events,
        Err(error) => return Err(format!("unexpected advance error: {error:?}").into()),
    };
    assert_eq!(events.len(), 3);
    assert_eq!(
        events[0].outcome,
        BlockOutcome::Applied {
            previous: BlockState(0),
            current: BlockState(1)
        }
    );
    assert_eq!(
        events[1].outcome,
        BlockOutcome::Conflict {
            expected: BlockState(0),
            actual: BlockState(1)
        }
    );
    assert_eq!(
        events[2].outcome,
        BlockOutcome::Applied {
            previous: BlockState(1),
            current: BlockState(2)
        }
    );
    assert_eq!(
        events
            .iter()
            .map(|event| event.command_index)
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(queue.is_empty());
    assert_eq!(world.state, BlockState(2));
    assert_eq!(queue.push(command(2, 3)), Ok(()));
    assert!(queue.advance(&mut simulation, &mut world).is_ok());
    assert_eq!(world.state, BlockState(3));
    assert_eq!(simulation.tick(), 2);
    Ok(())
}

#[test]
fn full_and_zero_capacity_pushes_preserve_contents() -> Result<(), QueueError> {
    let mut queue = BlockCommandQueue::new(1)?;
    queue.push(command(0, 1))?;
    assert_eq!(
        queue.push(command(1, 2)),
        Err(QueueError::Full { maximum: 1 })
    );
    assert_eq!(queue.commands(), &[command(0, 1)]);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue.max_commands(), 1);
    let mut empty = BlockCommandQueue::new(0)?;
    assert_eq!(
        empty.push(command(0, 1)),
        Err(QueueError::Full { maximum: 0 })
    );
    assert!(empty.is_empty());
    assert!(matches!(
        BlockCommandQueue::new(usize::MAX),
        Err(QueueError::AllocationCapacity)
    ));
    Ok(())
}

#[test]
fn rejected_advance_preserves_fifo_tick_and_world_access_counts() -> Result<(), QueueError> {
    let mut queue = BlockCommandQueue::new(2)?;
    queue.push(command(0, 1))?;
    queue.push(command(1, 2))?;
    let before = queue.commands().to_vec();
    let mut world = World::new();
    let mut simulation = Simulation::new(1);
    assert_eq!(
        queue.advance(&mut simulation, &mut world),
        Err(AdvanceError::TooManyCommands {
            supplied: 2,
            maximum: 1
        })
    );
    assert_eq!(queue.commands(), before);
    assert_eq!(simulation.tick(), 0);
    let mut simulation = Simulation::at_tick(u64::MAX, 2);
    assert_eq!(
        queue.advance(&mut simulation, &mut world),
        Err(AdvanceError::TickOverflow)
    );
    assert_eq!(queue.commands(), before);
    assert_eq!(simulation.tick(), u64::MAX);
    assert_eq!(world, World::new());
    // A rejection is retryable under a simulation with sufficient policy bounds.
    let mut simulation = Simulation::new(2);
    assert!(queue.advance(&mut simulation, &mut world).is_ok());
    assert!(queue.is_empty());
    assert_eq!(world.state, BlockState(2));
    Ok(())
}

#[test]
fn accepted_empty_queue_advance_still_advances_tick() -> Result<(), QueueError> {
    let mut queue = BlockCommandQueue::new(0)?;
    let mut simulation = Simulation::new(0);
    let mut world = World::new();
    assert_eq!(queue.advance(&mut simulation, &mut world), Ok(Vec::new()));
    assert_eq!(simulation.tick(), 1);
    assert!(queue.is_empty());
    assert_eq!(world, World::new());
    Ok(())
}

#[test]
fn accepted_world_failure_is_consumed_as_a_failure_event() -> Result<(), QueueError> {
    struct Unavailable;
    impl BlockWorld for Unavailable {
        fn block(&self, _: BlockPos) -> Result<BlockState, WorldError> {
            Err(WorldError::Unavailable)
        }
        fn set_block(&mut self, _: BlockPos, _: BlockState) -> Result<BlockState, WorldError> {
            Err(WorldError::Unavailable)
        }
    }
    let mut queue = BlockCommandQueue::new(1)?;
    queue.push(command(0, 1))?;
    let mut simulation = Simulation::new(1);
    let mut world = Unavailable;
    let result = queue.advance(&mut simulation, &mut world);
    assert!(
        matches!(result, Ok(events) if events.len() == 1 && events[0].outcome == BlockOutcome::WorldFailure {
            operation: ironleaf_sim::WorldOperation::Read,
            error: WorldError::Unavailable,
        })
    );
    assert!(queue.is_empty());
    assert_eq!(simulation.tick(), 1);
    Ok(())
}
