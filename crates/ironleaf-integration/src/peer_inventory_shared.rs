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

/// Exact, bounded initial publication; unused fixed slots never become output.
#[derive(Clone, Copy)]
pub(crate) struct InitialLoadingPackets {
    packets: [EncodedPacket; 3],
    len: usize,
}
impl InitialLoadingPackets {
    pub(crate) fn as_slice(&self) -> &[EncodedPacket] {
        &self.packets[..self.len]
    }
    pub(crate) fn len(&self) -> usize {
        self.len
    }
}

/// This wrapper is distinct from HostPeerProtocol and has no conversion to it.
pub(crate) struct SharedPeerProtocol {
    state: PeerState,
    profile: SharedPeerProfile,
    generation: u64,
    limits: InventoryLimits,
    gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
    visible: VisibleItems,
    output_publication: u64,
    output_head: u8,
    initial_count: usize,
    recovery: Option<SharedRecoveryPeer>,
}
struct SharedRecoveryPeer {
    binding: crate::controlled_menu_binding::ControlledMenuBinding,
    publication: crate::controlled_menu_binding::ControlledMenuPublication,
    wire: crate::peer_publication::MenuWireDeclaration,
    drag: Option<RecoveryDrag>,
}
#[derive(Clone, Copy)]
struct RecoveryDrag {
    identity: ControlledContainerIdentity,
    policy: DistributionPolicy,
    targets: DistributionTargets,
    actor_revision: u64,
    menu_revision: u64,
    wire_state: i32,
    cursor: Stack,
    table: [Option<Stack>; 9],
    started_tick: u64,
}
pub(crate) struct RecoveryPeerInputs<'a> {
    pub profile: SharedPeerProfile,
    pub stored_profile: &'a ironleaf_storage::shared_alpha_record::SurvivalProfile,
    pub player: [u8; 16],
    pub table_owner: Option<[u8; 16]>,
    pub generation: u64,
    pub entity_id: i32,
    pub inventory: &'a Inventory,
    pub cursor: Option<Stack>,
    pub table: &'a [Option<Stack>; 9],
    pub wire: crate::peer_publication::MenuWireDeclaration,
    pub limits: InventoryLimits,
    pub gameplay: ironleaf_java::gameplay::GameplayLimits,
}

pub(crate) struct PreparedSharedPeerOutput<'a> {
    peer: &'a mut PeerState,
    plan: crate::peer_publication::PacketPlan,
    history: InventoryClickHistory,
    state: i32,
}

pub(crate) struct PreparedSharedHarvestOutput<'a> {
    peer: &'a mut PeerState,
    visibility: Option<PreparedVisibility<'a>>,
    plan: crate::peer_publication::PacketPlan,
    inventory_state: Option<i32>,
}
impl PreparedSharedHarvestOutput<'_> {
    pub(crate) fn commit(self) {
        if let Some(visibility) = self.visibility {
            visibility.commit();
        }
        if let Some(state) = self.inventory_state {
            self.peer.inventory_state = state;
            *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
        }
        self.peer.inventory_drag = None;
        let packets = self.plan.packets();
        self.peer.outbox[..packets.len()].copy_from_slice(packets);
        self.peer.queued = packets.len();
    }
}

/// A publication prepared against this peer's actual recovery binding.
/// The model owner must commit its already-staged custody in the same
/// exclusive transaction, before publishing this reserved output.
pub(crate) struct PreparedRecoveryPeerOutput<'a> {
    peer: &'a mut PeerState,
    publication: crate::controlled_menu_binding::PreparedMenuPublication<'a>,
    current: &'a mut crate::controlled_menu_binding::ControlledMenuPublication,
    drag: &'a mut Option<RecoveryDrag>,
    plan: crate::peer_publication::PacketPlan,
    history: InventoryClickHistory,
}
impl PreparedRecoveryPeerOutput<'_> {
    pub(crate) fn commit(self) {
        let published = self.publication.commit();
        *self.current = published;
        *self.drag = None;
        *self.peer.inventory_clicks = self.history;
        self.peer.inventory_state = published.state_id();
        self.peer.inventory_drag = None;
        let packets = self.plan.packets();
        self.peer.outbox[..packets.len()].copy_from_slice(packets);
        self.peer.queued = packets.len();
    }
}

pub(crate) struct RecoveryPublicationInputs<'a> {
    pub generation: u64,
    pub request: &'a InventoryRequest,
    pub action: InventoryAction,
    pub before_inventory: &'a Inventory,
    pub before_cursor: Option<Stack>,
    pub before_table: &'a [Option<Stack>; 9],
    pub after_inventory: &'a Inventory,
    pub after_cursor: Option<Stack>,
    pub after_table: &'a [Option<Stack>; 9],
}
pub(crate) struct RecoveryDragInput<'a> {
    pub request: &'a InventoryRequest,
    pub inventory: &'a Inventory,
    pub cursor: Option<Stack>,
    pub table: &'a [Option<Stack>; 9],
    pub actor_revision: u64,
    pub menu_revision: u64,
    pub tick: u64,
}
#[cfg(all(test, unix))]
pub(crate) struct PreparedSharedSelection<'a> {
    peer: &'a mut PeerState,
    plan: crate::peer_publication::PacketPlan,
}
#[cfg(all(test, unix))]
impl PreparedSharedSelection<'_> {
    pub(crate) fn commit(self) {
        let packets = self.plan.packets();
        self.peer.outbox[..packets.len()].copy_from_slice(packets);
        self.peer.queued = packets.len();
        self.peer.inventory_drag = None;
    }
}

/// Fixed item visibility and packet reservation for one synthetic recipient.
#[cfg(all(test, unix))]
pub(crate) struct SharedDropInitiator<'a> {
    pub(crate) request: &'a InventoryRequest,
    pub(crate) source: ironleaf_sim::inventory::InventorySource,
    pub(crate) count: u32,
    pub(crate) before: &'a [Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
    pub(crate) candidate: &'a Inventory,
    pub(crate) cursor: Option<Stack>,
}
#[must_use = "retain beside the actual model preparation, or drop unchanged"]
pub(crate) struct PreparedSharedDropOutput<'a> {
    peer: &'a mut PeerState,
    visibility: PreparedVisibility<'a>,
    plan: crate::peer_publication::PacketPlan,
    inventory: Option<(InventoryClickHistory, i32)>,
}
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
/// Complete item output and visibility transition for one actual recipient.
/// The model transaction retains every recipient guard until all can commit.
#[must_use = "retain beside the actual model preparation, or drop unchanged"]
pub(crate) struct PreparedSharedItemOutput<'a> {
    peer: &'a mut PeerState,
    visibility: Option<PreparedVisibility<'a>>,
    plan: crate::peer_publication::PacketPlan,
    inventory_state: Option<i32>,
}
impl PreparedSharedItemOutput<'_> {
    pub(crate) fn commit(self) {
        if let Some(visibility) = self.visibility {
            visibility.commit();
        }
        if let Some(state) = self.inventory_state {
            self.peer.inventory_state = state;
            *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
        }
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
    #[cfg(all(test, unix))]
    pub(crate) fn test_set_inventory_payload_limit(&mut self, limit: usize) {
        self.limits.maximum_payload_bytes = limit;
    }
    /// Recovery drag uses this peer's real binding and model witnesses. Table
    /// targets are refused because retained cells are withdrawal-only.
    pub(crate) fn recovery_drag_step(
        &mut self,
        input: RecoveryDragInput<'_>,
    ) -> Result<SharedDragStep, SharedPeerError> {
        if !self.recovery_blocked()?
            || input.inventory.slots().len() != MAXIMUM_OWNED_INVENTORY_SLOTS
        {
            return Err(SharedPeerError::Mapping);
        }
        let (policy, phase) = match input.request.button {
            0..=2 => (DistributionPolicy::EvenEach, input.request.button),
            4..=6 => (DistributionPolicy::OneEach, input.request.button - 4),
            _ => return Err(SharedPeerError::DragPhase),
        };
        let cursor = input.cursor.ok_or(SharedPeerError::DragPhase)?;
        let projected = self
            .profile
            .project(Some(cursor))
            .map_err(|_| SharedPeerError::Mapping)?
            .map(|stack| PredictedStack {
                item_id: stack.item_id,
                count: u32::from(stack.count),
                damage_hash: stack.damage.map(play_inventory_request::damage_hash),
            });
        let unchanged = input.request.changed_mask == 0 && input.request.carried == projected;
        let recovery = self.recovery.as_mut().ok_or(SharedPeerError::Mapping)?;
        let identity = recovery.publication.identity();
        if phase == 0 {
            if recovery.drag.is_some() || !unchanged {
                return Err(SharedPeerError::DragPhase);
            }
            recovery.drag = Some(RecoveryDrag {
                identity,
                policy,
                targets: DistributionTargets::EMPTY,
                actor_revision: input.actor_revision,
                menu_revision: input.menu_revision,
                wire_state: self.state.inventory_state,
                cursor,
                table: *input.table,
                started_tick: input.tick,
            });
            return Ok(SharedDragStep::Collected(0));
        }
        let mut drag = recovery.drag.ok_or(SharedPeerError::DragPhase)?;
        if drag.identity != identity
            || drag.policy != policy
            || drag.actor_revision != input.actor_revision
            || drag.menu_revision != input.menu_revision
            || drag.wire_state != self.state.inventory_state
            || drag.cursor != cursor
            || drag.table != *input.table
            || input.tick < drag.started_tick
            || input.tick - drag.started_tick > 200
        {
            return Err(SharedPeerError::DragInterrupted);
        }
        if phase == 1 {
            if !unchanged {
                return Err(SharedPeerError::Prediction);
            }
            let slot = match input.request.slot {
                10..=36 => (input.request.slot - 1) as usize,
                37..=45 => (input.request.slot - 37) as usize,
                _ => return Err(SharedPeerError::DragTarget),
            };
            let eligible = input.inventory.slots()[slot].is_none_or(|stack| {
                stack.same_item(cursor)
                    && stack.count() < stack.effective_max_count(input.inventory.max_count())
            });
            if !eligible || (!drag.targets.contains(slot) && drag.targets.len() >= cursor.count()) {
                return Err(SharedPeerError::DragTarget);
            }
            drag.targets
                .insert(slot)
                .map_err(|_| SharedPeerError::Mapping)?;
            recovery.drag = Some(drag);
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
    pub(crate) fn prepare_recovery_resync<'a>(
        &'a mut self,
        generation: u64,
        inventory: &Inventory,
        cursor: Option<Stack>,
        table: &[Option<Stack>; 9],
    ) -> Result<PreparedRecoveryPeerOutput<'a>, SharedPeerError> {
        self.preflight_close(generation)?;
        if !self.recovery_blocked()? {
            return Err(SharedPeerError::Mapping);
        }
        let recovery = self.recovery.as_mut().ok_or(SharedPeerError::Mapping)?;
        let publication = recovery
            .binding
            .prepare_publication(recovery.publication)
            .map_err(|_| SharedPeerError::Mapping)?;
        let next = publication.publication();
        let content = crate::shared_recovery_projection::recovery_content(
            &self.profile,
            next,
            inventory,
            cursor,
            table,
        )
        .map_err(|_| SharedPeerError::Mapping)?;
        let plan = crate::peer_publication::PacketPlan::controlled_resync(&content, self.limits)
            .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        Ok(PreparedRecoveryPeerOutput {
            peer: &mut self.state,
            publication,
            current: &mut recovery.publication,
            drag: &mut recovery.drag,
            plan,
            history: InventoryClickHistory::EMPTY,
        })
    }
    pub(crate) fn prepare_recovery_close<'a>(
        &'a mut self,
        generation: u64,
        inventory: &Inventory,
        cursor: Option<Stack>,
    ) -> Result<PreparedRecoveryPeerOutput<'a>, SharedPeerError> {
        self.preflight_close(generation)?;
        if !self.recovery_blocked()? {
            return Err(SharedPeerError::Mapping);
        }
        let recovery = self.recovery.as_mut().ok_or(SharedPeerError::Mapping)?;
        let stamp = recovery.publication;
        let publication = recovery
            .binding
            .prepare_close_recovery(stamp)
            .map_err(|_| SharedPeerError::Mapping)?;
        let next = publication.publication();
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: next.container_id(),
            content: snapshot(&self.profile, next.state_id(), inventory, cursor)?,
        };
        let plan = crate::peer_publication::PacketPlan::menu_close(
            recovery.wire,
            Some(stamp.container_id()),
            &content,
            self.limits,
        )
        .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        Ok(PreparedRecoveryPeerOutput {
            peer: &mut self.state,
            publication,
            current: &mut recovery.publication,
            drag: &mut recovery.drag,
            plan,
            history: InventoryClickHistory::EMPTY,
        })
    }
    pub(crate) fn prepare_recovery_publication<'a>(
        &'a mut self,
        input: RecoveryPublicationInputs<'_>,
    ) -> Result<PreparedRecoveryPeerOutput<'a>, SharedPeerError> {
        self.preflight(input.generation, input.request)?;
        if self.state.inventory_drag.is_some() || !self.recovery_blocked()? {
            return Err(SharedPeerError::DragInterrupted);
        }
        let recovery = self.recovery.as_mut().ok_or(SharedPeerError::Mapping)?;
        let stamp = recovery.publication;
        if recovery.drag.is_some() && !matches!(input.action, InventoryAction::Distribute { .. }) {
            return Err(SharedPeerError::DragInterrupted);
        }
        let before = crate::shared_recovery_projection::recovery_content(
            &self.profile,
            stamp,
            input.before_inventory,
            input.before_cursor,
            input.before_table,
        )
        .map_err(|_| SharedPeerError::Mapping)?;
        let after = crate::shared_recovery_projection::recovery_content(
            &self.profile,
            stamp,
            input.after_inventory,
            input.after_cursor,
            input.after_table,
        )
        .map_err(|_| SharedPeerError::Mapping)?;
        if input.after_inventory.slots().len() != MAXIMUM_OWNED_INVENTORY_SLOTS {
            return Err(SharedPeerError::Mapping);
        }
        let mut slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        slots.copy_from_slice(input.after_inventory.slots());
        let key = InventoryClickKey {
            base_state: input.request.state_id,
            action: InventoryClickAction::Controlled(ControlledAction::Inventory(input.action)),
            owned_slots: 41,
            slots,
            cursor: input.after_cursor,
            controlled: Some(ControlledClickIdentity {
                identity: stamp.identity(),
                table: *input.after_table,
                result: None,
            }),
        };
        let current = input.request.state_id == self.state.inventory_state;
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.state.inventory_clicks
        };
        if !current && history.contains(key) {
            return Err(SharedPeerError::Replay);
        }
        let predicted = |stack: Option<ironleaf_java::gameplay_inventory::InventoryStack>| {
            stack.map(|stack| PredictedStack {
                item_id: stack.item_id,
                count: u32::from(stack.count),
                damage_hash: stack.damage.map(play_inventory_request::damage_hash),
            })
        };
        let mut mask = 0u64;
        let mut matches = input.request.carried == predicted(after.content.carried);
        for (index, (old, new)) in before
            .content
            .slots
            .iter()
            .zip(&after.content.slots)
            .enumerate()
        {
            if old != new {
                mask |= 1u64 << index;
                matches &= input.request.predicted_slots[index] == predicted(*new);
            }
        }
        if !matches || input.request.changed_mask != mask {
            return Err(SharedPeerError::Prediction);
        }
        let publication = recovery
            .binding
            .prepare_publication(stamp)
            .map_err(|_| SharedPeerError::Mapping)?;
        let next = publication.publication();
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: next.container_id(),
            content: ContainerContent {
                state_id: next.state_id(),
                ..after.content
            },
        };
        let plan = crate::peer_publication::PacketPlan::controlled_resync(&content, self.limits)
            .map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        history.entries[history.length] = Some(InventoryClickEntry {
            key,
            published_state: next.state_id(),
        });
        history.length += 1;
        Ok(PreparedRecoveryPeerOutput {
            peer: &mut self.state,
            publication,
            current: &mut recovery.publication,
            drag: &mut recovery.drag,
            plan,
            history,
        })
    }
    #[cfg(all(test, unix))]
    pub(crate) fn test_set_output_publication(&mut self, publication: u64) {
        self.output_publication = publication;
    }
    #[cfg(all(test, unix))]
    pub(crate) fn test_set_generation(&mut self, generation: u64) {
        self.generation = generation;
    }
    // True only while the exact two- or three-packet initial publication is untouched.
    pub(crate) fn initial_loading_pending(&self) -> bool {
        self.output_publication == 0
            && self.output_head == 0
            && (2..=3).contains(&self.initial_count)
            && self.state.queued == self.initial_count
    }

    pub(crate) fn initial_loading_packets(&self) -> Option<InitialLoadingPackets> {
        if !self.initial_loading_pending() {
            return None;
        }
        let mut packets = [EncodedPacket::EMPTY; 3];
        packets[..self.initial_count].copy_from_slice(&self.state.outbox[..self.initial_count]);
        Some(InitialLoadingPackets {
            packets,
            len: self.initial_count,
        })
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
    #[cfg(all(test, unix))]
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
            initial_count: packets.len(),
            recovery: None,
            limits,
            gameplay_limits: gameplay,
            visible: VisibleItems::new(entity_id),
        })
    }
    pub(crate) fn new_recovery_declared(
        input: RecoveryPeerInputs<'_>,
    ) -> Result<Self, SharedPeerError> {
        if input.generation == 0 {
            return Err(SharedPeerError::StaleGeneration);
        }
        let prepared = crate::shared_recovery_projection::prepare_shared_recovery(
            crate::shared_recovery_projection::RecoveryInputs {
                profile: &input.profile,
                stored_profile: input.stored_profile,
                player: input.player,
                table_owner: input.table_owner,
                inventory: input.inventory,
                cursor: input.cursor,
                table: input.table,
                wire: input.wire,
                inventory_limits: input.limits,
                gameplay_limits: input.gameplay,
            },
        )
        .map_err(|_| SharedPeerError::Mapping)?;
        let history = InventoryClickHistoryOwner::try_new()
            .map_err(|_| SharedPeerError::Publication(HostPublicationError::AllocationCapacity))?;
        let mut state = PeerState {
            inventory_state: prepared.publication.state_id(),
            inventory_clicks: history,
            inventory_drag: None,
            outbox: [crate::peer_publication::EncodedPacket::EMPTY; 8],
            queued: 0,
            last_refusal: None,
            last_refusal_request: None,
            refusals: 0,
        };
        let packets = prepared.plan.packets();
        state.outbox[..packets.len()].copy_from_slice(packets);
        state.queued = packets.len();
        Ok(Self {
            state,
            profile: input.profile,
            generation: input.generation,
            limits: input.limits,
            gameplay_limits: input.gameplay,
            visible: VisibleItems::new(input.entity_id),
            output_publication: 0,
            output_head: 0,
            initial_count: packets.len(),
            recovery: Some(SharedRecoveryPeer {
                binding: prepared.binding,
                publication: prepared.publication,
                wire: input.wire,
                drag: None,
            }),
        })
    }
    /// Decode incoming bytes against this peer's actual live Recovery binding.
    pub(crate) fn decode_recovery_click(
        &self,
        payload: &[u8],
    ) -> Result<InventoryRequest, SharedPeerError> {
        if !self.recovery_blocked()? {
            return Err(SharedPeerError::Mapping);
        }
        let recovery = self.recovery.as_ref().ok_or(SharedPeerError::Mapping)?;
        ironleaf_java::play_inventory_request::decode_for_container(
            payload,
            recovery.publication.container_id(),
        )
        .map_err(|_| SharedPeerError::Mapping)
    }
    /// A close for another connection or previous container is never accepted.
    pub(crate) fn check_recovery_close(&self, payload: &[u8]) -> Result<(), SharedPeerError> {
        if !self.recovery_blocked()? {
            return Err(SharedPeerError::Mapping);
        }
        let recovery = self.recovery.as_ref().ok_or(SharedPeerError::Mapping)?;
        let close = ironleaf_java::menu_lifecycle::decode_close_container(
            payload,
            ironleaf_java::menu_lifecycle::MenuLifecycleLimits {
                maximum_payload_bytes: 512,
            },
        )
        .map_err(|_| SharedPeerError::Mapping)?;
        if close.container_id != recovery.publication.container_id() {
            return Err(SharedPeerError::Mapping);
        }
        Ok(())
    }
    pub(crate) fn recovery_blocked(&self) -> Result<bool, SharedPeerError> {
        let Some(recovery) = &self.recovery else {
            return Ok(false);
        };
        let actual = recovery
            .binding
            .current()
            .map_err(|_| SharedPeerError::Mapping)?;
        if actual != recovery.publication || recovery.wire.close_serverbound() < 0 {
            return Err(SharedPeerError::Mapping);
        }
        match actual.kind() {
            crate::survival_projection::ControlledMenuKind::Recovery
                if actual.state_id() == self.state.inventory_state =>
            {
                Ok(true)
            }
            crate::survival_projection::ControlledMenuKind::Player => Ok(false),
            _ => Err(SharedPeerError::Mapping),
        }
    }
    pub(crate) fn loading_wire_items(&self) -> [i32; 7] {
        self.profile.wire_items()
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
    #[cfg(all(test, unix))]
    pub(crate) fn output_pending(&self) -> bool {
        self.state.queued != 0
    }
    pub(crate) fn drag_active(&self) -> bool {
        self.state.inventory_drag.is_some()
    }
    pub(crate) fn publication_limits(
        &self,
    ) -> (InventoryLimits, ironleaf_java::gameplay::GameplayLimits) {
        (self.limits, self.gameplay_limits)
    }
    /// Typed actual-peer inventory projection plus already validated block data.
    /// The next inventory state/history and all bytes are staged before commit.
    pub(crate) fn prepare_shared_placement<'a>(
        &'a mut self,
        generation: u64,
        inventory: &Inventory,
        cursor: Option<Stack>,
        hit: Option<crate::peer_publication::BlockProjection>,
        placed: crate::peer_publication::BlockProjection,
        correction: Option<crate::peer_publication::CorrectionProjection>,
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
        let plan = crate::peer_publication::PacketPlan::placement_success(
            hit,
            Some(placed),
            &crate::peer_publication::PlacementInventory::Content(&content),
            self.gameplay_limits,
            self.limits,
        )
        .and_then(|plan| plan.with_correction(correction))
        .map_err(|error| SharedPeerError::Publication(HostPublicationError::Plan(error)))?;
        Ok(PreparedSharedPeerOutput {
            peer: &mut self.state,
            plan,
            history: InventoryClickHistory::EMPTY,
            state: next,
        })
    }
    pub(crate) fn prepare_shared_harvest<'a>(
        &'a mut self,
        generation: u64,
        block: crate::peer_publication::BlockProjection,
        inventory: Option<(&Inventory, Option<Stack>)>,
        drop: Option<ironleaf_sim::ground_items::GroundItem>,
        correction: Option<crate::peer_publication::CorrectionProjection>,
    ) -> Result<PreparedSharedHarvestOutput<'a>, SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        let spawn = drop
            .map(|item| {
                let (id, uuid) = self
                    .visible
                    .identity(item.id)
                    .map_err(|_| SharedPeerError::Mapping)?;
                let stack = self
                    .profile
                    .project(Some(item.stack))
                    .map_err(|_| SharedPeerError::Mapping)?
                    .ok_or(SharedPeerError::Mapping)?;
                Ok::<_, SharedPeerError>(crate::peer_publication::SpawnProjection {
                    id,
                    uuid,
                    position: [
                        f64::from(item.position.x) + 0.5,
                        f64::from(item.position.y) + 0.25,
                        f64::from(item.position.z) + 0.5,
                    ],
                    stack,
                })
            })
            .transpose()?;
        let (plan, inventory_state) = if let Some((inventory, cursor)) = inventory {
            let next = self
                .state
                .inventory_state
                .checked_add(1)
                .ok_or(SharedPeerError::CounterOverflow)?;
            let content = snapshot(&self.profile, next, inventory, cursor)?;
            (
                crate::peer_publication::PacketPlan::harvest(
                    block,
                    Some(&content),
                    spawn,
                    self.gameplay_limits,
                    self.limits,
                ),
                Some(next),
            )
        } else {
            (
                crate::peer_publication::PacketPlan::observed_harvest(
                    block,
                    spawn,
                    self.gameplay_limits,
                ),
                None,
            )
        };
        let plan = plan
            .and_then(|plan| plan.with_correction(correction))
            .map_err(|error| SharedPeerError::Publication(HostPublicationError::Plan(error)))?;
        let visibility = drop
            .map(|item| {
                self.visible
                    .prepare_insert(item.id)
                    .map_err(|_| SharedPeerError::Mapping)
            })
            .transpose()?;
        Ok(PreparedSharedHarvestOutput {
            peer: &mut self.state,
            visibility,
            plan,
            inventory_state,
        })
    }
    /// Only an already validated actual shared-owner transaction may supply
    /// this internal bounded plan. No frames/receipt/readiness cross this seam.
    pub(crate) fn prepare_shared_publication(
        &mut self,
        generation: u64,
        plan: crate::peer_publication::PacketPlan,
    ) -> Result<PreparedHostPublication<'_>, SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        self.state.reserve(plan).map_err(|_| SharedPeerError::Busy)
    }
    pub(crate) fn player_entity(&self) -> i32 {
        self.visible.player_entity()
    }
    /// Read-only scheduling against this actual peer association. A positive
    /// answer means a complete spawn plan was already committed to its queue.
    pub(crate) fn item_visible(&self, generation: u64, id: u64) -> Result<bool, SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        self.visible
            .identity(id)
            .map_err(|_| SharedPeerError::Mapping)?;
        Ok(self.visible.contains(id))
    }

    pub(crate) fn prepare_shared_selected_drop<'a>(
        &'a mut self,
        generation: u64,
        preview: &crate::shared_alpha_owner::SharedDropPreview<'_>,
    ) -> Result<PreparedSharedDropOutput<'a>, SharedPeerError> {
        self.prepare_item_output(generation)?;
        if self.recovery_blocked()?
            || preview.collector_entity() != self.player_entity()
            || !preview
                .resident_entities()
                .contains(&preview.collector_entity())
        {
            return Err(SharedPeerError::Mapping);
        }
        self.prepare_spawn_output(
            preview.item(),
            preview.resident_entities(),
            Some((preview.inventory(), preview.cursor())),
        )
    }

    pub(crate) fn prepare_shared_observed_drop<'a>(
        &'a mut self,
        generation: u64,
        preview: &crate::shared_alpha_owner::SharedDropPreview<'_>,
    ) -> Result<PreparedSharedDropOutput<'a>, SharedPeerError> {
        self.prepare_item_output(generation)?;
        if preview.collector_entity() == self.player_entity()
            || !preview
                .resident_entities()
                .contains(&preview.collector_entity())
        {
            return Err(SharedPeerError::Mapping);
        }
        self.prepare_spawn_output(preview.item(), preview.resident_entities(), None)
    }

    /// Earned-step catchup reads one actual retained entry. No constructor or
    /// scheduler read can insert visibility without this owned output guard.
    pub(crate) fn prepare_shared_ground_visibility<'a>(
        &'a mut self,
        generation: u64,
        preview: &crate::shared_alpha_owner::SharedGroundVisibilityPreview<'_>,
        index: usize,
    ) -> Result<PreparedSharedDropOutput<'a>, SharedPeerError> {
        self.prepare_item_output(generation)?;
        let item = preview
            .items()
            .get(index)
            .copied()
            .ok_or(SharedPeerError::Mapping)?;
        self.prepare_spawn_output(item, preview.resident_entities(), None)
    }

    pub(crate) fn prepare_shared_pickup_collector<'a>(
        &'a mut self,
        generation: u64,
        preview: &crate::shared_alpha_owner::SharedPickupPreview<'_>,
    ) -> Result<PreparedSharedItemOutput<'a>, SharedPeerError> {
        self.prepare_item_output(generation)?;
        if self.recovery_blocked()? || preview.collector_entity() != self.player_entity() {
            return Err(SharedPeerError::Mapping);
        }
        self.prepare_pickup_output(
            preview.report(),
            preview.collector_entity(),
            preview.resident_entities(),
            Some((preview.inventory(), preview.cursor())),
        )
    }

    pub(crate) fn prepare_shared_pickup_observer<'a>(
        &'a mut self,
        generation: u64,
        preview: &crate::shared_alpha_owner::SharedPickupPreview<'_>,
    ) -> Result<PreparedSharedItemOutput<'a>, SharedPeerError> {
        self.prepare_item_output(generation)?;
        if preview.collector_entity() == self.player_entity() {
            return Err(SharedPeerError::Mapping);
        }
        // Deliberately no inventory/cursor projection on the observer branch.
        self.prepare_pickup_output(
            preview.report(),
            preview.collector_entity(),
            preview.resident_entities(),
            None,
        )
    }

    fn prepare_item_output(&self, generation: u64) -> Result<(), SharedPeerError> {
        if generation != self.generation {
            return Err(SharedPeerError::StaleGeneration);
        }
        if self.state.queued != 0 {
            return Err(SharedPeerError::Busy);
        }
        self.output_position()
            .ok_or(SharedPeerError::CounterOverflow)?;
        Ok(())
    }

    fn project_item_spawn(
        &self,
        item: ironleaf_sim::ground_items::GroundItem,
        resident_entities: &[i32],
    ) -> Result<crate::peer_publication::SpawnProjection, SharedPeerError> {
        let (id, uuid) = self
            .visible
            .identity(item.id)
            .map_err(|_| SharedPeerError::Mapping)?;
        if resident_entities.contains(&id) {
            return Err(SharedPeerError::Mapping);
        }
        let stack = self
            .profile
            .project(Some(item.stack))
            .map_err(|_| SharedPeerError::Mapping)?
            .ok_or(SharedPeerError::Mapping)?;
        Ok(crate::peer_publication::SpawnProjection {
            id,
            uuid,
            position: [
                f64::from(item.position.x) + 0.5,
                f64::from(item.position.y) + 0.25,
                f64::from(item.position.z) + 0.5,
            ],
            stack,
        })
    }

    /// Internal encoding shared by the typed actual drop and catchup routes.
    fn prepare_spawn_output<'a>(
        &'a mut self,
        item: ironleaf_sim::ground_items::GroundItem,
        resident_entities: &[i32],
        inventory: Option<(&Inventory, Option<Stack>)>,
    ) -> Result<PreparedSharedDropOutput<'a>, SharedPeerError> {
        self.prepare_item_output(self.generation)?;
        let spawn = self.project_item_spawn(item, resident_entities)?;
        let (plan, inventory) = if let Some((inventory, cursor)) = inventory {
            let next = self
                .state
                .inventory_state
                .checked_add(1)
                .ok_or(SharedPeerError::CounterOverflow)?;
            let content = snapshot(&self.profile, next, inventory, cursor)?;
            (
                crate::peer_publication::PacketPlan::voluntary_drop(
                    &content,
                    Some(spawn),
                    self.limits,
                ),
                Some((InventoryClickHistory::EMPTY, next)),
            )
        } else {
            (
                crate::peer_publication::PacketPlan::spawn_item(
                    spawn.id,
                    spawn.uuid,
                    spawn.position,
                    spawn.stack,
                ),
                None,
            )
        };
        let plan = plan.map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        if plan.packets().len() > self.state.outbox.len() {
            return Err(SharedPeerError::Mapping);
        }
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

    fn prepare_pickup_output<'a>(
        &'a mut self,
        report: crate::ground_pickup::PickupReport,
        collector: i32,
        resident_entities: &[i32],
        inventory: Option<(&Inventory, Option<Stack>)>,
    ) -> Result<PreparedSharedItemOutput<'a>, SharedPeerError> {
        self.prepare_item_output(self.generation)?;
        let (id, _) = self
            .visible
            .identity(report.before.id)
            .map_err(|_| SharedPeerError::Mapping)?;
        if !self.visible.contains(report.before.id)
            || resident_entities.contains(&id)
            || !resident_entities.contains(&collector)
            || report.removed.count() == 0
        {
            return Err(SharedPeerError::Mapping);
        }
        let ground = if let Some(after) = report.after {
            if after.id != report.before.id {
                return Err(SharedPeerError::Mapping);
            }
            let stack = self
                .profile
                .project(Some(after.stack))
                .map_err(|_| SharedPeerError::Mapping)?
                .ok_or(SharedPeerError::Mapping)?;
            crate::peer_publication::PickupGround::Remaining { id, stack }
        } else {
            crate::peer_publication::PickupGround::Collected {
                id,
                collector,
                amount: u8::try_from(report.removed.count())
                    .map_err(|_| SharedPeerError::Mapping)?,
            }
        };
        let (plan, inventory_state) = if let Some((inventory, cursor)) = inventory {
            let next = self
                .state
                .inventory_state
                .checked_add(1)
                .ok_or(SharedPeerError::CounterOverflow)?;
            let content = snapshot(&self.profile, next, inventory, cursor)?;
            (
                crate::peer_publication::PacketPlan::pickup(&content, ground, self.limits),
                Some(next),
            )
        } else {
            (
                crate::peer_publication::PacketPlan::observed_pickup(ground),
                None,
            )
        };
        let plan = plan.map_err(|e| SharedPeerError::Publication(HostPublicationError::Plan(e)))?;
        if plan.packets().len() > self.state.outbox.len() {
            return Err(SharedPeerError::Mapping);
        }
        let visibility = if report.after.is_none() {
            Some(
                self.visible
                    .prepare_remove(report.before.id)
                    .map_err(|_| SharedPeerError::Mapping)?,
            )
        } else {
            None
        };
        Ok(PreparedSharedItemOutput {
            peer: &mut self.state,
            visibility,
            plan,
            inventory_state,
        })
    }
    #[cfg(all(test, unix))]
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
    #[cfg(all(test, unix))]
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
    #[cfg(all(test, unix))]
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
    #[cfg(all(test, unix))]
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

#[cfg(test)]
#[path = "shared_item_publication_tests.rs"]
mod item_publication_tests;
