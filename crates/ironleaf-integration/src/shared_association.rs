//! Owner-local association staging only. This module is not authentication,
//! configuration readiness, a connection issuer or a release proof.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProfileStamp {
    binding: [u8; 16],
    items: [u32; 7],
    states: [ironleaf_model::BlockState; 6],
    tool_durability: [u32; 2],
    stack_limit: u32,
    protected: [Option<ironleaf_model::BlockState>; 8],
}
impl ProfileStamp {
    fn capture(profile: &SurvivalProfile) -> Result<Self, AssociationError> {
        if profile.protected.len() > 8 {
            return Err(AssociationError::ResidentUnavailable);
        }
        let mut protected = [None; 8];
        for (slot, state) in protected.iter_mut().zip(profile.protected.iter().copied()) {
            *slot = Some(state);
        }
        Ok(Self {
            binding: profile.binding,
            items: profile.items,
            states: profile.states,
            tool_durability: profile.tool_durability,
            stack_limit: profile.stack_limit,
            protected,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AssociationRecord {
    token: BindingToken,
    actor: ActorHandle,
    world_id: [u8; 16],
    root_generation: u64,
    profile: ProfileStamp,
    association_generation: u64,
    subscriber_generation: u64,
    entity_id: i32,
}

#[derive(Debug)]
pub enum AssociationError {
    Frozen,
    UnknownResident,
    AlreadyAssociated,
    ResidentUnavailable,
    EntityIdentity,
    GenerationExhausted,
    Stale,
    Binding(BindingError),
}

/// This is an owner-local association, not a session or authentication proof.
/// It is non-copyable and must stay in the private authenticated host composite.
#[must_use = "retain association custody until a checked unpublished rollback or real release"]
pub(crate) struct AssociationHandle {
    player: HostPlayerKey,
    record: AssociationRecord,
}
impl AssociationHandle {
    pub(super) fn player(&self) -> HostPlayerKey {
        self.player
    }
    pub(super) fn token(&self) -> BindingToken {
        self.record.token
    }
    pub(super) fn generation(&self) -> u64 {
        self.record.association_generation
    }
}
#[cfg(all(test, unix))]
impl AssociationHandle {
    pub(super) fn duplicate_for_stale_test(&self) -> Self {
        Self {
            player: self.player,
            record: self.record,
        }
    }
}

/// One exclusive owner borrow. Preparing and dropping it changes no owner state.
#[must_use = "commit the pending association or drop it without changes"]
pub(crate) struct PendingAssociation<'a> {
    owner: &'a mut SharedAlphaOwner,
    player: HostPlayerKey,
    index: usize,
    actor: ActorHandle,
    world_id: [u8; 16],
    root_generation: u64,
    profile: ProfileStamp,
    association_generation: u64,
    subscriber_generation: u64,
    entity_id: i32,
    held_v2: bool,
}

impl SharedAlphaOwner {
    /// Reserve an association for an existing resident. The caller is solely
    /// responsible for actual authentication, allowlisting and a server-issued
    /// entity identity. This bounded local check covers resident and retained
    /// ground identities only; no general entity registry is admitted here.
    pub(crate) fn prepare_association(
        &mut self,
        player: HostPlayerKey,
        entity_id: i32,
    ) -> Result<PendingAssociation<'_>, AssociationError> {
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(AssociationError::Frozen);
        }
        self.prepare_association_inner(player, entity_id, false)
    }

    /// Structural V2 only; this does not verify a native connection or Ready.
    pub(super) fn prepare_v2_association(
        &mut self,
        issuer: &shared_model_api::SharedV2LoadingIssuer,
        player: HostPlayerKey,
        entity_id: i32,
    ) -> Result<PendingAssociation<'_>, AssociationError> {
        if issuer.owner != self.bindings.owner_identity() {
            return Err(AssociationError::Stale);
        }
        self.check_v2_association_state(player)?;
        if self.v2_cutover_hold.is_some() {
            return Err(AssociationError::ResidentUnavailable);
        }
        self.prepare_association_inner(player, entity_id, true)
    }

    pub(super) fn check_v2_association_state(
        &self,
        player: HostPlayerKey,
    ) -> Result<(), AssociationError> {
        if !matches!(
            self.mode,
            OwnerMode::V2AdvancementHeld | OwnerMode::V2Operational
        ) {
            return Err(AssociationError::Frozen);
        }
        if self.players.iter().any(|resident| {
            resident.native_output.is_some() || resident.loading_reservation.is_some()
        }) {
            return Err(AssociationError::ResidentUnavailable);
        }
        self.read_v2_motion_stamp(player)
            .map_err(|_| AssociationError::Stale)?;
        let SharedOwnerBundle::V2(bundle) = &self.bundle else {
            return Err(AssociationError::Frozen);
        };
        let committed = self
            .committed_epoch()
            .map_err(|_| AssociationError::Stale)?;
        let snapshot = self.snapshot().map_err(|_| AssociationError::Stale)?;
        self.validate_committed_epoch(&committed)
            .map_err(|_| AssociationError::Stale)?;
        // A clean owner must still reproduce its exact retained baseline.
        // A dirty owner is accepted only through its actual committed tuple
        // and the complete ledger-validated snapshot above, never by dropping
        // baseline equality without a replacement provenance check.
        if !committed.is_dirty() && snapshot != bundle.record().record {
            return Err(AssociationError::Stale);
        }
        bundle
            .observe_current()
            .map_err(|_| AssociationError::Stale)?;
        Ok(())
    }

    fn prepare_association_inner(
        &mut self,
        player: HostPlayerKey,
        entity_id: i32,
        held_v2: bool,
    ) -> Result<PendingAssociation<'_>, AssociationError> {
        let index = self
            .players
            .iter()
            .position(|p| p.identity == player)
            .ok_or(AssociationError::UnknownResident)?;
        let resident = &self.players[index];
        if resident.association.is_some() || self.bindings.lookup(player).is_some() {
            return Err(AssociationError::AlreadyAssociated);
        }
        if resident.peer.is_some()
            || resident.tracking.is_some()
            || resident.mining_policy.is_some()
            || resident.native_output.is_some()
            || resident.loading_reservation.is_some()
        {
            return Err(AssociationError::ResidentUnavailable);
        }
        let actor = self
            .actors
            .view(resident.actor)
            .map_err(|e| AssociationError::Binding(BindingError::Actor(e)))?;
        if resident.motion.revision != actor.revision {
            return Err(AssociationError::ResidentUnavailable);
        }
        // The existing controlled item projection reserves IDs above 16 for
        // retained/current and future ground items. This bounded reservation is
        // not a qualified native registry or a general entity allocator.
        if !(1..=16).contains(&entity_id)
            || self.players.iter().any(|p| {
                p.association
                    .as_ref()
                    .is_some_and(|a| a.entity_id == entity_id)
                    || p.peer
                        .as_ref()
                        .is_some_and(|peer| peer.player_entity() == entity_id)
            })
        {
            return Err(AssociationError::EntityIdentity);
        }
        // Original stationary-item projection uses id + 16. Unknown/overflowing
        // retained identities fail closed; this is not a complete entity registry.
        for item in self.ground.items() {
            let projected = i32::try_from(item.id)
                .ok()
                .and_then(|id| id.checked_add(16))
                .ok_or(AssociationError::EntityIdentity)?;
            if projected == entity_id {
                return Err(AssociationError::EntityIdentity);
            }
        }
        let association_generation = self
            .association_generation
            .checked_add(1)
            .ok_or(AssociationError::GenerationExhausted)?;
        let subscriber_generation = self
            .subscriber_generation
            .checked_add(1)
            .ok_or(AssociationError::GenerationExhausted)?;
        let actor = resident.actor;
        let world_id = self.bundle.record().playable.world_id;
        let root_generation = self.bundle.generation();
        let profile = ProfileStamp::capture(&self.profile)?;
        Ok(PendingAssociation {
            owner: self,
            player,
            index,
            actor,
            world_id,
            root_generation,
            profile,
            association_generation,
            subscriber_generation,
            entity_id,
            held_v2,
        })
    }

    /// Checks association lineage only. This does not check a live connection.
    pub(crate) fn check_association(
        &self,
        handle: &AssociationHandle,
    ) -> Result<(), AssociationError> {
        if self.is_frozen() || self.unresolved.is_some() {
            return Err(AssociationError::Frozen);
        }
        self.check_association_lineage(handle)
    }

    pub(super) fn check_association_lineage(
        &self,
        handle: &AssociationHandle,
    ) -> Result<(), AssociationError> {
        let resident = self
            .players
            .iter()
            .find(|p| p.identity == handle.player)
            .ok_or(AssociationError::Stale)?;
        if resident.association != Some(handle.record)
            || resident.actor != handle.record.actor
            || self.bundle.record().playable.world_id != handle.record.world_id
            || self.bundle.generation() != handle.record.root_generation
            || ProfileStamp::capture(&self.profile).map_err(|_| AssociationError::Stale)?
                != handle.record.profile
            || self.bindings.lookup(handle.player) != Some(handle.record.token)
            || self
                .bindings
                .resolve(handle.record.token, &self.actors)
                .map_err(AssociationError::Binding)?
                != resident.actor
        {
            return Err(AssociationError::Stale);
        }
        Ok(())
    }

    /// Roll back only an association that has not acquired a peer or tracking
    /// custody. This is not connection closure, output settlement or retirement.
    /// On failure the caller's option retains the same handle unchanged.
    #[cfg(all(test, unix))]
    pub(crate) fn rollback_unpublished(
        &mut self,
        custody: &mut Option<AssociationHandle>,
    ) -> Result<(), AssociationError> {
        let handle = custody.as_ref().ok_or(AssociationError::Stale)?;
        self.check_association(handle)?;
        self.rollback_validated(custody, false)
    }

    /// Roll back only the actual unpublished V2 association. No connection
    /// closure, output settlement, or authentication follows from this.
    #[cfg(all(test, unix))]
    pub(super) fn rollback_v2_unpublished(
        &mut self,
        issuer: &shared_model_api::SharedV2LoadingIssuer,
        custody: &mut Option<AssociationHandle>,
    ) -> Result<(), AssociationError> {
        if issuer.owner != self.bindings.owner_identity() {
            return Err(AssociationError::Stale);
        }
        let handle = custody.as_ref().ok_or(AssociationError::Stale)?;
        self.check_v2_association_state(handle.player)?;
        self.check_association_lineage(handle)?;
        self.rollback_validated(custody, false)
    }

    pub(super) fn rollback_v2_loading_unpublished(
        &mut self,
        issuer: &shared_model_api::SharedV2LoadingIssuer,
        custody: &mut Option<AssociationHandle>,
    ) -> Result<(), AssociationError> {
        if issuer.owner != self.bindings.owner_identity() {
            return Err(AssociationError::Stale);
        }
        let handle = custody.as_ref().ok_or(AssociationError::Stale)?;
        self.check_v2_association_state(handle.player)?;
        self.check_association_lineage(handle)?;
        if self.v2_cutover_hold.is_some() {
            return Err(AssociationError::ResidentUnavailable);
        }
        self.rollback_validated(custody, true)
    }

    fn rollback_validated(
        &mut self,
        custody: &mut Option<AssociationHandle>,
        loading_peer: bool,
    ) -> Result<(), AssociationError> {
        let handle = custody.as_ref().ok_or(AssociationError::Stale)?;
        let index = self
            .players
            .iter()
            .position(|p| p.identity == handle.player)
            .ok_or(AssociationError::Stale)?;
        let peer_ok = if loading_peer {
            self.players[index]
                .peer
                .as_ref()
                .is_some_and(|peer| peer.initial_loading_pending())
        } else {
            self.players[index].peer.is_none()
        };
        if !peer_ok
            || self.players[index].tracking.is_some()
            || self.players[index].mining_policy.is_some()
        {
            return Err(AssociationError::ResidentUnavailable);
        }
        let next_subscriber_generation = self
            .subscriber_generation
            .checked_add(1)
            .ok_or(AssociationError::GenerationExhausted)?;
        self.bindings
            .revoke(handle.record.token)
            .map_err(AssociationError::Binding)?;
        self.players[index].association = None;
        if loading_peer {
            self.players[index].peer = None;
        }
        self.subscriber_generation = next_subscriber_generation;
        let _ = custody.take();
        Ok(())
    }
}

impl PendingAssociation<'_> {
    /// Commit only the local association. No authentication or readiness follows.
    pub(crate) fn commit(self) -> Result<AssociationHandle, AssociationError> {
        if self.held_v2 {
            self.owner.check_v2_association_state(self.player)?;
        }
        let token = self
            .owner
            .bindings
            .grant(&self.owner.actors, self.player, self.actor)
            .map_err(AssociationError::Binding)?;
        let record = AssociationRecord {
            token,
            actor: self.actor,
            world_id: self.world_id,
            root_generation: self.root_generation,
            profile: self.profile,
            association_generation: self.association_generation,
            subscriber_generation: self.subscriber_generation,
            entity_id: self.entity_id,
        };
        self.owner.association_generation = self.association_generation;
        self.owner.subscriber_generation = self.subscriber_generation;
        self.owner.players[self.index].association = Some(record);
        Ok(AssociationHandle {
            player: self.player,
            record,
        })
    }
}
