//! Original bounded live-ground conversion and owner-local committed stamps.
//! Persisted records remain immutable baselines; no operational permit is issued.
use super::*;
use ironleaf_sim::ground_items::{GroundItem, GroundItemError, GroundItems, GroundItemsSnapshot};
use ironleaf_storage::resources::StoredGroundItem;

pub(super) fn restore_ground(
    saved: &StoredGroundState,
    stack_limit: u32,
) -> Result<GroundItems, SharedResumeError> {
    let maximum_items = checkpoint_limits().maximum_ground_items;
    if saved.entries.len() > maximum_items {
        return Err(SharedResumeError::Ground(GroundItemError::ItemCapacity));
    }
    let maximum_count = u64::try_from(maximum_items)
        .ok()
        .and_then(|count| count.checked_mul(u64::from(stack_limit)))
        .ok_or(SharedResumeError::Shape)?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(saved.entries.len())
        .map_err(|_| SharedResumeError::Allocation)?;
    for value in &saved.entries {
        if value.stack.count > stack_limit {
            return Err(SharedResumeError::Shape);
        }
        entries.push(GroundItem {
            id: value.id,
            position: value.position,
            stack: restore_stack(value.stack).map_err(SharedResumeError::Inventory)?,
            available_at: value.available_at,
        });
    }
    GroundItems::from_snapshot(
        &GroundItemsSnapshot {
            revision: saved.revision,
            tick: saved.tick,
            next_id: saved.next_id,
            entries,
        },
        maximum_items,
        maximum_count,
    )
    .map_err(SharedResumeError::Ground)
}

pub(super) fn capture_entries(
    items: &[GroundItem],
    revision: u64,
    tick: u64,
    next_id: u64,
) -> Result<StoredGroundState, SharedCheckpointError> {
    if items.len() > checkpoint_limits().maximum_ground_items {
        return Err(SharedCheckpointError::Shape);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(items.len())
        .map_err(|_| SharedCheckpointError::Allocation)?;
    for value in items {
        entries.push(StoredGroundItem {
            id: value.id,
            position: value.position,
            stack: stored_stack(value.stack),
            available_at: value.available_at,
        });
    }
    Ok(StoredGroundState {
        revision,
        tick,
        next_id,
        entries,
    })
}

pub(super) fn capture_ground(
    ground: &GroundItems,
) -> Result<StoredGroundState, SharedCheckpointError> {
    capture_entries(
        ground.items(),
        ground.revision(),
        ground.tick(),
        ground.next_id(),
    )
}

/// Opaque observation of the exact owner-held committed components. Copying it
/// does not grant advancement, readiness, output retirement or a checkpoint.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SharedCommittedEpoch {
    owner: u64,
    epoch: u64,
    stamp: OwnerStamp,
    resident_ticks: [Option<u64>; MAX_PLAYERS],
    dirty: bool,
}
impl SharedCommittedEpoch {
    pub(super) fn same_lineage(&self, other: &Self) -> bool {
        self.owner == other.owner && self.stamp.generation == other.stamp.generation
    }
    pub(super) fn ground_tick(&self) -> u64 {
        self.stamp.ground_tick
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn generation(&self) -> u64 {
        self.stamp.generation
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
}

impl SharedAlphaOwner {
    /// Separate from checkpoint eligibility: active loading associations may
    /// observe components, but never bypass stamp()/closed-release refusals.
    fn live_component_stamp(&self) -> Result<OwnerStamp, SharedCheckpointError> {
        let generation = self.bundle.generation();
        if generation == 0
            || self.world.persisted_generation() != Some(generation)
            || self.actors.persisted_generation() != Some(generation)
        {
            return Err(SharedCheckpointError::Generation);
        }
        if self.players.is_empty() || self.players.len() > MAX_PLAYERS {
            return Err(SharedCheckpointError::Shape);
        }
        let mut players = [None; MAX_PLAYERS];
        for (index, player) in self.players.iter().enumerate() {
            let actor = self
                .actors
                .view(player.actor)
                .map_err(|_| SharedCheckpointError::Shape)?;
            if actor.revision != player.motion.revision
                || player.motion.slot as usize != player.actor.slot()
            {
                return Err(SharedCheckpointError::Stale);
            }
            players[index] = Some(PlayerStamp {
                identity: player.identity,
                actor: player.actor,
                revision: actor.revision,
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

    fn live_motion_ticks(
        &self,
        state: &shared_motion::SharedV2Motion,
    ) -> Result<[Option<u64>; MAX_PLAYERS], SharedCheckpointError> {
        if self.players.is_empty() || self.players.len() > MAX_PLAYERS {
            return Err(SharedCheckpointError::Shape);
        }
        if state.generation != self.bundle.generation()
            || state.world_revision != self.world.revision()
            || state.ground_tick != self.ground.tick()
        {
            return Err(SharedCheckpointError::Stale);
        }
        let mut ticks = [None; MAX_PLAYERS];
        for (index, player) in self.players.iter().enumerate() {
            let resident = state.residents[index]
                .as_ref()
                .ok_or(SharedCheckpointError::Shape)?;
            if resident.player != player.identity
                || resident.actor != player.actor
                || resident.motion.tick() > self.ground.tick()
                || crate::motion_checkpoint::capture_motion(
                    player.motion.slot,
                    player.motion.revision,
                    &resident.motion,
                ) != player.motion
            {
                return Err(SharedCheckpointError::Stale);
            }
            ticks[index] = Some(resident.motion.tick());
        }
        if state.residents[self.players.len()..]
            .iter()
            .any(Option::is_some)
        {
            return Err(SharedCheckpointError::Shape);
        }
        Ok(ticks)
    }

    pub(super) fn seed_committed_epoch(
        &self,
        state: &shared_motion::SharedV2Motion,
    ) -> Result<SharedCommittedEpoch, SharedCheckpointError> {
        Ok(SharedCommittedEpoch {
            owner: self.bindings.owner_identity(),
            epoch: 0,
            stamp: self.live_component_stamp()?,
            resident_ticks: self.live_motion_ticks(state)?,
            dirty: false,
        })
    }

    /// Revalidate latest actual components, not equality with a historical DTO.
    /// The owner retains any sticky output hold; this token cannot release it.
    pub fn committed_epoch(&self) -> Result<SharedCommittedEpoch, SharedCheckpointError> {
        if !matches!(
            self.mode,
            OwnerMode::V2AdvancementHeld | OwnerMode::V2Operational | OwnerMode::V2Retired
        ) || self.unresolved.is_some()
        {
            return Err(SharedCheckpointError::Frozen);
        }
        let committed = self
            .committed
            .as_ref()
            .ok_or(SharedCheckpointError::Stale)?;
        let state = self
            .v2_motion
            .as_ref()
            .ok_or(SharedCheckpointError::Stale)?;
        if committed.owner != self.bindings.owner_identity()
            || committed.stamp != self.live_component_stamp()?
            || committed.resident_ticks != self.live_motion_ticks(state)?
        {
            return Err(SharedCheckpointError::Stale);
        }
        Ok(*committed)
    }

    pub fn validate_committed_epoch(
        &self,
        expected: &SharedCommittedEpoch,
    ) -> Result<(), SharedCheckpointError> {
        if self.committed_epoch()? != *expected {
            return Err(SharedCheckpointError::Stale);
        }
        Ok(())
    }

    pub(super) fn begin_v2_play_transaction(
        &self,
        permit: &SharedResidentPermit,
    ) -> Result<SharedV2ActionFence, SharedOperationError> {
        if self.mode != OwnerMode::V2Operational {
            return Err(SharedOperationError::Frozen);
        }
        self.validate_permit(permit)?;
        let resident = self
            .players
            .iter()
            .find(|p| p.identity == permit.player())
            .ok_or(SharedOperationError::UnknownResident)?;
        let pending = resident
            .v2_loading_permit
            .as_ref()
            .ok_or(SharedOperationError::Stale)?;
        if pending.correction().pending().is_some() {
            return Err(SharedOperationError::Busy);
        }
        let before = self
            .committed_epoch()
            .map_err(SharedOperationError::Snapshot)?;
        let next_epoch = before
            .epoch
            .checked_add(1)
            .ok_or(SharedOperationError::CounterOverflow)?;
        Ok(SharedV2ActionFence { before, next_epoch })
    }

    pub(super) fn validate_v2_world_subscribers(
        &self,
        initiator: &SharedResidentPermit,
        observers: &[&SharedResidentPermit],
    ) -> Result<[Option<(HostPlayerKey, u64)>; MAX_PLAYERS], SharedOperationError> {
        if self.mode != OwnerMode::V2Operational || observers.len() >= MAX_PLAYERS {
            return Err(SharedOperationError::Mapping);
        }
        // An initial correction holds the current world revision. A world edit
        // cannot invalidate an associated resident's not-yet-operational ACK.
        if self.players.iter().any(|player| {
            player
                .v2_loading_permit
                .as_ref()
                .is_some_and(|loading| !loading.is_operational())
        }) {
            return Err(SharedOperationError::Busy);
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
                    .is_some_and(|loading| loading.is_operational())
            {
                return Err(SharedOperationError::Mapping);
            }
            canonical[index] = Some((permit.player(), permit.generation()));
        }
        for (index, player) in self.players.iter().enumerate() {
            let operational = player
                .v2_loading_permit
                .as_ref()
                .is_some_and(|loading| loading.is_operational());
            if operational != canonical[index].is_some() {
                return Err(SharedOperationError::Mapping);
            }
        }
        Ok(canonical)
    }

    /// Called only by the private actual prepared transaction compositor.
    /// Unexpected post-commit incoherence retains the entire faulted owner.
    pub(super) fn finish_v2_play_transaction(
        &mut self,
        fence: SharedV2ActionFence,
    ) -> Result<(), SharedOperationError> {
        let next = (|| {
            if self.mode != OwnerMode::V2Operational || self.committed != Some(fence.before) {
                return Err(SharedCheckpointError::Stale);
            }
            let state = self
                .v2_motion
                .as_mut()
                .ok_or(SharedCheckpointError::Stale)?;
            state.world_revision = self.world.revision();
            state.ground_tick = self.ground.tick();
            let stamp = self.live_component_stamp()?;
            let ticks = self.live_motion_ticks(
                self.v2_motion
                    .as_ref()
                    .ok_or(SharedCheckpointError::Stale)?,
            )?;
            Ok(SharedCommittedEpoch {
                owner: self.bindings.owner_identity(),
                epoch: fence.next_epoch,
                stamp,
                resident_ticks: ticks,
                dirty: true,
            })
        })();
        match next {
            Ok(next) => {
                self.committed = Some(next);
                Ok(())
            }
            Err(error) => {
                self.mode = OwnerMode::Faulted;
                Err(SharedOperationError::Snapshot(error))
            }
        }
    }

    pub(super) fn validate_v2_retired(&self) -> Result<(), SharedCheckpointError> {
        if self.mode != OwnerMode::V2Retired || self.unresolved.is_some() {
            return Err(SharedCheckpointError::Frozen);
        }
        let retired = self
            .v2_retirement
            .as_ref()
            .ok_or(SharedCheckpointError::Frozen)?;
        self.validate_committed_epoch(&retired.epoch)?;
        if self.players.iter().any(|p| {
            self.bindings.lookup(p.identity).is_some()
                || p.peer.is_some()
                || p.tracking.is_some()
                || p.mining_policy.is_some()
                || p.association.is_some()
                || p.native_output.is_some()
                || p.loading_reservation.is_some()
                || p.v2_loading_permit.is_some()
        }) || self.v2_cutover_hold.is_some()
        {
            return Err(SharedCheckpointError::ActivePeer);
        }
        if retired.transfers.iter().flatten().any(|transfer| {
            transfer.owner() != self.bindings.owner_identity()
                || transfer.epoch() > retired.epoch.epoch()
                || transfer.segment() > self.loading_epoch
        }) {
            return Err(SharedCheckpointError::Stale);
        }
        Ok(())
    }

    pub(super) fn retain_failed_v2(
        &mut self,
        proposed: ironleaf_storage::shared_alpha_v2::SharedAlphaRecordV2,
    ) {
        self.unresolved = Some(SharedUnresolvedProposal::V2(proposed));
        self.mode = OwnerMode::Faulted;
    }

    /// The exact storage publisher already verified the new durable generation.
    /// No allocation or fallible operation occurs in this acknowledgement.
    pub(super) fn commit_v2_checkpoint_generation(&mut self, generation: u64) {
        self.world.acknowledge_coherent_checkpoint(generation, true);
        self.actors
            .acknowledge_coherent_checkpoint(generation, true);
        if let Some(state) = self.v2_motion.as_mut() {
            state.generation = generation;
        }
        if let Some(committed) = self.committed.as_mut() {
            committed.stamp.generation = generation;
            committed.dirty = false;
        }
        self.v2_retirement = None;
    }
}

// Synthetic held-state composition only. Production V2 advancement remains
// frozen: P2/P4 must supply the reviewed cadence/output transaction first.
#[cfg(all(test, unix))]
pub(super) struct PreparedHeldGroundTick<'a> {
    ground: ironleaf_sim::ground_items::PreparedGroundTick<'a>,
    state: &'a mut shared_motion::SharedV2Motion,
    committed: &'a mut Option<SharedCommittedEpoch>,
    candidate: SharedCommittedEpoch,
}
#[cfg(all(test, unix))]
impl PreparedHeldGroundTick<'_> {
    pub(super) fn commit(self) {
        self.ground.commit();
        self.state.ground_tick = self.candidate.stamp.ground_tick;
        *self.committed = Some(self.candidate);
    }
}
#[cfg(all(test, unix))]
impl SharedAlphaOwner {
    pub(super) fn exhaust_epoch_for_test(&mut self) {
        if let Some(committed) = &mut self.committed {
            committed.epoch = u64::MAX;
        }
    }
    pub(super) fn prepare_held_ground_tick_for_test(
        &mut self,
        next: u64,
    ) -> Result<PreparedHeldGroundTick<'_>, SharedCheckpointError> {
        if self.v2_cutover_hold.is_some() {
            return Err(SharedCheckpointError::Frozen);
        }
        let mut candidate = self.committed_epoch()?;
        candidate.epoch = candidate
            .epoch
            .checked_add(1)
            .ok_or(SharedCheckpointError::Generation)?;
        // Capture and validate the entire current ledger before staging a
        // tick-only change, which changes no counts or ledger entries.
        self.snapshot()?;
        let ground = self
            .ground
            .prepare_tick(next)
            .map_err(SharedCheckpointError::Ground)?;
        candidate.stamp.ground_tick = next;
        candidate.dirty = true;
        Ok(PreparedHeldGroundTick {
            ground,
            state: self
                .v2_motion
                .as_mut()
                .ok_or(SharedCheckpointError::Stale)?,
            committed: &mut self.committed,
            candidate,
        })
    }
}
