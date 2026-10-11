//! Original synchronous host-bound block requests; no network authentication.
use crate::{
    actors::{ActorError, Actors},
    bindings::{BindingError, BindingToken, Bindings},
    resident_interactions::{InteractionError, ResidentInteractions},
    session::SessionError,
};
use ironleaf_model::{BlockPos, WorldError};
use ironleaf_sim::{BlockCommand, BlockEvent, QueueError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundBlockLimits {
    pub maximum_intents: usize,
    pub maximum_intents_per_dispatch: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockReachPolicy {
    pub maximum_distance_cells: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundBlockCredits {
    pub operations: usize,
    pub actor_queries: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundBlockIntent {
    pub token: BindingToken,
    pub expected_actor_revision: u64,
    pub command: BlockCommand,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockAuthorityError {
    Binding(BindingError),
    Actor(ActorError),
    ActorUnavailable(WorldError),
    OutOfReach,
}
#[derive(Debug)]
pub enum BoundBlockError {
    Authority(BlockAuthorityError),
    Session(SessionError),
    Invariant,
}
#[derive(Debug)]
pub enum BoundBlockDispatchError {
    TooManyIntents,
    StepOverflow,
    WorkLimit,
    AllocationCapacity,
    Interaction(InteractionError),
}
#[derive(Debug)]
pub struct BoundBlockResult {
    pub dispatch_step: u64,
    pub world_step: u64,
    pub index: usize,
    pub token: BindingToken,
    pub result: Result<BlockEvent, BoundBlockError>,
}
#[derive(Debug)]
pub struct BoundBlockIntentQueue {
    pending: Vec<BoundBlockIntent>,
    limits: BoundBlockLimits,
    step: u64,
}
impl BoundBlockIntentQueue {
    pub fn new(limits: BoundBlockLimits) -> Result<Self, QueueError> {
        let mut pending = Vec::new();
        pending
            .try_reserve_exact(limits.maximum_intents)
            .map_err(|_| QueueError::AllocationCapacity)?;
        Ok(Self {
            pending,
            limits,
            step: 0,
        })
    }
    pub fn pending(&self) -> &[BoundBlockIntent] {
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
    pub fn limits(&self) -> BoundBlockLimits {
        self.limits
    }
    /// Trusted host supplies an opaque grant; admission proves no current authority.
    pub fn push(&mut self, intent: BoundBlockIntent) -> Result<(), QueueError> {
        if self.pending.len() >= self.limits.maximum_intents {
            return Err(QueueError::Full {
                maximum: self.limits.maximum_intents,
            });
        }
        self.pending.push(intent);
        Ok(())
    }
    pub fn cancel_all(&mut self) -> usize {
        let count = self.pending.len();
        self.pending.clear();
        count
    }
    /// Whole errors retain pending requests, steps, world, notices and credits.
    /// Readonly admission queries may already have occurred before a later whole error.
    /// Immutable actors/grants remain unchanged throughout one filtered world step.
    pub fn advance(
        &mut self,
        actors: &Actors,
        bindings: &Bindings,
        interactions: &mut ResidentInteractions,
        policy: BlockReachPolicy,
        credits: &mut BoundBlockCredits,
    ) -> Result<Vec<BoundBlockResult>, BoundBlockDispatchError> {
        let n = self.pending.len();
        if n > self.limits.maximum_intents_per_dispatch {
            return Err(BoundBlockDispatchError::TooManyIntents);
        }
        let dispatch_step = self
            .step
            .checked_add(1)
            .ok_or(BoundBlockDispatchError::StepOverflow)?;
        if credits.operations < n || credits.actor_queries < n {
            return Err(BoundBlockDispatchError::WorkLimit);
        }
        let mut all = Vec::new();
        let mut admitted = Vec::new();
        let mut mapping = Vec::new();
        let mut outcomes = Vec::new();
        all.try_reserve_exact(n)
            .map_err(|_| BoundBlockDispatchError::AllocationCapacity)?;
        admitted
            .try_reserve_exact(n)
            .map_err(|_| BoundBlockDispatchError::AllocationCapacity)?;
        mapping
            .try_reserve_exact(n)
            .map_err(|_| BoundBlockDispatchError::AllocationCapacity)?;
        outcomes
            .try_reserve_exact(n)
            .map_err(|_| BoundBlockDispatchError::AllocationCapacity)?;
        for intent in &self.pending {
            all.push(intent.command);
        }
        // Conservative fanout and boundary policy applies even to rejected authority.
        interactions
            .preflight_advance(&all)
            .map_err(BoundBlockDispatchError::Interaction)?;
        for (index, intent) in self.pending.iter().enumerate() {
            let result = match authorize(actors, bindings, interactions, intent, policy) {
                Err(error) => Err(BoundBlockError::Authority(error)),
                Ok(()) => {
                    admitted.push(intent.command);
                    mapping.push(index);
                    // Replaced below by the corresponding original-owner result.
                    Err(BoundBlockError::Invariant)
                }
            };
            outcomes.push(BoundBlockResult {
                dispatch_step,
                world_step: interactions.session().step(),
                index,
                token: intent.token,
                result,
            });
        }
        if !admitted.is_empty() {
            let results = interactions
                .advance(&admitted)
                .map_err(BoundBlockDispatchError::Interaction)?;
            // Both arrays have the actual admitted count under M27's fixed contract.
            // Indexes originate from the bounded pending enumeration, never input bytes.
            for (index, result) in mapping.into_iter().zip(results) {
                outcomes[index].result = result.result.map_err(BoundBlockError::Session);
            }
            let world_step = interactions.session().step();
            for outcome in &mut outcomes {
                outcome.world_step = world_step;
            }
        }
        // No fallible work follows successful world effects. All arrays are reserved.
        credits.operations -= n;
        credits.actor_queries -= n;
        self.step = dispatch_step;
        self.pending.clear();
        Ok(outcomes)
    }
}

fn authorize(
    actors: &Actors,
    bindings: &Bindings,
    interactions: &ResidentInteractions,
    intent: &BoundBlockIntent,
    policy: BlockReachPolicy,
) -> Result<(), BlockAuthorityError> {
    let actor = bindings
        .resolve(intent.token, actors)
        .map_err(BlockAuthorityError::Binding)?;
    let view = actors.view(actor).map_err(BlockAuthorityError::Actor)?;
    if intent.expected_actor_revision != view.revision {
        return Err(BlockAuthorityError::Actor(ActorError::RevisionMismatch {
            expected: intent.expected_actor_revision,
            actual: view.revision,
        }));
    }
    interactions
        .session()
        .block(view.position)
        .map_err(BlockAuthorityError::ActorUnavailable)?;
    if !within_reach(
        view.position,
        intent.command.position,
        policy.maximum_distance_cells,
    ) {
        return Err(BlockAuthorityError::OutOfReach);
    }
    Ok(())
}
fn within_reach(actor: BlockPos, target: BlockPos, maximum: u32) -> bool {
    // A complete signed-i32 difference and its absolute value fit signed i64.
    let x = (i64::from(target.x) - i64::from(actor.x)).abs();
    let y = (i64::from(target.y) - i64::from(actor.y)).abs();
    let z = (i64::from(target.z) - i64::from(actor.z)).abs();
    x.max(y).max(z) <= i64::from(maximum)
}
