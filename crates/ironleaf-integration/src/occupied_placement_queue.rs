//! Original bounded serial occupancy-gated joint-action queue; no batch rollback or wire schema.
use crate::{
    actors::Actors,
    bindings::{BindingToken, Bindings},
    block_selection::ShapeCatalog,
    item_placement::{ItemPlacementIntent, ItemPlacementReport},
    occupancy::BodyCatalog,
    occupied_placement::{
        OccupiedPlacementError, OccupiedPlacementFailure, OccupiedPlacementPolicy,
        OccupiedPlacementWork, propose_occupied_placement,
    },
    resident_interactions::ResidentInteractions,
};
use core::mem::size_of;
use ironleaf_sim::QueueError;

pub const MAXIMUM_QUEUED_OCCUPIED_PLACEMENTS: usize = 256;
pub const RETAINED_SIZE_NAMES: [&str; 3] = [
    "OccupiedAttemptError",
    "QueuedOccupiedPlacementResult",
    "ItemPlacementIntent",
];
const VALUE_SIZES: [usize; 3] = [
    size_of::<OccupiedAttemptError<'static>>(),
    size_of::<QueuedOccupiedPlacementResult<'static>>(),
    size_of::<ItemPlacementIntent>(),
];
pub static RETAINED_SIZES: [usize; 3] = VALUE_SIZES;
pub const MAXIMUM_RESULT_PAYLOAD_BYTES: usize = 256 * 1024;
pub const MAXIMUM_PENDING_PAYLOAD_BYTES: usize = 32 * 1024;
pub const RESULT_PAYLOAD_BYTES: usize = match MAXIMUM_QUEUED_OCCUPIED_PLACEMENTS
    .checked_mul(size_of::<QueuedOccupiedPlacementResult<'static>>())
{
    Some(value) => value,
    None => panic!("occupied result payload overflow"),
};
pub const PENDING_PAYLOAD_BYTES: usize =
    match MAXIMUM_QUEUED_OCCUPIED_PLACEMENTS.checked_mul(size_of::<ItemPlacementIntent>()) {
        Some(value) => value,
        None => panic!("occupied pending payload overflow"),
    };
const _: () = assert!(VALUE_SIZES[0] <= 1024 && VALUE_SIZES[1] <= 1024);
const _: () = assert!(RESULT_PAYLOAD_BYTES <= MAXIMUM_RESULT_PAYLOAD_BYTES);
const _: () = assert!(PENDING_PAYLOAD_BYTES <= MAXIMUM_PENDING_PAYLOAD_BYTES);
// Count new inline outcomes alongside M33's deliberately overcounted fixed values.
const _: () = assert!(
    crate::retained_sizes::FIXED_OBJECT_PAYLOAD_BYTES
        + size_of::<OccupiedAttemptError<'static>>()
        + size_of::<QueuedOccupiedPlacementResult<'static>>()
        <= 16 * 1024
);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OccupiedPlacementQueueLimits {
    pub maximum_pending: usize,
    pub maximum_per_dispatch: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OccupiedDispatchCredits {
    pub requests: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OccupiedDispatchError {
    TooManyRequests,
    StepOverflow,
    WorkLimit,
    AllocationCapacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OccupiedQueueBuildError {
    InvalidLimits,
    AllocationCapacity,
}
#[derive(Debug)]
// Inline custody avoids allocating a failure box after earlier requests commit.
#[allow(clippy::large_enum_variant)]
pub enum OccupiedAttemptError<'a> {
    Proposal(OccupiedPlacementError),
    Action(OccupiedPlacementFailure<'a>),
}
#[derive(Debug)]
pub struct QueuedOccupiedPlacementResult<'a> {
    pub dispatch_step: u64,
    pub index: usize,
    pub token: BindingToken,
    pub intent: ItemPlacementIntent,
    pub actor_change_revision: u64,
    pub world_step: u64,
    pub result: Result<ItemPlacementReport, OccupiedAttemptError<'a>>,
}
#[derive(Debug)]
pub struct OccupiedPlacementQueue {
    pending: Vec<ItemPlacementIntent>,
    limits: OccupiedPlacementQueueLimits,
    step: u64,
}
impl OccupiedPlacementQueue {
    pub fn new(limits: OccupiedPlacementQueueLimits) -> Result<Self, OccupiedQueueBuildError> {
        if limits.maximum_pending > MAXIMUM_QUEUED_OCCUPIED_PLACEMENTS
            || limits.maximum_per_dispatch > MAXIMUM_QUEUED_OCCUPIED_PLACEMENTS
        {
            return Err(OccupiedQueueBuildError::InvalidLimits);
        }
        let mut pending = Vec::new();
        pending
            .try_reserve_exact(limits.maximum_pending)
            .map_err(|_| OccupiedQueueBuildError::AllocationCapacity)?;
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
    pub fn limits(&self) -> OccupiedPlacementQueueLimits {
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
        bodies: &'a BodyCatalog,
        policy: OccupiedPlacementPolicy,
        credits: &mut OccupiedDispatchCredits,
        work: &mut OccupiedPlacementWork,
    ) -> Result<Vec<QueuedOccupiedPlacementResult<'a>>, OccupiedDispatchError> {
        let n = self.pending.len();
        if n > self.limits.maximum_per_dispatch {
            return Err(OccupiedDispatchError::TooManyRequests);
        }
        let dispatch_step = self
            .step
            .checked_add(1)
            .ok_or(OccupiedDispatchError::StepOverflow)?;
        if credits.requests < n {
            return Err(OccupiedDispatchError::WorkLimit);
        }
        let mut results = Vec::new();
        results
            .try_reserve_exact(n)
            .map_err(|_| OccupiedDispatchError::AllocationCapacity)?;
        // Each subsequent request sees the actor/world changes of every earlier one.
        // Bounded individual preparation can still fail; those errors are retained.
        credits.requests -= n;
        for (index, intent) in self.pending.iter().copied().enumerate() {
            let result = match propose_occupied_placement(
                actors,
                bindings,
                interactions,
                catalog,
                bodies,
                policy,
                intent,
                work,
            ) {
                Err(error) => Err(OccupiedAttemptError::Proposal(error)),
                Ok(proposal) => proposal
                    .apply(actors, bindings, interactions, work)
                    .map_err(OccupiedAttemptError::Action),
            };
            results.push(QueuedOccupiedPlacementResult {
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
