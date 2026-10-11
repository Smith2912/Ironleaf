//! Original bounded actor custody for trusted callers, without network identity.
pub use crate::actor_checkpoint::{ActorCheckpointError, PreparedActorsCheckpoint};
use crate::{movement::move_session_point, session::WorldSession};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::inventory::{ItemId, Stack};
use ironleaf_sim::{
    inventory::{Inventory, InventoryError, TransferEvent},
    movement::{MotionDelta, MotionError, MotionLimits, MotionReport},
};
use ironleaf_storage::{
    actors::{
        ActorRecord, ActorRecordError, ActorRecordLimits, StoredActor, StoredStack,
        validate_actor_record,
    },
    host::StoredActors,
};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_OWNER_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorLimits {
    pub maximum_actors: usize,
    pub maximum_inventory_slots: usize,
    pub maximum_stack_count: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ActorState {
    pub position: BlockPos,
    pub inventory: Inventory,
}
pub type ActorAdmission = ActorState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorHandle {
    owner: u64,
    slot: usize,
    generation: u64,
}
impl ActorHandle {
    pub fn slot(self) -> usize {
        self.slot
    }
    pub fn generation(self) -> u64 {
        self.generation
    }
}

#[derive(Debug)]
pub struct ActorView<'a> {
    pub position: BlockPos,
    pub revision: u64,
    pub inventory: &'a Inventory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorError {
    InvalidLimits,
    AllocationCapacity,
    OwnerExhausted,
    Capacity,
    GenerationExhausted,
    InvalidHandle,
    InventoryCapacity,
    CountCapacity,
    RevisionMismatch { expected: u64, actual: u64 },
    RevisionOverflow,
    ChangeRevisionOverflow,
    Motion(MotionError),
    Inventory(InventoryError),
}

#[must_use = "recover the incoming actor and its inventory on failed admission"]
#[derive(Debug)]
pub struct ActorAdmissionError {
    pub actor: ActorAdmission,
    pub error: ActorError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorMotionReport {
    pub revision: u64,
    pub motion: MotionReport,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorTransferReport {
    pub revision: u64,
    pub transfer: TransferEvent,
}

#[derive(Debug)]
struct ResidentActor {
    state: ActorState,
    revision: u64,
}
#[derive(Debug)]
struct Slot {
    generation: u64,
    actor: Option<ResidentActor>,
}

#[must_use = "retire actors to recover owned inventory before dropping custody"]
#[derive(Debug)]
pub struct Actors {
    owner: u64,
    slots: Vec<Slot>,
    limits: ActorLimits,
    count: usize,
    change_revision: u64,
    persisted_generation: Option<u64>,
    dirty: bool,
}

impl Actors {
    pub fn new(limits: ActorLimits) -> Result<Self, ActorError> {
        if limits.maximum_stack_count == 0 {
            return Err(ActorError::InvalidLimits);
        }
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(limits.maximum_actors)
            .map_err(|_| ActorError::AllocationCapacity)?;
        slots.resize_with(limits.maximum_actors, || Slot {
            generation: 0,
            actor: None,
        });
        let owner = NEXT_OWNER_ID
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| ActorError::OwnerExhausted)?;
        Ok(Self {
            owner,
            slots,
            limits,
            count: 0,
            change_revision: 0,
            persisted_generation: None,
            dirty: true,
        })
    }

    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn change_revision(&self) -> u64 {
        self.change_revision
    }
    pub fn persisted_generation(&self) -> Option<u64> {
        self.persisted_generation
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn handle_at_slot(&self, index: usize) -> Option<ActorHandle> {
        let slot = self.slots.get(index)?;
        slot.actor.as_ref()?;
        Some(ActorHandle {
            owner: self.owner,
            slot: index,
            generation: slot.generation,
        })
    }
    fn next_change_revision(&self) -> Result<u64, ActorError> {
        self.change_revision
            .checked_add(1)
            .ok_or(ActorError::ChangeRevisionOverflow)
    }
    fn changed(&mut self, revision: u64) {
        self.change_revision = revision;
        self.dirty = true;
    }

    /// Restores data into fresh process-local handles; source remains borrowed.
    pub fn from_stored(
        stored: &StoredActors,
        limits: ActorLimits,
        record_limits: ActorRecordLimits,
    ) -> Result<Self, ActorCheckpointError> {
        validate_actor_record(&stored.record, record_limits)
            .map_err(ActorCheckpointError::Record)?;
        if stored.generation == 0 {
            return Err(ActorCheckpointError::InvalidGeneration);
        }
        if limits.maximum_stack_count == 0 {
            return Err(ActorCheckpointError::Actor(ActorError::InvalidLimits));
        }
        for entry in &stored.record.entries {
            let index = usize::try_from(entry.slot)
                .map_err(|_| ActorCheckpointError::Actor(ActorError::Capacity))?;
            if index >= limits.maximum_actors {
                return Err(ActorCheckpointError::Actor(ActorError::Capacity));
            }
            if entry.inventory.len() > limits.maximum_inventory_slots {
                return Err(ActorCheckpointError::Actor(ActorError::InventoryCapacity));
            }
            if entry.maximum_stack_count > limits.maximum_stack_count {
                return Err(ActorCheckpointError::Actor(ActorError::CountCapacity));
            }
        }
        let mut actors = Self::new(limits).map_err(ActorCheckpointError::Actor)?;
        for entry in &stored.record.entries {
            let mut inventory = Inventory::new(
                entry.inventory.len(),
                limits.maximum_inventory_slots,
                entry.maximum_stack_count,
            )
            .map_err(|error| ActorCheckpointError::Actor(ActorError::Inventory(error)))?;
            for (index, stack) in entry.inventory.iter().enumerate() {
                let stack = match stack {
                    Some(stack) => Some(Stack::new(ItemId(stack.item), stack.count).map_err(
                        |error| ActorCheckpointError::Actor(ActorError::Inventory(error)),
                    )?),
                    None => None,
                };
                inventory
                    .set_slot(index, stack)
                    .map_err(|error| ActorCheckpointError::Actor(ActorError::Inventory(error)))?;
            }
            let index = usize::try_from(entry.slot)
                .map_err(|_| ActorCheckpointError::Actor(ActorError::Capacity))?;
            actors.slots[index].generation = 1;
            actors.slots[index].actor = Some(ResidentActor {
                state: ActorState {
                    position: entry.position,
                    inventory,
                },
                revision: entry.revision,
            });
            actors.count += 1;
        }
        actors.change_revision = 0;
        actors.persisted_generation = Some(stored.generation);
        actors.dirty = false;
        Ok(actors)
    }

    /// Fallible bounded copies only; no infallible inventory/record clone.
    pub fn prepare_checkpoint(
        &self,
        limits: ActorRecordLimits,
    ) -> Result<PreparedActorsCheckpoint, ActorCheckpointError> {
        if self.count > limits.maximum_actors {
            return Err(ActorCheckpointError::Record(ActorRecordError::ActorLimit));
        }
        u32::try_from(self.count)
            .map_err(|_| ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
        let mut total_slots = 0usize;
        let mut bytes = 9usize;
        for (index, slot) in self.slots.iter().enumerate() {
            if let Some(actor) = &slot.actor {
                u32::try_from(index)
                    .map_err(|_| ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                let slots = actor.state.inventory.slots();
                if slots.len() > limits.maximum_slots_per_actor {
                    return Err(ActorCheckpointError::Record(ActorRecordError::SlotLimit));
                }
                u32::try_from(slots.len())
                    .map_err(|_| ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                total_slots = total_slots
                    .checked_add(slots.len())
                    .ok_or(ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                bytes = bytes
                    .checked_add(32)
                    .ok_or(ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                for stack in slots {
                    bytes = bytes
                        .checked_add(if stack.is_some() { 9 } else { 1 })
                        .ok_or(ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                }
            }
        }
        if total_slots > limits.maximum_total_slots {
            return Err(ActorCheckpointError::Record(
                ActorRecordError::TotalSlotLimit,
            ));
        }
        if bytes > limits.maximum_bytes {
            return Err(ActorCheckpointError::Record(ActorRecordError::ByteLimit));
        }
        self.persisted_generation
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(ActorCheckpointError::GenerationOverflow)?;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(self.count)
            .map_err(|_| ActorCheckpointError::AllocationCapacity)?;
        for (index, slot) in self.slots.iter().enumerate() {
            if let Some(actor) = &slot.actor {
                let mut inventory = Vec::new();
                inventory
                    .try_reserve_exact(actor.state.inventory.slots().len())
                    .map_err(|_| ActorCheckpointError::AllocationCapacity)?;
                for stack in actor.state.inventory.slots() {
                    inventory.push(stack.map(|stack| StoredStack {
                        item: stack.item().0,
                        count: stack.count(),
                    }));
                }
                entries.push(StoredActor {
                    slot: u32::try_from(index).map_err(|_| {
                        ActorCheckpointError::Record(ActorRecordError::SizeOverflow)
                    })?,
                    revision: actor.revision,
                    position: actor.state.position,
                    maximum_stack_count: actor.state.inventory.max_count(),
                    inventory,
                });
            }
        }
        let record = ActorRecord { entries };
        validate_actor_record(&record, limits).map_err(ActorCheckpointError::Record)?;
        Ok(PreparedActorsCheckpoint {
            owner: self.owner,
            change_revision: self.change_revision,
            expected_generation: self.persisted_generation,
            record,
        })
    }

    pub fn validate_checkpoint(
        &self,
        prepared: &PreparedActorsCheckpoint,
        limits: ActorRecordLimits,
    ) -> Result<(), ActorCheckpointError> {
        if prepared.owner != self.owner
            || prepared.change_revision != self.change_revision
            || prepared.expected_generation != self.persisted_generation
        {
            return Err(ActorCheckpointError::StaleCheckpoint);
        }
        prepared
            .expected_generation
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(ActorCheckpointError::GenerationOverflow)?;
        validate_actor_record(&prepared.record, limits).map_err(ActorCheckpointError::Record)?;
        Ok(())
    }

    /// Caller-reported acknowledgement is a trust boundary, not proof of sync.
    pub fn accept_checkpoint(
        &mut self,
        prepared: &PreparedActorsCheckpoint,
        generation: u64,
        durable: bool,
        limits: ActorRecordLimits,
    ) -> Result<(), ActorCheckpointError> {
        self.validate_checkpoint(prepared, limits)?;
        let expected = prepared
            .expected_generation
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(ActorCheckpointError::GenerationOverflow)?;
        if generation != expected {
            return Err(ActorCheckpointError::GenerationMismatch {
                expected,
                actual: generation,
            });
        }
        self.persisted_generation = Some(generation);
        self.dirty = !durable;
        Ok(())
    }

    // Incoming inventory stays recoverable inline; no error-path allocation.
    #[allow(clippy::result_large_err)]
    pub fn admit(&mut self, actor: ActorAdmission) -> Result<ActorHandle, ActorAdmissionError> {
        let result = self.admission_slot(&actor);
        let index = match result {
            Ok(index) => index,
            Err(error) => return Err(ActorAdmissionError { actor, error }),
        };
        let Some(generation) = self.slots[index].generation.checked_add(1) else {
            return Err(ActorAdmissionError {
                actor,
                error: ActorError::GenerationExhausted,
            });
        };
        let change_revision = match self.next_change_revision() {
            Ok(revision) => revision,
            Err(error) => return Err(ActorAdmissionError { actor, error }),
        };
        self.slots[index].generation = generation;
        self.slots[index].actor = Some(ResidentActor {
            state: actor,
            revision: 0,
        });
        self.count += 1; // Vacant bounded slot ensures count is representable.
        self.changed(change_revision);
        Ok(ActorHandle {
            owner: self.owner,
            slot: index,
            generation,
        })
    }

    fn admission_slot(&self, actor: &ActorAdmission) -> Result<usize, ActorError> {
        if actor.inventory.slots().len() > self.limits.maximum_inventory_slots {
            return Err(ActorError::InventoryCapacity);
        }
        if actor.inventory.max_count() > self.limits.maximum_stack_count {
            return Err(ActorError::CountCapacity);
        }
        if let Some(index) = self
            .slots
            .iter()
            .position(|slot| slot.actor.is_none() && slot.generation < u64::MAX)
        {
            return Ok(index);
        }
        if self.slots.iter().any(|slot| slot.actor.is_none()) {
            Err(ActorError::GenerationExhausted)
        } else {
            Err(ActorError::Capacity)
        }
    }

    fn index(&self, handle: ActorHandle) -> Result<usize, ActorError> {
        if handle.owner != self.owner {
            return Err(ActorError::InvalidHandle);
        }
        let slot = self
            .slots
            .get(handle.slot)
            .ok_or(ActorError::InvalidHandle)?;
        if slot.generation != handle.generation || slot.actor.is_none() {
            return Err(ActorError::InvalidHandle);
        }
        Ok(handle.slot)
    }

    pub fn view(&self, handle: ActorHandle) -> Result<ActorView<'_>, ActorError> {
        let index = self.index(handle)?;
        let actor = self.slots[index]
            .actor
            .as_ref()
            .ok_or(ActorError::InvalidHandle)?;
        Ok(ActorView {
            position: actor.state.position,
            revision: actor.revision,
            inventory: &actor.state.inventory,
        })
    }

    pub fn retire(&mut self, handle: ActorHandle) -> Result<ActorState, ActorError> {
        let index = self.index(handle)?;
        let change_revision = self.next_change_revision()?;
        let actor = self.slots[index]
            .actor
            .take()
            .ok_or(ActorError::InvalidHandle)?;
        self.count -= 1;
        self.changed(change_revision);
        Ok(actor.state)
    }

    fn next_revision(&self, index: usize, expected: u64) -> Result<u64, ActorError> {
        let actual = self.slots[index]
            .actor
            .as_ref()
            .ok_or(ActorError::InvalidHandle)?
            .revision;
        if expected != actual {
            return Err(ActorError::RevisionMismatch { expected, actual });
        }
        actual.checked_add(1).ok_or(ActorError::RevisionOverflow)
    }

    // Keep session, revision and caller collision policy explicit in the API.
    #[allow(clippy::too_many_arguments)]
    pub fn move_actor(
        &mut self,
        session: &WorldSession,
        handle: ActorHandle,
        expected_revision: u64,
        delta: MotionDelta,
        limits: MotionLimits,
        solid: impl FnMut(BlockState) -> bool,
    ) -> Result<ActorMotionReport, ActorError> {
        let index = self.index(handle)?;
        let revision = self.next_revision(index, expected_revision)?;
        let change_revision = self.next_change_revision()?;
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorError::InvalidHandle)?;
        let motion = move_session_point(session, &mut actor.state.position, delta, limits, solid)
            .map_err(ActorError::Motion)?;
        actor.revision = revision;
        self.changed(change_revision);
        Ok(ActorMotionReport { revision, motion })
    }

    pub fn transfer_actor(
        &mut self,
        handle: ActorHandle,
        expected_revision: u64,
        source: usize,
        destination: usize,
        count: u32,
    ) -> Result<ActorTransferReport, ActorError> {
        let index = self.index(handle)?;
        let revision = self.next_revision(index, expected_revision)?;
        let change_revision = self.next_change_revision()?;
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorError::InvalidHandle)?;
        let transfer = actor
            .state
            .inventory
            .transfer(source, destination, count)
            .map_err(ActorError::Inventory)?;
        actor.revision = revision;
        self.changed(change_revision);
        Ok(ActorTransferReport { revision, transfer })
    }
}
