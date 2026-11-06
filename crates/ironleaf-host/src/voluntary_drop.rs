//! Original paired voluntary extraction and stationary ground-item publication.
//! No packet target, predicted stack or peer clock grants custody authority.
use super::*;

impl<A: SessionAuthority> GameplaySlice<A> {
    pub(super) fn drop_request(
        &mut self,
        request: &play_inventory_request::InventoryRequest,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if self.tool.is_none() || self.host.resource_config().is_none() {
            return self.refuse_inventory(if self.inventory_slot(request.slot).is_err() {
                InventoryRefusal::UnsupportedSlot
            } else {
                InventoryRefusal::UnsupportedMode
            });
        }
        if self.unsupported_components(request) {
            return self.refuse_inventory(InventoryRefusal::UnsupportedComponents);
        }
        if let Some(reason) = self.inventory_base_refusal(request.state_id) {
            return self.refuse_inventory(reason);
        }
        if self.peer.inventory_drag.is_some() {
            return self.refuse_inventory(InventoryRefusal::DragInterrupted);
        }
        let (source, all) = if request.slot == -999 && matches!(request.mode, 0 | 1) {
            (InventorySource::Cursor, request.button == 0)
        } else {
            let Ok(slot) = self.inventory_slot(request.slot) else {
                return self.refuse_inventory(InventoryRefusal::UnsupportedSlot);
            };
            (InventorySource::Slot(slot), request.button == 1)
        };
        self.transact_drop(source, all, Some(request))
    }

    /// The positive extraction owner can only publish alongside a new ground
    /// owner. Empty-source and held-cursor THROW inputs have a checked no-op
    /// snapshot; they never create a zero-count stack or consume a ground ID.
    pub(super) fn transact_drop(
        &mut self,
        source: InventorySource,
        all: bool,
        request: Option<&play_inventory_request::InventoryRequest>,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let state = self
            .peer
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let actor = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?;
        let before = actor.inventory.slots();
        let owned_slots = before.len();
        if Self::layout_for_slots(owned_slots)? != self.host.inventory_layout() {
            return Err(GameplaySliceError::Mapping);
        }
        let mut before_slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        before_slots[..owned_slots].copy_from_slice(before);
        let cursor = self.host.cursor();
        let stack = match source {
            InventorySource::Slot(slot) => before.get(slot).copied().flatten(),
            InventorySource::Cursor => cursor,
        };
        let held_cursor_throw =
            request.is_some_and(|request| request.mode == 4) && cursor.is_some();
        let count = if held_cursor_throw {
            0
        } else {
            stack.map_or(0, |stack| if all { stack.count() } else { 1 })
        };
        let current = request.is_none_or(|request| request.state_id == self.peer.inventory_state);
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.peer.inventory_clicks
        };
        let mapping = self.mapping;
        let tool = self.tool;
        if count == 0 {
            let key = InventoryClickKey {
                base_state: request.map_or(self.peer.inventory_state, |request| request.state_id),
                action: InventoryClickAction::Drop { source, count },
                owned_slots: owned_slots as u8,
                slots: before_slots,
                cursor,
                controlled: None,
            };
            if let Some(request) = request {
                if !current && history.contains(key) {
                    return self.refuse_inventory(InventoryRefusal::Replay);
                }
                if !Self::prediction_matches(
                    mapping,
                    tool,
                    request,
                    &before_slots,
                    &before_slots,
                    cursor,
                ) {
                    return self.refuse_inventory(InventoryRefusal::PredictionMismatch);
                }
            }
            let packet = Self::snapshot_for(
                mapping,
                tool,
                self.limits.inventory,
                state,
                actor.inventory,
                cursor,
            )?;
            if request.is_some() {
                history.entries[history.length] = Some(InventoryClickEntry {
                    key,
                    published_state: state,
                });
                history.length += 1;
            }
            *self.peer.inventory_clicks = history;
            self.peer.inventory_state = state;
            self.install(&[packet]);
            return Ok(GameplayReport::InventoryApplied { state_id: state });
        }
        if self.visible_count >= self.visible_drops.len() {
            return Err(GameplaySliceError::Mapping);
        }
        let intent = self
            .host
            .drop_intent(source, count)
            .map_err(authority_inventory)?;
        let candidate = match self.host.prepare_resource_drop(intent) {
            Ok(candidate) => candidate,
            Err(AuthorityError::Model(FractionalError::Ground(
                ironleaf_sim::ground_items::GroundItemError::ItemCapacity
                | ironleaf_sim::ground_items::GroundItemError::CountCapacity,
            ))) => return self.refuse_inventory(InventoryRefusal::DropUnavailable),
            Err(error) => return Err(authority_inventory(error)),
        };
        let item = candidate.item();
        if candidate.inventory().slots().len() != owned_slots
            || self.visible_drops[..self.visible_count].contains(&item.id)
        {
            return Err(GameplaySliceError::Mapping);
        }
        let mut slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        slots[..owned_slots].copy_from_slice(candidate.inventory().slots());
        let key = InventoryClickKey {
            base_state: request.map_or(self.peer.inventory_state, |request| request.state_id),
            action: InventoryClickAction::Drop { source, count },
            owned_slots: owned_slots as u8,
            slots,
            cursor: candidate.cursor(),
            controlled: None,
        };
        let refusal = request.and_then(|request| {
            if !current && history.contains(key) {
                Some(InventoryRefusal::Replay)
            } else if !Self::prediction_matches(
                mapping,
                tool,
                request,
                &before_slots,
                &slots,
                candidate.cursor(),
            ) {
                Some(InventoryRefusal::PredictionMismatch)
            } else {
                None
            }
        });
        if let Some(reason) = refusal {
            drop(candidate);
            return self.refuse_inventory(reason);
        }
        let inventory = Self::snapshot_for(
            mapping,
            tool,
            self.limits.inventory,
            state,
            candidate.inventory(),
            candidate.cursor(),
        )?;
        let drop = Self::drop_packets(mapping, tool, item, self.player_entity)?;
        let packets = [inventory, drop[0], drop[1], drop[2], drop[3]];
        if request.is_some() {
            history.entries[history.length] = Some(InventoryClickEntry {
                key,
                published_state: state,
            });
            history.length += 1;
        }
        // Full inventory/entity output, semantic history, identity and visibility
        // admission all precede extraction, spawn, ledger and revision publication.
        candidate.commit();
        self.visible_drops[self.visible_count] = item.id;
        self.visible_count += 1;
        self.sequence.cancel_mining();
        *self.peer.inventory_clicks = history;
        self.peer.inventory_state = state;
        self.install(&packets);
        Ok(GameplayReport::InventoryApplied { state_id: state })
    }
}
