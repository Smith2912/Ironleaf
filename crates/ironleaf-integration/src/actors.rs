//! Original bounded actor custody for trusted callers, without network identity.
use crate::{movement::move_session_point, session::WorldSession};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::{
    inventory::{Inventory, InventoryError, TransferEvent},
    movement::{MotionDelta, MotionError, MotionLimits, MotionReport},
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
        })
    }

    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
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
        self.slots[index].generation = generation;
        self.slots[index].actor = Some(ResidentActor {
            state: actor,
            revision: 0,
        });
        self.count += 1; // Vacant bounded slot ensures count is representable.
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
        let actor = self.slots[index]
            .actor
            .take()
            .ok_or(ActorError::InvalidHandle)?;
        self.count -= 1;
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
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorError::InvalidHandle)?;
        let motion = move_session_point(session, &mut actor.state.position, delta, limits, solid)
            .map_err(ActorError::Motion)?;
        actor.revision = revision;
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
        Ok(ActorTransferReport { revision, transfer })
    }
}
