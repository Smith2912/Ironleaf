//! Concrete bounded visibility and original legacy resource-drop transaction.
//! This source is staged only; it does not grant admission or prove delivery.
use super::*;
use crate::fractional_survival::{FractionalError, FractionalSurvival};
use crate::peer_publication::{PacketPlan, SpawnProjection};
use ironleaf_java::play_inventory_request::InventoryRequest;
use ironleaf_sim::inventory::{InventoryLayout, InventorySource};

/// One owner per peer. No mutable array, snapshot replacement or clone is exposed.
#[derive(Debug)]
pub struct VisibleItems {
    ids: [u64; 256],
    count: usize,
    player_entity: i32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityError {
    Full,
    Duplicate,
    Missing,
    Identity,
}
pub struct PreparedVisibility<'a> {
    owner: &'a mut VisibleItems,
    change: VisibilityChange,
}
#[derive(Clone, Copy)]
enum VisibilityChange {
    Insert(u64),
    Remove(usize),
}
impl VisibleItems {
    pub fn new(player_entity: i32) -> Self {
        Self {
            ids: [0; 256],
            count: 0,
            player_entity,
        }
    }
    pub fn player_entity(&self) -> i32 {
        self.player_entity
    }
    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn is_full(&self) -> bool {
        self.count == self.ids.len()
    }
    pub fn contains(&self, id: u64) -> bool {
        self.ids[..self.count].contains(&id)
    }
    pub fn identity(&self, id: u64) -> Result<(i32, [u8; 16]), VisibilityError> {
        Self::validate_identity(id, self.player_entity)
    }
    pub fn validate_identity(
        id: u64,
        player_entity: i32,
    ) -> Result<(i32, [u8; 16]), VisibilityError> {
        let entity = i32::try_from(id)
            .ok()
            .and_then(|v| v.checked_add(16))
            .filter(|v| *v > 16 && *v != player_entity)
            .ok_or(VisibilityError::Identity)?;
        let mut uuid = [
            0x49, 0x72, 0x6f, 0x6e, 0x6c, 0x65, 0x8f, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        uuid[8..].copy_from_slice(&id.to_be_bytes());
        Ok((entity, uuid))
    }
    pub fn prepare_insert(&mut self, id: u64) -> Result<PreparedVisibility<'_>, VisibilityError> {
        if self.is_full() {
            return Err(VisibilityError::Full);
        }
        if self.contains(id) {
            return Err(VisibilityError::Duplicate);
        }
        Ok(PreparedVisibility {
            owner: self,
            change: VisibilityChange::Insert(id),
        })
    }
    pub fn prepare_remove(&mut self, id: u64) -> Result<PreparedVisibility<'_>, VisibilityError> {
        let index = self.ids[..self.count]
            .iter()
            .position(|v| *v == id)
            .ok_or(VisibilityError::Missing)?;
        Ok(PreparedVisibility {
            owner: self,
            change: VisibilityChange::Remove(index),
        })
    }
}
impl PreparedVisibility<'_> {
    pub fn commit(self) {
        match self.change {
            VisibilityChange::Insert(id) => {
                self.owner.ids[self.owner.count] = id;
                self.owner.count += 1;
            }
            VisibilityChange::Remove(index) => {
                self.owner.count -= 1;
                self.owner.ids[index] = self.owner.ids[self.owner.count];
                self.owner.ids[self.owner.count] = 0;
            }
        }
    }
}

/// Derived post-effect; caller cancels mining before allowing another action or drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropPostEffect {
    None,
    CancelMining,
}
#[derive(Debug)]
pub struct DropTransition {
    pub transition: LegacyInventoryTransition,
    pub post_effect: DropPostEffect,
}

impl HostPeerProtocol {
    pub(super) fn legacy_drop_request(
        &mut self,
        owner: &mut FractionalSurvival,
        visible: &mut VisibleItems,
        request: &InventoryRequest,
        wire: LegacyWireContext,
    ) -> Result<DropTransition, LegacyPeerError> {
        if self.state.queued != 0 {
            return Err(LegacyPeerError::Publication(
                HostPublicationError::OutputPending,
            ));
        }
        let layout = owner.inventory_layout();
        let slot = if layout == InventoryLayout::player_custody() {
            InventoryLayout::player_custody_slot(request.slot)
        } else {
            InventoryLayout::player_menu_slot(request.slot)
        }
        .ok()
        .filter(|s| layout.role(*s).is_some());
        let reject = |this: &mut Self, owner: &FractionalSurvival, why| {
            this.legacy_refuse(owner, wire, why)
                .map(|transition| DropTransition {
                    transition,
                    post_effect: DropPostEffect::None,
                })
        };
        if wire.tool.is_none() || owner.resource_config().is_none() {
            return reject(
                self,
                owner,
                if slot.is_none() {
                    InventoryRefusal::UnsupportedSlot
                } else {
                    InventoryRefusal::UnsupportedMode
                },
            );
        }
        if request.opaque_components
            || (wire.tool.is_none()
                && request
                    .predicted_slots
                    .iter()
                    .copied()
                    .chain([request.carried])
                    .flatten()
                    .any(|s| s.damage_hash.is_some()))
        {
            return reject(self, owner, InventoryRefusal::UnsupportedComponents);
        }
        let current = request.state_id == self.state.inventory_state;
        let reason = if current {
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
        if let Some(why) = reason {
            return reject(self, owner, why);
        }
        if self.state.inventory_drag.is_some() {
            return reject(self, owner, InventoryRefusal::DragInterrupted);
        }
        let (source, all) = if request.slot == -999 && matches!(request.mode, 0 | 1) {
            (InventorySource::Cursor, request.button == 0)
        } else if let Some(slot) = slot {
            (InventorySource::Slot(slot), request.button == 1)
        } else {
            return reject(self, owner, InventoryRefusal::UnsupportedSlot);
        };
        self.legacy_transact_drop(owner, visible, source, all, Some(request), wire)
    }
    pub(super) fn legacy_transact_drop(
        &mut self,
        owner: &mut FractionalSurvival,
        visible: &mut VisibleItems,
        source: InventorySource,
        all: bool,
        request: Option<&InventoryRequest>,
        wire: LegacyWireContext,
    ) -> Result<DropTransition, LegacyPeerError> {
        if self.state.queued != 0 {
            return Err(LegacyPeerError::Publication(
                HostPublicationError::OutputPending,
            ));
        }
        let next =
            self.state
                .inventory_state
                .checked_add(1)
                .ok_or(LegacyPeerError::Publication(
                    HostPublicationError::CounterOverflow,
                ))?;
        let actor = owner.actor().map_err(LegacyPeerError::Actor)?;
        let before = actor.inventory.slots();
        let owned_slots = before.len();
        let expected = match owned_slots {
            36 => InventoryLayout::player_storage(),
            41 => InventoryLayout::player_custody(),
            _ => return Err(LegacyPeerError::Mapping),
        };
        if expected != owner.inventory_layout() {
            return Err(LegacyPeerError::Mapping);
        }
        let mut before_slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        before_slots[..owned_slots].copy_from_slice(before);
        let cursor = owner.cursor();
        let stack = match source {
            InventorySource::Slot(slot) => before.get(slot).copied().flatten(),
            InventorySource::Cursor => cursor,
        };
        let count = if request.is_some_and(|r| r.mode == 4) && cursor.is_some() {
            0
        } else {
            stack.map_or(0, |s| if all { s.count() } else { 1 })
        };
        let current = request.is_none_or(|r| r.state_id == self.state.inventory_state);
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.state.inventory_clicks
        };
        let base_state = request.map_or(self.state.inventory_state, |r| r.state_id);
        if count == 0 {
            let key = InventoryClickKey {
                base_state,
                action: InventoryClickAction::Drop { source, count },
                owned_slots: owned_slots as u8,
                slots: before_slots,
                cursor,
                controlled: None,
            };
            if let Some(req) = request {
                if !current && history.contains(key) {
                    return self
                        .legacy_refuse(owner, wire, InventoryRefusal::Replay)
                        .map(|transition| DropTransition {
                            transition,
                            post_effect: DropPostEffect::None,
                        });
                }
                if !legacy_prediction_matches(
                    wire.mapping,
                    wire.tool,
                    req,
                    &before_slots,
                    &before_slots,
                    cursor,
                ) {
                    return self
                        .legacy_refuse(owner, wire, InventoryRefusal::PredictionMismatch)
                        .map(|transition| DropTransition {
                            transition,
                            post_effect: DropPostEffect::None,
                        });
                }
            }
            let content = legacy_snapshot(wire.mapping, wire.tool, next, actor.inventory, cursor)?;
            let plan = PacketPlan::voluntary_drop(&content, None, wire.limits)
                .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
            if request.is_some() {
                history.entries[history.length] = Some(InventoryClickEntry {
                    key,
                    published_state: next,
                });
                history.length += 1;
            }
            let mut output = self
                .state
                .reserve(plan)
                .map_err(|_| LegacyPeerError::Publication(HostPublicationError::OutputPending))?;
            *output.peer.inventory_clicks = history;
            output.inventory_transition = Some((next, false));
            output.publish();
            return Ok(DropTransition {
                transition: LegacyInventoryTransition::Applied { state_id: next },
                post_effect: DropPostEffect::None,
            });
        }
        if visible.is_full() {
            return Err(LegacyPeerError::Mapping);
        }
        let intent = owner
            .drop_intent(source, count)
            .map_err(LegacyPeerError::Model)?;
        let candidate = match owner.prepare_resource_drop(intent) {
            Ok(v) => v,
            Err(FractionalError::Ground(
                ironleaf_sim::ground_items::GroundItemError::ItemCapacity
                | ironleaf_sim::ground_items::GroundItemError::CountCapacity,
            )) => {
                return self
                    .legacy_refuse(owner, wire, InventoryRefusal::DropUnavailable)
                    .map(|transition| DropTransition {
                        transition,
                        post_effect: DropPostEffect::None,
                    });
            }
            Err(e) => return Err(LegacyPeerError::Model(e)),
        };
        let item = candidate.item();
        if candidate.inventory().slots().len() != owned_slots || visible.contains(item.id) {
            return Err(LegacyPeerError::Mapping);
        }
        let mut slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        slots[..owned_slots].copy_from_slice(candidate.inventory().slots());
        let key = InventoryClickKey {
            base_state,
            action: InventoryClickAction::Drop { source, count },
            owned_slots: owned_slots as u8,
            slots,
            cursor: candidate.cursor(),
            controlled: None,
        };
        let refusal = request.and_then(|req| {
            if !current && history.contains(key) {
                Some(InventoryRefusal::Replay)
            } else if !legacy_prediction_matches(
                wire.mapping,
                wire.tool,
                req,
                &before_slots,
                &slots,
                candidate.cursor(),
            ) {
                Some(InventoryRefusal::PredictionMismatch)
            } else {
                None
            }
        });
        if let Some(why) = refusal {
            drop(candidate);
            return self
                .legacy_refuse(owner, wire, why)
                .map(|transition| DropTransition {
                    transition,
                    post_effect: DropPostEffect::None,
                });
        }
        let content = legacy_snapshot(
            wire.mapping,
            wire.tool,
            next,
            candidate.inventory(),
            candidate.cursor(),
        )?;
        preflight_legacy_inventory(&content, wire.limits).map_err(LegacyPeerError::Publication)?;
        let (id, uuid) = visible
            .identity(item.id)
            .map_err(|_| LegacyPeerError::Mapping)?;
        let stack = legacy_project_stack(wire.mapping, wire.tool, Some(item.stack))?
            .ok_or(LegacyPeerError::Mapping)?;
        let spawn = SpawnProjection {
            id,
            uuid,
            position: [
                f64::from(item.position.x) + 0.5,
                f64::from(item.position.y) + 0.25,
                f64::from(item.position.z) + 0.5,
            ],
            stack,
        };
        let plan = PacketPlan::voluntary_drop(&content, Some(spawn), wire.limits)
            .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        if request.is_some() {
            history.entries[history.length] = Some(InventoryClickEntry {
                key,
                published_state: next,
            });
            history.length += 1;
        }
        let visibility = visible
            .prepare_insert(item.id)
            .map_err(|_| LegacyPeerError::Mapping)?;
        let mut output = self
            .state
            .reserve(plan)
            .map_err(|_| LegacyPeerError::Publication(HostPublicationError::OutputPending))?;
        candidate.commit();
        visibility.commit();
        *output.peer.inventory_clicks = history;
        output.inventory_transition = Some((next, false));
        output.publish();
        Ok(DropTransition {
            transition: LegacyInventoryTransition::Applied { state_id: next },
            post_effect: DropPostEffect::CancelMining,
        })
    }
}
