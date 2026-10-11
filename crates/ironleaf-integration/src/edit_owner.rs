//! Original one-chunk edit ownership and checkpoint acknowledgment contracts.
use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos, WorldError};
use ironleaf_sim::{AdvanceError, BlockCommand, BlockEvent, BlockOutcome, Simulation};
use ironleaf_world::{ChunkSnapshot, ChunkStore, SnapshotError, chunk_position};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    Restore(SnapshotError),
    Simulation(AdvanceError),
    WrongChunk,
    RevisionOverflow,
    InvalidGeneration,
    GenerationOverflow,
    GenerationMismatch { expected: u64, actual: u64 },
    StaleCheckpoint,
    SnapshotUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedCheckpoint {
    snapshot: ChunkSnapshot,
    revision: u64,
    expected_generation: Option<u64>,
}

impl PreparedCheckpoint {
    pub fn snapshot(&self) -> &ChunkSnapshot {
        &self.snapshot
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn expected_generation(&self) -> Option<u64> {
        self.expected_generation
    }
}

/// Owns exactly one resident chunk. All mutable state is private; neither world
/// mutation nor generation changes can bypass this owner's revision contract.
#[derive(Debug)]
pub struct ChunkEditor {
    world: ChunkStore,
    simulation: Simulation,
    position: ChunkPos,
    revision: u64,
    persisted_generation: Option<u64>,
    dirty: bool,
}

impl ChunkEditor {
    pub fn new(snapshot: ChunkSnapshot, maximum_entries: usize) -> Result<Self, EditError> {
        Self::construct(snapshot, None, maximum_entries, true)
    }

    pub fn from_stored(
        snapshot: ChunkSnapshot,
        generation: u64,
        maximum_entries: usize,
    ) -> Result<Self, EditError> {
        if generation == 0 {
            return Err(EditError::InvalidGeneration);
        }
        Self::construct(snapshot, Some(generation), maximum_entries, false)
    }

    fn construct(
        snapshot: ChunkSnapshot,
        generation: Option<u64>,
        maximum_entries: usize,
        dirty: bool,
    ) -> Result<Self, EditError> {
        let position = snapshot.position;
        let mut world = ChunkStore::new(snapshot.default_state, 1, maximum_entries);
        world.restore_chunk(&snapshot).map_err(EditError::Restore)?;
        Ok(Self {
            world,
            simulation: Simulation::new(1),
            position,
            revision: 0,
            persisted_generation: generation,
            dirty,
        })
    }

    pub fn position(&self) -> ChunkPos {
        self.position
    }
    pub fn default_state(&self) -> BlockState {
        self.world.default_state()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn persisted_generation(&self) -> Option<u64> {
        self.persisted_generation
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        self.world.block(position)
    }

    /// Conservative revision overflow rejection precedes even a conflict/no-op.
    /// Accepted commands advance the logical tick; only changed successful writes
    /// advance the edit revision and mark dirty. World failures remain events.
    pub fn apply(&mut self, command: BlockCommand) -> Result<BlockEvent, EditError> {
        if chunk_position(command.position) != self.position {
            return Err(EditError::WrongChunk);
        }
        let next_revision = self
            .revision
            .checked_add(1)
            .ok_or(EditError::RevisionOverflow)?;
        let events = self
            .simulation
            .advance(&mut self.world, &[command])
            .map_err(EditError::Simulation)?;
        // Simulation returns exactly one event for this single-command batch.
        let event = events[0];
        if matches!(event.outcome, BlockOutcome::Applied { previous, current } if previous != current)
        {
            self.revision = next_revision;
            self.dirty = true;
        }
        Ok(event)
    }

    /// Captures a sorted owned snapshot. Existing ChunkStore snapshot allocation
    /// uses standard infallible allocation behavior, not recoverable OOM errors.
    pub fn prepare_checkpoint(&self) -> Result<PreparedCheckpoint, EditError> {
        let snapshot = self
            .world
            .snapshot_chunk(self.position)
            .ok_or(EditError::SnapshotUnavailable)?;
        Ok(PreparedCheckpoint {
            snapshot,
            revision: self.revision,
            expected_generation: self.persisted_generation,
        })
    }

    /// Call before external I/O. Content equality also rejects tokens from an
    /// editor with equal position/revision/generation but different block data.
    pub fn validate_checkpoint(&self, checkpoint: &PreparedCheckpoint) -> Result<(), EditError> {
        if checkpoint.snapshot.position != self.position
            || checkpoint.revision != self.revision
            || checkpoint.expected_generation != self.persisted_generation
        {
            return Err(EditError::StaleCheckpoint);
        }
        let current = self
            .world
            .snapshot_chunk(self.position)
            .ok_or(EditError::SnapshotUnavailable)?;
        if checkpoint.snapshot != current {
            return Err(EditError::StaleCheckpoint);
        }
        Ok(())
    }

    /// Records caller-reported visibility and durability only after revalidation.
    /// An unconfirmed visible generation advances but leaves the editor dirty.
    pub fn accept_checkpoint(
        &mut self,
        checkpoint: &PreparedCheckpoint,
        new_generation: u64,
        durable: bool,
    ) -> Result<(), EditError> {
        self.validate_checkpoint(checkpoint)?;
        if new_generation == 0 {
            return Err(EditError::InvalidGeneration);
        }
        let expected = checkpoint
            .expected_generation
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(EditError::GenerationOverflow)?;
        if new_generation != expected {
            return Err(EditError::GenerationMismatch {
                expected,
                actual: new_generation,
            });
        }
        self.persisted_generation = Some(new_generation);
        self.dirty = !durable;
        Ok(())
    }
}

#[cfg(test)]
mod boundary_source {
    use super::*;

    #[test]
    fn exhausted_revision_and_tick_reject_before_edit_mutation() -> Result<(), EditError> {
        let snapshot = ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries: vec![],
        };
        let mut owner = ChunkEditor::from_stored(snapshot, 1, 1)?;
        let command = BlockCommand {
            position: BlockPos { x: 0, y: 0, z: 0 },
            expected: BlockState(1),
            replacement: BlockState(2),
        };
        // Private test-only setup reaches a boundary unavailable through short
        // public edit sequences. There is no production counter setter.
        owner.revision = u64::MAX;
        let token = owner.prepare_checkpoint()?;
        assert_eq!(owner.apply(command), Err(EditError::RevisionOverflow));
        assert_eq!(owner.simulation.tick(), 0);
        assert_eq!(owner.prepare_checkpoint()?, token);
        assert!(!owner.is_dirty());
        owner.revision = 0;
        owner.simulation = Simulation::at_tick(u64::MAX, 1);
        let token = owner.prepare_checkpoint()?;
        assert_eq!(
            owner.apply(command),
            Err(EditError::Simulation(AdvanceError::TickOverflow))
        );
        assert_eq!(owner.prepare_checkpoint()?, token);
        assert_eq!(owner.revision(), 0);
        assert!(!owner.is_dirty());
        Ok(())
    }
}
