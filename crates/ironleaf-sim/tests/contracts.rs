//! Authored contract assertions; compile only, never execute in this task.
use ironleaf_model::{BlockPos, BlockState, BlockWorld, WorldError};
use ironleaf_sim::inventory::{Inventory, InventoryError, ItemId, Stack};
use ironleaf_sim::{AdvanceError, BlockCommand, BlockOutcome, Simulation, WorldOperation};

const POS: BlockPos = BlockPos {
    x: i32::MIN,
    y: i32::MAX,
    z: -1,
};

struct World {
    state: BlockState,
    read_error: Option<WorldError>,
    write_error: Option<WorldError>,
    writes: usize,
}
impl World {
    fn new() -> Self {
        Self {
            state: BlockState(0),
            read_error: None,
            write_error: None,
            writes: 0,
        }
    }
}
impl BlockWorld for World {
    fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        assert_eq!(position, POS);
        match self.read_error {
            Some(error) => Err(error),
            None => Ok(self.state),
        }
    }
    fn set_block(
        &mut self,
        position: BlockPos,
        state: BlockState,
    ) -> Result<BlockState, WorldError> {
        assert_eq!(position, POS);
        self.writes += 1;
        if let Some(error) = self.write_error {
            return Err(error);
        }
        Ok(std::mem::replace(&mut self.state, state))
    }
}
fn command(expected: u32, replacement: u32) -> BlockCommand {
    BlockCommand {
        position: POS,
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    }
}

#[test]
fn same_position_commands_observe_prior_success_in_order() -> Result<(), AdvanceError> {
    let mut world = World::new();
    let mut sim = Simulation::new(3);
    let events = sim.advance(&mut world, &[command(0, 1), command(0, 2), command(1, 3)])?;
    assert_eq!(events.len(), 3);
    assert_eq!(
        events
            .iter()
            .map(|event| event.command_index)
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(
        events
            .iter()
            .all(|event| event.tick == 1 && event.position == POS)
    );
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
            current: BlockState(3)
        }
    );
    assert_eq!(world.state, BlockState(3));
    assert_eq!(world.writes, 2);
    assert_eq!(sim.tick(), 1);
    Ok(())
}

#[test]
fn failed_world_operations_never_report_application() -> Result<(), AdvanceError> {
    let mut world = World::new();
    let mut sim = Simulation::new(2);
    world.write_error = Some(WorldError::Capacity);
    let events = sim.advance(&mut world, &[command(0, 9), command(0, 10)])?;
    assert!(events.iter().all(|event| event.outcome
        == BlockOutcome::WorldFailure {
            operation: WorldOperation::Write,
            error: WorldError::Capacity,
        }));
    assert_eq!(world.state, BlockState(0));
    assert_eq!(world.writes, 2);
    world.read_error = Some(WorldError::Unavailable);
    let events = sim.advance(&mut world, &[command(0, 9)])?;
    assert_eq!(
        events[0].outcome,
        BlockOutcome::WorldFailure {
            operation: WorldOperation::Read,
            error: WorldError::Unavailable
        }
    );
    assert_eq!(world.writes, 2);
    assert_eq!(sim.tick(), 2);
    Ok(())
}

#[test]
fn whole_step_rejections_leave_tick_and_world_untouched() {
    let mut world = World::new();
    // Any unexpected read would fail its position assertion.
    let invalid_pos = BlockCommand {
        position: BlockPos { x: 0, y: 0, z: 0 },
        ..command(0, 1)
    };
    let mut sim = Simulation::new(0);
    assert_eq!(
        sim.advance(&mut world, &[invalid_pos]),
        Err(AdvanceError::TooManyCommands {
            supplied: 1,
            maximum: 0
        })
    );
    assert_eq!(sim.tick(), 0);
    let mut sim = Simulation::at_tick(u64::MAX, 1);
    assert_eq!(
        sim.advance(&mut world, &[invalid_pos]),
        Err(AdvanceError::TickOverflow)
    );
    assert_eq!(sim.tick(), u64::MAX);
    assert_eq!(world.writes, 0);
    assert_eq!(world.state, BlockState(0));
}

#[test]
fn empty_steps_and_final_representable_tick_are_explicit() -> Result<(), AdvanceError> {
    let mut world = World::new();
    let mut sim = Simulation::at_tick(u64::MAX - 1, 0);
    assert!(sim.advance(&mut world, &[])?.is_empty());
    assert_eq!(sim.tick(), u64::MAX);
    assert_eq!(
        sim.advance(&mut world, &[]),
        Err(AdvanceError::TickOverflow)
    );
    Ok(())
}

fn seeded(
    max_count: u32,
    left: u32,
    right: Option<(ItemId, u32)>,
) -> Result<Inventory, InventoryError> {
    let mut inventory = Inventory::new(2, 2, max_count)?;
    inventory.set_slot(0, Some(Stack::new(ItemId(7), left)?))?;
    if let Some((item, count)) = right {
        inventory.set_slot(1, Some(Stack::new(item, count)?))?;
    }
    Ok(inventory)
}

#[test]
fn transfers_conserve_identity_and_count_and_clear_empty_sources() -> Result<(), InventoryError> {
    let mut inventory = seeded(100, 9, None)?;
    let event = inventory.transfer(0, 1, 4)?;
    assert_eq!(event.item, ItemId(7));
    assert_eq!(event.count, 4);
    assert_eq!(event.source_after, Some(Stack::new(ItemId(7), 5)?));
    assert_eq!(event.destination_after, Stack::new(ItemId(7), 4)?);
    let event = inventory.transfer(0, 1, 5)?;
    assert_eq!(event.source_after, None);
    assert_eq!(inventory.slots(), &[None, Some(Stack::new(ItemId(7), 9)?)]);
    Ok(())
}

#[test]
fn transfer_failures_preserve_every_slot() -> Result<(), InventoryError> {
    let cases = [
        (seeded(10, 7, None)?, 0, 0, 1, InventoryError::SameSlot),
        (seeded(10, 7, None)?, 0, 1, 0, InventoryError::ZeroCount),
        (
            seeded(10, 7, None)?,
            0,
            2,
            1,
            InventoryError::SlotOutOfBounds,
        ),
        (
            seeded(10, 7, None)?,
            2,
            0,
            1,
            InventoryError::SlotOutOfBounds,
        ),
        (seeded(10, 7, None)?, 1, 0, 1, InventoryError::EmptySource),
        (
            seeded(10, 7, None)?,
            0,
            1,
            8,
            InventoryError::InsufficientCount,
        ),
        (
            seeded(10, 7, Some((ItemId(8), 1)))?,
            0,
            1,
            1,
            InventoryError::ItemMismatch,
        ),
        (
            seeded(10, 7, Some((ItemId(7), 9)))?,
            0,
            1,
            2,
            InventoryError::CountCapacity,
        ),
        (
            seeded(u32::MAX, 7, Some((ItemId(7), u32::MAX)))?,
            0,
            1,
            1,
            InventoryError::CountOverflow,
        ),
    ];
    for (mut inventory, source, destination, count, error) in cases {
        let before = inventory.clone();
        assert_eq!(inventory.transfer(source, destination, count), Err(error));
        assert_eq!(inventory, before);
    }
    Ok(())
}

#[test]
fn initialization_and_replacement_enforce_explicit_policy() -> Result<(), InventoryError> {
    assert_eq!(Inventory::new(3, 2, 1), Err(InventoryError::SlotCapacity));
    assert_eq!(
        Inventory::new(2, 2, 0),
        Err(InventoryError::InvalidCountLimit)
    );
    assert_eq!(
        Inventory::new(usize::MAX, usize::MAX, 1),
        Err(InventoryError::AllocationCapacity)
    );
    assert_eq!(Stack::new(ItemId(0), 0), Err(InventoryError::ZeroCount));
    let mut inventory = seeded(10, 7, None)?;
    let before = inventory.clone();
    assert_eq!(
        inventory.set_slot(0, Some(Stack::new(ItemId(7), 11)?)),
        Err(InventoryError::CountCapacity)
    );
    assert_eq!(inventory, before);
    assert_eq!(
        inventory.set_slot(2, None),
        Err(InventoryError::SlotOutOfBounds)
    );
    assert_eq!(inventory, before);
    assert_eq!(
        inventory.set_slot(0, None)?,
        Some(Stack::new(ItemId(7), 7)?)
    );
    assert_eq!(Inventory::new(0, 0, 1)?.slots(), &[]);
    Ok(())
}
