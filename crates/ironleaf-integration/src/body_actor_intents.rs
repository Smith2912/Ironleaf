//! Original host-bound body-aware actor intent queue; no Minecraft packet semantics.
use crate::{
    actor_intents::ActorIntent,
    actors::{ActorError, ActorPositionReport, ActorTransferReport, Actors},
    bindings::{BindingError, Bindings},
    block_selection::ShapeCatalog,
    body_collision_motion::{BodyCollisionMotionPolicy, BodyCollisionMotionWork},
    body_motion::BodyMotionIntent,
    bound_actor_intents::BoundIntent,
    collision_motion_queue::{
        CollisionAttemptError, CollisionBatchLimits, CollisionDispatchCredits,
        CollisionDispatchError, CollisionMotionQueueLimits, CollisionQueueBuildError,
        MAXIMUM_QUEUED_COLLISION_MOTIONS, attempt_collision_motion,
    },
    occupancy::BodyCatalog,
    session::WorldSession,
};
use ironleaf_sim::{QueueError, inventory::InventoryError};
#[derive(Debug)]
pub enum BodyActorOutcome {
    Moved(ActorPositionReport),
    Transferred(ActorTransferReport),
}
#[derive(Debug)]
// Keep failed motion proposal custody inline after earlier actions commit.
#[allow(clippy::large_enum_variant)]
pub enum BodyActorAttemptError<'a> {
    Motion(CollisionAttemptError<'a>),
    Binding(BindingError),
    Actor(ActorError),
    WorkLimit,
}
#[derive(Debug)]
pub struct QueuedBodyActorResult<'a> {
    pub dispatch_step: u64,
    pub index: usize,
    pub intent: BoundIntent,
    pub actor_change_revision: u64,
    pub world_step: u64,
    pub result: Result<BodyActorOutcome, BodyActorAttemptError<'a>>,
}
#[derive(Debug)]
pub struct BodyActorIntentQueue {
    pending: Vec<BoundIntent>,
    limits: CollisionMotionQueueLimits,
    batch_limits: CollisionBatchLimits,
    step: u64,
}
impl BodyActorIntentQueue {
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
    pub fn pending(&self) -> &[BoundIntent] {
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
    pub fn push(&mut self, intent: BoundIntent) -> Result<(), QueueError> {
        if self.pending.len() >= self.limits.maximum_pending {
            return Err(QueueError::Full {
                maximum: self.limits.maximum_pending,
            });
        }
        self.pending.push(intent);
        Ok(())
    }
    /// Cancels pending intent; dropping the drain discards its remainder and retains capacity.
    pub fn cancel_all(&mut self) -> std::vec::Drain<'_, BoundIntent> {
        self.pending.drain(..)
    }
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
    ) -> Result<Vec<QueuedBodyActorResult<'a>>, CollisionDispatchError> {
        let n = self.pending.len();
        if n > self.limits.maximum_per_dispatch {
            return Err(CollisionDispatchError::TooManyRequests);
        }
        let step = self
            .step
            .checked_add(1)
            .ok_or(CollisionDispatchError::StepOverflow)?;
        if !self.batch_limits.accepts(work) {
            return Err(CollisionDispatchError::InvalidWork);
        }
        if credits.requests < n {
            return Err(CollisionDispatchError::WorkLimit);
        }
        let mut results = Vec::new();
        results
            .try_reserve_exact(n)
            .map_err(|_| CollisionDispatchError::AllocationCapacity)?;
        credits.requests -= n;
        for (index, intent) in self.pending.iter().copied().enumerate() {
            let result = match intent.intent {
                ActorIntent::Move(delta) => attempt_collision_motion(
                    actors,
                    bindings,
                    session,
                    catalog,
                    bodies,
                    policy,
                    BodyMotionIntent {
                        token: intent.token,
                        expected_actor_revision: intent.expected_revision,
                        delta,
                    },
                    work,
                )
                .map(BodyActorOutcome::Moved)
                .map_err(BodyActorAttemptError::Motion),
                ActorIntent::Transfer {
                    source,
                    destination,
                    count,
                } => transfer(actors, bindings, intent, source, destination, count, work)
                    .map(BodyActorOutcome::Transferred),
            };
            results.push(QueuedBodyActorResult {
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
// Inline failures avoid an allocation after an earlier request commits.
#[allow(clippy::result_large_err)]
fn transfer<'a>(
    actors: &mut Actors,
    bindings: &Bindings,
    intent: BoundIntent,
    source: u32,
    destination: u32,
    count: u32,
    work: &mut BodyCollisionMotionWork,
) -> Result<ActorTransferReport, BodyActorAttemptError<'a>> {
    if work.motion.actor_queries == 0 {
        return Err(BodyActorAttemptError::WorkLimit);
    }
    work.motion.actor_queries -= 1;
    let handle = bindings
        .resolve(intent.token, actors)
        .map_err(BodyActorAttemptError::Binding)?;
    let (source, destination) = match (usize::try_from(source), usize::try_from(destination)) {
        (Ok(source), Ok(destination)) => (source, destination),
        _ => {
            return Err(BodyActorAttemptError::Actor(ActorError::Inventory(
                InventoryError::SlotOutOfBounds,
            )));
        }
    };
    // The existing transfer validates both counters and all inventory fields before
    // its first live assignment. It changes no position/world/geometry metadata.
    actors
        .transfer_actor(handle, intent.expected_revision, source, destination, count)
        .map_err(BodyActorAttemptError::Actor)
}
pub static RETAINED_SIZES: [usize; 3] = [
    core::mem::size_of::<BodyActorAttemptError<'static>>(),
    core::mem::size_of::<QueuedBodyActorResult<'static>>(),
    core::mem::size_of::<BoundIntent>(),
];
const _: () = assert!(core::mem::size_of::<BodyActorAttemptError<'static>>() <= 1024);
const _: () = assert!(core::mem::size_of::<QueuedBodyActorResult<'static>>() <= 1024);
const _: () = assert!(
    MAXIMUM_QUEUED_COLLISION_MOTIONS * core::mem::size_of::<QueuedBodyActorResult<'static>>()
        <= 256 * 1024
);
const _: () =
    assert!(MAXIMUM_QUEUED_COLLISION_MOTIONS * core::mem::size_of::<BoundIntent>() <= 32 * 1024);
