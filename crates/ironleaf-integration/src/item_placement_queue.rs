//! Original bounded serial joint-action queue; no batch rollback or wire schema.
use crate::{
    actors::Actors,
    bindings::{BindingToken, Bindings},
    block_selection::ShapeCatalog,
    item_placement::{
        ItemPlacementError, ItemPlacementFailure, ItemPlacementIntent, ItemPlacementPolicy,
        ItemPlacementReport, ItemPlacementWork, propose_item_placement,
    },
    resident_interactions::ResidentInteractions,
};
use ironleaf_sim::QueueError;

pub const MAXIMUM_QUEUED_ITEM_PLACEMENTS: usize = 256;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemPlacementQueueLimits {
    pub maximum_pending: usize,
    pub maximum_per_dispatch: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemDispatchCredits {
    pub requests: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemDispatchError {
    TooManyRequests,
    StepOverflow,
    WorkLimit,
    AllocationCapacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemQueueBuildError {
    InvalidLimits,
    AllocationCapacity,
}
#[derive(Debug)]
// Inline custody avoids allocating a failure box after earlier requests commit.
#[allow(clippy::large_enum_variant)]
pub enum ItemAttemptError<'a> {
    Proposal(ItemPlacementError),
    Action(ItemPlacementFailure<'a>),
}
#[derive(Debug)]
pub struct QueuedItemPlacementResult<'a> {
    pub dispatch_step: u64,
    pub index: usize,
    pub token: BindingToken,
    pub intent: ItemPlacementIntent,
    pub actor_change_revision: u64,
    pub world_step: u64,
    pub result: Result<ItemPlacementReport, ItemAttemptError<'a>>,
}
#[derive(Debug)]
pub struct ItemPlacementQueue {
    pending: Vec<ItemPlacementIntent>,
    limits: ItemPlacementQueueLimits,
    step: u64,
}
impl ItemPlacementQueue {
    pub fn new(limits: ItemPlacementQueueLimits) -> Result<Self, ItemQueueBuildError> {
        if limits.maximum_pending > MAXIMUM_QUEUED_ITEM_PLACEMENTS
            || limits.maximum_per_dispatch > MAXIMUM_QUEUED_ITEM_PLACEMENTS
        {
            return Err(ItemQueueBuildError::InvalidLimits);
        }
        let mut pending = Vec::new();
        pending
            .try_reserve_exact(limits.maximum_pending)
            .map_err(|_| ItemQueueBuildError::AllocationCapacity)?;
        Ok(Self {
            pending,
            limits,
            step: 0,
        })
    }
    pub fn pending(&self) -> &[ItemPlacementIntent] {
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
    pub fn limits(&self) -> ItemPlacementQueueLimits {
        self.limits
    }
    pub fn push(&mut self, intent: ItemPlacementIntent) -> Result<(), QueueError> {
        if self.pending.len() >= self.limits.maximum_pending {
            return Err(QueueError::Full {
                maximum: self.limits.maximum_pending,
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
    /// Whole admission rejects before effects. Afterwards every error is an ordered
    /// per-request result; earlier successful joint changes are never rolled back.
    #[allow(clippy::too_many_arguments)]
    pub fn advance<'a>(
        &mut self,
        actors: &mut Actors,
        bindings: &Bindings,
        interactions: &mut ResidentInteractions,
        catalog: &'a ShapeCatalog,
        policy: ItemPlacementPolicy,
        credits: &mut ItemDispatchCredits,
        work: &mut ItemPlacementWork,
    ) -> Result<Vec<QueuedItemPlacementResult<'a>>, ItemDispatchError> {
        let n = self.pending.len();
        if n > self.limits.maximum_per_dispatch {
            return Err(ItemDispatchError::TooManyRequests);
        }
        let dispatch_step = self
            .step
            .checked_add(1)
            .ok_or(ItemDispatchError::StepOverflow)?;
        if credits.requests < n {
            return Err(ItemDispatchError::WorkLimit);
        }
        let mut results = Vec::new();
        results
            .try_reserve_exact(n)
            .map_err(|_| ItemDispatchError::AllocationCapacity)?;
        // Each subsequent request sees the actor/world changes of every earlier one.
        // Bounded individual preparation can still fail; those errors are retained.
        credits.requests -= n;
        for (index, intent) in self.pending.iter().copied().enumerate() {
            let result = match propose_item_placement(
                actors,
                bindings,
                interactions,
                catalog,
                policy,
                intent,
                work,
            ) {
                Err(error) => Err(ItemAttemptError::Proposal(error)),
                Ok(proposal) => proposal
                    .apply(actors, bindings, interactions, work)
                    .map_err(ItemAttemptError::Action),
            };
            results.push(QueuedItemPlacementResult {
                dispatch_step,
                index,
                token: intent.placement.token,
                intent,
                actor_change_revision: actors.change_revision(),
                world_step: interactions.session().step(),
                result,
            });
        }
        self.pending.clear();
        self.step = dispatch_step;
        Ok(results)
    }
}
