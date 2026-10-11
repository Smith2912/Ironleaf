//! Original FIFO batch queue, independent of gameplay or transport rules.

use ironleaf_model::BlockWorld;

use crate::{AdvanceError, BlockCommand, BlockEvent, Simulation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueError {
    Full { maximum: usize },
    AllocationCapacity,
}

/// Bounded insertion-ordered commands, consumed together by an accepted step.
/// The configured maximum is an original caller policy, not a game rule.
#[derive(Debug)]
pub struct BlockCommandQueue {
    commands: Vec<BlockCommand>,
    max_commands: usize,
}

impl BlockCommandQueue {
    /// Reserves the whole configured capacity before returning a usable queue.
    /// Zero capacity is valid and permits empty advances only.
    pub fn new(max_commands: usize) -> Result<Self, QueueError> {
        let mut commands = Vec::new();
        commands
            .try_reserve_exact(max_commands)
            .map_err(|_| QueueError::AllocationCapacity)?;
        Ok(Self {
            commands,
            max_commands,
        })
    }

    pub fn commands(&self) -> &[BlockCommand] {
        &self.commands
    }

    pub fn len(&self) -> usize {
        self.commands.len()
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    pub fn max_commands(&self) -> usize {
        self.max_commands
    }

    /// Failures preserve every queued command and insertion order.
    pub fn push(&mut self, command: BlockCommand) -> Result<(), QueueError> {
        if self.commands.len() >= self.max_commands {
            return Err(QueueError::Full {
                maximum: self.max_commands,
            });
        }
        // Constructor reservation normally makes this a no-op. Keep any future
        // reservation failure before push, rather than an infallible growth path.
        self.commands
            .try_reserve_exact(1)
            .map_err(|_| QueueError::AllocationCapacity)?;
        self.commands.push(command);
        Ok(())
    }

    /// Passes the existing FIFO slice without copying or draining. A rejected
    /// advance retains all commands. An accepted step consumes all commands,
    /// including those with conflict/failure outcomes, and retains storage.
    pub fn advance<W: BlockWorld>(
        &mut self,
        simulation: &mut Simulation,
        world: &mut W,
    ) -> Result<Vec<BlockEvent>, AdvanceError> {
        let events = simulation.advance(world, &self.commands)?;
        self.commands.clear();
        Ok(events)
    }
}
