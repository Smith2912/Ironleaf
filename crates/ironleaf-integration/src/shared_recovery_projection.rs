//! Private recovery construction for a future shared peer owner. The caller
//! must supply one actual resident's borrowed custody; this leaf is not an
//! authentication, output reservation, activation or recipe capability.
use crate::{
    controlled_menu_binding::{
        ControlledMenuBinding, ControlledMenuPublication, MenuBindingError, MenuBindingLimits,
    },
    peer_publication::{MenuWireDeclaration, PacketPlan, PlanError},
    shared_peer_profile::{SharedPeerProfile, SharedProjectionError},
};
use ironleaf_java::{
    gameplay::GameplayLimits,
    gameplay_inventory::{ContainerContent, ContainerContentEnvelope, InventoryLimits, MENU_SLOTS},
};
use ironleaf_sim::inventory::{
    Inventory, InventoryAction, InventoryError, InventoryLayout, InventorySession,
    InventoryTransactionError, Stack,
};
use ironleaf_storage::shared_alpha_record::SurvivalProfile;

pub(super) enum RecoveryProjectionError {
    Owner,
    Shape,
    Projection(SharedProjectionError),
    Binding(MenuBindingError),
    Plan(PlanError),
}

impl std::fmt::Debug for RecoveryProjectionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Owner => formatter.write_str("Owner"),
            Self::Shape => formatter.write_str("Shape"),
            Self::Projection(error) => formatter.debug_tuple("Projection").field(error).finish(),
            Self::Binding(error) => formatter.debug_tuple("Binding").field(error).finish(),
            Self::Plan(error) => formatter.debug_tuple("Plan").field(error).finish(),
        }
    }
}

/// This is the only binding/plan pair for the new connection; it must be
/// installed together into the actual peer, or discarded without model edits.
pub(super) struct PreparedSharedRecovery {
    pub(super) binding: ControlledMenuBinding,
    pub(super) publication: ControlledMenuPublication,
    pub(super) plan: PacketPlan,
}

pub(super) struct RecoveryInputs<'a> {
    pub(super) profile: &'a SharedPeerProfile,
    pub(super) stored_profile: &'a SurvivalProfile,
    pub(super) player: [u8; 16],
    pub(super) table_owner: Option<[u8; 16]>,
    pub(super) inventory: &'a Inventory,
    pub(super) cursor: Option<Stack>,
    pub(super) table: &'a [Option<Stack>; 9],
    pub(super) wire: MenuWireDeclaration,
    pub(super) inventory_limits: InventoryLimits,
    pub(super) gameplay_limits: GameplayLimits,
}
pub(super) fn prepare_shared_recovery(
    input: RecoveryInputs<'_>,
) -> Result<PreparedSharedRecovery, RecoveryProjectionError> {
    let RecoveryInputs {
        profile,
        stored_profile,
        player,
        table_owner,
        inventory,
        cursor,
        table,
        wire,
        inventory_limits,
        gameplay_limits,
    } = input;
    if table_owner != Some(player) {
        return Err(RecoveryProjectionError::Owner);
    }
    if !profile.matches_profile(stored_profile)
        || inventory.slots().len() != 41
        || inventory.max_count() != stored_profile.stack_limit
        || inventory.slots()[36..40].iter().any(Option::is_some)
    {
        return Err(RecoveryProjectionError::Shape);
    }
    let mut binding = ControlledMenuBinding::new(MenuBindingLimits::default())
        .map_err(RecoveryProjectionError::Binding)?;
    let initial = binding
        .current()
        .map_err(RecoveryProjectionError::Binding)?;
    let staged = binding
        .prepare_open_recovery(initial)
        .map_err(RecoveryProjectionError::Binding)?;
    let publication = staged.publication();
    let open = wire
        .prepare_recovery_open(publication)
        .map_err(RecoveryProjectionError::Plan)?;
    let content = recovery_content(profile, publication, inventory, cursor, table)?;
    let plan = PacketPlan::initial_with_recovery(
        open,
        publication,
        &content,
        inventory_limits,
        gameplay_limits,
    )
    .map_err(RecoveryProjectionError::Plan)?;
    let committed = staged.commit();
    Ok(PreparedSharedRecovery {
        binding,
        publication: committed,
        plan,
    })
}

/// Project the actual staged player/table custody for the same menu binding.
pub(super) fn recovery_content(
    profile: &SharedPeerProfile,
    publication: ControlledMenuPublication,
    inventory: &Inventory,
    cursor: Option<Stack>,
    table: &[Option<Stack>; 9],
) -> Result<ContainerContentEnvelope, RecoveryProjectionError> {
    if inventory.slots().len() != 41 {
        return Err(RecoveryProjectionError::Shape);
    }
    let mut slots = [None; MENU_SLOTS];
    for (cell, stack) in table.iter().copied().enumerate() {
        slots[cell + 1] = profile
            .project(stack)
            .map_err(RecoveryProjectionError::Projection)?;
    }
    for index in 9..36 {
        slots[index + 1] = profile
            .project(inventory.slots()[index])
            .map_err(RecoveryProjectionError::Projection)?;
    }
    for index in 0..9 {
        slots[index + 37] = profile
            .project(inventory.slots()[index])
            .map_err(RecoveryProjectionError::Projection)?;
    }
    Ok(ContainerContentEnvelope {
        container_id: publication.container_id(),
        content: ContainerContent {
            state_id: publication.state_id(),
            slots,
            carried: profile
                .project(cursor)
                .map_err(RecoveryProjectionError::Projection)?,
        },
    })
}
/// Private candidate over the real player's 41 slots plus nine retained cells.
/// Only the eventual owner transaction can publish this value.
pub(super) struct StagedRecoveryInventory {
    pub(super) player: Inventory,
    pub(super) session: InventorySession,
    pub(super) table: [Option<Stack>; 9],
}
#[derive(Debug)]
pub(super) enum RecoveryInventoryError {
    Shape,
    Inventory(InventoryError),
    Transaction(InventoryTransactionError),
    Withdrawal,
}
pub(super) fn stage_recovery_inventory(
    inventory: &Inventory,
    session: &InventorySession,
    table: &[Option<Stack>; 9],
    action: InventoryAction,
) -> Result<StagedRecoveryInventory, RecoveryInventoryError> {
    if inventory.slots().len() != 41 {
        return Err(RecoveryInventoryError::Shape);
    }
    let mut logical =
        Inventory::new(50, 50, inventory.max_count()).map_err(RecoveryInventoryError::Inventory)?;
    for (index, value) in inventory
        .slots()
        .iter()
        .copied()
        .chain(table.iter().copied())
        .enumerate()
    {
        let _ = logical
            .set_slot(index, value)
            .map_err(RecoveryInventoryError::Inventory)?;
    }
    let layout = InventoryLayout::new(50, 0..36, 0..9)
        .and_then(|value| value.with_auxiliary_roles(41..50, 40))
        .map_err(RecoveryInventoryError::Transaction)?;
    let mut candidate_session = session.clone();
    candidate_session
        .prepare(&mut logical, layout, session.revision(), action, 50)
        .map_err(RecoveryInventoryError::Transaction)?
        .commit();
    let mut player =
        Inventory::new(41, 41, inventory.max_count()).map_err(RecoveryInventoryError::Inventory)?;
    for (index, value) in logical.slots()[..41].iter().copied().enumerate() {
        let _ = player
            .set_slot(index, value)
            .map_err(RecoveryInventoryError::Inventory)?;
    }
    let after: [Option<Stack>; 9] = logical.slots()[41..50]
        .try_into()
        .map_err(|_| RecoveryInventoryError::Shape)?;
    if !table
        .iter()
        .zip(&after)
        .all(|(before, after)| match (before, after) {
            (_, None) => true,
            (Some(before), Some(after)) => {
                before.same_item(*after) && after.count() <= before.count()
            }
            _ => false,
        })
    {
        return Err(RecoveryInventoryError::Withdrawal);
    }
    Ok(StagedRecoveryInventory {
        player,
        session: candidate_session,
        table: after,
    })
}

#[cfg(test)]
#[path = "shared_recovery_projection_tests.rs"]
mod tests;
