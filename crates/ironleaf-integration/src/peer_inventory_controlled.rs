//! Draft controlled peer transaction. No admission or reference qualification.
use super::*;
use crate::{
    controlled_menu_binding::ControlledMenuBinding,
    fractional_survival::{ControlledError, FractionalSurvival},
    survival_projection::{
        ControlledMenuKind, ControlledMenuProjection, ControlledMenuRole, FiniteSurvivalBindings,
    },
};
use ironleaf_java::{
    gameplay_inventory::{InventoryLimits, InventoryStack},
    play_inventory_request::{self, InventoryRequest, PredictedStack},
};
use ironleaf_sim::{
    crafting::CraftError,
    inventory::{
        ClickButton, CollectionDirection, InventoryError, InventoryTransactionError,
        RecipeTakeError,
    },
};

// Denial-only, private to this crate's unit-test build. It fires at the
// model-preparation boundary, never at input dispatch or early refusal.
#[cfg(test)]
#[derive(Clone, Copy)]
enum PrepareFault {
    Stale,
    Overflow,
    Allocation,
    Revision,
}
#[cfg(test)]
std::thread_local! { static PREPARE_FAULT: std::cell::Cell<Option<PrepareFault>> = const { std::cell::Cell::new(None) }; }
#[cfg(test)]
fn take_prepare_fault() -> Result<(), ControlledPeerError> {
    let fault = PREPARE_FAULT.with(|slot| slot.take());
    let error = match fault {
        None => return Ok(()),
        Some(PrepareFault::Stale) => ControlledError::Stale,
        Some(PrepareFault::Overflow) => ControlledError::Overflow,
        Some(PrepareFault::Allocation) => {
            ControlledError::Inventory(InventoryError::AllocationCapacity)
        }
        Some(PrepareFault::Revision) => {
            ControlledError::Transaction(InventoryTransactionError::StaleRevision {
                expected: 1,
                actual: 2,
            })
        }
    };
    Err(ControlledPeerError::Inventory(error))
}
#[cfg(test)]
#[path = "peer_inventory_controlled_fault_tests.rs"]
mod fault_tests;
pub enum ControlledPeerInput<'a> {
    Click(&'a InventoryRequest),
    DeferredClose(&'a InventoryRequest),
    Close,
    HandSwap { selected: u8 },
}
pub struct ControlledPeerContext<'a> {
    pub binding: &'a mut ControlledMenuBinding,
    pub bindings: &'a FiniteSurvivalBindings,
    pub wire: MenuWireDeclaration,
    pub limits: InventoryLimits,
    pub tick: u64,
}
#[derive(Debug)]
pub enum ControlledPeerError {
    Mapping,
    /// The host maps snapshot/request errors through its motion authority path.
    Motion(ControlledError),
    /// The host maps prepare errors through its inventory authority path.
    Inventory(ControlledError),
    Publication(HostPublicationError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledPeerTransition {
    Applied {
        state_id: i32,
    },
    Refused {
        state_id: i32,
        reason: InventoryRefusal,
    },
    DragCollected {
        targets: u8,
    },
}
impl ControlledPeerTransition {
    /// A successfully committed controlled close/click/swap cancels mining.
    pub fn cancels_mining(self) -> bool {
        matches!(self, Self::Applied { .. })
    }
}
fn predicted(stack: Option<InventoryStack>) -> Option<PredictedStack> {
    stack.map(|stack| PredictedStack {
        item_id: stack.item_id,
        count: u32::from(stack.count),
        damage_hash: stack.damage.map(play_inventory_request::damage_hash),
    })
}
fn inventory_slot(role: Option<ControlledMenuRole>) -> Option<usize> {
    match role {
        Some(ControlledMenuRole::PlayerInput(cell)) => Some(36 + cell),
        Some(ControlledMenuRole::TableInput(cell)) => Some(41 + cell),
        Some(ControlledMenuRole::Storage(slot) | ControlledMenuRole::Hotbar(slot)) => Some(slot),
        Some(ControlledMenuRole::Offhand) => Some(40),
        _ => None,
    }
}
fn client_refusal(error: &ControlledError) -> bool {
    let transaction = |error: &InventoryTransactionError| {
        matches!(
            error,
            InventoryTransactionError::CursorReturnCapacity
                | InventoryTransactionError::CursorCountCapacity
                | InventoryTransactionError::EmptyCursor
                | InventoryTransactionError::CraftingReturnCapacity
        )
    };
    let inventory = |error: &InventoryError| {
        matches!(
            error,
            InventoryError::EmptySource
                | InventoryError::InsufficientCount
                | InventoryError::ItemMismatch
                | InventoryError::CountCapacity
                | InventoryError::ToolCountCapacity
        )
    };
    match error {
        ControlledError::Table | ControlledError::Context => true,
        ControlledError::Transaction(error) => transaction(error),
        ControlledError::Inventory(error) => inventory(error),
        ControlledError::Recipe(
            RecipeTakeError::CursorItem
            | RecipeTakeError::OutputCapacity
            | RecipeTakeError::Recipe(CraftError::NoRecipe | CraftError::OutputCapacity),
        ) => true,
        ControlledError::Recipe(RecipeTakeError::Transaction(error)) => transaction(error),
        ControlledError::Recipe(
            RecipeTakeError::Inventory(error)
            | RecipeTakeError::Recipe(CraftError::Inventory(error)),
        ) => inventory(error),
        _ => false,
    }
}
fn projection(
    owner: &FractionalSurvival,
    context: &ControlledPeerContext<'_>,
) -> Result<ControlledMenuProjection, ControlledPeerError> {
    let stamp = context
        .binding
        .current()
        .map_err(|_| ControlledPeerError::Mapping)?;
    let view = owner
        .borrow_controlled_snapshot()
        .map_err(ControlledPeerError::Motion)?;
    if stamp.kind() == ControlledMenuKind::Recovery {
        context.bindings.project_recovery_current(&view)
    } else {
        context.bindings.project_current(&view)
    }
    .map_err(|_| ControlledPeerError::Mapping)
}
impl HostPeerProtocol {
    fn controlled_refuse(
        &mut self,
        owner: &FractionalSurvival,
        context: &mut ControlledPeerContext<'_>,
        reason: InventoryRefusal,
    ) -> Result<ControlledPeerTransition, ControlledPeerError> {
        let before = projection(owner, context)?;
        let stamp = context
            .binding
            .current()
            .map_err(|_| ControlledPeerError::Mapping)?;
        let publication = context
            .binding
            .prepare_publication(stamp)
            .map_err(|_| ControlledPeerError::Mapping)?;
        let next = publication.publication();
        let reserved = self
            .prepare_controlled_resync(next, &before, context.limits)
            .map_err(ControlledPeerError::Publication)?;
        publication.commit();
        reserved.publish();
        self.state.last_refusal = Some(reason);
        self.state.refusals = self.state.refusals.saturating_add(1);
        Ok(ControlledPeerTransition::Refused {
            state_id: next.state_id(),
            reason,
        })
    }
    fn controlled_transact(
        &mut self,
        owner: &mut FractionalSurvival,
        context: &mut ControlledPeerContext<'_>,
        action: ControlledAction,
        click: Option<(&InventoryRequest, &ControlledMenuProjection)>,
    ) -> Result<ControlledPeerTransition, ControlledPeerError> {
        let current =
            click.is_none_or(|(request, _)| request.state_id == self.state.inventory_state);
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.state.inventory_clicks
        };
        if click.is_some() && history.length == MAXIMUM_PIPELINED_INVENTORY_CLICKS {
            return self.controlled_refuse(owner, context, InventoryRefusal::HistoryExhausted);
        }
        let model_request = owner
            .controlled_request()
            .map_err(ControlledPeerError::Motion)?;
        let stamp = context
            .binding
            .current()
            .map_err(|_| ControlledPeerError::Mapping)?;
        #[cfg(test)]
        take_prepare_fault()?;
        let candidate = match owner.prepare_controlled_inventory(model_request, action) {
            Ok(candidate) => candidate,
            Err(error) if click.is_some() && client_refusal(&error) => {
                let reason = if stamp.kind() == ControlledMenuKind::Recovery
                    && matches!(error, ControlledError::Table)
                {
                    InventoryRefusal::RecoveryPolicy
                } else {
                    InventoryRefusal::UnsupportedMode
                };
                return self.controlled_refuse(owner, context, reason);
            }
            Err(error) => return Err(ControlledPeerError::Inventory(error)),
        };
        let after = if stamp.kind() == ControlledMenuKind::Recovery {
            context.bindings.project_recovery_prepared(&candidate)
        } else {
            context.bindings.project_prepared(&candidate)
        }
        .map_err(|_| ControlledPeerError::Mapping)?;
        let key = if let Some((request, before)) = click {
            let mut slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
            if candidate.inventory().slots().len() != slots.len() {
                return Err(ControlledPeerError::Mapping);
            }
            slots.copy_from_slice(candidate.inventory().slots());
            let key = InventoryClickKey {
                base_state: request.state_id,
                action: InventoryClickAction::Controlled(action),
                owned_slots: 41,
                slots,
                cursor: candidate.cursor(),
                controlled: Some(ControlledClickIdentity {
                    identity: stamp.identity(),
                    table: *candidate.table().cells(),
                    result: candidate
                        .recipe_preview()
                        .map_err(|_| ControlledPeerError::Mapping)?
                        .map(|recipe| recipe.output),
                }),
            };
            let mut mask = 0u64;
            let mut matches = request.carried == predicted(after.cursor());
            for (slot, (old, new)) in before.slots().iter().zip(after.slots()).enumerate() {
                if old != new {
                    mask |= 1u64 << slot;
                    matches &= request.predicted_slots[slot] == predicted(*new);
                }
            }
            matches &= request.changed_mask == mask;
            let refusal = if !current && history.contains(key) {
                Some(InventoryRefusal::Replay)
            } else if !matches {
                Some(InventoryRefusal::PredictionMismatch)
            } else {
                None
            };
            if let Some(reason) = refusal {
                drop(candidate);
                return self.controlled_refuse(owner, context, reason);
            }
            Some(key)
        } else {
            None
        };
        let publication = context
            .binding
            .prepare_publication(stamp)
            .map_err(|_| ControlledPeerError::Mapping)?;
        let next = publication.publication();
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: next.container_id(),
            content: ironleaf_java::gameplay_inventory::ContainerContent {
                state_id: next.state_id(),
                slots: *after.slots(),
                carried: after.cursor(),
            },
        };
        let plan = crate::peer_publication::PacketPlan::controlled_resync(&content, context.limits)
            .map_err(|error| ControlledPeerError::Publication(HostPublicationError::Plan(error)))?;
        if let Some(key) = key {
            history.entries[history.length] = Some(InventoryClickEntry {
                key,
                published_state: next.state_id(),
            });
            history.length += 1;
        }
        let mut reserved = self
            .state
            .reserve(plan)
            .map_err(|_| ControlledPeerError::Publication(HostPublicationError::OutputPending))?;
        candidate.commit();
        publication.commit();
        *reserved.peer.inventory_clicks = history;
        reserved.inventory_transition = Some((next.state_id(), false));
        reserved.publish();
        Ok(ControlledPeerTransition::Applied {
            state_id: next.state_id(),
        })
    }
    fn controlled_close_transaction(
        &mut self,
        owner: &mut FractionalSurvival,
        context: &mut ControlledPeerContext<'_>,
    ) -> Result<ControlledPeerTransition, ControlledPeerError> {
        let view = owner
            .borrow_controlled_snapshot()
            .map_err(ControlledPeerError::Motion)?;
        if view.context() == crate::fractional_survival::ControlledMenuContext::RetainedTable
            && !view.table().is_empty()
        {
            drop(view);
            return self.controlled_refuse(owner, context, InventoryRefusal::DeferredClose);
        }
        drop(view);
        let request = owner
            .controlled_request()
            .map_err(ControlledPeerError::Motion)?;
        let stamp = context
            .binding
            .current()
            .map_err(|_| ControlledPeerError::Mapping)?;
        #[cfg(test)]
        take_prepare_fault()?;
        let candidate = owner
            .prepare_controlled_inventory(request, ControlledAction::Close)
            .map_err(ControlledPeerError::Inventory)?;
        let after = context
            .bindings
            .project_prepared(&candidate)
            .map_err(|_| ControlledPeerError::Mapping)?;
        let publication = match stamp.kind() {
            ControlledMenuKind::Player => context.binding.prepare_publication(stamp),
            ControlledMenuKind::Table => context.binding.prepare_close_table(stamp),
            ControlledMenuKind::Recovery => context.binding.prepare_close_recovery(stamp),
        }
        .map_err(|_| ControlledPeerError::Mapping)?;
        let next = publication.publication();
        let reserved = self
            .prepare_menu_close(context.wire, stamp, next, &after, context.limits)
            .map_err(ControlledPeerError::Publication)?;
        candidate.commit();
        publication.commit();
        reserved.publish();
        Ok(ControlledPeerTransition::Applied {
            state_id: next.state_id(),
        })
    }
}
impl HostPeerProtocol {
    fn controlled_click_dispatch(
        &mut self,
        owner: &mut FractionalSurvival,
        context: &mut ControlledPeerContext<'_>,
        request: &InventoryRequest,
    ) -> Result<ControlledPeerTransition, ControlledPeerError> {
        if request.opaque_components {
            return self.controlled_refuse(owner, context, InventoryRefusal::UnsupportedComponents);
        }
        let reason = if request.state_id == self.state.inventory_state {
            None
        } else if request.state_id > self.state.inventory_state {
            Some(InventoryRefusal::FutureState)
        } else if !self
            .state
            .inventory_clicks
            .continues(self.state.inventory_state)
            || !self.state.inventory_clicks.knows_base(request.state_id)
        {
            Some(InventoryRefusal::UnknownOrExpiredState)
        } else if self.state.inventory_clicks.length == MAXIMUM_PIPELINED_INVENTORY_CLICKS {
            Some(InventoryRefusal::HistoryExhausted)
        } else {
            None
        };
        if let Some(reason) = reason {
            return self.controlled_refuse(owner, context, reason);
        }
        let before = projection(owner, context)?;
        if request.mode == 5 {
            return self.controlled_drag(owner, context, request, &before);
        }
        if self.state.inventory_drag.is_some() {
            return self.controlled_refuse(owner, context, InventoryRefusal::DragInterrupted);
        }
        let role = usize::try_from(request.slot)
            .ok()
            .and_then(|slot| before.role(slot));
        let slot = inventory_slot(role);
        let action = if role == Some(ControlledMenuRole::Result) {
            match (request.mode, request.button) {
                (0, 0..=1) => Some(ControlledAction::TakeRecipe),
                (1, 0..=1) => Some(ControlledAction::QuickTakeRecipe),
                _ => None,
            }
        } else {
            slot.and_then(|slot| match (request.mode, request.button) {
                (0, 0) => Some(InventoryAction::Click {
                    slot,
                    button: ClickButton::Left,
                }),
                (0, 1) => Some(InventoryAction::Click {
                    slot,
                    button: ClickButton::Right,
                }),
                (1, 0..=1) => Some(InventoryAction::QuickMove { slot }),
                (2, hotbar @ 0..=8) => Some(InventoryAction::SwapHotbar {
                    slot,
                    hotbar: hotbar as usize,
                }),
                (2, 40) => Some(InventoryAction::SwapOffhand { slot }),
                (6, button @ 0..=1) => Some(InventoryAction::CollectToCursor {
                    slot,
                    direction: if button == 0 {
                        CollectionDirection::Forward
                    } else {
                        CollectionDirection::Reverse
                    },
                }),
                _ => None,
            })
            .map(ControlledAction::Inventory)
        };
        let Some(action) = action else {
            return self.controlled_refuse(owner, context, InventoryRefusal::UnsupportedMode);
        };
        self.controlled_transact(owner, context, action, Some((request, &before)))
    }
    fn controlled_drag(
        &mut self,
        owner: &mut FractionalSurvival,
        context: &mut ControlledPeerContext<'_>,
        request: &InventoryRequest,
        before: &ControlledMenuProjection,
    ) -> Result<ControlledPeerTransition, ControlledPeerError> {
        let (policy, phase) = match request.button {
            0..=2 => (DistributionPolicy::EvenEach, request.button),
            4..=6 => (DistributionPolicy::OneEach, request.button - 4),
            _ => return self.controlled_refuse(owner, context, InventoryRefusal::UnsupportedMode),
        };
        let model_request = owner
            .controlled_request()
            .map_err(ControlledPeerError::Motion)?;
        let identity = context
            .binding
            .current()
            .map_err(|_| ControlledPeerError::Mapping)?
            .identity();
        let view = owner
            .borrow_controlled_snapshot()
            .map_err(ControlledPeerError::Motion)?;
        let cursor = view.menu().cursor();
        drop(view);
        let Some(cursor) = cursor else {
            return self.controlled_refuse(owner, context, InventoryRefusal::DragPhase);
        };
        let unchanged = request.changed_mask == 0 && request.carried == predicted(before.cursor());
        if phase == 0 {
            if self.state.inventory_drag.is_some() || !unchanged {
                return self.controlled_refuse(owner, context, InventoryRefusal::DragPhase);
            }
            self.state.inventory_drag = Some(InventoryDrag {
                policy,
                targets: DistributionTargets::EMPTY,
                inventory_revision: model_request.menu_revision,
                wire_state: self.state.inventory_state,
                cursor,
                started_tick: context.tick,
                controlled: Some((model_request, identity)),
            });
            return Ok(ControlledPeerTransition::DragCollected { targets: 0 });
        }
        let Some(mut drag) = self.state.inventory_drag else {
            return self.controlled_refuse(owner, context, InventoryRefusal::DragPhase);
        };
        if drag.policy != policy
            || drag.controlled != Some((model_request, identity))
            || drag.inventory_revision != model_request.menu_revision
            || drag.wire_state != self.state.inventory_state
            || drag.cursor != cursor
            || context.tick.saturating_sub(drag.started_tick) > 200
        {
            return self.controlled_refuse(owner, context, InventoryRefusal::DragInterrupted);
        }
        if phase == 1 {
            if !unchanged {
                return self.controlled_refuse(
                    owner,
                    context,
                    InventoryRefusal::PredictionMismatch,
                );
            }
            let role = usize::try_from(request.slot)
                .ok()
                .and_then(|slot| before.role(slot));
            let Some(slot) = inventory_slot(role) else {
                return self.controlled_refuse(owner, context, InventoryRefusal::DragTarget);
            };
            if before.kind() == ControlledMenuKind::Recovery
                && matches!(role, Some(ControlledMenuRole::TableInput(_)))
            {
                return self.controlled_refuse(owner, context, InventoryRefusal::RecoveryPolicy);
            }
            let view = owner
                .borrow_controlled_snapshot()
                .map_err(ControlledPeerError::Motion)?;
            let target = if slot < 41 {
                view.actor().inventory.slots()[slot]
            } else {
                view.table().cells()[slot - 41]
            };
            let maximum = view.actor().inventory.max_count();
            let eligible = target.is_none_or(|stack| {
                stack.same_item(cursor) && stack.count() < cursor.effective_max_count(maximum)
            });
            drop(view);
            if !eligible || (!drag.targets.contains(slot) && drag.targets.len() >= cursor.count()) {
                return self.controlled_refuse(owner, context, InventoryRefusal::DragTarget);
            }
            drag.targets
                .insert(slot)
                .map_err(|_| ControlledPeerError::Mapping)?;
            self.state.inventory_drag = Some(drag);
            return Ok(ControlledPeerTransition::DragCollected {
                targets: drag.targets.len() as u8,
            });
        }
        if drag.targets.is_empty() {
            return self.controlled_refuse(owner, context, InventoryRefusal::DragTarget);
        }
        self.controlled_transact(
            owner,
            context,
            ControlledAction::Inventory(InventoryAction::Distribute {
                targets: drag.targets,
                policy,
            }),
            Some((request, before)),
        )
    }
}
impl FractionalSurvival {
    /// Host must perform its existing authority, close-pending and teleport checks before calling.
    /// The input does not grant player authentication or admission.
    pub fn apply_controlled_peer_inventory(
        &mut self,
        peer: &mut HostPeerProtocol,
        input: ControlledPeerInput<'_>,
        mut context: ControlledPeerContext<'_>,
    ) -> Result<ControlledPeerTransition, ControlledPeerError> {
        if peer.state.queued != 0 {
            return Err(ControlledPeerError::Publication(
                HostPublicationError::OutputPending,
            ));
        }
        let metadata = match &input {
            ControlledPeerInput::Click(request) | ControlledPeerInput::DeferredClose(request) => {
                Some(InventoryRefusalRequest {
                    mode: request.mode,
                    button: request.button,
                    slot: request.slot,
                    changed_slots: request.changed_slots,
                    state_relation: match request.state_id.cmp(&peer.state.inventory_state) {
                        core::cmp::Ordering::Less => InventoryStateRelation::Older,
                        core::cmp::Ordering::Equal => InventoryStateRelation::Current,
                        core::cmp::Ordering::Greater => InventoryStateRelation::Future,
                    },
                })
            }
            _ => None,
        };
        let result = match input {
            ControlledPeerInput::Click(request) => {
                peer.controlled_click_dispatch(self, &mut context, request)
            }
            ControlledPeerInput::DeferredClose(_) => {
                peer.controlled_refuse(self, &mut context, InventoryRefusal::DeferredClose)
            }
            ControlledPeerInput::Close => peer.controlled_close_transaction(self, &mut context),
            ControlledPeerInput::HandSwap { selected } => peer.controlled_transact(
                self,
                &mut context,
                ControlledAction::Inventory(InventoryAction::SwapOffhand {
                    slot: usize::from(selected),
                }),
                None,
            ),
        };
        if matches!(&result, Ok(ControlledPeerTransition::Refused { .. })) {
            peer.state.last_refusal_request = metadata;
        }
        result
    }
}
