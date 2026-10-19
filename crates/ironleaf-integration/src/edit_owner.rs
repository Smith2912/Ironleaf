//! Original one-chunk edit ownership and checkpoint acknowledgment contracts.
use ironleaf_model::{BlockPos, BlockState, BlockWorld, ChunkPos, WorldError};
use ironleaf_sim::{AdvanceError, BlockCommand, BlockEvent, BlockOutcome, Simulation};
use ironleaf_world::{
    ChunkSnapshot, ChunkStore, SnapshotCaptureError, SnapshotError, chunk_position,
};

pub const MAXIMUM_STAGED_WORLD_ENTRIES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagedEditError {
    InvalidLimit,
    StageCapacity,
    Conflict {
        expected: BlockState,
        actual: BlockState,
    },
    NoChange,
    World(WorldError),
    Edit(EditError),
    Snapshot(SnapshotCaptureError),
    Invariant,
}

#[derive(Debug)]
pub(crate) struct StagedEditorEdit {
    candidate: ChunkEditor,
    event: BlockEvent,
    previous_entries: usize,
    entries: usize,
}
impl StagedEditorEdit {
    pub(crate) fn into_parts(self) -> (ChunkEditor, BlockEvent, usize, usize) {
        (
            self.candidate,
            self.event,
            self.previous_entries,
            self.entries,
        )
    }
}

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
    SnapshotCapture(SnapshotCaptureError),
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
    pub(crate) fn into_snapshot(self) -> ChunkSnapshot {
        self.snapshot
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
    maximum_entries: usize,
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
            maximum_entries,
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

    /// Bounded nonallocating count of matching explicit world entries. Implicit
    /// default cells are not counted; callers must not treat this as their volume.
    pub fn count_state_entries(
        &self,
        state: BlockState,
        maximum_entries: usize,
    ) -> Result<usize, SnapshotCaptureError> {
        if maximum_entries > MAXIMUM_STAGED_WORLD_ENTRIES {
            return Err(SnapshotCaptureError::Capacity);
        }
        self.world
            .count_state_entries(self.position, state, maximum_entries)
    }

    /// Bounded immutable source capture for projection preflight. This does not
    /// acknowledge a checkpoint or certify a persisted generation as durable.
    pub fn capture_projection_source(
        &self,
        maximum_entries: usize,
    ) -> Result<ChunkSnapshot, SnapshotCaptureError> {
        if maximum_entries > MAXIMUM_STAGED_WORLD_ENTRIES {
            return Err(SnapshotCaptureError::Capacity);
        }
        self.world
            .try_snapshot_chunk(self.position, maximum_entries)
    }

    /// Complete private staging; all returned errors preserve the original editor.
    pub(crate) fn stage_changed(
        &self,
        command: BlockCommand,
        maximum_staged_entries: usize,
    ) -> Result<StagedEditorEdit, StagedEditError> {
        if maximum_staged_entries > MAXIMUM_STAGED_WORLD_ENTRIES {
            return Err(StagedEditError::InvalidLimit);
        }
        if chunk_position(command.position) != self.position {
            return Err(StagedEditError::Edit(EditError::WrongChunk));
        }
        let actual = self
            .block(command.position)
            .map_err(StagedEditError::World)?;
        if actual != command.expected {
            return Err(StagedEditError::Conflict {
                expected: command.expected,
                actual,
            });
        }
        if actual == command.replacement {
            return Err(StagedEditError::NoChange);
        }
        self.revision
            .checked_add(1)
            .ok_or(StagedEditError::Edit(EditError::RevisionOverflow))?;
        self.simulation
            .tick()
            .checked_add(1)
            .ok_or(StagedEditError::Edit(EditError::Simulation(
                AdvanceError::TickOverflow,
            )))?;
        let snapshot = self
            .world
            .try_snapshot_chunk(self.position, maximum_staged_entries)
            .map_err(StagedEditError::Snapshot)?;
        let previous_entries = snapshot.entries.len();
        let default = snapshot.default_state;
        let entries = if actual == default {
            previous_entries
                .checked_add(1)
                .ok_or(StagedEditError::StageCapacity)?
        } else if command.replacement == default {
            previous_entries
                .checked_sub(1)
                .ok_or(StagedEditError::Invariant)?
        } else {
            previous_entries
        };
        if entries > maximum_staged_entries || entries > self.maximum_entries {
            return Err(StagedEditError::StageCapacity);
        }
        // All BTree allocation is on a private candidate before either live effect.
        // Stable BTreeMap has no fallible reserve: allocator OOM may abort here.
        let mut candidate = Self::construct(
            snapshot,
            self.persisted_generation,
            self.maximum_entries,
            self.dirty,
        )
        .map_err(StagedEditError::Edit)?;
        candidate.revision = self.revision;
        candidate.simulation = Simulation::at_tick(self.simulation.tick(), 1);
        let event = candidate.apply(command).map_err(StagedEditError::Edit)?;
        if !matches!(event.outcome, BlockOutcome::Applied { previous, current } if previous == actual && current == command.replacement && previous != current)
        {
            return Err(StagedEditError::Invariant);
        }
        Ok(StagedEditorEdit {
            candidate,
            event,
            previous_entries,
            entries,
        })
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

    /// Fallible bounded capture for a combined owner; legacy checkpoint unchanged.
    pub(crate) fn prepare_coherent_checkpoint(&self) -> Result<PreparedCheckpoint, EditError> {
        let snapshot = self
            .world
            .try_snapshot_chunk(
                self.position,
                self.maximum_entries.min(MAXIMUM_STAGED_WORLD_ENTRIES),
            )
            .map_err(EditError::SnapshotCapture)?;
        Ok(PreparedCheckpoint {
            snapshot,
            revision: self.revision,
            expected_generation: self.persisted_generation,
        })
    }

    /// Pre-I/O check under exclusive combined-owner custody, using bounded capture.
    pub(crate) fn validate_coherent_checkpoint(
        &self,
        checkpoint: &PreparedCheckpoint,
    ) -> Result<(), EditError> {
        if checkpoint.snapshot.position != self.position
            || checkpoint.revision != self.revision
            || checkpoint.expected_generation != self.persisted_generation
        {
            return Err(EditError::StaleCheckpoint);
        }
        let current = self.prepare_coherent_checkpoint()?;
        if checkpoint.snapshot != current.snapshot {
            return Err(EditError::StaleCheckpoint);
        }
        Ok(())
    }

    /// Infallible post-publication acknowledgement. Caller must prevalidate all
    /// owners and the nonzero shared generation, retaining exclusive custody
    /// through I/O. This does not touch legacy per-record storage or allocate.
    pub(crate) fn acknowledge_coherent_checkpoint(&mut self, generation: u64, durable: bool) {
        self.persisted_generation = Some(generation);
        self.dirty = !durable;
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
    fn staged_changed_counter_exhaustion_preserves_clean_editor() -> Result<(), EditError> {
        let mut owner = ChunkEditor::from_stored(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![],
            },
            7,
            2,
        )?;
        let command = BlockCommand {
            position: BlockPos { x: 0, y: 0, z: 0 },
            expected: BlockState(0),
            replacement: BlockState(1),
        };
        owner.revision = u64::MAX;
        let before = owner.prepare_checkpoint()?;
        assert!(matches!(
            owner.stage_changed(command, 2),
            Err(StagedEditError::Edit(EditError::RevisionOverflow))
        ));
        assert_eq!(owner.prepare_checkpoint()?, before);
        assert_eq!(owner.simulation.tick(), 0);
        owner.revision = 0;
        owner.simulation = Simulation::at_tick(u64::MAX, 1);
        let before = owner.prepare_checkpoint()?;
        assert!(matches!(
            owner.stage_changed(command, 2),
            Err(StagedEditError::Edit(EditError::Simulation(
                AdvanceError::TickOverflow
            )))
        ));
        assert_eq!(owner.prepare_checkpoint()?, before);
        assert!(!owner.is_dirty());
        assert_eq!(owner.persisted_generation(), Some(7));
        Ok(())
    }

    #[test]
    fn staged_growth_limit_drop_and_private_candidate_preserve_source() -> Result<(), EditError> {
        let owner = ChunkEditor::from_stored(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![],
            },
            3,
            8192,
        )?;
        let command = BlockCommand {
            position: BlockPos { x: 0, y: 0, z: 0 },
            expected: BlockState(0),
            replacement: BlockState(1),
        };
        let before = owner.prepare_checkpoint()?;
        assert!(matches!(
            owner.stage_changed(command, 0),
            Err(StagedEditError::StageCapacity)
        ));
        assert!(matches!(
            owner.stage_changed(command, MAXIMUM_STAGED_WORLD_ENTRIES + 1),
            Err(StagedEditError::InvalidLimit)
        ));
        {
            let staged = owner
                .stage_changed(command, 1)
                .map_err(|_| EditError::SnapshotUnavailable)?;
            let (candidate, event, previous_entries, entries) = staged.into_parts();
            assert_eq!((previous_entries, entries), (0, 1));
            assert_eq!(candidate.maximum_entries, 8192);
            assert_eq!((candidate.revision(), candidate.simulation.tick()), (1, 1));
            assert_eq!(candidate.persisted_generation(), Some(3));
            assert!(candidate.is_dirty());
            assert!(matches!(
                event.outcome,
                BlockOutcome::Applied {
                    previous: BlockState(0),
                    current: BlockState(1)
                }
            ));
        }
        assert_eq!(owner.prepare_checkpoint()?, before);
        assert_eq!((owner.revision(), owner.simulation.tick()), (0, 0));
        assert!(!owner.is_dirty());
        Ok(())
    }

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
