//! Shared semantic inventory declarations; source migration in progress.
#[path = "peer_inventory_controlled.rs"]
mod controlled;
#[path = "peer_inventory_drop.rs"]
mod drop;
#[path = "peer_inventory_shared.rs"]
mod shared;
#[cfg(all(test, unix))]
pub(crate) use shared::SharedDropInitiator;
pub(crate) use shared::{
    InitialLoadingPackets, PreparedSharedDropOutput, PreparedSharedHarvestOutput,
    PreparedSharedItemOutput, PreparedSharedPeerOutput, RecoveryDragInput, RecoveryPeerInputs,
    RecoveryPublicationInputs, SharedDragStep, SharedPeerError, SharedPeerProtocol,
};
#[cfg(test)]
#[path = "peer_inventory_history_tests.rs"]
mod history_tests;
use crate::controlled_menu_binding::ControlledContainerIdentity;
use crate::fractional_survival::{ControlledAction, ControlledRequest};
pub use crate::peer_publication::{
    BlockProjection, EncodedPacket, GroundDelta, MenuWireDeclaration, PickupGround,
    PlacementInventory, PlanError as PeerPlanError, RecoveryOpen, SpawnProjection,
};
pub use controlled::{
    ControlledPeerContext, ControlledPeerError, ControlledPeerInput, ControlledPeerTransition,
};
pub use drop::{DropPostEffect, DropTransition, PreparedVisibility, VisibilityError, VisibleItems};
use ironleaf_model::BlockState;
use ironleaf_sim::inventory::{
    DistributionPolicy, DistributionTargets, InventoryAction, InventorySource, ItemId, Stack,
};

const MAXIMUM_PIPELINED_INVENTORY_CLICKS: usize = 16;
const MAXIMUM_OWNED_INVENTORY_SLOTS: usize = 41;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryRefusal {
    DeferredClose,
    RecoveryPolicy,
    UnsupportedSlot,
    UnsupportedMode,
    UnsupportedComponents,
    FutureState,
    UnknownOrExpiredState,
    Replay,
    PredictionMismatch,
    HistoryExhausted,
    DragPhase,
    DragInterrupted,
    DragTarget,
    DropUnavailable,
}
impl InventoryRefusal {
    pub fn label(self) -> &'static str {
        match self {
            Self::DeferredClose => "deferred-close",
            Self::RecoveryPolicy => "recovery-policy",
            Self::UnsupportedSlot => "unsupported-slot",
            Self::UnsupportedMode => "unsupported-mode",
            Self::UnsupportedComponents => "unsupported-components",
            Self::FutureState => "future-state",
            Self::UnknownOrExpiredState => "unknown-or-expired-state",
            Self::Replay => "replay",
            Self::PredictionMismatch => "prediction-mismatch",
            Self::HistoryExhausted => "history-exhausted",
            Self::DragPhase => "drag-phase",
            Self::DragInterrupted => "drag-interrupted",
            Self::DragTarget => "drag-target",
            Self::DropUnavailable => "drop-unavailable",
        }
    }
}

/// Bounded gesture metadata only: no item identity, contents, hashes or peer data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryRefusalRequest {
    pub mode: u8,
    pub button: i8,
    pub slot: i16,
    pub changed_slots: u8,
    pub state_relation: InventoryStateRelation,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryStateRelation {
    Older,
    Current,
    Future,
}
impl InventoryStateRelation {
    pub fn label(self) -> &'static str {
        match self {
            Self::Older => "older",
            Self::Current => "current",
            Self::Future => "future",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GameplayMapping {
    pub default_state: BlockState,
    pub fill_state: BlockState,
    pub default_id: i32,
    pub fill_id: i32,
    pub item: ItemId,
    pub item_id: i32,
}
/// Explicit single-tool projection. Opaque model identity stays separate from
/// qualified client registry IDs and item-default durability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolProjection {
    pub item: ItemId,
    pub item_id: i32,
    pub durability: u32,
}
impl ToolProjection {
    /// Finite 26.3 item identity, including eager colour/copper collection
    /// registrations. A declaration's ordinal is not its wire registry ID.
    pub const STONE_PICKAXE_26_3_ITEM_ID: i32 = 1037;
}

/// Full server-derived semantic identity, with no hash collision ambiguity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InventoryClickAction {
    Transaction(InventoryAction),
    Controlled(ControlledAction),
    Drop { source: InventorySource, count: u32 },
    Region { slot: i16, mode: u8, button: i8 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InventoryClickKey {
    base_state: i32,
    action: InventoryClickAction,
    owned_slots: u8,
    slots: [Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
    cursor: Option<Stack>,
    controlled: Option<ControlledClickIdentity>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ControlledClickIdentity {
    identity: ControlledContainerIdentity,
    table: [Option<Stack>; 9],
    result: Option<Stack>,
}
#[derive(Debug, Clone, Copy)]
struct InventoryClickEntry {
    key: InventoryClickKey,
    published_state: i32,
}
#[derive(Debug, Clone, Copy)]
struct InventoryClickHistory {
    entries: [Option<InventoryClickEntry>; MAXIMUM_PIPELINED_INVENTORY_CLICKS],
    length: usize,
}
impl InventoryClickHistory {
    const EMPTY: Self = Self {
        entries: [None; MAXIMUM_PIPELINED_INVENTORY_CLICKS],
        length: 0,
    };
    fn continues(&self, state: i32) -> bool {
        self.length != 0
            && self.entries[self.length - 1].is_some_and(|entry| entry.published_state == state)
    }
    fn knows_base(&self, state: i32) -> bool {
        self.entries[..self.length]
            .iter()
            .flatten()
            .any(|entry| entry.key.base_state == state || entry.published_state == state)
    }
    fn contains(&self, key: InventoryClickKey) -> bool {
        self.entries[..self.length]
            .iter()
            .flatten()
            .any(|entry| entry.key == key)
    }
}
/// One complete bounded replay history, allocated once before controller
/// publication. The Vec always has exactly one element; only the existing Copy
/// history is staged per action. No transaction allocates or replaces this owner.
struct InventoryClickHistoryOwner {
    stored: Vec<InventoryClickHistory>,
}
impl InventoryClickHistoryOwner {
    fn try_new() -> Result<Self, PeerStateError> {
        Self::try_with_reservation(1)
    }
    // Production requests exactly one element. The private test supplies an
    // impossible reservation to exercise the allocator's fallible error path.
    fn try_with_reservation(reservation: usize) -> Result<Self, PeerStateError> {
        let mut stored = Vec::new();
        stored
            .try_reserve_exact(reservation.max(1))
            .map_err(|_| PeerStateError::AllocationCapacity)?;
        stored.push(InventoryClickHistory::EMPTY);
        Ok(Self { stored })
    }
}
impl std::ops::Deref for InventoryClickHistoryOwner {
    type Target = InventoryClickHistory;
    fn deref(&self) -> &Self::Target {
        &self.stored[0]
    }
}
impl std::ops::DerefMut for InventoryClickHistoryOwner {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.stored[0]
    }
}
impl std::fmt::Debug for InventoryClickHistoryOwner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.stored[0], f)
    }
}

// Keep all 16 complete semantic entries, including typed wear in each of 41 slots.
// No hashing, eviction or weakened replay identity substitutes for this bound.
// The explicit authored value-width budget grows from10 to20KiB; no queue count
// or process/resource limit changes. This is not an allocator/stack peak bound.
const _: () = assert!(core::mem::size_of::<InventoryClickHistory>() <= 20_480);

/// Intent only. The cursor and every item remain in existing inventory custody
/// until the final server-derived transaction and its output are prepared.
#[derive(Debug, Clone, Copy)]
struct InventoryDrag {
    policy: DistributionPolicy,
    targets: DistributionTargets,
    inventory_revision: u64,
    wire_state: i32,
    cursor: Stack,
    started_tick: u64,
    controlled: Option<(ControlledRequest, ControlledContainerIdentity)>,
}

// Intent grows by one small token, never by the complete replay history.
const _: () = assert!(core::mem::size_of::<InventoryDrag>() <= 256);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PeerStateError {
    AllocationCapacity,
    OutputPending,
}

/// Sole storage planned for each peer. The shared wrapper is never convertible
/// to a host wrapper and no mutable state or raw plan escapes this module.
#[derive(Debug)]
struct PeerState {
    inventory_state: i32,
    inventory_clicks: InventoryClickHistoryOwner,
    inventory_drag: Option<InventoryDrag>,
    outbox: [crate::peer_publication::EncodedPacket; 8],
    queued: usize,
    last_refusal: Option<InventoryRefusal>,
    last_refusal_request: Option<InventoryRefusalRequest>,
    refusals: u16,
}

/// Existing trusted-host route only. It confers no session or authentication authority.
#[derive(Debug)]
pub struct HostPeerProtocol {
    state: PeerState,
    overflow: Vec<crate::peer_publication::EncodedPacket>,
}

/// Owns only the fallibly allocated history before source projection. It has
/// no outbox, publication, mutable peer or raw-packet access.
pub struct HostPeerInitialization {
    history: InventoryClickHistoryOwner,
    recovery: Option<RecoveryOpen>,
}
impl HostPeerInitialization {
    pub fn reserve(recovery: Option<RecoveryOpen>) -> Result<Self, HostPublicationError> {
        let history = InventoryClickHistoryOwner::try_new()
            .map_err(|_| HostPublicationError::AllocationCapacity)?;
        Ok(Self { history, recovery })
    }

    fn complete(self, state: i32, plan: crate::peer_publication::PacketPlan) -> HostPeerProtocol {
        let mut peer = PeerState {
            inventory_state: state,
            inventory_clicks: self.history,
            inventory_drag: None,
            outbox: [crate::peer_publication::EncodedPacket::EMPTY; 8],
            queued: 0,
            last_refusal: None,
            last_refusal_request: None,
            refusals: 0,
        };
        let packets = plan.packets();
        peer.outbox[..packets.len()].copy_from_slice(packets);
        peer.queued = packets.len();
        HostPeerProtocol {
            state: peer,
            overflow: Vec::new(),
        }
    }

    pub fn initial_legacy(
        self,
        mapping: GameplayMapping,
        tool: Option<ToolProjection>,
        inventory: &ironleaf_sim::inventory::Inventory,
        cursor: Option<Stack>,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
    ) -> Result<HostPeerProtocol, LegacyPeerError> {
        if self.recovery.is_some() {
            return Err(LegacyPeerError::Publication(HostPublicationError::Plan(
                PeerPlanError::RecoveryMismatch,
            )));
        }
        let content = legacy_snapshot(mapping, tool, 0, inventory, cursor)?;
        let plan = crate::peer_publication::PacketPlan::initial(
            &crate::peer_publication::InitialContent::Player(content),
            inventory_limits,
            gameplay_limits,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        Ok(self.complete(0, plan))
    }

    pub fn initial_player(
        self,
        content: ironleaf_java::gameplay_inventory::ContainerContent,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
    ) -> Result<HostPeerProtocol, HostPublicationError> {
        if self.recovery.is_some() {
            return Err(HostPublicationError::Plan(PeerPlanError::RecoveryMismatch));
        }
        let state = content.state_id;
        let plan = crate::peer_publication::PacketPlan::initial(
            &crate::peer_publication::InitialContent::Player(content),
            inventory_limits,
            gameplay_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        Ok(self.complete(state, plan))
    }

    pub fn initial_controlled(
        mut self,
        stamp: crate::controlled_menu_binding::ControlledMenuPublication,
        projection: &crate::survival_projection::ControlledMenuProjection,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
    ) -> Result<HostPeerProtocol, HostPublicationError> {
        if (stamp.kind() == crate::survival_projection::ControlledMenuKind::Recovery)
            != self.recovery.is_some()
        {
            return Err(HostPublicationError::Plan(PeerPlanError::RecoveryMismatch));
        }
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: stamp.container_id(),
            content: ironleaf_java::gameplay_inventory::ContainerContent {
                state_id: stamp.state_id(),
                slots: *projection.slots(),
                carried: projection.cursor(),
            },
        };
        let plan = if let Some(open) = self.recovery.take() {
            crate::peer_publication::PacketPlan::initial_with_recovery(
                open,
                stamp,
                &content,
                inventory_limits,
                gameplay_limits,
            )
        } else {
            crate::peer_publication::PacketPlan::initial(
                &crate::peer_publication::InitialContent::Controlled(content),
                inventory_limits,
                gameplay_limits,
            )
        }
        .map_err(HostPublicationError::Plan)?;
        Ok(self.complete(stamp.state_id(), plan))
    }
}

/// Owns the only peer borrow and a completely encoded plan. Dropping it leaves
/// peer custody untouched. The eventual host path must commit its model first.
#[must_use]
pub struct PreparedHostPublication<'a> {
    peer: &'a mut PeerState,
    plan: crate::peer_publication::PacketPlan,
    inventory_transition: Option<(i32, bool)>,
}

/// Two encoded outcomes retain one peer borrow; only one branch is installed.
#[must_use]
pub struct PreparedHostPlacement<'a> {
    peer: &'a mut PeerState,
    plans: crate::peer_publication::PlacementPlans,
    success_state: i32,
}

/// Resource placement cannot publish success until the actual staged
/// inventory has been projected and encoded.
#[must_use]
pub struct PreparedResourcePlacement<'a> {
    peer: &'a mut PeerState,
    plans: crate::peer_publication::PlacementPlans,
    success_state: i32,
    hit: Option<BlockProjection>,
    success: Option<BlockProjection>,
    gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
    inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
}
impl<'a> PreparedResourcePlacement<'a> {
    pub fn refine_success(
        mut self,
        mapping: GameplayMapping,
        tool: Option<ToolProjection>,
        inventory: &ironleaf_sim::inventory::Inventory,
        cursor: Option<Stack>,
    ) -> Result<PreparedHostPlacement<'a>, LegacyPeerError> {
        let content = legacy_snapshot(mapping, tool, self.success_state, inventory, cursor)?;
        let plan = crate::peer_publication::PacketPlan::placement_success(
            self.hit,
            self.success,
            &PlacementInventory::Content(&content),
            self.gameplay_limits,
            self.inventory_limits,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        self.plans.replace_success(plan);
        Ok(PreparedHostPlacement {
            peer: self.peer,
            plans: self.plans,
            success_state: self.success_state,
        })
    }
    pub fn publish_refusal(self) {
        PreparedHostPublication {
            peer: self.peer,
            plan: self.plans.refusal(),
            inventory_transition: None,
        }
        .publish();
    }
}

/// Preencoded changed/refused alternatives for a non-nested legacy block action.
#[must_use]
pub struct PreparedLegacyBlockAction<'a> {
    peer: &'a mut PeerState,
    success: crate::peer_publication::PacketPlan,
    refused: Option<crate::peer_publication::PacketPlan>,
}
impl PreparedLegacyBlockAction<'_> {
    pub fn publish_success(self) {
        PreparedHostPublication {
            peer: self.peer,
            plan: self.success,
            inventory_transition: None,
        }
        .publish();
    }
    pub fn publish_refusal(self) {
        if let Some(plan) = self.refused {
            PreparedHostPublication {
                peer: self.peer,
                plan,
                inventory_transition: None,
            }
            .publish();
        }
    }
}

/// One exclusive peer owner spans a resource action and any nested publication.
#[must_use]
pub struct PreparedResourceAction<'a> {
    peer: &'a mut PeerState,
    accepted: crate::peer_publication::PacketPlan,
    refused: crate::peer_publication::PacketPlan,
    fallback_state: Option<i32>,
    published: bool,
}

#[must_use]
pub struct PreparedResourceChild<'op> {
    peer: &'op mut PeerState,
    published: &'op mut bool,
    plan: crate::peer_publication::PacketPlan,
    inventory_transition: Option<(i32, bool)>,
}

impl PreparedResourceChild<'_> {
    /// Called only after the corresponding authoritative candidate commits.
    pub fn publish(self) {
        let packets = self.plan.packets();
        self.peer.outbox[..packets.len()].copy_from_slice(packets);
        self.peer.queued = packets.len();
        self.peer.inventory_drag = None;
        if let Some((state, reset_history)) = self.inventory_transition {
            self.peer.inventory_state = state;
            if reset_history {
                *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
            }
        }
        // A controlled content bundle can be a real publication even when the
        // model reports no block event; record the install, not the report.
        *self.published = true;
    }
}

impl<'peer> PreparedResourceAction<'peer> {
    pub fn next_inventory_state(&self) -> Result<i32, HostPublicationError> {
        self.peer
            .inventory_state
            .checked_add(1)
            .ok_or(HostPublicationError::CounterOverflow)
    }
    pub fn prepare_harvest<'op>(
        &'op mut self,
        block: BlockProjection,
        mut inventory: Option<ironleaf_java::gameplay_inventory::ContainerContent>,
        drop: Option<SpawnProjection>,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedResourceChild<'op>, HostPublicationError> {
        if self.published {
            return Err(HostPublicationError::OutputPending);
        }
        let next = if let Some(content) = inventory.as_mut() {
            let next = self
                .peer
                .inventory_state
                .checked_add(1)
                .ok_or(HostPublicationError::CounterOverflow)?;
            content.state_id = next;
            Some(next)
        } else {
            None
        };
        let plan = crate::peer_publication::PacketPlan::harvest(
            block,
            inventory.as_ref(),
            drop,
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        Ok(PreparedResourceChild {
            peer: &mut *self.peer,
            published: &mut self.published,
            plan,
            inventory_transition: next.map(|state| (state, false)),
        })
    }

    pub fn prepare_controlled_effect<'op>(
        &'op mut self,
        stamp: crate::controlled_menu_binding::ControlledMenuPublication,
        projection: &crate::survival_projection::ControlledMenuProjection,
        block: Option<BlockProjection>,
        ground: GroundDelta,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedResourceChild<'op>, HostPublicationError> {
        if self.published {
            return Err(HostPublicationError::OutputPending);
        }
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: stamp.container_id(),
            content: ironleaf_java::gameplay_inventory::ContainerContent {
                state_id: stamp.state_id(),
                slots: *projection.slots(),
                carried: projection.cursor(),
            },
        };
        let plan = crate::peer_publication::PacketPlan::controlled_effect(
            &content,
            block,
            ground,
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        Ok(PreparedResourceChild {
            peer: &mut *self.peer,
            published: &mut self.published,
            plan,
            inventory_transition: Some((stamp.state_id(), true)),
        })
    }

    fn finish(self, refused: bool) {
        if self.published {
            return;
        }
        let plan = if refused { self.refused } else { self.accepted };
        if plan.packets().is_empty() {
            return;
        }
        PreparedHostPublication {
            peer: self.peer,
            plan,
            inventory_transition: self.fallback_state.map(|state| (state, false)),
        }
        .publish();
    }
    pub fn finish_accepted(self) {
        self.finish(false);
    }
    pub fn finish_refused(self) {
        self.finish(true);
    }
}
impl PreparedHostPlacement<'_> {
    pub fn publish_success(self) {
        PreparedHostPublication {
            peer: self.peer,
            plan: self.plans.success(),
            inventory_transition: Some((self.success_state, false)),
        }
        .publish();
    }
    pub fn publish_refusal(self) {
        PreparedHostPublication {
            peer: self.peer,
            plan: self.plans.refusal(),
            inventory_transition: None,
        }
        .publish();
    }
}
impl PreparedHostPublication<'_> {
    pub fn publish(self) {
        let packets = self.plan.packets();
        self.peer.outbox[..packets.len()].copy_from_slice(packets);
        self.peer.queued = packets.len();
        self.peer.inventory_drag = None;
        if let Some((state, reset_history)) = self.inventory_transition {
            self.peer.inventory_state = state;
            if reset_history {
                *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
            }
        }
    }
}

/// Server-derived block projections for the two placement outcomes.
#[derive(Debug, Clone, Copy)]
pub struct PlacementBlocks {
    pub hit: Option<BlockProjection>,
    pub success: Option<BlockProjection>,
    pub actual: Option<BlockProjection>,
}

/// Failures leave the peer untouched; codec families remain distinguishable.
#[derive(Debug)]
pub enum HostPublicationError {
    OutputPending,
    AllocationCapacity,
    CounterOverflow,
    Plan(PeerPlanError),
}

impl HostPeerProtocol {
    pub fn prepare_legacy_block_action(
        &mut self,
        current: Option<BlockProjection>,
        success: BlockProjection,
        limits: ironleaf_java::gameplay::GameplayLimits,
    ) -> Result<PreparedLegacyBlockAction<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        // Original source encodes the current correction before the success.
        let refused = current
            .map(|block| {
                crate::peer_publication::PacketPlan::block_update(
                    block.packed_position,
                    block.state_id,
                    limits,
                )
            })
            .transpose()
            .map_err(HostPublicationError::Plan)?;
        let success = crate::peer_publication::PacketPlan::block_update(
            success.packed_position,
            success.state_id,
            limits,
        )
        .map_err(HostPublicationError::Plan)?;
        Ok(PreparedLegacyBlockAction {
            peer: &mut self.state,
            success,
            refused,
        })
    }
    /// Prevalidate both resource-action fallback outcomes while retaining the
    /// sole peer borrow for a possible nested harvest publication.
    pub fn prepare_resource_action(
        &mut self,
        block: Option<BlockProjection>,
        mut inventory: Option<ironleaf_java::gameplay_inventory::ContainerContent>,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedResourceAction<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        if let Some(block) = block {
            crate::peer_publication::PacketPlan::block_update(
                block.packed_position,
                block.state_id,
                gameplay_limits,
            )
            .map_err(HostPublicationError::Plan)?;
        }
        let fallback_state = if let Some(content) = inventory.as_mut() {
            let next = self
                .state
                .inventory_state
                .checked_add(1)
                .ok_or(HostPublicationError::CounterOverflow)?;
            content.state_id = next;
            Some(next)
        } else {
            None
        };
        let accepted = crate::peer_publication::PacketPlan::action_refusal(
            None,
            inventory.as_ref(),
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        let refused = crate::peer_publication::PacketPlan::action_refusal(
            block,
            inventory.as_ref(),
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        Ok(PreparedResourceAction {
            peer: &mut self.state,
            accepted,
            refused,
            fallback_state,
            published: false,
        })
    }

    /// The host has decoded a close while correction is pending; the close
    /// itself is deferred, but an item-free drag intent must stop immediately.
    pub fn interrupt_drag_for_deferred_close(&mut self) {
        self.state.inventory_drag = None;
    }

    pub fn queued_outputs(&self) -> usize {
        self.state.queued + self.overflow.len()
    }

    pub fn inventory_state(&self) -> i32 {
        self.state.inventory_state
    }

    pub fn next_inventory_state(&self) -> Result<i32, HostPublicationError> {
        self.state
            .inventory_state
            .checked_add(1)
            .ok_or(HostPublicationError::CounterOverflow)
    }

    pub fn has_active_drag(&self) -> bool {
        self.state.inventory_drag.is_some()
    }

    /// Number of retained replay records; no item or request contents exposed.
    pub fn replay_history_len(&self) -> usize {
        self.state.inventory_clicks.length
    }

    /// Bounded immutable observations for trusted diagnostics; they do not
    /// permit changing history, drag custody or the output queue.
    pub fn replay_history_observation(&self) -> impl core::fmt::Debug + '_ {
        &*self.state.inventory_clicks
    }

    pub fn drag_observation(&self) -> impl core::fmt::Debug + '_ {
        &self.state.inventory_drag
    }

    pub fn queued_output_observation(&self) -> &[EncodedPacket] {
        &self.state.outbox[..self.state.queued]
    }

    pub fn last_inventory_refusal(&self) -> Option<InventoryRefusal> {
        self.state.last_refusal
    }

    pub fn last_inventory_refusal_request(&self) -> Option<InventoryRefusalRequest> {
        self.state.last_refusal_request
    }

    pub fn inventory_refusals(&self) -> u16 {
        self.state.refusals
    }

    /// Transfer one owned payload to the existing transport drainer. This is
    /// neither framing nor proof that a client received the packet.
    pub fn pop_output(&mut self) -> Option<EncodedPacket> {
        if self.state.queued == 0 {
            return None;
        }
        let first = self.state.outbox[0];
        self.state.outbox.copy_within(1..self.state.queued, 0);
        self.state.queued -= 1;
        self.state.outbox[self.state.queued] = crate::peer_publication::EncodedPacket::EMPTY;
        if !self.overflow.is_empty() {
            self.state.outbox[self.state.queued] = self.overflow.remove(0);
            self.state.queued += 1;
        }
        Some(first)
    }

    /// Prepare the existing selected-slot echo without mutating the peer.
    pub fn prepare_selected(
        &mut self,
        selected: u8,
        limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let plan = crate::peer_publication::PacketPlan::selected(selected, limits)
            .map_err(HostPublicationError::Plan)?;
        self.state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)
    }

    /// Prepare the exact already-staged pending teleport correction.
    pub fn prepare_correction(
        &mut self,
        pending: crate::teleport_pending::PendingTeleport,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let plan = crate::peer_publication::PacketPlan::correction(
            pending.id(),
            pending.position(),
            pending.rotation(),
            pending.velocity(),
        )
        .map_err(HostPublicationError::Plan)?;
        self.state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)
    }

    /// Legacy replacement corrections carry the server's position and zero velocity.
    pub fn prepare_legacy_replacement(
        &mut self,
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let plan =
            crate::peer_publication::PacketPlan::correction(id, position, rotation, [0.0; 3])
                .map_err(HostPublicationError::Plan)?;
        self.state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)
    }

    pub fn prepare_acknowledgement(
        &mut self,
        sequence: i32,
        limits: ironleaf_java::gameplay::GameplayLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let plan = crate::peer_publication::PacketPlan::acknowledgement(sequence, limits)
            .map_err(HostPublicationError::Plan)?;
        self.state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)
    }

    /// A motion tick without output does not install an empty plan and thus
    /// does not interrupt an in-progress drag.
    pub fn prepare_motion_tick(
        &mut self,
        acknowledgement: Option<i32>,
        correction: Option<crate::teleport_pending::PendingTeleport>,
        limits: ironleaf_java::gameplay::GameplayLimits,
    ) -> Result<Option<PreparedHostPublication<'_>>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        if acknowledgement.is_none() && correction.is_none() {
            return Ok(None);
        }
        let correction = correction.map(|pending| crate::peer_publication::CorrectionProjection {
            id: pending.id(),
            position: pending.position(),
            rotation: pending.rotation(),
            velocity: pending.velocity(),
        });
        let plan =
            crate::peer_publication::PacketPlan::motion_tick(acknowledgement, correction, limits)
                .map_err(HostPublicationError::Plan)?;
        self.state
            .reserve(plan)
            .map(Some)
            .map_err(|_| HostPublicationError::OutputPending)
    }

    pub fn prepare_block_update(
        &mut self,
        packed_position: i64,
        state_id: i32,
        limits: ironleaf_java::gameplay::GameplayLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let plan =
            crate::peer_publication::PacketPlan::block_update(packed_position, state_id, limits)
                .map_err(HostPublicationError::Plan)?;
        self.state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)
    }

    /// Prepare both placement outcomes before the checked host mutation. The
    /// peer derives both wire state IDs instead of accepting a state setter.
    /// `blocks` groups the three projections; content inputs are borrowed only
    /// during encoding and are not retained by the returned peer guard.
    pub fn prepare_placement(
        &mut self,
        blocks: PlacementBlocks,
        success_inventory: PlacementInventory<'_>,
        current_inventory: PlacementInventory<'_>,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPlacement<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let next = self
            .state
            .inventory_state
            .checked_add(1)
            .ok_or(HostPublicationError::CounterOverflow)?;
        // Bounded local copies carry server-derived state; caller inputs stay unchanged.
        let mut success_content = match &success_inventory {
            PlacementInventory::Content(content) => Some((**content).clone()),
            PlacementInventory::Slot(_) => None,
        };
        let mut current_content = match &current_inventory {
            PlacementInventory::Content(content) => Some((**content).clone()),
            PlacementInventory::Slot(_) => None,
        };
        let success = match (success_inventory, success_content.as_mut()) {
            (PlacementInventory::Content(_), Some(content)) => {
                content.state_id = next;
                PlacementInventory::Content(content)
            }
            (PlacementInventory::Slot(mut slot), None) => {
                slot.state_id = next;
                PlacementInventory::Slot(slot)
            }
            _ => {
                return Err(HostPublicationError::Plan(
                    PeerPlanError::InvalidCombination,
                ));
            }
        };
        let current = match (current_inventory, current_content.as_mut()) {
            (PlacementInventory::Content(_), Some(content)) => {
                content.state_id = self.state.inventory_state;
                PlacementInventory::Content(content)
            }
            (PlacementInventory::Slot(mut slot), None) => {
                slot.state_id = self.state.inventory_state;
                PlacementInventory::Slot(slot)
            }
            _ => {
                return Err(HostPublicationError::Plan(
                    PeerPlanError::InvalidCombination,
                ));
            }
        };
        let plans = crate::peer_publication::PacketPlan::placement_alternatives(
            blocks.hit,
            blocks.success,
            blocks.actual,
            success,
            current,
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        Ok(PreparedHostPlacement {
            peer: &mut self.state,
            plans,
            success_state: next,
        })
    }

    pub fn prepare_resource_placement(
        &mut self,
        hit: Option<BlockProjection>,
        success: Option<BlockProjection>,
        actual: Option<BlockProjection>,
        mut current: ironleaf_java::gameplay_inventory::ContainerContent,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedResourcePlacement<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let next = self
            .state
            .inventory_state
            .checked_add(1)
            .ok_or(HostPublicationError::CounterOverflow)?;
        current.state_id = self.state.inventory_state;
        let plans = crate::peer_publication::PacketPlan::placement_alternatives(
            hit,
            success,
            actual,
            PlacementInventory::Content(&current),
            PlacementInventory::Content(&current),
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        Ok(PreparedResourcePlacement {
            peer: &mut self.state,
            plans,
            success_state: next,
            hit,
            success,
            gameplay_limits,
            inventory_limits,
        })
    }

    /// Resynchronization advances the peer-owned state and expires history only
    /// when the encoded response is actually published.
    pub fn prepare_inventory_resync(
        &mut self,
        mut content: ironleaf_java::gameplay_inventory::ContainerContent,
        limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let next = self
            .state
            .inventory_state
            .checked_add(1)
            .ok_or(HostPublicationError::CounterOverflow)?;
        content.state_id = next;
        let plan = crate::peer_publication::PacketPlan::inventory_resync(&content, limits)
            .map_err(HostPublicationError::Plan)?;
        let mut prepared = self
            .state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)?;
        prepared.inventory_transition = Some((next, true));
        Ok(prepared)
    }

    /// Unsupported legacy item use publishes the next snapshot without
    /// expiring the existing click history.
    pub fn prepare_unsupported_item_use(
        &mut self,
        mut content: ironleaf_java::gameplay_inventory::ContainerContent,
        limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let next = self
            .state
            .inventory_state
            .checked_add(1)
            .ok_or(HostPublicationError::CounterOverflow)?;
        content.state_id = next;
        let plan = crate::peer_publication::PacketPlan::inventory_resync(&content, limits)
            .map_err(HostPublicationError::Plan)?;
        let mut prepared = self
            .state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)?;
        prepared.inventory_transition = Some((next, false));
        Ok(prepared)
    }

    /// Stage the existing one-item ground pickup projection. This does not
    /// commit the authoritative actor or ground candidate.
    pub fn prepare_pickup(
        &mut self,
        mut content: ironleaf_java::gameplay_inventory::ContainerContent,
        ground: PickupGround,
        limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let next = self
            .state
            .inventory_state
            .checked_add(1)
            .ok_or(HostPublicationError::CounterOverflow)?;
        content.state_id = next;
        let plan = crate::peer_publication::PacketPlan::pickup(&content, ground, limits)
            .map_err(HostPublicationError::Plan)?;
        let mut prepared = self
            .state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)?;
        prepared.inventory_transition = Some((next, false));
        Ok(prepared)
    }

    pub fn prepare_item_visibility(
        &mut self,
        item: SpawnProjection,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let plan = crate::peer_publication::PacketPlan::spawn_item(
            item.id,
            item.uuid,
            item.position,
            item.stack,
        )
        .map_err(HostPublicationError::Plan)?;
        self.state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)
    }

    pub fn prepare_harvest(
        &mut self,
        block: BlockProjection,
        mut content: Option<ironleaf_java::gameplay_inventory::ContainerContent>,
        drop: Option<SpawnProjection>,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let next = if let Some(inventory) = content.as_mut() {
            let next = self
                .state
                .inventory_state
                .checked_add(1)
                .ok_or(HostPublicationError::CounterOverflow)?;
            inventory.state_id = next;
            Some(next)
        } else {
            None
        };
        let plan = crate::peer_publication::PacketPlan::harvest(
            block,
            content.as_ref(),
            drop,
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        let mut prepared = self
            .state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)?;
        prepared.inventory_transition = next.map(|state| (state, false));
        Ok(prepared)
    }

    /// The host supplies the binding's actual staged publication and its
    /// server-derived projection; no caller-authored wire state is installed.
    pub fn prepare_controlled_effect(
        &mut self,
        stamp: crate::controlled_menu_binding::ControlledMenuPublication,
        projection: &crate::survival_projection::ControlledMenuProjection,
        block: Option<BlockProjection>,
        ground: GroundDelta,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: stamp.container_id(),
            content: ironleaf_java::gameplay_inventory::ContainerContent {
                state_id: stamp.state_id(),
                slots: *projection.slots(),
                carried: projection.cursor(),
            },
        };
        let plan = crate::peer_publication::PacketPlan::controlled_effect(
            &content,
            block,
            ground,
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        let mut prepared = self
            .state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)?;
        prepared.inventory_transition = Some((stamp.state_id(), true));
        Ok(prepared)
    }

    pub fn prepare_controlled_resync(
        &mut self,
        stamp: crate::controlled_menu_binding::ControlledMenuPublication,
        projection: &crate::survival_projection::ControlledMenuProjection,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: stamp.container_id(),
            content: ironleaf_java::gameplay_inventory::ContainerContent {
                state_id: stamp.state_id(),
                slots: *projection.slots(),
                carried: projection.cursor(),
            },
        };
        let plan =
            crate::peer_publication::PacketPlan::controlled_resync(&content, inventory_limits)
                .map_err(HostPublicationError::Plan)?;
        let mut prepared = self
            .state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)?;
        prepared.inventory_transition = Some((stamp.state_id(), true));
        Ok(prepared)
    }

    /// Current controlled content, optionally preceded by the authoritative
    /// hit block. Unlike resynchronization this does not advance menu state.
    pub fn prepare_controlled_current(
        &mut self,
        stamp: crate::controlled_menu_binding::ControlledMenuPublication,
        projection: &crate::survival_projection::ControlledMenuProjection,
        hit: Option<BlockProjection>,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        if stamp.state_id() != self.state.inventory_state {
            return Err(HostPublicationError::Plan(
                PeerPlanError::InvalidCombination,
            ));
        }
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: stamp.container_id(),
            content: ironleaf_java::gameplay_inventory::ContainerContent {
                state_id: stamp.state_id(),
                slots: *projection.slots(),
                carried: projection.cursor(),
            },
        };
        let plan = crate::peer_publication::PacketPlan::controlled_placement_refusal(
            hit,
            &content,
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        self.state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)
    }

    pub fn prepare_menu_open(
        &mut self,
        wire: MenuWireDeclaration,
        stamp: crate::controlled_menu_binding::ControlledMenuPublication,
        projection: &crate::survival_projection::ControlledMenuProjection,
        limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: stamp.container_id(),
            content: ironleaf_java::gameplay_inventory::ContainerContent {
                state_id: stamp.state_id(),
                slots: *projection.slots(),
                carried: projection.cursor(),
            },
        };
        let plan = crate::peer_publication::PacketPlan::menu_open(wire, &content, limits)
            .map_err(HostPublicationError::Plan)?;
        let mut prepared = self
            .state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)?;
        prepared.inventory_transition = Some((stamp.state_id(), true));
        Ok(prepared)
    }

    pub fn prepare_menu_close(
        &mut self,
        wire: MenuWireDeclaration,
        old: crate::controlled_menu_binding::ControlledMenuPublication,
        next: crate::controlled_menu_binding::ControlledMenuPublication,
        projection: &crate::survival_projection::ControlledMenuProjection,
        limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let content = ironleaf_java::gameplay_inventory::ContainerContentEnvelope {
            container_id: next.container_id(),
            content: ironleaf_java::gameplay_inventory::ContainerContent {
                state_id: next.state_id(),
                slots: *projection.slots(),
                carried: projection.cursor(),
            },
        };
        let closed = (old.kind() != crate::survival_projection::ControlledMenuKind::Player)
            .then_some(old.container_id());
        let plan = crate::peer_publication::PacketPlan::menu_close(wire, closed, &content, limits)
            .map_err(HostPublicationError::Plan)?;
        let mut prepared = self
            .state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)?;
        prepared.inventory_transition = Some((next.state_id(), true));
        Ok(prepared)
    }

    /// Sequenced action refusals may deliberately publish an empty plan; the
    /// consuming publication then clears drag just like the original install.
    pub fn prepare_action_refusal(
        &mut self,
        block: Option<BlockProjection>,
        mut inventory: Option<ironleaf_java::gameplay_inventory::ContainerContent>,
        gameplay_limits: ironleaf_java::gameplay::GameplayLimits,
        inventory_limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    ) -> Result<PreparedHostPublication<'_>, HostPublicationError> {
        if self.state.queued != 0 {
            return Err(HostPublicationError::OutputPending);
        }
        let next = if let Some(content) = inventory.as_mut() {
            let next = self
                .state
                .inventory_state
                .checked_add(1)
                .ok_or(HostPublicationError::CounterOverflow)?;
            content.state_id = next;
            Some(next)
        } else {
            None
        };
        let plan = crate::peer_publication::PacketPlan::action_refusal(
            block,
            inventory.as_ref(),
            gameplay_limits,
            inventory_limits,
        )
        .map_err(HostPublicationError::Plan)?;
        let mut prepared = self
            .state
            .reserve(plan)
            .map_err(|_| HostPublicationError::OutputPending)?;
        prepared.inventory_transition = next.map(|state| (state, false));
        Ok(prepared)
    }
}
impl PeerState {
    fn reserve(
        &mut self,
        plan: crate::peer_publication::PacketPlan,
    ) -> Result<PreparedHostPublication<'_>, PeerStateError> {
        if self.queued != 0 {
            return Err(PeerStateError::OutputPending);
        }
        // PacketPlan constructors enforce their own eight-packet and payload caps.
        Ok(PreparedHostPublication {
            peer: self,
            plan,
            inventory_transition: None,
        })
    }
}

fn legacy_project_stack(
    mapping: GameplayMapping,
    tool: Option<ToolProjection>,
    stack: Option<Stack>,
) -> Result<Option<ironleaf_java::gameplay_inventory::InventoryStack>, LegacyPeerError> {
    use ironleaf_java::gameplay_inventory::{InventoryStack, MAXIMUM_STACK_COUNT};
    match stack {
        None => Ok(None),
        Some(s)
            if s.item() == mapping.item
                && s.count() <= u32::from(MAXIMUM_STACK_COUNT)
                && s.wear().is_none() =>
        {
            Ok(Some(InventoryStack {
                count: s.count() as u8,
                item_id: mapping.item_id,
                damage: None,
            }))
        }
        Some(s)
            if mapping.fill_id == 14
                && mapping.item_id == 62
                && s.count() <= u32::from(MAXIMUM_STACK_COUNT)
                && s.wear().is_none()
                && crate::normal_region::region_wire_item_id(s.item()).is_some() =>
        {
            let item_id = crate::normal_region::region_wire_item_id(s.item())
                .ok_or(LegacyPeerError::Mapping)?;
            Ok(Some(InventoryStack {
                count: s.count() as u8,
                item_id,
                damage: None,
            }))
        }
        Some(s)
            if tool.is_some_and(|tool| {
                s.item() == tool.item
                    && s.count() == 1
                    && s.wear()
                        .is_some_and(|wear| wear.maximum() == tool.durability)
            }) =>
        {
            let tool = tool.ok_or(LegacyPeerError::Mapping)?;
            let wear = s.wear().ok_or(LegacyPeerError::Mapping)?;
            Ok(Some(InventoryStack {
                count: 1,
                item_id: tool.item_id,
                damage: (wear.damage() != 0).then_some(wear.damage()),
            }))
        }
        Some(s)
            if mapping.fill_id == 14
                && mapping.item_id == 62
                && s.count() == 1
                && crate::normal_region::region_tool_spec(s.item()).is_some_and(|spec| {
                    s.wear()
                        .is_some_and(|wear| wear.maximum() == spec.durability)
                }) =>
        {
            let spec =
                crate::normal_region::region_tool_spec(s.item()).ok_or(LegacyPeerError::Mapping)?;
            let wear = s.wear().ok_or(LegacyPeerError::Mapping)?;
            Ok(Some(InventoryStack {
                count: 1,
                item_id: spec.wire_id,
                damage: (wear.damage() != 0).then_some(wear.damage()),
            }))
        }
        _ => Err(LegacyPeerError::Mapping),
    }
}

fn legacy_snapshot(
    mapping: GameplayMapping,
    tool: Option<ToolProjection>,
    state_id: i32,
    inventory: &ironleaf_sim::inventory::Inventory,
    cursor: Option<Stack>,
) -> Result<ironleaf_java::gameplay_inventory::ContainerContent, LegacyPeerError> {
    use ironleaf_java::gameplay_inventory::{ContainerContent, MENU_SLOTS};
    use ironleaf_sim::inventory::InventoryLayout;
    if !matches!(inventory.slots().len(), 36 | 41) {
        return Err(LegacyPeerError::Mapping);
    }
    let mut slots = [None; MENU_SLOTS];
    for (index, stack) in inventory.slots().iter().copied().enumerate() {
        let menu = InventoryLayout::player_custody_menu_index(index)
            .map_err(|_| LegacyPeerError::Mapping)? as usize;
        slots[menu] = legacy_project_stack(mapping, tool, stack)?;
    }
    if mapping.fill_id == 14 && mapping.item_id == 62 && inventory.slots().len() == 41 {
        let preview = crate::fractional_survival::region_player_preview_stack(inventory);
        slots[0] = legacy_project_stack(mapping, tool, preview)?;
    }
    Ok(ContainerContent {
        state_id,
        slots,
        carried: legacy_project_stack(mapping, tool, cursor)?,
    })
}

fn region_table_snapshot(
    mapping: GameplayMapping,
    tool: Option<ToolProjection>,
    container_id: i32,
    state_id: i32,
    inventory: &ironleaf_sim::inventory::Inventory,
    table_cells: &[Option<Stack>; 9],
    cursor: Option<Stack>,
) -> Result<ironleaf_java::gameplay_inventory::ContainerContentEnvelope, LegacyPeerError> {
    use ironleaf_java::gameplay_inventory::{
        ContainerContent, ContainerContentEnvelope, MENU_SLOTS,
    };
    if inventory.slots().len() != 41 {
        return Err(LegacyPeerError::Mapping);
    }
    let mut slots = [None; MENU_SLOTS];
    let preview = crate::fractional_survival::region_table_preview_stack(table_cells);
    slots[0] = legacy_project_stack(mapping, tool, preview)?;
    for (i, stack) in table_cells.iter().copied().enumerate() {
        slots[1 + i] = legacy_project_stack(mapping, tool, stack)?;
    }
    for (i, stack) in inventory.slots()[9..36].iter().copied().enumerate() {
        slots[10 + i] = legacy_project_stack(mapping, tool, stack)?;
    }
    for (i, stack) in inventory.slots()[0..9].iter().copied().enumerate() {
        slots[37 + i] = legacy_project_stack(mapping, tool, stack)?;
    }
    Ok(ContainerContentEnvelope {
        container_id,
        content: ContainerContent {
            state_id,
            slots,
            carried: legacy_project_stack(mapping, tool, cursor)?,
        },
    })
}

/// Project server-owned inventory and cursor without allocating or publishing.
/// Preparations replace the placeholder state with the peer-derived next ID.
pub fn project_legacy_inventory(
    mapping: GameplayMapping,
    tool: Option<ToolProjection>,
    inventory: &ironleaf_sim::inventory::Inventory,
    cursor: Option<Stack>,
) -> Result<ironleaf_java::gameplay_inventory::ContainerContent, LegacyPeerError> {
    legacy_snapshot(mapping, tool, 0, inventory, cursor)
}

/// Project active open region 3x3 crafting table without allocating or publishing.
pub fn project_region_table_inventory(
    mapping: GameplayMapping,
    tool: Option<ToolProjection>,
    owner: &crate::fractional_survival::FractionalSurvival,
) -> Result<Option<ironleaf_java::gameplay_inventory::ContainerContentEnvelope>, LegacyPeerError> {
    let Some((container_id, _, table_cells)) = owner.region_table() else {
        return Ok(None);
    };
    let actor = owner.actor().map_err(LegacyPeerError::Actor)?;
    let envelope = region_table_snapshot(
        mapping,
        tool,
        container_id,
        0,
        actor.inventory,
        table_cells,
        owner.cursor(),
    )?;
    Ok(Some(envelope))
}

/// Validate the existing inventory encoding before later entity projection;
/// this exposes no bytes and performs no queue/model mutation.
pub fn preflight_legacy_inventory(
    content: &ironleaf_java::gameplay_inventory::ContainerContent,
    limits: ironleaf_java::gameplay_inventory::InventoryLimits,
) -> Result<(), HostPublicationError> {
    crate::peer_publication::PacketPlan::inventory_resync(content, limits)
        .map(|_| ())
        .map_err(HostPublicationError::Plan)
}

/// Preserve the original resource fallback's block-before-inventory error
/// order without exposing encoded bytes or reserving an additional queue.
pub fn preflight_block_update(
    block: BlockProjection,
    limits: ironleaf_java::gameplay::GameplayLimits,
) -> Result<(), HostPublicationError> {
    crate::peer_publication::PacketPlan::block_update(block.packed_position, block.state_id, limits)
        .map(|_| ())
        .map_err(HostPublicationError::Plan)
}

pub fn preflight_placement_inventory(
    inventory: &PlacementInventory,
    limits: ironleaf_java::gameplay_inventory::InventoryLimits,
) -> Result<(), HostPublicationError> {
    crate::peer_publication::PacketPlan::preflight_inventory(inventory, limits)
        .map_err(HostPublicationError::Plan)
}

/// Lossless lower errors for the legacy owner; host-specific nesting is mapped
/// by the adapter and is not silently converted to an inventory refusal.
#[derive(Debug)]
pub enum LegacyPeerError {
    Mapping,
    Unsupported,
    Actor(crate::actors::ActorError),
    Model(crate::fractional_survival::FractionalError),
    Publication(HostPublicationError),
}

pub enum LegacyInventoryInput<'a> {
    Click(&'a ironleaf_java::play_inventory_request::InventoryRequest),
    DeferredClose(&'a ironleaf_java::play_inventory_request::InventoryRequest),
    Close,
    HandSwap { selected: u8 },
    HeldDrop { selected: u8, kind: HeldDropKind },
}
#[derive(Debug, Clone, Copy)]
pub enum HeldDropKind {
    One,
    Stack,
}

fn legacy_prediction_matches(
    mapping: GameplayMapping,
    tool: Option<ToolProjection>,
    request: &ironleaf_java::play_inventory_request::InventoryRequest,
    before: &[Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
    after: &[Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
    cursor: Option<Stack>,
) -> bool {
    use ironleaf_java::play_inventory_request::{PredictedStack, damage_hash};
    use ironleaf_sim::inventory::InventoryLayout;
    if request.opaque_components {
        return false;
    }
    let project = |stack| {
        legacy_project_stack(mapping, tool, stack)
            .ok()
            .flatten()
            .map(|s| PredictedStack {
                item_id: s.item_id,
                count: u32::from(s.count),
                damage_hash: s.damage.map(damage_hash),
            })
    };
    if request.carried != project(cursor) {
        return false;
    }
    let mut changed_mask = 0u64;
    for (index, (old, new)) in before.iter().zip(after).enumerate() {
        if old != new {
            let Ok(menu) = InventoryLayout::player_custody_menu_index(index) else {
                return false;
            };
            let menu = menu as usize;
            changed_mask |= 1u64 << menu;
            if request.predicted_slots[menu] != project(*new) {
                return false;
            }
        }
    }
    request.changed_mask == changed_mask
}

fn table_prediction_matches(
    request: &ironleaf_java::play_inventory_request::InventoryRequest,
    before: &ironleaf_java::gameplay_inventory::ContainerContent,
    after: &ironleaf_java::gameplay_inventory::ContainerContent,
) -> bool {
    use ironleaf_java::play_inventory_request::{PredictedStack, damage_hash};
    if request.opaque_components {
        return false;
    }
    let project = |stack: Option<ironleaf_java::gameplay_inventory::InventoryStack>| {
        stack.map(|s| PredictedStack {
            item_id: s.item_id,
            count: u32::from(s.count),
            damage_hash: s.damage.map(damage_hash),
        })
    };
    if request.carried != project(after.carried) {
        return false;
    }
    let mut changed_mask = 0u64;
    for slot in 1..ironleaf_java::gameplay_inventory::MENU_SLOTS {
        if before.slots[slot] != after.slots[slot] {
            changed_mask |= 1u64 << slot;
            if request.predicted_slots[slot] != project(after.slots[slot]) {
                return false;
            }
        }
    }
    (request.changed_mask & !1u64) == changed_mask
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyInventoryTransition {
    Applied {
        state_id: i32,
    },
    DropApplied {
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

#[derive(Debug, Clone, Copy)]
pub struct LegacyWireContext {
    pub mapping: GameplayMapping,
    pub tool: Option<ToolProjection>,
    pub limits: ironleaf_java::gameplay_inventory::InventoryLimits,
    pub tick: u64,
}

impl HostPeerProtocol {
    fn region_menu_wire() -> Result<MenuWireDeclaration, LegacyPeerError> {
        MenuWireDeclaration::new(
            crate::normal_region::REGION_MENU_OPEN_ID,
            crate::normal_region::REGION_MENU_CLOSE_CLIENT_ID,
            crate::normal_region::REGION_MENU_CLOSE_SERVER_ID,
            crate::normal_region::REGION_CRAFTING_MENU_TYPE_ID,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))
    }

    fn validate_click_window(
        &self,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
    ) -> (bool, Option<InventoryRefusal>) {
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
        (current, reason)
    }

    fn preflight_spills(
        visible: &VisibleItems,
        wire: LegacyWireContext,
        dropped: &[ironleaf_sim::ground_items::GroundItem],
    ) -> Result<(Vec<crate::peer_publication::SpawnProjection>, Vec<u64>), LegacyPeerError> {
        if visible.len().saturating_add(dropped.len()) > 256 {
            return Err(LegacyPeerError::Mapping);
        }
        let mut spawns = Vec::with_capacity(dropped.len());
        let mut ids = Vec::with_capacity(dropped.len());
        for item in dropped {
            if visible.contains(item.id) || ids.contains(&item.id) {
                return Err(LegacyPeerError::Mapping);
            }
            let (id, uuid) = visible
                .identity(item.id)
                .map_err(|_| LegacyPeerError::Mapping)?;
            let stack = legacy_project_stack(wire.mapping, wire.tool, Some(item.stack))?
                .ok_or(LegacyPeerError::Mapping)?;
            spawns.push(crate::peer_publication::SpawnProjection {
                id,
                uuid,
                position: [
                    f64::from(item.position.x) + 0.5,
                    f64::from(item.position.y) + 0.25,
                    f64::from(item.position.z) + 0.5,
                ],
                stack,
            });
            ids.push(item.id);
        }
        Ok((spawns, ids))
    }

    fn commit_spills(visible: &mut VisibleItems, ids: &[u64]) -> Result<(), LegacyPeerError> {
        for &id in ids {
            visible
                .prepare_insert(id)
                .map_err(|_| LegacyPeerError::Mapping)?
                .commit();
        }
        Ok(())
    }

    fn install_region_packets(
        &mut self,
        packets: Vec<crate::peer_publication::EncodedPacket>,
        next_state: i32,
        reset_history: bool,
        history: Option<InventoryClickHistory>,
    ) {
        let outbox_count = packets.len().min(self.state.outbox.len());
        self.state.outbox[..outbox_count].copy_from_slice(&packets[..outbox_count]);
        self.state.queued = outbox_count;
        self.overflow.clear();
        if packets.len() > outbox_count {
            self.overflow.extend_from_slice(&packets[outbox_count..]);
        }
        self.state.inventory_drag = None;
        self.state.inventory_state = next_state;
        if reset_history {
            *self.state.inventory_clicks = InventoryClickHistory::EMPTY;
        } else if let Some(history) = history {
            *self.state.inventory_clicks = history;
        }
    }

    fn legacy_refuse(
        &mut self,
        owner: &crate::fractional_survival::FractionalSurvival,
        wire: LegacyWireContext,
        reason: InventoryRefusal,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        if let Some((container_id, _, cells)) = owner.region_table() {
            let actor = owner.actor().map_err(LegacyPeerError::Actor)?;
            let envelope = region_table_snapshot(
                wire.mapping,
                wire.tool,
                container_id,
                self.state.inventory_state,
                actor.inventory,
                cells,
                owner.cursor(),
            )?;
            let plan =
                crate::peer_publication::PacketPlan::controlled_resync(&envelope, wire.limits)
                    .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
            self.state
                .reserve(plan)
                .map_err(|_| LegacyPeerError::Publication(HostPublicationError::OutputPending))?
                .publish();
            self.state.last_refusal = Some(reason);
            self.state.refusals = self.state.refusals.saturating_add(1);
            return Ok(LegacyInventoryTransition::Refused {
                state_id: self.state.inventory_state,
                reason,
            });
        }
        let actor = owner.actor().map_err(LegacyPeerError::Actor)?;
        let content = legacy_snapshot(
            wire.mapping,
            wire.tool,
            self.state.inventory_state,
            actor.inventory,
            owner.cursor(),
        )?;
        self.prepare_inventory_resync(content, wire.limits)
            .map_err(LegacyPeerError::Publication)?
            .publish();
        self.state.last_refusal = Some(reason);
        self.state.refusals = self.state.refusals.saturating_add(1);
        Ok(LegacyInventoryTransition::Refused {
            state_id: self.state.inventory_state,
            reason,
        })
    }
}

impl HostPeerProtocol {
    /// Internal staged legacy click path.
    fn apply_legacy_simple_click(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        visible: &mut VisibleItems,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        use ironleaf_sim::inventory::{
            ClickButton, CollectionDirection, InventoryAction, InventoryLayout,
        };
        if self.state.queued != 0 {
            return Err(LegacyPeerError::Publication(
                HostPublicationError::OutputPending,
            ));
        }
        if owner.is_region_mode() && request.slot == 0 {
            return self.apply_region_player_craft_take(owner, visible, request, wire);
        }
        let layout = owner.inventory_layout();
        let slot = if layout == InventoryLayout::player_custody() {
            InventoryLayout::player_custody_slot(request.slot)
        } else {
            InventoryLayout::player_menu_slot(request.slot)
        }
        .ok()
        .filter(|slot| layout.role(*slot).is_some());
        let action = match (request.mode, request.button, slot) {
            (0, 0, Some(slot)) => Some(InventoryAction::Click {
                slot,
                button: ClickButton::Left,
            }),
            (0, 1, Some(slot)) => Some(InventoryAction::Click {
                slot,
                button: ClickButton::Right,
            }),
            (1, 0..=1, Some(slot)) => Some(InventoryAction::QuickMove { slot }),
            (2, button @ 0..=8, Some(slot)) => Some(InventoryAction::SwapHotbar {
                slot,
                hotbar: button as usize,
            }),
            (2, 40, Some(slot)) if layout.offhand_slot().is_some() => {
                Some(InventoryAction::SwapOffhand { slot })
            }
            (6, button @ 0..=1, Some(slot)) => Some(InventoryAction::CollectToCursor {
                slot,
                direction: if button == 0 {
                    CollectionDirection::Forward
                } else {
                    CollectionDirection::Reverse
                },
            }),
            _ => None,
        };
        let Some(action) = action else {
            return self.legacy_refuse(
                owner,
                wire,
                if slot.is_none() {
                    InventoryRefusal::UnsupportedSlot
                } else {
                    InventoryRefusal::UnsupportedMode
                },
            );
        };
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
            return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedComponents);
        }
        let (current, reason) = self.validate_click_window(request);
        if let Some(reason) = reason {
            return self.legacy_refuse(owner, wire, reason);
        }
        if request.mode == 6 && self.state.inventory_drag.is_some() {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragInterrupted);
        }
        let require_prediction =
            matches!(request.mode, 1 | 6) || matches!(action, InventoryAction::SwapOffhand { .. });
        self.legacy_transact_action(owner, action, request, current, require_prediction, wire)
    }

    fn apply_region_player_craft_take(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        visible: &mut VisibleItems,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        use crate::fractional_survival::{FractionalError, RegionCraftTakeMode};
        use ironleaf_sim::{crafting::CraftError, inventory::InventoryTransactionError};
        if request.opaque_components {
            return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedComponents);
        }
        let (current, reason) = self.validate_click_window(request);
        if let Some(reason) = reason {
            return self.legacy_refuse(owner, wire, reason);
        }
        let mode = match (request.mode, request.button) {
            (0, 0..=1) => RegionCraftTakeMode::SingleToCursor,
            (1, 0..=1) => RegionCraftTakeMode::QuickMoveToInventory,
            (2, button @ 0..=8) => RegionCraftTakeMode::HotbarSwap(button as usize),
            _ => return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedMode),
        };
        let next =
            self.state
                .inventory_state
                .checked_add(1)
                .ok_or(LegacyPeerError::Publication(
                    HostPublicationError::CounterOverflow,
                ))?;
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.state.inventory_clicks
        };
        let is_quick_move = matches!(mode, RegionCraftTakeMode::QuickMoveToInventory);
        let candidate = match owner.prepare_region_player_craft_take(mode) {
            Ok(v) => v,
            Err(
                FractionalError::Craft(CraftError::NoRecipe)
                | FractionalError::InventoryTransaction(
                    InventoryTransactionError::CraftingReturnCapacity,
                ),
            ) if is_quick_move => {
                return self
                    .publish_region_craft_noop(owner, request, current, next, history, wire);
            }
            Err(
                FractionalError::Craft(CraftError::NoRecipe | CraftError::OutputCapacity)
                | FractionalError::InventoryTransaction(
                    InventoryTransactionError::CursorCountCapacity
                    | InventoryTransactionError::UnsupportedSlot,
                ),
            ) => return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedMode),
            Err(e) => return Err(LegacyPeerError::Model(e)),
        };
        let count = candidate.inventory().slots().len();
        if count != 41 {
            return Err(LegacyPeerError::Mapping);
        }
        let mut after = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        after[..count].copy_from_slice(candidate.inventory().slots());
        let key = InventoryClickKey {
            base_state: request.state_id,
            action: InventoryClickAction::Region {
                slot: request.slot,
                mode: request.mode,
                button: request.button,
            },
            owned_slots: count as u8,
            slots: after,
            cursor: candidate.cursor(),
            controlled: None,
        };
        if !current && history.contains(key) {
            drop(candidate);
            return self.legacy_refuse(owner, wire, InventoryRefusal::Replay);
        }
        let content = legacy_snapshot(
            wire.mapping,
            wire.tool,
            next,
            candidate.inventory(),
            candidate.cursor(),
        )?;
        let (spawns, spill_ids) = Self::preflight_spills(visible, wire, candidate.dropped())?;
        let packets = crate::peer_publication::PacketPlan::region_content_with_spills(
            0,
            &content,
            &spawns,
            wire.limits,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        candidate.commit();
        Self::commit_spills(visible, &spill_ids)?;

        history.entries[history.length] = Some(InventoryClickEntry {
            key,
            published_state: next,
        });
        history.length += 1;
        self.install_region_packets(packets, next, false, Some(history));
        Ok(LegacyInventoryTransition::Applied { state_id: next })
    }

    fn publish_region_craft_noop(
        &mut self,
        owner: &crate::fractional_survival::FractionalSurvival,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
        current: bool,
        next: i32,
        mut history: InventoryClickHistory,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        let actor = owner.actor().map_err(LegacyPeerError::Actor)?;
        let count = actor.inventory.slots().len();
        if count != 41 {
            return Err(LegacyPeerError::Mapping);
        }
        let mut after = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        after[..count].copy_from_slice(actor.inventory.slots());
        let key = InventoryClickKey {
            base_state: request.state_id,
            action: InventoryClickAction::Region {
                slot: request.slot,
                mode: request.mode,
                button: request.button,
            },
            owned_slots: count as u8,
            slots: after,
            cursor: owner.cursor(),
            controlled: None,
        };
        if !current && history.contains(key) {
            return self.legacy_refuse(owner, wire, InventoryRefusal::Replay);
        }
        let content = legacy_snapshot(
            wire.mapping,
            wire.tool,
            next,
            actor.inventory,
            owner.cursor(),
        )?;
        let packets = crate::peer_publication::PacketPlan::region_content_with_spills(
            0,
            &content,
            &[],
            wire.limits,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        history.entries[history.length] = Some(InventoryClickEntry {
            key,
            published_state: next,
        });
        history.length += 1;
        self.install_region_packets(packets, next, false, Some(history));
        Ok(LegacyInventoryTransition::Applied { state_id: next })
    }
}

impl HostPeerProtocol {
    fn apply_legacy_close(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        visible: &mut VisibleItems,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        if owner.region_table().is_some() {
            return self.apply_region_table_close(owner, visible, wire);
        }
        if !owner.is_region_mode() {
            return self.apply_legacy_nonclick(owner, InventoryAction::Close, false, wire);
        }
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
        let candidate = owner
            .prepare_inventory(InventoryAction::Close)
            .map_err(LegacyPeerError::Model)?;
        let content = legacy_snapshot(
            wire.mapping,
            wire.tool,
            next,
            candidate.inventory(),
            candidate.cursor(),
        )?;
        let (spawns, spill_ids) = Self::preflight_spills(visible, wire, candidate.dropped())?;
        let menu_wire = Self::region_menu_wire()?;
        let packets = crate::peer_publication::PacketPlan::region_menu_close_with_spills(
            menu_wire,
            None,
            &content,
            &spawns,
            wire.limits,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        candidate.commit();
        Self::commit_spills(visible, &spill_ids)?;
        self.install_region_packets(packets, next, false, None);
        Ok(LegacyInventoryTransition::Applied { state_id: next })
    }

    pub fn apply_region_table_open(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        visible: &mut VisibleItems,
        target: ironleaf_model::BlockPos,
        wire: LegacyWireContext,
    ) -> Result<i32, LegacyPeerError> {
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
        let menu_wire = Self::region_menu_wire()?;
        let candidate = owner
            .prepare_region_open_table(target)
            .map_err(LegacyPeerError::Model)?;
        let table = candidate.table().ok_or(LegacyPeerError::Mapping)?;
        let container_id = table.container_id;
        let table_cells = table.cells.cells();
        let envelope = region_table_snapshot(
            wire.mapping,
            wire.tool,
            container_id,
            next,
            candidate.inventory(),
            table_cells,
            candidate.cursor(),
        )?;
        let (spawns, spill_ids) = Self::preflight_spills(visible, wire, candidate.dropped())?;
        let mut packets = crate::peer_publication::PacketPlan::region_menu_open(
            menu_wire,
            container_id,
            &envelope.content,
            wire.limits,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        if !spawns.is_empty() {
            let tail = crate::peer_publication::PacketPlan::region_menu_close_with_spills(
                menu_wire,
                None,
                &envelope.content,
                &spawns,
                wire.limits,
            )
            .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
            packets.extend_from_slice(&tail[1..]);
        }
        candidate.commit();
        Self::commit_spills(visible, &spill_ids)?;
        self.install_region_packets(packets, next, true, None);
        Ok(container_id)
    }

    pub fn apply_region_table_close(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        visible: &mut VisibleItems,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        if self.state.queued != 0 {
            return Err(LegacyPeerError::Publication(
                HostPublicationError::OutputPending,
            ));
        }
        let (closed_id, _, _) = owner.region_table().ok_or(LegacyPeerError::Unsupported)?;
        let next =
            self.state
                .inventory_state
                .checked_add(1)
                .ok_or(LegacyPeerError::Publication(
                    HostPublicationError::CounterOverflow,
                ))?;
        let menu_wire = Self::region_menu_wire()?;
        let candidate = owner
            .prepare_region_close_table()
            .map_err(LegacyPeerError::Model)?;
        let content = legacy_snapshot(
            wire.mapping,
            wire.tool,
            next,
            candidate.inventory(),
            candidate.cursor(),
        )?;
        let (spawns, spill_ids) = Self::preflight_spills(visible, wire, candidate.dropped())?;
        let packets = crate::peer_publication::PacketPlan::region_menu_close_with_spills(
            menu_wire,
            Some(closed_id),
            &content,
            &spawns,
            wire.limits,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        candidate.commit();
        Self::commit_spills(visible, &spill_ids)?;
        self.install_region_packets(packets, next, true, None);
        Ok(LegacyInventoryTransition::Applied { state_id: next })
    }

    fn apply_region_table_click(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        visible: &mut VisibleItems,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        use crate::fractional_survival::FractionalError;
        use ironleaf_sim::{crafting::CraftError, inventory::InventoryTransactionError};
        if self.state.queued != 0 {
            return Err(LegacyPeerError::Publication(
                HostPublicationError::OutputPending,
            ));
        }
        if request.opaque_components {
            return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedComponents);
        }
        let (current, reason) = self.validate_click_window(request);
        if let Some(reason) = reason {
            return self.legacy_refuse(owner, wire, reason);
        }
        if request.mode == 5 {
            return self.apply_region_table_drag(owner, request, wire);
        }
        if request.mode == 6 && self.state.inventory_drag.is_some() {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragInterrupted);
        }
        let (container_id, _, before_table_slice) =
            owner.region_table().ok_or(LegacyPeerError::Unsupported)?;
        let before_table = *before_table_slice;
        let actor = owner.actor().map_err(LegacyPeerError::Actor)?;
        let before_env = region_table_snapshot(
            wire.mapping,
            wire.tool,
            container_id,
            self.state.inventory_state,
            actor.inventory,
            &before_table,
            owner.cursor(),
        )?;
        let next =
            self.state
                .inventory_state
                .checked_add(1)
                .ok_or(LegacyPeerError::Publication(
                    HostPublicationError::CounterOverflow,
                ))?;
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.state.inventory_clicks
        };
        let is_table_quick_craft =
            request.slot == 0 && request.mode == 1 && matches!(request.button, 0 | 1);
        let candidate = match owner.prepare_region_table_click(request) {
            Ok(v) => v,
            Err(FractionalError::Unsupported) => {
                return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedMode);
            }
            Err(FractionalError::Reach) => {
                return self.apply_region_table_close(owner, visible, wire);
            }
            Err(
                FractionalError::Craft(CraftError::NoRecipe)
                | FractionalError::InventoryTransaction(
                    InventoryTransactionError::CraftingReturnCapacity,
                ),
            ) if is_table_quick_craft => {
                let actor = owner.actor().map_err(LegacyPeerError::Actor)?;
                let count = actor.inventory.slots().len();
                if count != 41 {
                    return Err(LegacyPeerError::Mapping);
                }
                let mut after_slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
                after_slots[..count].copy_from_slice(actor.inventory.slots());
                let key = InventoryClickKey {
                    base_state: request.state_id,
                    action: InventoryClickAction::Region {
                        slot: request.slot,
                        mode: request.mode,
                        button: request.button,
                    },
                    owned_slots: count as u8,
                    slots: after_slots,
                    cursor: owner.cursor(),
                    controlled: None,
                };
                if !current && history.contains(key) {
                    return self.legacy_refuse(owner, wire, InventoryRefusal::Replay);
                }
                let after_env = region_table_snapshot(
                    wire.mapping,
                    wire.tool,
                    container_id,
                    next,
                    actor.inventory,
                    &before_table,
                    owner.cursor(),
                )?;
                let packets = crate::peer_publication::PacketPlan::region_content_with_spills(
                    container_id,
                    &after_env.content,
                    &[],
                    wire.limits,
                )
                .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
                history.entries[history.length] = Some(InventoryClickEntry {
                    key,
                    published_state: next,
                });
                history.length += 1;
                self.install_region_packets(packets, next, false, Some(history));
                return Ok(LegacyInventoryTransition::Applied { state_id: next });
            }
            Err(
                FractionalError::Craft(CraftError::NoRecipe | CraftError::OutputCapacity)
                | FractionalError::InventoryTransaction(
                    InventoryTransactionError::CursorCountCapacity
                    | InventoryTransactionError::UnsupportedSlot,
                ),
            ) => return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedMode),
            Err(e) => return Err(LegacyPeerError::Model(e)),
        };
        let count = candidate.inventory().slots().len();
        if count != 41 {
            return Err(LegacyPeerError::Mapping);
        }
        let after_table_slice = candidate
            .table()
            .ok_or(LegacyPeerError::Mapping)?
            .cells
            .cells();
        let after_env = region_table_snapshot(
            wire.mapping,
            wire.tool,
            container_id,
            next,
            candidate.inventory(),
            after_table_slice,
            candidate.cursor(),
        )?;
        let mut after_slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        after_slots[..count].copy_from_slice(candidate.inventory().slots());
        let key = InventoryClickKey {
            base_state: request.state_id,
            action: InventoryClickAction::Region {
                slot: request.slot,
                mode: request.mode,
                button: request.button,
            },
            owned_slots: count as u8,
            slots: after_slots,
            cursor: candidate.cursor(),
            controlled: None,
        };
        if !current && history.contains(key) {
            drop(candidate);
            return self.legacy_refuse(owner, wire, InventoryRefusal::Replay);
        }
        if request.slot != 0
            && !table_prediction_matches(request, &before_env.content, &after_env.content)
        {
            drop(candidate);
            return self.legacy_refuse(owner, wire, InventoryRefusal::PredictionMismatch);
        }
        let (spawns, spill_ids) = Self::preflight_spills(visible, wire, candidate.dropped())?;
        let packets = crate::peer_publication::PacketPlan::region_content_with_spills(
            container_id,
            &after_env.content,
            &spawns,
            wire.limits,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        candidate.commit();
        Self::commit_spills(visible, &spill_ids)?;

        history.entries[history.length] = Some(InventoryClickEntry {
            key,
            published_state: next,
        });
        history.length += 1;
        self.install_region_packets(packets, next, false, Some(history));
        Ok(LegacyInventoryTransition::Applied { state_id: next })
    }

    fn apply_region_table_drag(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        use ironleaf_java::play_inventory_request::{PredictedStack, damage_hash};
        let (policy, phase) = match request.button {
            0..=2 => (DistributionPolicy::EvenEach, request.button),
            4..=6 => (DistributionPolicy::OneEach, request.button - 4),
            _ => return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedMode),
        };
        let Some(cursor) = owner.cursor() else {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragPhase);
        };
        let predicted = legacy_project_stack(wire.mapping, wire.tool, Some(cursor))
            .ok()
            .flatten()
            .map(|s| PredictedStack {
                item_id: s.item_id,
                count: u32::from(s.count),
                damage_hash: s.damage.map(damage_hash),
            });
        let unchanged = request.changed_mask == 0 && request.carried == predicted;
        if phase == 0 {
            if self.state.inventory_drag.is_some() || !unchanged {
                return self.legacy_refuse(owner, wire, InventoryRefusal::DragPhase);
            }
            self.state.inventory_drag = Some(InventoryDrag {
                policy,
                targets: DistributionTargets::EMPTY,
                inventory_revision: owner.inventory_session_revision(),
                wire_state: self.state.inventory_state,
                cursor,
                started_tick: wire.tick,
                controlled: None,
            });
            return Ok(LegacyInventoryTransition::DragCollected { targets: 0 });
        }
        let Some(mut drag) = self.state.inventory_drag else {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragPhase);
        };
        if drag.policy != policy
            || drag.inventory_revision != owner.inventory_session_revision()
            || drag.wire_state != self.state.inventory_state
            || drag.cursor != cursor
            || wire.tick.saturating_sub(drag.started_tick) > 200
            || drag.controlled.is_some()
        {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragInterrupted);
        }
        let (container_id, _, table_cells_slice) =
            owner.region_table().ok_or(LegacyPeerError::Unsupported)?;
        let table_cells = *table_cells_slice;
        if phase == 1 {
            if !unchanged {
                return self.legacy_refuse(owner, wire, InventoryRefusal::PredictionMismatch);
            }
            let Some(logical_slot) =
                crate::fractional_survival::region_table_logical_slot(request.slot)
            else {
                return self.legacy_refuse(owner, wire, InventoryRefusal::DragTarget);
            };
            let inventory = owner.actor().map_err(LegacyPeerError::Actor)?.inventory;
            let existing = if logical_slot >= 41 {
                table_cells[logical_slot - 41]
            } else {
                inventory.slots()[logical_slot]
            };
            let eligible = existing.is_none_or(|stack| {
                stack.same_item(cursor)
                    && stack.count() < stack.effective_max_count(inventory.max_count())
            });
            if !eligible
                || (!drag.targets.contains(logical_slot) && drag.targets.len() >= cursor.count())
            {
                return self.legacy_refuse(owner, wire, InventoryRefusal::DragTarget);
            }
            drag.targets
                .insert(logical_slot)
                .map_err(|_| LegacyPeerError::Mapping)?;
            self.state.inventory_drag = Some(drag);
            return Ok(LegacyInventoryTransition::DragCollected {
                targets: drag.targets.len() as u8,
            });
        }
        if drag.targets.is_empty() {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragTarget);
        }
        let current = request.state_id == self.state.inventory_state;
        let next =
            self.state
                .inventory_state
                .checked_add(1)
                .ok_or(LegacyPeerError::Publication(
                    HostPublicationError::CounterOverflow,
                ))?;
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.state.inventory_clicks
        };
        let actor = owner.actor().map_err(LegacyPeerError::Actor)?;
        let before_env = region_table_snapshot(
            wire.mapping,
            wire.tool,
            container_id,
            self.state.inventory_state,
            actor.inventory,
            &table_cells,
            owner.cursor(),
        )?;
        let candidate = owner
            .prepare_region_table_distribute(drag.targets, policy)
            .map_err(LegacyPeerError::Model)?;
        let after_table_slice = candidate
            .table()
            .ok_or(LegacyPeerError::Mapping)?
            .cells
            .cells();
        let after_env = region_table_snapshot(
            wire.mapping,
            wire.tool,
            container_id,
            next,
            candidate.inventory(),
            after_table_slice,
            candidate.cursor(),
        )?;
        if !table_prediction_matches(request, &before_env.content, &after_env.content) {
            drop(candidate);
            return self.legacy_refuse(owner, wire, InventoryRefusal::PredictionMismatch);
        }
        let mut after_slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        let count = candidate.inventory().slots().len();
        after_slots[..count].copy_from_slice(candidate.inventory().slots());
        let key = InventoryClickKey {
            base_state: request.state_id,
            action: InventoryClickAction::Region {
                slot: request.slot,
                mode: request.mode,
                button: request.button,
            },
            owned_slots: count as u8,
            slots: after_slots,
            cursor: candidate.cursor(),
            controlled: None,
        };
        let packets = crate::peer_publication::PacketPlan::region_content_with_spills(
            container_id,
            &after_env.content,
            &[],
            wire.limits,
        )
        .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        history.entries[history.length] = Some(InventoryClickEntry {
            key,
            published_state: next,
        });
        history.length += 1;
        candidate.commit();
        self.install_region_packets(packets, next, false, Some(history));
        Ok(LegacyInventoryTransition::Applied { state_id: next })
    }

    fn apply_legacy_nonclick(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        action: InventoryAction,
        reset_history: bool,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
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
        let candidate = owner
            .prepare_inventory(action)
            .map_err(LegacyPeerError::Model)?;
        let content = legacy_snapshot(
            wire.mapping,
            wire.tool,
            next,
            candidate.inventory(),
            candidate.cursor(),
        )?;
        let plan = crate::peer_publication::PacketPlan::inventory_resync(&content, wire.limits)
            .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        let mut reserved = self
            .state
            .reserve(plan)
            .map_err(|_| LegacyPeerError::Publication(HostPublicationError::OutputPending))?;
        candidate.commit();
        reserved.inventory_transition = Some((next, reset_history));
        reserved.publish();
        Ok(LegacyInventoryTransition::Applied { state_id: next })
    }
}

impl HostPeerProtocol {
    fn legacy_transact_action(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        action: InventoryAction,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
        current: bool,
        require_prediction: bool,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        use ironleaf_sim::inventory::InventoryLayout;
        let layout = owner.inventory_layout();
        let next =
            self.state
                .inventory_state
                .checked_add(1)
                .ok_or(LegacyPeerError::Publication(
                    HostPublicationError::CounterOverflow,
                ))?;
        let actor = owner.actor().map_err(LegacyPeerError::Actor)?;
        let count = actor.inventory.slots().len();
        let actual_layout = match count {
            36 => InventoryLayout::player_storage(),
            41 => InventoryLayout::player_custody(),
            _ => return Err(LegacyPeerError::Mapping),
        };
        if actual_layout != layout {
            return Err(LegacyPeerError::Mapping);
        }
        let mut before = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        before[..count].copy_from_slice(actor.inventory.slots());
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.state.inventory_clicks
        };
        let candidate = owner
            .prepare_inventory(action)
            .map_err(LegacyPeerError::Model)?;
        if candidate.inventory().slots().len() != count {
            return Err(LegacyPeerError::Mapping);
        }
        let mut after = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        after[..count].copy_from_slice(candidate.inventory().slots());
        let key = InventoryClickKey {
            base_state: request.state_id,
            action: InventoryClickAction::Transaction(action),
            owned_slots: count as u8,
            slots: after,
            cursor: candidate.cursor(),
            controlled: None,
        };
        let needs_prediction = !current || require_prediction || wire.tool.is_some();
        let refusal = if !current && history.contains(key) {
            Some(InventoryRefusal::Replay)
        } else if needs_prediction
            && !legacy_prediction_matches(
                wire.mapping,
                wire.tool,
                request,
                &before,
                &after,
                candidate.cursor(),
            )
        {
            Some(InventoryRefusal::PredictionMismatch)
        } else {
            None
        };
        if let Some(reason) = refusal {
            drop(candidate);
            return self.legacy_refuse(owner, wire, reason);
        }
        let content = legacy_snapshot(
            wire.mapping,
            wire.tool,
            next,
            candidate.inventory(),
            candidate.cursor(),
        )?;
        let plan = crate::peer_publication::PacketPlan::inventory_resync(&content, wire.limits)
            .map_err(|e| LegacyPeerError::Publication(HostPublicationError::Plan(e)))?;
        history.entries[history.length] = Some(InventoryClickEntry {
            key,
            published_state: next,
        });
        history.length += 1;
        let mut reserved = self
            .state
            .reserve(plan)
            .map_err(|_| LegacyPeerError::Publication(HostPublicationError::OutputPending))?;
        candidate.commit();
        *reserved.peer.inventory_clicks = history;
        reserved.inventory_transition = Some((next, false));
        reserved.publish();
        Ok(LegacyInventoryTransition::Applied { state_id: next })
    }
}

impl HostPeerProtocol {
    fn apply_legacy_drag(
        &mut self,
        owner: &mut crate::fractional_survival::FractionalSurvival,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        use ironleaf_java::play_inventory_request::{PredictedStack, damage_hash};
        use ironleaf_sim::inventory::InventoryLayout;
        if self.state.queued != 0 {
            return Err(LegacyPeerError::Publication(
                HostPublicationError::OutputPending,
            ));
        }
        let (policy, phase) = match request.button {
            0..=2 => (DistributionPolicy::EvenEach, request.button),
            4..=6 => (DistributionPolicy::OneEach, request.button - 4),
            _ => return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedMode),
        };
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
            return self.legacy_refuse(owner, wire, InventoryRefusal::UnsupportedComponents);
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
        if let Some(reason) = reason {
            return self.legacy_refuse(owner, wire, reason);
        }
        let Some(cursor) = owner.cursor() else {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragPhase);
        };
        let predicted = legacy_project_stack(wire.mapping, wire.tool, Some(cursor))
            .ok()
            .flatten()
            .map(|s| PredictedStack {
                item_id: s.item_id,
                count: u32::from(s.count),
                damage_hash: s.damage.map(damage_hash),
            });
        let unchanged = request.changed_mask == 0 && request.carried == predicted;
        if phase == 0 {
            if self.state.inventory_drag.is_some() || !unchanged {
                return self.legacy_refuse(owner, wire, InventoryRefusal::DragPhase);
            }
            self.state.inventory_drag = Some(InventoryDrag {
                policy,
                targets: DistributionTargets::EMPTY,
                inventory_revision: owner.inventory_session_revision(),
                wire_state: self.state.inventory_state,
                cursor,
                started_tick: wire.tick,
                controlled: None,
            });
            return Ok(LegacyInventoryTransition::DragCollected { targets: 0 });
        }
        let Some(mut drag) = self.state.inventory_drag else {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragPhase);
        };
        if drag.policy != policy
            || drag.inventory_revision != owner.inventory_session_revision()
            || drag.wire_state != self.state.inventory_state
            || drag.cursor != cursor
            || wire.tick.saturating_sub(drag.started_tick) > 200
            || drag.controlled.is_some()
        {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragInterrupted);
        }
        if phase == 1 {
            if !unchanged {
                return self.legacy_refuse(owner, wire, InventoryRefusal::PredictionMismatch);
            }
            let layout = owner.inventory_layout();
            let slot = if layout == InventoryLayout::player_custody() {
                InventoryLayout::player_custody_slot(request.slot)
            } else {
                InventoryLayout::player_menu_slot(request.slot)
            }
            .ok()
            .filter(|slot| layout.role(*slot).is_some());
            let Some(slot) = slot else {
                return self.legacy_refuse(owner, wire, InventoryRefusal::DragTarget);
            };
            let inventory = owner.actor().map_err(LegacyPeerError::Actor)?.inventory;
            let eligible = inventory.slots()[slot].is_none_or(|stack| {
                stack.same_item(cursor)
                    && stack.count() < stack.effective_max_count(inventory.max_count())
            });
            if !eligible || (!drag.targets.contains(slot) && drag.targets.len() >= cursor.count()) {
                return self.legacy_refuse(owner, wire, InventoryRefusal::DragTarget);
            }
            drag.targets
                .insert(slot)
                .map_err(|_| LegacyPeerError::Mapping)?;
            self.state.inventory_drag = Some(drag);
            return Ok(LegacyInventoryTransition::DragCollected {
                targets: drag.targets.len() as u8,
            });
        }
        if drag.targets.is_empty() {
            return self.legacy_refuse(owner, wire, InventoryRefusal::DragTarget);
        }
        self.legacy_transact_action(
            owner,
            InventoryAction::Distribute {
                targets: drag.targets,
                policy,
            },
            request,
            current,
            true,
            wire,
        )
    }
}

impl crate::fractional_survival::FractionalSurvival {
    /// Staged legacy dispatcher over the actual peer and visibility owner.
    pub fn apply_legacy_peer_inventory(
        &mut self,
        peer: &mut HostPeerProtocol,
        visible: &mut VisibleItems,
        input: LegacyInventoryInput<'_>,
        wire: LegacyWireContext,
    ) -> Result<LegacyInventoryTransition, LegacyPeerError> {
        let metadata = match &input {
            LegacyInventoryInput::Click(request) | LegacyInventoryInput::DeferredClose(request) => {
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
            LegacyInventoryInput::DeferredClose(_) => {
                peer.apply_legacy_close(self, visible, wire)?;
                peer.state.last_refusal = Some(InventoryRefusal::DeferredClose);
                peer.state.refusals = peer.state.refusals.saturating_add(1);
                Ok(LegacyInventoryTransition::Refused {
                    state_id: peer.state.inventory_state,
                    reason: InventoryRefusal::DeferredClose,
                })
            }
            LegacyInventoryInput::Click(request) => {
                if self.region_table().is_some() {
                    peer.apply_region_table_click(self, visible, request, wire)
                } else if (request.mode == 4 && matches!(request.button, 0 | 1))
                    || (matches!(request.mode, 0 | 1)
                        && request.slot == -999
                        && matches!(request.button, 0 | 1))
                {
                    peer.legacy_drop_request(self, visible, request, wire)
                        .map(|drop| match (drop.transition, drop.post_effect) {
                            (
                                LegacyInventoryTransition::Applied { state_id },
                                DropPostEffect::CancelMining,
                            ) => LegacyInventoryTransition::DropApplied { state_id },
                            (transition, _) => transition,
                        })
                } else if request.mode == 5 {
                    peer.apply_legacy_drag(self, request, wire)
                } else {
                    peer.apply_legacy_simple_click(self, visible, request, wire)
                }
            }
            LegacyInventoryInput::Close => peer.apply_legacy_close(self, visible, wire),
            LegacyInventoryInput::HandSwap { selected } => {
                let layout = self.inventory_layout();
                if layout.offhand_slot().is_none() {
                    return Err(LegacyPeerError::Unsupported);
                }
                let slot = layout.hotbar_slot(usize::from(selected)).map_err(|e| {
                    LegacyPeerError::Model(
                        crate::fractional_survival::FractionalError::InventoryTransaction(e),
                    )
                })?;
                peer.apply_legacy_nonclick(self, InventoryAction::SwapOffhand { slot }, true, wire)
            }
            LegacyInventoryInput::HeldDrop { selected, kind } => {
                let slot = self
                    .inventory_layout()
                    .hotbar_slot(usize::from(selected))
                    .map_err(|e| {
                        LegacyPeerError::Model(
                            crate::fractional_survival::FractionalError::InventoryTransaction(e),
                        )
                    })?;
                peer.legacy_transact_drop(
                    self,
                    visible,
                    InventorySource::Slot(slot),
                    matches!(kind, HeldDropKind::Stack),
                    None,
                    wire,
                )
                .map(|drop| match (drop.transition, drop.post_effect) {
                    (
                        LegacyInventoryTransition::Applied { state_id },
                        DropPostEffect::CancelMining,
                    ) => LegacyInventoryTransition::DropApplied { state_id },
                    (transition, _) => transition,
                })
            }
        };
        if matches!(&result, Ok(LegacyInventoryTransition::Refused { .. })) {
            peer.state.last_refusal_request = metadata;
        }
        result
    }
}

#[cfg(test)]
mod publication_tests {
    use super::*;
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::{ContainerContent, InventoryLimits, MENU_SLOTS};

    #[test]
    fn dropped_preparation_keeps_peer_and_published_selection_is_owned() -> Result<(), String> {
        let inventory_limits = InventoryLimits {
            maximum_payload_bytes: 512,
        };
        let gameplay_limits = GameplayLimits {
            maximum_payload_bytes: 64,
        };
        let content = ContainerContent {
            state_id: 3,
            slots: [None; MENU_SLOTS],
            carried: None,
        };
        let mut peer = HostPeerInitialization::reserve(None)
            .map_err(|e| format!("{e:?}"))?
            .initial_player(content, inventory_limits, gameplay_limits)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(peer.queued_outputs(), 2);
        assert!(matches!(
            peer.prepare_selected(2, inventory_limits),
            Err(HostPublicationError::OutputPending)
        ));
        while peer.pop_output().is_some() {}
        drop(
            peer.prepare_selected(2, inventory_limits)
                .map_err(|e| format!("{e:?}"))?,
        );
        assert_eq!(peer.queued_outputs(), 0);
        assert_eq!(peer.inventory_state(), 3);
        peer.prepare_selected(2, inventory_limits)
            .map_err(|e| format!("{e:?}"))?
            .publish();
        let packet = peer.pop_output().ok_or("selected")?;
        assert_eq!(
            packet.id,
            ironleaf_java::gameplay_inventory::InventoryPayload::Selected(2).id()
        );
        assert_eq!(peer.queued_outputs(), 0);
        Ok(())
    }

    #[test]
    fn quick_move_mode1_handles_hotbar_main_partial_merge_noop_mismatch_and_craft_batch()
    -> Result<(), String> {
        use crate::{
            actors::ActorState,
            edit_owner::ChunkEditor,
            flat_initialization::FlatContext,
            fractional_survival::{FractionalSessionParts, FractionalSurvival, ResourceModeConfig},
            mining_harvest::HarvestPolicy,
            mining_progress::MiningTiming,
            mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
            normal_region::{
                COBBLESTONE_ITEM, DIRT_ITEM, OAK_LOG_ITEM, OAK_PLANKS_ITEM, STONE,
                STONE_PICKAXE_ITEM, SURFACE, generate_full_depth_region, region_wire_item_id,
            },
            resource_custody::ResourceSessionSnapshot,
        };
        use ironleaf_java::play_inventory_request::{InventoryRequest, MENU_SLOTS, PredictedStack};
        use ironleaf_model::BlockPos;
        use ironleaf_sim::{
            ground_items::{GroundItems, GroundItemsSnapshot},
            inventory::{Inventory, InventorySession, Stack},
            player_motion::MotionProfile,
        };

        let show = |e: &dyn core::fmt::Debug| format!("{e:?}");
        let center = ironleaf_model::ChunkPos { x: 0, z: 0 };
        let editor = generate_full_depth_region(0, center).map_err(|e| show(&e))?;
        let mut stand = BlockPos { x: 8, y: 64, z: 8 };
        for y in (-63..318).rev() {
            if editor
                .block(BlockPos {
                    x: 8,
                    y: y - 1,
                    z: 8,
                })
                .is_ok_and(|s| s != crate::normal_region::AIR)
                && editor.block(BlockPos { x: 8, y, z: 8 }) == Ok(crate::normal_region::AIR)
                && editor.block(BlockPos {
                    x: 8,
                    y: y + 1,
                    z: 8,
                }) == Ok(crate::normal_region::AIR)
            {
                stand = BlockPos { x: 8, y, z: 8 };
                break;
            }
        }
        let mut inv = Inventory::new(41, 41, 64).map_err(|e| show(&e))?;
        inv.set_slot(0, Some(Stack::new(DIRT_ITEM, 50).map_err(|e| show(&e))?))
            .map_err(|e| show(&e))?;
        inv.set_slot(9, Some(Stack::new(DIRT_ITEM, 30).map_err(|e| show(&e))?))
            .map_err(|e| show(&e))?;
        for h in 1..9 {
            inv.set_slot(
                h,
                Some(Stack::new(COBBLESTONE_ITEM, 64).map_err(|e| show(&e))?),
            )
            .map_err(|e| show(&e))?;
        }
        let cursor = InventorySession::new();
        let profile =
            MiningResourceProfile::new(SURFACE, COBBLESTONE_ITEM, 64, STONE_PICKAXE_ITEM, 131)
                .map_err(|e| show(&e))?;
        let timing = MiningTiming::new(30, 15)
            .map_err(|e| show(&e))?
            .with_delayed_completion(30, 15)
            .map_err(|e| show(&e))?;
        let config = ResourceModeConfig::new(
            profile,
            timing,
            HarvestPolicy {
                wear_cost: 1,
                pickup_delay: 2,
                maximum_staged_slots: 41,
                maximum_staged_entries: 512,
            },
            64,
            1024,
            2.0,
        )
        .map_err(|e| show(&e))?
        .for_full_depth_region(&editor);
        let empty_ground = GroundItems::from_snapshot(
            &GroundItemsSnapshot {
                revision: 0,
                tick: 0,
                next_id: 1,
                entries: Vec::new(),
            },
            config.maximum_ground_items(),
            config.maximum_ground_units(),
        )
        .map_err(|e| show(&e))?;
        let ledger = MiningResources::fresh(
            profile,
            ResourceView {
                editor: &editor,
                inventory: &inv,
                cursor: cursor.cursor(),
                ground: empty_ground.items(),
            },
        )
        .map_err(|e| show(&e))?;
        let resources =
            ResourceSessionSnapshot::capture(&empty_ground, &ledger).map_err(|e| show(&e))?;
        let context = FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        };
        let motion_profile = MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(|e| show(&e))?;
        let mut survival = FractionalSurvival::restore_region_resource_mode(
            FractionalSessionParts {
                editor,
                actor: ActorState {
                    position: stand,
                    inventory: inv,
                },
                cursor,
                motion: None,
                resources: Some(resources),
            },
            context,
            config,
            Some((motion_profile, 0)),
            ledger.issued_wear(),
            ledger.broken_wear(),
        )
        .map_err(|e| show(&e))?;

        let mapping = GameplayMapping {
            default_state: crate::normal_region::AIR,
            fill_state: STONE,
            default_id: 0,
            fill_id: 14,
            item: COBBLESTONE_ITEM,
            item_id: 62,
        };
        let tool = Some(ToolProjection {
            item: STONE_PICKAXE_ITEM,
            item_id: ToolProjection::STONE_PICKAXE_26_3_ITEM_ID,
            durability: 131,
        });
        let limits = InventoryLimits {
            maximum_payload_bytes: 512,
        };
        let gameplay_limits = GameplayLimits {
            maximum_payload_bytes: 64,
        };
        let initial_content = legacy_snapshot(
            mapping,
            tool,
            0,
            survival.actor().map_err(|e| show(&e))?.inventory,
            survival.cursor(),
        )
        .map_err(|e| show(&e))?;
        let mut peer = HostPeerInitialization::reserve(None)
            .map_err(|e| show(&e))?
            .initial_player(initial_content, limits, gameplay_limits)
            .map_err(|e| show(&e))?;
        while peer.pop_output().is_some() {}
        let mut visible = VisibleItems::new(1);
        let wire = LegacyWireContext {
            mapping,
            tool,
            limits,
            tick: 0,
        };

        let make_req =
            |state_id: i32, slot: i16, button: i8, changes: &[(i16, Option<(i32, u32)>)]| {
                let mut predicted_slots = [None; MENU_SLOTS];
                let mut changed_mask = 0u64;
                for &(s, stack) in changes {
                    changed_mask |= 1u64 << (s as usize);
                    predicted_slots[s as usize] = stack.map(|(item_id, count)| PredictedStack {
                        item_id,
                        count,
                        damage_hash: None,
                    });
                }
                InventoryRequest {
                    state_id,
                    slot,
                    button,
                    mode: 1,
                    changed_slots: changes.len() as u8,
                    changed_mask,
                    predicted_slots,
                    carried: None,
                    opaque_components: false,
                }
            };

        let dirt_wire = region_wire_item_id(DIRT_ITEM).ok_or("dirt wire")?;
        let cobble_wire = 62;
        let log_wire = region_wire_item_id(OAK_LOG_ITEM).ok_or("log wire")?;

        // 1. Main (slot 9: 30 dirt) -> Hotbar (slot 36: 50 dirt) partial merge leaves 16 dirt in slot 9.
        let req1 = make_req(
            peer.inventory_state(),
            9,
            0,
            &[(9, Some((dirt_wire, 16))), (36, Some((dirt_wire, 64)))],
        );
        let t1 = survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&req1),
                wire,
            )
            .map_err(|e| show(&e))?;
        assert!(matches!(
            t1,
            LegacyInventoryTransition::Applied { state_id: 1 }
        ));
        while peer.pop_output().is_some() {}

        // 2. Full hotbar no-op on slot 9 (right-click quick-move button=1) advances state_id with 0 refusals.
        let req2 = make_req(peer.inventory_state(), 9, 1, &[]);
        let t2 = survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&req2),
                wire,
            )
            .map_err(|e| show(&e))?;
        assert!(matches!(
            t2,
            LegacyInventoryTransition::Applied { state_id: 2 }
        ));
        assert_eq!(peer.inventory_refusals(), 0);
        while peer.pop_output().is_some() {}

        // 3. Hotbar (slot 36: 64 dirt) -> Main empty slot 10 (merges into 9 first, remainder 16 into 10).
        let req3 = make_req(
            peer.inventory_state(),
            36,
            0,
            &[
                (36, None),
                (9, Some((dirt_wire, 64))),
                (10, Some((dirt_wire, 16))),
            ],
        );
        let t3 = survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&req3),
                wire,
            )
            .map_err(|e| show(&e))?;
        assert!(matches!(
            t3,
            LegacyInventoryTransition::Applied { state_id: 3 }
        ));
        while peer.pop_output().is_some() {}

        // 4. Prediction mismatch on QuickMove refuses with PredictionMismatch and emits full resync.
        let bad_req = make_req(peer.inventory_state(), 10, 0, &[(10, None)]);
        let t4 = survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&bad_req),
                wire,
            )
            .map_err(|e| show(&e))?;
        assert!(matches!(
            t4,
            LegacyInventoryTransition::Refused {
                reason: InventoryRefusal::PredictionMismatch,
                ..
            }
        ));
        while peer.pop_output().is_some() {}

        // 5. Empty craft-result shift-click (slot 0, mode 1, button 0) is a clean no-op (no UnsupportedMode!).
        let req_empty_craft = make_req(peer.inventory_state(), 0, 0, &[]);
        let t5 = survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&req_empty_craft),
                wire,
            )
            .map_err(|e| show(&e))?;
        assert!(matches!(t5, LegacyInventoryTransition::Applied { .. }));
        assert_ne!(
            peer.last_inventory_refusal(),
            Some(InventoryRefusal::UnsupportedMode)
        );
        while peer.pop_output().is_some() {}

        // 6. Craft-result shift-click (slot 0, mode 1, button 0) crafts 1 recipe per click into
        // inventory (matching region survival loop & yard cadence expectations) and becomes a
        // clean no-op once the grid is empty.
        let mut parts = survival.into_motion_session_parts().map_err(|e| show(&e))?;
        parts
            .actor
            .inventory
            .set_slot(36, Some(Stack::new(OAK_LOG_ITEM, 4).map_err(|e| show(&e))?))
            .map_err(|e| show(&e))?;
        let ledger2 = MiningResources::fresh(
            profile,
            ResourceView {
                editor: &parts.editor,
                inventory: &parts.actor.inventory,
                cursor: parts.cursor.cursor(),
                ground: empty_ground.items(),
            },
        )
        .map_err(|e| show(&e))?;
        let res2 =
            ResourceSessionSnapshot::capture(&empty_ground, &ledger2).map_err(|e| show(&e))?;
        parts.resources = Some(res2);
        let mut survival2 = FractionalSurvival::restore_region_resource_mode(
            parts,
            context,
            config,
            Some((motion_profile, 0)),
            ledger2.issued_wear(),
            ledger2.broken_wear(),
        )
        .map_err(|e| show(&e))?;
        for craft_idx in 1..=4_u32 {
            let req_craft = make_req(peer.inventory_state(), 0, 0, &[]);
            let t6 = survival2
                .apply_legacy_peer_inventory(
                    &mut peer,
                    &mut visible,
                    LegacyInventoryInput::Click(&req_craft),
                    wire,
                )
                .map_err(|e| show(&e))?;
            assert!(matches!(t6, LegacyInventoryTransition::Applied { .. }));
            let inv_after_craft = survival2.actor().map_err(|e| show(&e))?.inventory;
            let expected_logs = 4 - craft_idx;
            assert_eq!(
                inv_after_craft.slots()[36].map(|s| s.count()),
                (expected_logs > 0).then_some(expected_logs)
            );
            assert_eq!(
                inv_after_craft
                    .slots()
                    .iter()
                    .flatten()
                    .filter(|s| s.item() == OAK_PLANKS_ITEM)
                    .map(|s| s.count())
                    .sum::<u32>(),
                craft_idx * 4
            );
            while peer.pop_output().is_some() {}
        }
        let req_trailing_empty = make_req(peer.inventory_state(), 0, 0, &[]);
        let t6_noop = survival2
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&req_trailing_empty),
                wire,
            )
            .map_err(|e| show(&e))?;
        assert!(matches!(t6_noop, LegacyInventoryTransition::Applied { .. }));
        assert_ne!(
            peer.last_inventory_refusal(),
            Some(InventoryRefusal::UnsupportedMode)
        );
        while peer.pop_output().is_some() {}

        // 7. Craft grid (slot 1 -> main/hotbar) + full inventory craft-result no-op.
        let mut parts3 = survival2
            .into_motion_session_parts()
            .map_err(|e| show(&e))?;
        for slot in 0..36 {
            parts3
                .actor
                .inventory
                .set_slot(
                    slot,
                    Some(Stack::new(COBBLESTONE_ITEM, 64).map_err(|e| show(&e))?),
                )
                .map_err(|e| show(&e))?;
        }
        parts3
            .actor
            .inventory
            .set_slot(36, Some(Stack::new(OAK_LOG_ITEM, 2).map_err(|e| show(&e))?))
            .map_err(|e| show(&e))?;
        let ledger3 = MiningResources::fresh(
            profile,
            ResourceView {
                editor: &parts3.editor,
                inventory: &parts3.actor.inventory,
                cursor: parts3.cursor.cursor(),
                ground: empty_ground.items(),
            },
        )
        .map_err(|e| show(&e))?;
        parts3.resources =
            Some(ResourceSessionSnapshot::capture(&empty_ground, &ledger3).map_err(|e| show(&e))?);
        let mut survival3 = FractionalSurvival::restore_region_resource_mode(
            parts3,
            context,
            config,
            Some((motion_profile, 0)),
            ledger3.issued_wear(),
            ledger3.broken_wear(),
        )
        .map_err(|e| show(&e))?;
        // Crafting grid quick-move when storage is full is a clean no-op.
        let req_grid_noop = make_req(peer.inventory_state(), 1, 0, &[]);
        let t7 = survival3
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&req_grid_noop),
                wire,
            )
            .map_err(|e| show(&e))?;
        assert!(matches!(t7, LegacyInventoryTransition::Applied { .. }));
        while peer.pop_output().is_some() {}
        // Craft result quick-move when inventory is full is a clean no-op (no crash, no UnsupportedMode).
        let req_full_craft = make_req(peer.inventory_state(), 0, 0, &[]);
        let t8 = survival3
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&req_full_craft),
                wire,
            )
            .map_err(|e| show(&e))?;
        assert!(matches!(t8, LegacyInventoryTransition::Applied { .. }));
        assert_eq!(
            survival3.actor().map_err(|e| show(&e))?.inventory.slots()[36].map(Stack::count),
            Some(2)
        );
        let _ = (cobble_wire, log_wire, ChunkEditor::revision);
        Ok(())
    }
}
