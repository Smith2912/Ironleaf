//! Inactive original shared-alpha resume and private transaction staging.
//!
//! The one-shot storage bundle remains the sole checkpoint lineage. Temporary
//! restoration projections are private until every conversion succeeds. The
//! retained checkpoint is an immutable historical snapshot, never a second live
//! world or a rollback source. Model permits can stage a structural peer; they
//! do not establish authentication, readiness or a native frontend.
#[cfg(all(test, unix))]
use crate::actors::PreparedActorExtraction;
use crate::{
    actors::{
        ActorCheckpointError, ActorHandle, ActorInventoryError, ActorLimits, Actors,
        PreparedActorInventory,
    },
    bindings::{BindingError, BindingLimits, BindingToken, Bindings, HostPlayerKey},
    edit_owner::{ChunkEditor, EditError},
    peer_inventory::{
        InitialLoadingPackets, RecoveryPeerInputs, SharedDragStep, SharedPeerError,
        SharedPeerProtocol,
    },
    shared_peer_profile::SharedPeerProfile,
};
use ironleaf_sim::inventory::{
    ClickButton, CollectionDirection, InventoryAction, InventoryError, InventoryLayout,
    InventorySession, ItemId, Stack, ToolWear,
};
#[cfg(all(test, unix))]
use ironleaf_sim::inventory::{InventoryExtraction, InventorySource};
#[cfg(all(test, unix))]
use ironleaf_storage::resources::StoredGroundItem;
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack},
    host::{
        StoredActors,
        shared_alpha::{ResumeBundle, SharedError, SharedReceipt, shared_alpha_v2::ResumeBundleV2},
    },
    playable::{IdentityEntry, MotionEntry, PlayableLimits, PlayableRecord},
    resources::StoredGroundState,
    shared_alpha_record::{
        SharedAlphaRecord, SurvivalError, SurvivalLedger, SurvivalLimits, SurvivalProfile,
        validate_shared_alpha_record,
    },
};
use ironleaf_world::ChunkSnapshot;
use ironleaf_world::snapshot::SnapshotLimits;

const MAX_ACTOR_SLOTS: usize = 256;
const MAX_PLAYERS: usize = 2;
const PLAYER_SLOTS: usize = 41;
const MAX_WORLD_ENTRIES: usize = 4096;

#[derive(Debug)]
pub enum SharedResumeError {
    Shape,
    Allocation,
    Inventory(InventoryError),
    Actor(ActorCheckpointError),
    World(EditError),
    Binding(BindingError),
    Ground(ironleaf_sim::ground_items::GroundItemError),
}

/// Failure returns the identical store-bound resume bundle; it must not be
/// dropped as a substitute for reconciliation or rebuilt from DTOs.
/// Boxing a failure may abort on OOM; in-memory custody is not then guaranteed.
#[must_use]
pub struct SharedResumeFailure {
    pub bundle: ResumeBundle,
    pub error: SharedResumeError,
}

/// A v2 resume failure retains the exact storage owner and its receipt.
#[must_use]
pub struct SharedResumeV2Failure {
    pub bundle: ResumeBundleV2,
    pub error: SharedResumeError,
}

enum SharedOwnerBundle {
    V1(Box<ResumeBundle>),
    V2(Box<ResumeBundleV2>),
}

impl SharedOwnerBundle {
    fn record(&self) -> &SharedAlphaRecord {
        match self {
            Self::V1(bundle) => bundle.record(),
            Self::V2(bundle) => &bundle.record().record,
        }
    }

    fn generation(&self) -> u64 {
        match self {
            Self::V1(bundle) => bundle.generation(),
            Self::V2(bundle) => bundle.generation(),
        }
    }
}

type PreparedResume = (
    ChunkEditor,
    Actors,
    Bindings,
    Vec<PlayerCustody>,
    SurvivalProfile,
    SurvivalLedger,
    [Option<StoredStack>; 9],
    Option<[u8; 16]>,
    ironleaf_sim::ground_items::GroundItems,
);

struct PlayerCustody {
    identity: HostPlayerKey,
    actor: ActorHandle,
    cursor: InventorySession,
    motion: MotionEntry,
    peer: Option<SharedPeerProtocol>,
    tracking: Option<crate::action_tracking::ActionTracking>,
    mining_policy: Option<crate::fractional_survival::ControlledMiningPolicy>,
    #[cfg(test)]
    selected: u8,
    association: Option<shared_association::AssociationRecord>,
    native_output: Option<shared_model_api::SharedOutputSource>,
    loading_reservation: Option<u64>,
    v2_loading_permit: Option<shared_model_api::SharedV2LoadingPermit>,
}

#[path = "shared_association.rs"]
mod shared_association;
#[path = "shared_item_credit.rs"]
mod shared_item_credit;
#[path = "shared_live_ground.rs"]
mod shared_live_ground;
#[path = "shared_model_api.rs"]
mod shared_model_api;
#[path = "shared_motion.rs"]
mod shared_motion;
#[path = "shared_v2_checkpoint.rs"]
mod shared_v2_checkpoint;
#[path = "shared_v2_items.rs"]
mod shared_v2_items;
#[path = "shared_v2_play.rs"]
mod shared_v2_play;
#[path = "shared_v2_recovery.rs"]
mod shared_v2_recovery;
pub use crate::shared_peer_profile::SharedProjectionError;
pub use shared_association::AssociationError;
pub use shared_item_credit::SharedItemTickCredit;
pub use shared_live_ground::SharedCommittedEpoch;
#[cfg(feature = "shared-snapshot-renderer")]
pub use shared_model_api::GuardedInitialPlan;
pub use shared_model_api::{
    GuardedV2LoadingFacts, PreparedSharedInitialBatch, PreparedSharedInitialFrames,
    PreparedSharedOutput, PreparedV2Combined, PreparedV2CombinedError, PreparedV2InitialCorrection,
    PreparedV2LoadingFrames, PreparedV2LoadingGuard, SharedInitialBatchReceipt,
    SharedInitialFrameError, SharedLoadingCapture, SharedModelIssuer, SharedOperationError,
    SharedOperationOutcome, SharedOperationResult, SharedOutputError, SharedOutputReceipt,
    SharedOutputSource, SharedPeerRefusal, SharedResidentDeclaration, SharedResidentPermit,
    SharedV2IdentityComparison, SharedV2LoadingHandle, SharedV2LoadingIssuer,
    SharedV2LoadingStartFailure, SharedV2MotionRestoreFailure,
};
pub use shared_v2_checkpoint::{PreparedSharedV2Checkpoint, SharedV2CheckpointError};
pub use shared_v2_items::{
    CommittedSharedItems, PreparedSharedItems, SharedItemError, SharedItemOutcome,
};
pub(crate) use shared_v2_items::{
    SharedDropPreview, SharedGroundVisibilityPreview, SharedPickupPreview, SharedV2PickupCapability,
};
pub(crate) use shared_v2_play::SharedMotionWitness;
pub use shared_v2_play::{
    CommittedSharedGroupMotion, SharedDigOutcome, SharedGroupMotionInput, SharedPlayError,
    SharedPlayInput, SharedPlayInventoryOutcome,
};

#[cfg(all(test, unix))]
enum SharedDropError {
    Frozen,
    Binding(BindingError),
    UnknownPlayer,
    StaleMotion,
    Shape,
    Allocation,
    Inventory(ActorInventoryError),
    Ground(ironleaf_sim::ground_items::GroundItemError),
    Overflow,
    Snapshot(SharedCheckpointError),
    Record(SurvivalError),
    Peer(SharedPeerError),
    MiningOwnerUnavailable,
}

#[cfg(all(test, unix))]
impl std::fmt::Debug for SharedDropError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Frozen => formatter.write_str("Frozen"),
            Self::Binding(error) => formatter.debug_tuple("Binding").field(error).finish(),
            Self::UnknownPlayer => formatter.write_str("UnknownPlayer"),
            Self::StaleMotion => formatter.write_str("StaleMotion"),
            Self::Shape => formatter.write_str("Shape"),
            Self::Allocation => formatter.write_str("Allocation"),
            Self::Inventory(error) => formatter.debug_tuple("Inventory").field(error).finish(),
            Self::Ground(error) => formatter.debug_tuple("Ground").field(error).finish(),
            Self::Overflow => formatter.write_str("Overflow"),
            Self::Snapshot(error) => formatter.debug_tuple("Snapshot").field(error).finish(),
            Self::Record(error) => formatter.debug_tuple("Record").field(error).finish(),
            Self::Peer(error) => formatter.debug_tuple("Peer").field(error).finish(),
            Self::MiningOwnerUnavailable => formatter.write_str("MiningOwnerUnavailable"),
        }
    }
}

#[derive(Debug)]
pub enum SharedMotionReadError {
    UnknownPlayer,
    Snapshot(SharedCheckpointError),
    Motion(crate::motion_checkpoint::MotionCheckpointError),
}

/// This owner-bound candidate has no commit operation until both recipients'
/// visibility and output reservations can be held by the same compositor.
#[cfg(all(test, unix))]
#[must_use = "dropping the candidate leaves live custody unchanged"]
struct PreparedSharedDrop<'a> {
    extraction: PreparedActorExtraction<'a>,
    ground: ironleaf_sim::ground_items::PreparedGroundChange<'a>,
    next_ground: StoredGroundState,
    ledger: &'a mut SurvivalLedger,
    next_ledger: SurvivalLedger,
    motion: &'a mut MotionEntry,
    item: ironleaf_sim::ground_items::GroundItem,
    _world: &'a ChunkEditor,
}
#[cfg(all(test, unix))]
struct SharedDropOwners<'a> {
    actors: &'a mut Actors,
    cursor: &'a mut InventorySession,
    motion: &'a mut MotionEntry,
    ground: &'a mut ironleaf_sim::ground_items::GroundItems,
    ledger: &'a mut SurvivalLedger,
    world: &'a ChunkEditor,
}
#[cfg(all(test, unix))]
struct SharedDropRequest {
    candidate: SharedAlphaRecord,
    player: HostPlayerKey,
    handle: ActorHandle,
    actor_revision: u64,
    position: ironleaf_model::BlockPos,
    extraction: InventoryExtraction,
}
#[cfg(all(test, unix))]
impl PreparedSharedDrop<'_> {
    fn commit_private(self) {
        let report = self.extraction.commit();
        self.ground.commit();
        // The bounded validated DTO was a preview only, never live custody.
        let _validated_preview = self.next_ground;
        *self.ledger = self.next_ledger;
        self.motion.revision = report.inventory.revision;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OwnerMode {
    Operational,
    V2AdvancementHeld,
    V2Operational,
    V2Retired,
    Faulted,
}

#[derive(Debug, PartialEq, Eq)]
enum SharedUnresolvedProposal {
    V1(SharedAlphaRecord),
    V2(ironleaf_storage::shared_alpha_v2::SharedAlphaRecordV2),
}

/// Model transaction fence only. Concrete C session custody supplies authentication.
pub(super) struct SharedV2ActionFence {
    before: SharedCommittedEpoch,
    next_epoch: u64,
}

/// Exclusive resumed model custody. Peer reservation is not network admission.
/// Checkpointing requires no active association or retained private peer.
#[must_use]
pub struct SharedAlphaOwner {
    bundle: SharedOwnerBundle,
    world: ChunkEditor,
    actors: Actors,
    bindings: Bindings,
    players: Vec<PlayerCustody>,
    profile: SurvivalProfile,
    ledger: SurvivalLedger,
    table: [Option<StoredStack>; 9],
    table_owner: Option<[u8; 16]>,
    ground: ironleaf_sim::ground_items::GroundItems,
    committed: Option<SharedCommittedEpoch>,
    mode: OwnerMode,
    unresolved: Option<SharedUnresolvedProposal>,
    v2_retirement: Option<shared_model_api::V2Retirement>,
    association_generation: u64,
    subscriber_generation: u64,
    loading_epoch: u64,
    v2_motion: Option<shared_motion::SharedV2Motion>,
    v2_cutover_hold: Option<shared_model_api::V2CutoverHold>,
}

/// An inactive model preview. Identity is a resident key, not authenticated
/// session evidence; this value grants no authority to encode or send output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedInventoryIntent {
    pub player: HostPlayerKey,
    pub slots: [Option<Stack>; PLAYER_SLOTS],
    pub cursor: Option<Stack>,
    pub actor_revision: u64,
    pub menu_revision: u64,
}

#[derive(Debug)]
pub enum SharedInventoryError {
    Frozen,
    ActiveBinding,
    UnknownPlayer,
    UnsupportedSlot,
    StaleMotion,
    Inventory(ActorInventoryError),
    Shape,
}

#[derive(Debug)]
enum SharedPeerTransactionError {
    Frozen,
    Binding(BindingError),
    UnknownPlayer,
    PeerUnavailable,
    ProfileMismatch,
    Unsupported,
    StaleMotion,
    Inventory(ActorInventoryError),
    Actor(crate::actors::ActorError),
    Peer(SharedPeerError),
}

#[derive(Debug)]
enum SharedPeerOutcome {
    Applied,
    DragCollected(u8),
    Refused(SharedPeerError),
}
#[derive(Debug)]
struct SharedPeerTransition {
    outcome: SharedPeerOutcome,
    inventory: Option<SharedInventoryIntent>,
}
impl SharedPeerTransition {
    fn applied(inventory: SharedInventoryIntent) -> Self {
        Self {
            outcome: SharedPeerOutcome::Applied,
            inventory: Some(inventory),
        }
    }
    fn drag_collected(count: u8) -> Self {
        Self {
            outcome: SharedPeerOutcome::DragCollected(count),
            inventory: None,
        }
    }
    fn refused(error: SharedPeerError) -> Self {
        Self {
            outcome: SharedPeerOutcome::Refused(error),
            inventory: None,
        }
    }
}

/// Private owner/actor/cursor borrow with a read-only semantic candidate.
/// No production commit exists until C owns a reviewed composite reservation.
#[must_use = "dropping an uncommitted preview preserves actor and cursor custody"]
pub struct PreparedSharedInventoryClick<'a> {
    _prepared: PreparedActorInventory<'a>,
    intent: SharedInventoryIntent,
    motion: &'a mut MotionEntry,
}
impl PreparedSharedInventoryClick<'_> {
    pub fn intent(&self) -> &SharedInventoryIntent {
        &self.intent
    }
    fn commit_private(self) -> SharedInventoryIntent {
        let report = self._prepared.commit();
        self.motion.revision = report.revision;
        self.intent
    }
    /// This synthetic publication is unavailable to production callers. A
    /// real compositor must reserve all output before any state mutation.
    #[cfg(all(test, unix))]
    fn commit_model_only(self) -> SharedInventoryIntent {
        self.commit_private()
    }
}

/// Errors never expose a mutable store, arbitrary-record checkpoint or a
/// replacement owner. A persistence error freezes the owner and retains the
/// exact candidate until an independently reviewed reconciliation path exists.
#[derive(Debug)]
pub enum SharedCheckpointError {
    Frozen,
    ActiveBinding,
    ActivePeer,
    Generation,
    Stale,
    Shape,
    Allocation,
    World(EditError),
    Actor(ActorCheckpointError),
    Record(SurvivalError),
    Persist(SharedError),
    Ground(ironleaf_sim::ground_items::GroundItemError),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PlayerStamp {
    identity: HostPlayerKey,
    actor: ActorHandle,
    revision: u64,
    menu_revision: u64,
    cursor: Option<Stack>,
    motion: MotionEntry,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct OwnerStamp {
    generation: u64,
    world_revision: u64,
    actors_revision: u64,
    players: [Option<PlayerStamp>; MAX_PLAYERS],
    ledger_revision: u64,
    ledger: SurvivalLedger,
    ground_revision: u64,
    ground_tick: u64,
    ground_next_id: u64,
    table: [Option<StoredStack>; 9],
    table_owner: Option<[u8; 16]>,
}

/// One exclusive owner borrow; cannot be constructed from a caller record or
/// applied to a different owner. Drop before commit discards only the detached
/// candidate, without any live or filesystem mutation.
#[must_use = "commit the exact owner-bound checkpoint or discard it unchanged"]
pub struct PreparedSharedOwnerCheckpoint<'a> {
    owner: &'a mut SharedAlphaOwner,
    stamp: OwnerStamp,
    candidate: SharedAlphaRecord,
}

impl PreparedSharedOwnerCheckpoint<'_> {
    pub fn commit(self) -> Result<SharedReceipt, SharedCheckpointError> {
        if self.owner.stamp()? != self.stamp {
            return Err(SharedCheckpointError::Stale);
        }
        validate_shared_alpha_record(&self.candidate, checkpoint_limits())
            .map_err(SharedCheckpointError::Record)?;
        let SharedOwnerBundle::V1(bundle) = &mut self.owner.bundle else {
            return Err(SharedCheckpointError::Frozen);
        };
        match bundle.persist(self.candidate, self.stamp.generation) {
            Ok(receipt) => {
                let generation = receipt.generation();
                // A reports success only after durable, verified publication.
                self.owner
                    .world
                    .acknowledge_coherent_checkpoint(generation, true);
                self.owner
                    .actors
                    .acknowledge_coherent_checkpoint(generation, true);
                Ok(receipt)
            }
            Err(failure) => {
                self.owner.mode = OwnerMode::Faulted;
                self.owner.unresolved = Some(SharedUnresolvedProposal::V1(failure.proposed));
                Err(SharedCheckpointError::Persist(failure.error))
            }
        }
    }
}

fn checkpoint_limits() -> SurvivalLimits {
    SurvivalLimits {
        maximum_bytes: 1_048_576,
        maximum_ground_items: 256,
        maximum_tool_durability: u32::MAX,
        playable: PlayableLimits {
            maximum_bytes: 1_048_576,
            maximum_identities: MAX_PLAYERS,
            world: SnapshotLimits {
                maximum_bytes: 1_048_576,
                maximum_entries: MAX_WORLD_ENTRIES,
            },
            actors: ActorRecordLimits {
                maximum_bytes: 1_048_576,
                maximum_actors: MAX_PLAYERS,
                maximum_slots_per_actor: PLAYER_SLOTS + 1,
                maximum_total_slots: (PLAYER_SLOTS + 1) * MAX_PLAYERS,
            },
        },
    }
}

fn stored_stack(value: Stack) -> StoredStack {
    StoredStack {
        item: value.item().0,
        count: value.count(),
        wear: value
            .wear()
            .map(|wear| ironleaf_storage::actors::StoredToolWear {
                damage: wear.damage(),
                maximum: wear.maximum(),
            }),
    }
}

fn restore_stack(stored: StoredStack) -> Result<Stack, InventoryError> {
    match stored.wear {
        None => Stack::new(ItemId(stored.item), stored.count),
        Some(wear) if stored.count == 1 => ToolWear::new(wear.damage, wear.maximum)
            .map(|value| Stack::tool(ItemId(stored.item), value)),
        Some(_) => Err(InventoryError::ToolCountCapacity),
    }
}

impl SharedAlphaOwner {
    /// Read the already retained motion through the original validated adapter.
    /// This neither advances time nor selects a profile, geometry or admission.
    fn retained_player_motion(
        &self,
        player: HostPlayerKey,
    ) -> Result<Option<ironleaf_sim::player_motion::MotionSnapshot>, SharedMotionReadError> {
        let resident = self
            .players
            .iter()
            .find(|p| p.identity == player)
            .ok_or(SharedMotionReadError::UnknownPlayer)?;
        let slot = u32::try_from(resident.actor.slot())
            .map_err(|_| SharedMotionReadError::UnknownPlayer)?;
        let snapshot = self.snapshot().map_err(SharedMotionReadError::Snapshot)?;
        crate::motion_checkpoint::retained_motion(
            &snapshot.playable,
            checkpoint_limits().playable,
            slot,
        )
        .map_err(SharedMotionReadError::Motion)
    }

    /// Synthetic ingress exercises the original selection state only; no
    /// production peer issuer or selected-item policy has been admitted.
    #[cfg(all(test, unix))]
    fn synthetic_select(
        &mut self,
        player: HostPlayerKey,
        binding: BindingToken,
        generation: u64,
        selected: u8,
    ) -> Result<(), SharedPeerTransactionError> {
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(SharedPeerTransactionError::Frozen);
        }
        let handle = self
            .bindings
            .resolve(binding, &self.actors)
            .map_err(SharedPeerTransactionError::Binding)?;
        if self.bindings.lookup(player) != Some(binding) {
            return Err(SharedPeerTransactionError::Binding(
                BindingError::InvalidHandle,
            ));
        }
        let target = self
            .players
            .iter_mut()
            .find(|p| p.identity == player)
            .ok_or(SharedPeerTransactionError::UnknownPlayer)?;
        if target.actor != handle {
            return Err(SharedPeerTransactionError::Binding(
                BindingError::InvalidHandle,
            ));
        }
        let peer = target
            .peer
            .as_mut()
            .ok_or(SharedPeerTransactionError::PeerUnavailable)?;
        if !peer.matches_profile(&self.profile) {
            return Err(SharedPeerTransactionError::ProfileMismatch);
        }
        let tracking = target
            .tracking
            .as_mut()
            .ok_or(SharedPeerTransactionError::Unsupported)?;
        let output = peer
            .prepare_selection(generation, selected)
            .map_err(SharedPeerTransactionError::Peer)?;
        tracking
            .select(selected)
            .map_err(|_| SharedPeerTransactionError::Unsupported)?;
        target.selected = selected;
        output.commit();
        Ok(())
    }

    /// Synthetic fixed-subscriber exercise only. Production has no admitted
    /// player entity identities, subscriber set or connection generations.
    #[cfg(all(test, unix))]
    fn synthetic_drop_to_subscribers(
        &mut self,
        player: HostPlayerKey,
        binding: BindingToken,
        generation: u64,
        observer: Option<(HostPlayerKey, BindingToken, u64)>,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
    ) -> Result<(), SharedDropError> {
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(SharedDropError::Frozen);
        }
        let handle = self
            .bindings
            .resolve(binding, &self.actors)
            .map_err(SharedDropError::Binding)?;
        if self.bindings.lookup(player) != Some(binding) {
            return Err(SharedDropError::Binding(BindingError::InvalidHandle));
        }
        let actor = self
            .actors
            .view(handle)
            .map_err(|_| SharedDropError::Shape)?;
        let revision = actor.revision;
        let position = actor.position;
        let mut before = [None; PLAYER_SLOTS];
        if actor.inventory.slots().len() != PLAYER_SLOTS {
            return Err(SharedDropError::Shape);
        }
        before.copy_from_slice(actor.inventory.slots());
        let source = if !matches!(request.button, 0 | 1) {
            Err(SharedPeerError::UnsupportedMode)
        } else if request.slot == -999 && matches!(request.mode, 0 | 1) {
            Ok(InventorySource::Cursor)
        } else if request.mode == 4 {
            InventoryLayout::player_custody_slot(request.slot)
                .ok()
                .filter(|slot| *slot < 36)
                .map(InventorySource::Slot)
                .ok_or(SharedPeerError::UnsupportedSlot)
        } else {
            Err(SharedPeerError::UnsupportedMode)
        };
        let first = self
            .players
            .iter()
            .position(|p| p.identity == player)
            .ok_or(SharedDropError::UnknownPlayer)?;
        if self.players[first].actor != handle || self.players[first].motion.revision != revision {
            return Err(SharedDropError::StaleMotion);
        }
        let second = if let Some((key, token, observer_generation)) = observer {
            let h = self
                .bindings
                .resolve(token, &self.actors)
                .map_err(SharedDropError::Binding)?;
            if self.bindings.lookup(key) != Some(token) {
                return Err(SharedDropError::Binding(BindingError::InvalidHandle));
            }
            let index = self
                .players
                .iter()
                .position(|p| p.identity == key)
                .ok_or(SharedDropError::UnknownPlayer)?;
            if index == first || self.players[index].actor != h {
                return Err(SharedDropError::Shape);
            }
            Some((index, observer_generation))
        } else {
            None
        };
        let proposed_entity = i32::try_from(self.ground.next_id())
            .ok()
            .and_then(|id| id.checked_add(16));
        let entity_collision = proposed_entity.is_none_or(|id| {
            id <= 16
                || self
                    .players
                    .iter()
                    .filter_map(|resident| resident.peer.as_ref())
                    .any(|peer| peer.player_entity() == id)
        });
        // Avoid the full validation snapshot when early peer or request checks
        // will refuse, or when the request has no extraction.
        let initial_peer = self.players[first]
            .peer
            .as_ref()
            .ok_or(SharedDropError::Shape)?;
        let current_cursor = self.players[first].cursor.cursor();
        let has_extraction = match source.as_ref() {
            Ok(InventorySource::Cursor) => current_cursor.is_some(),
            Ok(InventorySource::Slot(slot)) => current_cursor.is_none() && before[*slot].is_some(),
            Err(_) => false,
        };
        let candidate = if has_extraction
            && !entity_collision
            && initial_peer.matches_profile(&self.profile)
            && initial_peer.preflight(generation, request).is_ok()
            && !initial_peer.drag_active()
        {
            Some(self.snapshot().map_err(SharedDropError::Snapshot)?)
        } else {
            None
        };
        let (target, other) = if let Some((index, _)) = second {
            let (a, b) = Self::split_residents(&mut self.players, first, index)
                .ok_or(SharedDropError::Shape)?;
            (a, Some(b))
        } else {
            (&mut self.players[first], None)
        };
        let peer = target.peer.as_mut().ok_or(SharedDropError::Shape)?;
        if !peer.matches_profile(&self.profile) {
            return Err(SharedDropError::Shape);
        }
        let refusal = match peer.preflight(generation, request) {
            Err(error) => Some(error),
            Ok(()) if peer.drag_active() => Some(SharedPeerError::DragInterrupted),
            Ok(()) => None,
        };
        if let Some(error) = refusal {
            if error.permits_resync() {
                let current = self
                    .actors
                    .view(handle)
                    .map_err(|_| SharedDropError::Shape)?;
                peer.prepare_resync(generation, current.inventory, target.cursor.cursor())
                    .map_err(SharedDropError::Peer)?
                    .commit();
            }
            return Err(SharedDropError::Peer(error));
        }
        let source = match source {
            Ok(source) => source,
            Err(error) => {
                let current = self
                    .actors
                    .view(handle)
                    .map_err(|_| SharedDropError::Shape)?;
                peer.prepare_resync(generation, current.inventory, target.cursor.cursor())
                    .map_err(SharedDropError::Peer)?
                    .commit();
                return Err(SharedDropError::Peer(error));
            }
        };
        let current_cursor = target.cursor.cursor();
        let expected = match source {
            InventorySource::Slot(slot) => before[slot],
            InventorySource::Cursor => current_cursor,
        };
        let zero = (request.mode == 4 && current_cursor.is_some()) || expected.is_none();
        if zero {
            let current = self
                .actors
                .view(handle)
                .map_err(|_| SharedDropError::Shape)?;
            let error = match peer.prepare_zero_drop(
                generation,
                request,
                source,
                &before,
                current.inventory,
                target.cursor.cursor(),
            ) {
                Ok(output) => {
                    output.commit();
                    return Ok(());
                }
                Err(error) => error,
            };
            if error.permits_resync() {
                peer.prepare_resync(generation, current.inventory, target.cursor.cursor())
                    .map_err(SharedDropError::Peer)?
                    .commit();
            }
            return Err(SharedDropError::Peer(error));
        }
        if entity_collision {
            return Err(SharedDropError::Shape);
        }
        let expected = expected.ok_or(SharedDropError::Shape)?;
        let all = match source {
            InventorySource::Cursor => request.button == 0,
            InventorySource::Slot(_) => request.button == 1,
        };
        let count = if all { expected.count() } else { 1 };
        let prepared = Self::prepare_shared_drop_fields(
            SharedDropOwners {
                actors: &mut self.actors,
                cursor: &mut target.cursor,
                motion: &mut target.motion,
                ground: &mut self.ground,
                ledger: &mut self.ledger,
                world: &self.world,
            },
            SharedDropRequest {
                candidate: candidate.ok_or(SharedDropError::Shape)?,
                player,
                handle,
                actor_revision: revision,
                position,
                extraction: InventoryExtraction {
                    source,
                    expected_stack: expected,
                    count,
                },
            },
        )?;
        let error = match peer.prepare_drop(
            generation,
            prepared.item,
            Some(crate::peer_inventory::SharedDropInitiator {
                request,
                source,
                count,
                before: &before,
                candidate: prepared.extraction.inventory(),
                cursor: prepared.extraction.cursor(),
            }),
        ) {
            Ok(first_output) => {
                let second_output =
                    if let (Some(other), Some((_, observer_generation))) = (other, second) {
                        let peer = other.peer.as_mut().ok_or(SharedDropError::Shape)?;
                        if !peer.matches_profile(&self.profile) {
                            return Err(SharedDropError::Shape);
                        }
                        Some(
                            peer.prepare_drop(observer_generation, prepared.item, None)
                                .map_err(SharedDropError::Peer)?,
                        )
                    } else {
                        None
                    };
                let Some(tracking) = target.tracking.as_mut() else {
                    // Returning drops the second and first output guards, then
                    // the model candidate, in reverse acquisition order.
                    return Err(SharedDropError::MiningOwnerUnavailable);
                };
                prepared.commit_private();
                tracking.cancel_mining();
                first_output.commit();
                if let Some(output) = second_output {
                    output.commit();
                }
                return Ok(());
            }
            Err(error) => error,
        };
        drop(prepared);
        if error.permits_resync() {
            let current = self
                .actors
                .view(handle)
                .map_err(|_| SharedDropError::Shape)?;
            peer.prepare_resync(generation, current.inventory, target.cursor.cursor())
                .map_err(SharedDropError::Peer)?
                .commit();
        }
        Err(SharedDropError::Peer(error))
    }

    /// Resolve two different resident positions without aliasing. This is only
    /// an in-owner borrow split; identities and connection generations must be
    /// validated independently before either recipient can be reserved.
    #[cfg(all(test, unix))]
    fn split_residents(
        players: &mut [PlayerCustody],
        first: usize,
        second: usize,
    ) -> Option<(&mut PlayerCustody, &mut PlayerCustody)> {
        if first == second || first >= players.len() || second >= players.len() {
            return None;
        }
        if first < second {
            let (left, right) = players.split_at_mut(second);
            Some((&mut left[first], &mut right[0]))
        } else {
            let (left, right) = players.split_at_mut(first);
            Some((&mut right[0], &mut left[second]))
        }
    }

    /// Stage a conserving extraction and stationary ground spawn. This private
    /// source slice grants neither admission nor permission to publish it.
    #[cfg(all(test, unix))]
    fn prepare_shared_drop(
        &mut self,
        player: HostPlayerKey,
        binding: BindingToken,
        source: InventorySource,
        expected_stack: Stack,
        count: u32,
    ) -> Result<PreparedSharedDrop<'_>, SharedDropError> {
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(SharedDropError::Frozen);
        }
        let handle = self
            .bindings
            .resolve(binding, &self.actors)
            .map_err(SharedDropError::Binding)?;
        if self.bindings.lookup(player) != Some(binding) {
            return Err(SharedDropError::Binding(BindingError::InvalidHandle));
        }
        let actor = self
            .actors
            .view(handle)
            .map_err(|_| SharedDropError::Shape)?;
        let actor_revision = actor.revision;
        let position = actor.position;
        let candidate = self.snapshot().map_err(SharedDropError::Snapshot)?;
        let target = self
            .players
            .iter_mut()
            .find(|p| p.identity == player)
            .ok_or(SharedDropError::UnknownPlayer)?;
        if target.actor != handle {
            return Err(SharedDropError::Binding(BindingError::InvalidHandle));
        }
        if target.motion.revision != actor_revision {
            return Err(SharedDropError::StaleMotion);
        }
        Self::prepare_shared_drop_fields(
            SharedDropOwners {
                actors: &mut self.actors,
                cursor: &mut target.cursor,
                motion: &mut target.motion,
                ground: &mut self.ground,
                ledger: &mut self.ledger,
                world: &self.world,
            },
            SharedDropRequest {
                candidate,
                player,
                handle,
                actor_revision,
                position,
                extraction: InventoryExtraction {
                    source,
                    expected_stack,
                    count,
                },
            },
        )
    }

    #[cfg(all(test, unix))]
    fn prepare_shared_drop_fields<'a>(
        owners: SharedDropOwners<'a>,
        request: SharedDropRequest,
    ) -> Result<PreparedSharedDrop<'a>, SharedDropError> {
        use ironleaf_sim::ground_items::GroundChange;
        let SharedDropOwners {
            actors,
            cursor,
            motion,
            ground,
            ledger,
            world,
        } = owners;
        let SharedDropRequest {
            mut candidate,
            player,
            handle,
            actor_revision,
            position,
            extraction,
        } = request;
        let menu_revision = cursor.revision();
        let extraction = actors
            .prepare_extraction(
                handle,
                actor_revision,
                cursor,
                extraction,
                InventoryLayout::player_custody(),
                menu_revision,
                PLAYER_SLOTS,
            )
            .map_err(SharedDropError::Inventory)?;

        let revision = ground.revision();
        let next_id = ground.next_id();
        let tick = ground.tick();
        let ground = ground
            .prepare_spawn(revision, position, extraction.removed(), 40)
            .map_err(SharedDropError::Ground)?;
        // prepare_spawn has already checked these successors in its original
        // error order; retain checked arithmetic for the stored preview too.
        let next_revision = revision.checked_add(1).ok_or(SharedDropError::Overflow)?;
        let next_id = next_id.checked_add(1).ok_or(SharedDropError::Overflow)?;
        let item = match ground.change() {
            GroundChange::Spawned(item) => item,
            _ => return Err(SharedDropError::Shape),
        };
        let next_ground =
            shared_live_ground::capture_entries(ground.preview(), next_revision, tick, next_id)
                .map_err(|error| match error {
                    SharedCheckpointError::Allocation => SharedDropError::Allocation,
                    _ => SharedDropError::Snapshot(error),
                })?;
        let mut next_ledger = *ledger;
        next_ledger.revision = next_ledger
            .revision
            .checked_add(1)
            .ok_or(SharedDropError::Overflow)?;
        let record = candidate
            .playable
            .actors
            .entries
            .iter_mut()
            .find(|a| a.slot as usize == handle.slot())
            .ok_or(SharedDropError::Shape)?;
        if record.inventory.len() != PLAYER_SLOTS + 1
            || extraction.inventory().slots().len() != PLAYER_SLOTS
        {
            return Err(SharedDropError::Shape);
        }
        for (destination, value) in record.inventory[..PLAYER_SLOTS]
            .iter_mut()
            .zip(extraction.inventory().slots())
        {
            *destination = value.map(stored_stack);
        }
        record.inventory[PLAYER_SLOTS] = extraction.cursor().map(stored_stack);
        record.revision = extraction.actor_revision();
        candidate
            .playable
            .identities
            .iter_mut()
            .find(|i| i.key == player.0)
            .ok_or(SharedDropError::Shape)?
            .revision = extraction.actor_revision();
        candidate
            .playable
            .motions
            .iter_mut()
            .find(|m| m.slot as usize == handle.slot())
            .ok_or(SharedDropError::Shape)?
            .revision = extraction.actor_revision();
        let mut candidate_entries = Vec::new();
        candidate_entries
            .try_reserve_exact(next_ground.entries.len())
            .map_err(|_| SharedDropError::Allocation)?;
        candidate_entries.extend_from_slice(&next_ground.entries);
        candidate.ground = StoredGroundState {
            revision: next_ground.revision,
            tick: next_ground.tick,
            next_id: next_ground.next_id,
            entries: candidate_entries,
        };
        candidate.ledger = next_ledger;
        validate_shared_alpha_record(&candidate, checkpoint_limits())
            .map_err(SharedDropError::Record)?;
        Ok(PreparedSharedDrop {
            extraction,
            ground,
            next_ground,
            ledger,
            next_ledger,
            motion,
            item,
            _world: world,
        })
    }

    /// Close returns carried/crafting custody through the real actor guard.
    /// A retained peer still needs a separate closed-release retirement proof.
    fn apply_shared_peer_close(
        &mut self,
        player: HostPlayerKey,
        binding: BindingToken,
        peer_generation: u64,
    ) -> Result<SharedInventoryIntent, SharedPeerTransactionError> {
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(SharedPeerTransactionError::Frozen);
        }
        let handle = self
            .bindings
            .resolve(binding, &self.actors)
            .map_err(SharedPeerTransactionError::Binding)?;
        if self.bindings.lookup(player) != Some(binding) {
            return Err(SharedPeerTransactionError::Binding(
                BindingError::InvalidHandle,
            ));
        }
        let actor = self
            .actors
            .view(handle)
            .map_err(SharedPeerTransactionError::Actor)?;
        let revision = actor.revision;
        let target = self
            .players
            .iter_mut()
            .find(|p| p.identity == player)
            .ok_or(SharedPeerTransactionError::UnknownPlayer)?;
        if target.actor != handle {
            return Err(SharedPeerTransactionError::Binding(
                BindingError::InvalidHandle,
            ));
        }
        if target.motion.revision != revision {
            return Err(SharedPeerTransactionError::StaleMotion);
        }
        let peer = target
            .peer
            .as_mut()
            .ok_or(SharedPeerTransactionError::PeerUnavailable)?;
        if !peer.matches_profile(&self.profile) {
            return Err(SharedPeerTransactionError::ProfileMismatch);
        }
        peer.preflight_close(peer_generation)
            .map_err(SharedPeerTransactionError::Peer)?;
        let menu_revision = target.cursor.revision();
        let prepared = self
            .actors
            .prepare_inventory(
                handle,
                revision,
                &mut target.cursor,
                InventoryAction::Close,
                InventoryLayout::player_custody(),
                menu_revision,
                PLAYER_SLOTS,
            )
            .map_err(SharedPeerTransactionError::Inventory)?;
        if prepared.inventory().slots().len() != PLAYER_SLOTS {
            return Err(SharedPeerTransactionError::Unsupported);
        }
        let intent = SharedInventoryIntent {
            player,
            slots: std::array::from_fn(|i| prepared.inventory().slots()[i]),
            cursor: prepared.cursor(),
            actor_revision: prepared.actor_revision(),
            menu_revision: prepared.menu_revision(),
        };
        let model = PreparedSharedInventoryClick {
            _prepared: prepared,
            intent,
            motion: &mut target.motion,
        };
        let output = peer
            .prepare_close(
                peer_generation,
                model._prepared.inventory(),
                model._prepared.cursor(),
            )
            .map_err(SharedPeerTransactionError::Peer)?;
        let intent = model.commit_private();
        output.commit();
        Ok(intent)
    }
    /// Internal association-checked peer click. A BindingToken is only an
    /// owner-local association, never authentication or admission evidence.
    /// Structural model reservation does not qualify bindings or admit Play.
    fn apply_shared_peer_click(
        &mut self,
        player: HostPlayerKey,
        binding: BindingToken,
        peer_generation: u64,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
    ) -> Result<SharedPeerTransition, SharedPeerTransactionError> {
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(SharedPeerTransactionError::Frozen);
        }
        let handle = self
            .bindings
            .resolve(binding, &self.actors)
            .map_err(SharedPeerTransactionError::Binding)?;
        if self.bindings.lookup(player) != Some(binding) {
            return Err(SharedPeerTransactionError::Binding(
                BindingError::InvalidHandle,
            ));
        }
        let actor = self
            .actors
            .view(handle)
            .map_err(SharedPeerTransactionError::Actor)?;
        if actor.inventory.slots().len() != PLAYER_SLOTS {
            return Err(SharedPeerTransactionError::Unsupported);
        }
        let actor_revision = actor.revision;
        let mut before = [None; PLAYER_SLOTS];
        before.copy_from_slice(actor.inventory.slots());
        let target = self
            .players
            .iter_mut()
            .find(|p| p.identity == player)
            .ok_or(SharedPeerTransactionError::UnknownPlayer)?;
        if target.actor != handle {
            return Err(SharedPeerTransactionError::Binding(
                BindingError::InvalidHandle,
            ));
        }
        if target.motion.revision != actor_revision {
            return Err(SharedPeerTransactionError::StaleMotion);
        }
        let peer = target
            .peer
            .as_mut()
            .ok_or(SharedPeerTransactionError::PeerUnavailable)?;
        if !peer.matches_profile(&self.profile) {
            return Err(SharedPeerTransactionError::ProfileMismatch);
        }
        if let Err(error) = peer.preflight(peer_generation, request) {
            if error.permits_resync() {
                peer.prepare_resync(peer_generation, actor.inventory, target.cursor.cursor())
                    .map_err(SharedPeerTransactionError::Peer)?
                    .commit();
                return Ok(SharedPeerTransition::refused(error));
            }
            return Err(SharedPeerTransactionError::Peer(error));
        }
        let action = if request.mode == 5 {
            let step = match peer.drag_step(
                peer_generation,
                request,
                actor.inventory,
                target.cursor.cursor(),
                target.cursor.revision(),
                self.ground.tick(),
            ) {
                Ok(step) => step,
                Err(error) if error.permits_resync() => {
                    peer.prepare_resync(peer_generation, actor.inventory, target.cursor.cursor())
                        .map_err(SharedPeerTransactionError::Peer)?
                        .commit();
                    return Ok(SharedPeerTransition::refused(error));
                }
                Err(error) => return Err(SharedPeerTransactionError::Peer(error)),
            };
            match step {
                SharedDragStep::Collected(targets) => {
                    return Ok(SharedPeerTransition::drag_collected(targets));
                }
                SharedDragStep::Finish(action) => action,
            }
        } else {
            let slot = match InventoryLayout::player_custody_slot(request.slot) {
                Ok(slot) if slot < 36 => slot,
                _ => {
                    peer.prepare_resync(peer_generation, actor.inventory, target.cursor.cursor())
                        .map_err(SharedPeerTransactionError::Peer)?
                        .commit();
                    return Ok(SharedPeerTransition::refused(
                        SharedPeerError::UnsupportedSlot,
                    ));
                }
            };
            if request.mode == 6 && peer.drag_active() {
                peer.prepare_resync(peer_generation, actor.inventory, target.cursor.cursor())
                    .map_err(SharedPeerTransactionError::Peer)?
                    .commit();
                return Ok(SharedPeerTransition::refused(
                    SharedPeerError::DragInterrupted,
                ));
            }
            match (request.mode, request.button) {
                (0, 0) => InventoryAction::Click {
                    slot,
                    button: ClickButton::Left,
                },
                (0, 1) => InventoryAction::Click {
                    slot,
                    button: ClickButton::Right,
                },
                (1, 0 | 1) => InventoryAction::QuickMove { slot },
                (2, button @ 0..=8) => InventoryAction::SwapHotbar {
                    slot,
                    hotbar: button as usize,
                },
                (6, 0) => InventoryAction::CollectToCursor {
                    slot,
                    direction: CollectionDirection::Forward,
                },
                (6, 1) => InventoryAction::CollectToCursor {
                    slot,
                    direction: CollectionDirection::Reverse,
                },
                _ => {
                    peer.prepare_resync(peer_generation, actor.inventory, target.cursor.cursor())
                        .map_err(SharedPeerTransactionError::Peer)?
                        .commit();
                    return Ok(SharedPeerTransition::refused(
                        SharedPeerError::UnsupportedMode,
                    ));
                }
            }
        };
        let menu_revision = target.cursor.revision();
        let prepared = self
            .actors
            .prepare_inventory(
                handle,
                actor_revision,
                &mut target.cursor,
                action,
                InventoryLayout::player_custody(),
                menu_revision,
                PLAYER_SLOTS,
            )
            .map_err(SharedPeerTransactionError::Inventory)?;
        if prepared.inventory().slots().len() != PLAYER_SLOTS {
            return Err(SharedPeerTransactionError::Unsupported);
        }
        let intent = SharedInventoryIntent {
            player,
            slots: std::array::from_fn(|i| prepared.inventory().slots()[i]),
            cursor: prepared.cursor(),
            actor_revision: prepared.actor_revision(),
            menu_revision: prepared.menu_revision(),
        };
        let model = PreparedSharedInventoryClick {
            _prepared: prepared,
            intent,
            motion: &mut target.motion,
        };
        let error = match peer.prepare(
            peer_generation,
            request,
            action,
            &before,
            model._prepared.inventory(),
            model._prepared.cursor(),
        ) {
            Ok(output) => {
                let intent = model.commit_private();
                output.commit();
                return Ok(SharedPeerTransition::applied(intent));
            }
            Err(error) => error,
        };
        drop(model);
        if error.permits_resync() {
            let current = self
                .actors
                .view(handle)
                .map_err(SharedPeerTransactionError::Actor)?;
            peer.prepare_resync(peer_generation, current.inventory, target.cursor.cursor())
                .map_err(SharedPeerTransactionError::Peer)?
                .commit();
            Ok(SharedPeerTransition::refused(error))
        } else {
            Err(SharedPeerTransactionError::Peer(error))
        }
    }
    /// Only the exact bundle returned by the storage opener is admitted. No
    /// caller-constructed record, receipt, authenticity flag or identity proof
    /// can substitute for it. This creates private custody, not gameplay access.
    pub fn resume(bundle: ResumeBundle) -> Result<Self, Box<SharedResumeFailure>> {
        Self::resume_with_limit(bundle, MAX_PLAYERS)
    }

    /// Borrow only the record held by the exact v2 store; v1 has no v2 provenance.
    /// This exposes declarations for inspection, not qualified loading or cadence.
    pub fn retained_v2_record(
        &self,
    ) -> Option<&ironleaf_storage::shared_alpha_v2::SharedAlphaRecordV2> {
        match &self.bundle {
            SharedOwnerBundle::V1(_) => None,
            SharedOwnerBundle::V2(bundle) => Some(bundle.record()),
        }
    }

    /// Retains the actual v2 store and receipt. Mutation remains frozen until
    /// trusted cadence and policy-bound loading are connected.
    pub fn resume_v2(bundle: ResumeBundleV2) -> Result<Self, Box<SharedResumeV2Failure>> {
        Self::resume_v2_with_limit(bundle, MAX_PLAYERS)
    }

    fn resume_v2_with_limit(
        bundle: ResumeBundleV2,
        maximum_players: usize,
    ) -> Result<Self, Box<SharedResumeV2Failure>> {
        // OOM aborts rather than returning an owned failure; it does not prove closure.
        let bundle = Box::new(bundle);
        match Self::prepare_resume(
            &bundle.record().record,
            bundle.generation(),
            maximum_players,
        ) {
            Ok(prepared) => Ok(Self::from_prepared(
                SharedOwnerBundle::V2(bundle),
                prepared,
                OwnerMode::V2AdvancementHeld,
            )),
            Err(error) => Err(Box::new(SharedResumeV2Failure {
                bundle: *bundle,
                error,
            })),
        }
    }

    fn resume_with_limit(
        bundle: ResumeBundle,
        maximum_players: usize,
    ) -> Result<Self, Box<SharedResumeFailure>> {
        // Allocate before reconstruction; allocation failure may abort.
        let bundle = Box::new(bundle);
        match Self::prepare_resume(bundle.record(), bundle.generation(), maximum_players) {
            Ok(prepared) => Ok(Self::from_prepared(
                SharedOwnerBundle::V1(bundle),
                prepared,
                OwnerMode::Operational,
            )),
            Err(error) => Err(Box::new(SharedResumeFailure {
                bundle: *bundle,
                error,
            })),
        }
    }

    fn prepare_resume(
        saved: &SharedAlphaRecord,
        generation: u64,
        maximum_players: usize,
    ) -> Result<PreparedResume, SharedResumeError> {
        (|| {
            if generation == 0
                || saved.playable.actors.entries.is_empty()
                || saved.playable.actors.entries.len() > maximum_players
                || maximum_players > MAX_PLAYERS
                || saved.playable.identities.len() != saved.playable.actors.entries.len()
                || saved.playable.motions.len() != saved.playable.actors.entries.len()
                || saved.playable.world.entries.len() > MAX_WORLD_ENTRIES
            {
                return Err(SharedResumeError::Shape);
            }
            let mut projected = Vec::new();
            projected
                .try_reserve_exact(saved.playable.actors.entries.len())
                .map_err(|_| SharedResumeError::Allocation)?;
            let mut cursors = Vec::new();
            cursors
                .try_reserve_exact(saved.playable.actors.entries.len())
                .map_err(|_| SharedResumeError::Allocation)?;
            for actor in &saved.playable.actors.entries {
                if actor.inventory.len() != PLAYER_SLOTS + 1
                    || actor.slot as usize >= MAX_ACTOR_SLOTS
                {
                    return Err(SharedResumeError::Shape);
                }
                let mut inventory = Vec::new();
                inventory
                    .try_reserve_exact(PLAYER_SLOTS)
                    .map_err(|_| SharedResumeError::Allocation)?;
                inventory.extend_from_slice(&actor.inventory[..PLAYER_SLOTS]);
                cursors.push((
                    actor.slot,
                    actor.inventory[PLAYER_SLOTS]
                        .map(restore_stack)
                        .transpose()
                        .map_err(SharedResumeError::Inventory)?,
                ));
                projected.push(StoredActor {
                    slot: actor.slot,
                    revision: actor.revision,
                    position: actor.position,
                    maximum_stack_count: actor.maximum_stack_count,
                    inventory,
                });
            }
            let stored = StoredActors {
                generation,
                record: ActorRecord { entries: projected },
            };
            let actors = Actors::from_stored(
                &stored,
                ActorLimits {
                    maximum_actors: MAX_ACTOR_SLOTS,
                    maximum_inventory_slots: PLAYER_SLOTS,
                    maximum_stack_count: saved.profile.stack_limit,
                },
                ActorRecordLimits {
                    maximum_bytes: 1_048_576,
                    maximum_actors: MAX_PLAYERS,
                    maximum_slots_per_actor: PLAYER_SLOTS,
                    maximum_total_slots: PLAYER_SLOTS * MAX_PLAYERS,
                },
            )
            .map_err(SharedResumeError::Actor)?;
            let mut world_entries = Vec::new();
            world_entries
                .try_reserve_exact(saved.playable.world.entries.len())
                .map_err(|_| SharedResumeError::Allocation)?;
            world_entries.extend_from_slice(&saved.playable.world.entries);
            let world = ChunkEditor::from_stored(
                ChunkSnapshot {
                    position: saved.playable.world.position,
                    default_state: saved.playable.world.default_state,
                    entries: world_entries,
                },
                generation,
                MAX_WORLD_ENTRIES,
            )
            .map_err(SharedResumeError::World)?;
            let bindings = Bindings::new(BindingLimits {
                maximum_bindings: MAX_PLAYERS,
            })
            .map_err(SharedResumeError::Binding)?;
            let mut players = Vec::new();
            players
                .try_reserve_exact(saved.playable.identities.len())
                .map_err(|_| SharedResumeError::Allocation)?;
            for identity in &saved.playable.identities {
                let actor = actors
                    .handle_at_slot(identity.slot as usize)
                    .ok_or(SharedResumeError::Shape)?;
                if actors
                    .view(actor)
                    .map_err(|_| SharedResumeError::Shape)?
                    .revision
                    != identity.revision
                {
                    return Err(SharedResumeError::Shape);
                }
                let cursor = cursors
                    .iter()
                    .find(|(slot, _)| *slot == identity.slot)
                    .ok_or(SharedResumeError::Shape)?
                    .1;
                let motion = *saved
                    .playable
                    .motions
                    .iter()
                    .find(|entry| {
                        entry.slot == identity.slot && entry.revision == identity.revision
                    })
                    .ok_or(SharedResumeError::Shape)?;
                // Reuse the validated original adapter, without inventing a
                // motion profile or admitting a runtime clock.
                if crate::motion_checkpoint::retained_motion(
                    &saved.playable,
                    checkpoint_limits().playable,
                    identity.slot,
                )
                .map_err(|_| SharedResumeError::Shape)?
                .is_none()
                {
                    return Err(SharedResumeError::Shape);
                }
                players.push(PlayerCustody {
                    identity: HostPlayerKey(identity.key),
                    actor,
                    cursor: InventorySession::with_cursor(cursor),
                    motion,
                    peer: None,
                    tracking: None,
                    mining_policy: None,
                    #[cfg(test)]
                    selected: 0,
                    association: None,
                    native_output: None,
                    loading_reservation: None,
                    v2_loading_permit: None,
                });
            }
            let mut protected = Vec::new();
            protected
                .try_reserve_exact(saved.profile.protected.len())
                .map_err(|_| SharedResumeError::Allocation)?;
            protected.extend_from_slice(&saved.profile.protected);
            let profile = SurvivalProfile {
                binding: saved.profile.binding,
                items: saved.profile.items,
                states: saved.profile.states,
                tool_durability: saved.profile.tool_durability,
                stack_limit: saved.profile.stack_limit,
                protected,
            };
            let ground = shared_live_ground::restore_ground(&saved.ground, profile.stack_limit)?;
            Ok((
                world,
                actors,
                bindings,
                players,
                profile,
                saved.ledger,
                saved.table,
                saved.table_owner,
                ground,
            ))
        })()
    }

    fn from_prepared(bundle: SharedOwnerBundle, prepared: PreparedResume, mode: OwnerMode) -> Self {
        let (world, actors, bindings, players, profile, ledger, table, table_owner, ground) =
            prepared;
        Self {
            bundle,
            world,
            actors,
            bindings,
            players,
            profile,
            ledger,
            table,
            table_owner,
            ground,
            committed: None,
            mode,
            unresolved: None,
            v2_retirement: None,
            association_generation: 0,
            subscriber_generation: 0,
            loading_epoch: 0,
            v2_motion: None,
            v2_cutover_hold: None,
        }
    }

    fn stamp(&self) -> Result<OwnerStamp, SharedCheckpointError> {
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(SharedCheckpointError::Frozen);
        }
        if self.players.is_empty() || self.players.len() > MAX_PLAYERS {
            return Err(SharedCheckpointError::Shape);
        }
        if self
            .players
            .iter()
            .any(|p| self.bindings.lookup(p.identity).is_some())
        {
            return Err(SharedCheckpointError::ActiveBinding);
        }
        // Until a real closed-release/retirement path proves output custody,
        // revoking an association alone cannot authorize a checkpoint.
        if self.players.iter().any(|p| {
            p.peer.is_some()
                || p.tracking.is_some()
                || p.mining_policy.is_some()
                || p.association.is_some()
                || p.native_output.is_some()
                || p.loading_reservation.is_some()
        }) {
            return Err(SharedCheckpointError::ActivePeer);
        }
        let generation = self.bundle.generation();
        if generation == 0
            || generation == u64::MAX
            || self.world.persisted_generation() != Some(generation)
            || self.actors.persisted_generation() != Some(generation)
        {
            return Err(SharedCheckpointError::Generation);
        }
        let mut players = [None; MAX_PLAYERS];
        for (index, player) in self.players.iter().enumerate() {
            let view = self
                .actors
                .view(player.actor)
                .map_err(|_| SharedCheckpointError::Shape)?;
            players[index] = Some(PlayerStamp {
                identity: player.identity,
                actor: player.actor,
                revision: view.revision,
                menu_revision: player.cursor.revision(),
                cursor: player.cursor.cursor(),
                motion: player.motion,
            });
        }
        Ok(OwnerStamp {
            generation,
            world_revision: self.world.revision(),
            actors_revision: self.actors.change_revision(),
            players,
            ledger_revision: self.ledger.revision,
            ledger: self.ledger,
            ground_revision: self.ground.revision(),
            ground_tick: self.ground.tick(),
            ground_next_id: self.ground.next_id(),
            table: self.table,
            table_owner: self.table_owner,
        })
    }

    fn snapshot(&self) -> Result<SharedAlphaRecord, SharedCheckpointError> {
        let limits = checkpoint_limits();
        let world = self
            .world
            .prepare_coherent_checkpoint()
            .map_err(SharedCheckpointError::World)?;
        let actors = self
            .actors
            .prepare_checkpoint(limits.playable.actors)
            .map_err(SharedCheckpointError::Actor)?;
        self.world
            .validate_coherent_checkpoint(&world)
            .map_err(SharedCheckpointError::World)?;
        self.actors
            .validate_checkpoint(&actors, limits.playable.actors)
            .map_err(SharedCheckpointError::Actor)?;
        let mut actor_record = actors.record;
        let mut identities = Vec::new();
        let mut motions = Vec::new();
        identities
            .try_reserve_exact(self.players.len())
            .map_err(|_| SharedCheckpointError::Allocation)?;
        motions
            .try_reserve_exact(self.players.len())
            .map_err(|_| SharedCheckpointError::Allocation)?;
        for actor in &mut actor_record.entries {
            let player = self
                .players
                .iter()
                .find(|p| p.actor.slot() == actor.slot as usize)
                .ok_or(SharedCheckpointError::Shape)?;
            if actor.inventory.len() != PLAYER_SLOTS || player.motion.revision != actor.revision {
                return Err(SharedCheckpointError::Shape);
            }
            actor
                .inventory
                .try_reserve_exact(1)
                .map_err(|_| SharedCheckpointError::Allocation)?;
            actor
                .inventory
                .push(player.cursor.cursor().map(stored_stack));
            identities.push(IdentityEntry {
                key: player.identity.0,
                slot: actor.slot,
                revision: actor.revision,
            });
            motions.push(player.motion);
        }
        identities.sort_unstable_by_key(|entry| entry.key);
        let mut protected = Vec::new();
        protected
            .try_reserve_exact(self.profile.protected.len())
            .map_err(|_| SharedCheckpointError::Allocation)?;
        protected.extend_from_slice(&self.profile.protected);
        let profile = SurvivalProfile {
            binding: self.profile.binding,
            items: self.profile.items,
            states: self.profile.states,
            tool_durability: self.profile.tool_durability,
            stack_limit: self.profile.stack_limit,
            protected,
        };
        let ground = shared_live_ground::capture_ground(&self.ground)?;
        let candidate = SharedAlphaRecord {
            playable: PlayableRecord {
                world_id: self.bundle.record().playable.world_id,
                world: world.into_snapshot(),
                actors: actor_record,
                identities,
                motions,
                resources: None,
            },
            profile,
            ledger: self.ledger,
            table: self.table,
            table_owner: self.table_owner,
            ground,
        };
        validate_shared_alpha_record(&candidate, limits).map_err(SharedCheckpointError::Record)?;
        Ok(candidate)
    }

    /// Active associations or retained peer/tracker custody refuse. This is a
    /// storage checkpoint, not a gameplay or network-settlement capability.
    pub fn prepare_checkpoint(
        &mut self,
    ) -> Result<PreparedSharedOwnerCheckpoint<'_>, SharedCheckpointError> {
        let stamp = self.stamp()?;
        let candidate = self.snapshot()?;
        if self.stamp()? != stamp {
            return Err(SharedCheckpointError::Stale);
        }
        Ok(PreparedSharedOwnerCheckpoint {
            owner: self,
            stamp,
            candidate,
        })
    }

    /// Prepare only an offline model click. No player authentication, output
    /// reservation, transport delivery or production publication is implied.
    pub fn prepare_inventory_click(
        &mut self,
        player: HostPlayerKey,
        expected_actor_revision: u64,
        expected_menu_revision: u64,
        slot: usize,
        button: ClickButton,
    ) -> Result<PreparedSharedInventoryClick<'_>, SharedInventoryError> {
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(SharedInventoryError::Frozen);
        }
        if self.players.iter().any(|p| {
            self.bindings.lookup(p.identity).is_some()
                || p.association.is_some()
                || p.peer.is_some()
                || p.tracking.is_some()
                || p.mining_policy.is_some()
                || p.native_output.is_some()
                || p.loading_reservation.is_some()
        }) {
            return Err(SharedInventoryError::ActiveBinding);
        }
        if slot >= 36 {
            return Err(SharedInventoryError::UnsupportedSlot);
        }
        let target = self
            .players
            .iter_mut()
            .find(|p| p.identity == player)
            .ok_or(SharedInventoryError::UnknownPlayer)?;
        if target.motion.revision != expected_actor_revision {
            return Err(SharedInventoryError::StaleMotion);
        }
        let prepared = self
            .actors
            .prepare_inventory(
                target.actor,
                expected_actor_revision,
                &mut target.cursor,
                InventoryAction::Click { slot, button },
                InventoryLayout::player_custody(),
                expected_menu_revision,
                PLAYER_SLOTS,
            )
            .map_err(SharedInventoryError::Inventory)?;
        if prepared.inventory().slots().len() != PLAYER_SLOTS {
            return Err(SharedInventoryError::Shape);
        }
        let intent = SharedInventoryIntent {
            player,
            slots: std::array::from_fn(|i| prepared.inventory().slots()[i]),
            cursor: prepared.cursor(),
            actor_revision: prepared.actor_revision(),
            menu_revision: prepared.menu_revision(),
        };
        Ok(PreparedSharedInventoryClick {
            _prepared: prepared,
            intent,
            motion: &mut target.motion,
        })
    }

    pub fn is_frozen(&self) -> bool {
        !matches!(self.mode, OwnerMode::Operational | OwnerMode::V2Operational)
    }

    pub fn generation(&self) -> u64 {
        self.bundle.generation()
    }
    pub fn player_count(&self) -> usize {
        self.players.len()
    }
    pub fn is_unactivated(&self) -> bool {
        self.players.iter().all(|player| {
            self.bindings.lookup(player.identity).is_none()
                && player.peer.is_none()
                && player.tracking.is_none()
                && player.mining_policy.is_none()
                && player.association.is_none()
                && player.native_output.is_none()
                && player.loading_reservation.is_none()
                && player.v2_loading_permit.is_none()
                && self.actors.view(player.actor).is_ok()
                && player.cursor.revision() == 0
                && player.motion.revision
                    == self
                        .actors
                        .view(player.actor)
                        .map_or(u64::MAX, |v| v.revision)
        }) && self.world.persisted_generation() == Some(self.bundle.generation())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_storage::actors::StoredToolWear;

    #[test]
    fn restored_cursor_preserves_count_and_tool_wear_and_rejects_invalid_stack() {
        let material = restore_stack(StoredStack {
            item: 17,
            count: 6,
            wear: None,
        });
        assert!(matches!(material, Ok(stack) if stack.item() == ItemId(17) && stack.count() == 6));
        let tool = restore_stack(StoredStack {
            item: 19,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 4,
                maximum: 20,
            }),
        });
        assert!(matches!(tool, Ok(stack) if stack.item() == ItemId(19)
            && stack.count() == 1 && stack.wear().is_some_and(|wear| wear.damage() == 4 && wear.maximum() == 20)));
        assert!(
            restore_stack(StoredStack {
                item: 19,
                count: 2,
                wear: Some(StoredToolWear {
                    damage: 4,
                    maximum: 20
                })
            })
            .is_err()
        );
        assert!(
            restore_stack(StoredStack {
                item: 17,
                count: 0,
                wear: None
            })
            .is_err()
        );
    }
}

#[cfg(all(test, unix))]
mod bundle_integration_tests {
    use super::*;
    use ironleaf_model::{BlockPos, BlockState, ChunkPos};
    use ironleaf_storage::{
        RecordLimits,
        actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear},
        host::shared_alpha::{SharedBinding, SharedError, SharedOpenInputs, SharedStore},
        playable::{IdentityEntry, MotionEntry, PlayableLimits, PlayableRecord},
        resources::StoredGroundState,
        shared_alpha_record::*,
    };
    use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};

    fn limits() -> SurvivalLimits {
        SurvivalLimits {
            maximum_bytes: 65536,
            maximum_ground_items: 16,
            maximum_tool_durability: 100,
            playable: PlayableLimits {
                maximum_bytes: 64000,
                maximum_identities: 2,
                world: SnapshotLimits {
                    maximum_bytes: 16000,
                    maximum_entries: 1024,
                },
                actors: ActorRecordLimits {
                    maximum_bytes: 4096,
                    maximum_actors: 2,
                    maximum_slots_per_actor: 42,
                    maximum_total_slots: 84,
                },
            },
        }
    }
    fn stack(item: u32, count: u32) -> StoredStack {
        StoredStack {
            item,
            count,
            wear: None,
        }
    }
    fn tool(item: u32, damage: u32, maximum: u32) -> StoredStack {
        StoredStack {
            item,
            count: 1,
            wear: Some(StoredToolWear { damage, maximum }),
        }
    }
    fn fixture() -> SharedAlphaRecord {
        let mut a = vec![None; 42];
        a[41] = Some(stack(103, 2));
        a[0] = Some(tool(106, 1, 11));
        let mut b = vec![None; 42];
        b[0] = Some(tool(107, 2, 19));
        let actor = |slot, inventory| StoredActor {
            slot,
            revision: 7,
            position: BlockPos { x: 0, y: 1, z: 0 },
            maximum_stack_count: 64,
            inventory,
        };
        let motion = |slot| MotionEntry {
            slot,
            revision: 7,
            position_bits: [0.5f64.to_bits(), 1f64.to_bits(), 0.5f64.to_bits()],
            vertical_velocity_bits: 0f64.to_bits(),
            jump_delay: 0,
            flags: 1,
        };
        let mut table = [None; 9];
        table[0] = Some(stack(102, 2));
        SharedAlphaRecord {
            playable: PlayableRecord {
                world_id: [5; 16],
                world: ChunkSnapshot {
                    position: ChunkPos { x: 0, z: 0 },
                    default_state: BlockState(0),
                    entries: vec![
                        (LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(11)),
                        (LocalBlockPos { x: 1, y: 0, z: 0 }, BlockState(12)),
                    ],
                },
                actors: ActorRecord {
                    entries: vec![actor(0, a), actor(1, b)],
                },
                identities: vec![
                    IdentityEntry {
                        key: [1; 16],
                        slot: 0,
                        revision: 7,
                    },
                    IdentityEntry {
                        key: [2; 16],
                        slot: 1,
                        revision: 7,
                    },
                ],
                motions: vec![motion(0), motion(1)],
                resources: None,
            },
            profile: SurvivalProfile {
                binding: [1; 16],
                items: [101, 102, 103, 104, 105, 106, 107],
                states: [0, 11, 12, 13, 14, 15].map(BlockState),
                tool_durability: [11, 19],
                stack_limit: 64,
                protected: vec![],
            },
            ledger: SurvivalLedger {
                revision: 4,
                source: MaterialUnits { wood: 24, stone: 4 },
                destroyed: MaterialUnits::default(),
                tools: [
                    ToolBudget {
                        issued: 1,
                        broken: 0,
                        issued_wear: 11,
                        spent_wear: 1,
                    },
                    ToolBudget {
                        issued: 1,
                        broken: 0,
                        issued_wear: 19,
                        spent_wear: 2,
                    },
                ],
            },
            table,
            table_owner: Some([1; 16]),
            ground: StoredGroundState {
                revision: 2,
                tick: 9,
                next_id: 1,
                entries: vec![],
            },
        }
    }

    use std::{
        fs,
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(1);
    fn temp_root() -> Result<PathBuf, String> {
        let root = std::env::temp_dir().join(format!(
            "ironleaf-b-owner-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).map_err(|e| format!("{e:?}"))?;
        Ok(root)
    }
    fn input(root: PathBuf) -> SharedOpenInputs {
        let saved = fixture();
        SharedOpenInputs {
            root,
            protected_roots: vec![],
            host_limits: RecordLimits {
                maximum_bytes: 16000,
                maximum_entries: 1024,
            },
            record_limits: limits(),
            binding: SharedBinding {
                world_id: saved.playable.world_id,
                identities: saved
                    .playable
                    .identities
                    .iter()
                    .map(|value| value.key)
                    .collect(),
                chunk: saved.playable.world.position,
                profile: saved.profile,
                source: saved.ledger.source,
                protected_positions: vec![],
            },
        }
    }
    fn checkpoint_fixture(root: &Path) -> Result<ResumeBundle, String> {
        let fresh =
            SharedStore::open_fresh(input(root.to_path_buf())).map_err(|e| format!("{e:?}"))?;
        let bundle = fresh.initialize(fixture()).map_err(|e| format!("{e:?}"))?;
        drop(bundle);
        // Exact owned synthetic fixture only: reconcile marker for this test.
        fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(|e| format!("{e:?}"))?;
        SharedStore::open_resume(input(root.to_path_buf()), 1).map_err(|e| format!("{e:?}"))
    }
    fn remove_fixture(root: &Path) -> Result<(), String> {
        fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(|e| format!("{e:?}"))?;
        fs::remove_file(root.join("shared-alpha.ilxf")).map_err(|e| format!("{e:?}"))?;
        fs::remove_dir(root).map_err(|e| format!("{e:?}"))
    }
    #[test]
    fn two_actor_resume_projects_exact_world_cursors_wear_motion_and_keeps_bundle()
    -> Result<(), String> {
        let root = temp_root()?;
        let bundle = checkpoint_fixture(&root)?;
        let owner = match SharedAlphaOwner::resume(bundle) {
            Ok(value) => value,
            Err(failure) => return Err(format!("{:?}", failure.error)),
        };
        assert_eq!(owner.generation(), 1);
        assert_eq!(owner.player_count(), 2);
        assert!(owner.is_unactivated());
        let saved = fixture();
        assert_eq!(owner.bundle.record(), &saved);
        assert_eq!(
            owner
                .world
                .capture_projection_source(MAX_WORLD_ENTRIES)
                .map_err(|e| format!("{e:?}"))?,
            saved.playable.world
        );
        // Reconstruct the exact storage DTO for every live inventory cell and cursor.
        // The table, shared ground and one global ledger remain held in the bundle.
        let store_stack = |value: Stack| StoredStack {
            item: value.item().0,
            count: value.count(),
            wear: value.wear().map(|wear| StoredToolWear {
                damage: wear.damage(),
                maximum: wear.maximum(),
            }),
        };
        for player in &owner.players {
            let identity = saved
                .playable
                .identities
                .iter()
                .find(|value| value.key == player.identity.0)
                .ok_or("saved identity")?;
            let actor = saved
                .playable
                .actors
                .entries
                .iter()
                .find(|value| value.slot == identity.slot)
                .ok_or("saved actor")?;
            let live = owner
                .actors
                .view(player.actor)
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(
                (live.position, live.revision),
                (actor.position, actor.revision)
            );
            for (actual, expected) in live.inventory.slots().iter().zip(&actor.inventory[..41]) {
                assert_eq!(actual.map(store_stack), *expected);
            }
            assert_eq!(player.cursor.cursor().map(store_stack), actor.inventory[41]);
            assert_eq!(
                player.motion,
                *saved
                    .playable
                    .motions
                    .iter()
                    .find(|value| value.slot == identity.slot)
                    .ok_or("saved motion")?
            );
        }
        assert_eq!(owner.bundle.record().table, saved.table);
        assert_eq!(owner.bundle.record().ground, saved.ground);
        assert_eq!(owner.bundle.record().ledger, saved.ledger);
        assert_eq!(
            owner
                .world
                .block(BlockPos { x: 0, y: 0, z: 0 })
                .map_err(|e| format!("{e:?}"))?,
            BlockState(11)
        );
        assert_eq!(owner.players[0].identity, HostPlayerKey([1; 16]));
        assert_eq!(
            owner.players[0].cursor.cursor().map(|value| value.count()),
            Some(2)
        );
        assert_eq!(owner.players[1].cursor.cursor(), None);
        let first = owner
            .actors
            .view(owner.players[0].actor)
            .map_err(|e| format!("{e:?}"))?;
        let second = owner
            .actors
            .view(owner.players[1].actor)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(first.inventory.slots().len(), 41);
        assert_eq!(
            first.inventory.slots()[0]
                .and_then(|value| value.wear())
                .map(|wear| wear.damage()),
            Some(1)
        );
        assert_eq!(
            second.inventory.slots()[0]
                .and_then(|value| value.wear())
                .map(|wear| wear.damage()),
            Some(2)
        );
        assert_eq!(owner.players[0].motion, fixture().playable.motions[0]);
        assert_eq!(owner.players[1].motion, fixture().playable.motions[1]);
        drop(owner);
        assert!(root.join(".ironleaf-writer.lock").is_file());
        remove_fixture(&root)
    }
    #[test]
    fn conversion_refusal_returns_original_bound_bundle_and_retains_marker() -> Result<(), String> {
        let root = temp_root()?;
        let bundle = checkpoint_fixture(&root)?;
        let failure = match SharedAlphaOwner::resume_with_limit(bundle, 1) {
            Ok(_) => return Err("two actors must exceed limit".into()),
            Err(failure) => failure,
        };
        assert!(matches!(&failure.error, SharedResumeError::Shape));
        assert_eq!(failure.bundle.generation(), 1);
        assert_eq!(failure.bundle.record(), &fixture());
        drop(failure);
        assert!(root.join(".ironleaf-writer.lock").is_file());
        remove_fixture(&root)
    }

    #[test]
    fn stale_or_malformed_saved_input_never_creates_owner_or_fresh_state() -> Result<(), String> {
        use std::io::{Seek, SeekFrom, Write};
        for corrupt in [false, true] {
            let root = temp_root()?;
            let fresh =
                SharedStore::open_fresh(input(root.clone())).map_err(|e| format!("{e:?}"))?;
            let bundle = fresh.initialize(fixture()).map_err(|e| format!("{e:?}"))?;
            drop(bundle);
            fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(|e| format!("{e:?}"))?;
            if corrupt {
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .open(root.join("shared-alpha.ilxf"))
                    .map_err(|e| format!("{e:?}"))?;
                file.seek(SeekFrom::Start(13))
                    .map_err(|e| format!("{e:?}"))?;
                file.write_all(b"X").map_err(|e| format!("{e:?}"))?;
                file.flush().map_err(|e| format!("{e:?}"))?;
            }
            let failure =
                match SharedStore::open_resume(input(root.clone()), if corrupt { 1 } else { 2 }) {
                    Ok(_) => return Err("stale or corrupt save must refuse before B".into()),
                    Err(failure) => failure,
                };
            if corrupt {
                assert!(matches!(&failure.error, SharedError::Codec(_)));
            } else {
                assert!(matches!(&failure.error, SharedError::GenerationMismatch));
            }
            assert!(failure.store.is_some());
            drop(failure);
            assert!(root.join(".ironleaf-writer.lock").is_file());
            assert!(root.join("shared-alpha.ilxf").is_file());
            remove_fixture(&root)?;
        }
        Ok(())
    }

    #[test]
    fn owner_bound_checkpoint_drop_then_durable_commit_advances_all_epochs() -> Result<(), String> {
        let root = temp_root()?;
        let bundle = checkpoint_fixture(&root)?;
        let mut owner = match SharedAlphaOwner::resume(bundle) {
            Ok(value) => value,
            Err(failure) => return Err(format!("{:?}", failure.error)),
        };
        let prepared = owner.prepare_checkpoint().map_err(|e| format!("{e:?}"))?;
        drop(prepared);
        assert_eq!(owner.generation(), 1);
        assert_eq!(owner.world.persisted_generation(), Some(1));
        assert_eq!(owner.actors.persisted_generation(), Some(1));
        let receipt = owner
            .prepare_checkpoint()
            .map_err(|e| format!("{e:?}"))?
            .commit()
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(receipt.generation(), 2);
        assert_eq!(owner.generation(), 2);
        assert_eq!(owner.world.persisted_generation(), Some(2));
        assert_eq!(owner.actors.persisted_generation(), Some(2));
        assert_eq!(owner.bundle.record(), &fixture());
        drop(owner);
        assert!(root.join(".ironleaf-writer.lock").is_file());
        remove_fixture(&root)
    }
    #[test]
    fn rejected_publication_freezes_and_retains_exact_staged_candidate() -> Result<(), String> {
        let root = temp_root()?;
        let bundle = checkpoint_fixture(&root)?;
        let mut owner = match SharedAlphaOwner::resume(bundle) {
            Ok(value) => value,
            Err(failure) => return Err(format!("{:?}", failure.error)),
        };
        let prepared = owner.prepare_checkpoint().map_err(|e| format!("{e:?}"))?;
        // This file belongs to the exact test directory. The store must notice
        // the unexpected entry and refuse without replacing the saved record.
        fs::write(root.join("unknown-test-entry"), b"test").map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            prepared.commit(),
            Err(SharedCheckpointError::Persist(
                SharedError::UnexpectedArtifact
            ))
        ));
        assert!(owner.is_frozen());
        assert_eq!(owner.mode, OwnerMode::Faulted);
        assert_eq!(
            owner.unresolved.as_ref(),
            Some(&SharedUnresolvedProposal::V1(fixture()))
        );
        assert_eq!(owner.bundle.record(), &fixture());
        assert!(matches!(
            owner.prepare_checkpoint(),
            Err(SharedCheckpointError::Frozen)
        ));
        drop(owner);
        assert!(root.join(".ironleaf-writer.lock").is_file());
        fs::remove_file(root.join("unknown-test-entry")).map_err(|e| format!("{e:?}"))?;
        remove_fixture(&root)
    }
    #[test]
    fn model_click_preview_drop_and_commit_preserve_shared_custody() -> Result<(), String> {
        let root = temp_root()?;
        let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
            .map_err(|failure| format!("{:?}", failure.error))?;
        let before = owner.stamp().map_err(|e| format!("{e:?}"))?;
        let ledger = owner.ledger;
        let other = owner.players[1].actor;
        let other_before = owner
            .actors
            .view(other)
            .map_err(|e| format!("{e:?}"))?
            .inventory
            .clone();
        let key = owner.players[0].identity;
        {
            let candidate = owner
                .prepare_inventory_click(key, 7, 0, 1, ClickButton::Left)
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(candidate.intent().slots[1].map(|s| s.count()), Some(2));
            assert_eq!(candidate.intent().cursor, None);
        }
        assert!(owner.stamp().map_err(|e| format!("{e:?}"))? == before);
        assert!(
            owner
                .prepare_inventory_click(key, 6, 0, 1, ClickButton::Left)
                .is_err()
        );
        assert!(
            owner
                .prepare_inventory_click(key, 7, 1, 1, ClickButton::Left)
                .is_err()
        );
        assert!(
            owner
                .prepare_inventory_click(key, 7, 0, 36, ClickButton::Left)
                .is_err()
        );
        let first = owner
            .prepare_inventory_click(key, 7, 0, 1, ClickButton::Left)
            .map_err(|e| format!("{e:?}"))?
            .commit_model_only();
        assert_eq!((first.actor_revision, first.menu_revision), (8, 1));
        assert_eq!(owner.players[0].motion.revision, 8);
        let split = owner
            .prepare_inventory_click(key, 8, 1, 1, ClickButton::Right)
            .map_err(|e| format!("{e:?}"))?
            .commit_model_only();
        assert_eq!(split.slots[1].map(|s| s.count()), Some(1));
        assert_eq!(split.cursor.map(|s| s.count()), Some(1));
        let merged = owner
            .prepare_inventory_click(key, 9, 2, 1, ClickButton::Left)
            .map_err(|e| format!("{e:?}"))?
            .commit_model_only();
        assert_eq!(merged.slots[1].map(|s| s.count()), Some(2));
        assert_eq!(merged.cursor, None);
        assert_eq!(owner.players[0].motion.revision, 10);
        assert_eq!(owner.ledger, ledger);
        assert_eq!(
            owner
                .actors
                .view(other)
                .map_err(|e| format!("{e:?}"))?
                .inventory,
            &other_before
        );
        let second_key = owner.players[1].identity;
        let picked = owner
            .prepare_inventory_click(second_key, 7, 0, 0, ClickButton::Left)
            .map_err(|e| format!("{e:?}"))?
            .commit_model_only();
        assert!(picked.slots[0].is_none());
        assert_eq!(
            picked.cursor.and_then(|s| s.wear()).map(|w| w.damage()),
            Some(2)
        );
        let placed = owner
            .prepare_inventory_click(second_key, 8, 1, 1, ClickButton::Left)
            .map_err(|e| format!("{e:?}"))?
            .commit_model_only();
        assert!(placed.cursor.is_none());
        assert_eq!(
            placed.slots[1].and_then(|s| s.wear()).map(|w| w.damage()),
            Some(2)
        );
        assert_eq!(owner.players[1].motion.revision, 9);
        assert_eq!(owner.ledger, ledger);
        assert!(
            owner
                .prepare_inventory_click(HostPlayerKey([99; 16]), 0, 0, 0, ClickButton::Left)
                .is_err()
        );
        let token = owner
            .bindings
            .grant(&owner.actors, key, owner.players[0].actor)
            .map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            owner.prepare_inventory_click(key, 10, 3, 1, ClickButton::Left),
            Err(SharedInventoryError::ActiveBinding)
        ));
        owner.bindings.revoke(token).map_err(|e| format!("{e:?}"))?;
        let candidate = owner.prepare_checkpoint().map_err(|e| format!("{e:?}"))?;
        validate_shared_alpha_record(&candidate.candidate, checkpoint_limits())
            .map_err(|e| format!("{e:?}"))?;
        drop(candidate);
        drop(owner);
        remove_fixture(&root)
    }
    include!("shared_alpha_v2_bridge_tests.rs");
    include!("shared_alpha_peer_tests.rs");
    include!("shared_motion_tests.rs");
    include!("shared_live_ground_tests.rs");
    include!("shared_v2_recovery_tests.rs");
    include!("shared_v2_checkpoint_tests.rs");
    #[cfg(feature = "shared-snapshot-renderer")]
    include!("shared_v2_activation_tests.rs");
    #[cfg(feature = "shared-snapshot-renderer")]
    include!("shared_guarded_plan_tests.rs");
    #[cfg(feature = "shared-snapshot-renderer")]
    include!("shared_v2_items_tests.rs");
    #[cfg(feature = "shared-snapshot-renderer")]
    include!("shared_item_credit_tests.rs");
}
