//! Private shared peer custody. No session authentication or native mapping.
use super::*;
use crate::shared_peer_profile::SharedPeerProfile;
use ironleaf_java::{
    gameplay_inventory::{ContainerContent, InventoryLimits, MENU_SLOTS},
    play_inventory_request::{self, InventoryRequest, PredictedStack},
};
use ironleaf_sim::inventory::{Inventory, InventoryLayout};

#[derive(Debug)]
pub(crate) enum SharedPeerError {
    Busy,
    StaleGeneration,
    FutureState,
    UnknownState,
    Replay,
    HistoryFull,
    Components,
    Prediction,
    Mapping,
    CounterOverflow,
    DragPhase,
    DragInterrupted,
    DragTarget,
    UnsupportedSlot,
    UnsupportedMode,
    Publication(HostPublicationError),
}
impl SharedPeerError {
    pub(crate) fn permits_resync(&self) -> bool {
        matches!(
            self,
            Self::FutureState
                | Self::UnknownState
                | Self::Replay
                | Self::HistoryFull
                | Self::Components
                | Self::Prediction
                | Self::DragPhase
                | Self::DragInterrupted
                | Self::DragTarget
                | Self::UnsupportedSlot
                | Self::UnsupportedMode
        )
    }
}

pub(crate) enum SharedDragStep {
    Collected(u8),
    Finish(InventoryAction),
}

/// This wrapper is distinct from HostPeerProtocol and has no conversion to it.
pub(crate) struct SharedPeerProtocol {
    state: PeerState,
    profile: SharedPeerProfile,
    generation: u64,
    limits: InventoryLimits,
    visible: VisibleItems,
    output_publication: u64,
    output_head: u8,
}

pub(crate) struct PreparedSharedPeerOutput<'a> {
    peer: &'a mut PeerState,
    plan: crate::peer_publication::PacketPlan,
    history: InventoryClickHistory,
    state: i32,
}
#[cfg(test)]
pub(crate) struct PreparedSharedSelection<'a> {
    peer: &'a mut PeerState,
    plan: crate::peer_publication::PacketPlan,
}
#[cfg(test)]
impl PreparedSharedSelection<'_> {
    pub(crate) fn commit(self) {
        let packets = self.plan.packets();
        self.peer.outbox[..packets.len()].copy_from_slice(packets);
        self.peer.queued = packets.len();
        self.peer.inventory_drag = None;
    }
}

/// Fixed item visibility and packet reservation for one synthetic recipient.
#[cfg(test)]
pub(crate) struct SharedDropInitiator<'a> {
    pub(crate) request: &'a InventoryRequest,
    pub(crate) source: ironleaf_sim::inventory::InventorySource,
    pub(crate) count: u32,
    pub(crate) before: &'a [Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
    pub(crate) candidate: &'a Inventory,
    pub(crate) cursor: Option<Stack>,
}
#[cfg(test)]
pub(crate) struct PreparedSharedDropOutput<'a> {
    peer: &'a mut PeerState,
    visibility: PreparedVisibility<'a>,
    plan: crate::peer_publication::PacketPlan,
    inventory: Option<(InventoryClickHistory, i32)>,
}
#[cfg(test)]
impl PreparedSharedDropOutput<'_> {
    pub(crate) fn commit(self) {
        self.visibility.commit();
        if let Some((history, state)) = self.inventory {
            *self.peer.inventory_clicks = history;
            self.peer.inventory_state = state;
        }
        // Match the original nonempty publication discipline for each peer.
        self.peer.inventory_drag = None;
        let packets = self.plan.packets();
        self.peer.outbox[..packets.len()].copy_from_slice(packets);
        self.peer.queued = packets.len();
    }
}
impl PreparedSharedPeerOutput<'_> {
    pub(crate) fn commit(self) {
        *self.peer.inventory_clicks = self.history;
        self.peer.inventory_state = self.state;
        self.peer.inventory_drag = None;
        let packets = self.plan.packets();
        self.peer.outbox[..packets.len()].copy_from_slice(packets);
        self.peer.queued = packets.len();
    }
}

impl SharedPeerProtocol {
    #[cfg(test)]
    pub(crate) fn test_set_output_publication(&mut self, publication: u64) {
        self.output_publication = publication;
    }
    #[cfg(test)]
    pub(crate) fn test_set_generation(&mut self, generation: u64) {
        self.generation = generation;
    }
    // True only while the original two-packet initial publication is untouched.
    pub(crate) fn initial_loading_pending(&self) -> bool {
        self.output_publication == 0 && self.output_head == 0 && self.state.queued == 2
    }

    pub(crate) fn initial_loading_packets(&self) -> Option<[EncodedPacket; 2]> {
        self.initial_loading_pending().then(|| [self.state.outbox[0], self.state.outbox[1]])
    }

    pub(crate) fn output_head(&self) -> Option<&EncodedPacket> {
        (self.state.queued != 0).then(|| &self.state.outbox[0])
    }

    pub(crate) fn output_position(&self) -> Option<(u64, u8)> {
        if self.output_head == 0 {
            Some((self.output_publication.checked_add(1)?, 0))
        } else {
            Some((self.output_publication, self.output_head))
        }
    }

    // Called only by the exclusive head guard, after its checked position was
    // reserved. No encoding or allocation takes place here.
    pub(crate) fn transfer_head(&mut self, publication: u64) {
        self.state.outbox.copy_within(1..self.state.queued, 0);
        self.state.queued -= 1;
        self.state.outbox[self.state.queued] = EncodedPacket::EMPTY;
        self.output_publication = publication;
        self.output_head = if self.state.queued == 0 {
            0
        } else {
            self.output_head + 1
        };
    }
    /// Private setup only: caller must separately establish any actual session
    /// admission and source-qualified profile. This does neither.
    #[cfg(test)]
    pub(crate) fn new(
        profile: SharedPeerProfile,
        generation: u64,
        inventory: &Inventory,
        cursor: Option<Stack>,
        limits: InventoryLimits,
        gameplay: ironleaf_java::gameplay::GameplayLimits,
    ) -> Result<Self, SharedPeerError> {
        let synthetic_entity = i32::try_from(generation).map_err(|_| SharedPeerError::Mapping)?;
        Self::new_declared(
            profile,
            generation,
            synthetic_entity,
            inventory,
            cursor,
            limits,
            gameplay,
        )
    }
    pub(crate) fn new_declared(
        profile: SharedPeerProfile,
        generation: u64,
        entity_id: i32,
        inventory: &Inventory,
        cursor: Option<Stack>,
        limits: InventoryLimits,
        gameplay: ironleaf_java::gameplay::GameplayLimits,
    ) -> Result<Self, SharedPeerError> {
        if generation == 0 {
            return Err(SharedPeerError::StaleGeneration);
        }
        let content = snapshot(&profile, 0, inventory, cursor)?;
        let plan = crate::peer_publication::PacketPlan::initial(
            &crate::peer_publication::InitialContent::Player(content),
            limits,
            gameplay,
        )
        .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        let history = InventoryClickHistoryOwner::try_new()
            .map_err(|_| SharedPeerError::Publication(HostPublicationError::AllocationCapacity))?;
        let mut state = PeerState {
            inventory_state: 0,
            inventory_clicks: history,
            inventory_drag: None,
            outbox: [crate::peer_publication::EncodedPacket::EMPTY; 8],
            queued: 0,
            last_refusal: None,
            last_refusal_request: None,
            refusals: 0,
        };
        let packets = plan.packets();
        state.outbox[..packets.len()].copy_from_slice(packets);
        state.queued = packets.len();
        Ok(Self {
            state,
            profile,
            generation,
            output_publication: 0,
            output_head: 0,
            limits,
            visible: VisibleItems::new(entity_id),
        })
    }
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
    pub(crate) fn matches_profile(
        &self,
        profile: &ironleaf_storage::shared_alpha_record::SurvivalProfile,
    ) -> bool {
        self.profile.matches_profile(profile)
    }
    #[cfg(test)]
    pub(crate) fn output_pending(&self) -> bool {
        self.state.queued != 0
    }
    pub(crate) fn drag_active(&self) -> bool {
        self.state.inventory_drag.is_some()
    }
    pub(crate) fn player_entity(&self) -> i32 {
        self.visible.player_entity()
    }
    #[cfg(test)]
    pub(crate) fn prepare_selection(
        &mut self,
        generation: u64,
        selected: u8,
    ) -> Result<PreparedSharedSelection<'_>, SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        if selected >= 9 {
            return Err(SharedPeerError::Mapping);
        }
        let plan = crate::peer_publication::PacketPlan::selected(selected, self.limits)
            .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        Ok(PreparedSharedSelection {
            peer: &mut self.state,
            plan,
        })
    }
    pub(crate) fn preflight_close(&self, generation: u64) -> Result<(), SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        self.state
            .inventory_state
            .checked_add(1)
            .ok_or(SharedPeerError::CounterOverflow)?;
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn prepare_drop<'a>(
        &'a mut self,
        generation: u64,
        item: ironleaf_sim::ground_items::GroundItem,
        initiator: Option<SharedDropInitiator<'_>>,
    ) -> Result<PreparedSharedDropOutput<'a>, SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        let (id, uuid) = self
            .visible
            .identity(item.id)
            .map_err(|_| SharedPeerError::Mapping)?;
        let stack = self
            .profile
            .project(Some(item.stack))
            .map_err(|_| SharedPeerError::Mapping)?
            .ok_or(SharedPeerError::Mapping)?;
        let spawn = crate::peer_publication::SpawnProjection {
            id,
            uuid,
            position: [
                f64::from(item.position.x) + 0.5,
                f64::from(item.position.y) + 0.25,
                f64::from(item.position.z) + 0.5,
            ],
            stack,
        };
        let (plan, inventory) = if let Some(SharedDropInitiator {
            request,
            source,
            count,
            before,
            candidate,
            cursor,
        }) = initiator
        {
            self.preflight(generation, request)?;
            if self.state.inventory_drag.is_some() {
                return Err(SharedPeerError::DragInterrupted);
            }
            if candidate.slots().len() != MAXIMUM_OWNED_INVENTORY_SLOTS {
                return Err(SharedPeerError::Mapping);
            }
            let mut after = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
            after.copy_from_slice(candidate.slots());
            let current = request.state_id == self.state.inventory_state;
            let mut history = if current {
                InventoryClickHistory::EMPTY
            } else {
                *self.state.inventory_clicks
            };
            let key = InventoryClickKey {
                base_state: request.state_id,
                action: InventoryClickAction::Drop { source, count },
                owned_slots: MAXIMUM_OWNED_INVENTORY_SLOTS as u8,
                slots: after,
                cursor,
                controlled: None,
            };
            if !current && history.contains(key) {
                return Err(SharedPeerError::Replay);
            }
            if !prediction_matches(&self.profile, request, before, &after, cursor)? {
                return Err(SharedPeerError::Prediction);
            }
            let next = self
                .state
                .inventory_state
                .checked_add(1)
                .ok_or(SharedPeerError::CounterOverflow)?;
            let content = snapshot(&self.profile, next, candidate, cursor)?;
            let plan = crate::peer_publication::PacketPlan::voluntary_drop(
                &content,
                Some(spawn),
                self.limits,
            )
            .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
            history.entries[history.length] = Some(InventoryClickEntry {
                key,
                published_state: next,
            });
            history.length += 1;
            (plan, Some((history, next)))
        } else {
            (
                crate::peer_publication::PacketPlan::spawn_item(id, uuid, spawn.position, stack)
                    .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?,
                None,
            )
        };
        let visibility = self
            .visible
            .prepare_insert(item.id)
            .map_err(|_| SharedPeerError::Mapping)?;
        Ok(PreparedSharedDropOutput {
            peer: &mut self.state,
            visibility,
            plan,
            inventory,
        })
    }
    #[cfg(test)]
    pub(crate) fn prepare_zero_drop<'a>(
        &'a mut self,
        generation: u64,
        request: &InventoryRequest,
        source: ironleaf_sim::inventory::InventorySource,
        before: &[Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
        inventory: &Inventory,
        cursor: Option<Stack>,
    ) -> Result<PreparedSharedPeerOutput<'a>, SharedPeerError> {
        self.preflight(generation, request)?;
        if self.state.inventory_drag.is_some() {
            return Err(SharedPeerError::DragInterrupted);
        }
        let current = request.state_id == self.state.inventory_state;
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.state.inventory_clicks
        };
        let key = InventoryClickKey {
            base_state: request.state_id,
            action: InventoryClickAction::Drop { source, count: 0 },
            owned_slots: MAXIMUM_OWNED_INVENTORY_SLOTS as u8,
            slots: *before,
            cursor,
            controlled: None,
        };
        if !current && history.contains(key) {
            return Err(SharedPeerError::Replay);
        }
        if !prediction_matches(&self.profile, request, before, before, cursor)? {
            return Err(SharedPeerError::Prediction);
        }
        let next = self
            .state
            .inventory_state
            .checked_add(1)
            .ok_or(SharedPeerError::CounterOverflow)?;
        let content = snapshot(&self.profile, next, inventory, cursor)?;
        let plan = crate::peer_publication::PacketPlan::voluntary_drop(&content, None, self.limits)
            .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        history.entries[history.length] = Some(InventoryClickEntry {
            key,
            published_state: next,
        });
        history.length += 1;
        Ok(PreparedSharedPeerOutput {
            peer: &mut self.state,
            plan,
            history,
            state: next,
        })
    }
    /// Check closed peer state before preparing any actor mutation.
    pub(crate) fn preflight(
        &self,
        generation: u64,
        request: &InventoryRequest,
    ) -> Result<(), SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        if request.opaque_components {
            return Err(SharedPeerError::Components);
        }
        if request.state_id > self.state.inventory_state {
            return Err(SharedPeerError::FutureState);
        }
        if request.state_id != self.state.inventory_state
            && (!self
                .state
                .inventory_clicks
                .continues(self.state.inventory_state)
                || !self.state.inventory_clicks.knows_base(request.state_id))
        {
            return Err(SharedPeerError::UnknownState);
        }
        if request.state_id != self.state.inventory_state
            && self.state.inventory_clicks.length == MAXIMUM_PIPELINED_INVENTORY_CLICKS
        {
            return Err(SharedPeerError::HistoryFull);
        }
        Ok(())
    }
    pub(crate) fn drag_step(
        &mut self,
        generation: u64,
        request: &InventoryRequest,
        inventory: &Inventory,
        cursor: Option<Stack>,
        inventory_revision: u64,
        tick: u64,
    ) -> Result<SharedDragStep, SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        if request.opaque_components {
            return Err(SharedPeerError::Components);
        }
        if request.state_id > self.state.inventory_state {
            return Err(SharedPeerError::FutureState);
        }
        if request.state_id != self.state.inventory_state
            && (!self
                .state
                .inventory_clicks
                .continues(self.state.inventory_state)
                || !self.state.inventory_clicks.knows_base(request.state_id))
        {
            return Err(SharedPeerError::UnknownState);
        }
        if request.state_id != self.state.inventory_state
            && self.state.inventory_clicks.length == MAXIMUM_PIPELINED_INVENTORY_CLICKS
        {
            return Err(SharedPeerError::HistoryFull);
        }
        let (policy, phase) = match request.button {
            0..=2 => (DistributionPolicy::EvenEach, request.button),
            4..=6 => (DistributionPolicy::OneEach, request.button - 4),
            _ => return Err(SharedPeerError::DragPhase),
        };
        let cursor = cursor.ok_or(SharedPeerError::DragPhase)?;
        let projected = self
            .profile
            .project(Some(cursor))
            .map_err(|_| SharedPeerError::Mapping)?
            .map(|s| PredictedStack {
                item_id: s.item_id,
                count: u32::from(s.count),
                damage_hash: s.damage.map(play_inventory_request::damage_hash),
            });
        let unchanged = request.changed_mask == 0 && request.carried == projected;
        if phase == 0 {
            if self.state.inventory_drag.is_some() || !unchanged {
                return Err(SharedPeerError::DragPhase);
            }
            self.state.inventory_drag = Some(InventoryDrag {
                policy,
                targets: DistributionTargets::EMPTY,
                inventory_revision,
                wire_state: self.state.inventory_state,
                cursor,
                started_tick: tick,
                controlled: None,
            });
            return Ok(SharedDragStep::Collected(0));
        }
        let mut drag = self
            .state
            .inventory_drag
            .ok_or(SharedPeerError::DragPhase)?;
        if drag.policy != policy
            || drag.inventory_revision != inventory_revision
            || drag.wire_state != self.state.inventory_state
            || drag.cursor != cursor
            || tick.saturating_sub(drag.started_tick) > 200
            || drag.controlled.is_some()
        {
            return Err(SharedPeerError::DragInterrupted);
        }
        if phase == 1 {
            if !unchanged {
                return Err(SharedPeerError::Prediction);
            }
            let slot = InventoryLayout::player_custody_slot(request.slot)
                .map_err(|_| SharedPeerError::DragTarget)?;
            if slot >= 36 || inventory.slots().len() != MAXIMUM_OWNED_INVENTORY_SLOTS {
                return Err(SharedPeerError::DragTarget);
            }
            let eligible = inventory.slots()[slot].is_none_or(|s| {
                s.same_item(cursor) && s.count() < s.effective_max_count(inventory.max_count())
            });
            if !eligible || (!drag.targets.contains(slot) && drag.targets.len() >= cursor.count()) {
                return Err(SharedPeerError::DragTarget);
            }
            drag.targets
                .insert(slot)
                .map_err(|_| SharedPeerError::Mapping)?;
            self.state.inventory_drag = Some(drag);
            return Ok(SharedDragStep::Collected(drag.targets.len() as u8));
        }
        if drag.targets.is_empty() {
            return Err(SharedPeerError::DragTarget);
        }
        Ok(SharedDragStep::Finish(InventoryAction::Distribute {
            targets: drag.targets,
            policy,
        }))
    }
    #[cfg(test)]
    pub(crate) fn pop(&mut self) -> Option<EncodedPacket> {
        if self.state.queued == 0 {
            return None;
        }
        let packet = self.state.outbox[0];
        self.state.outbox.copy_within(1..self.state.queued, 0);
        self.state.queued -= 1;
        self.state.outbox[self.state.queued] = crate::peer_publication::EncodedPacket::EMPTY;
        Some(packet)
    }
    pub(crate) fn prepare_close<'a>(
        &'a mut self,
        generation: u64,
        candidate: &Inventory,
        cursor: Option<Stack>,
    ) -> Result<PreparedSharedPeerOutput<'a>, SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        let next = self
            .state
            .inventory_state
            .checked_add(1)
            .ok_or(SharedPeerError::CounterOverflow)?;
        let content = snapshot(&self.profile, next, candidate, cursor)?;
        let plan = crate::peer_publication::PacketPlan::inventory_resync(&content, self.limits)
            .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        let history = *self.state.inventory_clicks;
        Ok(PreparedSharedPeerOutput {
            peer: &mut self.state,
            plan,
            history,
            state: next,
        })
    }
    pub(crate) fn prepare_resync<'a>(
        &'a mut self,
        generation: u64,
        inventory: &Inventory,
        cursor: Option<Stack>,
    ) -> Result<PreparedSharedPeerOutput<'a>, SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        let next = self
            .state
            .inventory_state
            .checked_add(1)
            .ok_or(SharedPeerError::CounterOverflow)?;
        let content = snapshot(&self.profile, next, inventory, cursor)?;
        let plan = crate::peer_publication::PacketPlan::inventory_resync(&content, self.limits)
            .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        Ok(PreparedSharedPeerOutput {
            peer: &mut self.state,
            plan,
            history: InventoryClickHistory::EMPTY,
            state: next,
        })
    }
    pub(crate) fn prepare<'a>(
        &'a mut self,
        generation: u64,
        request: &InventoryRequest,
        action: InventoryAction,
        before: &[Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
        candidate: &Inventory,
        cursor: Option<Stack>,
    ) -> Result<PreparedSharedPeerOutput<'a>, SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        if request.opaque_components {
            return Err(SharedPeerError::Components);
        }
        let current = request.state_id == self.state.inventory_state;
        if request.state_id > self.state.inventory_state {
            return Err(SharedPeerError::FutureState);
        }
        if !current
            && (!self
                .state
                .inventory_clicks
                .continues(self.state.inventory_state)
                || !self.state.inventory_clicks.knows_base(request.state_id))
        {
            return Err(SharedPeerError::UnknownState);
        }
        if !current && self.state.inventory_clicks.length == MAXIMUM_PIPELINED_INVENTORY_CLICKS {
            return Err(SharedPeerError::HistoryFull);
        }
        if candidate.slots().len() != MAXIMUM_OWNED_INVENTORY_SLOTS {
            return Err(SharedPeerError::Mapping);
        }
        let mut after = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        after.copy_from_slice(candidate.slots());
        let key = InventoryClickKey {
            base_state: request.state_id,
            action: InventoryClickAction::Transaction(action),
            owned_slots: MAXIMUM_OWNED_INVENTORY_SLOTS as u8,
            slots: after,
            cursor,
            controlled: None,
        };
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.state.inventory_clicks
        };
        if !current && history.contains(key) {
            return Err(SharedPeerError::Replay);
        }
        if !prediction_matches(&self.profile, request, before, &after, cursor)? {
            return Err(SharedPeerError::Prediction);
        }
        let next = self
            .state
            .inventory_state
            .checked_add(1)
            .ok_or(SharedPeerError::CounterOverflow)?;
        let content = snapshot(&self.profile, next, candidate, cursor)?;
        let plan = crate::peer_publication::PacketPlan::inventory_resync(&content, self.limits)
            .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        history.entries[history.length] = Some(InventoryClickEntry {
            key,
            published_state: next,
        });
        history.length += 1;
        Ok(PreparedSharedPeerOutput {
            peer: &mut self.state,
            plan,
            history,
            state: next,
        })
    }
}

fn snapshot(
    profile: &SharedPeerProfile,
    state_id: i32,
    inventory: &Inventory,
    cursor: Option<Stack>,
) -> Result<ContainerContent, SharedPeerError> {
    if inventory.slots().len() != MAXIMUM_OWNED_INVENTORY_SLOTS {
        return Err(SharedPeerError::Mapping);
    }
    let mut slots = [None; MENU_SLOTS];
    for (i, value) in inventory.slots().iter().copied().enumerate() {
        let menu = InventoryLayout::player_custody_menu_index(i)
            .map_err(|_| SharedPeerError::Mapping)? as usize;
        slots[menu] = profile
            .project(value)
            .map_err(|_| SharedPeerError::Mapping)?;
    }
    Ok(ContainerContent {
        state_id,
        slots,
        carried: profile
            .project(cursor)
            .map_err(|_| SharedPeerError::Mapping)?,
    })
}
fn prediction_matches(
    profile: &SharedPeerProfile,
    request: &InventoryRequest,
    before: &[Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
    after: &[Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
    cursor: Option<Stack>,
) -> Result<bool, SharedPeerError> {
    let predicted = |stack| -> Result<Option<PredictedStack>, SharedPeerError> {
        Ok(profile
            .project(stack)
            .map_err(|_| SharedPeerError::Mapping)?
            .map(|s| PredictedStack {
                item_id: s.item_id,
                count: u32::from(s.count),
                damage_hash: s.damage.map(play_inventory_request::damage_hash),
            }))
    };
    if request.carried != predicted(cursor)? {
        return Ok(false);
    }
    let mut mask = 0u64;
    for (i, (old, new)) in before.iter().zip(after).enumerate() {
        if old != new {
            let menu = InventoryLayout::player_custody_menu_index(i)
                .map_err(|_| SharedPeerError::Mapping)? as usize;
            mask |= 1u64 << menu;
            if request.predicted_slots[menu] != predicted(*new)? {
                return Ok(false);
            }
        }
    }
    Ok(mask == request.changed_mask)
}
