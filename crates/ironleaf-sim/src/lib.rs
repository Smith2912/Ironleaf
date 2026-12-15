//! Original bounded mutation contracts. No Minecraft gameplay compatibility claim.

pub mod combat_effects;
pub mod crafting;
pub mod crafting_grid;
pub mod ender_dragon;
pub mod entities;
pub mod fluids;
pub mod game_rules;
pub mod ground_items;
pub mod ground_locomotion;
pub mod inventory;
pub mod loot_tables;
pub mod mining_tools;
pub mod mob_ai;
pub mod mob_behaviors;
pub mod movement;
pub mod player_motion;
pub mod portals;
mod queue;
pub mod redstone;
pub mod survival_mechanics;
pub mod timer_queue;
pub mod vanilla_recipes;
pub mod world_ticks;

pub use queue::{BlockCommandQueue, QueueError};

use ironleaf_model::{BlockPos, BlockState, BlockWorld, WorldError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockCommand {
    pub position: BlockPos,
    pub expected: BlockState,
    pub replacement: BlockState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldOperation {
    Read,
    Write,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockOutcome {
    Applied {
        previous: BlockState,
        current: BlockState,
    },
    Conflict {
        expected: BlockState,
        actual: BlockState,
    },
    WorldFailure {
        operation: WorldOperation,
        error: WorldError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockEvent {
    pub tick: u64,
    pub command_index: usize,
    pub position: BlockPos,
    pub outcome: BlockOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceError {
    TooManyCommands { supplied: usize, maximum: usize },
    TickOverflow,
    EventCapacity,
}

/// One exclusive world writer; callers supply commands in their intended order.
/// A tick is a logical sequence number, with no wall-clock or game-rate meaning.
#[derive(Debug)]
pub struct Simulation {
    tick: u64,
    max_commands: usize,
}

impl Simulation {
    pub fn new(max_commands: usize) -> Self {
        Self {
            tick: 0,
            max_commands,
        }
    }

    /// Explicit initial sequence for restored caller-owned state.
    pub fn at_tick(tick: u64, max_commands: usize) -> Self {
        Self { tick, max_commands }
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn max_commands(&self) -> usize {
        self.max_commands
    }

    /// Rejects whole-step bounds, sequence overflow and event reservation failure
    /// before touching the world. Otherwise advances once, including empty steps.
    /// Individual failures emit failure outcomes and processing continues.
    /// This is ordered per-command atomicity, not whole-batch rollback.
    pub fn advance<W: BlockWorld>(
        &mut self,
        world: &mut W,
        commands: &[BlockCommand],
    ) -> Result<Vec<BlockEvent>, AdvanceError> {
        if commands.len() > self.max_commands {
            return Err(AdvanceError::TooManyCommands {
                supplied: commands.len(),
                maximum: self.max_commands,
            });
        }
        let next_tick = self.tick.checked_add(1).ok_or(AdvanceError::TickOverflow)?;
        let mut events = Vec::new();
        events
            .try_reserve_exact(commands.len())
            .map_err(|_| AdvanceError::EventCapacity)?;
        for (command_index, command) in commands.iter().enumerate() {
            let outcome = match world.block(command.position) {
                Err(error) => BlockOutcome::WorldFailure {
                    operation: WorldOperation::Read,
                    error,
                },
                Ok(actual) if actual != command.expected => BlockOutcome::Conflict {
                    expected: command.expected,
                    actual,
                },
                Ok(_) => match world.set_block(command.position, command.replacement) {
                    Ok(previous) => BlockOutcome::Applied {
                        previous,
                        current: command.replacement,
                    },
                    Err(error) => BlockOutcome::WorldFailure {
                        operation: WorldOperation::Write,
                        error,
                    },
                },
            };
            events.push(BlockEvent {
                tick: next_tick,
                command_index,
                position: command.position,
                outcome,
            });
        }
        self.tick = next_tick;
        Ok(events)
    }
}
