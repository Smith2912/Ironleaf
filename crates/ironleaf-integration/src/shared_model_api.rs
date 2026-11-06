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
/// Opaque owner/resident association. Drop does not release a connection.
#[must_use]
pub struct SharedResidentPermit {
    owner: u64,
    association: shared_association::AssociationHandle,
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
    exact_motion: ironleaf_storage::playable::MotionEntry,
    cursor: Option<Stack>,
    cursor_revision: u64,
    initial_packets: [crate::peer_inventory::EncodedPacket; 2],
}
impl SharedLoadingCapture {
    pub fn world(&self) -> &ChunkSnapshot { &self.world }
    pub fn motion(&self) -> Option<ironleaf_sim::player_motion::MotionSnapshot> { self.motion }
    pub fn position(&self) -> ironleaf_model::BlockPos { self.position }
    pub fn entity_id(&self) -> i32 { self.entity_id }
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
}
impl SharedResidentDeclaration {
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
        }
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedPeerRefusal {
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
    Actor(crate::actors::ActorError),
    Projection(SharedProjectionError),
    Snapshot(SharedCheckpointError),
    Motion(SharedMotionReadError),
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
fn policy_matches(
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
        let peer = SharedPeerProtocol::new_declared(
            projection,
            generation,
            declaration.entity_id,
            actor.inventory,
            resident.cursor.cursor(),
            declaration.inventory_limits,
            declaration.gameplay_limits,
        )
        .map_err(peer_error)?;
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
    fn validate_permit(&self, permit: &SharedResidentPermit) -> Result<(), SharedOperationError> {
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
    pub fn capture_loading(&mut self, permit: &SharedResidentPermit) -> Result<SharedLoadingCapture, SharedOperationError> {
        self.validate_permit(permit)?;
        let index = self.players.iter().position(|p| p.identity == permit.association.player()).ok_or(SharedOperationError::UnknownResident)?;
        let resident = &self.players[index];
        if resident.native_output.is_some() || resident.loading_reservation.is_some() { return Err(SharedOperationError::Busy); }
        let peer = resident.peer.as_ref().ok_or(SharedOperationError::UnknownResident)?;
        if !peer.initial_loading_pending() { return Err(SharedOperationError::Stale); }
        let actor = self.actors.view(resident.actor).map_err(SharedOperationError::Actor)?;
        let position = actor.position;
        let actor_revision = actor.revision;
        let entity_id = peer.player_entity();
        let initial_packets = peer.initial_loading_packets().ok_or(SharedOperationError::Stale)?;
        let exact_motion = resident.motion;
        let cursor = resident.cursor.cursor();
        let cursor_revision = resident.cursor.revision();
        let (world, motion) = self.loading_projection(permit)?;
        let issuance = self.loading_epoch.checked_add(1).ok_or(SharedOperationError::CounterOverflow)?;
        let capture = SharedLoadingCapture { world, motion, position, entity_id,
            owner: self.bindings.owner_identity(), player: permit.association.player(),
            association_generation: permit.association.generation(), root_generation: self.bundle.generation(),
            world_revision: self.world.revision(), actor_revision, issuance, exact_motion, cursor, cursor_revision, initial_packets };
        self.loading_epoch = issuance;
        self.players[index].loading_reservation = Some(issuance);
        Ok(capture)
    }
    /// Read-only stale check, not a transfer or permission to send. A real
    /// consuming bridge must perform this check and transfer under one borrow.
    pub fn validate_loading(&self, permit: &SharedResidentPermit, capture: &SharedLoadingCapture) -> Result<(), SharedOperationError> {
        self.validate_permit(permit)?;
        let resident = self.players.iter().find(|p| p.identity == permit.association.player()).ok_or(SharedOperationError::UnknownResident)?;
        let peer = resident.peer.as_ref().ok_or(SharedOperationError::UnknownResident)?;
        let actor = self.actors.view(resident.actor).map_err(SharedOperationError::Actor)?;
        if capture.owner != self.bindings.owner_identity() || capture.player != permit.association.player()
            || capture.association_generation != permit.association.generation() || capture.root_generation != self.bundle.generation()
            || resident.loading_reservation != Some(capture.issuance)
            || capture.world_revision != self.world.revision() || capture.actor_revision != actor.revision
            || capture.entity_id != peer.player_entity() || resident.motion != capture.exact_motion
            || resident.cursor.cursor() != capture.cursor || resident.cursor.revision() != capture.cursor_revision
            || actor.position != capture.position || resident.native_output.is_some()
            || !peer.initial_loading_packets().is_some_and(|actual| actual.iter().zip(&capture.initial_packets)
                .all(|(left, right)| left.id() == right.id() && left.as_bytes() == right.as_bytes())) {
            return Err(SharedOperationError::Stale);
        }
        Ok(())
    }
    /// Cancel the exact unpublished reservation, including after data became
    /// stale. A refusal retains the caller's original capture.
    pub fn rollback_loading(&mut self, permit: &SharedResidentPermit, custody: &mut Option<SharedLoadingCapture>)
        -> Result<(), SharedOperationError> {
        self.validate_permit(permit)?;
        let capture = custody.as_ref().ok_or(SharedOperationError::Stale)?;
        let index = self.players.iter().position(|p| p.identity == permit.association.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        if capture.owner != self.bindings.owner_identity() || capture.player != permit.association.player()
            || capture.association_generation != permit.association.generation() || capture.root_generation != self.bundle.generation()
            || self.players[index].loading_reservation != Some(capture.issuance) {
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
        if self.players.iter().find(|p| p.identity == permit.association.player()).is_some_and(|p| p.loading_reservation.is_some()) { return Err(SharedOperationError::Busy); }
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
        if self.players.iter().find(|p| p.identity == permit.association.player()).is_some_and(|p| p.loading_reservation.is_some()) { return Err(SharedOperationError::Busy); }
        self.validate_tracker(permit)?;
        self.apply_shared_peer_close(
            permit.association.player(),
            permit.association.token(),
            permit.association.generation(),
        )
        .map_err(transaction_error)
    }
    /// Internal model test seam. No native drainer bridge is admitted yet, so
    /// this cannot be used as proof that bytes were written or delivered.
    #[cfg(test)]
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
