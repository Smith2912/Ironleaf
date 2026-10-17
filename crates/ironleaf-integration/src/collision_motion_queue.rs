//! Original bounded serial collision motion; shared work and explicit proposal custody.
use crate::{
    actors::{ActorPositionReport, Actors},
    bindings::Bindings,
    block_selection::ShapeCatalog,
    body_collision_motion::{
        BodyCollisionMotionError, BodyCollisionMotionFailure, BodyCollisionMotionPolicy,
        BodyCollisionMotionWork, propose_body_collision_motion,
    },
    body_motion::BodyMotionIntent,
    occupancy::BodyCatalog,
    session::WorldSession,
};
use core::mem::size_of;
use ironleaf_sim::QueueError;

pub const MAXIMUM_QUEUED_COLLISION_MOTIONS: usize = 256;
pub const MAXIMUM_COLLISION_AUTHORITY_QUERIES: usize = 768;
pub const MAXIMUM_COLLISION_WORLD_CELLS: usize = 65_536;
pub const MAXIMUM_COLLISION_WORLD_PAIRS: usize = 1_048_576;
pub const MAXIMUM_COLLISION_ACTOR_SLOTS: usize = 65_536;
pub const MAXIMUM_COLLISION_ACTOR_PAIRS: usize = 262_144;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollisionMotionQueueLimits {
    pub maximum_pending: usize,
    pub maximum_per_dispatch: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollisionBatchLimits {
    pub maximum_authority_queries: usize,
    pub maximum_world_cells: usize,
    pub maximum_world_pairs: usize,
    pub maximum_actor_slots: usize,
    pub maximum_actor_pairs: usize,
}
impl CollisionBatchLimits {
    pub(crate) fn validate(self) -> bool {
        self.maximum_authority_queries <= MAXIMUM_COLLISION_AUTHORITY_QUERIES
            && self.maximum_world_cells <= MAXIMUM_COLLISION_WORLD_CELLS
            && self.maximum_world_pairs <= MAXIMUM_COLLISION_WORLD_PAIRS
            && self.maximum_actor_slots <= MAXIMUM_COLLISION_ACTOR_SLOTS
            && self.maximum_actor_pairs <= MAXIMUM_COLLISION_ACTOR_PAIRS
    }
    pub(crate) fn accepts(self, work: &BodyCollisionMotionWork) -> bool {
        work.motion.actor_queries <= self.maximum_authority_queries
            && work.motion.sweep.cells <= self.maximum_world_cells
            && work.motion.sweep.box_pairs <= self.maximum_world_pairs
            && work.actors.slots <= self.maximum_actor_slots
            && work.actors.box_pairs <= self.maximum_actor_pairs
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollisionDispatchCredits {
    pub requests: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollisionDispatchError {
    TooManyRequests,
    StepOverflow,
    WorkLimit,
    InvalidWork,
    AllocationCapacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollisionQueueBuildError {
    InvalidLimits,
    AllocationCapacity,
}
#[derive(Debug)]
// Inline custody avoids a fallible failure-box allocation after an earlier commit.
#[allow(clippy::large_enum_variant)]
pub enum CollisionAttemptError<'a> {
    Proposal(BodyCollisionMotionError),
    Action(BodyCollisionMotionFailure<'a>),
}
#[derive(Debug)]
pub struct QueuedCollisionMotionResult<'a> {
    pub dispatch_step: u64,
    pub index: usize,
    pub intent: BodyMotionIntent,
    pub actor_change_revision: u64,
    pub world_step: u64,
    pub result: Result<ActorPositionReport, CollisionAttemptError<'a>>,
}
#[derive(Debug)]
pub struct CollisionMotionQueue {
    pending: Vec<BodyMotionIntent>,
    limits: CollisionMotionQueueLimits,
    batch_limits: CollisionBatchLimits,
    step: u64,
}
impl CollisionMotionQueue {
    pub fn new(
        limits: CollisionMotionQueueLimits,
        batch_limits: CollisionBatchLimits,
    ) -> Result<Self, CollisionQueueBuildError> {
        if limits.maximum_pending > MAXIMUM_QUEUED_COLLISION_MOTIONS
            || limits.maximum_per_dispatch > MAXIMUM_QUEUED_COLLISION_MOTIONS
            || !batch_limits.validate()
        {
            return Err(CollisionQueueBuildError::InvalidLimits);
        }
        let mut pending = Vec::new();
        pending
            .try_reserve_exact(limits.maximum_pending)
            .map_err(|_| CollisionQueueBuildError::AllocationCapacity)?;
        Ok(Self {
            pending,
            limits,
            batch_limits,
            step: 0,
        })
    }
    pub fn pending(&self) -> &[BodyMotionIntent] {
        &self.pending
    }
    pub fn len(&self) -> usize {
        self.pending.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
    pub fn step(&self) -> u64 {
        self.step
    }
    pub fn limits(&self) -> CollisionMotionQueueLimits {
        self.limits
    }
    pub fn batch_limits(&self) -> CollisionBatchLimits {
        self.batch_limits
    }
    pub fn push(&mut self, intent: BodyMotionIntent) -> Result<(), QueueError> {
        if self.pending.len() >= self.limits.maximum_pending {
            return Err(QueueError::Full {
                maximum: self.limits.maximum_pending,
            });
        }
        self.pending.push(intent);
        Ok(())
    }
    /// Recover pending Copy intents without allocating or reducing reserved capacity.
    /// Dropping this iterator discards unconsumed cancelled requests, never live effects.
    pub fn cancel_all(&mut self) -> std::vec::Drain<'_, BodyMotionIntent> {
        self.pending.drain(..)
    }
    fn preflight(
        &self,
        credits: &CollisionDispatchCredits,
        work: &BodyCollisionMotionWork,
    ) -> Result<u64, CollisionDispatchError> {
        if self.pending.len() > self.limits.maximum_per_dispatch {
            return Err(CollisionDispatchError::TooManyRequests);
        }
        let step = self
            .step
            .checked_add(1)
            .ok_or(CollisionDispatchError::StepOverflow)?;
        if !self.batch_limits.accepts(work) {
            return Err(CollisionDispatchError::InvalidWork);
        }
        if credits.requests < self.pending.len() {
            return Err(CollisionDispatchError::WorkLimit);
        }
        Ok(step)
    }
    /// Whole admission rejects without effects. Accepted requests run serially;
    /// all nested attempts share this single finite work account without resets.
    #[allow(clippy::too_many_arguments)]
    pub fn advance<'a>(
        &mut self,
        actors: &mut Actors,
        bindings: &Bindings,
        session: &WorldSession,
        catalog: &'a ShapeCatalog,
        bodies: &'a BodyCatalog,
        policy: BodyCollisionMotionPolicy,
        credits: &mut CollisionDispatchCredits,
        work: &mut BodyCollisionMotionWork,
    ) -> Result<Vec<QueuedCollisionMotionResult<'a>>, CollisionDispatchError> {
        let step = self.preflight(credits, work)?;
        let n = self.pending.len();
        let mut results = Vec::new();
        results
            .try_reserve_exact(n)
            .map_err(|_| CollisionDispatchError::AllocationCapacity)?;
        credits.requests -= n;
        for (index, intent) in self.pending.iter().copied().enumerate() {
            let result = attempt_collision_motion(
                actors, bindings, session, catalog, bodies, policy, intent, work,
            );
            results.push(QueuedCollisionMotionResult {
                dispatch_step: step,
                index,
                intent,
                actor_change_revision: actors.change_revision(),
                world_step: session.step(),
                result,
            });
        }
        self.pending.clear();
        self.step = step;
        Ok(results)
    }
}

// Shared with the next original mixed-intent dispatcher; no ledger replacement.
#[allow(clippy::too_many_arguments)]
// Inline rejection custody cannot introduce a box allocation after prior commits.
#[allow(clippy::result_large_err)]
pub(crate) fn attempt_collision_motion<'a>(
    actors: &mut Actors,
    bindings: &Bindings,
    session: &WorldSession,
    catalog: &'a ShapeCatalog,
    bodies: &'a BodyCatalog,
    policy: BodyCollisionMotionPolicy,
    intent: BodyMotionIntent,
    work: &mut BodyCollisionMotionWork,
) -> Result<ActorPositionReport, CollisionAttemptError<'a>> {
    let proposal = propose_body_collision_motion(
        actors, bindings, session, catalog, bodies, policy, intent, work,
    )
    .map_err(CollisionAttemptError::Proposal)?;
    proposal
        .apply(actors, bindings, session, work)
        .map_err(CollisionAttemptError::Action)
}

pub const RETAINED_SIZE_NAMES: [&str; 3] = [
    "CollisionAttemptError",
    "QueuedCollisionMotionResult",
    "BodyMotionIntent",
];
pub static RETAINED_SIZES: [usize; 3] = [
    size_of::<CollisionAttemptError<'static>>(),
    size_of::<QueuedCollisionMotionResult<'static>>(),
    size_of::<BodyMotionIntent>(),
];
pub const RESULT_PAYLOAD_BYTES: usize = match MAXIMUM_QUEUED_COLLISION_MOTIONS
    .checked_mul(size_of::<QueuedCollisionMotionResult<'static>>())
{
    Some(value) => value,
    None => panic!("collision result payload overflow"),
};
pub const PENDING_PAYLOAD_BYTES: usize =
    match MAXIMUM_QUEUED_COLLISION_MOTIONS.checked_mul(size_of::<BodyMotionIntent>()) {
        Some(value) => value,
        None => panic!("collision pending payload overflow"),
    };
const _: () = assert!(size_of::<CollisionAttemptError<'static>>() <= 1024);
const _: () = assert!(size_of::<QueuedCollisionMotionResult<'static>>() <= 1024);
const _: () = assert!(RESULT_PAYLOAD_BYTES <= 256 * 1024);
const _: () = assert!(PENDING_PAYLOAD_BYTES <= 32 * 1024);

#[cfg(test)]
mod queue_preflight_contract {
    use super::*;
    use crate::{
        actor_sweep::ActorSweepCredits,
        actors::{ActorLimits, ActorState},
        bindings::{BindingLimits, HostPlayerKey},
        body_motion::BodyMotionWork,
        body_sweep::SweepCredits,
    };
    use ironleaf_model::BlockPos;
    use ironleaf_sim::{inventory::Inventory, movement::MotionDelta};

    fn intent() -> Result<BodyMotionIntent, String> {
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 0,
            maximum_stack_count: 1,
        })
        .map_err(|e| format!("{e:?}"))?;
        let handle = actors
            .admit(ActorState {
                position: BlockPos { x: 0, y: 0, z: 0 },
                inventory: Inventory::new(0, 0, 1).map_err(|e| format!("{e:?}"))?,
            })
            .map_err(|e| format!("{e:?}"))?;
        let mut bindings = Bindings::new(BindingLimits {
            maximum_bindings: 1,
        })
        .map_err(|e| format!("{e:?}"))?;
        let token = bindings
            .grant(&actors, HostPlayerKey([0; 16]), handle)
            .map_err(|e| format!("{e:?}"))?;
        Ok(BodyMotionIntent {
            token,
            expected_actor_revision: 0,
            delta: MotionDelta { x: 1, y: 0, z: 0 },
        })
    }
    fn zero_batch() -> CollisionBatchLimits {
        CollisionBatchLimits {
            maximum_authority_queries: 0,
            maximum_world_cells: 0,
            maximum_world_pairs: 0,
            maximum_actor_slots: 0,
            maximum_actor_pairs: 0,
        }
    }
    fn zero_work() -> BodyCollisionMotionWork {
        BodyCollisionMotionWork {
            motion: BodyMotionWork {
                actor_queries: 0,
                sweep: SweepCredits {
                    cells: 0,
                    box_pairs: 0,
                },
            },
            actors: ActorSweepCredits {
                slots: 0,
                box_pairs: 0,
            },
        }
    }
    #[test]
    fn exhausted_dispatch_step_and_request_credit_preserve_pending_custody() -> Result<(), String> {
        let request = intent()?;
        let mut queue = CollisionMotionQueue::new(
            CollisionMotionQueueLimits {
                maximum_pending: 1,
                maximum_per_dispatch: 1,
            },
            zero_batch(),
        )
        .map_err(|e| format!("{e:?}"))?;
        queue.push(request).map_err(|e| format!("{e:?}"))?;
        queue.step = u64::MAX;
        let credits = CollisionDispatchCredits { requests: 1 };
        let work = zero_work();
        assert_eq!(
            queue.preflight(&credits, &work),
            Err(CollisionDispatchError::StepOverflow)
        );
        assert_eq!(queue.pending(), &[request]);
        assert_eq!(queue.step(), u64::MAX);
        assert_eq!(credits.requests, 1);
        assert_eq!(work, zero_work());
        queue.step = 0;
        assert_eq!(
            queue.preflight(&CollisionDispatchCredits { requests: 0 }, &work),
            Err(CollisionDispatchError::WorkLimit)
        );
        assert_eq!(queue.pending(), &[request]);
        assert_eq!(queue.step(), 0);
        assert_eq!(queue.push(request), Err(QueueError::Full { maximum: 1 }));
        Ok(())
    }
    #[test]
    fn invalid_incoming_pools_and_cancel_drain_preserve_reserved_capacity() -> Result<(), String> {
        let request = intent()?;
        let mut queue = CollisionMotionQueue::new(
            CollisionMotionQueueLimits {
                maximum_pending: 1,
                maximum_per_dispatch: 1,
            },
            zero_batch(),
        )
        .map_err(|e| format!("{e:?}"))?;
        queue.push(request).map_err(|e| format!("{e:?}"))?;
        for field in 0..5 {
            let mut work = zero_work();
            match field {
                0 => work.motion.actor_queries = 1,
                1 => work.motion.sweep.cells = 1,
                2 => work.motion.sweep.box_pairs = 1,
                3 => work.actors.slots = 1,
                _ => work.actors.box_pairs = 1,
            }
            let before = work;
            assert_eq!(
                queue.preflight(&CollisionDispatchCredits { requests: 1 }, &work),
                Err(CollisionDispatchError::InvalidWork)
            );
            assert_eq!(work, before);
            assert_eq!(queue.pending(), &[request]);
            assert_eq!(queue.step(), 0);
        }
        let capacity = queue.pending.capacity();
        {
            let mut cancelled = queue.cancel_all();
            assert_eq!(cancelled.next(), Some(request));
            assert_eq!(cancelled.next(), None);
        }
        assert!(queue.is_empty());
        assert_eq!(queue.pending.capacity(), capacity);
        queue.push(request).map_err(|e| format!("{e:?}"))?;
        {
            let _cancelled = queue.cancel_all();
        }
        assert!(queue.is_empty());
        assert_eq!(queue.pending.capacity(), capacity);
        assert_eq!(queue.step(), 0);
        Ok(())
    }
}
