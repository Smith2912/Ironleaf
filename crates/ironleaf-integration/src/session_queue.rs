//! Original bounded FIFO commands connected to resident session custody.
use ironleaf_sim::{BlockCommand, QueueError};

use crate::session::{SessionCommandResult, SessionError, WorldSession};

#[derive(Debug)]
pub struct SessionCommandQueue {
    commands: Vec<BlockCommand>,
    maximum_commands: usize,
}

impl SessionCommandQueue {
    /// Reserve all command storage before admission. Zero capacity is valid.
    pub fn new(maximum_commands: usize) -> Result<Self, QueueError> {
        let mut commands = Vec::new();
        commands
            .try_reserve_exact(maximum_commands)
            .map_err(|_| QueueError::AllocationCapacity)?;
        Ok(Self {
            commands,
            maximum_commands,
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
    pub fn maximum_commands(&self) -> usize {
        self.maximum_commands
    }

    /// Admission failure preserves the complete FIFO; commands carry opaque states.
    pub fn push(&mut self, command: BlockCommand) -> Result<(), QueueError> {
        if self.commands.len() >= self.maximum_commands {
            return Err(QueueError::Full {
                maximum: self.maximum_commands,
            });
        }
        self.commands
            .try_reserve_exact(1)
            .map_err(|_| QueueError::AllocationCapacity)?;
        self.commands.push(command);
        Ok(())
    }

    /// Whole-step rejection preserves queued commands and session state. An accepted
    /// step consumes all commands, including conflicts/unloaded/capacity failures.
    /// This is per-command atomicity, never rollback of an accepted batch.
    pub fn advance(
        &mut self,
        session: &mut WorldSession,
    ) -> Result<Vec<SessionCommandResult>, SessionError> {
        let results = session.apply_step(&self.commands)?;
        self.commands.clear();
        Ok(results)
    }

    /// Explicitly discard pending intent only; never reverse prior accepted effects.
    pub fn cancel_all(&mut self) -> usize {
        let count = self.commands.len();
        self.commands.clear();
        count
    }
}
