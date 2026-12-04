//! Complete model operations guarded by owner-local permits. These values do
//! not establish authentication, configuration readiness or permission to send.
use super::*;
use ironleaf_java::{
    gameplay::GameplayLimits, gameplay_inventory::InventoryLimits,
    play_inventory_request::InventoryRequest,
};

/// Issued once together with a freshly resumed owner; not authentication.
#[must_use]
pub struct SharedModelIssuer {
    owner: u64,
}
/// Model-local loading issuer paired only with the exact consumed V2 owner.
/// It is not a connection, health, authentication, or readiness capability.
#[must_use]
pub struct SharedV2LoadingIssuer {
    pub(super) owner: u64,
}

/// Opaque motion-restore refusal. It carries no native or readiness proof.
#[derive(Debug)]
pub struct SharedV2MotionRestoreFailure(pub(super) shared_motion::SharedMotionRestoreError);

impl SharedV2MotionRestoreFailure {
    /// A bounded diagnostic category, never an authorization or health result.
    pub fn category(&self) -> &'static str {
        use shared_motion::SharedMotionRestoreError as E;
        match &self.0 {
            E::MissingV2 => "missing-v2",
            E::AlreadyRestored => "already-restored",
            E::ActiveOwner => "active-owner",
            E::Policy => "policy",
            E::Shape => "shape",
            E::Stale => "stale",
            E::Actor(_) => "actor",
            E::Motion(_) => "motion",
            E::Checkpoint(_) => "checkpoint",
            E::Snapshot(_) => "snapshot",
            E::Boundary(_) => "boundary",
        }
    }
}

/// Structural equality only; a caller must independently validate its session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedV2IdentityComparison {
    Match,
    Mismatch,
}

/// Retains the actual owner (or failed bundle conversion) on refusal.
#[must_use]
pub enum SharedV2LoadingStartFailure {
    Resume(Box<SharedResumeV2Failure>),
    Restore {
        owner: Box<SharedAlphaOwner>,
        error: SharedV2MotionRestoreFailure,
    },
    Store {
        owner: Box<SharedAlphaOwner>,
        error: ironleaf_storage::host::shared_alpha::shared_alpha_v2::SharedV2Error,
    },
}

/// Opaque owner/resident association. Drop does not release a connection.
#[must_use]
pub struct SharedResidentPermit {
    owner: u64,
    association: shared_association::AssociationHandle,
}
impl SharedResidentPermit {
    pub(super) fn player(&self) -> HostPlayerKey {
        self.association.player()
    }
    pub(super) fn generation(&self) -> u64 {
        self.association.generation()
    }
}

/// Owner-local retirement record. The concrete C compositor retains physical
/// closure evidence separately; this record alone is not authentication.
pub(super) struct V2Retirement {
    pub(super) epoch: SharedCommittedEpoch,
    pub(super) transfers:
        [Option<crate::shared_loading_transfer::LoadingTransferIdentity>; MAX_PLAYERS],
}

/// Held-V2 structural loading custody, not a session or Ready capability.
/// Drop does not revoke the association or settle any output.
#[must_use]
pub(crate) struct SharedV2LoadingPermit {
    owner: u64,
    association: Option<shared_association::AssociationHandle>,
    // Original GameplaySlice new-session policy; never restored or persisted.
    initial_session_look: [f32; 2],
    initial_teleport: crate::teleport_pending::TeleportPending,
    operational: Option<crate::shared_loading_transfer::LoadingTransferIdentity>,
    transfer: Option<V2LoadingTransfer>,
}

struct V2LoadingTransfer {
    identity: crate::shared_loading_transfer::LoadingTransferIdentity,
    output_observed: bool,
    acknowledged: bool,
    batch_received: bool,
    loaded: bool,
}
impl SharedV2LoadingPermit {
    pub(super) fn is_operational(&self) -> bool {
        self.operational.is_some()
    }
    pub(super) fn correction(&self) -> &crate::teleport_pending::TeleportPending {
        &self.initial_teleport
    }
    pub(super) fn correction_mut(&mut self) -> &mut crate::teleport_pending::TeleportPending {
        &mut self.initial_teleport
    }
}

/// Non-clone external reference to owner-held V2 custody. Dropping it never
/// releases the actual permit or settles output.
#[must_use]
pub struct SharedV2LoadingHandle {
    owner: u64,
    player: HostPlayerKey,
    generation: u64,
}

#[cfg(all(test, unix))]
impl SharedV2LoadingHandle {
    pub(super) fn duplicate_for_stale_test(&self) -> Self {
        Self {
            owner: self.owner,
            player: self.player,
            generation: self.generation,
        }
    }
}

/// Owner-derived, move-only loading capture. It grants no authentication,
/// Loaded state, packet delivery, or permission to bypass output custody.
#[must_use]
pub struct SharedLoadingCapture {
    world: ChunkSnapshot,
    motion: Option<ironleaf_sim::player_motion::MotionSnapshot>,
    position: ironleaf_model::BlockPos,
    entity_id: i32,
    owner: u64,
    player: HostPlayerKey,
    association_generation: u64,
    root_generation: u64,
    world_revision: u64,
    actor_revision: u64,
    issuance: u64,
    spent: bool,
    exact_motion: ironleaf_storage::playable::MotionEntry,
    cursor: Option<Stack>,
    cursor_revision: u64,
    initial_packets: InitialLoadingPackets,
}
impl SharedLoadingCapture {
    pub fn world(&self) -> &ChunkSnapshot {
        &self.world
    }
    pub fn motion(&self) -> Option<ironleaf_sim::player_motion::MotionSnapshot> {
        self.motion
    }
    pub fn position(&self) -> ironleaf_model::BlockPos {
        self.position
    }
    pub fn entity_id(&self) -> i32 {
        self.entity_id
    }
}

/// Opaque routing identity. It is not authentication or a delivery receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedOutputSource {
    owner: u64,
    root_generation: u64,
    player: HostPlayerKey,
    resident_generation: u64,
    publication: u64,
    head: u8,
}
impl SharedOutputSource {
    /// Compare association provenance across heads without treating it as a
    /// live-session authentication or a fanout-membership proof.
    pub fn same_resident(self, other: Self) -> bool {
        self.owner == other.owner
            && self.root_generation == other.root_generation
            && self.player == other.player
            && self.resident_generation == other.resident_generation
    }
}

#[derive(Debug)]
pub enum SharedOutputError {
    Association(SharedOperationError),
    NativeCustodyOutstanding,
    CounterOverflow,
}

/// Exclusive reservation of the actual queue head. Dropping it changes nothing.
#[must_use]
pub struct PreparedSharedOutput<'a> {
    peer: &'a mut SharedPeerProtocol,
    fence: &'a mut Option<SharedOutputSource>,
    source: SharedOutputSource,
    packet: crate::peer_inventory::EncodedPacket,
}

/// Owned transfer identity; dropping it never settles native custody.
#[must_use]
pub struct SharedOutputReceipt {
    source: SharedOutputSource,
}
impl SharedOutputReceipt {
    pub fn source(&self) -> SharedOutputSource {
        self.source
    }
}
impl PreparedSharedOutput<'_> {
    pub fn packet_id(&self) -> i32 {
        self.packet.id()
    }
    pub fn payload(&self) -> &[u8] {
        self.packet.bytes()
    }
    pub fn source(&self) -> SharedOutputSource {
        self.source
    }
    /// The caller must first reserve and copy the frame into its sole I/O
    /// owner. This operation alone does not establish framing or delivery.
    pub fn commit(self) -> SharedOutputReceipt {
        *self.fence = Some(self.source);
        self.peer.transfer_head(self.source.publication);
        SharedOutputReceipt {
            source: self.source,
        }
    }
}
/// The exact initial queue heads reserved as one bounded publication. Dropping
/// this guard leaves both queue and caller-owned capture unchanged.
#[must_use]
pub struct PreparedSharedInitialBatch<'a> {
    peer: &'a mut SharedPeerProtocol,
    fence: &'a mut Option<SharedOutputSource>,
    reservation: &'a mut Option<u64>,
    capture: &'a mut SharedLoadingCapture,
    source: SharedOutputSource,
    packets: InitialLoadingPackets,
}
/// Holds the actual owner exclusively while observing its restored V2 motion
/// and exact pending initial heads. Physical output and native authentication
/// remain with the concrete C compositor. Drop changes no model state and does
/// not release an association or settle output.
#[must_use = "dropping this guard leaves the owner and queue unchanged"]
pub struct PreparedV2LoadingGuard<'a> {
    owner: &'a mut SharedAlphaOwner,
    committed: SharedCommittedEpoch,
    snapshot: SharedAlphaRecord,
    player: HostPlayerKey,
    motion: shared_motion::SharedMotionStamp,
    packets: InitialLoadingPackets,
    initial_session_look: [f32; 2],
}
/// Owner-retained model-only hold. It neither witnesses exposure nor settles output.
pub(super) struct V2CutoverHold {
    committed: SharedCommittedEpoch,
    owner: u64,
    player: HostPlayerKey,
    association_generation: u64,
    root_generation: u64,
    actor_revision: u64,
    world_revision: u64,
    motion: crate::teleport_pending::MotionStamp,
    packets: InitialLoadingPackets,
}

/// Immutable facts borrowed from the actual held V2 owner. Persisted registry
/// IDs are deliberately absent: their qualification is not established here.
pub struct GuardedV2LoadingFacts<'a> {
    world: &'a ironleaf_world::ChunkSnapshot,
    policy: &'a ironleaf_storage::shared_alpha_v2::AlphaWorldPolicyV2,
    entity_id: i32,
}
impl GuardedV2LoadingFacts<'_> {
    pub fn world(&self) -> &ironleaf_world::ChunkSnapshot {
        self.world
    }
    /// Original declared Join seed, not a generation or native fact.
    pub fn join_seed(&self) -> i64 {
        self.policy.join_seed
    }
    pub fn minimum_y(&self) -> i32 {
        self.policy.minimum_y
    }
    pub fn height(&self) -> u16 {
        self.policy.height
    }
    /// Actual model peer's declared entity identifier, not authentication.
    pub fn entity_id(&self) -> i32 {
        self.entity_id
    }
}

/// An uncommitted correction borrowed from the exact guarded association.
/// Drop leaves the real correction owner unchanged and proves no output.
#[must_use = "dropping the prepared correction leaves the association unchanged"]
pub struct PreparedV2InitialCorrection<'a> {
    _prepared: crate::teleport_pending::PreparedTeleport<'a>,
}

/// Complete staged plan retaining the actual correction's exclusive guard.
/// Its one-shot model commit grants no authentication, physical output or ACK.
#[cfg(feature = "shared-snapshot-renderer")]
#[must_use = "drop preserves actual heads, correction and owner state"]
pub struct GuardedInitialPlan<'a> {
    _correction: PreparedV2InitialCorrection<'a>,
    plan: crate::shared_initial_plan::InitialPlan,
    identity: crate::shared_loading_transfer::LoadingTransferIdentity,
    peer: &'a mut SharedPeerProtocol,
    transfer: &'a mut Option<V2LoadingTransfer>,
    counter: &'a mut u64,
    head_count: usize,
}
#[cfg(feature = "shared-snapshot-renderer")]
impl GuardedInitialPlan<'_> {
    pub fn identity(&self) -> crate::shared_loading_transfer::LoadingTransferIdentity {
        self.identity
    }
    pub fn frames(&self) -> &[Vec<u8>] {
        self.plan.frames()
    }
    /// Model publication only. The concrete core reserves its same-session
    /// owners first and consumes these already allocated frames without copying.
    /// This receipt alone is neither physical completion nor authentication.
    pub fn commit_model(self) -> crate::shared_loading_transfer::LoadingModelReceipt {
        self._correction._prepared.commit();
        for _ in 0..self.head_count {
            self.peer.transfer_head(self.identity.segment());
        }
        *self.counter = self.identity.segment();
        *self.transfer = Some(V2LoadingTransfer {
            identity: self.identity,
            output_observed: false,
            acknowledged: false,
            batch_received: false,
            loaded: false,
        });
        crate::shared_loading_transfer::LoadingModelReceipt::committed(
            self.identity,
            self.plan.into_frames(),
        )
    }
    pub fn frame_count(&self) -> usize {
        self.plan.frames().len()
    }
    pub fn framed_bytes(&self) -> usize {
        self.plan.framed_bytes()
    }
    pub fn remaining_credits(&self) -> crate::section_projection::ProjectionCredits {
        self.plan.remaining_credits()
    }
    #[cfg(all(test, unix))]
    pub(super) fn frames_for_test(&self) -> &[Vec<u8>] {
        self.plan.frames()
    }
}

#[cfg(feature = "shared-snapshot-renderer")]
impl PreparedV2LoadingGuard<'_> {
    /// Structural source preparation only. Registry qualification and all
    /// physical output/cutover gates remain independently held.
    pub fn prepare_initial_plan(
        &mut self,
        bindings: &crate::survival_projection::FiniteSurvivalBindings,
        limits: crate::shared_initial_plan::InitialPlanLimits,
        credits: crate::section_projection::ProjectionCredits,
    ) -> Result<GuardedInitialPlan<'_>, crate::shared_initial_plan::InitialPlanError> {
        let profile = ironleaf_java::core_profile::CandidateCoreProfile::new()
            .map_err(crate::shared_initial_plan::InitialPlanError::Profile)?;
        self.prepare_initial_plan_with_context(&profile, bindings, limits, credits)
    }

    /// Uses the caller's context for structural plan assembly. Implementing the
    /// context trait conveys no registry qualification or authority.
    pub fn prepare_initial_plan_with_context<
        C: crate::shared_initial_plan::InitialPlanContext + ?Sized,
    >(
        &mut self,
        context: &C,
        bindings: &crate::survival_projection::FiniteSurvivalBindings,
        limits: crate::shared_initial_plan::InitialPlanLimits,
        credits: crate::section_projection::ProjectionCredits,
    ) -> Result<GuardedInitialPlan<'_>, crate::shared_initial_plan::InitialPlanError> {
        use crate::shared_initial_plan::{
            InitialPlanError as E, InitialPlanInputs, build_initial_plan,
        };
        self.owner
            .validate_committed_epoch(&self.committed)
            .map_err(|error| E::Owner(SharedOperationError::Snapshot(error)))?;
        let peer = self
            .owner
            .players
            .iter()
            .find(|p| p.identity == self.player)
            .and_then(|p| p.peer.as_ref())
            .ok_or(E::Owner(SharedOperationError::Stale))?;
        let profile = bindings.profile();
        let items = profile.items();
        if [
            items.log.0,
            items.planks.0,
            items.stick.0,
            items.table.0,
            items.cobblestone.0,
            items.wooden_pickaxe.0,
            items.stone_pickaxe.0,
        ] != self.owner.profile.items
            || profile.states() != self.owner.profile.states
            || [
                profile.rules().wooden_durability(),
                profile.rules().stone_durability(),
            ] != self.owner.profile.tool_durability
            || profile.stack_limit() != self.owner.profile.stack_limit
            || !profile.protected_solids().into_iter().flatten().eq(self
                .owner
                .profile
                .protected
                .iter()
                .copied())
            || bindings.wire_items() != peer.loading_wire_items()
        {
            return Err(E::Owner(SharedOperationError::Mapping));
        }
        let entity_id = peer.player_entity();
        let segment = self
            .owner
            .loading_epoch
            .checked_add(1)
            .ok_or(E::Owner(SharedOperationError::CounterOverflow))?;
        let identity_owner = self.owner.bindings.owner_identity();
        let SharedOwnerBundle::V2(bundle) = &self.owner.bundle else {
            return Err(E::Owner(SharedOperationError::Stale));
        };
        let resident = self
            .owner
            .players
            .iter_mut()
            .find(|p| p.identity == self.player)
            .ok_or(E::Owner(SharedOperationError::Stale))?;
        let permit = resident
            .v2_loading_permit
            .as_mut()
            .ok_or(E::Owner(SharedOperationError::Stale))?;
        if permit.transfer.is_some() {
            return Err(E::Owner(SharedOperationError::Busy));
        }
        let association = permit
            .association
            .as_ref()
            .ok_or(E::Owner(SharedOperationError::Stale))?;
        let identity = crate::shared_loading_transfer::LoadingTransferIdentity::new(
            identity_owner,
            association.generation(),
            self.committed.epoch(),
            segment,
        );
        let prepared = permit
            .initial_teleport
            .stage_motion_new(
                self.motion.stamp,
                self.initial_session_look,
                self.motion.actor_revision,
                self.motion.world_revision,
            )
            .map_err(|error| E::Owner(SharedOperationError::Teleport(error)))?;
        let plan = build_initial_plan(
            InitialPlanInputs {
                context,
                maximum_players: i32::try_from(MAX_PLAYERS).map_err(|_| E::Context)?,
                world: &self.snapshot.playable.world,
                policy: &bundle.record().policy,
                entity_id,
                heads: self.packets.as_slice(),
                correction: prepared.pending(),
                bindings,
            },
            limits,
            credits,
        )?;
        Ok(GuardedInitialPlan {
            _correction: PreparedV2InitialCorrection {
                _prepared: prepared,
            },
            plan,
            identity,
            peer: resident
                .peer
                .as_mut()
                .ok_or(E::Owner(SharedOperationError::Stale))?,
            transfer: &mut permit.transfer,
            counter: &mut self.owner.loading_epoch,
            head_count: self.packets.len(),
        })
    }
}
#[cfg(all(test, unix))]
impl PreparedV2InitialCorrection<'_> {
    pub(super) fn candidate_for_test(&self) -> crate::teleport_pending::PendingTeleport {
        self._prepared.pending()
    }
}

impl PreparedV2LoadingGuard<'_> {
    /// Prepare from the actual association, motion stamp and new-session look.
    /// No identifier, packet, commit or delivery capability is exposed.
    pub fn prepare_initial_correction(
        &mut self,
    ) -> Result<PreparedV2InitialCorrection<'_>, SharedOperationError> {
        self.owner
            .validate_committed_epoch(&self.committed)
            .map_err(SharedOperationError::Snapshot)?;
        let permit = self
            .owner
            .players
            .iter_mut()
            .find(|player| player.identity == self.player)
            .and_then(|player| player.v2_loading_permit.as_mut())
            .ok_or(SharedOperationError::Stale)?;
        let prepared = permit
            .initial_teleport
            .stage_motion_new(
                self.motion.stamp,
                self.initial_session_look,
                self.motion.actor_revision,
                self.motion.world_revision,
            )
            .map_err(SharedOperationError::Teleport)?;
        Ok(PreparedV2InitialCorrection {
            _prepared: prepared,
        })
    }

    /// Read structural facts only while this guard retains the same owner.
    /// This does not qualify registry identifiers or authorize an encoder.
    pub fn facts(&self) -> Result<GuardedV2LoadingFacts<'_>, SharedOperationError> {
        self.owner
            .validate_committed_epoch(&self.committed)
            .map_err(SharedOperationError::Snapshot)?;
        let SharedOwnerBundle::V2(bundle) = &self.owner.bundle else {
            return Err(SharedOperationError::Stale);
        };
        let peer = self
            .owner
            .players
            .iter()
            .find(|p| p.identity == self.player)
            .and_then(|p| p.peer.as_ref())
            .ok_or(SharedOperationError::Stale)?;
        Ok(GuardedV2LoadingFacts {
            world: &self.snapshot.playable.world,
            policy: &bundle.record().policy,
            entity_id: peer.player_entity(),
        })
    }
    /// Original new-session look, scoped to this exact association. This is not
    /// a restored player view, client input, authentication or output grant.
    pub fn initial_session_look(&self) -> [f32; 2] {
        self.initial_session_look
    }

    /// Valid only while the owner remains exclusively borrowed by this guard.
    pub fn motion(&self) -> &crate::teleport_pending::MotionStamp {
        &self.motion.stamp
    }
    pub fn actor_revision(&self) -> u64 {
        self.motion.actor_revision
    }
    pub fn world_revision(&self) -> u64 {
        self.motion.world_revision
    }
    pub fn root_generation(&self) -> u64 {
        self.owner.bundle.generation()
    }
    pub fn packet_count(&self) -> usize {
        self.packets.len()
    }
    pub fn packet_lengths(&self) -> [usize; 3] {
        let mut lengths = [0; 3];
        for (length, packet) in lengths.iter_mut().zip(self.packets.as_slice()) {
            *length = packet.bytes().len();
        }
        lengths
    }
}

/// Preframed copies of the actual guarded heads. This value borrows the guard;
/// it cannot commit, clear a queue, settle custody, or authorize network output.
#[must_use = "dropping these frames does not transfer the pending heads"]
pub struct PreparedV2LoadingFrames<'a, 'b> {
    guard: &'a PreparedV2LoadingGuard<'b>,
    frames: [Vec<u8>; 3],
}
impl PreparedV2LoadingFrames<'_, '_> {
    pub fn frame_count(&self) -> usize {
        self.guard.packet_count()
    }
    pub fn frame_lengths(&self) -> [usize; 3] {
        self.frames.each_ref().map(Vec::len)
    }
    /// Test-only prototype view; no production frame transfer is available.
    #[cfg(all(test, unix))]
    pub(crate) fn frame(&self, index: usize) -> Option<&[u8]> {
        self.frames
            .get(..self.frame_count())?
            .get(index)
            .map(Vec::as_slice)
    }
}
impl<'b> PreparedV2LoadingGuard<'b> {
    /// Use the original bounded framing encoder against actual guarded heads.
    /// Any failure leaves the owner and queue unchanged. Native cutover remains
    /// refused; no owned frames or queue mutation escape this borrowed value.
    pub fn prepare_frames<'a>(
        &'a self,
    ) -> Result<PreparedV2LoadingFrames<'a, 'b>, SharedInitialFrameError> {
        let limits = ironleaf_wire::frame::FrameLimits {
            maximum_body_bytes: 517,
            maximum_length_prefix_bytes: 5,
        };
        let mut frames = [Vec::new(), Vec::new(), Vec::new()];
        for (packet, frame) in self.packets.as_slice().iter().zip(frames.iter_mut()) {
            *frame = ironleaf_wire::frame::encode_uncompressed(packet.id(), packet.bytes(), limits)
                .map_err(SharedInitialFrameError::Wire)?;
        }
        Ok(PreparedV2LoadingFrames {
            guard: self,
            frames,
        })
    }
}

/// Opaque, uncommitted correction and frames of the same guarded initial heads.
/// Dropping this value does not transfer output or alter correction custody.
#[must_use = "drop leaves the guarded owner and initial heads unchanged"]
pub struct PreparedV2Combined<'a> {
    _correction: PreparedV2InitialCorrection<'a>,
    _frames: [Vec<u8>; 3],
    _count: usize,
}

#[derive(Debug)]
pub enum PreparedV2CombinedError {
    Frame(ironleaf_wire::WireError),
    Correction(SharedOperationError),
}

#[cfg(all(test, unix))]
impl PreparedV2Combined<'_> {
    pub(super) fn candidate_for_test(&self) -> crate::teleport_pending::PendingTeleport {
        self._correction.candidate_for_test()
    }
    pub(super) fn frames_for_test(&self) -> &[Vec<u8>] {
        &self._frames[..self._count]
    }
}

impl PreparedV2LoadingGuard<'_> {
    /// Preframe only the actual guarded heads, then stage the actual association's
    /// correction. No output, commit, session or acknowledgement capability escapes.
    pub fn prepare_initial_combined(
        &mut self,
    ) -> Result<PreparedV2Combined<'_>, PreparedV2CombinedError> {
        self.prepare_combined_inner(ironleaf_wire::frame::FrameLimits {
            maximum_body_bytes: 517,
            maximum_length_prefix_bytes: 5,
        })
    }

    fn prepare_combined_inner(
        &mut self,
        limits: ironleaf_wire::frame::FrameLimits,
    ) -> Result<PreparedV2Combined<'_>, PreparedV2CombinedError> {
        let mut frames = [Vec::new(), Vec::new(), Vec::new()];
        let count = self.packets.len();
        for (packet, frame) in self.packets.as_slice().iter().zip(frames.iter_mut()) {
            *frame = ironleaf_wire::frame::encode_uncompressed(packet.id(), packet.bytes(), limits)
                .map_err(PreparedV2CombinedError::Frame)?;
        }
        let correction = self
            .prepare_initial_correction()
            .map_err(PreparedV2CombinedError::Correction)?;
        Ok(PreparedV2Combined {
            _correction: correction,
            _frames: frames,
            _count: count,
        })
    }

    #[cfg(all(test, unix))]
    pub(super) fn prepare_combined_with_limits_for_test(
        &mut self,
        limits: ironleaf_wire::frame::FrameLimits,
    ) -> Result<PreparedV2Combined<'_>, PreparedV2CombinedError> {
        self.prepare_combined_inner(limits)
    }
}

/// One actual batch transfer. Dropping the receipt never settles its fence.
#[must_use]
pub struct SharedInitialBatchReceipt {
    source: SharedOutputSource,
    packets: InitialLoadingPackets,
    frames: [Vec<u8>; 3],
}
#[derive(Debug)]
pub enum SharedInitialFrameError {
    AlreadyCommitted,
    Wire(ironleaf_wire::WireError),
}
/// Preframed actual heads. Dropping it leaves model and guard unchanged.
#[must_use]
pub struct PreparedSharedInitialFrames<'a, 'b> {
    guard: &'a mut PreparedSharedInitialBatch<'b>,
    frames: [Vec<u8>; 3],
}
impl PreparedSharedInitialFrames<'_, '_> {
    pub fn commit(self) -> SharedInitialBatchReceipt {
        self.guard.commit_framed(self.frames)
    }
}
impl SharedInitialBatchReceipt {
    pub fn source(&self) -> SharedOutputSource {
        self.source
    }
    /// Diagnostic sizes only; no caller-supplied packet feed is exposed.
    pub fn packet_lengths(&self) -> [usize; 3] {
        let mut lengths = [0; 3];
        for (slot, packet) in self.packets.as_slice().iter().enumerate() {
            lengths[slot] = packet.bytes().len();
        }
        lengths
    }
    pub fn frame_count(&self) -> usize {
        self.packets.len()
    }
    /// Read-only exact model-issued frame; this is not a caller-fed packet.
    pub fn frame(&self, index: usize) -> Option<&[u8]> {
        self.frames
            .get(..self.packets.len())
            .and_then(|frames| frames.get(index))
            .map(Vec::as_slice)
    }
}
impl<'b> PreparedSharedInitialBatch<'b> {
    /// Read-only view of the two actual owner-reserved heads. This is not a
    /// caller-provided packet feed or a delivery grant.
    pub fn packet(&self, index: usize) -> Option<(i32, &[u8])> {
        self.packets
            .as_slice()
            .get(index)
            .map(|packet| (packet.id(), packet.bytes()))
    }
    /// Frame all actual heads with the original uncompressed framing encoder.
    /// All allocation and framing failure precedes any model mutation.
    pub fn prepare_frames<'a>(
        &'a mut self,
    ) -> Result<PreparedSharedInitialFrames<'a, 'b>, SharedInitialFrameError> {
        if self.capture.spent {
            return Err(SharedInitialFrameError::AlreadyCommitted);
        }
        let limits = ironleaf_wire::frame::FrameLimits {
            maximum_body_bytes: 517,
            maximum_length_prefix_bytes: 5,
        };
        let mut frames = [Vec::new(), Vec::new(), Vec::new()];
        for (packet, frame) in self.packets.as_slice().iter().zip(frames.iter_mut()) {
            *frame = ironleaf_wire::frame::encode_uncompressed(packet.id(), packet.bytes(), limits)
                .map_err(SharedInitialFrameError::Wire)?;
        }
        Ok(PreparedSharedInitialFrames {
            guard: self,
            frames,
        })
    }
    fn commit_framed(&mut self, frames: [Vec<u8>; 3]) -> SharedInitialBatchReceipt {
        self.capture.spent = true;
        *self.fence = Some(self.source);
        for _ in 0..self.packets.len() {
            self.peer.transfer_head(self.source.publication);
        }
        *self.reservation = None;
        SharedInitialBatchReceipt {
            source: self.source,
            packets: self.packets,
            frames,
        }
    }
}

/// Trusted host-supplied structural declaration, never a reference qualification.
/// The native compositor must derive identity from its actual session and entity
/// registry; values from client packets grant no authority.
pub struct SharedResidentDeclaration {
    player: HostPlayerKey,
    entity_id: i32,
    wire_items: [i32; 7],
    inventory_limits: InventoryLimits,
    gameplay_limits: GameplayLimits,
    mining_policy: Option<crate::fractional_survival::ControlledMiningPolicy>,
    recovery_wire: Option<crate::peer_publication::MenuWireDeclaration>,
}
impl SharedResidentDeclaration {
    /// Structural equality only. This neither authenticates the resident nor
    /// qualifies a native registry, menu or configuration context.
    pub fn matches_projection(
        &self,
        bindings: &crate::survival_projection::FiniteSurvivalBindings,
        menu: crate::peer_publication::MenuWireDeclaration,
    ) -> bool {
        self.matches_wire_declaration(bindings.wire_items(), menu)
            && self
                .mining_policy
                .is_none_or(|policy| policy.profile() == bindings.profile())
    }
    fn matches_wire_declaration(
        &self,
        items: [i32; 7],
        menu: crate::peer_publication::MenuWireDeclaration,
    ) -> bool {
        self.wire_items == items && self.recovery_wire == Some(menu)
    }
    pub fn new(
        player: HostPlayerKey,
        entity_id: i32,
        wire_items: [i32; 7],
        inventory_limits: InventoryLimits,
        gameplay_limits: GameplayLimits,
    ) -> Self {
        Self {
            player,
            entity_id,
            wire_items,
            inventory_limits,
            gameplay_limits,
            mining_policy: None,
            recovery_wire: None,
        }
    }
    /// Explicit structural declaration only; it does not qualify native IDs.
    pub fn with_recovery_wire(
        mut self,
        wire: crate::peer_publication::MenuWireDeclaration,
    ) -> Self {
        self.recovery_wire = Some(wire);
        self
    }
    /// Select an explicit original model policy; this does not qualify native facts.
    pub fn with_mining_policy(
        mut self,
        policy: crate::fractional_survival::ControlledMiningPolicy,
    ) -> Self {
        self.mining_policy = Some(policy);
        self
    }
}
#[cfg(test)]
mod declaration_projection_tests {
    use super::*;
    /// Synthetic values exercise structural comparison only; no context,
    /// authentication, native identifier or reference qualification is made.
    #[test]
    fn declaration_requires_all_items_and_exact_present_menu() -> Result<(), String> {
        use crate::peer_publication::MenuWireDeclaration;
        let menu = MenuWireDeclaration::new(2, 3, 4, 5).map_err(|e| format!("{e:?}"))?;
        let items = [11, 12, 13, 14, 15, 16, 17];
        let declaration = SharedResidentDeclaration::new(
            HostPlayerKey([0; 16]),
            1,
            items,
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        );
        assert!(!declaration.matches_wire_declaration(items, menu));
        let declaration = declaration.with_recovery_wire(menu);
        assert!(declaration.matches_wire_declaration(items, menu));
        for index in 0..items.len() {
            let mut changed = items;
            changed[index] += 100;
            assert!(!declaration.matches_wire_declaration(changed, menu));
        }
        for (open, close, inbound, kind) in [(6, 3, 4, 5), (2, 6, 4, 5), (2, 3, 6, 5), (2, 3, 4, 6)]
        {
            let changed = MenuWireDeclaration::new(open, close, inbound, kind)
                .map_err(|e| format!("{e:?}"))?;
            assert!(!declaration.matches_wire_declaration(items, changed));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedPeerRefusal {
    DeferredClose,
    RecoveryPolicy,
    FutureState,
    UnknownState,
    Replay,
    HistoryFull,
    Components,
    Prediction,
    Drag,
    UnsupportedSlot,
    UnsupportedMode,
}
#[derive(Debug)]
pub enum SharedOperationError {
    WrongOwner,
    Association(AssociationError),
    Binding(BindingError),
    Frozen,
    UnknownResident,
    Busy,
    Stale,
    Mapping,
    CounterOverflow,
    Publication(crate::peer_inventory::HostPublicationError),
    Inventory(ActorInventoryError),
    RecoveryInventory(InventoryError),
    Actor(crate::actors::ActorError),
    Projection(SharedProjectionError),
    Snapshot(SharedCheckpointError),
    Motion(SharedMotionReadError),
    Teleport(crate::teleport_pending::TeleportPendingError),
    MiningPolicyMismatch,
    MiningPolicy(crate::fractional_survival::ControlledMiningPolicyError),
    Model,
    TrackingUnavailable,
    TrackerMismatch,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedOperationOutcome {
    Applied,
    DragCollected(u8),
    Refused(SharedPeerRefusal),
}
/// Applied results retain the full snapshot inline; other outcomes have none.
/// Private fields prevent callers from constructing inconsistent combinations.
#[derive(Debug)]
pub struct SharedOperationResult {
    outcome: SharedOperationOutcome,
    inventory: Option<SharedInventoryIntent>,
}
impl SharedOperationResult {
    pub fn outcome(&self) -> SharedOperationOutcome {
        self.outcome
    }
    pub fn inventory(&self) -> Option<&SharedInventoryIntent> {
        self.inventory.as_ref()
    }
    pub fn into_inventory(self) -> Option<SharedInventoryIntent> {
        self.inventory
    }
}

fn refusal(value: SharedPeerError) -> Result<SharedPeerRefusal, SharedOperationError> {
    match value {
        SharedPeerError::FutureState => Ok(SharedPeerRefusal::FutureState),
        SharedPeerError::UnknownState => Ok(SharedPeerRefusal::UnknownState),
        SharedPeerError::Replay => Ok(SharedPeerRefusal::Replay),
        SharedPeerError::HistoryFull => Ok(SharedPeerRefusal::HistoryFull),
        SharedPeerError::Components => Ok(SharedPeerRefusal::Components),
        SharedPeerError::Prediction => Ok(SharedPeerRefusal::Prediction),
        SharedPeerError::DragPhase
        | SharedPeerError::DragInterrupted
        | SharedPeerError::DragTarget => Ok(SharedPeerRefusal::Drag),
        SharedPeerError::UnsupportedSlot => Ok(SharedPeerRefusal::UnsupportedSlot),
        SharedPeerError::UnsupportedMode => Ok(SharedPeerRefusal::UnsupportedMode),
        SharedPeerError::Busy => Err(SharedOperationError::Busy),
        SharedPeerError::StaleGeneration => Err(SharedOperationError::Stale),
        SharedPeerError::Mapping => Err(SharedOperationError::Mapping),
        SharedPeerError::CounterOverflow => Err(SharedOperationError::CounterOverflow),
        SharedPeerError::Publication(error) => Err(SharedOperationError::Publication(error)),
    }
}
fn peer_error(value: SharedPeerError) -> SharedOperationError {
    match refusal(value) {
        Err(error) => error,
        Ok(_) => SharedOperationError::Model,
    }
}
fn recovery_error(
    value: crate::shared_recovery_projection::RecoveryInventoryError,
) -> SharedOperationError {
    use crate::shared_recovery_projection::RecoveryInventoryError;
    match value {
        RecoveryInventoryError::Inventory(error) => SharedOperationError::RecoveryInventory(error),
        RecoveryInventoryError::Transaction(error) => {
            SharedOperationError::Inventory(ActorInventoryError::Transaction(error))
        }
        RecoveryInventoryError::Shape | RecoveryInventoryError::Withdrawal => {
            SharedOperationError::Model
        }
    }
}
fn recovery_client_refusal(
    value: &crate::shared_recovery_projection::RecoveryInventoryError,
) -> bool {
    use crate::shared_recovery_projection::RecoveryInventoryError;
    use ironleaf_sim::inventory::InventoryTransactionError;
    match value {
        RecoveryInventoryError::Withdrawal => true,
        RecoveryInventoryError::Transaction(error) => matches!(
            error,
            InventoryTransactionError::CursorReturnCapacity
                | InventoryTransactionError::CursorCountCapacity
                | InventoryTransactionError::EmptyCursor
                | InventoryTransactionError::CraftingReturnCapacity
        ),
        RecoveryInventoryError::Inventory(error) => matches!(
            error,
            InventoryError::EmptySource
                | InventoryError::InsufficientCount
                | InventoryError::ItemMismatch
                | InventoryError::CountCapacity
                | InventoryError::ToolCountCapacity
        ),
        RecoveryInventoryError::Shape => false,
    }
}
fn transaction_error(value: SharedPeerTransactionError) -> SharedOperationError {
    match value {
        SharedPeerTransactionError::Frozen => SharedOperationError::Frozen,
        SharedPeerTransactionError::Binding(error) => SharedOperationError::Binding(error),
        SharedPeerTransactionError::UnknownPlayer | SharedPeerTransactionError::PeerUnavailable => {
            SharedOperationError::UnknownResident
        }
        SharedPeerTransactionError::ProfileMismatch | SharedPeerTransactionError::Unsupported => {
            SharedOperationError::Mapping
        }
        SharedPeerTransactionError::StaleMotion => SharedOperationError::Stale,
        SharedPeerTransactionError::Inventory(error) => SharedOperationError::Inventory(error),
        SharedPeerTransactionError::Actor(error) => SharedOperationError::Actor(error),
        SharedPeerTransactionError::Peer(error) => peer_error(error),
    }
}
pub(super) fn policy_matches(
    policy: crate::fractional_survival::ControlledMiningPolicy,
    stored: &SurvivalProfile,
) -> bool {
    let profile = policy.profile();
    let items = profile.items();
    [
        items.log.0,
        items.planks.0,
        items.stick.0,
        items.table.0,
        items.cobblestone.0,
        items.wooden_pickaxe.0,
        items.stone_pickaxe.0,
    ] == stored.items
        && profile.states() == stored.states
        && [
            profile.rules().wooden_durability(),
            profile.rules().stone_durability(),
        ] == stored.tool_durability
        && profile.stack_limit() == stored.stack_limit
        && profile
            .protected_solids()
            .into_iter()
            .flatten()
            .eq(stored.protected.iter().copied())
}
impl SharedAlphaOwner {
    /// Reserve the actual head without removing it. This grants output custody
    /// only; live session authentication and framing remain host obligations.
    pub fn prepare_output<'a>(
        &'a mut self,
        permit: &mut SharedResidentPermit,
    ) -> Result<Option<PreparedSharedOutput<'a>>, SharedOutputError> {
        self.validate_permit(permit)
            .map_err(SharedOutputError::Association)?;
        let owner = self.bindings.owner_identity();
        let root_generation = self.bundle.generation();
        let player = permit.association.player();
        let resident_generation = permit.association.generation();
        let resident = self
            .players
            .iter_mut()
            .find(|p| p.identity == player)
            .ok_or(SharedOutputError::Association(
                SharedOperationError::UnknownResident,
            ))?;
        if resident.native_output.is_some() || resident.loading_reservation.is_some() {
            return Err(SharedOutputError::NativeCustodyOutstanding);
        }
        let peer = resident
            .peer
            .as_mut()
            .ok_or(SharedOutputError::Association(
                SharedOperationError::UnknownResident,
            ))?;
        if peer
            .recovery_blocked()
            .map_err(|_| SharedOutputError::Association(SharedOperationError::Mapping))?
            && self.mode != OwnerMode::V2Operational
        {
            return Err(SharedOutputError::Association(SharedOperationError::Busy));
        }
        let packet = match peer.output_head() {
            Some(packet) => *packet,
            None => return Ok(None),
        };
        let (publication, head) = peer
            .output_position()
            .ok_or(SharedOutputError::CounterOverflow)?;
        let source = SharedOutputSource {
            owner,
            root_generation,
            player,
            resident_generation,
            publication,
            head,
        };
        Ok(Some(PreparedSharedOutput {
            peer,
            fence: &mut resident.native_output,
            source,
            packet,
        }))
    }
    /// Consume one exact model output fence. Concrete C calls this only from
    /// the actual host's completed-offset handoff on the same sealed session.
    /// This model method itself establishes neither socket delivery nor auth.
    pub fn complete_v2_output(
        &mut self,
        permit: &SharedResidentPermit,
        receipt: &SharedOutputReceipt,
    ) -> Result<(), SharedOperationError> {
        self.validate_permit(permit)?;
        if self.mode != OwnerMode::V2Operational {
            return Err(SharedOperationError::Stale);
        }
        let index = self
            .players
            .iter()
            .position(|p| p.identity == permit.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        let source = receipt.source;
        if source.owner != self.bindings.owner_identity()
            || source.root_generation != self.bundle.generation()
            || source.player != permit.player()
            || source.resident_generation != permit.generation()
            || self.players[index].native_output != Some(source)
        {
            return Err(SharedOperationError::Stale);
        }
        self.players[index].native_output = None;
        Ok(())
    }

    pub fn accept_v2_loading_receipt(
        &mut self,
        handle: &SharedV2LoadingHandle,
        receipt: &crate::shared_loading_transfer::LoadingModelReceipt,
    ) -> Result<(), SharedOperationError> {
        let index = self.v2_published_index(handle)?;
        let transfer = self.players[index]
            .v2_loading_permit
            .as_mut()
            .and_then(|permit| permit.transfer.as_mut())
            .ok_or(SharedOperationError::Stale)?;
        if transfer.output_observed || transfer.identity != receipt.identity() {
            return Err(SharedOperationError::Stale);
        }
        transfer.output_observed = true;
        Ok(())
    }

    /// Reserve untouched initial heads under the existing capture fence.
    /// Validation, reservation and transfer share the same owner borrow.
    pub fn prepare_initial_loading_batch<'a>(
        &'a mut self,
        permit: &SharedResidentPermit,
        capture: &'a mut SharedLoadingCapture,
    ) -> Result<PreparedSharedInitialBatch<'a>, SharedOperationError> {
        self.validate_loading(permit, capture)?;
        let index = self
            .players
            .iter()
            .position(|p| p.identity == permit.association.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        let owner = self.bindings.owner_identity();
        let root_generation = self.bundle.generation();
        let player = permit.association.player();
        let resident_generation = permit.association.generation();
        let resident = &mut self.players[index];
        let peer = resident
            .peer
            .as_mut()
            .ok_or(SharedOperationError::UnknownResident)?;
        let packets = peer
            .initial_loading_packets()
            .ok_or(SharedOperationError::Stale)?;
        let (publication, head) = peer
            .output_position()
            .ok_or(SharedOperationError::CounterOverflow)?;
        let source = SharedOutputSource {
            owner,
            root_generation,
            player,
            resident_generation,
            publication,
            head,
        };
        Ok(PreparedSharedInitialBatch {
            peer,
            fence: &mut resident.native_output,
            reservation: &mut resident.loading_reservation,
            capture,
            source,
            packets,
        })
    }

    /// Pair one exact consumed V2 bundle with an owner-local loading issuer.
    /// This sampled check is not an enduring store-health or native proof.
    /// No loading admission is enabled until actual native custody is wired.
    /// The owner box allocation can abort on OOM after bundle conversion.
    pub fn resume_v2_loading(
        bundle: ironleaf_storage::host::shared_alpha::shared_alpha_v2::ResumeBundleV2,
        policy: crate::fractional_survival::ControlledMiningPolicy,
    ) -> Result<(Self, SharedV2LoadingIssuer), SharedV2LoadingStartFailure> {
        let mut owner =
            Box::new(Self::resume_v2(bundle).map_err(SharedV2LoadingStartFailure::Resume)?);
        if let Err(error) = owner.restore_v2_motion(policy) {
            return Err(SharedV2LoadingStartFailure::Restore {
                owner,
                error: SharedV2MotionRestoreFailure(error),
            });
        }
        let observation = match &owner.bundle {
            SharedOwnerBundle::V2(bundle) => bundle.observe_current(),
            SharedOwnerBundle::V1(_) => {
                return Err(SharedV2LoadingStartFailure::Restore {
                    owner,
                    error: SharedV2MotionRestoreFailure(
                        shared_motion::SharedMotionRestoreError::MissingV2,
                    ),
                });
            }
        };
        if let Err(error) = observation {
            return Err(SharedV2LoadingStartFailure::Store { owner, error });
        }
        let issuer = SharedV2LoadingIssuer {
            owner: owner.bindings.owner_identity(),
        };
        Ok((*owner, issuer))
    }

    /// Create the real initial peer under a held V2 association. The wire
    /// declaration is structural and does not qualify native facts or identity.
    pub fn reserve_v2_loading_peer(
        &mut self,
        issuer: &SharedV2LoadingIssuer,
        declaration: SharedResidentDeclaration,
    ) -> Result<SharedV2LoadingHandle, SharedOperationError> {
        self.reserve_v2_loading_peer_borrowed(issuer, &declaration)
    }

    /// Preserve the caller's exact declaration on every refusal.
    pub fn reserve_v2_loading_peer_borrowed(
        &mut self,
        issuer: &SharedV2LoadingIssuer,
        declaration: &SharedResidentDeclaration,
    ) -> Result<SharedV2LoadingHandle, SharedOperationError> {
        if issuer.owner != self.bindings.owner_identity() {
            return Err(SharedOperationError::WrongOwner);
        }
        let index = self
            .players
            .iter()
            .position(|p| p.identity == declaration.player)
            .ok_or(SharedOperationError::UnknownResident)?;
        if self.players[index].v2_loading_permit.is_some() {
            return Err(SharedOperationError::Busy);
        }
        let generation = self
            .association_generation
            .checked_add(1)
            .ok_or(SharedOperationError::CounterOverflow)?;
        let projection = SharedPeerProfile::new(&self.profile, declaration.wire_items)
            .map_err(SharedOperationError::Projection)?;
        let tracking = match declaration.mining_policy {
            Some(policy) => {
                if !policy_matches(policy, &self.profile) {
                    return Err(SharedOperationError::MiningPolicyMismatch);
                }
                Some(crate::action_tracking::ActionTracking::Resource(
                    policy
                        .initial_progress()
                        .map_err(SharedOperationError::MiningPolicy)?,
                ))
            }
            None => None,
        };
        let peer = self.prepare_v2_recovery_peer(shared_v2_recovery::V2RecoveryPeerRequest {
            player: declaration.player,
            generation,
            entity_id: declaration.entity_id,
            projection,
            wire: declaration.recovery_wire,
            limits: declaration.inventory_limits,
            gameplay: declaration.gameplay_limits,
        })?;
        let association = self
            .prepare_v2_association(issuer, declaration.player, declaration.entity_id)
            .map_err(SharedOperationError::Association)?
            .commit()
            .map_err(SharedOperationError::Association)?;
        self.players[index].peer = Some(peer);
        self.players[index].tracking = tracking;
        self.players[index].mining_policy = declaration.mining_policy;
        self.players[index].v2_loading_permit = Some(SharedV2LoadingPermit {
            owner: issuer.owner,
            association: Some(association),
            initial_session_look: [0.0; 2],
            initial_teleport: crate::teleport_pending::TeleportPending::new(),
            operational: None,
            transfer: None,
        });
        Ok(SharedV2LoadingHandle {
            owner: issuer.owner,
            player: declaration.player,
            generation,
        })
    }

    /// Reports retained model custody only; it does not imply a live peer or settlement.
    pub fn has_retained_v2_loading_custody(&self) -> bool {
        self.players.iter().any(|p| p.v2_loading_permit.is_some())
    }

    /// Resolve only the exact owner-held permit and association generation.
    fn v2_loading_permit(
        &self,
        handle: &SharedV2LoadingHandle,
    ) -> Result<&SharedV2LoadingPermit, SharedOperationError> {
        if handle.owner != self.bindings.owner_identity() {
            return Err(SharedOperationError::WrongOwner);
        }
        let permit = self
            .players
            .iter()
            .find(|p| p.identity == handle.player)
            .and_then(|p| p.v2_loading_permit.as_ref())
            .ok_or(SharedOperationError::Stale)?;
        let association = permit
            .association
            .as_ref()
            .ok_or(SharedOperationError::Stale)?;
        if permit.owner != handle.owner
            || association.player() != handle.player
            || association.generation() != handle.generation
        {
            return Err(SharedOperationError::Stale);
        }
        Ok(permit)
    }

    /// Revalidate owner-held custody; this is not a connection or Ready proof.
    pub(crate) fn validate_v2_loading_permit(
        &self,
        handle: &SharedV2LoadingHandle,
    ) -> Result<(), SharedOperationError> {
        let permit = self.v2_loading_permit(handle)?;
        let association = permit
            .association
            .as_ref()
            .ok_or(SharedOperationError::Stale)?;
        self.check_v2_association_state(association.player())
            .map_err(SharedOperationError::Association)?;
        self.check_association_lineage(association)
            .map_err(SharedOperationError::Association)?;
        let peer = self
            .players
            .iter()
            .find(|p| p.identity == association.player())
            .and_then(|p| p.peer.as_ref())
            .ok_or(SharedOperationError::UnknownResident)?;
        if peer.generation() != association.generation()
            || !peer.matches_profile(&self.profile)
            || !peer.initial_loading_pending()
        {
            return Err(SharedOperationError::Stale);
        }
        Ok(())
    }

    // This validates published model custody. Concrete C must additionally
    // retain its actual completed core and same authenticated native session.
    fn v2_published_index(
        &self,
        handle: &SharedV2LoadingHandle,
    ) -> Result<usize, SharedOperationError> {
        let permit = self.v2_loading_permit(handle)?;
        if permit.operational.is_some() || permit.transfer.is_none() {
            return Err(SharedOperationError::Stale);
        }
        let association = permit
            .association
            .as_ref()
            .ok_or(SharedOperationError::Stale)?;
        self.check_association_lineage(association)
            .map_err(SharedOperationError::Association)?;
        if !matches!(
            self.mode,
            OwnerMode::V2AdvancementHeld | OwnerMode::V2Operational
        ) {
            return Err(SharedOperationError::Stale);
        }
        self.players
            .iter()
            .position(|p| p.identity == handle.player)
            .ok_or(SharedOperationError::UnknownResident)
    }

    /// Consume exactly the published model transfer once. This receipt is not
    /// authentication or client delivery; only concrete C may associate it with
    /// its actual completed host segment, same seal and native generation.
    pub fn observe_v2_loading_output(
        &mut self,
        handle: &SharedV2LoadingHandle,
        receipt: &mut Option<crate::shared_loading_transfer::LoadingModelReceipt>,
    ) -> Result<(), SharedOperationError> {
        let index = self.v2_published_index(handle)?;
        let transfer = self.players[index]
            .v2_loading_permit
            .as_mut()
            .and_then(|permit| permit.transfer.as_mut())
            .ok_or(SharedOperationError::Stale)?;
        let actual = receipt.as_ref().ok_or(SharedOperationError::Stale)?;
        if transfer.output_observed || transfer.identity != actual.identity() {
            return Err(SharedOperationError::Stale);
        }
        transfer.output_observed = true;
        let _ = receipt.take();
        Ok(())
    }

    /// Same association and original pending correction; ACK position is
    /// compared to the actual owned stamp and never adopted from the client.
    pub fn accept_v2_loading_correction(
        &mut self,
        handle: &SharedV2LoadingHandle,
        value: ironleaf_java::teleport::TeleportAccept,
    ) -> Result<(), SharedOperationError> {
        let index = self.v2_published_index(handle)?;
        let motion = self
            .read_v2_motion_stamp(handle.player)
            .map_err(|_| SharedOperationError::Stale)?;
        let permit = self.players[index]
            .v2_loading_permit
            .as_mut()
            .ok_or(SharedOperationError::Stale)?;
        let transfer = permit
            .transfer
            .as_mut()
            .ok_or(SharedOperationError::Stale)?;
        if !transfer.output_observed || transfer.acknowledged {
            return Err(SharedOperationError::Stale);
        }
        shared_v2_play::stage_shared_initial_ack(
            &mut permit.initial_teleport,
            value,
            motion.actor_revision,
            motion.world_revision,
            motion.stamp,
        )
        .map_err(SharedOperationError::Teleport)?
        .commit();
        transfer.acknowledged = true;
        Ok(())
    }

    pub fn record_v2_loading_batch(
        &mut self,
        handle: &SharedV2LoadingHandle,
        rate: f32,
    ) -> Result<(), SharedOperationError> {
        let index = self.v2_published_index(handle)?;
        let transfer = self.players[index]
            .v2_loading_permit
            .as_mut()
            .and_then(|permit| permit.transfer.as_mut())
            .ok_or(SharedOperationError::Stale)?;
        if !rate.is_finite() || rate <= 0.0 || !transfer.output_observed || transfer.batch_received
        {
            return Err(SharedOperationError::Stale);
        }
        transfer.batch_received = true;
        Ok(())
    }

    pub fn record_v2_loaded(
        &mut self,
        handle: &SharedV2LoadingHandle,
    ) -> Result<(), SharedOperationError> {
        let index = self.v2_published_index(handle)?;
        let transfer = self.players[index]
            .v2_loading_permit
            .as_mut()
            .and_then(|permit| permit.transfer.as_mut())
            .ok_or(SharedOperationError::Stale)?;
        if !transfer.output_observed || !transfer.batch_received || transfer.loaded {
            return Err(SharedOperationError::Stale);
        }
        transfer.loaded = true;
        Ok(())
    }

    /// Model-local Play permit, never native authentication. C must retain its
    /// actual completed core/seal and check them before every action. Refusal
    /// retains the loading handle and all original pending owners.
    pub fn activate_v2_play(
        &mut self,
        handle: &mut Option<SharedV2LoadingHandle>,
    ) -> Result<SharedResidentPermit, SharedOperationError> {
        let source = handle.as_ref().ok_or(SharedOperationError::Stale)?;
        let index = self.v2_published_index(source)?;
        let loading = self.players[index]
            .v2_loading_permit
            .as_ref()
            .ok_or(SharedOperationError::Stale)?;
        let transfer = loading
            .transfer
            .as_ref()
            .ok_or(SharedOperationError::Stale)?;
        if !transfer.output_observed
            || !transfer.acknowledged
            || !transfer.batch_received
            || !transfer.loaded
            || loading.initial_teleport.pending().is_some()
        {
            return Err(SharedOperationError::Busy);
        }
        let identity = transfer.identity;
        let policy = self
            .v2_motion
            .as_ref()
            .ok_or(SharedOperationError::Stale)?
            .policy;
        if !policy_matches(policy, &self.profile) {
            return Err(SharedOperationError::MiningPolicyMismatch);
        }
        let tracking = crate::action_tracking::ActionTracking::Resource(
            policy
                .initial_progress()
                .map_err(SharedOperationError::MiningPolicy)?,
        );
        // All validation and fallible preparation precede ownership transfer.
        let loading = self.players[index]
            .v2_loading_permit
            .as_mut()
            .ok_or(SharedOperationError::Stale)?;
        let association = loading
            .association
            .take()
            .ok_or(SharedOperationError::Stale)?;
        loading.operational = Some(identity);
        self.players[index].tracking = Some(tracking);
        self.players[index].mining_policy = Some(policy);
        self.mode = OwnerMode::V2Operational;
        let _ = handle.take();
        Ok(SharedResidentPermit {
            owner: self.bindings.owner_identity(),
            association,
        })
    }

    /// Retire drained model associations only. This is not physical closure:
    /// concrete C must retain matching successful native shutdown receipts,
    /// closed actual host cores and captured native output before calling.
    /// Pending/unknown output and unactivated loading custody remain owned.
    pub fn retire_v2_drained_model(
        &mut self,
        permits: &mut [Option<SharedResidentPermit>; 2],
    ) -> Result<(), SharedOperationError> {
        if self.mode != OwnerMode::V2Operational
            || self.v2_retirement.is_some()
            || self.v2_cutover_hold.is_some()
            || self.unresolved.is_some()
        {
            return Err(SharedOperationError::Busy);
        }
        let epoch = self
            .committed_epoch()
            .map_err(SharedOperationError::Snapshot)?;
        self.validate_committed_epoch(&epoch)
            .map_err(SharedOperationError::Snapshot)?;
        let next_subscriber = self
            .subscriber_generation
            .checked_add(1)
            .ok_or(SharedOperationError::CounterOverflow)?;
        let mut tokens = [None; 2];
        let mut transfers = [None; 2];
        for permit in permits.iter().flatten() {
            self.validate_permit(permit)?;
            let index = self
                .players
                .iter()
                .position(|p| p.identity == permit.player())
                .ok_or(SharedOperationError::UnknownResident)?;
            if tokens[index].is_some() {
                return Err(SharedOperationError::Mapping);
            }
            let resident = &self.players[index];
            let loading = resident
                .v2_loading_permit
                .as_ref()
                .ok_or(SharedOperationError::Stale)?;
            let transfer = loading.operational.ok_or(SharedOperationError::Stale)?;
            if resident.native_output.is_some()
                || resident.loading_reservation.is_some()
                || resident
                    .peer
                    .as_ref()
                    .is_none_or(|peer| peer.output_head().is_some())
                || self.bindings.lookup(permit.player()) != Some(permit.association.token())
            {
                return Err(SharedOperationError::Busy);
            }
            tokens[index] = Some(permit.association.token());
            transfers[index] = Some(transfer);
        }
        for (index, resident) in self.players.iter().enumerate() {
            if resident.association.is_some() != tokens[index].is_some()
                || resident.v2_loading_permit.is_some() != transfers[index].is_some()
            {
                return Err(SharedOperationError::Busy);
            }
        }
        // Exclusive owner borrow prevents lineage changes after validation.
        for token in tokens.into_iter().flatten() {
            if let Err(error) = self.bindings.revoke(token) {
                self.mode = OwnerMode::Faulted;
                return Err(SharedOperationError::Association(
                    AssociationError::Binding(error),
                ));
            }
        }
        for (index, resident) in self.players.iter_mut().enumerate() {
            if transfers[index].is_some() {
                resident.association = None;
                resident.peer = None;
                resident.tracking = None;
                resident.mining_policy = None;
                resident.v2_loading_permit = None;
            }
        }
        for permit in permits.iter_mut() {
            let _ = permit.take();
        }
        self.subscriber_generation = next_subscriber;
        self.v2_retirement = Some(V2Retirement { epoch, transfers });
        self.mode = OwnerMode::V2Retired;
        Ok(())
    }

    /// Model queue/fence observation only. C also checks its actual same-core
    /// physical offsets before exposing a pending correction ACK to this owner.
    pub fn v2_correction_output_drained(
        &self,
        permit: &SharedResidentPermit,
    ) -> Result<bool, SharedOperationError> {
        self.validate_permit(permit)?;
        let resident = self
            .players
            .iter()
            .find(|p| p.identity == permit.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        Ok(resident.native_output.is_none()
            && resident
                .peer
                .as_ref()
                .is_some_and(|peer| peer.output_head().is_none()))
    }

    pub fn v2_play_transfer(
        &self,
        permit: &SharedResidentPermit,
    ) -> Result<crate::shared_loading_transfer::LoadingTransferIdentity, SharedOperationError> {
        self.validate_permit(permit)?;
        self.players
            .iter()
            .find(|player| player.identity == permit.player())
            .and_then(|player| player.v2_loading_permit.as_ref())
            .and_then(|loading| loading.operational)
            .ok_or(SharedOperationError::Stale)
    }

    pub fn v2_play_ordinal(
        &self,
        permit: &SharedResidentPermit,
    ) -> Result<usize, SharedOperationError> {
        self.validate_permit(permit)?;
        self.players
            .iter()
            .position(|player| player.identity == permit.player())
            .ok_or(SharedOperationError::UnknownResident)
    }
    pub fn v2_group_tick(&self) -> Result<u64, SharedOperationError> {
        if self.mode != OwnerMode::V2Operational {
            return Err(SharedOperationError::Stale);
        }
        let epoch = self
            .committed_epoch()
            .map_err(SharedOperationError::Snapshot)?;
        self.validate_committed_epoch(&epoch)
            .map_err(SharedOperationError::Snapshot)?;
        Ok(self.ground.tick())
    }

    pub fn v2_loading_motion(
        &self,
        handle: &SharedV2LoadingHandle,
    ) -> Result<crate::teleport_pending::MotionStamp, SharedOperationError> {
        self.v2_published_index(handle)?;
        self.read_v2_motion_stamp(handle.player)
            .map(|stamp| stamp.stamp)
            .map_err(|_| SharedOperationError::Stale)
    }

    pub fn v2_loading_entity(
        &self,
        handle: &SharedV2LoadingHandle,
    ) -> Result<i32, SharedOperationError> {
        let index = self.v2_published_index(handle)?;
        self.players[index]
            .peer
            .as_ref()
            .map(|peer| peer.player_entity())
            .ok_or(SharedOperationError::UnknownResident)
    }

    /// Read actual owned motion through the live model permit; never grants a
    /// clock credit or adopts client movement.
    pub fn v2_play_motion(
        &self,
        permit: &SharedResidentPermit,
    ) -> Result<crate::teleport_pending::MotionStamp, SharedOperationError> {
        self.validate_permit(permit)?;
        if !matches!(self.mode, OwnerMode::V2Operational) {
            return Err(SharedOperationError::Stale);
        }
        self.read_v2_motion_stamp(permit.player())
            .map(|value| value.stamp)
            .map_err(|_| SharedOperationError::Stale)
    }

    pub fn accept_v2_play_correction(
        &mut self,
        permit: &SharedResidentPermit,
        value: ironleaf_java::teleport::TeleportAccept,
    ) -> Result<(), SharedOperationError> {
        self.validate_permit(permit)?;
        let motion = self
            .read_v2_motion_stamp(permit.player())
            .map_err(|_| SharedOperationError::Stale)?;
        let loading = self
            .players
            .iter_mut()
            .find(|resident| resident.identity == permit.player())
            .and_then(|resident| resident.v2_loading_permit.as_mut())
            .ok_or(SharedOperationError::Stale)?;
        if !loading.is_operational() {
            return Err(SharedOperationError::Stale);
        }
        shared_v2_play::stage_shared_initial_ack(
            loading.correction_mut(),
            value,
            motion.actor_revision,
            motion.world_revision,
            motion.stamp,
        )
        .map_err(SharedOperationError::Teleport)?
        .commit();
        Ok(())
    }

    /// Reserve the actual held owner and its pending initial output while
    /// observing its restored motion. No cutover or delivery is authorized.
    pub fn prepare_v2_loading_guard<'a>(
        &'a mut self,
        handle: &SharedV2LoadingHandle,
    ) -> Result<PreparedV2LoadingGuard<'a>, SharedOperationError> {
        self.validate_v2_loading_permit(handle)?;
        let initial_session_look = self.v2_loading_permit(handle)?.initial_session_look;
        let motion = self
            .read_v2_motion_stamp(handle.player)
            .map_err(|_| SharedOperationError::Stale)?;
        let committed = self
            .committed_epoch()
            .map_err(SharedOperationError::Snapshot)?;
        let snapshot = self.snapshot().map_err(SharedOperationError::Snapshot)?;
        self.validate_committed_epoch(&committed)
            .map_err(SharedOperationError::Snapshot)?;
        let packets = self
            .players
            .iter()
            .find(|p| p.identity == handle.player)
            .and_then(|p| p.peer.as_ref())
            .and_then(SharedPeerProtocol::initial_loading_packets)
            .ok_or(SharedOperationError::Stale)?;
        if let Some(hold) = &self.v2_cutover_hold {
            self.validate_committed_epoch(&hold.committed)
                .map_err(SharedOperationError::Snapshot)?;
            if hold.owner != handle.owner
                || hold.player != handle.player
                || hold.association_generation != handle.generation
                || hold.root_generation != self.bundle.generation()
                || hold.actor_revision != motion.actor_revision
                || hold.world_revision != motion.world_revision
                || hold.motion != motion.stamp
                || hold.packets.len() != packets.len()
                || hold
                    .packets
                    .as_slice()
                    .iter()
                    .zip(packets.as_slice())
                    .any(|(left, right)| left.id() != right.id() || left.bytes() != right.bytes())
            {
                return Err(SharedOperationError::Stale);
            }
        }
        Ok(PreparedV2LoadingGuard {
            owner: self,
            committed,
            snapshot,
            player: handle.player,
            motion,
            packets,
            initial_session_look,
        })
    }

    /// Install one sticky, model-local hold against actual validated V2 state.
    /// This does not witness native exposure, authorize output, or settle custody.
    /// There is deliberately no release operation until such evidence exists.
    pub fn install_v2_cutover_hold(
        &mut self,
        handle: &SharedV2LoadingHandle,
    ) -> Result<(), SharedOperationError> {
        if self.v2_cutover_hold.is_some() {
            return Err(SharedOperationError::Busy);
        }
        let guard = self.prepare_v2_loading_guard(handle)?;
        let held = V2CutoverHold {
            committed: guard.committed,
            owner: handle.owner,
            player: handle.player,
            association_generation: handle.generation,
            root_generation: guard.owner.bundle.generation(),
            actor_revision: guard.motion.actor_revision,
            world_revision: guard.motion.world_revision,
            motion: guard.motion.stamp,
            packets: guard.packets,
        };
        self.v2_cutover_hold = Some(held);
        Ok(())
    }

    /// Reports an unresolved model hold, not connection or store health.
    pub fn has_v2_cutover_hold(&self) -> bool {
        self.v2_cutover_hold.is_some()
    }

    /// Structural identity comparison; the sealed session remains C's authority.
    pub fn v2_loading_matches_player(
        &self,
        handle: &SharedV2LoadingHandle,
        player: HostPlayerKey,
    ) -> Result<SharedV2IdentityComparison, SharedOperationError> {
        if self.v2_loading_permit(handle)?.transfer.is_some() {
            self.v2_published_index(handle)?;
        } else {
            self.validate_v2_loading_permit(handle)?;
        }
        Ok(if handle.player == player {
            SharedV2IdentityComparison::Match
        } else {
            SharedV2IdentityComparison::Mismatch
        })
    }

    /// Explicitly revoke only unpublished owner-held custody. On refusal both
    /// the actual permit and the caller's handle remain in their original owners.
    pub fn rollback_v2_loading_peer(
        &mut self,
        issuer: &SharedV2LoadingIssuer,
        custody: &mut Option<SharedV2LoadingHandle>,
    ) -> Result<(), SharedOperationError> {
        let handle = custody.as_ref().ok_or(SharedOperationError::Stale)?;
        self.validate_v2_loading_permit(handle)?;
        if issuer.owner != self.bindings.owner_identity() {
            return Err(SharedOperationError::Association(AssociationError::Stale));
        }
        if self.v2_cutover_hold.is_some() {
            return Err(SharedOperationError::Busy);
        }
        let index = self
            .players
            .iter()
            .position(|p| p.identity == handle.player)
            .ok_or(SharedOperationError::Stale)?;
        let mut permit = self.players[index]
            .v2_loading_permit
            .take()
            .ok_or(SharedOperationError::Stale)?;
        if let Err(error) = self.rollback_v2_loading_unpublished(issuer, &mut permit.association) {
            self.players[index].v2_loading_permit = Some(permit);
            return Err(SharedOperationError::Association(error));
        }
        let _ = custody.take();
        Ok(())
    }

    /// Pair model issuer and owner only at one-shot bundle conversion. The
    /// model issuer never proves a network identity or authorizes Play.
    pub fn resume_operational(
        bundle: ResumeBundle,
    ) -> Result<(Self, SharedModelIssuer), Box<SharedResumeFailure>> {
        let owner = Self::resume(bundle)?;
        let issuer = SharedModelIssuer {
            owner: owner.bindings.owner_identity(),
        };
        Ok((owner, issuer))
    }
    /// Install one structurally checked peer after staging all initial output.
    /// A real private host must separately establish live authentication and
    /// lifecycle before invoking this operation.
    pub fn reserve_resident(
        &mut self,
        issuer: &mut SharedModelIssuer,
        declaration: SharedResidentDeclaration,
    ) -> Result<SharedResidentPermit, SharedOperationError> {
        if issuer.owner != self.bindings.owner_identity() {
            return Err(SharedOperationError::WrongOwner);
        }
        let index = self
            .players
            .iter()
            .position(|p| p.identity == declaration.player)
            .ok_or(SharedOperationError::UnknownResident)?;
        let generation = self
            .association_generation
            .checked_add(1)
            .ok_or(SharedOperationError::CounterOverflow)?;
        let projection = SharedPeerProfile::new(&self.profile, declaration.wire_items)
            .map_err(SharedOperationError::Projection)?;
        let tracking = match declaration.mining_policy {
            Some(policy) => {
                if !policy_matches(policy, &self.profile) {
                    return Err(SharedOperationError::MiningPolicyMismatch);
                }
                Some(crate::action_tracking::ActionTracking::Resource(
                    policy
                        .initial_progress()
                        .map_err(SharedOperationError::MiningPolicy)?,
                ))
            }
            None => None,
        };
        let resident = &self.players[index];
        let actor = self
            .actors
            .view(resident.actor)
            .map_err(SharedOperationError::Actor)?;
        let peer = if self.table_owner == Some(declaration.player.0) {
            let wire = declaration
                .recovery_wire
                .ok_or(SharedOperationError::Mapping)?;
            let mut table = [None; 9];
            for (slot, stored) in self.table.iter().copied().enumerate() {
                table[slot] = stored
                    .map(restore_stack)
                    .transpose()
                    .map_err(|_| SharedOperationError::Mapping)?;
            }
            SharedPeerProtocol::new_recovery_declared(RecoveryPeerInputs {
                profile: projection,
                stored_profile: &self.profile,
                player: declaration.player.0,
                table_owner: self.table_owner,
                generation,
                entity_id: declaration.entity_id,
                inventory: actor.inventory,
                cursor: resident.cursor.cursor(),
                table: &table,
                wire,
                limits: declaration.inventory_limits,
                gameplay: declaration.gameplay_limits,
            })
            .map_err(peer_error)?
        } else {
            SharedPeerProtocol::new_declared(
                projection,
                generation,
                declaration.entity_id,
                actor.inventory,
                resident.cursor.cursor(),
                declaration.inventory_limits,
                declaration.gameplay_limits,
            )
            .map_err(peer_error)?
        };
        let association = self
            .prepare_association(declaration.player, declaration.entity_id)
            .map_err(SharedOperationError::Association)?
            .commit()
            .map_err(SharedOperationError::Association)?;
        self.players[index].peer = Some(peer);
        self.players[index].tracking = tracking;
        self.players[index].mining_policy = declaration.mining_policy;
        Ok(SharedResidentPermit {
            owner: issuer.owner,
            association,
        })
    }
    pub(super) fn validate_permit(
        &self,
        permit: &SharedResidentPermit,
    ) -> Result<(), SharedOperationError> {
        if permit.owner != self.bindings.owner_identity() {
            return Err(SharedOperationError::WrongOwner);
        }
        self.check_association(&permit.association)
            .map_err(SharedOperationError::Association)?;
        let peer = self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .and_then(|p| p.peer.as_ref())
            .ok_or(SharedOperationError::UnknownResident)?;
        if peer.generation() != permit.association.generation()
            || !peer.matches_profile(&self.profile)
        {
            return Err(SharedOperationError::Stale);
        }
        Ok(())
    }
    fn validate_tracker(&self, permit: &SharedResidentPermit) -> Result<(), SharedOperationError> {
        let resident = self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        let policy = resident
            .mining_policy
            .ok_or(SharedOperationError::TrackingUnavailable)?;
        if !policy_matches(policy, &self.profile) {
            return Err(SharedOperationError::MiningPolicyMismatch);
        }
        let expected = policy
            .initial_progress()
            .map_err(SharedOperationError::MiningPolicy)?;
        match resident.tracking.as_ref() {
            Some(crate::action_tracking::ActionTracking::Resource(actual))
                if actual.profile() == expected.profile()
                    && actual.timing() == expected.timing() =>
            {
                Ok(())
            }
            Some(_) => Err(SharedOperationError::TrackerMismatch),
            None => Err(SharedOperationError::TrackingUnavailable),
        }
    }
    /// Reserve a single owner-held loading capture. Dropping the value does not
    /// clear its reservation; only an explicit checked rollback may do so.
    pub fn capture_loading(
        &mut self,
        permit: &SharedResidentPermit,
    ) -> Result<SharedLoadingCapture, SharedOperationError> {
        self.validate_permit(permit)?;
        let index = self
            .players
            .iter()
            .position(|p| p.identity == permit.association.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        let resident = &self.players[index];
        // The current peer constructor emits a player-menu initial batch only.
        // Retained table recovery needs its own actual ordered publication.
        if self.table_owner == Some(permit.association.player().0) {
            return Err(SharedOperationError::Mapping);
        }
        if resident.native_output.is_some() || resident.loading_reservation.is_some() {
            return Err(SharedOperationError::Busy);
        }
        let peer = resident
            .peer
            .as_ref()
            .ok_or(SharedOperationError::UnknownResident)?;
        if !peer.initial_loading_pending() {
            return Err(SharedOperationError::Stale);
        }
        let actor = self
            .actors
            .view(resident.actor)
            .map_err(SharedOperationError::Actor)?;
        let position = actor.position;
        let actor_revision = actor.revision;
        let entity_id = peer.player_entity();
        let initial_packets = peer
            .initial_loading_packets()
            .ok_or(SharedOperationError::Stale)?;
        let exact_motion = resident.motion;
        let cursor = resident.cursor.cursor();
        let cursor_revision = resident.cursor.revision();
        let (world, motion) = self.loading_projection(permit)?;
        let issuance = self
            .loading_epoch
            .checked_add(1)
            .ok_or(SharedOperationError::CounterOverflow)?;
        let capture = SharedLoadingCapture {
            world,
            motion,
            position,
            entity_id,
            owner: self.bindings.owner_identity(),
            player: permit.association.player(),
            association_generation: permit.association.generation(),
            root_generation: self.bundle.generation(),
            world_revision: self.world.revision(),
            actor_revision,
            issuance,
            spent: false,
            exact_motion,
            cursor,
            cursor_revision,
            initial_packets,
        };
        self.loading_epoch = issuance;
        self.players[index].loading_reservation = Some(issuance);
        Ok(capture)
    }
    /// Structural comparison only: this does not qualify Minecraft wire IDs.
    pub fn validate_loading_bindings(
        &self,
        permit: &SharedResidentPermit,
        capture: &SharedLoadingCapture,
        bindings: &crate::survival_projection::FiniteSurvivalBindings,
    ) -> Result<(), SharedOperationError> {
        self.validate_loading(permit, capture)?;
        let resident = self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        let peer = resident
            .peer
            .as_ref()
            .ok_or(SharedOperationError::UnknownResident)?;
        let profile = bindings.profile();
        let items = profile.items();
        if [
            items.log.0,
            items.planks.0,
            items.stick.0,
            items.table.0,
            items.cobblestone.0,
            items.wooden_pickaxe.0,
            items.stone_pickaxe.0,
        ] != self.profile.items
            || profile.states() != self.profile.states
            || [
                profile.rules().wooden_durability(),
                profile.rules().stone_durability(),
            ] != self.profile.tool_durability
            || profile.stack_limit() != self.profile.stack_limit
            || !profile.protected_solids().into_iter().flatten().eq(self
                .profile
                .protected
                .iter()
                .copied())
            || bindings.wire_items() != peer.loading_wire_items()
        {
            return Err(SharedOperationError::Mapping);
        }
        Ok(())
    }
    /// Read-only stale check, not a transfer or permission to send. A real
    /// consuming bridge must perform this check and transfer under one borrow.
    pub fn validate_loading(
        &self,
        permit: &SharedResidentPermit,
        capture: &SharedLoadingCapture,
    ) -> Result<(), SharedOperationError> {
        self.validate_permit(permit)?;
        let resident = self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        let peer = resident
            .peer
            .as_ref()
            .ok_or(SharedOperationError::UnknownResident)?;
        let actor = self
            .actors
            .view(resident.actor)
            .map_err(SharedOperationError::Actor)?;
        if self.table_owner == Some(permit.association.player().0) {
            return Err(SharedOperationError::Stale);
        }
        if capture.spent
            || capture.owner != self.bindings.owner_identity()
            || capture.player != permit.association.player()
            || capture.association_generation != permit.association.generation()
            || capture.root_generation != self.bundle.generation()
            || resident.loading_reservation != Some(capture.issuance)
            || capture.world_revision != self.world.revision()
            || capture.actor_revision != actor.revision
            || capture.entity_id != peer.player_entity()
            || resident.motion != capture.exact_motion
            || resident.cursor.cursor() != capture.cursor
            || resident.cursor.revision() != capture.cursor_revision
            || actor.position != capture.position
            || resident.native_output.is_some()
            || !peer.initial_loading_packets().is_some_and(|actual| {
                actual.len() == capture.initial_packets.len()
                    && actual
                        .as_slice()
                        .iter()
                        .zip(capture.initial_packets.as_slice())
                        .all(|(left, right)| {
                            left.id() == right.id() && left.as_bytes() == right.as_bytes()
                        })
            })
        {
            return Err(SharedOperationError::Stale);
        }
        Ok(())
    }
    /// Cancel the exact unpublished reservation, including after data became
    /// stale. A refusal retains the caller's original capture.
    pub fn rollback_loading(
        &mut self,
        permit: &SharedResidentPermit,
        custody: &mut Option<SharedLoadingCapture>,
    ) -> Result<(), SharedOperationError> {
        self.validate_permit(permit)?;
        let capture = custody.as_ref().ok_or(SharedOperationError::Stale)?;
        let index = self
            .players
            .iter()
            .position(|p| p.identity == permit.association.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        if capture.spent
            || capture.owner != self.bindings.owner_identity()
            || capture.player != permit.association.player()
            || capture.association_generation != permit.association.generation()
            || capture.root_generation != self.bundle.generation()
            || self.players[index].loading_reservation != Some(capture.issuance)
        {
            return Err(SharedOperationError::Stale);
        }
        self.players[index].loading_reservation = None;
        drop(custody.take());
        Ok(())
    }

    /// Loading reads do not require a fabricated Ready value.
    /// Capture this resident's world and retained motion from one validated
    /// owner snapshot. This is model data, not authentication or a loading
    /// packet, and does not settle any outstanding native output.
    pub fn loading_projection(
        &self,
        permit: &SharedResidentPermit,
    ) -> Result<
        (
            ChunkSnapshot,
            Option<ironleaf_sim::player_motion::MotionSnapshot>,
        ),
        SharedOperationError,
    > {
        self.validate_permit(permit)?;
        let resident = self
            .players
            .iter()
            .find(|player| player.identity == permit.association.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        let slot = u32::try_from(resident.actor.slot())
            .map_err(|_| SharedOperationError::Motion(SharedMotionReadError::UnknownPlayer))?;
        let snapshot = self.snapshot().map_err(SharedOperationError::Snapshot)?;
        let motion = crate::motion_checkpoint::retained_motion(
            &snapshot.playable,
            checkpoint_limits().playable,
            slot,
        )
        .map_err(|error| SharedOperationError::Motion(SharedMotionReadError::Motion(error)))?;
        Ok((snapshot.playable.world, motion))
    }

    pub fn loading_world(
        &self,
        permit: &SharedResidentPermit,
    ) -> Result<ChunkSnapshot, SharedOperationError> {
        self.validate_permit(permit)?;
        Ok(self
            .snapshot()
            .map_err(SharedOperationError::Snapshot)?
            .playable
            .world)
    }
    pub fn loading_motion(
        &self,
        permit: &SharedResidentPermit,
    ) -> Result<Option<ironleaf_sim::player_motion::MotionSnapshot>, SharedOperationError> {
        self.validate_permit(permit)?;
        self.retained_player_motion(permit.association.player())
            .map_err(SharedOperationError::Motion)
    }
    /// Host must check actual live Loaded state synchronously before dispatch.
    pub fn apply_inventory(
        &mut self,
        permit: &mut SharedResidentPermit,
        request: &InventoryRequest,
    ) -> Result<SharedOperationResult, SharedOperationError> {
        self.validate_permit(permit)?;
        if self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .is_some_and(|p| p.loading_reservation.is_some())
        {
            return Err(SharedOperationError::Busy);
        }
        let peer = self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .and_then(|p| p.peer.as_ref())
            .ok_or(SharedOperationError::UnknownResident)?;
        if peer.recovery_blocked().map_err(peer_error)? {
            return Err(SharedOperationError::Busy);
        }
        self.validate_tracker(permit)?;
        let transition = self
            .apply_shared_peer_click(
                permit.association.player(),
                permit.association.token(),
                permit.association.generation(),
                request,
            )
            .map_err(transaction_error)?;
        let outcome = match transition.outcome {
            SharedPeerOutcome::Applied => SharedOperationOutcome::Applied,
            SharedPeerOutcome::DragCollected(count) => SharedOperationOutcome::DragCollected(count),
            SharedPeerOutcome::Refused(error) => SharedOperationOutcome::Refused(refusal(error)?),
        };
        Ok(SharedOperationResult {
            outcome,
            inventory: transition.inventory,
        })
    }
    pub fn close_inventory(
        &mut self,
        permit: &mut SharedResidentPermit,
    ) -> Result<SharedInventoryIntent, SharedOperationError> {
        self.validate_permit(permit)?;
        if self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .is_some_and(|p| p.loading_reservation.is_some())
        {
            return Err(SharedOperationError::Busy);
        }
        let peer = self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .and_then(|p| p.peer.as_ref())
            .ok_or(SharedOperationError::UnknownResident)?;
        if peer.recovery_blocked().map_err(peer_error)? {
            return Err(SharedOperationError::Busy);
        }
        self.validate_tracker(permit)?;
        self.apply_shared_peer_close(
            permit.association.player(),
            permit.association.token(),
            permit.association.generation(),
        )
        .map_err(transaction_error)
    }
    /// Authenticate/Loaded checks remain the host's responsibility. Decoding
    /// is bound to this peer's actual Recovery container. Initial loading and
    /// native output remain held pending the full shared transport path.
    pub fn apply_recovery_payload(
        &mut self,
        permit: &mut SharedResidentPermit,
        payload: &[u8],
    ) -> Result<SharedOperationResult, SharedOperationError> {
        self.validate_permit(permit)?;
        let peer = self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .and_then(|p| p.peer.as_ref())
            .ok_or(SharedOperationError::UnknownResident)?;
        let request = peer.decode_recovery_click(payload).map_err(peer_error)?;
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(SharedOperationError::Frozen);
        }
        self.validate_tracker(permit)?;
        let player = permit.association.player();
        if self.table_owner != Some(player.0) {
            return Err(SharedOperationError::Mapping);
        }
        let handle = self
            .bindings
            .resolve(permit.association.token(), &self.actors)
            .map_err(SharedOperationError::Binding)?;
        if self.bindings.lookup(player) != Some(permit.association.token()) {
            return Err(SharedOperationError::Mapping);
        }
        let actor = self
            .actors
            .view(handle)
            .map_err(SharedOperationError::Actor)?;
        let actor_revision = actor.revision;
        // This bounded clone is only a preview; OOM may abort before mutation.
        let before_inventory = actor.inventory.clone();
        let mut before_table = [None; 9];
        for (index, stack) in self.table.iter().copied().enumerate() {
            before_table[index] = stack
                .map(restore_stack)
                .transpose()
                .map_err(|_| SharedOperationError::Mapping)?;
        }
        let slot = match request.slot {
            1..=9 => Some(41 + (request.slot - 1) as usize),
            10..=36 => Some((request.slot - 1) as usize),
            37..=45 => Some((request.slot - 37) as usize),
            _ => None,
        };
        let action = if request.mode == 5 {
            Err(SharedPeerRefusal::UnsupportedMode)
        } else if let Some(slot) = slot {
            match (request.mode, request.button) {
                (0, 0) => Ok(InventoryAction::Click {
                    slot,
                    button: ClickButton::Left,
                }),
                (0, 1) => Ok(InventoryAction::Click {
                    slot,
                    button: ClickButton::Right,
                }),
                (1, 0 | 1) => Ok(InventoryAction::QuickMove { slot }),
                (2, button @ 0..=8) => Ok(InventoryAction::SwapHotbar {
                    slot,
                    hotbar: button as usize,
                }),
                (6, 0) => Ok(InventoryAction::CollectToCursor {
                    slot,
                    direction: CollectionDirection::Forward,
                }),
                (6, 1) => Ok(InventoryAction::CollectToCursor {
                    slot,
                    direction: CollectionDirection::Reverse,
                }),
                _ => Err(SharedPeerRefusal::UnsupportedMode),
            }
        } else {
            Err(SharedPeerRefusal::UnsupportedSlot)
        };
        let tick = self.ground.tick();
        let resident = self
            .players
            .iter_mut()
            .find(|p| p.identity == player)
            .ok_or(SharedOperationError::UnknownResident)?;
        if resident.actor != handle || resident.motion.revision != actor_revision {
            return Err(SharedOperationError::Stale);
        }
        if resident.loading_reservation.is_some() || resident.native_output.is_some() {
            return Err(SharedOperationError::Busy);
        }
        let before_cursor = resident.cursor.cursor();
        let preflight = resident
            .peer
            .as_ref()
            .ok_or(SharedOperationError::UnknownResident)?
            .preflight(permit.association.generation(), &request);
        if let Err(error) = preflight {
            if error.permits_resync() {
                resident
                    .peer
                    .as_mut()
                    .ok_or(SharedOperationError::UnknownResident)?
                    .prepare_recovery_resync(
                        permit.association.generation(),
                        &before_inventory,
                        before_cursor,
                        &before_table,
                    )
                    .map_err(peer_error)?
                    .commit();
                return Ok(SharedOperationResult {
                    outcome: SharedOperationOutcome::Refused(refusal(error)?),
                    inventory: None,
                });
            }
            return Err(peer_error(error));
        }
        let action = if request.mode == 5 {
            let step = resident
                .peer
                .as_mut()
                .ok_or(SharedOperationError::UnknownResident)?
                .recovery_drag_step(crate::peer_inventory::RecoveryDragInput {
                    request: &request,
                    inventory: &before_inventory,
                    cursor: before_cursor,
                    table: &before_table,
                    actor_revision,
                    menu_revision: resident.cursor.revision(),
                    tick,
                });
            match step {
                Ok(SharedDragStep::Collected(count)) => {
                    return Ok(SharedOperationResult {
                        outcome: SharedOperationOutcome::DragCollected(count),
                        inventory: None,
                    });
                }
                Ok(SharedDragStep::Finish(action)) => action,
                Err(error) if error.permits_resync() => {
                    resident
                        .peer
                        .as_mut()
                        .ok_or(SharedOperationError::UnknownResident)?
                        .prepare_recovery_resync(
                            permit.association.generation(),
                            &before_inventory,
                            before_cursor,
                            &before_table,
                        )
                        .map_err(peer_error)?
                        .commit();
                    return Ok(SharedOperationResult {
                        outcome: SharedOperationOutcome::Refused(refusal(error)?),
                        inventory: None,
                    });
                }
                Err(error) => return Err(peer_error(error)),
            }
        } else {
            match action {
                Ok(action) => action,
                Err(reason) => {
                    resident
                        .peer
                        .as_mut()
                        .ok_or(SharedOperationError::UnknownResident)?
                        .prepare_recovery_resync(
                            permit.association.generation(),
                            &before_inventory,
                            before_cursor,
                            &before_table,
                        )
                        .map_err(peer_error)?
                        .commit();
                    return Ok(SharedOperationResult {
                        outcome: SharedOperationOutcome::Refused(reason),
                        inventory: None,
                    });
                }
            }
        };
        let candidate = match crate::shared_recovery_projection::stage_recovery_inventory(
            &before_inventory,
            &resident.cursor,
            &before_table,
            action,
        ) {
            Ok(candidate) => candidate,
            Err(error) if recovery_client_refusal(&error) => {
                resident
                    .peer
                    .as_mut()
                    .ok_or(SharedOperationError::UnknownResident)?
                    .prepare_recovery_resync(
                        permit.association.generation(),
                        &before_inventory,
                        before_cursor,
                        &before_table,
                    )
                    .map_err(peer_error)?
                    .commit();
                let reason = if matches!(
                    error,
                    crate::shared_recovery_projection::RecoveryInventoryError::Withdrawal
                ) {
                    SharedPeerRefusal::RecoveryPolicy
                } else {
                    SharedPeerRefusal::UnsupportedMode
                };
                return Ok(SharedOperationResult {
                    outcome: SharedOperationOutcome::Refused(reason),
                    inventory: None,
                });
            }
            Err(error) => return Err(recovery_error(error)),
        };
        let after_table = candidate.table;
        let stored_table = after_table.map(|value| value.map(stored_stack));
        let menu_revision = resident.cursor.revision();
        let model = self
            .actors
            .prepare_replacement(
                handle,
                actor_revision,
                &mut resident.cursor,
                menu_revision,
                candidate.player,
                candidate.session,
                PLAYER_SLOTS,
            )
            .map_err(SharedOperationError::Inventory)?;
        let peer = resident
            .peer
            .as_mut()
            .ok_or(SharedOperationError::UnknownResident)?;
        let report = model.report();
        let intent = SharedInventoryIntent {
            player,
            slots: std::array::from_fn(|i| model.inventory().slots()[i]),
            cursor: model.cursor(),
            actor_revision: report.revision,
            menu_revision: report.menu_revision,
        };
        let error = match peer.prepare_recovery_publication(
            crate::peer_inventory::RecoveryPublicationInputs {
                generation: permit.association.generation(),
                request: &request,
                action,
                before_inventory: &before_inventory,
                before_cursor,
                before_table: &before_table,
                after_inventory: model.inventory(),
                after_cursor: model.cursor(),
                after_table: &after_table,
            },
        ) {
            Ok(output) => {
                model.commit();
                self.table = stored_table;
                resident.motion.revision = report.revision;
                output.commit();
                return Ok(SharedOperationResult {
                    outcome: SharedOperationOutcome::Applied,
                    inventory: Some(intent),
                });
            }
            Err(error) => error,
        };
        drop(model);
        if error.permits_resync() {
            peer.prepare_recovery_resync(
                permit.association.generation(),
                &before_inventory,
                before_cursor,
                &before_table,
            )
            .map_err(peer_error)?
            .commit();
            Ok(SharedOperationResult {
                outcome: SharedOperationOutcome::Refused(refusal(error)?),
                inventory: None,
            })
        } else {
            Err(peer_error(error))
        }
    }
    pub fn close_recovery_payload(
        &mut self,
        permit: &mut SharedResidentPermit,
        payload: &[u8],
    ) -> Result<SharedOperationResult, SharedOperationError> {
        self.validate_permit(permit)?;
        let peer = self
            .players
            .iter()
            .find(|p| p.identity == permit.association.player())
            .and_then(|p| p.peer.as_ref())
            .ok_or(SharedOperationError::UnknownResident)?;
        peer.check_recovery_close(payload).map_err(peer_error)?;
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(SharedOperationError::Frozen);
        }
        self.validate_tracker(permit)?;
        let player = permit.association.player();
        if self.table_owner != Some(player.0) {
            return Err(SharedOperationError::Mapping);
        }
        let handle = self
            .bindings
            .resolve(permit.association.token(), &self.actors)
            .map_err(SharedOperationError::Binding)?;
        if self.bindings.lookup(player) != Some(permit.association.token()) {
            return Err(SharedOperationError::Mapping);
        }
        let actor = self
            .actors
            .view(handle)
            .map_err(SharedOperationError::Actor)?;
        let actor_revision = actor.revision;
        let before_inventory = actor.inventory.clone();
        let mut before_table = [None; 9];
        for (index, stack) in self.table.iter().copied().enumerate() {
            before_table[index] = stack
                .map(restore_stack)
                .transpose()
                .map_err(|_| SharedOperationError::Mapping)?;
        }
        let resident = self
            .players
            .iter_mut()
            .find(|p| p.identity == player)
            .ok_or(SharedOperationError::UnknownResident)?;
        if resident.actor != handle || resident.motion.revision != actor_revision {
            return Err(SharedOperationError::Stale);
        }
        if resident.loading_reservation.is_some() || resident.native_output.is_some() {
            return Err(SharedOperationError::Busy);
        }
        // Original recovery close defers and republishes while retained cells remain.
        if before_table.iter().any(Option::is_some) {
            let peer = resident
                .peer
                .as_mut()
                .ok_or(SharedOperationError::UnknownResident)?;
            peer.prepare_recovery_resync(
                permit.association.generation(),
                &before_inventory,
                resident.cursor.cursor(),
                &before_table,
            )
            .map_err(peer_error)?
            .commit();
            return Ok(SharedOperationResult {
                outcome: SharedOperationOutcome::Refused(SharedPeerRefusal::DeferredClose),
                inventory: None,
            });
        }
        let candidate = crate::shared_recovery_projection::stage_recovery_inventory(
            &before_inventory,
            &resident.cursor,
            &[None; 9],
            InventoryAction::Close,
        )
        .map_err(recovery_error)?;
        let menu_revision = resident.cursor.revision();
        let model = self
            .actors
            .prepare_replacement(
                handle,
                actor_revision,
                &mut resident.cursor,
                menu_revision,
                candidate.player,
                candidate.session,
                PLAYER_SLOTS,
            )
            .map_err(SharedOperationError::Inventory)?;
        let peer = resident
            .peer
            .as_mut()
            .ok_or(SharedOperationError::UnknownResident)?;
        let output = peer
            .prepare_recovery_close(
                permit.association.generation(),
                model.inventory(),
                model.cursor(),
            )
            .map_err(peer_error)?;
        let report = model.report();
        let intent = SharedInventoryIntent {
            player,
            slots: std::array::from_fn(|i| model.inventory().slots()[i]),
            cursor: model.cursor(),
            actor_revision: report.revision,
            menu_revision: report.menu_revision,
        };
        model.commit();
        self.table_owner = None;
        resident.motion.revision = report.revision;
        output.commit();
        Ok(SharedOperationResult {
            outcome: SharedOperationOutcome::Applied,
            inventory: Some(intent),
        })
    }
    /// Internal model test seam. No native drainer bridge is admitted yet, so
    /// this cannot be used as proof that bytes were written or delivered.
    #[cfg(all(test, unix, feature = "shared-snapshot-renderer"))]
    pub(crate) fn pop_output(
        &mut self,
        permit: &mut SharedResidentPermit,
    ) -> Result<Option<crate::peer_inventory::EncodedPacket>, SharedOperationError> {
        self.validate_permit(permit)?;
        let resident = self
            .players
            .iter_mut()
            .find(|p| p.identity == permit.association.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        let peer = resident
            .peer
            .as_mut()
            .ok_or(SharedOperationError::UnknownResident)?;
        if peer.generation() != permit.association.generation() {
            return Err(SharedOperationError::Stale);
        }
        Ok(peer.pop())
    }
}
