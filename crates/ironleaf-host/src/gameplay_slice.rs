//! Original trusted-host payload/model bridge. This is not network admission.
//! Fixed payload handoff is not framing, socket delivery or authenticated send authority.
use crate::controlled_menu_binding::{
    ControlledContainerIdentity, ControlledMenuBinding, ControlledMenuPublication,
    MenuBindingLimits,
};
use crate::session_authority::{AuthorityError, OwnedSliceAuthority, SessionAuthority};
use crate::slice::{NetworkRefusal, OperatorIntent, SliceHost, SliceOutcome};
use crate::survival_projection::{
    ControlledMenuKind, ControlledMenuProjection, ControlledMenuRole, FiniteSurvivalBindings,
};
use crate::{
    motion_ingress::MotionIngress,
    motion_transaction::{CurrentCorrection, MotionTransactionError},
};
use ironleaf_integration::fractional_survival::{
    ControlledAction, ControlledMenuContext, ControlledRequest,
};
use ironleaf_integration::{
    action_sequence::{ActionDecision, ActionSequence, SequenceError},
    fractional_survival::{FractionalError, FractionalFailure},
    teleport_pending::{MotionStamp, PendingTeleport, TeleportPending, TeleportPendingError},
};
use ironleaf_java::{
    gameplay::{self, ClientboundGameplay, GameplayLimits, ServerboundGameplay},
    gameplay_inventory::{
        self, ContainerContent, ContainerSlot, InventoryLimits, InventoryPayload, InventoryStack,
        MENU_SLOTS,
    },
    packed_position, play_inventory_request,
    teleport::{self, TeleportAccept, TeleportCorrection, TeleportLimits, TeleportState},
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::ground_locomotion::{GroundControls, GroundMotionError, GroundMotionState};
use ironleaf_sim::inventory::{
    ClickButton, CollectionDirection, DistributionPolicy, DistributionTargets, Inventory,
    InventoryAction, InventoryLayout, InventorySource, ItemId, Stack,
};
#[path = "resource_gameplay.rs"]
mod resources;
use resources::ActionTracking;
pub use resources::MiningActionTrace;
#[expect(
    clippy::large_enum_variant,
    reason = "borrowed same-owner prepared guards stay inline so output admission and discard need no heap allocation"
)]
enum PreparedGameplayMotion<'a> {
    Plain(ironleaf_integration::fractional_survival::PreparedSurvivalMotion<'a>),
    Resource(ironleaf_integration::fractional_survival::PreparedSurvivalMiningMotion<'a>),
}
impl PreparedGameplayMotion<'_> {
    fn discard(self) {}
    fn preview(&self) -> ironleaf_integration::fractional_survival::SurvivalMotionReport {
        match self {
            Self::Plain(value) => value.preview(),
            Self::Resource(value) => value.preview(),
        }
    }
    fn commit(self) {
        match self {
            Self::Plain(value) => {
                value.commit();
            }
            Self::Resource(value) => {
                value.commit();
            }
        }
    }
}
#[path = "voluntary_drop.rs"]
mod voluntary_drop;

fn authority_motion(error: AuthorityError) -> GameplaySliceError {
    match error {
        AuthorityError::Model(error) => GameplaySliceError::Motion(error),
        AuthorityError::Controlled(error) => GameplaySliceError::Controlled(error),
        AuthorityError::Sequence(error) => GameplaySliceError::Sequence(error),
        AuthorityError::Correction(error) => motion_transaction_error(error),
        AuthorityError::Actor(_) => GameplaySliceError::ActorUnavailable,
        AuthorityError::Frozen => GameplaySliceError::AuthorityFrozen,
        AuthorityError::Identity => GameplaySliceError::AuthorityIdentity,
        AuthorityError::Policy => GameplaySliceError::AuthorityPolicy,
        AuthorityError::Source => GameplaySliceError::AuthoritySource,
        _ => GameplaySliceError::Unsupported,
    }
}
fn authority_inventory(error: AuthorityError) -> GameplaySliceError {
    match error {
        AuthorityError::Model(error) => GameplaySliceError::InventoryTransaction(error),
        other => authority_motion(other),
    }
}
fn client_crafting_refusal(error: &AuthorityError) -> bool {
    use ironleaf_integration::fractional_survival::ControlledError as C;
    use ironleaf_sim::{
        crafting::CraftError as R,
        inventory::{InventoryError as I, InventoryTransactionError as T, RecipeTakeError as K},
    };
    let transaction = |error: &T| {
        matches!(
            error,
            T::CursorReturnCapacity
                | T::CursorCountCapacity
                | T::EmptyCursor
                | T::CraftingReturnCapacity
        )
    };
    let inventory = |error: &I| {
        matches!(
            error,
            I::EmptySource
                | I::InsufficientCount
                | I::ItemMismatch
                | I::CountCapacity
                | I::ToolCountCapacity
        )
    };
    match error {
        AuthorityError::Controlled(C::Table | C::Context) => true,
        AuthorityError::Controlled(C::Transaction(error)) => transaction(error),
        AuthorityError::Controlled(C::Inventory(error)) => inventory(error),
        AuthorityError::Controlled(C::Recipe(
            K::CursorItem | K::OutputCapacity | K::Recipe(R::NoRecipe | R::OutputCapacity),
        )) => true,
        AuthorityError::Controlled(C::Recipe(K::Transaction(error))) => transaction(error),
        AuthorityError::Controlled(C::Recipe(
            K::Inventory(error) | K::Recipe(R::Inventory(error)),
        )) => inventory(error),
        _ => false,
    }
}
fn authority_legacy_failure(error: AuthorityError, correction: [f64; 3]) -> FractionalFailure {
    match error {
        AuthorityError::Action(error) => error,
        AuthorityError::Model(error) => FractionalFailure { error, correction },
        AuthorityError::Actor(error) => FractionalFailure {
            error: FractionalError::Actor(error),
            correction,
        },
        _ => FractionalFailure {
            error: FractionalError::Unsupported,
            correction,
        },
    }
}

fn motion_transaction_error(error: MotionTransactionError) -> GameplaySliceError {
    match error {
        MotionTransactionError::Model(error) => GameplaySliceError::Motion(error),
        MotionTransactionError::Pending(error) => GameplaySliceError::Pending(error),
        MotionTransactionError::Output(error) => error,
        MotionTransactionError::AckPosition | MotionTransactionError::AckRotation => {
            GameplaySliceError::Unsupported
        }
    }
}

pub const MAXIMUM_INPUTS: u16 = 256;
/// One harvest can publish a block, inventory and a complete four-packet entity
/// pairing bundle. Reserve the complete fixed plan before committing the model.
pub const OUTBOX_SLOTS: usize = 8;
pub const MAXIMUM_PIPELINED_INVENTORY_CLICKS: usize = 16;
pub const MAXIMUM_INVENTORY_DRAG_TICKS: u64 = 200;
pub const MAXIMUM_OWNED_INVENTORY_SLOTS: usize = 41;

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

/// Full server-derived semantic identity, with no hash collision ambiguity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InventoryClickAction {
    Transaction(InventoryAction),
    Controlled(ControlledAction),
    Drop { source: InventorySource, count: u32 },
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
    fn try_new() -> Result<Self, GameplaySliceError> {
        Self::try_with_reservation(1)
    }
    // Production requests exactly one element. The private test supplies an
    // impossible reservation to exercise the allocator's fallible error path.
    fn try_with_reservation(reservation: usize) -> Result<Self, GameplaySliceError> {
        let mut stored = Vec::new();
        stored
            .try_reserve_exact(reservation.max(1))
            .map_err(|_| GameplaySliceError::AllocationCapacity)?;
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

fn inventory_drag_phase(button: i8) -> Option<(DistributionPolicy, i8)> {
    match button {
        0..=2 => Some((DistributionPolicy::EvenEach, button)),
        4..=6 => Some((DistributionPolicy::OneEach, button - 4)),
        _ => None,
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
#[derive(Debug, Clone, Copy)]
pub struct GameplaySliceLimits {
    pub gameplay: GameplayLimits,
    pub inventory: InventoryLimits,
}
#[derive(Debug)]
pub enum GameplaySliceError {
    AllocationCapacity,
    AuthorityFrozen,
    AuthorityIdentity,
    AuthorityPolicy,
    AuthoritySource,
    Mapping,
    OutputPending,
    InputLimit,
    MotionQueueFull,
    CounterOverflow,
    ActorUnavailable,
    Unsupported,
    PendingPosition,
    Teleport(teleport::TeleportError),
    Pending(TeleportPendingError),
    Gameplay(gameplay::GameplayError),
    Inventory(gameplay_inventory::InventoryCodecError),
    Entity(ironleaf_java::item_entities::EntityCodecError),
    Sequence(SequenceError),
    InventoryRequest(play_inventory_request::InventoryRequestError),
    InventoryTransaction(FractionalError),
    Control(ironleaf_java::play_controls::ControlError),
    GroundMotion(GroundMotionError),
    Motion(FractionalError),
    Controlled(ironleaf_integration::fractional_survival::ControlledError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementDeferral {
    Loading,
    AwaitingCorrection,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementRefusal {
    GroundHeight,
    StepLimit,
    Collision,
    Boundary,
    NonFinite,
    ActionLimit,
    Other,
}
impl MovementRefusal {
    pub fn label(self) -> &'static str {
        match self {
            Self::GroundHeight => "ground-height",
            Self::StepLimit => "step-limit",
            Self::Collision => "collision",
            Self::Boundary => "chunk-boundary",
            Self::NonFinite => "nonfinite",
            Self::ActionLimit => "action-limit",
            Self::Other => "model-refused",
        }
    }
}
#[derive(Debug)]
pub enum GameplayReport {
    /// Position intent is bounded and retained for one trusted server step.
    /// This packet did not advance physics or publish a client-provided Y.
    MotionQueued {
        target: [f64; 3],
    },
    MotionAcknowledged {
        id: i32,
    },
    /// Valid envelope consumed without accepting any movement metadata or model
    /// effect. Loading/ACK custody remains unchanged; this is not a credit refund.
    DeferredMovement {
        reason: MovementDeferral,
    },
    Movement {
        result: Result<Option<SliceOutcome>, FractionalFailure>,
        position: [f64; 3],
        rotation: [f32; 2],
        flags: u8,
    },
    Selected(u8),
    /// A parsed inventory prediction was refused; the queued full snapshot owns
    /// all slot and carried-cursor correction bytes. No client claim is authority.
    InventoryRefused {
        state_id: i32,
        reason: InventoryRefusal,
    },
    InventoryApplied {
        state_id: i32,
    },
    InventoryDragCollected {
        targets: u8,
    },
    InventoryCloseDeferred,
    Teleport {
        result: Result<SliceOutcome, FractionalFailure>,
        pending_id: Option<i32>,
    },
    Action {
        sequence: i32,
        result: Result<Option<SliceOutcome>, ActionRefusal>,
    },
}

#[derive(Debug)]
pub enum ActionRefusal {
    Mining(ironleaf_integration::mining_progress::MiningRefusal),
    Controlled(ironleaf_integration::fractional_survival::ControlledError),
    Sequence(SequenceError),
    UnsupportedHand,
    UnsupportedItemUse,
    UnsupportedMiningConditions,
    SelectedEmptySlot,
    OffhandEmptySlot,
    UnsupportedPlacementItem,
    DeferredClose,
    DropUnavailable,
    PlayerBody,
    WorldBorder,
    TargetUnavailable,
    Model(FractionalFailure),
}

/// Fixed original payload custody, excluding packet ID/framing. Popping transfers
/// owned bytes to the trusted caller; it proves neither write nor peer receipt.
#[derive(Debug, Clone, Copy)]
pub struct OutputPacket {
    pub id: i32,
    bytes: [u8; 512],
    length: usize,
}
impl OutputPacket {
    const EMPTY: Self = Self {
        id: 0,
        bytes: [0; 512],
        length: 0,
    };
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    fn declared(id: i32, bytes: &[u8]) -> Result<Self, GameplaySliceError> {
        if id < 0 || bytes.len() > 512 {
            return Err(GameplaySliceError::Mapping);
        }
        let mut packet = Self { id, ..Self::EMPTY };
        packet.bytes[..bytes.len()].copy_from_slice(bytes);
        packet.length = bytes.len();
        Ok(packet)
    }
    fn inventory(
        value: &InventoryPayload,
        limits: InventoryLimits,
    ) -> Result<Self, GameplaySliceError> {
        let encoded = gameplay_inventory::encode_inventory_payload(value, limits)
            .map_err(GameplaySliceError::Inventory)?;
        let mut packet = Self {
            id: value.id(),
            ..Self::EMPTY
        };
        packet.bytes[..encoded.len()].copy_from_slice(&encoded);
        packet.length = encoded.len();
        Ok(packet)
    }
    /// Encode exactly the retained correction, including its owned velocity.
    /// The caller must still admit output before committing the pending owner.
    pub fn correction(pending: PendingTeleport) -> Result<Self, GameplaySliceError> {
        Self::correction_state(
            pending.id(),
            pending.position(),
            pending.rotation(),
            pending.velocity(),
        )
    }
    fn correction_state(
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
        velocity: [f64; 3],
    ) -> Result<Self, GameplaySliceError> {
        let encoded = teleport::encode_correction(
            TeleportCorrection {
                id,
                state: TeleportState {
                    position,
                    delta: velocity,
                    yaw: rotation[0],
                    pitch: rotation[1],
                },
                flags: 0,
            },
            TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(GameplaySliceError::Teleport)?;
        let mut packet = Self {
            id: teleport::CORRECTION_ID,
            ..Self::EMPTY
        };
        packet.bytes[..encoded.as_bytes().len()].copy_from_slice(encoded.as_bytes());
        packet.length = encoded.as_bytes().len();
        Ok(packet)
    }
    fn gameplay(
        value: ClientboundGameplay,
        limits: GameplayLimits,
    ) -> Result<Self, GameplaySliceError> {
        let encoded =
            gameplay::encode_clientbound(&value, limits).map_err(GameplaySliceError::Gameplay)?;
        let mut packet = Self {
            id: value.id(),
            ..Self::EMPTY
        };
        packet.bytes[..encoded.as_bytes().len()].copy_from_slice(encoded.as_bytes());
        packet.length = encoded.as_bytes().len();
        Ok(packet)
    }
    fn entity(
        value: ironleaf_java::item_entities::ItemEntityPacket,
    ) -> Result<Self, GameplaySliceError> {
        let encoded =
            ironleaf_java::item_entities::encode(value, 128).map_err(GameplaySliceError::Entity)?;
        let mut packet = Self {
            id: value.id(),
            ..Self::EMPTY
        };
        packet.bytes[..encoded.len()].copy_from_slice(&encoded);
        packet.length = encoded.len();
        Ok(packet)
    }
}

/// Explicit unqualified wire words for trusted-host composition. These words
/// establish no native registry, authentication or compatibility certificate.
#[derive(Debug, Clone, Copy)]
pub struct MenuWireDeclaration {
    open_clientbound: i32,
    close_clientbound: i32,
    close_serverbound: i32,
    table_menu_type: i32,
}
impl MenuWireDeclaration {
    pub fn new(
        open_clientbound: i32,
        close_clientbound: i32,
        close_serverbound: i32,
        table_menu_type: i32,
    ) -> Result<Self, GameplaySliceError> {
        if open_clientbound < 0
            || close_clientbound < 0
            || table_menu_type < 0
            || open_clientbound == close_clientbound
            || [0x12, 0x49, 0x6b].contains(&open_clientbound)
            || [0x12, 0x49, 0x6b].contains(&close_clientbound)
            || close_serverbound < 0
            || [
                0, 0x0b, 0x12, 0x1e, 0x1f, 0x20, 0x21, 0x28, 0x29, 0x2a, 0x2c, 0x2e, 0x2f, 0x3b,
                0x3c, 0x3d, 0x40,
            ]
            .contains(&close_serverbound)
        {
            return Err(GameplaySliceError::Mapping);
        }
        Ok(Self {
            open_clientbound,
            close_clientbound,
            close_serverbound,
            table_menu_type,
        })
    }
    fn lifecycle(
        self,
        publication: ControlledMenuPublication,
        open: bool,
    ) -> Result<OutputPacket, GameplaySliceError> {
        use ironleaf_java::menu_lifecycle::{
            self as codec, CloseContainer, MenuLifecycleLimits, OpenScreen,
        };
        let limits = MenuLifecycleLimits {
            maximum_payload_bytes: 512,
        };
        let bytes = if open {
            codec::encode_open_screen(
                OpenScreen {
                    container_id: publication.container_id(),
                    menu_type_id: self.table_menu_type,
                    literal_title: "Crafting",
                },
                limits,
            )
        } else {
            codec::encode_close_container(
                CloseContainer {
                    container_id: publication.container_id(),
                },
                limits,
            )
        }
        .map_err(|_| GameplaySliceError::Mapping)?;
        OutputPacket::declared(
            if open {
                self.open_clientbound
            } else {
                self.close_clientbound
            },
            &bytes,
        )
    }
}
#[derive(Debug)]
struct ControlledProtocol {
    binding: ControlledMenuBinding,
    bindings: FiniteSurvivalBindings,
    wire: MenuWireDeclaration,
}
/// Peer-local inventory and output custody; it owns no world or actor authority.
#[derive(Debug)]
struct PeerProtocol {
    inventory_state: i32,
    inventory_clicks: InventoryClickHistoryOwner,
    inventory_drag: Option<InventoryDrag>,
    outbox: [OutputPacket; OUTBOX_SLOTS],
    queued: usize,
}
/// Exclusive private reservation for one already-encoded inventory response.
/// It grants no transport, session or cross-peer authority.
#[must_use]
struct PreparedPeerInventoryOutput<'a> {
    peer: &'a mut PeerProtocol,
    packet: OutputPacket,
    history: InventoryClickHistory,
    state: i32,
}
impl PeerProtocol {
    fn reserve_inventory_output(
        &mut self,
        packet: OutputPacket,
        history: InventoryClickHistory,
        state: i32,
    ) -> Result<PreparedPeerInventoryOutput<'_>, GameplaySliceError> {
        if self.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        Ok(PreparedPeerInventoryOutput {
            peer: self,
            packet,
            history,
            state,
        })
    }
}
impl PreparedPeerInventoryOutput<'_> {
    fn commit(self) {
        *self.peer.inventory_clicks = self.history;
        self.peer.inventory_state = self.state;
        self.peer.inventory_drag = None;
        self.peer.outbox[0] = self.packet;
        self.peer.queued = 1;
    }
}
#[derive(Debug)]
pub struct GameplaySlice<A: SessionAuthority = OwnedSliceAuthority> {
    // Historical witness: later success does not erase the last refusal; this
    // need not identify the most recent frame or a later terminal error.
    last_movement_refusal: Option<MovementRefusal>,
    last_mining_action: Option<MiningActionTrace>,
    mining_actions: u16,
    host: A,
    controlled: Option<ControlledProtocol>,
    locomotion: Locomotion,
    mapping: GameplayMapping,
    tool: Option<ToolProjection>,
    player_entity: i32,
    visible_drops: [u64; 256],
    visible_count: usize,
    limits: GameplaySliceLimits,
    sequence: ActionTracking,
    teleport: TeleportPending,
    rotation: [f32; 2],
    flags: u8,
    selected: u8,
    peer: PeerProtocol,
    last_inventory_refusal: Option<InventoryRefusal>,
    last_inventory_refusal_request: Option<InventoryRefusalRequest>,
    inventory_refusals: u16,
    close_pending: bool,
    inputs: u32,
}
#[derive(Debug)]
enum Locomotion {
    Ground(GroundMotionState),
    Motion(MotionIngress),
}
impl Locomotion {
    fn tick(&self) -> u64 {
        match self {
            Self::Ground(owner) => owner.tick(),
            Self::Motion(owner) => owner.stamp().tick,
        }
    }
    fn controls(&self) -> GroundControls {
        match self {
            Self::Ground(owner) => owner.controls(),
            Self::Motion(owner) => owner.stamp().snapshot.controls,
        }
    }
    fn ground_mut(&mut self) -> Result<&mut GroundMotionState, GameplaySliceError> {
        match self {
            Self::Ground(owner) => Ok(owner),
            Self::Motion(_) => Err(GameplaySliceError::Unsupported),
        }
    }
}
impl GameplaySlice {
    #[allow(clippy::result_large_err)]
    pub fn into_session_parts(
        self,
    ) -> Result<
        ironleaf_integration::fractional_survival::FractionalSessionParts,
        ironleaf_integration::fractional_survival::FractionalRetirementFailure,
    > {
        self.host.into_motion_session_parts()
    }
    /// Consuming terminal transfer, never an acknowledgement or save.
    #[allow(clippy::result_large_err)]
    pub fn into_world_editor(
        mut self,
    ) -> Result<ironleaf_integration::edit_owner::ChunkEditor, Self> {
        match self.host.into_world_editor() {
            Ok(editor) => Ok(editor),
            Err(host) => {
                self.host = host;
                Err(self)
            }
        }
    }
    pub fn new(
        host: SliceHost,
        mapping: GameplayMapping,
        limits: GameplaySliceLimits,
    ) -> Result<Self, GameplaySliceError> {
        // Explicit constructors keep legacy and motion modes from downgrading.
        if host.motion_snapshot().is_some() || host.resource_config().is_some() {
            return Err(GameplaySliceError::Unsupported);
        }
        Self::validate_mapping(&host, mapping)?;
        let ground =
            GroundMotionState::new(host.position(), 0).map_err(GameplaySliceError::GroundMotion)?;
        ground
            .validate_body(|cell| host.editor().block(cell) != Ok(mapping.default_state))
            .map_err(GameplaySliceError::GroundMotion)?;
        Self::build(
            host,
            mapping,
            limits,
            Locomotion::Ground(ground),
            None,
            None,
        )
    }
    /// Trusted explicit mode only. The host must already own a validated motion
    /// model/profile; this constructor selects no profile or native activation.
    pub fn new_motion(
        host: SliceHost,
        mapping: GameplayMapping,
        limits: GameplaySliceLimits,
    ) -> Result<Self, GameplaySliceError> {
        if host.resource_config().is_some() {
            return Err(GameplaySliceError::Unsupported);
        }
        let snapshot = host
            .motion_snapshot()
            .ok_or(GameplaySliceError::Unsupported)?;
        let tick = host.motion_tick().ok_or(GameplaySliceError::Unsupported)?;
        Self::build(
            host,
            mapping,
            limits,
            Locomotion::Motion(MotionIngress::new(MotionStamp { snapshot, tick })),
            None,
            None,
        )
    }
    pub fn host(&self) -> &SliceHost {
        &self.host
    }
}
impl<A: SessionAuthority> GameplaySlice<A> {
    /// Trusted lower composition only. All external IDs remain explicit
    /// declarations; the native factory must separately qualify its bindings.
    pub fn new_controlled_motion(
        host: A,
        bindings: FiniteSurvivalBindings,
        wire: MenuWireDeclaration,
        limits: GameplaySliceLimits,
        player_entity: i32,
    ) -> Result<Self, GameplaySliceError> {
        host.check_mutation().map_err(authority_motion)?;
        if player_entity <= 0 {
            return Err(GameplaySliceError::Mapping);
        }
        let view = host
            .borrow_controlled_snapshot()
            .map_err(authority_motion)?;
        if view.config().profile() != bindings.profile() || view.ground().items().len() > 256 {
            return Err(GameplaySliceError::Mapping);
        }
        let retained = view.context() == ControlledMenuContext::RetainedTable;
        if !matches!(
            view.context(),
            ControlledMenuContext::Player | ControlledMenuContext::RetainedTable
        ) {
            return Err(GameplaySliceError::Mapping);
        }
        let states = bindings.profile().states();
        let mapping = GameplayMapping {
            default_state: states[0],
            fill_state: host.fill_state(),
            default_id: bindings
                .block_id(states[0])
                .map_err(|_| GameplaySliceError::Mapping)?,
            fill_id: bindings
                .block_id(host.fill_state())
                .map_err(|_| GameplaySliceError::Mapping)?,
            item: host.starter_item(),
            item_id: bindings
                .stack(Stack::new(host.starter_item(), 1).map_err(|_| GameplaySliceError::Mapping)?)
                .map_err(|_| GameplaySliceError::Mapping)?
                .item_id,
        };
        let progress = host
            .controlled_mining_progress()
            .map_err(authority_motion)?;
        let snapshot = host
            .motion_snapshot()
            .ok_or(GameplaySliceError::Unsupported)?;
        let tick = host.motion_tick().ok_or(GameplaySliceError::Unsupported)?;
        drop(view);
        let mut binding = ControlledMenuBinding::new(MenuBindingLimits::default())
            .map_err(|_| GameplaySliceError::Mapping)?;
        let initial = binding.current().map_err(|_| GameplaySliceError::Mapping)?;
        let recovery_open = if retained {
            let publication = binding
                .prepare_open_recovery(initial)
                .map_err(|_| GameplaySliceError::Mapping)?;
            let packet = wire.lifecycle(publication.publication(), true)?;
            // This new connection is not visible yet; construction failure drops
            // metadata without changing the resident model or retained custody.
            publication.commit();
            Some(packet)
        } else {
            None
        };
        let mut owner = Self::build_mode(
            host,
            mapping,
            limits,
            Locomotion::Motion(MotionIngress::new(MotionStamp { snapshot, tick })),
            Some(progress),
            None,
            Some(ControlledProtocol {
                binding,
                bindings,
                wire,
            }),
        )?;
        owner.player_entity = player_entity;
        if let Some(open) = recovery_open {
            let inventory = owner.peer.outbox[0];
            let selected = owner.peer.outbox[1];
            owner.install(&[open, inventory, selected]);
        }
        Ok(owner)
    }
    fn controlled_content(
        projection: &ControlledMenuProjection,
        stamp: ControlledMenuPublication,
        limits: InventoryLimits,
    ) -> Result<OutputPacket, GameplaySliceError> {
        let bytes = gameplay_inventory::encode_container_content(
            &gameplay_inventory::ContainerContentEnvelope {
                container_id: stamp.container_id(),
                content: ContainerContent {
                    state_id: stamp.state_id(),
                    slots: *projection.slots(),
                    carried: projection.cursor(),
                },
            },
            limits,
        )
        .map_err(GameplaySliceError::Inventory)?;
        OutputPacket::declared(0x12, &bytes)
    }
    fn controlled_projection(&self) -> Result<ControlledMenuProjection, GameplaySliceError> {
        let controlled = self
            .controlled
            .as_ref()
            .ok_or(GameplaySliceError::Unsupported)?;
        let stamp = controlled
            .binding
            .current()
            .map_err(|_| GameplaySliceError::Mapping)?;
        let view = self
            .host
            .borrow_controlled_snapshot()
            .map_err(authority_motion)?;
        if stamp.kind() == ControlledMenuKind::Recovery {
            controlled.bindings.project_recovery_current(&view)
        } else {
            controlled.bindings.project_current(&view)
        }
        .map_err(|_| GameplaySliceError::Mapping)
    }
    pub(crate) fn close_packet_id(&self) -> i32 {
        self.controlled
            .as_ref()
            .map_or(0x13, |controlled| controlled.wire.close_serverbound)
    }
    fn controlled_close(&mut self) -> Result<GameplayReport, GameplaySliceError> {
        let view = self
            .host
            .borrow_controlled_snapshot()
            .map_err(authority_motion)?;
        if view.context() == ControlledMenuContext::RetainedTable && !view.table().is_empty() {
            drop(view);
            return self.refuse_inventory(InventoryRefusal::DeferredClose);
        }
        drop(view);
        let request = self.host.controlled_request().map_err(authority_motion)?;
        let controlled = self
            .controlled
            .as_mut()
            .ok_or(GameplaySliceError::Unsupported)?;
        let stamp = controlled
            .binding
            .current()
            .map_err(|_| GameplaySliceError::Mapping)?;
        let candidate = self
            .host
            .prepare_controlled_inventory(request, ControlledAction::Close)
            .map_err(authority_inventory)?;
        let projection = controlled
            .bindings
            .project_prepared(&candidate)
            .map_err(|_| GameplaySliceError::Mapping)?;
        let publication = match stamp.kind() {
            ControlledMenuKind::Player => controlled.binding.prepare_publication(stamp),
            ControlledMenuKind::Table => controlled.binding.prepare_close_table(stamp),
            ControlledMenuKind::Recovery => controlled.binding.prepare_close_recovery(stamp),
        }
        .map_err(|_| GameplaySliceError::Mapping)?;
        let next = publication.publication();
        let content = Self::controlled_content(&projection, next, self.limits.inventory)?;
        let close = if stamp.kind() != ControlledMenuKind::Player {
            Some(controlled.wire.lifecycle(stamp, false)?)
        } else {
            None
        };
        candidate.commit();
        publication.commit();
        self.sequence.cancel_mining();
        self.peer.inventory_state = next.state_id();
        *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
        self.close_pending = false;
        if let Some(close) = close {
            self.install(&[close, content]);
        } else {
            self.install(&[content]);
        }
        Ok(GameplayReport::InventoryApplied {
            state_id: next.state_id(),
        })
    }
    fn controlled_click(
        &mut self,
        request: &play_inventory_request::InventoryRequest,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if self.close_pending {
            return self.refuse_inventory(InventoryRefusal::DeferredClose);
        }
        if request.opaque_components {
            return self.refuse_inventory(InventoryRefusal::UnsupportedComponents);
        }
        if let Some(reason) = self.inventory_base_refusal(request.state_id) {
            return self.refuse_inventory(reason);
        }
        let before = self.controlled_projection()?;
        if request.mode == 5 {
            return self.controlled_drag_request(request, &before);
        }
        if self.peer.inventory_drag.is_some() {
            return self.refuse_inventory(InventoryRefusal::DragInterrupted);
        }
        let role = usize::try_from(request.slot)
            .ok()
            .and_then(|slot| before.role(slot));
        let slot = Self::controlled_inventory_slot(role);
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
            return self.refuse_inventory(InventoryRefusal::UnsupportedMode);
        };
        self.controlled_transact_click(action, request, &before)
    }
    fn controlled_inventory_slot(role: Option<ControlledMenuRole>) -> Option<usize> {
        match role {
            Some(ControlledMenuRole::PlayerInput(cell)) => Some(36 + cell),
            Some(ControlledMenuRole::TableInput(cell)) => Some(41 + cell),
            Some(ControlledMenuRole::Storage(slot) | ControlledMenuRole::Hotbar(slot)) => {
                Some(slot)
            }
            Some(ControlledMenuRole::Offhand) => Some(40),
            _ => None,
        }
    }
    fn controlled_prediction(
        stack: Option<InventoryStack>,
    ) -> Option<play_inventory_request::PredictedStack> {
        stack.map(|stack| play_inventory_request::PredictedStack {
            item_id: stack.item_id,
            count: u32::from(stack.count),
            damage_hash: stack.damage.map(play_inventory_request::damage_hash),
        })
    }
    /// Retains only item-free intent. All custody changes use the existing
    /// controlled transaction/publication suffix, including derived recipe output.
    fn controlled_drag_request(
        &mut self,
        request: &play_inventory_request::InventoryRequest,
        before: &ControlledMenuProjection,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let Some((policy, phase)) = inventory_drag_phase(request.button) else {
            return self.refuse_inventory(InventoryRefusal::UnsupportedMode);
        };
        let model_request = self.host.controlled_request().map_err(authority_motion)?;
        let identity = self
            .controlled
            .as_ref()
            .ok_or(GameplaySliceError::Unsupported)?
            .binding
            .current()
            .map_err(|_| GameplaySliceError::Mapping)?
            .identity();
        let view = self
            .host
            .borrow_controlled_snapshot()
            .map_err(authority_motion)?;
        let cursor = view.menu().cursor();
        drop(view);
        let Some(cursor) = cursor else {
            return self.refuse_inventory(InventoryRefusal::DragPhase);
        };
        let unchanged = request.changed_mask == 0
            && request.carried == Self::controlled_prediction(before.cursor());
        if phase == 0 {
            if self.peer.inventory_drag.is_some() || !unchanged {
                return self.refuse_inventory(InventoryRefusal::DragPhase);
            }
            self.peer.inventory_drag = Some(InventoryDrag {
                policy,
                targets: DistributionTargets::EMPTY,
                inventory_revision: model_request.menu_revision,
                wire_state: self.peer.inventory_state,
                cursor,
                started_tick: self.locomotion.tick(),
                controlled: Some((model_request, identity)),
            });
            return Ok(GameplayReport::InventoryDragCollected { targets: 0 });
        }
        let Some(mut drag) = self.peer.inventory_drag else {
            return self.refuse_inventory(InventoryRefusal::DragPhase);
        };
        if drag.policy != policy
            || drag.controlled != Some((model_request, identity))
            || drag.inventory_revision != model_request.menu_revision
            || drag.wire_state != self.peer.inventory_state
            || drag.cursor != cursor
            || self.locomotion.tick().saturating_sub(drag.started_tick)
                > MAXIMUM_INVENTORY_DRAG_TICKS
        {
            return self.refuse_inventory(InventoryRefusal::DragInterrupted);
        }
        if phase == 1 {
            if !unchanged {
                return self.refuse_inventory(InventoryRefusal::PredictionMismatch);
            }
            let role = usize::try_from(request.slot)
                .ok()
                .and_then(|slot| before.role(slot));
            let Some(slot) = Self::controlled_inventory_slot(role) else {
                return self.refuse_inventory(InventoryRefusal::DragTarget);
            };
            if before.kind() == ControlledMenuKind::Recovery
                && matches!(role, Some(ControlledMenuRole::TableInput(_)))
            {
                return self.refuse_inventory(InventoryRefusal::RecoveryPolicy);
            }
            let view = self
                .host
                .borrow_controlled_snapshot()
                .map_err(authority_motion)?;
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
                return self.refuse_inventory(InventoryRefusal::DragTarget);
            }
            drag.targets
                .insert(slot)
                .map_err(|_| GameplaySliceError::Mapping)?;
            self.peer.inventory_drag = Some(drag);
            return Ok(GameplayReport::InventoryDragCollected {
                targets: drag.targets.len() as u8,
            });
        }
        if drag.targets.is_empty() {
            return self.refuse_inventory(InventoryRefusal::DragTarget);
        }
        self.controlled_transact_click(
            ControlledAction::Inventory(InventoryAction::Distribute {
                targets: drag.targets,
                policy,
            }),
            request,
            before,
        )
    }
    fn controlled_transact_click(
        &mut self,
        action: ControlledAction,
        request: &play_inventory_request::InventoryRequest,
        before: &ControlledMenuProjection,
    ) -> Result<GameplayReport, GameplaySliceError> {
        self.controlled_transact_inventory(action, Some((request, before)))
    }
    /// A hand control has no container prediction. Both input paths still borrow
    /// the same inventory/publication guards through the complete encoded output.
    fn controlled_transact_inventory(
        &mut self,
        action: ControlledAction,
        click: Option<(
            &play_inventory_request::InventoryRequest,
            &ControlledMenuProjection,
        )>,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let current =
            click.is_none_or(|(request, _)| request.state_id == self.peer.inventory_state);
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.peer.inventory_clicks
        };
        if click.is_some() && history.length == MAXIMUM_PIPELINED_INVENTORY_CLICKS {
            return self.refuse_inventory(InventoryRefusal::HistoryExhausted);
        }
        let model_request = self.host.controlled_request().map_err(authority_motion)?;
        let controlled = self
            .controlled
            .as_mut()
            .ok_or(GameplaySliceError::Unsupported)?;
        let stamp = controlled
            .binding
            .current()
            .map_err(|_| GameplaySliceError::Mapping)?;
        let candidate = match self
            .host
            .prepare_controlled_inventory(model_request, action)
        {
            Ok(candidate) => candidate,
            Err(error) if click.is_some() && client_crafting_refusal(&error) => {
                let reason = if stamp.kind() == ControlledMenuKind::Recovery
                    && matches!(
                        error,
                        AuthorityError::Controlled(
                            ironleaf_integration::fractional_survival::ControlledError::Table
                        )
                    ) {
                    InventoryRefusal::RecoveryPolicy
                } else {
                    InventoryRefusal::UnsupportedMode
                };
                return self.refuse_inventory(reason);
            }
            Err(error) => return Err(authority_inventory(error)),
        };
        let projection = if stamp.kind() == ControlledMenuKind::Recovery {
            controlled.bindings.project_recovery_prepared(&candidate)
        } else {
            controlled.bindings.project_prepared(&candidate)
        }
        .map_err(|_| GameplaySliceError::Mapping)?;
        let key = if let Some((request, before)) = click {
            let mut slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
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
                        .map_err(|_| GameplaySliceError::Mapping)?
                        .map(|recipe| recipe.output),
                }),
            };
            let predicted = Self::controlled_prediction;
            let mut mask = 0u64;
            let mut matches = request.carried == predicted(projection.cursor());
            for (slot, (before, after)) in before.slots().iter().zip(projection.slots()).enumerate()
            {
                if before != after {
                    mask |= 1u64 << slot;
                    matches &= request.predicted_slots[slot] == predicted(*after);
                }
            }
            matches &= request.changed_mask == mask;
            let refused = if !current && history.contains(key) {
                Some(InventoryRefusal::Replay)
            } else if !matches {
                Some(InventoryRefusal::PredictionMismatch)
            } else {
                None
            };
            if let Some(reason) = refused {
                drop(candidate);
                return self.refuse_inventory(reason);
            }
            Some(key)
        } else {
            None
        };
        let publication = controlled
            .binding
            .prepare_publication(stamp)
            .map_err(|_| GameplaySliceError::Mapping)?;
        let next = publication.publication();
        let packet = Self::controlled_content(&projection, next, self.limits.inventory)?;
        if let Some(key) = key {
            history.entries[history.length] = Some(InventoryClickEntry {
                key,
                published_state: next.state_id(),
            });
            history.length += 1;
        }
        // Infallible synchronous suffix: no encoding/allocation/checkpoint after
        // the first owner commit; both guards still borrow the original owners.
        candidate.commit();
        publication.commit();
        self.sequence.cancel_mining();
        self.peer.inventory_drag = None;
        *self.peer.inventory_clicks = history;
        self.peer.inventory_state = next.state_id();
        self.install(&[packet]);
        Ok(GameplayReport::InventoryApplied {
            state_id: next.state_id(),
        })
    }
    /// Borrow actual controlled custody for bounded trusted-host observation.
    /// This grants no mutation, identity, checkpoint or publication permission.
    pub fn controlled_snapshot(
        &self,
    ) -> Result<ironleaf_integration::fractional_survival::ControlledSnapshot<'_>, GameplaySliceError>
    {
        self.host
            .borrow_controlled_snapshot()
            .map_err(authority_motion)
    }
    pub(crate) fn end_on_closed_release(
        &mut self,
        proof: crate::diagnostic_connection::ClosedReleaseProof<'_, A>,
    ) -> Result<(), GameplaySliceError> {
        self.host
            .end_on_closed_release(proof)
            .map_err(authority_motion)
    }
    pub(crate) fn session_policy(&self) -> ironleaf_session_policy::SessionPolicy {
        self.host.policy()
    }
    fn build(
        host: A,
        mapping: GameplayMapping,
        limits: GameplaySliceLimits,
        locomotion: Locomotion,
        mining: Option<ironleaf_integration::mining_progress::MiningProgress>,
        tool: Option<ToolProjection>,
    ) -> Result<Self, GameplaySliceError> {
        Self::build_mode(host, mapping, limits, locomotion, mining, tool, None)
    }
    fn build_mode(
        host: A,
        mapping: GameplayMapping,
        limits: GameplaySliceLimits,
        locomotion: Locomotion,
        mining: Option<ironleaf_integration::mining_progress::MiningProgress>,
        tool: Option<ToolProjection>,
        controlled: Option<ControlledProtocol>,
    ) -> Result<Self, GameplaySliceError> {
        Self::validate_mapping(&host, mapping)?;
        let inventory_clicks = InventoryClickHistoryOwner::try_new()?;
        let owner = Self {
            host,
            controlled,
            locomotion,
            mapping,
            tool,
            player_entity: 1,
            visible_drops: [0; 256],
            visible_count: 0,
            limits,
            sequence: mining.map_or_else(
                || ActionTracking::Legacy(ActionSequence::new()),
                ActionTracking::Resource,
            ),
            teleport: TeleportPending::new(),
            last_movement_refusal: None,
            last_mining_action: None,
            mining_actions: 0,
            rotation: [0.0; 2],
            flags: 0,
            selected: 0,
            peer: PeerProtocol {
                inventory_state: 0,
                inventory_clicks,
                inventory_drag: None,
                outbox: [OutputPacket::EMPTY; OUTBOX_SLOTS],
                queued: 0,
            },
            last_inventory_refusal: None,
            last_inventory_refusal_request: None,
            inventory_refusals: 0,
            close_pending: false,
            inputs: 0,
        };
        let count = owner.count()?;
        let initial_state = owner
            .controlled
            .as_ref()
            .map(|controlled| {
                controlled
                    .binding
                    .current()
                    .map(|stamp| stamp.state_id())
                    .map_err(|_| GameplaySliceError::Mapping)
            })
            .transpose()?
            .unwrap_or(0);
        let snapshot = owner.snapshot(initial_state, count)?;
        let selected = OutputPacket::inventory(&InventoryPayload::Selected(0), limits.inventory)?;
        OutputPacket::gameplay(ClientboundGameplay::Acknowledgement(0), limits.gameplay)?;
        let mut owner = owner;
        owner.peer.inventory_state = initial_state;
        owner.install(&[snapshot, selected]);
        Ok(owner)
    }
    fn validate_mapping(host: &A, mapping: GameplayMapping) -> Result<(), GameplaySliceError> {
        if mapping.default_state != host.editor().default_state()
            || mapping.fill_state != host.fill_state()
            || mapping.item != host.starter_item()
            || mapping.default_id < 0
            || mapping.fill_id < 0
            || mapping.item_id < 0
            || mapping.default_id == mapping.fill_id
        {
            return Err(GameplaySliceError::Mapping);
        }
        Ok(())
    }
    pub fn mapping(&self) -> GameplayMapping {
        self.mapping
    }
    pub fn tool_projection(&self) -> Option<ToolProjection> {
        self.tool
    }
    pub fn ground_controls(&self) -> GroundControls {
        self.locomotion.controls()
    }
    pub fn ground_tick(&self) -> u64 {
        self.locomotion.tick()
    }
    pub(crate) fn trusted_ground_input(&mut self, flags: u8) -> Result<(), GameplaySliceError> {
        self.host.check_mutation().map_err(authority_motion)?;
        if self.peer.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        if self.inputs >= self.host.policy().model_inputs() {
            return Err(GameplaySliceError::InputLimit);
        }
        if flags & 0x80 != 0 {
            return Err(GameplaySliceError::Unsupported);
        }
        let controls = GroundControls {
            crouching: flags & 32 != 0,
            sprinting: flags & 64 != 0,
            jump_requested: flags & 16 != 0,
        };
        self.accept_controls(controls)?;
        self.inputs += 1;
        Ok(())
    }
    pub(crate) fn trusted_sprint(&mut self, active: bool) -> Result<(), GameplaySliceError> {
        self.host.check_mutation().map_err(authority_motion)?;
        if self.peer.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        if self.inputs >= self.host.policy().model_inputs() {
            return Err(GameplaySliceError::InputLimit);
        }
        let mut controls = match &self.locomotion {
            Locomotion::Motion(owner) => owner
                .deferred_controls()
                .unwrap_or(owner.stamp().snapshot.controls),
            Locomotion::Ground(owner) => owner.controls(),
        };
        controls.sprinting = active;
        self.accept_controls(controls)?;
        self.inputs += 1;
        Ok(())
    }
    fn accept_controls(&mut self, controls: GroundControls) -> Result<(), GameplaySliceError> {
        if matches!(self.locomotion, Locomotion::Motion(_)) {
            self.owned_motion_stamp()?;
        }
        match &mut self.locomotion {
            Locomotion::Ground(owner) => {
                owner
                    .validate_controls(controls, |cell| {
                        self.host.editor().block(cell) != Ok(self.mapping.default_state)
                    })
                    .map_err(GameplaySliceError::GroundMotion)?;
                owner.set_controls(controls);
            }
            Locomotion::Motion(owner) => {
                // The correction stamp must remain exact until its ACK. Keep
                // only the latest input intent; it grants no impulse or time.
                if self.teleport.pending().is_some() {
                    owner.defer_controls(controls);
                } else {
                    let report = self
                        .host
                        .prepare_motion_controls(controls)
                        .map_err(authority_motion)?
                        .commit();
                    owner.remember(MotionStamp {
                        snapshot: report.snapshot,
                        tick: report.tick,
                    });
                    owner.clear_deferred_controls();
                }
            }
        }
        Ok(())
    }
    fn owned_motion_stamp(&self) -> Result<MotionStamp, GameplaySliceError> {
        let snapshot = self
            .host
            .motion_snapshot()
            .ok_or(GameplaySliceError::Unsupported)?;
        let tick = self
            .host
            .motion_tick()
            .ok_or(GameplaySliceError::Unsupported)?;
        let Locomotion::Motion(ingress) = &self.locomotion else {
            return Err(GameplaySliceError::Unsupported);
        };
        if ingress.stamp().tick != tick || ingress.stamp().snapshot.controls != snapshot.controls {
            return Err(GameplaySliceError::Unsupported);
        }
        Ok(MotionStamp { snapshot, tick })
    }
    pub fn rotation(&self) -> [f32; 2] {
        self.rotation
    }
    pub fn flags(&self) -> u8 {
        self.flags
    }
    pub fn selected(&self) -> u8 {
        self.selected
    }
    pub fn inventory_state(&self) -> i32 {
        self.peer.inventory_state
    }
    /// Historical fixed category only; no item contents or client hashes.
    pub fn last_inventory_refusal(&self) -> Option<InventoryRefusal> {
        self.last_inventory_refusal
    }
    pub fn inventory_refusals(&self) -> u16 {
        self.inventory_refusals
    }
    pub fn last_inventory_refusal_request(&self) -> Option<InventoryRefusalRequest> {
        self.last_inventory_refusal_request
    }
    pub fn accepted_inputs(&self) -> u32 {
        self.inputs
    }
    pub fn pending_ack(&self) -> Option<i32> {
        self.sequence.pending_ack()
    }
    pub fn pending_teleport(&self) -> Option<PendingTeleport> {
        self.teleport.pending()
    }
    pub fn queued_outputs(&self) -> usize {
        self.peer.queued
    }
    /// An already reserved trusted interval still owes its physics portion.
    /// This flag is not loading, network receipt or an additional elapsed tick.
    pub fn tick_pending(&self) -> bool {
        matches!(&self.locomotion, Locomotion::Motion(ingress) if ingress.owed_tick().is_some())
    }
    pub fn last_movement_refusal(&self) -> Option<MovementRefusal> {
        self.last_movement_refusal
    }
    pub fn pop_output(&mut self) -> Option<OutputPacket> {
        if self.peer.queued == 0 {
            return None;
        }
        let first = self.peer.outbox[0];
        self.peer.outbox.copy_within(1..self.peer.queued, 0);
        self.peer.queued -= 1;
        self.peer.outbox[self.peer.queued] = OutputPacket::EMPTY;
        Some(first)
    }
    pub fn network_input(&self, input: &[u8]) -> Result<(), NetworkRefusal> {
        match self.host.network_input(input) {
            Err(AuthorityError::Network(error)) => Err(error),
            _ => Err(NetworkRefusal::AuthenticationUnavailable),
        }
    }
    fn install(&mut self, packets: &[OutputPacket]) {
        // Private callers only: empty queue and fixed <=8 packet plans preflighted.
        // Any published correction or other response interrupts item-free drag
        // intent. Output preparation failure never reaches this publication.
        self.peer.inventory_drag = None;
        self.peer.outbox[..packets.len()].copy_from_slice(packets);
        self.peer.queued = packets.len();
    }
    fn count(&self) -> Result<u8, GameplaySliceError> {
        if let Some(controlled) = &self.controlled {
            let actor = self.host.actor().map_err(authority_motion)?;
            return actor.inventory.slots()[usize::from(self.selected)]
                .map(|stack| {
                    controlled
                        .bindings
                        .stack(stack)
                        .map(|stack| stack.count)
                        .map_err(|_| GameplaySliceError::Mapping)
                })
                .unwrap_or(Ok(0));
        }
        let actor = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?;
        let layout = Self::layout_for_slots(actor.inventory.slots().len())?;
        if self.host.inventory_layout() != layout {
            return Err(GameplaySliceError::Mapping);
        }
        match actor.inventory.slots()[usize::from(self.selected)] {
            None => Ok(0),
            Some(stack)
                if stack.item() == self.mapping.item
                    && stack.count() <= u32::from(gameplay_inventory::MAXIMUM_STACK_COUNT)
                    && stack.wear().is_none() =>
            {
                Ok(stack.count() as u8)
            }
            Some(stack) if Self::project_stack(self.mapping, self.tool, Some(stack))?.is_some() => {
                Ok(0)
            }
            _ => Err(GameplaySliceError::Mapping),
        }
    }
    fn layout_for_slots(count: usize) -> Result<InventoryLayout, GameplaySliceError> {
        match count {
            36 => Ok(InventoryLayout::player_storage()),
            41 => Ok(InventoryLayout::player_custody()),
            _ => Err(GameplaySliceError::Mapping),
        }
    }
    fn inventory_slot(
        &self,
        menu: i16,
    ) -> Result<usize, ironleaf_sim::inventory::InventoryTransactionError> {
        let layout = self.host.inventory_layout();
        let slot = if layout == InventoryLayout::player_custody() {
            InventoryLayout::player_custody_slot(menu)?
        } else {
            InventoryLayout::player_menu_slot(menu)?
        };
        if layout.role(slot).is_none() {
            return Err(ironleaf_sim::inventory::InventoryTransactionError::UnsupportedSlot);
        }
        Ok(slot)
    }
    fn project_stack(
        mapping: GameplayMapping,
        tool: Option<ToolProjection>,
        stack: Option<Stack>,
    ) -> Result<Option<InventoryStack>, GameplaySliceError> {
        match stack {
            None => Ok(None),
            Some(s)
                if s.item() == mapping.item
                    && s.count() <= u32::from(gameplay_inventory::MAXIMUM_STACK_COUNT)
                    && s.wear().is_none() =>
            {
                Ok(Some(InventoryStack {
                    count: s.count() as u8,
                    item_id: mapping.item_id,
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
                let tool = tool.ok_or(GameplaySliceError::Mapping)?;
                let wear = s.wear().ok_or(GameplaySliceError::Mapping)?;
                Ok(Some(InventoryStack {
                    count: 1,
                    item_id: tool.item_id,
                    damage: (wear.damage() != 0).then_some(wear.damage()),
                }))
            }
            _ => Err(GameplaySliceError::Mapping),
        }
    }
    fn snapshot_for(
        mapping: GameplayMapping,
        tool: Option<ToolProjection>,
        limits: InventoryLimits,
        state: i32,
        inventory: &Inventory,
        cursor: Option<Stack>,
    ) -> Result<OutputPacket, GameplaySliceError> {
        Self::layout_for_slots(inventory.slots().len())?;
        let mut slots = [None; MENU_SLOTS];
        for (index, stack) in inventory.slots().iter().copied().enumerate() {
            let menu = InventoryLayout::player_custody_menu_index(index)
                .map_err(|_| GameplaySliceError::Mapping)? as usize;
            slots[menu] = Self::project_stack(mapping, tool, stack)?;
        }
        OutputPacket::inventory(
            &InventoryPayload::Content(ContainerContent {
                state_id: state,
                slots,
                carried: Self::project_stack(mapping, tool, cursor)?,
            }),
            limits,
        )
    }
    fn snapshot(&self, state: i32, _count: u8) -> Result<OutputPacket, GameplaySliceError> {
        if let Some(controlled) = &self.controlled {
            let stamp = controlled
                .binding
                .current()
                .map_err(|_| GameplaySliceError::Mapping)?;
            if stamp.state_id() != state {
                return Err(GameplaySliceError::Mapping);
            }
            let view = self
                .host
                .borrow_controlled_snapshot()
                .map_err(authority_motion)?;
            let projection = if stamp.kind() == ControlledMenuKind::Recovery {
                controlled.bindings.project_recovery_current(&view)
            } else {
                controlled.bindings.project_current(&view)
            }
            .map_err(|_| GameplaySliceError::Mapping)?;
            return Self::controlled_content(&projection, stamp, self.limits.inventory);
        }
        let actor = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?;
        Self::snapshot_for(
            self.mapping,
            self.tool,
            self.limits.inventory,
            state,
            actor.inventory,
            self.host.cursor(),
        )
    }
    fn transact_inventory(
        &mut self,
        action: InventoryAction,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if self.controlled.is_some() {
            return if action == InventoryAction::Close {
                self.controlled_close()
            } else {
                Err(GameplaySliceError::Unsupported)
            };
        }
        let state = self
            .peer
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let mapping = self.mapping;
        let tool = self.tool;
        let limits = self.limits.inventory;
        let candidate = self
            .host
            .prepare_inventory(action)
            .map_err(authority_inventory)?;
        let packet = Self::snapshot_for(
            mapping,
            tool,
            limits,
            state,
            candidate.inventory(),
            candidate.cursor(),
        )?;
        candidate.commit();
        self.peer.inventory_state = state;
        self.install(&[packet]);
        Ok(GameplayReport::InventoryApplied { state_id: state })
    }
    fn inventory_request(
        &mut self,
        request: play_inventory_request::InventoryRequest,
    ) -> Result<GameplayReport, GameplaySliceError> {
        // A close deferred by movement custody predates this reopened-menu
        // request. Settle it first: executing the new click now would let the
        // next tick apply the old close to a newly picked-up cursor. The old
        // snapshot cannot authorize a transaction after this close publication.
        if self.close_pending {
            self.transact_inventory(InventoryAction::Close)?;
            self.close_pending = false;
            self.last_inventory_refusal = Some(InventoryRefusal::DeferredClose);
            self.inventory_refusals = self.inventory_refusals.saturating_add(1);
            return Ok(GameplayReport::InventoryRefused {
                state_id: self.peer.inventory_state,
                reason: InventoryRefusal::DeferredClose,
            });
        }
        if request.mode == 5 {
            return self.drag_request(&request);
        }
        if (request.mode == 4 && matches!(request.button, 0 | 1))
            || (matches!(request.mode, 0 | 1)
                && request.slot == -999
                && matches!(request.button, 0 | 1))
        {
            return self.drop_request(&request);
        }
        let slot = self.inventory_slot(request.slot).ok();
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
            (2, 40, Some(slot)) if self.host.inventory_layout().offhand_slot().is_some() => {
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
            return self.refuse_inventory(if slot.is_none() {
                InventoryRefusal::UnsupportedSlot
            } else {
                InventoryRefusal::UnsupportedMode
            });
        };
        // Claims never install components. Refuse this unsupported profile even
        // for current-state clicks, instead of silently performing a plain-item
        // action while discarding the client's nonempty component patch.
        if self.unsupported_components(&request) {
            return self.refuse_inventory(InventoryRefusal::UnsupportedComponents);
        }
        if let Some(reason) = self.inventory_base_refusal(request.state_id) {
            return self.refuse_inventory(reason);
        }
        // A non-drag input interrupts an active gesture without collecting on
        // that same input. Correction preflight still precedes interruption.
        if request.mode == 6 && self.peer.inventory_drag.is_some() {
            return self.refuse_inventory(InventoryRefusal::DragInterrupted);
        }
        self.transact_click(
            action,
            &request,
            request.state_id == self.peer.inventory_state,
            matches!(request.mode, 1 | 6) || matches!(action, InventoryAction::SwapOffhand { .. }),
        )
    }
    fn inventory_base_refusal(&self, state: i32) -> Option<InventoryRefusal> {
        if state == self.peer.inventory_state {
            None
        } else if state > self.peer.inventory_state {
            Some(InventoryRefusal::FutureState)
        } else if !self
            .peer
            .inventory_clicks
            .continues(self.peer.inventory_state)
            || !self.peer.inventory_clicks.knows_base(state)
        {
            Some(InventoryRefusal::UnknownOrExpiredState)
        } else if self.peer.inventory_clicks.length == MAXIMUM_PIPELINED_INVENTORY_CLICKS {
            Some(InventoryRefusal::HistoryExhausted)
        } else {
            None
        }
    }
    /// Mode5 phase scalars are finite maintainer-observed facts. This implements
    /// the original controlled EvenEach/OneEach policy; final predictions must
    /// match the server candidate even at a current wire state. No creative fill.
    fn drag_request(
        &mut self,
        request: &play_inventory_request::InventoryRequest,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let Some((policy, phase)) = inventory_drag_phase(request.button) else {
            return self.refuse_inventory(InventoryRefusal::UnsupportedMode);
        };
        if self.unsupported_components(request) {
            return self.refuse_inventory(InventoryRefusal::UnsupportedComponents);
        }
        if let Some(reason) = self.inventory_base_refusal(request.state_id) {
            return self.refuse_inventory(reason);
        }
        let Some(cursor) = self.host.cursor() else {
            return self.refuse_inventory(InventoryRefusal::DragPhase);
        };
        let unchanged_prediction = request.changed_mask == 0
            && request.carried == Self::predict_stack(self.mapping, self.tool, Some(cursor));
        if phase == 0 {
            // Start/end do not select a destination. Accept the structurally
            // decoded sentinel or menu scalar without inventing a -999-only rule.
            if self.peer.inventory_drag.is_some() || !unchanged_prediction {
                return self.refuse_inventory(InventoryRefusal::DragPhase);
            }
            self.peer.inventory_drag = Some(InventoryDrag {
                policy,
                targets: DistributionTargets::EMPTY,
                inventory_revision: self.host.inventory_session_revision(),
                wire_state: self.peer.inventory_state,
                cursor,
                started_tick: self.locomotion.tick(),
                controlled: None,
            });
            return Ok(GameplayReport::InventoryDragCollected { targets: 0 });
        }
        let Some(mut drag) = self.peer.inventory_drag else {
            return self.refuse_inventory(InventoryRefusal::DragPhase);
        };
        if drag.policy != policy
            || drag.inventory_revision != self.host.inventory_session_revision()
            || drag.wire_state != self.peer.inventory_state
            || drag.cursor != cursor
            || self.locomotion.tick().saturating_sub(drag.started_tick)
                > MAXIMUM_INVENTORY_DRAG_TICKS
        {
            return self.refuse_inventory(InventoryRefusal::DragInterrupted);
        }
        if phase == 1 {
            if !unchanged_prediction {
                return self.refuse_inventory(InventoryRefusal::PredictionMismatch);
            }
            let Ok(slot) = self.inventory_slot(request.slot) else {
                return self.refuse_inventory(InventoryRefusal::DragTarget);
            };
            let inventory = self
                .host
                .actor()
                .map_err(|_| GameplaySliceError::ActorUnavailable)?
                .inventory;
            let eligible = inventory.slots()[slot].is_none_or(|stack| {
                stack.same_item(cursor)
                    && stack.count() < stack.effective_max_count(inventory.max_count())
            });
            if !eligible || (!drag.targets.contains(slot) && drag.targets.len() >= cursor.count()) {
                return self.refuse_inventory(InventoryRefusal::DragTarget);
            }
            // Both exact owned layouts remain below the model's 256 target cap.
            if drag.targets.insert(slot).is_err() {
                return Err(GameplaySliceError::Mapping);
            }
            self.peer.inventory_drag = Some(drag);
            return Ok(GameplayReport::InventoryDragCollected {
                targets: drag.targets.len() as u8,
            });
        }
        if drag.targets.is_empty() {
            return self.refuse_inventory(InventoryRefusal::DragTarget);
        }
        self.transact_click(
            InventoryAction::Distribute {
                targets: drag.targets,
                policy,
            },
            request,
            request.state_id == self.peer.inventory_state,
            true,
        )
    }
    fn refuse_inventory(
        &mut self,
        reason: InventoryRefusal,
    ) -> Result<GameplayReport, GameplaySliceError> {
        self.resync_inventory()?;
        self.last_inventory_refusal = Some(reason);
        self.inventory_refusals = self.inventory_refusals.saturating_add(1);
        Ok(GameplayReport::InventoryRefused {
            state_id: self.peer.inventory_state,
            reason,
        })
    }

    /// An old state may identify a click pipelined before the prior snapshot was
    /// received. It never grants execution by itself: exact component-free
    /// postconditions must match the candidate derived from current server state,
    /// and this complete semantic operation must not have executed in the window.
    /// A current-state click starts a new window; nonclick state publication or
    /// refusal expires every old base. At most16 entries are retained, no eviction.
    fn transact_click(
        &mut self,
        action: InventoryAction,
        request: &play_inventory_request::InventoryRequest,
        current: bool,
        require_prediction: bool,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let state = self
            .peer
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let before = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .inventory
            .slots();
        let layout = Self::layout_for_slots(before.len())?;
        if layout != self.host.inventory_layout() {
            return Err(GameplaySliceError::Mapping);
        }
        let owned_slots = before.len();
        let mut before_slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        before_slots[..owned_slots].copy_from_slice(before);
        let mapping = self.mapping;
        let tool = self.tool;
        let mut history = if current {
            InventoryClickHistory::EMPTY
        } else {
            *self.peer.inventory_clicks
        };
        let candidate = self
            .host
            .prepare_inventory(action)
            .map_err(authority_inventory)?;
        if candidate.inventory().slots().len() != owned_slots {
            return Err(GameplaySliceError::Mapping);
        }
        let mut slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        slots[..owned_slots].copy_from_slice(candidate.inventory().slots());
        let key = InventoryClickKey {
            base_state: request.state_id,
            action: InventoryClickAction::Transaction(action),
            owned_slots: owned_slots as u8,
            slots,
            cursor: candidate.cursor(),
            controlled: None,
        };
        let refused = if !current && history.contains(key) {
            Some(InventoryRefusal::Replay)
        } else if (!current || require_prediction || tool.is_some())
            && !Self::prediction_matches(
                mapping,
                tool,
                request,
                &before_slots,
                &slots,
                candidate.cursor(),
            )
        {
            Some(InventoryRefusal::PredictionMismatch)
        } else {
            None
        };
        if let Some(reason) = refused {
            drop(candidate);
            return self.refuse_inventory(reason);
        }
        let packet = Self::snapshot_for(
            mapping,
            tool,
            self.limits.inventory,
            state,
            candidate.inventory(),
            candidate.cursor(),
        )?;
        history.entries[history.length] = Some(InventoryClickEntry {
            key,
            published_state: state,
        });
        history.length += 1;
        // Reserve this peer's existing fixed outbox and history before model publication.
        let reserved = self.peer.reserve_inventory_output(packet, history, state)?;
        candidate.commit();
        reserved.commit();
        Ok(GameplayReport::InventoryApplied { state_id: state })
    }
    fn prediction_matches(
        mapping: GameplayMapping,
        tool: Option<ToolProjection>,
        request: &play_inventory_request::InventoryRequest,
        before: &[Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
        after: &[Option<Stack>; MAXIMUM_OWNED_INVENTORY_SLOTS],
        cursor: Option<Stack>,
    ) -> bool {
        if request.opaque_components {
            return false;
        }
        let project = |stack| Self::predict_stack(mapping, tool, stack);
        if request.carried != project(cursor) {
            return false;
        }
        let mut changed_mask = 0u64;
        for (index, (before, after)) in before.iter().zip(after).enumerate() {
            if before != after {
                let Ok(menu) = InventoryLayout::player_custody_menu_index(index) else {
                    return false;
                };
                let menu = menu as usize;
                changed_mask |= 1u64 << menu;
                if request.predicted_slots[menu] != project(*after) {
                    return false;
                }
            }
        }
        request.changed_mask == changed_mask
    }
    fn unsupported_components(&self, request: &play_inventory_request::InventoryRequest) -> bool {
        request.opaque_components
            || (self.tool.is_none()
                && request
                    .predicted_slots
                    .iter()
                    .copied()
                    .chain([request.carried])
                    .flatten()
                    .any(|s| s.damage_hash.is_some()))
    }
    fn predict_stack(
        mapping: GameplayMapping,
        tool: Option<ToolProjection>,
        stack: Option<Stack>,
    ) -> Option<play_inventory_request::PredictedStack> {
        Self::project_stack(mapping, tool, stack)
            .ok()
            .flatten()
            .map(|s| play_inventory_request::PredictedStack {
                item_id: s.item_id,
                count: u32::from(s.count),
                damage_hash: s.damage.map(play_inventory_request::damage_hash),
            })
    }
    /// Explicit listener tick only: a maximum receipt sequence, never success.
    /// Preencode before consuming the pending receipt.
    fn current_motion_correction(
        &mut self,
        intent: CurrentCorrection,
    ) -> Result<i32, GameplaySliceError> {
        self.owned_motion_stamp()?;
        let (packet, pending) = self
            .host
            .prepare_current_correction(&mut self.teleport, self.rotation, intent)
            .map_err(authority_motion)?
            .commit();
        if let Locomotion::Motion(ingress) = &mut self.locomotion {
            ingress.clear_horizontal();
        }
        self.install(&[packet]);
        Ok(pending.id())
    }
    fn motion_acknowledge(
        &mut self,
        value: TeleportAccept,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let stamp = self.owned_motion_stamp()?;
        let ar = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let wr = self.host.editor().revision();
        let deferred = match &self.locomotion {
            Locomotion::Motion(ingress) => ingress.deferred_controls(),
            Locomotion::Ground(_) => None,
        };
        let result: Result<_, GameplaySliceError> = (|| {
            if value.position.map(f64::to_bits) != stamp.snapshot.position.map(f64::to_bits)
                || !value.yaw.is_finite()
                || !value.pitch.is_finite()
            {
                return Err(GameplaySliceError::Unsupported);
            }
            let ack = self
                .teleport
                .stage_motion_ack(value.id, ar, wr, stamp)
                .map_err(GameplaySliceError::Pending)?;
            let controls = deferred
                .map(|controls| self.host.prepare_motion_controls(controls))
                .transpose()
                .map_err(authority_motion)?;
            // Both the exact ACK and retained input are staged before either
            // publishes. Failed stance validation leaves all owners unchanged.
            let report = controls.map(|candidate| candidate.commit());
            ack.commit();
            Ok(report)
        })();
        match result {
            Ok(report) => {
                if let Locomotion::Motion(ingress) = &mut self.locomotion {
                    if let Some(report) = report {
                        ingress.remember(MotionStamp {
                            snapshot: report.snapshot,
                            tick: report.tick,
                        });
                    }
                    ingress.clear_deferred_controls();
                }
                self.rotation = [value.yaw, value.pitch.clamp(-90.0, 90.0)];
                Ok(GameplayReport::MotionAcknowledged { id: value.id })
            }
            Err(_) => {
                let id = self.current_motion_correction(CurrentCorrection::Replacement)?;
                Ok(GameplayReport::Teleport {
                    result: Err(FractionalFailure {
                        error: FractionalError::Unsupported,
                        correction: self.host.position(),
                    }),
                    pending_id: Some(id),
                })
            }
        }
    }
    fn motion_movement(
        &mut self,
        value: gameplay::Movement,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let stamp = self.owned_motion_stamp()?;
        let Some(target) = value.position else {
            if let Some(rotation) = value.rotation {
                self.rotation = [rotation[0], rotation[1].clamp(-90.0, 90.0)];
            }
            self.flags = value.flags;
            return Ok(GameplayReport::Movement {
                result: Ok(None),
                position: self.host.position(),
                rotation: self.rotation,
                flags: self.flags,
            });
        };
        let ar = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let wr = self.host.editor().revision();
        let ordered = self.controlled.is_some() || self.host.resource_config().is_some();
        let queued_origin = if ordered {
            match &self.locomotion {
                Locomotion::Motion(ingress) => ingress.last_position(),
                Locomotion::Ground(_) => None,
            }
        } else {
            None
        };
        if let Some(origin) = queued_origin {
            // Validate the finite segment against the preceding retained intent.
            // It grants no physics. Actual geometry/Y is checked by the earned
            // core step when this position reaches the front of the window.
            let distance = (target[0] - origin[0]).hypot(target[2] - origin[2]);
            if distance > stamp.snapshot.controls.distance_per_tick() {
                self.last_movement_refusal = Some(MovementRefusal::StepLimit);
                self.current_motion_correction(CurrentCorrection::Initial)?;
                return Ok(GameplayReport::Movement {
                    result: Err(FractionalFailure {
                        error: FractionalError::Unsupported,
                        correction: self.host.position(),
                    }),
                    position: self.host.position(),
                    rotation: self.rotation,
                    flags: self.flags,
                });
            }
        }
        let next_tick = stamp
            .tick
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        // Read-only prediction: dropping this prepared model grants no physics
        // time, actor change or jump consumption, even under packet flooding.
        let refusal = if queued_origin.is_some() {
            None
        } else {
            let predicted = self
                .host
                .prepare_motion_step(
                    ar,
                    wr,
                    next_tick,
                    [
                        target[0] - stamp.snapshot.position[0],
                        target[2] - stamp.snapshot.position[2],
                    ],
                    256,
                )
                .map(|prepared| prepared.preview());
            match predicted {
                Err(_) => Some(MovementRefusal::StepLimit),
                Ok(report) => {
                    let position = report.motion.snapshot.position;
                    let horizontal_matches = (target[0] - position[0]).abs() <= 1e-7
                        && (target[2] - position[2]).abs() <= 1e-7;
                    let vertical_matches = match &self.locomotion {
                        Locomotion::Motion(ingress) => {
                            ingress.accepts_vertical(target[1], position[1])
                        }
                        Locomotion::Ground(_) => false,
                    };
                    if !horizontal_matches {
                        Some(MovementRefusal::Collision)
                    } else if !vertical_matches {
                        Some(MovementRefusal::GroundHeight)
                    } else {
                        None
                    }
                }
            }
        };
        if let Some(reason) = refusal {
            self.last_movement_refusal = Some(reason);
            self.current_motion_correction(CurrentCorrection::Initial)?;
            return Ok(GameplayReport::Movement {
                result: Err(FractionalFailure {
                    error: FractionalError::Unsupported,
                    correction: self.host.position(),
                }),
                position: self.host.position(),
                rotation: self.rotation,
                flags: self.flags,
            });
        }
        if let Locomotion::Motion(ingress) = &mut self.locomotion {
            let accepted = if ordered {
                ingress.queue_position(target)
            } else {
                ingress.coalesce_position(target)
            };
            if !accepted {
                return Err(GameplaySliceError::MotionQueueFull);
            }
        }
        if let Some(rotation) = value.rotation {
            self.rotation = [rotation[0], rotation[1].clamp(-90.0, 90.0)];
        }
        self.flags = value.flags;
        Ok(GameplayReport::MotionQueued { target })
    }
    fn motion_tick(&mut self) -> Result<bool, GameplaySliceError> {
        // These checks precede every model/control change. Loading remains gated
        // by CandidateBootstrap; direct callers also cannot tick through ACK.
        if self.teleport.pending().is_some() {
            return Err(GameplaySliceError::PendingPosition);
        }
        let stamp = self.owned_motion_stamp()?;
        if self.close_pending {
            let next = stamp
                .tick
                .checked_add(1)
                .ok_or(GameplaySliceError::CounterOverflow)?;
            // Deferred close is its own complete inventory/output transaction.
            // A backpressured close grants no physics interval or catch-up.
            self.transact_inventory(InventoryAction::Close)?;
            self.close_pending = false;
            if let Locomotion::Motion(ingress) = &mut self.locomotion {
                ingress.owe_tick(next);
            }
            return Ok(true);
        }
        let intent = match &self.locomotion {
            Locomotion::Motion(ingress) => ingress.pending_motion(),
            Locomotion::Ground(_) => None,
        };
        let requested = intent.map(|intent| intent.position());
        let retained_controls =
            if self.controlled.is_some() || self.host.resource_config().is_some() {
                intent.map(|intent| intent.controls())
            } else {
                None
            };
        let horizontal = requested.map_or([0.0; 2], |p| {
            [
                p[0] - stamp.snapshot.position[0],
                p[2] - stamp.snapshot.position[2],
            ]
        });
        if horizontal[0].hypot(horizontal[1])
            > retained_controls
                .unwrap_or(stamp.snapshot.controls)
                .distance_per_tick()
        {
            self.last_movement_refusal = Some(MovementRefusal::StepLimit);
            self.current_motion_correction(CurrentCorrection::Initial)?;
            return Ok(true);
        }
        let receipt = self.sequence.pending_ack();
        let acknowledgement = receipt
            .map(|sequence| {
                OutputPacket::gameplay(
                    ClientboundGameplay::Acknowledgement(sequence),
                    self.limits.gameplay,
                )
            })
            .transpose()?;
        let ar = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let wr = self.host.editor().revision();
        let next_tick = stamp
            .tick
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let movement = match &mut self.sequence {
            ActionTracking::Resource(progress) if self.controlled.is_some() => self
                .host
                .prepare_controlled_motion_step_with_mining(
                    progress,
                    (ar, wr),
                    next_tick,
                    horizontal,
                    256,
                    retained_controls,
                )
                .map(PreparedGameplayMotion::Resource),
            ActionTracking::Resource(progress) => self
                .host
                .prepare_motion_step_with_mining(
                    progress,
                    (ar, wr),
                    next_tick,
                    horizontal,
                    256,
                    retained_controls,
                )
                .map(PreparedGameplayMotion::Resource),
            ActionTracking::Legacy(_) => self
                .host
                .prepare_motion_step(ar, wr, next_tick, horizontal, 256)
                .map(PreparedGameplayMotion::Plain),
        }
        .map_err(authority_motion)?;
        let report = movement.preview();
        let vertical_matches = requested.is_none_or(|target| match &self.locomotion {
            Locomotion::Motion(ingress) => {
                ingress.accepts_vertical(target[1], report.motion.snapshot.position[1])
            }
            Locomotion::Ground(_) => false,
        });
        if !vertical_matches {
            movement.discard();
            self.last_movement_refusal = Some(MovementRefusal::GroundHeight);
            self.current_motion_correction(CurrentCorrection::Initial)?;
            return Ok(true);
        }
        let p = report.motion.snapshot.position;
        let clipped = requested.is_some_and(|target| {
            (p[0] - target[0]).abs() > 1e-7 || (p[2] - target[2]).abs() > 1e-7
        });
        let correction = if clipped {
            let candidate = self
                .teleport
                .stage_motion_new(
                    MotionStamp {
                        snapshot: report.motion.snapshot,
                        tick: report.motion.tick,
                    },
                    self.rotation,
                    report.actor_revision,
                    report.world_revision,
                )
                .map_err(GameplaySliceError::Pending)?;
            let packet = OutputPacket::correction(candidate.pending())?;
            Some((candidate, packet))
        } else {
            None
        };
        // Everything fallible is complete. The fixed outbox has room for these
        // two packets, and every prepared owner is exclusively borrowed.
        movement.commit();
        let mut packets = [OutputPacket::EMPTY; 2];
        let mut count = 0;
        if let Some(packet) = acknowledgement {
            packets[count] = packet;
            count += 1;
            self.sequence.take_tick_ack();
        }
        let corrected = correction.is_some();
        if let Some((candidate, packet)) = correction {
            candidate.commit();
            packets[count] = packet;
            count += 1;
            self.last_movement_refusal = Some(MovementRefusal::Collision);
        }
        if let Locomotion::Motion(ingress) = &mut self.locomotion {
            ingress.remember(MotionStamp {
                snapshot: report.motion.snapshot,
                tick: report.motion.tick,
            });
            if corrected {
                ingress.clear_horizontal();
            } else if requested.is_some() {
                ingress.pop_position();
            }
        }
        if count != 0 {
            self.install(&packets[..count]);
        }
        Ok(count != 0)
    }
    pub fn tick(&mut self) -> Result<bool, GameplaySliceError> {
        if self.peer.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        // A new scheduler call cannot turn an unfinished interval into another
        // grant. Resume the same token; ordinary input never invokes this path.
        if self.tick_pending() {
            return self.continue_tick();
        }
        let next = match &self.locomotion {
            Locomotion::Motion(ingress) => Some(
                ingress
                    .stamp()
                    .tick
                    .checked_add(1)
                    .ok_or(GameplaySliceError::CounterOverflow)?,
            ),
            Locomotion::Ground(_) => None,
        };
        if !self.close_pending
            && self.teleport.pending().is_none()
            && if self.controlled.is_some() {
                self.controlled_mining_tick()?
            } else {
                self.resource_mining_tick()?
            }
        {
            if let (Locomotion::Motion(ingress), Some(next)) = (&mut self.locomotion, next) {
                ingress.owe_tick(next);
            }
            return Ok(true);
        }
        if (self.controlled.is_some() || self.tool.is_some())
            && self.teleport.pending().is_none()
            && if self.controlled.is_some() {
                self.controlled_entities_tick()?
            } else {
                self.resource_entities_tick()?
            }
        {
            if let (Locomotion::Motion(ingress), Some(next)) = (&mut self.locomotion, next) {
                ingress.owe_tick(next);
            }
            return Ok(true);
        }
        if matches!(self.locomotion, Locomotion::Motion(_)) {
            return self.motion_tick();
        }
        let next_tick = self
            .locomotion
            .tick()
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        if self.close_pending && self.teleport.pending().is_none() {
            self.transact_inventory(InventoryAction::Close)?;
            self.close_pending = false;
            self.locomotion
                .ground_mut()?
                .advance_server_tick(next_tick)
                .map_err(GameplaySliceError::GroundMotion)?;
            return Ok(true);
        }
        let Some(sequence) = self.sequence.pending_ack() else {
            self.locomotion
                .ground_mut()?
                .advance_server_tick(next_tick)
                .map_err(GameplaySliceError::GroundMotion)?;
            return Ok(false);
        };
        let packet = OutputPacket::gameplay(
            ClientboundGameplay::Acknowledgement(sequence),
            self.limits.gameplay,
        )?;
        self.locomotion
            .ground_mut()?
            .advance_server_tick(next_tick)
            .map_err(GameplaySliceError::GroundMotion)?;
        self.sequence.take_tick_ack();
        self.install(&[packet]);
        Ok(true)
    }
    /// Finish only the ONE interval previously reserved by trusted tick().
    /// Resource output must be drained first. All motion/correction/ACK work is
    /// preencoded by the existing motion transaction against the committed world.
    /// Refusal keeps the token and motion unchanged; success consumes it once.
    pub fn continue_tick(&mut self) -> Result<bool, GameplaySliceError> {
        self.host.check_mutation().map_err(authority_motion)?;
        let owed = match &self.locomotion {
            Locomotion::Motion(ingress) => ingress.owed_tick(),
            Locomotion::Ground(_) => None,
        };
        let Some(owed) = owed else {
            return Ok(false);
        };
        if self.peer.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        let current = self.owned_motion_stamp()?;
        if current.tick.checked_add(1) != Some(owed) {
            return Err(GameplaySliceError::Unsupported);
        }
        let output = self.motion_tick()?;
        // A legitimate policy correction can leave the model interval owed.
        // Its actual ACK must precede retry; issuing that correction is not time.
        if self.host.motion_tick() == Some(owed) {
            if let Locomotion::Motion(ingress) = &mut self.locomotion {
                ingress.complete_tick();
            }
        }
        Ok(output)
    }
    /// Queue the current authoritative position as an absolute correction. This
    /// is caller-owned payload custody, not proof of delivery or login admission.
    pub fn queue_initial_position(&mut self) -> Result<i32, GameplaySliceError> {
        self.host.check_mutation().map_err(authority_motion)?;
        if self.peer.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        if matches!(self.locomotion, Locomotion::Motion(_)) {
            return self.current_motion_correction(CurrentCorrection::Initial);
        }
        let revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let candidate = self
            .teleport
            .stage_new(
                self.host.position(),
                self.rotation,
                revision,
                self.host.editor().revision(),
            )
            .map_err(GameplaySliceError::Pending)?;
        let pending = candidate.pending();
        let packet = OutputPacket::correction(pending)?;
        candidate.commit();
        self.install(&[packet]);
        Ok(pending.id())
    }
    fn slot(&self, state: i32, count: u8) -> Result<OutputPacket, GameplaySliceError> {
        OutputPacket::inventory(
            &InventoryPayload::Slot(ContainerSlot {
                state_id: state,
                slot: 36 + i16::from(self.selected),
                stack: if count == 0 {
                    None
                } else {
                    Some(InventoryStack {
                        count,
                        item_id: self.mapping.item_id,
                        damage: None,
                    })
                },
            }),
            self.limits.inventory,
        )
    }
    fn footprint_overlaps(&self, target: BlockPos) -> bool {
        let p = self.host.position();
        f64::from(target.x) < p[0] + 0.3
            && f64::from(target.x) + 1.0 > p[0] - 0.3
            && f64::from(target.z) < p[2] + 0.3
            && f64::from(target.z) + 1.0 > p[2] - 0.3
    }
    fn body_overlaps(&self, target: BlockPos) -> bool {
        let p = self.host.position();
        self.footprint_overlaps(target)
            && f64::from(target.y) < p[1] + self.locomotion.controls().body_height()
            && f64::from(target.y) + 1.0 > p[1]
    }
    fn block_id(&self, target: BlockPos) -> Option<i32> {
        if let Some(controlled) = &self.controlled {
            return controlled
                .bindings
                .block_id(self.host.editor().block(target).ok()?)
                .ok();
        }
        let context = self.host.context();
        if target.y < context.minimum_y || target.y > context.maximum_y {
            return None;
        }
        match self.host.editor().block(target).ok()? {
            state if state == self.mapping.default_state => Some(self.mapping.default_id),
            state if state == self.mapping.fill_state => Some(self.mapping.fill_id),
            _ => None,
        }
    }
    fn update(
        &self,
        packed_position: i64,
        state_id: i32,
    ) -> Result<OutputPacket, GameplaySliceError> {
        OutputPacket::gameplay(
            ClientboundGameplay::BlockUpdate {
                packed_position,
                state_id,
            },
            self.limits.gameplay,
        )
    }
    /// Optional movement metadata is published only with the whole accepted
    /// packet. Pitch clamp is original policy; flags remain advisory, not physics.
    fn movement(
        &mut self,
        value: gameplay::Movement,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if matches!(self.locomotion, Locomotion::Motion(_)) {
            return self.motion_movement(value);
        }
        let revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        // Reserve/encode the possible refusal correction before touching the model.
        let candidate = self
            .teleport
            .stage_new(
                self.host.position(),
                self.rotation,
                revision,
                self.host.editor().revision(),
            )
            .map_err(GameplaySliceError::Pending)?;
        let pending = candidate.pending();
        let correction = OutputPacket::correction(pending)?;
        let result = match value.position {
            Some(position) => {
                let tick = self.locomotion.tick();
                let editor = self.host.editor();
                let default = self.mapping.default_state;
                let staged = self
                    .locomotion
                    .ground_mut()?
                    .stage_move(tick, position, |cell| editor.block(cell) != Ok(default));
                match staged {
                    Ok(prepared) => {
                        let result = self
                            .host
                            .legacy_intent(OperatorIntent::Move {
                                actor_revision: revision,
                                position,
                            })
                            .map(Some)
                            .map_err(|error| authority_legacy_failure(error, self.host.position()));
                        if result.is_ok() {
                            prepared.commit();
                        }
                        result
                    }
                    Err(error) => Err(FractionalFailure {
                        error: match error {
                            GroundMotionError::NonFinite => FractionalError::NonFinite,
                            GroundMotionError::JumpUnsupported
                            | GroundMotionError::NonIntegralGround => FractionalError::GroundHeight,
                            GroundMotionError::BodyCollision => FractionalError::Collision,
                            GroundMotionError::UnsupportedGround => FractionalError::Unsupported,
                            GroundMotionError::CoordinateRange | GroundMotionError::QueryLimit => {
                                FractionalError::Boundary
                            }
                            _ => FractionalError::StepLimit,
                        },
                        correction: self.host.position(),
                    }),
                }
            }
            None => Ok(None),
        };
        if result.is_ok() {
            drop(candidate);
            if let Some(rotation) = value.rotation {
                self.rotation = [rotation[0], rotation[1].clamp(-90.0, 90.0)];
            }
            self.flags = value.flags;
        } else {
            if let Err(failure) = &result {
                self.last_movement_refusal = Some(match failure.error {
                    FractionalError::GroundHeight => MovementRefusal::GroundHeight,
                    FractionalError::StepLimit => MovementRefusal::StepLimit,
                    FractionalError::Collision => MovementRefusal::Collision,
                    FractionalError::Boundary => MovementRefusal::Boundary,
                    FractionalError::NonFinite => MovementRefusal::NonFinite,
                    FractionalError::ActionLimit => MovementRefusal::ActionLimit,
                    _ => MovementRefusal::Other,
                });
            }
            candidate.commit();
            self.install(&[correction]);
        }
        Ok(GameplayReport::Movement {
            result,
            position: self.host.position(),
            rotation: self.rotation,
            flags: self.flags,
        })
    }
    fn acknowledge(&mut self, value: TeleportAccept) -> Result<GameplayReport, GameplaySliceError> {
        if matches!(self.locomotion, Locomotion::Motion(_)) {
            return self.motion_acknowledge(value);
        }
        let actor_revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let world_revision = self.host.editor().revision();
        // A fresh replacement is preencoded even on the success path. Terminal
        // ID exhaustion conservatively refuses before any accepted model effect.
        let replacement_id =
            self.teleport
                .last_id()
                .checked_add(1)
                .ok_or(GameplaySliceError::Pending(
                    TeleportPendingError::IdExhausted,
                ))?;
        let position = self.host.position();
        let rotation = self.rotation;
        // The separate legacy route always carries zero velocity.
        let correction =
            OutputPacket::correction_state(replacement_id, position, rotation, [0.0; 3])?;
        let candidate = self
            .teleport
            .stage_ack(value.id, actor_revision, world_revision)
            .map_err(GameplaySliceError::Pending)?;
        let tick = self.locomotion.tick();
        let editor = self.host.editor();
        let default = self.mapping.default_state;
        let staged = self
            .locomotion
            .ground_mut()?
            .stage_move(tick, value.position, |cell| {
                editor.block(cell) != Ok(default)
            });
        let result = match staged {
            Ok(prepared) => {
                let result = self
                    .host
                    .legacy_intent(OperatorIntent::Move {
                        actor_revision,
                        position: value.position,
                    })
                    .map_err(|error| authority_legacy_failure(error, self.host.position()));
                if result.is_ok() {
                    prepared.commit();
                }
                result
            }
            Err(error) => Err(FractionalFailure {
                error: match error {
                    GroundMotionError::NonFinite => FractionalError::NonFinite,
                    GroundMotionError::JumpUnsupported | GroundMotionError::NonIntegralGround => {
                        FractionalError::GroundHeight
                    }
                    GroundMotionError::BodyCollision => FractionalError::Collision,
                    GroundMotionError::UnsupportedGround => FractionalError::Unsupported,
                    GroundMotionError::CoordinateRange | GroundMotionError::QueryLimit => {
                        FractionalError::Boundary
                    }
                    _ => FractionalError::StepLimit,
                },
                correction: position,
            }),
        };
        if result.is_ok() {
            candidate.commit();
            self.rotation = [value.yaw, value.pitch.clamp(-90.0, 90.0)];
        } else {
            // Model refusal is unchanged. A replacement error changes neither
            // old pending custody nor model; no fallible step follows success.
            drop(candidate);
            self.teleport
                .stage_replacement(position, rotation, actor_revision, world_revision)
                .map_err(GameplaySliceError::Pending)?
                .commit();
            self.install(&[correction]);
        }
        Ok(GameplayReport::Teleport {
            result,
            pending_id: self.teleport.pending().map(|p| p.id()),
        })
    }
    fn action(
        &mut self,
        value: gameplay::PlayerAction,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if self.controlled.is_some() {
            return self.controlled_action(value);
        }
        if matches!(self.sequence, ActionTracking::Resource(_)) {
            return self.resource_action(value);
        }
        if value.sequence == 0 && matches!(value.action, 1 | 2 | 4..=8) {
            return self.unsequenced_action(value);
        }
        let p = packed_position::unpack(value.packed_position);
        let target = BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let actor_revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let world_revision = self.host.editor().revision();
        // Validate without committing; exclusive guard dropped before output work.
        let decision = match self.sequence.stage_action(
            value.sequence,
            value.action,
            target,
            actor_revision,
            world_revision,
        ) {
            Ok(candidate) => {
                let result = candidate.decision();
                drop(candidate);
                Ok(result)
            }
            Err(SequenceError::NegativeSequence) => {
                return Err(GameplaySliceError::Sequence(
                    SequenceError::NegativeSequence,
                ));
            }
            Err(SequenceError::StaleSequence) => {
                return Err(GameplaySliceError::Sequence(SequenceError::StaleSequence));
            }
            Err(error) => Err(error),
        };
        let current_id = self.block_id(target);
        let current = current_id
            .map(|id| self.update(value.packed_position, id))
            .transpose()?;
        let success = self.update(value.packed_position, self.mapping.default_id)?;
        if let Err(error) = decision {
            let inventory = if value.action >= 4 {
                let state = self
                    .peer
                    .inventory_state
                    .checked_add(1)
                    .ok_or(GameplaySliceError::CounterOverflow)?;
                Some((state, self.snapshot(state, self.count()?)?))
            } else {
                None
            };
            self.sequence
                .stage_receipt(value.sequence)
                .map_err(GameplaySliceError::Sequence)?
                .commit();
            let mut packets = [OutputPacket::EMPTY; 2];
            let mut length = 0;
            if let Some((state, _)) = inventory {
                self.peer.inventory_state = state;
            }
            for packet in [current, inventory.map(|(_, packet)| packet)]
                .into_iter()
                .flatten()
            {
                packets[length] = packet;
                length += 1;
            }
            self.install(&packets[..length]);
            return Ok(GameplayReport::Action {
                sequence: value.sequence,
                result: Err(ActionRefusal::Sequence(error)),
            });
        }
        let position = self.host.position();
        let in_reach = [
            (f64::from(target.x) - position[0]).abs(),
            (f64::from(target.y) - position[1]).abs(),
            (f64::from(target.z) - position[2]).abs(),
        ]
        .iter()
        .all(|distance| *distance <= 3.0);
        let context = self.host.context();
        let in_action_boundary = target.y >= context.minimum_y
            && target
                .y
                .checked_add(1)
                .is_some_and(|head| head <= context.maximum_y);
        if value.action != 2
            && (current_id.is_none() || (value.action == 0 && (!in_reach || !in_action_boundary)))
        {
            self.sequence
                .stage_receipt(value.sequence)
                .map_err(GameplaySliceError::Sequence)?
                .commit();
            if let Some(packet) = current {
                self.install(&[packet]);
            }
            return Ok(GameplayReport::Action {
                sequence: value.sequence,
                result: Err(ActionRefusal::TargetUnavailable),
            });
        }
        let removes_support =
            self.footprint_overlaps(target) && f64::from(target.y) + 1.0 == self.host.position()[1];
        let candidate = self
            .sequence
            .stage_action(
                value.sequence,
                value.action,
                target,
                actor_revision,
                world_revision,
            )
            .map_err(GameplaySliceError::Sequence)?;
        let result = match candidate.decision() {
            ActionDecision::Break(_)
                if removes_support && matches!(self.locomotion, Locomotion::Ground(_)) =>
            {
                Err(ActionRefusal::PlayerBody)
            }
            ActionDecision::Break(_) => self
                .host
                .legacy_intent(OperatorIntent::Break {
                    actor_revision,
                    world_revision,
                    position: target,
                    expected: self.mapping.fill_state,
                })
                .map(Some)
                .map_err(|error| {
                    ActionRefusal::Model(authority_legacy_failure(error, self.host.position()))
                }),
            ActionDecision::Started
            | ActionDecision::Aborted
            | ActionDecision::DirectionChanged => Ok(None),
            _ => return Err(GameplaySliceError::Unsupported),
        };
        let changed = matches!(&result, Ok(Some(SliceOutcome::Broken(_))));
        let refused = result.is_err();
        candidate.commit();
        if changed {
            self.install(&[success]);
        } else if let Some(packet) = current.filter(|_| refused) {
            self.install(&[packet]);
        }
        Ok(GameplayReport::Action {
            sequence: value.sequence,
            result,
        })
    }
    /// The pinned client uses the no-sequence constructor for these controls.
    /// Zero is not a new prediction: preserve both high-water and pending ACK.
    fn unsequenced_action(
        &mut self,
        value: gameplay::PlayerAction,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if matches!(value.action, 4 | 5)
            && self.tool.is_some()
            && self.host.resource_config().is_some()
            && self.teleport.pending().is_none()
            && !self.close_pending
        {
            let slot = self
                .host
                .inventory_layout()
                .hotbar_slot(usize::from(self.selected))
                .map_err(|error| {
                    GameplaySliceError::InventoryTransaction(FractionalError::InventoryTransaction(
                        error,
                    ))
                })?;
            // Retained26.3 control facts:4 drops all,5 drops one. Menu THROW
            // buttons have a separate mapping and cannot select this policy.
            let report =
                self.transact_drop(InventorySource::Slot(slot), value.action == 4, None)?;
            return Ok(GameplayReport::Action {
                sequence: 0,
                result: if matches!(report, GameplayReport::InventoryRefused { .. }) {
                    Err(ActionRefusal::DropUnavailable)
                } else {
                    Ok(None)
                },
            });
        }
        let layout = self.host.inventory_layout();
        if value.action == 7
            && layout.offhand_slot().is_some()
            && self.teleport.pending().is_none()
            && !self.close_pending
        {
            // The selected index and both stacks belong to the server. The
            // action's block target cannot select a slot or authorize a swap.
            let slot = layout
                .hotbar_slot(usize::from(self.selected))
                .map_err(|error| {
                    GameplaySliceError::InventoryTransaction(FractionalError::InventoryTransaction(
                        error,
                    ))
                })?;
            // This original inventory owner prepares the conserved swap and
            // encodes its complete snapshot before committing any custody.
            self.transact_inventory(InventoryAction::SwapOffhand { slot })?;
            self.sequence.cancel_mining();
            *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
            return Ok(GameplayReport::Action {
                sequence: 0,
                result: Ok(None),
            });
        }
        let p = packed_position::unpack(value.packed_position);
        let target = BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let actor_revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let world_revision = self.host.editor().revision();
        if matches!(value.action, 1 | 2) {
            let decision =
                self.sequence
                    .stage_control(value.action, target, actor_revision, world_revision);
            let refusal = match decision {
                Ok(candidate) => {
                    candidate.commit();
                    return Ok(GameplayReport::Action {
                        sequence: 0,
                        result: Ok(None),
                    });
                }
                Err(error) => error,
            };
            // A stale/mismatched control receives only current block correction.
            // Its failure changes neither custody nor any receipt/actor/world.
            if let Some(id) = self.block_id(target) {
                let packet = self.update(value.packed_position, id)?;
                self.install(&[packet]);
            }
            return Ok(GameplayReport::Action {
                sequence: 0,
                result: Err(ActionRefusal::Sequence(refusal)),
            });
        }
        let state = self
            .peer
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let inventory = self.snapshot(state, self.count()?)?;
        let current = self
            .block_id(target)
            .map(|id| self.update(value.packed_position, id))
            .transpose()?;
        let mut packets = [OutputPacket::EMPTY; 2];
        let mut length = 0;
        if let Some(packet) = current {
            packets[length] = packet;
            length += 1;
        }
        packets[length] = inventory;
        length += 1;
        self.peer.inventory_state = state;
        self.install(&packets[..length]);
        Ok(GameplayReport::Action {
            sequence: 0,
            result: Err(ActionRefusal::Sequence(SequenceError::UnsupportedAction)),
        })
    }
    fn placement(
        &mut self,
        value: gameplay::UseItemOn,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if self.controlled.is_some() {
            return self.controlled_placement(value);
        }
        // Negative/stale requests cannot cause output, receipts, counters or work.
        drop(
            self.sequence
                .stage_placement(value.sequence)
                .map_err(GameplaySliceError::Sequence)?,
        );
        let p = packed_position::unpack(value.packed_position);
        let hit = BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let delta = match value.face {
            0 => [0, -1, 0],
            1 => [0, 1, 0],
            2 => [0, 0, -1],
            3 => [0, 0, 1],
            4 => [-1, 0, 0],
            5 => [1, 0, 0],
            _ => return Err(GameplaySliceError::Unsupported),
        };
        let adjacent = hit
            .x
            .checked_add(delta[0])
            .zip(hit.y.checked_add(delta[1]))
            .zip(hit.z.checked_add(delta[2]))
            .map(|((x, y), z)| BlockPos { x, y, z });
        let packed = adjacent.and_then(|p| packed_position::pack(p.x, p.y, p.z).ok());
        let hit_id = self.block_id(hit);
        let adjacent_id = adjacent.and_then(|p| self.block_id(p));
        let hit_packet = hit_id
            .map(|id| self.update(value.packed_position, id))
            .transpose()?;
        let actual_packet = packed
            .zip(adjacent_id)
            .map(|(p, id)| self.update(p, id))
            .transpose()?;
        let success_packet = packed
            .map(|p| self.update(p, self.mapping.fill_id))
            .transpose()?;
        let selected_count = self.count()?;
        let resource_mode = self.host.resource_config().is_some();
        let complete_resource = resource_mode && self.tool.is_some();
        let offhand = if complete_resource {
            self.host.inventory_layout().offhand_slot()
        } else {
            None
        };
        let source_slot = match value.hand {
            0 => Some(usize::from(self.selected)),
            1 => offhand,
            _ => None,
        };
        let actor = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?;
        let source_stack =
            source_slot.and_then(|slot| actor.inventory.slots().get(slot).copied().flatten());
        let count = source_stack
            .filter(|stack| stack.item() == self.mapping.item && stack.wear().is_none())
            .map_or(0, Stack::count);
        let next_state = self
            .peer
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let current_slot = if self.tool.is_some()
            || (value.hand == 1 && self.host.inventory_layout().offhand_slot().is_some())
        {
            self.snapshot(self.peer.inventory_state, selected_count)?
        } else {
            self.slot(self.peer.inventory_state, selected_count)?
        };
        // Complete tool/resource success uses the actual prepared inventory.
        // Generic and hand-only success retain their existing slot projection.
        let mut success_inventory = if complete_resource {
            current_slot
        } else {
            self.slot(next_state, selected_count.saturating_sub(1))?
        };
        let refusal = if source_slot.is_none() {
            Some(ActionRefusal::UnsupportedHand)
        } else if resource_mode && self.close_pending {
            Some(ActionRefusal::DeferredClose)
        } else if value.hand == 1 && source_stack.is_none() {
            Some(ActionRefusal::OffhandEmptySlot)
        } else if value.hand == 1 && count == 0 {
            Some(ActionRefusal::UnsupportedPlacementItem)
        } else if count == 0 {
            Some(ActionRefusal::SelectedEmptySlot)
        } else if adjacent.is_some_and(|target| self.body_overlaps(target)) {
            Some(ActionRefusal::PlayerBody)
        } else if value.world_border_hit {
            Some(ActionRefusal::WorldBorder)
        } else if hit_id != Some(self.mapping.fill_id) || adjacent_id.is_none() || packed.is_none()
        {
            Some(ActionRefusal::TargetUnavailable)
        } else {
            None
        };
        let actor_revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let world_revision = self.host.editor().revision();
        let position = self.host.position();
        let mapping = self.mapping;
        let tool = self.tool;
        let inventory_limits = self.limits.inventory;
        let cursor = self.host.cursor();
        let placement_target = adjacent.unwrap_or(hit); // Unavailable branch refuses before use.
        let candidate = self
            .sequence
            .stage_placement(value.sequence)
            .map_err(GameplaySliceError::Sequence)?;
        let result = match refusal {
            Some(error) => Err(error),
            None if resource_mode => match self.host.prepare_resource_placement(
                actor_revision,
                world_revision,
                placement_target,
                self.mapping.default_state,
                source_slot.ok_or(GameplaySliceError::Mapping)?,
            ) {
                Ok(prepared) => {
                    if complete_resource {
                        success_inventory = Self::snapshot_for(
                            mapping,
                            tool,
                            inventory_limits,
                            next_state,
                            prepared.inventory(),
                            cursor,
                        )?;
                    }
                    // World, source debit, motion, ledger and menu remain
                    // staged until their actual complete output is ready.
                    Ok(Some(SliceOutcome::Placed(prepared.commit())))
                }
                Err(error) => Err(ActionRefusal::Model(authority_legacy_failure(
                    error, position,
                ))),
            },
            None => self
                .host
                .place_from_slot(
                    actor_revision,
                    world_revision,
                    placement_target,
                    self.mapping.default_state,
                    usize::from(self.selected),
                )
                .map(SliceOutcome::Placed)
                .map(Some)
                .map_err(|error| {
                    ActionRefusal::Model(authority_legacy_failure(error, self.host.position()))
                }),
        };
        let changed = matches!(&result, Ok(Some(SliceOutcome::Placed(_))));
        candidate.commit();
        self.sequence
            .invalidate_world(self.host.editor().revision());
        if changed {
            self.peer.inventory_state = next_state;
        }
        let mut packets = [OutputPacket::EMPTY; 3];
        let mut length = 0;
        if let Some(packet) = hit_packet {
            packets[length] = packet;
            length += 1;
        }
        if let Some(packet) = if changed {
            success_packet
        } else {
            actual_packet
        } {
            packets[length] = packet;
            length += 1;
        }
        packets[length] = if changed {
            success_inventory
        } else {
            current_slot
        };
        length += 1;
        self.install(&packets[..length]);
        Ok(GameplayReport::Action {
            sequence: value.sequence,
            result,
        })
    }
    /// Explicit inventory correction only. The fixed snapshot includes all46
    /// menu slots and the actual carried stack; it never imports predictions.
    /// Only the parsed trusted entry may request this plan under its quota.
    fn resync_inventory(&mut self) -> Result<(), GameplaySliceError> {
        if self.peer.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        if self.controlled.is_some() {
            let projection = self.controlled_projection()?;
            let controlled = self
                .controlled
                .as_mut()
                .ok_or(GameplaySliceError::Unsupported)?;
            let stamp = controlled
                .binding
                .current()
                .map_err(|_| GameplaySliceError::Mapping)?;
            let publication = controlled
                .binding
                .prepare_publication(stamp)
                .map_err(|_| GameplaySliceError::Mapping)?;
            let next = publication.publication();
            let packet = Self::controlled_content(&projection, next, self.limits.inventory)?;
            publication.commit();
            self.peer.inventory_state = next.state_id();
            *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
            self.install(&[packet]);
            return Ok(());
        }
        let state = self
            .peer
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let packet = self.snapshot(state, self.count()?)?;
        self.peer.inventory_state = state;
        *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
        self.install(&[packet]);
        Ok(())
    }
    fn use_item(&mut self, value: gameplay::UseItem) -> Result<GameplayReport, GameplaySliceError> {
        if self.controlled.is_some() {
            let packet = self.snapshot(self.peer.inventory_state, self.count()?)?;
            self.sequence
                .stage_receipt(value.sequence)
                .map_err(GameplaySliceError::Sequence)?
                .commit();
            self.install(&[packet]);
            return Ok(GameplayReport::Action {
                sequence: value.sequence,
                result: Err(ActionRefusal::UnsupportedItemUse),
            });
        }
        // No usable item behavior exists in this milestone. Preencode complete
        // correction before receipt state: finite rotation is not movement.
        let state = self
            .peer
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let packet = self.snapshot(state, self.count()?)?;
        self.sequence
            .stage_receipt(value.sequence)
            .map_err(GameplaySliceError::Sequence)?
            .commit();
        self.peer.inventory_state = state;
        self.install(&[packet]);
        Ok(GameplayReport::Action {
            sequence: value.sequence,
            result: Err(ActionRefusal::UnsupportedItemUse),
        })
    }
    pub(crate) fn defer_movement(
        &mut self,
        id: i32,
        payload: &[u8],
        reason: MovementDeferral,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if self.peer.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        if self.inputs >= self.host.policy().model_inputs() {
            return Err(GameplaySliceError::InputLimit);
        }
        let value = gameplay::decode_serverbound(id, payload, self.limits.gameplay)
            .map_err(GameplaySliceError::Gameplay)?;
        if !matches!(value, ServerboundGameplay::Move(_)) {
            return Err(GameplaySliceError::Unsupported);
        }
        self.inputs += 1;
        Ok(GameplayReport::DeferredMovement { reason })
    }
    /// Trusted-host payload entry only. Malformed, stale, nonmovement pending-position and
    /// backpressured inputs consume no model/receipt state or input allowance.
    /// Structurally accepted model/policy refusals count once, and may queue only
    /// preencoded authoritative corrections. No output is a send/acceptance proof.
    pub fn trusted_payload(
        &mut self,
        id: i32,
        payload: &[u8],
    ) -> Result<GameplayReport, GameplaySliceError> {
        self.host.check_mutation().map_err(authority_motion)?;
        if self.peer.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        // Existing correction ACKs must remain serviceable if continuation
        // produced a bounded speed/collision correction without advancing time.
        if self.tick_pending() && self.teleport.pending().is_none() {
            return Err(GameplaySliceError::OutputPending);
        }
        if self.inputs >= self.host.policy().model_inputs() {
            return Err(GameplaySliceError::InputLimit);
        }
        let report = if id == play_inventory_request::PACKET_ID {
            let container = self
                .controlled
                .as_ref()
                .map(|controlled| {
                    controlled
                        .binding
                        .current()
                        .map(|stamp| stamp.container_id())
                        .map_err(|_| GameplaySliceError::Mapping)
                })
                .transpose()?
                .unwrap_or(0);
            let request = play_inventory_request::decode_for_container(payload, container)
                .map_err(GameplaySliceError::InventoryRequest)?;
            if self.teleport.pending().is_some() {
                return Err(GameplaySliceError::PendingPosition);
            }
            let metadata = InventoryRefusalRequest {
                mode: request.mode,
                button: request.button,
                slot: request.slot,
                changed_slots: request.changed_slots,
                state_relation: match request.state_id.cmp(&self.peer.inventory_state) {
                    core::cmp::Ordering::Less => InventoryStateRelation::Older,
                    core::cmp::Ordering::Equal => InventoryStateRelation::Current,
                    core::cmp::Ordering::Greater => InventoryStateRelation::Future,
                },
            };
            let report = if self.controlled.is_some() {
                self.controlled_click(&request)?
            } else {
                self.inventory_request(request)?
            };
            if matches!(report, GameplayReport::InventoryRefused { .. }) {
                self.last_inventory_refusal_request = Some(metadata);
            }
            report
        } else if id == self.close_packet_id() {
            if let Some(controlled) = &self.controlled {
                let close = ironleaf_java::menu_lifecycle::decode_close_container(
                    payload,
                    ironleaf_java::menu_lifecycle::MenuLifecycleLimits {
                        maximum_payload_bytes: 512,
                    },
                )
                .map_err(|_| GameplaySliceError::Mapping)?;
                if close.container_id
                    != controlled
                        .binding
                        .current()
                        .map_err(|_| GameplaySliceError::Mapping)?
                        .container_id()
                {
                    return Err(GameplaySliceError::Mapping);
                }
            } else {
                ironleaf_java::play_controls::decode(id, payload, 0)
                    .map_err(GameplaySliceError::Control)?;
            }
            if self.teleport.pending().is_some() {
                self.peer.inventory_drag = None;
                self.close_pending = true;
                GameplayReport::InventoryCloseDeferred
            } else {
                self.transact_inventory(InventoryAction::Close)?
            }
        } else if id == teleport::ACCEPT_ID {
            let value = teleport::decode_accept(
                payload,
                TeleportLimits {
                    maximum_payload_bytes: 80,
                },
            )
            .map_err(GameplaySliceError::Teleport)?;
            self.acknowledge(value)?
        } else {
            let value = gameplay::decode_serverbound(id, payload, self.limits.gameplay)
                .map_err(GameplaySliceError::Gameplay)?;
            let unsequenced_control = matches!(value, ServerboundGameplay::Action(v)
                if v.sequence == 0 && matches!(v.action, 1 | 2 | 4..=8));
            if self.teleport.pending().is_some() && !unsequenced_control {
                if matches!(value, ServerboundGameplay::Move(_)) {
                    self.inputs += 1;
                    return Ok(GameplayReport::DeferredMovement {
                        reason: MovementDeferral::AwaitingCorrection,
                    });
                }
                return Err(GameplaySliceError::PendingPosition);
            }
            match value {
                ServerboundGameplay::Move(value) => self.movement(value)?,
                ServerboundGameplay::SelectedSlot(slot) => {
                    let selected = slot as u8;
                    let packet = OutputPacket::inventory(
                        &InventoryPayload::Selected(selected),
                        self.limits.inventory,
                    )?;
                    self.sequence.select(selected)?;
                    self.selected = selected;
                    self.install(&[packet]);
                    GameplayReport::Selected(selected)
                }
                ServerboundGameplay::Action(value) => self.action(value)?,
                ServerboundGameplay::UseItemOn(value) => self.placement(value)?,
                ServerboundGameplay::UseItem(value) => self.use_item(value)?,
            }
        };
        self.inputs += 1;
        Ok(report)
    }
}

#[cfg(test)]
#[path = "motion_controller_tests.rs"]
mod motion_controller_tests;

#[cfg(test)]
#[path = "resource_controller_tests.rs"]
mod resource_controller_tests;

#[cfg(test)]
mod history_storage_tests {
    use super::*;

    #[test]
    fn private_inventory_reservation_drops_or_publishes_exact_peer_state() -> Result<(), String> {
        let cursor = Stack::new(ItemId(23), 2).map_err(|e| format!("{e:?}"))?;
        let mut peer = PeerProtocol {
            inventory_state: 3,
            inventory_clicks: InventoryClickHistoryOwner::try_new()
                .map_err(|e| format!("{e:?}"))?,
            inventory_drag: Some(InventoryDrag {
                policy: DistributionPolicy::EvenEach,
                targets: DistributionTargets::EMPTY,
                inventory_revision: 7,
                wire_state: 3,
                cursor,
                started_tick: 0,
                controlled: None,
            }),
            outbox: [OutputPacket::EMPTY; OUTBOX_SLOTS],
            queued: 0,
        };
        let packet = OutputPacket::inventory(
            &InventoryPayload::Selected(2),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        let mut history = InventoryClickHistory::EMPTY;
        history.entries[0] = Some(InventoryClickEntry {
            key: InventoryClickKey {
                base_state: 3,
                action: InventoryClickAction::Transaction(InventoryAction::QuickMove { slot: 1 }),
                owned_slots: 41,
                slots: [None; MAXIMUM_OWNED_INVENTORY_SLOTS],
                cursor: Some(cursor),
                controlled: None,
            },
            published_state: 4,
        });
        history.length = 1;
        drop(
            peer.reserve_inventory_output(packet, history, 4)
                .map_err(|e| format!("{e:?}"))?,
        );
        assert_eq!(peer.inventory_state, 3);
        assert_eq!(peer.queued, 0);
        assert_eq!(peer.inventory_clicks.length, 0);
        assert!(peer.inventory_drag.is_some());
        peer.reserve_inventory_output(packet, history, 4)
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert_eq!(peer.inventory_state, 4);
        assert_eq!(peer.queued, 1);
        assert_eq!(peer.outbox[0].id, packet.id);
        assert_eq!(peer.outbox[0].as_bytes(), packet.as_bytes());
        assert_eq!(
            format!("{:?}", *peer.inventory_clicks),
            format!("{history:?}")
        );
        assert!(peer.inventory_drag.is_none());
        assert!(matches!(
            peer.reserve_inventory_output(packet, history, 5),
            Err(GameplaySliceError::OutputPending)
        ));
        assert_eq!(peer.inventory_state, 4);
        Ok(())
    }

    #[test]
    fn replay_owner_bounds_by_value_layout_and_reserves_fallibly_before_use() -> Result<(), String>
    {
        // The full16-entry value stays intact on the heap. Its parent controller
        // must not regain that array's previous by-value return/copy footprint.
        assert!(std::mem::size_of::<GameplaySlice>() <= 12_288);
        assert!(
            std::mem::size_of::<InventoryClickHistoryOwner>() <= 3 * std::mem::size_of::<usize>()
        );
        assert!(matches!(
            InventoryClickHistoryOwner::try_with_reservation(usize::MAX),
            Err(GameplaySliceError::AllocationCapacity)
        ));
        let mut history =
            InventoryClickHistoryOwner::try_new().map_err(|error| format!("{error:?}"))?;
        assert_eq!(history.stored.len(), 1);
        let pointer = history.stored.as_ptr();
        let capacity = history.stored.capacity();
        let expected = format!("{:?}", InventoryClickHistory::EMPTY);
        assert_eq!(format!("{history:?}"), expected);
        let mut staged = *history;
        for index in 0..MAXIMUM_PIPELINED_INVENTORY_CLICKS {
            let mut slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
            slots[index] = Some(Stack::tool(
                ItemId(1037),
                ironleaf_sim::inventory::ToolWear::new(index as u32, 131)
                    .map_err(|error| format!("{error:?}"))?,
            ));
            staged.entries[index] = Some(InventoryClickEntry {
                key: InventoryClickKey {
                    base_state: 0,
                    action: InventoryClickAction::Transaction(InventoryAction::QuickMove {
                        slot: index,
                    }),
                    owned_slots: MAXIMUM_OWNED_INVENTORY_SLOTS as u8,
                    slots,
                    cursor: None,
                    controlled: None,
                },
                published_state: index as i32 + 1,
            });
        }
        staged.length = MAXIMUM_PIPELINED_INVENTORY_CLICKS;
        // Discarding a staged copy leaves the sole owner's full metadata intact.
        assert_eq!(history.length, 0);
        let last =
            staged.entries[MAXIMUM_PIPELINED_INVENTORY_CLICKS - 1].ok_or("full candidate")?;
        let complete = format!("{staged:?}");
        *history = staged;
        assert_eq!(history.length, MAXIMUM_PIPELINED_INVENTORY_CLICKS);
        assert!(history.contains(last.key));
        assert_eq!(format!("{history:?}"), complete);
        *history = InventoryClickHistory::EMPTY;
        assert_eq!(history.stored.as_ptr(), pointer);
        assert_eq!(history.stored.capacity(), capacity);
        assert_eq!(format!("{history:?}"), expected);
        Ok(())
    }
}
