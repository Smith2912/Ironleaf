//! Original changed-only item/world placement; in-memory commit, never disk atomicity.
use crate::{
    actors::{
        ActorDebitError, ActorDebitReport, ActorError, ActorHandle, Actors,
        MAXIMUM_STAGED_ACTOR_SLOTS,
    },
    bindings::{BindingError, Bindings},
    block_selection::{SelectionCredits, ShapeCatalog},
    edit_owner::MAXIMUM_STAGED_WORLD_ENTRIES,
    placement::{
        PlacementCredits, PlacementError, PlacementIntent, PlacementPolicy, PlacementProposal,
        propose_placement,
    },
    resident_interactions::{InteractionError, ResidentInteractions},
    session::SessionCommandResult,
};
use ironleaf_model::BlockPos;
use ironleaf_sim::inventory::{InventoryError, ItemId, Stack};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemPlacementIntent {
    pub placement: PlacementIntent,
    pub slot: usize,
}
/// Trusted item-to-placement rule; no wire claim or vanilla registry mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemPlacementPolicy {
    pub placement: PlacementPolicy,
    pub item: ItemId,
    pub count: u32,
    pub maximum_staged_inventory_slots: usize,
    pub maximum_staged_world_entries: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StagingCredits {
    pub inventory_slots: usize,
    pub world_entries: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemPlacementWork {
    pub placement: PlacementCredits,
    pub selection: SelectionCredits,
    pub staging: StagingCredits,
}
#[derive(Debug)]
pub enum ItemPlacementError {
    InvalidStagingLimits,
    NoChangePolicy,
    WorkLimit,
    Placement(PlacementError),
    Binding(BindingError),
    Actor(ActorError),
    Inventory(InventoryError),
    ActorDebit(ActorDebitError),
    Interaction(InteractionError),
}
#[must_use = "apply explicitly or discard the readonly item/world proposal"]
#[derive(Debug)]
pub struct ItemPlacementProposal<'a> {
    placement: PlacementProposal<'a>,
    intent: ItemPlacementIntent,
    policy: ItemPlacementPolicy,
    handle: ActorHandle,
    expected_stack: Stack,
}
#[must_use = "recover the item/world proposal on rejected action"]
#[derive(Debug)]
pub struct ItemPlacementFailure<'a> {
    pub proposal: ItemPlacementProposal<'a>,
    pub error: ItemPlacementError,
}
#[derive(Debug)]
pub struct ItemPlacementReport {
    pub actor: ActorDebitReport,
    pub world: SessionCommandResult,
}

pub fn propose_item_placement<'a>(
    actors: &Actors,
    bindings: &Bindings,
    interactions: &ResidentInteractions,
    catalog: &'a ShapeCatalog,
    policy: ItemPlacementPolicy,
    intent: ItemPlacementIntent,
    work: &mut ItemPlacementWork,
) -> Result<ItemPlacementProposal<'a>, ItemPlacementError> {
    validate_policy(policy)?;
    let placement = propose_placement(
        actors,
        bindings,
        interactions,
        catalog,
        policy.placement,
        intent.placement,
        &mut work.placement,
        &mut work.selection,
    )
    .map_err(ItemPlacementError::Placement)?;
    let handle = bindings
        .resolve(intent.placement.token, actors)
        .map_err(ItemPlacementError::Binding)?;
    let view = actors.view(handle).map_err(ItemPlacementError::Actor)?;
    if view.inventory.slots().len() > policy.maximum_staged_inventory_slots {
        return Err(ItemPlacementError::ActorDebit(
            ActorDebitError::StagedSlotLimit {
                required: view.inventory.slots().len(),
                maximum: policy.maximum_staged_inventory_slots,
            },
        ));
    }
    let expected_stack = view
        .inventory
        .slots()
        .get(intent.slot)
        .ok_or(ItemPlacementError::Inventory(
            InventoryError::SlotOutOfBounds,
        ))?
        .ok_or(ItemPlacementError::Inventory(InventoryError::EmptySource))?;
    if expected_stack.item() != policy.item {
        return Err(ItemPlacementError::Inventory(InventoryError::ItemMismatch));
    }
    if expected_stack.count() < policy.count {
        return Err(ItemPlacementError::Inventory(
            InventoryError::InsufficientCount,
        ));
    }
    Ok(ItemPlacementProposal {
        placement,
        intent,
        policy,
        handle,
        expected_stack,
    })
}

impl<'a> ItemPlacementProposal<'a> {
    pub fn target(&self) -> BlockPos {
        self.placement.target()
    }
    pub fn expected_stack(&self) -> Stack {
        self.expected_stack
    }
    pub fn slot(&self) -> usize {
        self.intent.slot
    }
    pub fn count(&self) -> u32 {
        self.policy.count
    }
    /// Every returned error precedes either live mutation and recovers this proposal.
    /// Readonly/staging work already charged is not refunded.
    #[allow(clippy::result_large_err)]
    pub fn apply(
        self,
        actors: &mut Actors,
        bindings: &Bindings,
        interactions: &mut ResidentInteractions,
        work: &mut ItemPlacementWork,
    ) -> Result<ItemPlacementReport, ItemPlacementFailure<'a>> {
        match self.apply_inner(actors, bindings, interactions, work) {
            Ok(report) => Ok(report),
            Err(error) => Err(ItemPlacementFailure {
                proposal: self,
                error,
            }),
        }
    }
    fn apply_inner(
        &self,
        actors: &mut Actors,
        bindings: &Bindings,
        interactions: &mut ResidentInteractions,
        work: &mut ItemPlacementWork,
    ) -> Result<ItemPlacementReport, ItemPlacementError> {
        let (handle, command) = self
            .placement
            .revalidate_for_commit(
                actors,
                bindings,
                interactions,
                &mut work.placement,
                &mut work.selection,
            )
            .map_err(ItemPlacementError::Placement)?;
        if handle != self.handle {
            return Err(ItemPlacementError::Actor(ActorError::InvalidHandle));
        }
        let slots = actors
            .view(handle)
            .map_err(ItemPlacementError::Actor)?
            .inventory
            .slots()
            .len();
        if slots > self.policy.maximum_staged_inventory_slots {
            return Err(ItemPlacementError::ActorDebit(
                ActorDebitError::StagedSlotLimit {
                    required: slots,
                    maximum: self.policy.maximum_staged_inventory_slots,
                },
            ));
        }
        // Conservative world copy allowance is the admitted policy cap, not a read guess.
        let entries = self.policy.maximum_staged_world_entries;
        if work.staging.inventory_slots < slots || work.staging.world_entries < entries {
            return Err(ItemPlacementError::WorkLimit);
        }
        work.staging.inventory_slots -= slots;
        work.staging.world_entries -= entries;
        let actor = actors
            .prepare_debit(
                handle,
                self.intent.placement.expected_actor_revision,
                self.intent.slot,
                self.expected_stack,
                self.policy.item,
                self.policy.count,
                self.policy.maximum_staged_inventory_slots,
            )
            .map_err(ItemPlacementError::ActorDebit)?;
        let world = interactions
            .prepare_changed(command, entries)
            .map_err(ItemPlacementError::Interaction)?;
        // Both private guards hold exclusive owners. All fallible work is finished.
        // These consume staged candidates without allocation, queries or callbacks.
        let world = world.commit();
        let actor = actor.commit();
        work.placement.actions -= 1;
        Ok(ItemPlacementReport { actor, world })
    }
}

fn validate_policy(policy: ItemPlacementPolicy) -> Result<(), ItemPlacementError> {
    if policy.maximum_staged_inventory_slots > MAXIMUM_STAGED_ACTOR_SLOTS
        || policy.maximum_staged_world_entries > MAXIMUM_STAGED_WORLD_ENTRIES
    {
        return Err(ItemPlacementError::InvalidStagingLimits);
    }
    if policy.count == 0 {
        return Err(ItemPlacementError::Inventory(InventoryError::ZeroCount));
    }
    if policy.placement.replaceable_state == policy.placement.replacement_state {
        return Err(ItemPlacementError::NoChangePolicy);
    }
    Ok(())
}
