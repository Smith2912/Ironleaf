//! Original trusted-host payload/model bridge. This is not network admission.
//! Fixed payload handoff is not framing, socket delivery or authenticated send authority.
use crate::controlled_menu_binding::{
    ControlledMenuBinding, ControlledMenuPublication, MenuBindingLimits,
};
use crate::session_authority::{AuthorityError, OwnedSliceAuthority, SessionAuthority};
use crate::slice::{NetworkRefusal, OperatorIntent, SliceHost, SliceOutcome};
use crate::survival_projection::{
    ControlledMenuKind, ControlledMenuProjection, FiniteSurvivalBindings,
};
use crate::{
    motion_ingress::MotionIngress,
    motion_transaction::{CurrentCorrection, MotionTransactionError},
};
use ironleaf_integration::fractional_survival::{ControlledAction, ControlledMenuContext};
use ironleaf_integration::{
    action_sequence::{ActionDecision, ActionSequence, SequenceError},
    fractional_survival::{FractionalError, FractionalFailure},
    teleport_pending::{MotionStamp, PendingTeleport, TeleportPending, TeleportPendingError},
};
#[cfg(test)]
use ironleaf_java::gameplay_inventory::InventoryPayload;
use ironleaf_java::{
    gameplay::{self, ClientboundGameplay, GameplayLimits, ServerboundGameplay},
    gameplay_inventory::{self, ContainerContent, ContainerSlot, InventoryLimits, InventoryStack},
    packed_position, play_inventory_request,
    teleport::{self, TeleportAccept, TeleportCorrection, TeleportLimits, TeleportState},
};
use ironleaf_model::BlockPos;
#[cfg(test)]
use ironleaf_model::BlockState;
use ironleaf_sim::ground_locomotion::{
    GroundControls, GroundMotionError, GroundMotionState, resolve_full_block_motion,
};
#[cfg(test)]
use ironleaf_sim::inventory::Inventory;
#[cfg(test)]
use ironleaf_sim::inventory::ItemId;
use ironleaf_sim::inventory::{InventoryAction, InventoryLayout, Stack};
#[path = "resource_gameplay.rs"]
mod resources;
use ironleaf_integration::action_tracking::ActionTracking;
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

// Legacy peer errors keep the original click-path error families; authority
// errors are still mapped separately by `authority_inventory`.
fn legacy_peer_error(
    error: ironleaf_integration::peer_inventory::LegacyPeerError,
) -> GameplaySliceError {
    use ironleaf_integration::peer_inventory::LegacyPeerError as L;
    match error {
        L::Mapping => GameplaySliceError::Mapping,
        L::Unsupported => GameplaySliceError::Unsupported,
        L::Actor(_) => GameplaySliceError::ActorUnavailable,
        L::Model(error) => GameplaySliceError::InventoryTransaction(error),
        L::Publication(error) => publication_error(error),
    }
}

fn publication_error(
    error: ironleaf_integration::peer_inventory::HostPublicationError,
) -> GameplaySliceError {
    use ironleaf_integration::peer_inventory::{HostPublicationError as H, PeerPlanError as P};
    match error {
        H::OutputPending => GameplaySliceError::OutputPending,
        H::AllocationCapacity => GameplaySliceError::AllocationCapacity,
        H::CounterOverflow => GameplaySliceError::CounterOverflow,
        H::Plan(P::Inventory(error)) => GameplaySliceError::Inventory(error),
        H::Plan(P::Gameplay(error)) => GameplaySliceError::Gameplay(error),
        H::Plan(P::Entity(error)) => GameplaySliceError::Entity(error),
        H::Plan(P::Teleport(error)) => GameplaySliceError::Teleport(error),
        H::Plan(
            P::PayloadLimit
            | P::PacketLimit
            | P::InvalidCombination
            | P::Menu(_)
            | P::InvalidMenuDeclaration
            | P::RecoveryMismatch,
        ) => GameplaySliceError::Mapping,
    }
}

fn controlled_peer_error(
    error: ironleaf_integration::peer_inventory::ControlledPeerError,
) -> GameplaySliceError {
    use ironleaf_integration::peer_inventory::ControlledPeerError as C;
    match error {
        C::Mapping => GameplaySliceError::Mapping,
        C::Motion(error) | C::Inventory(error) => GameplaySliceError::Controlled(error),
        C::Publication(error) => publication_error(error),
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

pub use ironleaf_integration::peer_inventory::{
    InventoryRefusal, InventoryRefusalRequest, InventoryStateRelation,
};

pub use ironleaf_integration::peer_inventory::{GameplayMapping, ToolProjection};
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
pub struct PreflightPacket {
    pub id: i32,
    bytes: [u8; 512],
    length: usize,
}
impl PreflightPacket {
    const EMPTY: Self = Self {
        id: 0,
        bytes: [0; 512],
        length: 0,
    };
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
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
        if encoded.as_bytes().len() > Self::EMPTY.bytes.len() {
            return Err(GameplaySliceError::Mapping);
        }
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
        if encoded.as_bytes().len() > Self::EMPTY.bytes.len() {
            return Err(GameplaySliceError::Mapping);
        }
        let mut packet = Self {
            id: value.id(),
            ..Self::EMPTY
        };
        packet.bytes[..encoded.as_bytes().len()].copy_from_slice(encoded.as_bytes());
        packet.length = encoded.as_bytes().len();
        Ok(packet)
    }
}
pub use ironleaf_integration::peer_inventory::EncodedPacket as OutputPacket;

/// Trusted-host adapter for the single finite menu-wire declaration.
#[derive(Debug, Clone, Copy)]
pub struct MenuWireDeclaration(ironleaf_integration::peer_inventory::MenuWireDeclaration);
impl MenuWireDeclaration {
    pub fn new(
        open_clientbound: i32,
        close_clientbound: i32,
        close_serverbound: i32,
        table_menu_type: i32,
    ) -> Result<Self, GameplaySliceError> {
        ironleaf_integration::peer_inventory::MenuWireDeclaration::new(
            open_clientbound,
            close_clientbound,
            close_serverbound,
            table_menu_type,
        )
        .map(Self)
        .map_err(|_| GameplaySliceError::Mapping)
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestoredPlayerView {
    pub selected: u8,
    pub rotation: [f32; 2],
}
#[derive(Debug)]
struct ControlledProtocol {
    binding: ControlledMenuBinding,
    bindings: FiniteSurvivalBindings,
    wire: MenuWireDeclaration,
}
struct BuildControlled {
    controlled: Option<ControlledProtocol>,
    recovery_open: Option<ironleaf_integration::peer_inventory::RecoveryOpen>,
    player_entity: i32,
    restored_view: Option<RestoredPlayerView>,
}
/// Internal construction refusal retains the exact authority. No public
/// authority extraction or release is provided by this stage.
pub(crate) struct GameplayBuildFailure<A: SessionAuthority> {
    authority: A,
    error: GameplaySliceError,
}
impl<A: SessionAuthority> GameplayBuildFailure<A> {
    pub(crate) fn into_parts(self) -> (GameplaySliceError, A) {
        (self.error, self.authority)
    }
}
use ironleaf_integration::peer_inventory::HostPeerProtocol as PeerProtocol;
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
    visible: ironleaf_integration::peer_inventory::VisibleItems,
    limits: GameplaySliceLimits,
    sequence: ActionTracking,
    teleport: TeleportPending,
    rotation: [f32; 2],
    flags: u8,
    selected: u8,
    peer: PeerProtocol,
    close_pending: bool,
    inputs: u32,
}
#[derive(Debug)]
enum Locomotion {
    Ground(GroundMotionState),
    Motion(Box<MotionIngress>),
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
            Locomotion::Motion(Box::new(MotionIngress::new(MotionStamp { snapshot, tick }))),
            None,
            None,
        )
    }
    pub fn host(&self) -> &SliceHost {
        &self.host
    }
}
impl<A: SessionAuthority> GameplaySlice<A> {
    pub(crate) fn world_center(&self) -> ironleaf_model::ChunkPos {
        self.host.editor().position()
    }
    pub(crate) fn editor(&self) -> &ironleaf_integration::edit_owner::ChunkEditor {
        self.host.editor()
    }
    pub fn player_chunk(&self) -> ironleaf_model::ChunkPos {
        let pos = self.host.position();
        ironleaf_model::ChunkPos {
            x: (pos[0].floor() as i32).div_euclid(16),
            z: (pos[2].floor() as i32).div_euclid(16),
        }
    }
    pub(crate) fn shift_streaming_window(
        &mut self,
        new_center: ironleaf_model::ChunkPos,
        leaving: &[ironleaf_model::ChunkPos],
        entering: Vec<ironleaf_world::ChunkSnapshot>,
    ) -> Result<(), GameplaySliceError> {
        self.host
            .shift_streaming_window(new_center, leaving, entering)
            .map_err(authority_motion)
    }

    /// Trusted lower composition only. All external IDs remain explicit
    /// declarations; the native factory must separately qualify its bindings.
    pub fn new_controlled_motion(
        host: A,
        bindings: FiniteSurvivalBindings,
        wire: MenuWireDeclaration,
        limits: GameplaySliceLimits,
        player_entity: i32,
    ) -> Result<Self, GameplaySliceError> {
        Self::new_controlled_motion_lossless(host, bindings, wire, limits, player_entity)
            .map_err(|failure| failure.error)
    }
    pub(crate) fn new_controlled_motion_lossless(
        host: A,
        bindings: FiniteSurvivalBindings,
        wire: MenuWireDeclaration,
        limits: GameplaySliceLimits,
        player_entity: i32,
    ) -> Result<Self, GameplayBuildFailure<A>> {
        let prepared = (|| -> Result<_, GameplaySliceError> {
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
                    .stack(
                        Stack::new(host.starter_item(), 1)
                            .map_err(|_| GameplaySliceError::Mapping)?,
                    )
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
                let finite_wire = wire.0;
                let open = finite_wire
                    .prepare_recovery_open(publication.publication())
                    .map_err(|_| GameplaySliceError::Mapping)?;
                // This new connection is not visible yet; construction failure drops
                // metadata without changing the resident model or retained custody.
                publication.commit();
                Some(open)
            } else {
                None
            };
            Ok((mapping, progress, snapshot, tick, binding, recovery_open))
        })();
        let (mapping, progress, snapshot, tick, binding, recovery_open) = match prepared {
            Ok(value) => value,
            Err(error) => {
                return Err(GameplayBuildFailure {
                    authority: host,
                    error,
                });
            }
        };
        Self::build_mode_lossless(
            host,
            mapping,
            limits,
            Locomotion::Motion(Box::new(MotionIngress::new(MotionStamp { snapshot, tick }))),
            Some(progress),
            None,
            BuildControlled {
                controlled: Some(ControlledProtocol {
                    binding,
                    bindings,
                    wire,
                }),
                recovery_open,
                player_entity,
                restored_view: None,
            },
        )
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
    fn apply_controlled_peer(
        &mut self,
        input: ironleaf_integration::peer_inventory::ControlledPeerInput<'_>,
    ) -> Result<GameplayReport, GameplaySliceError> {
        use ironleaf_integration::peer_inventory::{
            ControlledPeerContext, ControlledPeerTransition,
        };
        let controlled = self
            .controlled
            .as_mut()
            .ok_or(GameplaySliceError::Unsupported)?;
        let context = ControlledPeerContext {
            binding: &mut controlled.binding,
            bindings: &controlled.bindings,
            wire: controlled.wire.0,
            limits: self.limits.inventory,
            tick: self.locomotion.tick(),
        };
        let result = self
            .host
            .apply_controlled_peer_inventory(&mut self.peer, input, context)
            .map_err(authority_inventory)?
            .map_err(controlled_peer_error)?;
        if result.cancels_mining() {
            self.sequence.cancel_mining();
        }
        Ok(match result {
            ControlledPeerTransition::Applied { state_id } => {
                GameplayReport::InventoryApplied { state_id }
            }
            ControlledPeerTransition::Refused { state_id, reason } => {
                GameplayReport::InventoryRefused { state_id, reason }
            }
            ControlledPeerTransition::DragCollected { targets } => {
                GameplayReport::InventoryDragCollected { targets }
            }
        })
    }
    pub(crate) fn close_packet_id(&self) -> i32 {
        self.controlled
            .as_ref()
            .map_or(0x13, |controlled| controlled.wire.0.close_serverbound())
    }
    fn controlled_close(&mut self) -> Result<GameplayReport, GameplaySliceError> {
        self.apply_controlled_peer(ironleaf_integration::peer_inventory::ControlledPeerInput::Close)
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
        Self::build_mode(
            host,
            mapping,
            limits,
            locomotion,
            mining,
            tool,
            BuildControlled {
                controlled: None,
                recovery_open: None,
                player_entity: 1,
                restored_view: None,
            },
        )
    }
    fn build_mode(
        host: A,
        mapping: GameplayMapping,
        limits: GameplaySliceLimits,
        locomotion: Locomotion,
        mining: Option<ironleaf_integration::mining_progress::MiningProgress>,
        tool: Option<ToolProjection>,
        configuration: BuildControlled,
    ) -> Result<Self, GameplaySliceError> {
        Self::build_mode_lossless(
            host,
            mapping,
            limits,
            locomotion,
            mining,
            tool,
            configuration,
        )
        .map_err(|failure| failure.error)
    }
    fn build_mode_lossless(
        host: A,
        mapping: GameplayMapping,
        limits: GameplaySliceLimits,
        locomotion: Locomotion,
        mining: Option<ironleaf_integration::mining_progress::MiningProgress>,
        tool: Option<ToolProjection>,
        configuration: BuildControlled,
    ) -> Result<Self, GameplayBuildFailure<A>> {
        let BuildControlled {
            controlled,
            recovery_open,
            player_entity,
            restored_view,
        } = configuration;
        let prepared = (|| -> Result<PeerProtocol, GameplaySliceError> {
            if let Some(view) = restored_view {
                let [yaw, pitch] = view.rotation;
                if view.selected >= 9
                    || !yaw.is_finite()
                    || !pitch.is_finite()
                    || !(-90.0..=90.0).contains(&pitch)
                {
                    return Err(GameplaySliceError::Mapping);
                }
            }
            Self::validate_mapping(&host, mapping)?;
            let initialization =
                ironleaf_integration::peer_inventory::HostPeerInitialization::reserve(
                    recovery_open,
                )
                .map_err(publication_error)?;
            Self::validate_initial_count(&host, mapping, tool, controlled.as_ref())?;
            // Prepare the complete initial output before creating the controller;
            // no empty/publicly reusable queue or replacement owner is exposed.
            let peer = if let Some(controlled) = &controlled {
                let stamp = controlled
                    .binding
                    .current()
                    .map_err(|_| GameplaySliceError::Mapping)?;
                let view = host
                    .borrow_controlled_snapshot()
                    .map_err(authority_motion)?;
                let projection = if stamp.kind() == ControlledMenuKind::Recovery {
                    controlled.bindings.project_recovery_current(&view)
                } else {
                    controlled.bindings.project_current(&view)
                }
                .map_err(|_| GameplaySliceError::Mapping)?;
                drop(view);
                initialization
                    .initial_controlled(stamp, &projection, limits.inventory, limits.gameplay)
                    .map_err(publication_error)?
            } else {
                let actor = host
                    .actor()
                    .map_err(|_| GameplaySliceError::ActorUnavailable)?;
                initialization
                    .initial_legacy(
                        mapping,
                        tool,
                        actor.inventory,
                        host.cursor(),
                        limits.inventory,
                        limits.gameplay,
                    )
                    .map_err(legacy_peer_error)?
            };
            Ok(peer)
        })();
        let peer = match prepared {
            Ok(peer) => peer,
            Err(error) => {
                return Err(GameplayBuildFailure {
                    authority: host,
                    error,
                });
            }
        };
        let initial_yaw = if host.editor().is_disposable_region() {
            -90.0
        } else {
            0.0
        };
        let (rotation, selected) = match restored_view {
            Some(view) => (view.rotation, view.selected),
            None => ([initial_yaw, 0.0], 0),
        };
        let mut sequence = mining.map_or_else(
            || ActionTracking::Legacy(ActionSequence::new()),
            ActionTracking::Resource,
        );
        if let Some(view) = restored_view
            && let Err(error) = sequence
                .select(view.selected)
                .map_err(|_| GameplaySliceError::Unsupported)
        {
            return Err(GameplayBuildFailure {
                authority: host,
                error,
            });
        }
        let owner = Self {
            host,
            controlled,
            locomotion,
            mapping,
            tool,
            visible: ironleaf_integration::peer_inventory::VisibleItems::new(player_entity),
            limits,
            sequence,
            teleport: TeleportPending::new(),
            last_movement_refusal: None,
            last_mining_action: None,
            mining_actions: 0,
            rotation,
            flags: 0,
            selected,
            peer,
            close_pending: false,
            inputs: 0,
        };
        Ok(owner)
    }
    fn validate_initial_count(
        host: &A,
        mapping: GameplayMapping,
        tool: Option<ToolProjection>,
        controlled: Option<&ControlledProtocol>,
    ) -> Result<(), GameplaySliceError> {
        if let Some(controlled) = controlled {
            let actor = host.actor().map_err(authority_motion)?;
            if let Some(stack) = actor.inventory.slots()[0] {
                controlled
                    .bindings
                    .stack(stack)
                    .map_err(|_| GameplaySliceError::Mapping)?;
            }
            return Ok(());
        }
        let actor = host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?;
        let layout = Self::layout_for_slots(actor.inventory.slots().len())?;
        if host.inventory_layout() != layout {
            return Err(GameplaySliceError::Mapping);
        }
        if let Some(stack) = actor.inventory.slots()[0] {
            Self::project_stack(mapping, tool, Some(stack))?;
        }
        Ok(())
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
        if self.peer.queued_outputs() != 0 {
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
        if self.peer.queued_outputs() != 0 {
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
    pub(crate) fn trusted_selected_slot(&mut self, selected: u8) -> Result<(), GameplaySliceError> {
        self.host.check_mutation().map_err(authority_motion)?;
        if self.peer.queued_outputs() != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        if self.inputs >= self.host.policy().model_inputs() {
            return Err(GameplaySliceError::InputLimit);
        }
        if selected >= 9 {
            return Err(GameplaySliceError::Gameplay(
                gameplay::GameplayError::InvalidSlot(i16::from(selected)),
            ));
        }
        self.sequence
            .select(selected)
            .map_err(|_| GameplaySliceError::Unsupported)?;
        self.selected = selected;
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
                    if controls.jump_requested
                        && self.controlled.is_none()
                        && self.host.resource_config().is_some()
                        && let Some(profile) = self.host.motion_profile()
                    {
                        owner.pair_jump_input(profile.jump_impulse());
                    }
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
    pub fn selected_slot(&self) -> u8 {
        self.selected
    }
    pub(crate) fn queue_selected_slot(&mut self) -> Result<(), GameplaySliceError> {
        self.host.check_mutation().map_err(authority_motion)?;
        let publication = self
            .peer
            .prepare_selected(self.selected, self.limits.inventory)
            .map_err(publication_error)?;
        publication.publish();
        Ok(())
    }
    pub fn inventory_state(&self) -> i32 {
        self.peer.inventory_state()
    }
    /// Historical fixed category only; no item contents or client hashes.
    pub fn last_inventory_refusal(&self) -> Option<InventoryRefusal> {
        self.peer.last_inventory_refusal()
    }
    pub fn inventory_refusals(&self) -> u16 {
        self.peer.inventory_refusals()
    }
    pub fn last_inventory_refusal_request(&self) -> Option<InventoryRefusalRequest> {
        self.peer.last_inventory_refusal_request()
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
        self.peer.queued_outputs()
    }
    /// An already reserved trusted interval still owes its physics portion.
    /// This flag is not loading, network receipt or an additional elapsed tick.
    pub fn tick_pending(&self) -> bool {
        matches!(&self.locomotion, Locomotion::Motion(ingress) if ingress.owed_tick().is_some())
    }
    pub fn last_movement_refusal(&self) -> Option<MovementRefusal> {
        self.last_movement_refusal
    }
    pub fn pop_output(&mut self) -> Option<ironleaf_integration::peer_inventory::EncodedPacket> {
        self.peer.pop_output()
    }
    pub fn network_input(&self, input: &[u8]) -> Result<(), NetworkRefusal> {
        match self.host.network_input(input) {
            Err(AuthorityError::Network(error)) => Err(error),
            _ => Err(NetworkRefusal::AuthenticationUnavailable),
        }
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
                if mapping.fill_id == 14
                    && mapping.item_id == 62
                    && s.count() <= u32::from(gameplay_inventory::MAXIMUM_STACK_COUNT)
                    && s.wear().is_none() =>
            {
                let item_id = ironleaf_integration::normal_region::region_wire_item_id(s.item())
                    .ok_or(GameplaySliceError::Mapping)?;
                Ok(Some(InventoryStack {
                    count: s.count() as u8,
                    item_id,
                    damage: None,
                }))
            }
            Some(s)
                if mapping.fill_id == 14
                    && mapping.item_id == 62
                    && s.count() == 1
                    && s.wear().is_some() =>
            {
                let spec = ironleaf_integration::normal_region::region_tool_spec(s.item())
                    .ok_or(GameplaySliceError::Mapping)?;
                let wear = s.wear().ok_or(GameplaySliceError::Mapping)?;
                if wear.maximum() != spec.durability {
                    return Err(GameplaySliceError::Mapping);
                }
                Ok(Some(InventoryStack {
                    count: 1,
                    item_id: spec.wire_id,
                    damage: (wear.damage() != 0).then_some(wear.damage()),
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
        let input = if action == InventoryAction::Close {
            ironleaf_integration::peer_inventory::LegacyInventoryInput::Close
        } else {
            return Err(GameplaySliceError::Unsupported);
        };
        let wire = self.legacy_wire_context();
        let transition = self
            .host
            .apply_legacy_peer_inventory(&mut self.peer, &mut self.visible, input, wire)
            .map_err(authority_inventory)?
            .map_err(legacy_peer_error)?;
        Ok(self.map_legacy_inventory_transition(transition))
    }
    fn legacy_wire_context(&self) -> ironleaf_integration::peer_inventory::LegacyWireContext {
        ironleaf_integration::peer_inventory::LegacyWireContext {
            mapping: self.mapping,
            tool: self.tool,
            limits: self.limits.inventory,
            tick: self.locomotion.tick(),
        }
    }
    fn map_legacy_inventory_transition(
        &mut self,
        transition: ironleaf_integration::peer_inventory::LegacyInventoryTransition,
    ) -> GameplayReport {
        use ironleaf_integration::peer_inventory::LegacyInventoryTransition;
        match transition {
            LegacyInventoryTransition::Applied { state_id } => {
                GameplayReport::InventoryApplied { state_id }
            }
            LegacyInventoryTransition::DropApplied { state_id } => {
                self.sequence.cancel_mining();
                GameplayReport::InventoryApplied { state_id }
            }
            LegacyInventoryTransition::Refused { state_id, reason } => {
                GameplayReport::InventoryRefused { state_id, reason }
            }
            LegacyInventoryTransition::DragCollected { targets } => {
                GameplayReport::InventoryDragCollected { targets }
            }
        }
    }
    fn close_legacy_or_region_table(&mut self) -> Result<GameplayReport, GameplaySliceError> {
        let wire = self.legacy_wire_context();
        let transition = if self.host.region_table().is_some() {
            let transition = self
                .host
                .apply_region_table_close(&mut self.peer, &mut self.visible, wire)
                .map_err(authority_inventory)?
                .map_err(legacy_peer_error)?;
            self.sequence.cancel_mining();
            transition
        } else {
            self.host
                .apply_legacy_peer_inventory(
                    &mut self.peer,
                    &mut self.visible,
                    ironleaf_integration::peer_inventory::LegacyInventoryInput::Close,
                    wire,
                )
                .map_err(authority_inventory)?
                .map_err(legacy_peer_error)?
        };
        Ok(self.map_legacy_inventory_transition(transition))
    }
    fn region_table_invalidated(&self) -> bool {
        self.controlled.is_none()
            && self.host.region_table().is_some_and(|(_, pos, _)| {
                let p = self.host.position();
                let dx = f64::from(pos.x) + 0.5 - p[0];
                let dy = f64::from(pos.y) + 0.5 - p[1];
                let dz = f64::from(pos.z) + 0.5 - p[2];
                self.host.editor().block(pos)
                    != Ok(ironleaf_integration::normal_region::CRAFTING_TABLE)
                    || dx * dx + dy * dy + dz * dz > 64.0
            })
    }
    /// Explicit listener tick only: a maximum receipt sequence, never success.
    /// Preencode before consuming the pending receipt.
    fn current_motion_correction(
        &mut self,
        intent: CurrentCorrection,
    ) -> Result<i32, GameplaySliceError> {
        self.owned_motion_stamp()?;
        let candidate = self
            .host
            .prepare_current_correction(&mut self.teleport, self.rotation, intent)
            .map_err(authority_motion)?;
        let publication = self
            .peer
            .prepare_correction(candidate.pending())
            .map_err(publication_error)?;
        let (_encoded_canary, pending) = candidate.commit();
        if let Locomotion::Motion(ingress) = &mut self.locomotion {
            ingress.clear_horizontal();
        }
        publication.publish();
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
    fn matches_supported_landing(&self, target: [f64; 3], controls: GroundControls) -> bool {
        if self.controlled.is_some() || self.host.resource_config().is_none() {
            return false;
        }
        let Locomotion::Motion(ingress) = &self.locomotion else {
            return false;
        };
        let Some(floor) = ingress.matching_jump_floor(target[1]) else {
            return false;
        };
        // Contact needs the exact trusted floor. A peer report that matched
        // within the input tolerance may still sit slightly above or below it.
        let footprint = [target[0], floor, target[2]];
        resolve_full_block_motion(footprint, [0.0; 3], controls, 64, |cell| {
            ironleaf_integration::fractional_survival::motion_occupancy(
                self.host.editor(),
                self.host.context(),
                self.host.fill_state(),
                cell,
            )
        })
        .is_ok_and(|geometry| geometry.grounded)
    }
    fn can_defer_repeat_jump(
        &mut self,
        target: [f64; 3],
        controls: GroundControls,
        (actor_revision, world_revision): (u64, u64),
        next_tick: u64,
    ) -> bool {
        if self.controlled.is_some()
            || self.host.resource_config().is_none()
            || !controls.jump_requested
        {
            return false;
        }
        let Some(profile) = self.host.motion_profile() else {
            return false;
        };
        let Locomotion::Motion(ingress) = &self.locomotion else {
            return false;
        };
        let impulse = profile.jump_impulse();
        let Some(floor) = ingress.matching_jump_floor(target[1] - impulse) else {
            return false;
        };
        // A held-hop sample can arrive up to two earned steps before landing.
        // Only the live tick path commits time; this prediction leaves the
        // pending horizontal intent in the queue for the actual next jump.
        let Ok(mut landing) = self
            .host
            .prepare_ordered_motion_step(
                actor_revision,
                world_revision,
                next_tick,
                [0.0; 2],
                256,
                controls,
            )
            .map(|prepared| prepared.preview().motion.snapshot)
        else {
            return false;
        };
        let occupied = |cell| {
            ironleaf_integration::fractional_survival::motion_occupancy(
                self.host.editor(),
                self.host.context(),
                self.host.fill_state(),
                cell,
            )
        };
        if !landing.grounded {
            if landing.vertical_velocity >= 0.0 || landing.position[1] <= floor {
                return false;
            }
            let Some(following_tick) = next_tick.checked_add(1) else {
                return false;
            };
            // Use the same owned physics on a copy of the first staged
            // snapshot, including the latest stance and the queued controls.
            let Ok(mut trial) = ironleaf_sim::player_motion::PlayerMotionState::restore(
                profile, landing, next_tick, occupied,
            ) else {
                return false;
            };
            let Ok(step) =
                trial.prepare_ordered_step(following_tick, [0.0; 2], controls, 256, occupied)
            else {
                return false;
            };
            landing = step.preview().snapshot;
        }
        if !landing.grounded
            || landing.jump_delay > 1
            || (landing.position[1] - floor).abs() > 1e-7
            || (target[1] - (landing.position[1] + impulse)).abs() > 1e-7
        {
            return false;
        }
        let travel = [
            target[0] - landing.position[0],
            impulse,
            target[2] - landing.position[2],
        ];
        resolve_full_block_motion(landing.position, travel, controls, 64, occupied).is_ok_and(
            |result| {
                result
                    .position
                    .iter()
                    .zip(target)
                    .all(|(predicted, reported)| (*predicted - reported).abs() <= 1e-7)
            },
        )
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
                    let vertical_matches = self
                        .matches_supported_landing(target, stamp.snapshot.controls)
                        || match &self.locomotion {
                            Locomotion::Motion(ingress) => {
                                ingress.accepts_vertical(target[1], position[1])
                            }
                            Locomotion::Ground(_) => false,
                        };
                    if !horizontal_matches {
                        Some(MovementRefusal::Collision)
                    } else if !vertical_matches {
                        let awaits_jump_input = ordered
                            && self.controlled.is_none()
                            && self.host.motion_profile().is_some_and(|profile| {
                                matches!(&self.locomotion, Locomotion::Motion(ingress)
                                    if ingress.awaits_jump_input(target[1], profile.jump_impulse()))
                            });
                        if awaits_jump_input
                            || self.can_defer_repeat_jump(
                                target,
                                stamp.snapshot.controls,
                                (ar, wr),
                                next_tick,
                            )
                        {
                            None
                        } else {
                            if ordered
                                && self.controlled.is_none()
                                && let Locomotion::Motion(ingress) = &mut self.locomotion
                            {
                                ingress.report_height_refusal(
                                    "ingress",
                                    target[1],
                                    position[1],
                                    stamp.snapshot.controls,
                                );
                            }
                            Some(MovementRefusal::GroundHeight)
                        }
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
                if ordered && target.iter().all(|value| value.is_finite()) {
                    self.last_movement_refusal = Some(MovementRefusal::ActionLimit);
                    self.current_motion_correction(CurrentCorrection::Initial)?;
                    return Ok(GameplayReport::Movement {
                        result: Err(FractionalFailure {
                            error: FractionalError::ActionLimit,
                            correction: self.host.position(),
                        }),
                        position: self.host.position(),
                        rotation: self.rotation,
                        flags: self.flags,
                    });
                }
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
            if self.controlled.is_some() {
                self.transact_inventory(InventoryAction::Close)?;
            } else {
                self.close_legacy_or_region_table()?;
            }
            self.close_pending = false;
            if let Locomotion::Motion(ingress) = &mut self.locomotion {
                ingress.owe_tick(next);
            }
            return Ok(true);
        }
        if self.peer.queued_outputs() == 0 && self.region_table_invalidated() {
            let next = stamp
                .tick
                .checked_add(1)
                .ok_or(GameplaySliceError::CounterOverflow)?;
            self.close_legacy_or_region_table()?;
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
        let _acknowledgement_preflight = receipt
            .map(|sequence| {
                PreflightPacket::gameplay(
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
        let defer_ascent = requested.is_some_and(|target| {
            self.can_defer_repeat_jump(
                target,
                retained_controls.unwrap_or(stamp.snapshot.controls),
                (ar, wr),
                next_tick,
            )
        });
        let requested = requested.filter(|_| !defer_ascent);
        let horizontal = if defer_ascent { [0.0; 2] } else { horizontal };
        let matches_landing = requested.is_some_and(|target| {
            self.matches_supported_landing(
                target,
                retained_controls.unwrap_or(stamp.snapshot.controls),
            )
        });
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
        let vertical_matches = matches_landing
            || requested.is_none_or(|target| match &self.locomotion {
                Locomotion::Motion(ingress) => {
                    ingress.accepts_vertical(target[1], report.motion.snapshot.position[1])
                }
                Locomotion::Ground(_) => false,
            });
        if !vertical_matches {
            movement.discard();
            if self.controlled.is_none()
                && self.host.resource_config().is_some()
                && let Some(target) = requested
                && let Locomotion::Motion(ingress) = &mut self.locomotion
            {
                ingress.report_height_refusal(
                    "earned-step",
                    target[1],
                    report.motion.snapshot.position[1],
                    retained_controls.unwrap_or(stamp.snapshot.controls),
                );
            }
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
            let _correction_preflight = PreflightPacket::correction(candidate.pending())?;
            Some(candidate)
        } else {
            None
        };
        let publication = self
            .peer
            .prepare_motion_tick(
                receipt,
                correction.as_ref().map(|candidate| candidate.pending()),
                self.limits.gameplay,
            )
            .map_err(publication_error)?;
        // Everything fallible is complete; model and peer are exclusively borrowed.
        movement.commit();
        if receipt.is_some() {
            self.sequence.take_tick_ack();
        }
        let corrected = correction.is_some();
        if let Some(candidate) = correction {
            candidate.commit();
            self.last_movement_refusal = Some(MovementRefusal::Collision);
        }
        if let Locomotion::Motion(ingress) = &mut self.locomotion {
            ingress.remember_step(
                MotionStamp {
                    snapshot: report.motion.snapshot,
                    tick: report.motion.tick,
                },
                self.controlled.is_none() && report.motion.jumped,
            );
            if corrected {
                ingress.clear_horizontal();
            } else if requested.is_some() {
                ingress.pop_position();
            }
        }
        let emitted = publication.is_some();
        if let Some(publication) = publication {
            publication.publish();
        }
        Ok(emitted)
    }
    pub fn tick(&mut self) -> Result<bool, GameplaySliceError> {
        if self.peer.queued_outputs() != 0 {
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
            if self.controlled.is_some() {
                self.transact_inventory(InventoryAction::Close)?;
            } else {
                self.close_legacy_or_region_table()?;
            }
            self.close_pending = false;
            self.locomotion
                .ground_mut()?
                .advance_server_tick(next_tick)
                .map_err(GameplaySliceError::GroundMotion)?;
            return Ok(true);
        }
        if self.teleport.pending().is_none()
            && self.peer.queued_outputs() == 0
            && self.region_table_invalidated()
        {
            self.close_legacy_or_region_table()?;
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
        let publication = self
            .peer
            .prepare_acknowledgement(sequence, self.limits.gameplay)
            .map_err(publication_error)?;
        self.locomotion
            .ground_mut()?
            .advance_server_tick(next_tick)
            .map_err(GameplaySliceError::GroundMotion)?;
        self.sequence.take_tick_ack();
        publication.publish();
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
        if self.peer.queued_outputs() != 0 {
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
        if self.peer.queued_outputs() != 0 {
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
        let publication = self
            .peer
            .prepare_correction(pending)
            .map_err(publication_error)?;
        candidate.commit();
        publication.publish();
        Ok(pending.id())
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
            state if self.host.editor().is_disposable_region() => {
                ironleaf_integration::normal_region::region_terrain_state_id(state)
            }
            _ => None,
        }
    }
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
        let publication = self
            .peer
            .prepare_correction(pending)
            .map_err(publication_error)?;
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
            drop(publication);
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
            publication.publish();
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
        let publication = self
            .peer
            .prepare_legacy_replacement(replacement_id, position, rotation)
            .map_err(publication_error)?;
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
            drop(publication);
            self.rotation = [value.yaw, value.pitch.clamp(-90.0, 90.0)];
        } else {
            // Model refusal is unchanged. A replacement error changes neither
            // old pending custody nor model; no fallible step follows success.
            drop(candidate);
            self.teleport
                .stage_replacement(position, rotation, actor_revision, world_revision)
                .map_err(GameplaySliceError::Pending)?
                .commit();
            publication.publish();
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
        let current =
            current_id.map(
                |state_id| ironleaf_integration::peer_inventory::BlockProjection {
                    packed_position: value.packed_position,
                    state_id,
                },
            );
        let success = ironleaf_integration::peer_inventory::BlockProjection {
            packed_position: value.packed_position,
            state_id: self.mapping.default_id,
        };
        if let Some(block) = current {
            ironleaf_integration::peer_inventory::preflight_block_update(
                block,
                self.limits.gameplay,
            )
            .map_err(publication_error)?;
        }
        ironleaf_integration::peer_inventory::preflight_block_update(success, self.limits.gameplay)
            .map_err(publication_error)?;
        if let Err(error) = decision {
            let inventory = if value.action >= 4 {
                let state = self
                    .peer
                    .next_inventory_state()
                    .map_err(publication_error)?;
                self.count()?;
                let actor = self
                    .host
                    .actor()
                    .map_err(|_| GameplaySliceError::ActorUnavailable)?;
                let mut content = ironleaf_integration::peer_inventory::project_legacy_inventory(
                    self.mapping,
                    self.tool,
                    actor.inventory,
                    self.host.cursor(),
                )
                .map_err(legacy_peer_error)?;
                content.state_id = state;
                Some(content)
            } else {
                None
            };
            let publication = self
                .peer
                .prepare_action_refusal(
                    current,
                    inventory,
                    self.limits.gameplay,
                    self.limits.inventory,
                )
                .map_err(publication_error)?;
            self.sequence
                .stage_receipt(value.sequence)
                .map_err(GameplaySliceError::Sequence)?
                .commit();
            publication.publish();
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
            let publication = self
                .peer
                .prepare_legacy_block_action(current, success, self.limits.gameplay)
                .map_err(publication_error)?;
            self.sequence
                .stage_receipt(value.sequence)
                .map_err(GameplaySliceError::Sequence)?
                .commit();
            publication.publish_refusal();
            return Ok(GameplayReport::Action {
                sequence: value.sequence,
                result: Err(ActionRefusal::TargetUnavailable),
            });
        }
        let removes_support =
            self.footprint_overlaps(target) && f64::from(target.y) + 1.0 == self.host.position()[1];
        let publication = self
            .peer
            .prepare_legacy_block_action(current, success, self.limits.gameplay)
            .map_err(publication_error)?;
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
            publication.publish_success();
        } else if refused {
            publication.publish_refusal();
        } else {
            drop(publication);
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
            // Retained26.3 control facts:4 drops all,5 drops one. Menu THROW
            // buttons have a separate mapping and cannot select this policy.
            use ironleaf_integration::peer_inventory::{
                HeldDropKind, LegacyInventoryInput, LegacyInventoryTransition, LegacyWireContext,
            };
            let wire = LegacyWireContext {
                mapping: self.mapping,
                tool: self.tool,
                limits: self.limits.inventory,
                tick: self.locomotion.tick(),
            };
            let result = self
                .host
                .apply_legacy_peer_inventory(
                    &mut self.peer,
                    &mut self.visible,
                    LegacyInventoryInput::HeldDrop {
                        selected: self.selected,
                        kind: if value.action == 4 {
                            HeldDropKind::Stack
                        } else {
                            HeldDropKind::One
                        },
                    },
                    wire,
                )
                .map_err(authority_inventory)?
                .map_err(legacy_peer_error)?;
            let report = match result {
                LegacyInventoryTransition::Applied { state_id } => {
                    GameplayReport::InventoryApplied { state_id }
                }
                LegacyInventoryTransition::DropApplied { state_id } => {
                    self.sequence.cancel_mining();
                    GameplayReport::InventoryApplied { state_id }
                }
                LegacyInventoryTransition::Refused { state_id, reason } => {
                    GameplayReport::InventoryRefused { state_id, reason }
                }
                LegacyInventoryTransition::DragCollected { targets } => {
                    GameplayReport::InventoryDragCollected { targets }
                }
            };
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
            // This original inventory owner prepares the conserved swap and
            // encodes its complete snapshot before committing any custody.
            let wire = ironleaf_integration::peer_inventory::LegacyWireContext {
                mapping: self.mapping,
                tool: self.tool,
                limits: self.limits.inventory,
                tick: self.locomotion.tick(),
            };
            self.host
                .apply_legacy_peer_inventory(
                    &mut self.peer,
                    &mut self.visible,
                    ironleaf_integration::peer_inventory::LegacyInventoryInput::HandSwap {
                        selected: self.selected,
                    },
                    wire,
                )
                .map_err(authority_inventory)?
                .map_err(legacy_peer_error)?;
            self.sequence.cancel_mining();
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
                self.peer
                    .prepare_block_update(value.packed_position, id, self.limits.gameplay)
                    .map_err(publication_error)?
                    .publish();
            }
            return Ok(GameplayReport::Action {
                sequence: 0,
                result: Err(ActionRefusal::Sequence(refusal)),
            });
        }
        let state = self
            .peer
            .next_inventory_state()
            .map_err(publication_error)?;
        self.count()?;
        let actor = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?;
        let mut inventory = ironleaf_integration::peer_inventory::project_legacy_inventory(
            self.mapping,
            self.tool,
            actor.inventory,
            self.host.cursor(),
        )
        .map_err(legacy_peer_error)?;
        inventory.state_id = state;
        ironleaf_integration::peer_inventory::preflight_legacy_inventory(
            &inventory,
            self.limits.inventory,
        )
        .map_err(publication_error)?;
        let current = self.block_id(target).map(|state_id| {
            ironleaf_integration::peer_inventory::BlockProjection {
                packed_position: value.packed_position,
                state_id,
            }
        });
        self.peer
            .prepare_action_refusal(
                current,
                Some(inventory),
                self.limits.gameplay,
                self.limits.inventory,
            )
            .map_err(publication_error)?
            .publish();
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
        let full_depth_region = self.host.editor().is_disposable_region();
        let hit_state = self.host.editor().block(hit).ok();
        if full_depth_region
            && value.hand == 0
            && hit_state == Some(ironleaf_integration::normal_region::CRAFTING_TABLE)
            && self.host.region_table().is_none()
            && !self.close_pending
        {
            let actor = self
                .host
                .actor()
                .map_err(|_| GameplaySliceError::ActorUnavailable)?;
            let main_held = actor
                .inventory
                .slots()
                .get(usize::from(self.selected))
                .copied()
                .flatten()
                .is_some();
            let offhand_held = self
                .host
                .inventory_layout()
                .offhand_slot()
                .and_then(|slot| actor.inventory.slots().get(slot).copied().flatten())
                .is_some();
            if !(self.locomotion.controls().crouching && (main_held || offhand_held)) {
                let wire = self.legacy_wire_context();
                match self
                    .host
                    .apply_region_table_open(&mut self.peer, &mut self.visible, hit, wire)
                    .map_err(authority_inventory)?
                {
                    Ok(_) => {
                        self.sequence
                            .stage_receipt(value.sequence)
                            .map_err(GameplaySliceError::Sequence)?
                            .commit();
                        self.sequence.cancel_mining();
                        return Ok(GameplayReport::Action {
                            sequence: value.sequence,
                            result: Ok(None),
                        });
                    }
                    Err(ironleaf_integration::peer_inventory::LegacyPeerError::Model(
                        ironleaf_integration::fractional_survival::FractionalError::Reach,
                    )) => {
                        let hit_block = self.block_id(hit).map(|state_id| {
                            ironleaf_integration::peer_inventory::BlockProjection {
                                packed_position: value.packed_position,
                                state_id,
                            }
                        });
                        self.peer
                            .prepare_action_refusal(
                                hit_block,
                                None,
                                self.limits.gameplay,
                                self.limits.inventory,
                            )
                            .map_err(publication_error)?
                            .publish();
                        self.sequence
                            .stage_receipt(value.sequence)
                            .map_err(GameplaySliceError::Sequence)?
                            .commit();
                        return Ok(GameplayReport::Action {
                            sequence: value.sequence,
                            result: Err(ActionRefusal::Model(authority_legacy_failure(
                                AuthorityError::Model(
                                    ironleaf_integration::fractional_survival::FractionalError::Reach,
                                ),
                                self.host.position(),
                            ))),
                        });
                    }
                    Err(err) => return Err(legacy_peer_error(err)),
                }
            }
        }
        let hit_replaceable = full_depth_region
            && hit_state.is_some_and(ironleaf_integration::normal_region::is_region_replaceable);
        let hit_id = self.block_id(hit);
        let adjacent_id = adjacent.and_then(|p| self.block_id(p));
        let (target_cell, packed, target_id, expected, hit_packet) = if hit_replaceable {
            (
                Some(hit),
                Some(value.packed_position),
                hit_id,
                hit_state.unwrap_or(self.mapping.default_state),
                None,
            )
        } else {
            let adjacent_state = adjacent.and_then(|p| self.host.editor().block(p).ok());
            let adjacent_replaceable = full_depth_region
                && adjacent_state
                    .is_some_and(ironleaf_integration::normal_region::is_region_replaceable);
            let expected = if adjacent_replaceable {
                adjacent_state.unwrap_or(self.mapping.default_state)
            } else {
                self.mapping.default_state
            };
            let hit_packet =
                hit_id.map(
                    |state_id| ironleaf_integration::peer_inventory::BlockProjection {
                        packed_position: value.packed_position,
                        state_id,
                    },
                );
            (adjacent, packed, adjacent_id, expected, hit_packet)
        };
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
        let (placed_block_id, placed_item_id, count) = match source_stack {
            Some(stack) if stack.wear().is_none() && stack.item() == self.mapping.item => {
                (self.mapping.fill_id, self.mapping.item_id, stack.count())
            }
            Some(stack) if full_depth_region && stack.wear().is_none() => {
                if let Some((_, block_wire_id)) =
                    ironleaf_integration::normal_region::region_placeable_block(stack.item())
                {
                    let item_wire_id =
                        ironleaf_integration::normal_region::region_wire_item_id(stack.item())
                            .unwrap_or(self.mapping.item_id);
                    (block_wire_id, item_wire_id, stack.count())
                } else {
                    (self.mapping.fill_id, self.mapping.item_id, 0)
                }
            }
            _ => (self.mapping.fill_id, self.mapping.item_id, 0),
        };
        let actual_packet = packed.zip(target_id).map(|(packed_position, state_id)| {
            ironleaf_integration::peer_inventory::BlockProjection {
                packed_position,
                state_id,
            }
        });
        let success_packet =
            packed.map(
                |packed_position| ironleaf_integration::peer_inventory::BlockProjection {
                    packed_position,
                    state_id: placed_block_id,
                },
            );
        for block in [hit_packet, actual_packet, success_packet]
            .into_iter()
            .flatten()
        {
            ironleaf_integration::peer_inventory::preflight_block_update(
                block,
                self.limits.gameplay,
            )
            .map_err(publication_error)?;
        }
        let next_state = self
            .peer
            .next_inventory_state()
            .map_err(publication_error)?;
        use ironleaf_integration::peer_inventory::PlacementInventory;
        let current_content = if self.tool.is_some()
            || (value.hand == 1 && self.host.inventory_layout().offhand_slot().is_some())
        {
            let mut content = ironleaf_integration::peer_inventory::project_legacy_inventory(
                self.mapping,
                self.tool,
                actor.inventory,
                self.host.cursor(),
            )
            .map_err(legacy_peer_error)?;
            content.state_id = self.peer.inventory_state();
            Some(content)
        } else {
            None
        };
        let current_slot = if let Some(content) = &current_content {
            PlacementInventory::Content(content)
        } else {
            PlacementInventory::Slot(ContainerSlot {
                state_id: self.peer.inventory_state(),
                slot: 36 + i16::from(self.selected),
                stack: (selected_count != 0).then_some(InventoryStack {
                    count: selected_count,
                    item_id: self.mapping.item_id,
                    damage: None,
                }),
            })
        };
        ironleaf_integration::peer_inventory::preflight_placement_inventory(
            &current_slot,
            self.limits.inventory,
        )
        .map_err(publication_error)?;
        // Complete tool/resource success uses the actual prepared inventory.
        // Generic and hand-only success retain their existing slot projection.
        let success_inventory = if complete_resource {
            current_slot.clone()
        } else {
            let slot_count = if value.hand == 0 && count != 0 {
                u8::try_from(count).unwrap_or(selected_count)
            } else {
                selected_count
            };
            let count = slot_count.saturating_sub(1);
            let inventory = PlacementInventory::Slot(ContainerSlot {
                state_id: next_state,
                slot: 36 + i16::from(self.selected),
                stack: (count != 0).then_some(InventoryStack {
                    count,
                    item_id: placed_item_id,
                    damage: None,
                }),
            });
            ironleaf_integration::peer_inventory::preflight_placement_inventory(
                &inventory,
                self.limits.inventory,
            )
            .map_err(publication_error)?;
            inventory
        };
        let refusal = if source_slot.is_none() {
            Some(ActionRefusal::UnsupportedHand)
        } else if resource_mode && self.close_pending {
            Some(ActionRefusal::DeferredClose)
        } else if value.hand == 1 && source_stack.is_none() {
            Some(ActionRefusal::OffhandEmptySlot)
        } else if source_stack.is_some() && count == 0 {
            Some(ActionRefusal::UnsupportedPlacementItem)
        } else if count == 0 {
            Some(ActionRefusal::SelectedEmptySlot)
        } else if target_cell.is_some_and(|target| self.body_overlaps(target)) {
            Some(ActionRefusal::PlayerBody)
        } else if value.world_border_hit {
            Some(ActionRefusal::WorldBorder)
        } else if !hit_id.is_some_and(|id| id != self.mapping.default_id)
            || target_id.is_none()
            || packed.is_none()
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
        let cursor = self.host.cursor();
        let placement_target = target_cell.unwrap_or(hit); // Unavailable branch refuses before use.
        let candidate = self
            .sequence
            .stage_placement(value.sequence)
            .map_err(GameplaySliceError::Sequence)?;
        if complete_resource {
            let PlacementInventory::Content(current) = current_slot else {
                return Err(GameplaySliceError::Mapping);
            };
            let publication = self
                .peer
                .prepare_resource_placement(
                    hit_packet,
                    success_packet,
                    actual_packet,
                    (*current).clone(),
                    self.limits.gameplay,
                    self.limits.inventory,
                )
                .map_err(publication_error)?;
            if let Some(error) = refusal {
                candidate.commit();
                self.sequence
                    .invalidate_world(self.host.editor().revision());
                publication.publish_refusal();
                return Ok(GameplayReport::Action {
                    sequence: value.sequence,
                    result: Err(error),
                });
            }
            match self.host.prepare_resource_placement(
                actor_revision,
                world_revision,
                placement_target,
                expected,
                source_slot.ok_or(GameplaySliceError::Mapping)?,
            ) {
                Ok(prepared) => {
                    let publication = publication
                        .refine_success(mapping, tool, prepared.inventory(), cursor)
                        .map_err(legacy_peer_error)?;
                    let outcome = prepared.commit();
                    candidate.commit();
                    self.sequence
                        .invalidate_world(self.host.editor().revision());
                    publication.publish_success();
                    return Ok(GameplayReport::Action {
                        sequence: value.sequence,
                        result: Ok(Some(SliceOutcome::Placed(outcome))),
                    });
                }
                Err(error) => {
                    let failure = ActionRefusal::Model(authority_legacy_failure(error, position));
                    candidate.commit();
                    self.sequence
                        .invalidate_world(self.host.editor().revision());
                    publication.publish_refusal();
                    return Ok(GameplayReport::Action {
                        sequence: value.sequence,
                        result: Err(failure),
                    });
                }
            }
        }
        let publication = self
            .peer
            .prepare_placement(
                ironleaf_integration::peer_inventory::PlacementBlocks {
                    hit: hit_packet,
                    success: success_packet,
                    actual: actual_packet,
                },
                success_inventory,
                current_slot,
                self.limits.gameplay,
                self.limits.inventory,
            )
            .map_err(publication_error)?;
        let result = match refusal {
            Some(error) => Err(error),
            None if resource_mode => match self.host.prepare_resource_placement(
                actor_revision,
                world_revision,
                placement_target,
                expected,
                source_slot.ok_or(GameplaySliceError::Mapping)?,
            ) {
                Ok(prepared) => {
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
                    expected,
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
            publication.publish_success();
        } else {
            publication.publish_refusal();
        }
        Ok(GameplayReport::Action {
            sequence: value.sequence,
            result,
        })
    }
    fn use_item(&mut self, value: gameplay::UseItem) -> Result<GameplayReport, GameplaySliceError> {
        if self.controlled.is_some() {
            self.count()?;
            let stamp = self
                .controlled
                .as_ref()
                .ok_or(GameplaySliceError::Unsupported)?
                .binding
                .current()
                .map_err(|_| GameplaySliceError::Mapping)?;
            if stamp.state_id() != self.peer.inventory_state() {
                return Err(GameplaySliceError::Mapping);
            }
            let projection = self.controlled_projection()?;
            let publication = self
                .peer
                .prepare_controlled_current(
                    stamp,
                    &projection,
                    None,
                    self.limits.gameplay,
                    self.limits.inventory,
                )
                .map_err(publication_error)?;
            self.sequence
                .stage_receipt(value.sequence)
                .map_err(GameplaySliceError::Sequence)?
                .commit();
            publication.publish();
            return Ok(GameplayReport::Action {
                sequence: value.sequence,
                result: Err(ActionRefusal::UnsupportedItemUse),
            });
        }
        // No usable item behavior exists in this milestone. Preencode complete
        // correction before receipt state: finite rotation is not movement.
        self.peer
            .next_inventory_state()
            .map_err(publication_error)?;
        self.count()?;
        let actor = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?;
        let content = ironleaf_integration::peer_inventory::project_legacy_inventory(
            self.mapping,
            self.tool,
            actor.inventory,
            self.host.cursor(),
        )
        .map_err(legacy_peer_error)?;
        let publication = self
            .peer
            .prepare_unsupported_item_use(content, self.limits.inventory)
            .map_err(publication_error)?;
        self.sequence
            .stage_receipt(value.sequence)
            .map_err(GameplaySliceError::Sequence)?
            .commit();
        publication.publish();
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
        if self.peer.queued_outputs() != 0 {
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
        if self.peer.queued_outputs() != 0 {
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
                .unwrap_or_else(|| self.host.region_table().map_or(0, |(id, _, _)| id));
            let request = play_inventory_request::decode_for_container(payload, container)
                .map_err(GameplaySliceError::InventoryRequest)?;
            if self.teleport.pending().is_some() {
                return Err(GameplaySliceError::PendingPosition);
            }
            if self.controlled.is_some() {
                let input = if self.close_pending {
                    ironleaf_integration::peer_inventory::ControlledPeerInput::DeferredClose(
                        &request,
                    )
                } else {
                    ironleaf_integration::peer_inventory::ControlledPeerInput::Click(&request)
                };
                self.apply_controlled_peer(input)?
            } else {
                let wire = self.legacy_wire_context();
                let deferred = self.close_pending;
                let input = if deferred {
                    ironleaf_integration::peer_inventory::LegacyInventoryInput::DeferredClose(
                        &request,
                    )
                } else {
                    ironleaf_integration::peer_inventory::LegacyInventoryInput::Click(&request)
                };
                let result = self
                    .host
                    .apply_legacy_peer_inventory(&mut self.peer, &mut self.visible, input, wire)
                    .map_err(authority_inventory)?
                    .map_err(legacy_peer_error)?;
                if deferred {
                    self.close_pending = false;
                }
                self.map_legacy_inventory_transition(result)
            }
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
            } else if let Some((table_id, _, _)) = self.host.region_table() {
                let close = ironleaf_java::menu_lifecycle::decode_close_container(
                    payload,
                    ironleaf_java::menu_lifecycle::MenuLifecycleLimits {
                        maximum_payload_bytes: 512,
                    },
                )
                .map_err(|_| GameplaySliceError::Mapping)?;
                if close.container_id != table_id {
                    return Err(GameplaySliceError::Mapping);
                }
            } else {
                ironleaf_java::play_controls::decode(id, payload, 0)
                    .map_err(GameplaySliceError::Control)?;
            }
            if self.teleport.pending().is_some() {
                self.peer.interrupt_drag_for_deferred_close();
                self.close_pending = true;
                GameplayReport::InventoryCloseDeferred
            } else if self.controlled.is_none() {
                self.close_legacy_or_region_table()?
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
                    // The resource-yard client already selected this slot locally.
                    // An echo can overwrite a newer selection while it is in flight.
                    let publication = if self.controlled.is_none()
                        && matches!(self.sequence, ActionTracking::Resource(_))
                    {
                        None
                    } else {
                        Some(
                            self.peer
                                .prepare_selected(selected, self.limits.inventory)
                                .map_err(publication_error)?,
                        )
                    };
                    self.sequence
                        .select(selected)
                        .map_err(|_| GameplaySliceError::Unsupported)?;
                    self.selected = selected;
                    if let Some(publication) = publication {
                        publication.publish();
                    }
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
#[path = "region_survival_loop_tests.rs"]
mod region_survival_loop_tests;

#[cfg(test)]
mod gameplay_owner_size_test {
    use super::*;
    #[test]
    fn gameplay_owner_stays_within_existing_inline_budget() {
        assert!(std::mem::size_of::<GameplaySlice>() <= 12_288);
    }
}
