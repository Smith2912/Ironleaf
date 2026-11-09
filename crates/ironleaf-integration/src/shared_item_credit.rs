//! One model-produced item opportunity from an actual finalized group step.
//! The concrete compositor separately owns elapsed-time and native authority.
use super::*;

/// Non-clone, owner/root/tick/participant-bound credit. No raw constructor.
/// A resumed concrete group starts without one. Dropping an unspent credit is
/// not retirement evidence; C must separately validate its actual close path.
#[must_use = "retain earned credit until item commit or reviewed closed cancellation"]
pub struct SharedItemTickCredit {
    origin: SharedCommittedEpoch,
    minimum_epoch: u64,
    earned_tick: u64,
    participants: [Option<(HostPlayerKey, u64)>; MAX_PLAYERS],
}

impl SharedItemTickCredit {
    pub(super) fn earned_tick(&self) -> u64 {
        self.earned_tick
    }
    pub(super) fn allows_collector(&self, permit: &SharedResidentPermit) -> bool {
        self.participants
            .iter()
            .flatten()
            .any(|entry| *entry == (permit.player(), permit.generation()))
    }
}

impl SharedAlphaOwner {
    /// Publish the actual inventory after a refused predicted drop. This does
    /// not perform a drop, clear a correction, or settle an existing native
    /// output fence. The concrete terminal retains its obligation on Busy.
    pub fn resync_v2_item_inventory(
        &mut self,
        permit: &SharedResidentPermit,
    ) -> Result<(), SharedPlayError> {
        if self.mode != OwnerMode::V2Operational {
            return Err(SharedPlayError::Owner(SharedOperationError::Frozen));
        }
        self.validate_permit(permit)
            .map_err(SharedPlayError::Owner)?;
        let before = self
            .committed_epoch()
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Snapshot(error)))?;
        let next_epoch = before.epoch().checked_add(1).ok_or(SharedPlayError::Owner(
            SharedOperationError::CounterOverflow,
        ))?;
        let resident = self
            .players
            .iter_mut()
            .find(|p| p.identity == permit.player())
            .ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?;
        if !resident
            .v2_loading_permit
            .as_ref()
            .is_some_and(|p| p.is_operational())
            || resident.loading_reservation.is_some()
        {
            return Err(SharedPlayError::Owner(SharedOperationError::Stale));
        }
        let actor = self
            .actors
            .view(resident.actor)
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Actor(error)))?;
        let peer = resident.peer.as_mut().ok_or(SharedPlayError::Owner(
            SharedOperationError::UnknownResident,
        ))?;
        // A retained recovery menu has different wire ownership. Refuse rather
        // than encode a player-inventory resync into its publication.
        if peer
            .recovery_blocked()
            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Model))?
        {
            return Err(SharedPlayError::Owner(SharedOperationError::Mapping));
        }
        let prepared = peer
            .prepare_resync(
                permit.generation(),
                actor.inventory,
                resident.cursor.cursor(),
            )
            .map_err(|error| {
                SharedPlayError::Owner(match error {
                    SharedPeerError::Busy => SharedOperationError::Busy,
                    SharedPeerError::StaleGeneration => SharedOperationError::Stale,
                    SharedPeerError::CounterOverflow => SharedOperationError::CounterOverflow,
                    SharedPeerError::Publication(error) => SharedOperationError::Publication(error),
                    _ => SharedOperationError::Mapping,
                })
            })?;
        prepared.commit();
        self.finish_v2_play_transaction(SharedV2ActionFence { before, next_epoch })
            .map_err(SharedPlayError::Owner)
    }

    /// The committed token is consumed only by the existing checked finalizer.
    /// All credit preparation precedes it; no allocation/fallible work follows
    /// successful finalization. C retains this returned credit before updating
    /// ingress and makes any ingress uncertainty sticky before servicing it.
    pub fn finish_v2_group_motion_with_item_credit(
        &mut self,
        committed: &mut Option<CommittedSharedGroupMotion>,
    ) -> Result<SharedItemTickCredit, SharedPlayError> {
        let (origin, members) = committed
            .as_ref()
            .ok_or(SharedPlayError::Target)?
            .item_credit_source();
        let earned_tick = origin
            .ground_tick()
            .checked_add(1)
            .ok_or(SharedPlayError::Owner(
                SharedOperationError::CounterOverflow,
            ))?;
        let minimum_epoch = origin.epoch().checked_add(1).ok_or(SharedPlayError::Owner(
            SharedOperationError::CounterOverflow,
        ))?;
        if self.ground.tick() != earned_tick {
            return Err(SharedPlayError::Owner(SharedOperationError::Stale));
        }
        let mut participants = [None; MAX_PLAYERS];
        for (index, included) in members.into_iter().enumerate() {
            if !included {
                continue;
            }
            let resident = self.players.get(index).ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?;
            if !resident
                .v2_loading_permit
                .as_ref()
                .is_some_and(|p| p.is_operational())
            {
                return Err(SharedPlayError::Owner(SharedOperationError::Stale));
            }
            let peer = resident.peer.as_ref().ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?;
            participants[index] = Some((resident.identity, peer.generation()));
        }
        if participants.iter().all(Option::is_none) {
            return Err(SharedPlayError::Target);
        }
        let credit = SharedItemTickCredit {
            origin,
            minimum_epoch,
            earned_tick,
            participants,
        };
        self.finish_v2_group_motion(committed)?;
        Ok(credit)
    }

    /// Item changes do not edit voxels and may coexist with another held loading
    /// resident. Every current operational subscriber must still be supplied.
    pub(super) fn validate_v2_item_subscribers(
        &self,
        initiator: &SharedResidentPermit,
        observers: &[&SharedResidentPermit],
    ) -> Result<[Option<(HostPlayerKey, u64)>; MAX_PLAYERS], SharedOperationError> {
        if self.mode != OwnerMode::V2Operational || observers.len() >= MAX_PLAYERS {
            return Err(SharedOperationError::Mapping);
        }
        let mut canonical = [None; MAX_PLAYERS];
        for permit in std::iter::once(initiator).chain(observers.iter().copied()) {
            self.validate_permit(permit)?;
            let index = self
                .players
                .iter()
                .position(|p| p.identity == permit.player())
                .ok_or(SharedOperationError::UnknownResident)?;
            if canonical[index].is_some()
                || !self.players[index]
                    .v2_loading_permit
                    .as_ref()
                    .is_some_and(|p| p.is_operational())
            {
                return Err(SharedOperationError::Mapping);
            }
            canonical[index] = Some((permit.player(), permit.generation()));
        }
        for (index, resident) in self.players.iter().enumerate() {
            let operational = resident
                .v2_loading_permit
                .as_ref()
                .is_some_and(|p| p.is_operational());
            if operational != canonical[index].is_some() {
                return Err(SharedOperationError::Mapping);
            }
        }
        Ok(canonical)
    }

    /// Fresh complete state is validated, never substituted into the original
    /// credit. Legitimate completed non-clock actions may advance epoch; another
    /// ground-clock step, different owner/root, or incoherence refuses service.
    pub(super) fn validate_item_credit(
        &self,
        credit: &SharedItemTickCredit,
        permits: &[&SharedResidentPermit],
    ) -> Result<SharedV2ActionFence, SharedPlayError> {
        let first = permits.first().ok_or(SharedPlayError::Target)?;
        self.validate_v2_item_subscribers(first, &permits[1..])
            .map_err(SharedPlayError::Owner)?;
        self.snapshot()
            .map_err(|e| SharedPlayError::Owner(SharedOperationError::Snapshot(e)))?;
        let before = self
            .committed_epoch()
            .map_err(|e| SharedPlayError::Owner(SharedOperationError::Snapshot(e)))?;
        if !credit.origin.same_lineage(&before)
            || before.epoch() < credit.minimum_epoch
            || self.ground.tick() != credit.earned_tick
        {
            return Err(SharedPlayError::Owner(SharedOperationError::Stale));
        }
        let next_epoch = before.epoch().checked_add(1).ok_or(SharedPlayError::Owner(
            SharedOperationError::CounterOverflow,
        ))?;
        Ok(SharedV2ActionFence { before, next_epoch })
    }

    /// Structural observation for C's already-checked closed cancellation path;
    /// this method supplies no native closure or retirement evidence itself.
    pub fn check_v2_item_credit(
        &self,
        credit: &SharedItemTickCredit,
        permits: &[&SharedResidentPermit],
    ) -> Result<(), SharedPlayError> {
        self.validate_item_credit(credit, permits).map(|_| ())
    }
}
