//! Actual shared-owner Play staging. Model permits are not authentication.
//! ROOT's concrete C compositor must retain the same checked session and receipt.
use super::*;
use crate::teleport_pending::{MotionStamp, PreparedAck, TeleportPending, TeleportPendingError};
use ironleaf_java::{
    gameplay::{Movement, PlayerAction, UseItem, UseItemOn},
    play_controls::AdvisoryControl,
    play_player_input::PlayerInput,
    teleport::TeleportAccept,
};

/// Decoded original payloads, never a resident capability or a clock credit.
/// Inventory and close retain borrowed bytes until the actual peer selects its
/// current container parser. No caller-supplied container identity is trusted.
#[derive(Debug)]
pub enum SharedPlayInput<'a> {
    Accept(TeleportAccept),
    BatchReceived(f32),
    Loaded,
    KeepAlive(i64),
    Move(Movement),
    PlayerInput(PlayerInput),
    Control(AdvisoryControl),
    Action(PlayerAction),
    Place(UseItemOn),
    UseItem(UseItem),
    SelectedSlot(i16),
    Inventory(&'a [u8]),
    Close(&'a [u8]),
}

/// Receipt/association eligibility is checked by the central owner BEFORE this
/// internal leaf is called with its actual pending owner and component stamps.
/// ACK coordinates are checked for finite syntax but never adopted as position.
pub(super) fn stage_shared_initial_ack(
    pending: &mut TeleportPending,
    value: TeleportAccept,
    actor_revision: u64,
    world_revision: u64,
    motion: MotionStamp,
) -> Result<PreparedAck<'_>, TeleportPendingError> {
    if !value.yaw.is_finite() || !value.pitch.is_finite() {
        return Err(TeleportPendingError::InvalidRotation);
    }
    let ack = pending.stage_motion_ack(value.id, actor_revision, world_revision, motion)?;
    if value.position.map(f64::to_bits) != motion.snapshot.position.map(f64::to_bits) {
        return Err(TeleportPendingError::InvalidPosition);
    }
    Ok(ack)
}

#[derive(Debug)]
pub enum SharedPlayError {
    Owner(SharedOperationError),
    Inventory(ironleaf_java::play_inventory_request::InventoryRequestError),
    Control(ironleaf_java::play_controls::ControlError),
    Motion(ironleaf_sim::player_motion::MotionError),
    Actors(crate::actors::ActorBatchPositionError),
    Ground(ironleaf_sim::ground_items::GroundItemError),
    Boundary(crate::fractional_survival::FractionalError),
    UnsupportedControl,
    Mining(crate::mining_progress::MiningRefusal),
    Sequence(crate::action_sequence::SequenceError),
    Stack(InventoryError),
    Transaction(ironleaf_sim::inventory::InventoryTransactionError),
    Edit(crate::edit_owner::StagedEditError),
    ActorInventory(ActorInventoryError),
    Policy(crate::fractional_survival::ControlledMiningPolicyError),
    Projection(crate::survival_projection::SurvivalProjectionError),
    Record(SurvivalError),
    Target,
    Occupied,
    Overflow,
    UnsupportedAction(u8),
}
#[derive(Debug)]
pub enum SharedPlayInventoryOutcome {
    Inventory(SharedOperationResult),
    Closed(SharedInventoryIntent),
}
impl SharedAlphaOwner {
    /// Route into actual original custody transactions. begin performs owner,
    /// association, epoch and nonwrapping successor validation before mutation;
    /// finish revalidates the complete committed model or retains sticky fault.
    pub fn apply_v2_inventory_payload(
        &mut self,
        permit: &mut SharedResidentPermit,
        payload: &[u8],
    ) -> Result<SharedPlayInventoryOutcome, SharedPlayError> {
        let fence = self
            .begin_v2_play_transaction(permit)
            .map_err(SharedPlayError::Owner)?;
        let player = permit.player();
        let recovery = self
            .players
            .iter()
            .find(|resident| resident.identity == player)
            .and_then(|resident| resident.peer.as_ref())
            .ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?
            .recovery_blocked()
            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Model))?;
        let result = if recovery {
            self.apply_recovery_payload(permit, payload)
        } else {
            let request = ironleaf_java::play_inventory_request::decode(payload)
                .map_err(SharedPlayError::Inventory)?;
            self.apply_inventory(permit, &request)
        }
        .map_err(SharedPlayError::Owner)?;
        self.finish_v2_play_transaction(fence)
            .map_err(SharedPlayError::Owner)?;
        Ok(SharedPlayInventoryOutcome::Inventory(result))
    }

    pub fn apply_v2_close_payload(
        &mut self,
        permit: &mut SharedResidentPermit,
        payload: &[u8],
    ) -> Result<SharedPlayInventoryOutcome, SharedPlayError> {
        let fence = self
            .begin_v2_play_transaction(permit)
            .map_err(SharedPlayError::Owner)?;
        let player = permit.player();
        let recovery = self
            .players
            .iter()
            .find(|resident| resident.identity == player)
            .and_then(|resident| resident.peer.as_ref())
            .ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?
            .recovery_blocked()
            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Model))?;
        let result = if recovery {
            SharedPlayInventoryOutcome::Inventory(
                self.close_recovery_payload(permit, payload)
                    .map_err(SharedPlayError::Owner)?,
            )
        } else {
            ironleaf_java::play_controls::decode(
                ironleaf_java::play_controls::CONTAINER_CLOSE_ID,
                payload,
                0,
            )
            .map_err(SharedPlayError::Control)?;
            SharedPlayInventoryOutcome::Closed(
                self.close_inventory(permit)
                    .map_err(SharedPlayError::Owner)?,
            )
        };
        self.finish_v2_play_transaction(fence)
            .map_err(SharedPlayError::Owner)?;
        Ok(result)
    }
}

impl SharedAlphaOwner {
    pub fn apply_v2_selection(
        &mut self,
        permit: &mut SharedResidentPermit,
        selected: i16,
    ) -> Result<(), SharedPlayError> {
        let fence = self
            .begin_v2_play_transaction(permit)
            .map_err(SharedPlayError::Owner)?;
        let selected = u8::try_from(selected)
            .ok()
            .filter(|slot| *slot < 9)
            .ok_or(SharedPlayError::Owner(SharedOperationError::Mapping))?;
        let resident = self
            .players
            .iter_mut()
            .find(|resident| resident.identity == permit.player())
            .ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?;
        let peer = resident.peer.as_mut().ok_or(SharedPlayError::Owner(
            SharedOperationError::UnknownResident,
        ))?;
        let (limits, _) = peer.publication_limits();
        let plan = crate::peer_publication::PacketPlan::selected(selected, limits)
            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Mapping))?;
        let output = peer
            .prepare_shared_publication(permit.generation(), plan)
            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Busy))?;
        resident
            .tracking
            .as_mut()
            .ok_or(SharedPlayError::Owner(
                SharedOperationError::TrackingUnavailable,
            ))?
            .select(selected)
            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Model))?;
        #[cfg(test)]
        {
            resident.selected = selected;
        }
        output.publish();
        self.finish_v2_play_transaction(fence)
            .map_err(SharedPlayError::Owner)
    }

    /// Sprint reuses actual retained crouch/jump controls rather than resetting
    /// another input channel. Other advisory effects remain explicit refusals.
    pub fn apply_v2_advisory_control(
        &mut self,
        permit: &mut SharedResidentPermit,
        control: AdvisoryControl,
    ) -> Result<(), SharedPlayError> {
        let _fence = self
            .begin_v2_play_transaction(permit)
            .map_err(SharedPlayError::Owner)?;
        let active = match control {
            AdvisoryControl::Sprint { active } => active,
            _ => return Err(SharedPlayError::UnsupportedControl),
        };
        let state = self
            .v2_motion
            .as_ref()
            .ok_or(SharedPlayError::Owner(SharedOperationError::Model))?;
        let controls = state
            .residents
            .iter()
            .flatten()
            .find(|resident| resident.player == permit.player())
            .ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?
            .motion
            .snapshot()
            .controls;
        self.apply_v2_player_input(
            permit,
            PlayerInput {
                flags: (u8::from(controls.jump_requested) << 4)
                    | (u8::from(controls.crouching) << 5)
                    | (u8::from(active) << 6),
            },
        )
    }

    /// Retain actual decoded controls without granting a tick or jump impulse.
    /// Geometry and stance are checked by the original live motion primitive.
    pub fn apply_v2_player_input(
        &mut self,
        permit: &mut SharedResidentPermit,
        input: PlayerInput,
    ) -> Result<(), SharedPlayError> {
        let fence = self
            .begin_v2_play_transaction(permit)
            .map_err(SharedPlayError::Owner)?;
        let index = self
            .players
            .iter()
            .position(|resident| resident.identity == permit.player())
            .ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?;
        let state = self
            .v2_motion
            .as_mut()
            .ok_or(SharedPlayError::Owner(SharedOperationError::Model))?;
        let motion = state.residents[index]
            .as_mut()
            .ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?;
        if input.flags & 0x80 != 0 {
            return Err(SharedPlayError::Owner(SharedOperationError::Mapping));
        }
        let controls = ironleaf_sim::ground_locomotion::GroundControls {
            jump_requested: input.flags & 0x10 != 0,
            crouching: input.flags & 0x20 != 0,
            sprinting: input.flags & 0x40 != 0,
        };
        let prepared = motion
            .motion
            .prepare_controls(controls, |cell| {
                crate::fractional_survival::shared_controlled_occupancy(
                    &self.world,
                    state.context,
                    state.geometry,
                    cell,
                )
            })
            .map_err(SharedPlayError::Motion)?;
        let entry = crate::motion_checkpoint::capture_snapshot(
            self.players[index].motion.slot,
            self.players[index].motion.revision,
            prepared.preview().snapshot,
        );
        prepared.commit();
        self.players[index].motion = entry;
        self.finish_v2_play_transaction(fence)
            .map_err(SharedPlayError::Owner)
    }
}

/// Crate-private readonly capability constructed only below from the actual
/// prepared shared motion and actor guards under the same held world borrow.
pub(crate) struct SharedMotionWitness<'a> {
    world: &'a ChunkEditor,
    actor: ActorHandle,
    source_revision: u64,
    source_tick: u64,
    source_grounded: bool,
    actor_revision: u64,
    motion: ironleaf_sim::player_motion::MotionChangeReport,
}
impl SharedMotionWitness<'_> {
    pub(crate) fn matches_mining_actor(&self, actor: ActorHandle) -> bool {
        self.actor == actor
    }
    pub(crate) fn actor_revision(&self) -> u64 {
        self.actor_revision
    }
    pub(crate) fn motion_report(&self) -> ironleaf_sim::player_motion::MotionChangeReport {
        self.motion
    }
    pub(crate) fn matches_mining_source(
        &self,
        attempt: crate::action_sequence::BreakAttempt,
    ) -> bool {
        self.source_revision == attempt.actor_revision
            && self.world.revision() == attempt.world_revision
            && self.source_tick.checked_add(1) == Some(self.motion.tick)
            && (self.actor_revision == self.source_revision
                || self.source_revision.checked_add(1) == Some(self.actor_revision))
    }
    pub(crate) fn preserves_mining_target(
        &self,
        target: ironleaf_model::BlockPos,
        airborne: bool,
    ) -> bool {
        (airborne
            || (self.source_grounded
                && self.motion.snapshot.grounded
                && !self.motion.jumped
                && !self.motion.blocked_axes.iter().any(|blocked| *blocked)))
            && crate::fractional_survival::fractional_target_in_reach(
                self.motion.snapshot.position,
                target,
            )
    }
}

/// Trusted compositor data only, never a permit or elapsed interval.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SharedGroupMotionInput {
    pub horizontal: [f64; 2],
    pub controls: Option<ironleaf_sim::ground_locomotion::GroundControls>,
}
impl Default for SharedGroupMotionInput {
    fn default() -> Self {
        Self {
            horizontal: [0.0; 2],
            controls: None,
        }
    }
}

// Keep the prepared continuity guard in bounded inline storage, rather than
// introducing an allocation and another failure boundary during preparation.
struct GroupTracking<'a> {
    continuity: Option<crate::mining_progress::PreparedMiningMotion<'a>>,
    plain: Option<GroupPlainTracking<'a>>,
}
enum GroupPlainTracking<'a> {
    Resource(&'a mut crate::mining_progress::MiningProgress),
    Legacy(&'a mut crate::action_sequence::ActionSequence),
}
impl GroupTracking<'_> {
    fn commit(self) {
        if let Some(prepared) = self.continuity {
            prepared.commit_shared_ack();
        } else if let Some(plain) = self.plain {
            match plain {
                GroupPlainTracking::Resource(progress) => {
                    progress.take_tick_ack();
                }
                GroupPlainTracking::Legacy(sequence) => {
                    sequence.take_tick_ack();
                }
            }
        }
    }
}
struct GroupModel<'a> {
    motion: [Option<ironleaf_sim::player_motion::PreparedMotionChange<'a>>; MAX_PLAYERS],
    actors: Option<crate::actors::PreparedActorsPositions<'a>>,
    ground: ironleaf_sim::ground_items::PreparedGroundTick<'a>,
    entries: [Option<(&'a mut MotionEntry, MotionEntry)>; MAX_PLAYERS],
    reports: [Option<ironleaf_sim::player_motion::MotionChangeReport>; MAX_PLAYERS],
    metadata_tick: &'a mut u64,
    next_tick: u64,
}
impl GroupModel<'_> {
    fn commit(self) {
        if let Some(actors) = self.actors {
            actors.commit();
        }
        for motion in self.motion.into_iter().flatten() {
            motion.commit();
        }
        self.ground.commit();
        for (destination, entry) in self.entries.into_iter().flatten() {
            *destination = entry;
        }
        *self.metadata_tick = self.next_tick;
    }
}
struct GroupPeer<'a> {
    peer: &'a mut SharedPeerProtocol,
    correction: &'a mut TeleportPending,
    tracking: GroupTracking<'a>,
    generation: u64,
    acknowledgement: Option<i32>,
    actor_revision: u64,
    world_revision: u64,
}
/// This first phase cannot commit. The actual C session inspects predictions
/// against its original ordered MotionIngress history before selecting output.
pub struct PreparedSharedGroupMotion<'a> {
    model: GroupModel<'a>,
    peers: [Option<GroupPeer<'a>>; MAX_PLAYERS],
    fence: SharedV2ActionFence,
}
/// Only actual bounded peer-queue reservations unlock the private model commit.
pub struct PreparedSharedGroupPublication<'a> {
    model: GroupModel<'a>,
    outputs: [Option<(crate::peer_inventory::PreparedHostPublication<'a>, bool)>; MAX_PLAYERS],
    corrections: [Option<crate::teleport_pending::PreparedTeleport<'a>>; MAX_PLAYERS],
    tracking: [Option<GroupTracking<'a>>; MAX_PLAYERS],
    fence: SharedV2ActionFence,
}
impl<'a> PreparedSharedGroupMotion<'a> {
    pub fn reports(
        &self,
    ) -> &[Option<ironleaf_sim::player_motion::MotionChangeReport>; MAX_PLAYERS] {
        &self.model.reports
    }
    pub fn prepare_outputs(
        self,
        looks: [Option<[f32; 2]>; MAX_PLAYERS],
    ) -> Result<PreparedSharedGroupPublication<'a>, SharedPlayError> {
        let Self {
            model,
            peers,
            fence,
        } = self;
        let mut outputs = std::array::from_fn(|_| None);
        let mut corrections = std::array::from_fn(|_| None);
        let mut tracking = std::array::from_fn(|_| None);
        for (index, peer) in peers.into_iter().enumerate() {
            let Some(peer) = peer else {
                if looks[index].is_some() {
                    return Err(SharedPlayError::Owner(
                        SharedOperationError::UnknownResident,
                    ));
                }
                continue;
            };
            let report =
                model.reports[index].ok_or(SharedPlayError::Owner(SharedOperationError::Model))?;
            if peer.correction.pending().is_some() {
                return Err(SharedPlayError::Owner(SharedOperationError::Busy));
            }
            let correction = if let Some(look) = looks[index] {
                Some(
                    peer.correction
                        .stage_motion_new(
                            MotionStamp {
                                snapshot: report.snapshot,
                                tick: report.tick,
                            },
                            look,
                            peer.actor_revision,
                            peer.world_revision,
                        )
                        .map_err(|error| {
                            SharedPlayError::Owner(SharedOperationError::Teleport(error))
                        })?,
                )
            } else {
                None
            };
            let projection = correction.as_ref().map(|prepared| {
                let pending = prepared.pending();
                crate::peer_publication::CorrectionProjection {
                    id: pending.id(),
                    position: pending.position(),
                    rotation: pending.rotation(),
                    velocity: pending.velocity(),
                }
            });
            let (_, limits) = peer.peer.publication_limits();
            let plan = crate::peer_publication::PacketPlan::motion_tick(
                peer.acknowledgement,
                projection,
                limits,
            )
            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Mapping))?;
            let publish = peer.acknowledgement.is_some() || correction.is_some();
            outputs[index] = Some((
                peer.peer
                    .prepare_shared_publication(peer.generation, plan)
                    .map_err(|error| {
                        SharedPlayError::Owner(match error {
                            SharedPeerError::Busy => SharedOperationError::Busy,
                            SharedPeerError::StaleGeneration => SharedOperationError::Stale,
                            SharedPeerError::CounterOverflow => {
                                SharedOperationError::CounterOverflow
                            }
                            SharedPeerError::Publication(error) => {
                                SharedOperationError::Publication(error)
                            }
                            _ => SharedOperationError::Mapping,
                        })
                    })?,
                publish,
            ));
            corrections[index] = correction;
            tracking[index] = Some(peer.tracking);
        }
        Ok(PreparedSharedGroupPublication {
            model,
            outputs,
            corrections,
            tracking,
            fence,
        })
    }
}
impl PreparedSharedGroupPublication<'_> {
    /// Publication is allocation-free and has no callbacks or returned errors.
    /// ROOT finishes its retained epoch fence afterwards; any unexpected fault
    /// retains the actual owner and queued output rather than rolling it back.
    pub fn commit(self) -> CommittedSharedGroupMotion {
        let reports = self.model.reports;
        self.model.commit();
        for correction in self.corrections.into_iter().flatten() {
            correction.commit();
        }
        for tracking in self.tracking.into_iter().flatten() {
            tracking.commit();
        }
        for (output, publish) in self.outputs.into_iter().flatten() {
            if publish {
                output.publish();
            }
        }
        CommittedSharedGroupMotion {
            fence: self.fence,
            reports,
        }
    }
}
#[must_use = "finalize on the actual owner immediately; dropping cannot roll back committed custody"]
pub struct CommittedSharedGroupMotion {
    fence: SharedV2ActionFence,
    reports: [Option<ironleaf_sim::player_motion::MotionChangeReport>; MAX_PLAYERS],
}
impl CommittedSharedGroupMotion {
    pub(super) fn item_credit_source(&self) -> (SharedCommittedEpoch, [bool; MAX_PLAYERS]) {
        (
            self.fence.before,
            self.reports.map(|report| report.is_some()),
        )
    }
}
impl SharedAlphaOwner {
    pub fn finish_v2_group_motion(
        &mut self,
        committed: &mut Option<CommittedSharedGroupMotion>,
    ) -> Result<
        [Option<ironleaf_sim::player_motion::MotionChangeReport>; MAX_PLAYERS],
        SharedPlayError,
    > {
        let token = committed.as_ref().ok_or(SharedPlayError::Target)?;
        if self.committed != Some(token.fence.before) {
            return Err(SharedPlayError::Owner(SharedOperationError::WrongOwner));
        }
        let fence = SharedV2ActionFence {
            before: token.fence.before,
            next_epoch: token.fence.next_epoch,
        };
        self.finish_v2_play_transaction(fence)
            .map_err(SharedPlayError::Owner)?;
        let reports = token.reports;
        let _ = committed.take();
        Ok(reports)
    }
    pub fn prepare_v2_group_motion(
        &mut self,
        permits: &[&SharedResidentPermit],
        inputs: [SharedGroupMotionInput; MAX_PLAYERS],
    ) -> Result<PreparedSharedGroupMotion<'_>, SharedPlayError> {
        if permits.is_empty() || permits.len() > MAX_PLAYERS {
            return Err(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ));
        }
        self.snapshot()
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Snapshot(error)))?;
        let mut generations = [None; MAX_PLAYERS];
        let mut fence = None;
        let mut witnesses: [Option<crate::mining_progress::PickupWitness>; MAX_PLAYERS] =
            std::array::from_fn(|_| None);
        for permit in permits {
            let actual_fence = self
                .begin_v2_play_transaction(permit)
                .map_err(SharedPlayError::Owner)?;
            if fence.is_none() {
                fence = Some(actual_fence);
            }
            let index = self
                .players
                .iter()
                .position(|player| player.identity == permit.player())
                .ok_or(SharedPlayError::Owner(
                    SharedOperationError::UnknownResident,
                ))?;
            if generations[index].is_some() {
                return Err(SharedPlayError::Owner(SharedOperationError::Mapping));
            }
            generations[index] = Some(permit.generation());
            witnesses[index] = match self.players[index].tracking.as_ref() {
                Some(crate::action_tracking::ActionTracking::Resource(progress)) => {
                    progress.pickup_witness(&self.actors, &self.world, &self.ground)
                }
                _ => None,
            };
        }
        let fence = fence.ok_or(SharedPlayError::Target)?;
        for (ordinal, player) in self.players.iter().enumerate() {
            let operational = player
                .v2_loading_permit
                .as_ref()
                .is_some_and(|loading| loading.is_operational());
            if operational != generations[ordinal].is_some() {
                return Err(SharedPlayError::Owner(SharedOperationError::Mapping));
            }
        }
        for ordinal in 0..MAX_PLAYERS {
            if generations[ordinal].is_none()
                && inputs[ordinal] != SharedGroupMotionInput::default()
            {
                return Err(SharedPlayError::Owner(
                    SharedOperationError::UnknownResident,
                ));
            }
        }
        let next_tick = self
            .ground
            .tick()
            .checked_add(1)
            .ok_or(SharedPlayError::Ground(
                ironleaf_sim::ground_items::GroundItemError::TickOverflow,
            ))?;
        let state = self
            .v2_motion
            .as_mut()
            .ok_or(SharedPlayError::Owner(SharedOperationError::Model))?;
        let context = state.context;
        let geometry = state.geometry;
        let first = self
            .actors
            .view(self.players[0].actor)
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Actor(error)))?;
        let initial = crate::actors::ActorPositionRequest {
            handle: self.players[0].actor,
            expected_revision: first.revision,
            expected_position: first.position,
            target: first.position,
        };
        let mut requests = [initial; MAX_PLAYERS];
        let mut request_count = 0;
        let mut reports = [None; MAX_PLAYERS];
        let mut sources = [None; MAX_PLAYERS];
        let mut staged = std::array::from_fn(|_| None);
        for (index, resident) in state.residents.iter_mut().enumerate() {
            if generations[index].is_none() {
                continue;
            }
            let resident = resident.as_mut().ok_or(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            ))?;
            let actor = self
                .actors
                .view(resident.actor)
                .map_err(|error| SharedPlayError::Owner(SharedOperationError::Actor(error)))?;
            let tick = resident.motion.tick();
            sources[index] = Some((
                resident.actor,
                actor.revision,
                tick,
                resident.motion.snapshot().grounded,
            ));
            let next_local = tick.checked_add(1).ok_or(SharedPlayError::Motion(
                ironleaf_sim::player_motion::MotionError::TickOverflow,
            ))?;
            let occupancy = |cell| {
                crate::fractional_survival::shared_controlled_occupancy(
                    &self.world,
                    context,
                    geometry,
                    cell,
                )
            };
            let prepared = match inputs[index].controls {
                Some(controls) => resident.motion.prepare_ordered_step(
                    next_local,
                    inputs[index].horizontal,
                    controls,
                    256,
                    occupancy,
                ),
                None => resident.motion.prepare_step(
                    next_local,
                    inputs[index].horizontal,
                    256,
                    occupancy,
                ),
            }
            .map_err(SharedPlayError::Motion)?;
            let report = prepared.preview();
            let target = crate::fractional_survival::motion_cell(
                &self.world,
                context,
                report.snapshot.position,
            )
            .map_err(SharedPlayError::Boundary)?;
            if target != actor.position {
                requests[request_count] = crate::actors::ActorPositionRequest {
                    handle: resident.actor,
                    expected_revision: actor.revision,
                    expected_position: actor.position,
                    target,
                };
                request_count += 1;
            }
            reports[index] = Some(report);
            staged[index] = Some(prepared);
        }
        let actors = if request_count == 0 {
            None
        } else {
            Some(
                self.actors
                    .prepare_positions(&requests[..request_count])
                    .map_err(SharedPlayError::Actors)?,
            )
        };
        let actor_reports = actors.as_ref().map(|actors| actors.reports());
        let mut entries = std::array::from_fn(|_| None);
        let mut peers = std::array::from_fn(|_| None);
        for (index, player) in self.players.iter_mut().enumerate() {
            let Some(generation) = generations[index] else {
                continue;
            };
            let report =
                reports[index].ok_or(SharedPlayError::Owner(SharedOperationError::Model))?;
            let revision = actor_reports
                .and_then(|(first, second)| {
                    if first.handle == player.actor {
                        Some(first.revision)
                    } else {
                        second
                            .filter(|second| second.handle == player.actor)
                            .map(|second| second.revision)
                    }
                })
                .unwrap_or(player.motion.revision);
            let source =
                sources[index].ok_or(SharedPlayError::Owner(SharedOperationError::Model))?;
            let witness = SharedMotionWitness {
                world: &self.world,
                actor: source.0,
                source_revision: source.1,
                source_tick: source.2,
                source_grounded: source.3,
                actor_revision: revision,
                motion: report,
            };
            let tracker = player.tracking.as_mut().ok_or(SharedPlayError::Owner(
                SharedOperationError::TrackingUnavailable,
            ))?;
            let acknowledgement = tracker.pending_ack();
            let tracking = match tracker {
                crate::action_tracking::ActionTracking::Resource(progress) => {
                    if let Some(original) = witnesses[index].take() {
                        GroupTracking {
                            continuity: Some(
                                progress
                                    .prepare_shared_motion_continuity(original, &witness)
                                    .map_err(SharedPlayError::Mining)?,
                            ),
                            plain: None,
                        }
                    } else {
                        GroupTracking {
                            continuity: None,
                            plain: Some(GroupPlainTracking::Resource(progress)),
                        }
                    }
                }
                crate::action_tracking::ActionTracking::Legacy(sequence) => GroupTracking {
                    continuity: None,
                    plain: Some(GroupPlainTracking::Legacy(sequence)),
                },
            };
            let entry = crate::motion_checkpoint::capture_snapshot(
                player.motion.slot,
                revision,
                report.snapshot,
            );
            entries[index] = Some((&mut player.motion, entry));
            peers[index] = Some(GroupPeer {
                peer: player.peer.as_mut().ok_or(SharedPlayError::Owner(
                    SharedOperationError::UnknownResident,
                ))?,
                correction: player
                    .v2_loading_permit
                    .as_mut()
                    .ok_or(SharedPlayError::Owner(SharedOperationError::Stale))?
                    .correction_mut(),
                tracking,
                generation,
                acknowledgement,
                actor_revision: revision,
                world_revision: self.world.revision(),
            });
        }
        let ground = self
            .ground
            .prepare_tick(next_tick)
            .map_err(SharedPlayError::Ground)?;
        Ok(PreparedSharedGroupMotion {
            model: GroupModel {
                motion: staged,
                actors,
                ground,
                entries,
                reports,
                metadata_tick: &mut state.ground_tick,
                next_tick,
            },
            peers,
            fence,
        })
    }
}

fn copy_inventory(
    source: &ironleaf_sim::inventory::Inventory,
) -> Result<ironleaf_sim::inventory::Inventory, SharedPlayError> {
    let mut candidate = ironleaf_sim::inventory::Inventory::new(
        source.slots().len(),
        PLAYER_SLOTS,
        source.max_count(),
    )
    .map_err(SharedPlayError::Stack)?;
    for (slot, value) in source.slots().iter().copied().enumerate() {
        candidate
            .set_slot(slot, value)
            .map_err(SharedPlayError::Stack)?;
    }
    Ok(candidate)
}
fn update_candidate_actor(
    candidate: &mut SharedAlphaRecord,
    player: HostPlayerKey,
    slot: usize,
    revision: u64,
    inventory: &ironleaf_sim::inventory::Inventory,
    cursor: Option<Stack>,
) -> Result<(), SharedPlayError> {
    let record = candidate
        .playable
        .actors
        .entries
        .iter_mut()
        .find(|actor| actor.slot as usize == slot)
        .ok_or(SharedPlayError::Target)?;
    if record.inventory.len() != PLAYER_SLOTS + 1 || inventory.slots().len() != PLAYER_SLOTS {
        return Err(SharedPlayError::Target);
    }
    for (destination, value) in record.inventory[..PLAYER_SLOTS]
        .iter_mut()
        .zip(inventory.slots())
    {
        *destination = value.map(stored_stack);
    }
    record.inventory[PLAYER_SLOTS] = cursor.map(stored_stack);
    record.revision = revision;
    candidate
        .playable
        .identities
        .iter_mut()
        .find(|identity| identity.key == player.0)
        .ok_or(SharedPlayError::Target)?
        .revision = revision;
    candidate
        .playable
        .motions
        .iter_mut()
        .find(|motion| motion.slot as usize == slot)
        .ok_or(SharedPlayError::Target)?
        .revision = revision;
    Ok(())
}
fn correction_projection(
    prepared: &crate::teleport_pending::PreparedTeleport<'_>,
) -> crate::peer_publication::CorrectionProjection {
    let pending = prepared.pending();
    crate::peer_publication::CorrectionProjection {
        id: pending.id(),
        position: pending.position(),
        rotation: pending.rotation(),
        velocity: pending.velocity(),
    }
}
fn stage_world_correction<'a>(
    pending: &'a mut TeleportPending,
    actual: MotionStamp,
    actor_revision: u64,
    next_world_revision: u64,
) -> Result<Option<crate::teleport_pending::PreparedTeleport<'a>>, SharedPlayError> {
    let Some(old) = pending.pending() else {
        return Ok(None);
    };
    pending
        .stage_motion_replacement(actual, old.rotation(), actor_revision, next_world_revision)
        .map(Some)
        .map_err(|error| SharedPlayError::Owner(SharedOperationError::Teleport(error)))
}
#[allow(
    clippy::large_enum_variant,
    reason = "bounded actual queue/history custody stays inline without a new fallible allocation"
)]
enum PlacementOutput<'a> {
    Initiator(crate::peer_inventory::PreparedSharedPeerOutput<'a>),
    Observer(crate::peer_inventory::PreparedHostPublication<'a>),
}
impl PlacementOutput<'_> {
    fn commit(self) {
        match self {
            Self::Initiator(output) => output.commit(),
            Self::Observer(output) => output.publish(),
        }
    }
}
impl SharedAlphaOwner {
    fn validate_play_bindings(
        &self,
        player: HostPlayerKey,
        bindings: &crate::survival_projection::FiniteSurvivalBindings,
    ) -> Result<(), SharedPlayError> {
        let state = self.v2_motion.as_ref().ok_or(SharedPlayError::Target)?;
        let peer = self
            .players
            .iter()
            .find(|resident| resident.identity == player)
            .and_then(|resident| resident.peer.as_ref())
            .ok_or(SharedPlayError::Target)?;
        if bindings.profile() != state.geometry
            || bindings.wire_items() != peer.loading_wire_items()
        {
            return Err(SharedPlayError::Owner(SharedOperationError::Mapping));
        }
        Ok(())
    }
    fn shared_target(
        &self,
        player: HostPlayerKey,
        target: ironleaf_model::BlockPos,
    ) -> Result<(), SharedPlayError> {
        let state = self.v2_motion.as_ref().ok_or(SharedPlayError::Target)?;
        let motion = state
            .residents
            .iter()
            .flatten()
            .find(|resident| resident.player == player)
            .ok_or(SharedPlayError::Target)?;
        if ironleaf_world::chunk_position(target) != self.world.position()
            || target.y < state.context.minimum_y
            || target.y > state.context.maximum_y
            || !crate::fractional_survival::fractional_target_in_reach(
                motion.motion.snapshot().position,
                target,
            )
        {
            return Err(SharedPlayError::Target);
        }
        Ok(())
    }
    fn shared_placement_clear(
        &self,
        target: ironleaf_model::BlockPos,
    ) -> Result<(), SharedPlayError> {
        let state = self.v2_motion.as_ref().ok_or(SharedPlayError::Target)?;
        for resident in state.residents.iter().flatten() {
            let snapshot = resident.motion.snapshot();
            let position = snapshot.position;
            if f64::from(target.x) < position[0] + 0.3
                && f64::from(target.x) + 1.0 > position[0] - 0.3
                && f64::from(target.z) < position[2] + 0.3
                && f64::from(target.z) + 1.0 > position[2] - 0.3
                && f64::from(target.y) < position[1] + snapshot.controls.body_height()
                && f64::from(target.y) + 1.0 > position[1]
            {
                return Err(SharedPlayError::Occupied);
            }
        }
        Ok(())
    }
    /// Actual seven-item placement: bounded actor/menu replacement, detached
    /// original world edit, complete ledger validation and every subscriber's
    /// real output reservation all precede the no-fail model publication.
    pub fn apply_v2_placement(
        &mut self,
        permit: &mut SharedResidentPermit,
        observers: &[&SharedResidentPermit],
        request: UseItemOn,
        bindings: &crate::survival_projection::FiniteSurvivalBindings,
    ) -> Result<(), SharedPlayError> {
        let fence = self
            .begin_v2_play_transaction(permit)
            .map_err(SharedPlayError::Owner)?;
        let subscribers = self
            .validate_v2_world_subscribers(permit, observers)
            .map_err(SharedPlayError::Owner)?;
        self.validate_play_bindings(permit.player(), bindings)?;
        if request.hand > 1
            || request.face > 5
            || request.world_border_hit
            || request.sequence < 0
            || request
                .relative_hit
                .iter()
                .any(|axis| !axis.is_finite() || !(0.0..=1.0).contains(axis))
        {
            return Err(SharedPlayError::Target);
        }
        let packed = ironleaf_java::packed_position::unpack(request.packed_position);
        let support = ironleaf_model::BlockPos {
            x: packed.x,
            y: packed.y,
            z: packed.z,
        };
        self.shared_target(permit.player(), support)?;
        let state = self.v2_motion.as_ref().ok_or(SharedPlayError::Target)?;
        let profile = state.geometry;
        if !profile.solid(
            self.world
                .block(support)
                .map_err(|_| SharedPlayError::Target)?,
        ) {
            return Err(SharedPlayError::Target);
        }
        let delta = match request.face {
            0 => [0, -1, 0],
            1 => [0, 1, 0],
            2 => [0, 0, -1],
            3 => [0, 0, 1],
            4 => [-1, 0, 0],
            5 => [1, 0, 0],
            _ => return Err(SharedPlayError::Target),
        };
        let target = ironleaf_model::BlockPos {
            x: support
                .x
                .checked_add(delta[0])
                .ok_or(SharedPlayError::Overflow)?,
            y: support
                .y
                .checked_add(delta[1])
                .ok_or(SharedPlayError::Overflow)?,
            z: support
                .z
                .checked_add(delta[2])
                .ok_or(SharedPlayError::Overflow)?,
        };
        self.shared_target(permit.player(), target)?;
        self.shared_placement_clear(target)?;
        if self
            .world
            .block(target)
            .map_err(|_| SharedPlayError::Target)?
            != profile.states()[0]
        {
            return Err(SharedPlayError::Target);
        }
        let index = self
            .players
            .iter()
            .position(|player| player.identity == permit.player())
            .ok_or(SharedPlayError::Target)?;
        let actor = self
            .actors
            .view(self.players[index].actor)
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Actor(error)))?;
        let progress = match self.players[index].tracking.as_ref() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => progress,
            _ => {
                return Err(SharedPlayError::Owner(
                    SharedOperationError::TrackingUnavailable,
                ));
            }
        };
        let slot = if request.hand == 1 {
            40
        } else {
            usize::from(progress.selected_slot())
        };
        let held = actor
            .inventory
            .slots()
            .get(slot)
            .copied()
            .flatten()
            .ok_or(SharedPlayError::Target)?;
        let replacement = profile.placement(held).ok_or(SharedPlayError::Target)?;
        let mut inventory = copy_inventory(actor.inventory)?;
        inventory
            .set_slot(
                slot,
                if held.count() == 1 {
                    None
                } else {
                    Some(
                        held.with_count(
                            held.count()
                                .checked_sub(1)
                                .ok_or(SharedPlayError::Overflow)?,
                        )
                        .map_err(SharedPlayError::Stack)?,
                    )
                },
            )
            .map_err(SharedPlayError::Stack)?;
        let revision = actor
            .revision
            .checked_add(1)
            .ok_or(SharedPlayError::Overflow)?;
        let actor_revision = actor.revision;
        let mut menu = self.players[index].cursor.clone();
        let menu_revision = menu.revision();
        menu.advance_revision(menu_revision)
            .map_err(SharedPlayError::Transaction)?;
        let world = self
            .world
            .stage_changed(
                ironleaf_sim::BlockCommand {
                    position: target,
                    expected: profile.states()[0],
                    replacement,
                },
                MAX_WORLD_ENTRIES,
            )
            .map_err(SharedPlayError::Edit)?
            .into_parts()
            .0;
        let mut ledger = self.ledger;
        ledger.revision = ledger
            .revision
            .checked_add(1)
            .ok_or(SharedPlayError::Overflow)?;
        let mut candidate = self
            .snapshot()
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Snapshot(error)))?;
        update_candidate_actor(
            &mut candidate,
            permit.player(),
            self.players[index].actor.slot(),
            revision,
            &inventory,
            menu.cursor(),
        )?;
        candidate.playable.world = world
            .prepare_coherent_checkpoint()
            .map_err(|_| SharedPlayError::Target)?
            .into_snapshot();
        candidate.ledger = ledger;
        validate_shared_alpha_record(&candidate, checkpoint_limits())
            .map_err(SharedPlayError::Record)?;
        let block = crate::peer_publication::BlockProjection {
            packed_position: ironleaf_java::packed_position::pack(target.x, target.y, target.z)
                .map_err(|_| SharedPlayError::Target)?,
            state_id: bindings
                .block_id(replacement)
                .map_err(SharedPlayError::Projection)?,
        };
        let state = self.v2_motion.as_ref().ok_or(SharedPlayError::Target)?;
        let actual_stamps: [Option<MotionStamp>; MAX_PLAYERS] = std::array::from_fn(|ordinal| {
            state.residents[ordinal]
                .as_ref()
                .map(|resident| MotionStamp {
                    snapshot: resident.motion.snapshot(),
                    tick: resident.motion.tick(),
                })
        });
        let next_world_revision = world.revision();
        let mut corrections: [Option<crate::teleport_pending::PreparedTeleport<'_>>; MAX_PLAYERS] =
            std::array::from_fn(|_| None);
        let (before, after) = self.players.split_at_mut(index);
        let (player, tail) = after.split_first_mut().ok_or(SharedPlayError::Target)?;
        let (identity, generation) = subscribers[index].ok_or(SharedPlayError::Target)?;
        if identity != player.identity {
            return Err(SharedPlayError::Target);
        }
        let model = self
            .actors
            .prepare_replacement(
                player.actor,
                actor_revision,
                &mut player.cursor,
                menu_revision,
                inventory,
                menu,
                PLAYER_SLOTS,
            )
            .map_err(SharedPlayError::ActorInventory)?;
        let peer = player.peer.as_mut().ok_or(SharedPlayError::Target)?;
        let mut outputs: [Option<PlacementOutput<'_>>; MAX_PLAYERS] = std::array::from_fn(|_| None);
        outputs[index] = Some(PlacementOutput::Initiator(
            peer.prepare_shared_placement(
                generation,
                model.inventory(),
                model.cursor(),
                None,
                block,
                None,
            )
            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Busy))?,
        ));
        let action = player
            .tracking
            .as_mut()
            .ok_or(SharedPlayError::Target)?
            .stage_placement(request.sequence)
            .map_err(SharedPlayError::Sequence)?;
        let motion_revision = &mut player.motion.revision;
        for (ordinal, observer) in before.iter_mut().enumerate().chain(
            tail.iter_mut()
                .enumerate()
                .map(|(offset, player)| (index + 1 + offset, player)),
        ) {
            let Some((identity, generation)) = subscribers[ordinal] else {
                continue;
            };
            if identity != observer.identity {
                return Err(SharedPlayError::Target);
            }
            let correction = stage_world_correction(
                observer
                    .v2_loading_permit
                    .as_mut()
                    .ok_or(SharedPlayError::Target)?
                    .correction_mut(),
                actual_stamps[ordinal].ok_or(SharedPlayError::Target)?,
                observer.motion.revision,
                next_world_revision,
            )?;
            let projection = correction.as_ref().map(correction_projection);
            let peer = observer.peer.as_mut().ok_or(SharedPlayError::Target)?;
            let (_, limits) = peer.publication_limits();
            let plan = crate::peer_publication::PacketPlan::block_update(
                block.packed_position,
                block.state_id,
                limits,
            )
            .and_then(|plan| plan.with_correction(projection))
            .map_err(|_| SharedPlayError::Target)?;
            corrections[ordinal] = correction;
            outputs[ordinal] = Some(PlacementOutput::Observer(
                peer.prepare_shared_publication(generation, plan)
                    .map_err(|_| SharedPlayError::Owner(SharedOperationError::Busy))?,
            ));
        }
        // No fallible operation remains until the owning sticky-fault audit.
        model.commit();
        action.commit();
        *motion_revision = revision;
        self.world = world;
        self.ledger = ledger;
        for correction in corrections.into_iter().flatten() {
            correction.commit();
        }
        for output in outputs.into_iter().flatten() {
            output.commit();
        }
        for player in &mut self.players {
            if let Some(tracking) = &mut player.tracking {
                tracking.invalidate_world(self.world.revision());
            }
        }
        self.finish_v2_play_transaction(fence)
            .map_err(SharedPlayError::Owner)
    }
}

struct SharedMiningBinding {
    profile: crate::mining_resources::MiningResourceProfile,
    timing: crate::mining_progress::MiningTiming,
    cell: crate::fractional_survival::ControlledMiningCell,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedDigOutcome {
    Started,
    Direction,
    Cancelled,
    Harvested,
    Pending,
    Refused(crate::mining_progress::MiningRefusal),
}
impl SharedAlphaOwner {
    fn shared_mining_binding(
        &self,
        player: HostPlayerKey,
        target: ironleaf_model::BlockPos,
    ) -> Result<SharedMiningBinding, SharedPlayError> {
        self.shared_target(player, target)?;
        let resident = self
            .players
            .iter()
            .find(|resident| resident.identity == player)
            .ok_or(SharedPlayError::Target)?;
        let policy = resident.mining_policy.ok_or(SharedPlayError::Target)?;
        let profile = policy.profile();
        let progress = match resident.tracking.as_ref() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => progress,
            _ => return Err(SharedPlayError::Target),
        };
        let actor = self
            .actors
            .view(resident.actor)
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Actor(error)))?;
        let held = actor
            .inventory
            .slots()
            .get(usize::from(progress.selected_slot()))
            .copied()
            .ok_or(SharedPlayError::Target)?;
        let state = self
            .world
            .block(target)
            .map_err(|_| SharedPlayError::Target)?;
        let cell = policy
            .resolve(state, held)
            .map_err(SharedPlayError::Policy)?;
        if cell.breakability() == crate::fractional_survival::ControlledBreakability::Refuse {
            return Err(SharedPlayError::Target);
        }
        let timing =
            crate::mining_progress::MiningTiming::new(cell.stop_ticks(), cell.stop_ticks())
                .and_then(|timing| {
                    timing.with_delayed_completion(cell.full_ticks(), cell.full_ticks())
                })
                .map_err(SharedPlayError::Mining)?;
        let items = profile.items();
        let states = profile.states();
        let resource = if state == states[1] {
            items.log
        } else if state == states[4] {
            items.planks
        } else if state == states[5] {
            items.table
        } else if state == states[2] || state == states[3] {
            items.cobblestone
        } else {
            return Err(SharedPlayError::Target);
        };
        let wooden = held.is_some_and(|held| held.item() == items.wooden_pickaxe);
        let tool = if wooden {
            items.wooden_pickaxe
        } else {
            items.stone_pickaxe
        };
        let durability = if wooden {
            profile.rules().wooden_durability()
        } else {
            profile.rules().stone_durability()
        };
        let profile = crate::mining_resources::MiningResourceProfile::new(
            state,
            resource,
            profile.stack_limit(),
            tool,
            durability,
        )
        .map_err(|_| SharedPlayError::Target)?;
        Ok(SharedMiningBinding {
            profile,
            timing,
            cell,
        })
    }

    pub fn apply_v2_dig(
        &mut self,
        permit: &mut SharedResidentPermit,
        observers: &[&SharedResidentPermit],
        request: PlayerAction,
        bindings: &crate::survival_projection::FiniteSurvivalBindings,
    ) -> Result<SharedDigOutcome, SharedPlayError> {
        if request.face > 5 || request.sequence < 0 {
            return Err(SharedPlayError::Target);
        }
        if request.action == 3 {
            let packed = ironleaf_java::packed_position::unpack(request.packed_position);
            return self.apply_v2_harvest(
                permit,
                observers,
                Some(request.sequence),
                ironleaf_model::BlockPos {
                    x: packed.x,
                    y: packed.y,
                    z: packed.z,
                },
                bindings,
            );
        }
        if request.action > 2 {
            return Err(SharedPlayError::UnsupportedAction(request.action));
        }
        let fence = self
            .begin_v2_play_transaction(permit)
            .map_err(SharedPlayError::Owner)?;
        self.validate_play_bindings(permit.player(), bindings)?;
        let packed = ironleaf_java::packed_position::unpack(request.packed_position);
        let target = ironleaf_model::BlockPos {
            x: packed.x,
            y: packed.y,
            z: packed.z,
        };
        let binding = if request.action == 0 {
            Some(self.shared_mining_binding(permit.player(), target)?)
        } else {
            None
        };
        let state = self.v2_motion.as_ref().ok_or(SharedPlayError::Target)?;
        let actual = state
            .residents
            .iter()
            .flatten()
            .find(|resident| resident.player == permit.player())
            .ok_or(SharedPlayError::Target)?;
        let grounded = actual.motion.snapshot().grounded;
        let resident = self
            .players
            .iter_mut()
            .find(|resident| resident.identity == permit.player())
            .ok_or(SharedPlayError::Target)?;
        let progress = match resident.tracking.as_mut() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => progress,
            _ => return Err(SharedPlayError::Target),
        };
        let revision = self
            .actors
            .view(resident.actor)
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Actor(error)))?
            .revision;
        let prepared = match request.action {
            0 => {
                let binding = binding.ok_or(SharedPlayError::Target)?;
                if !grounded && !binding.timing.supports_airborne() {
                    return Err(SharedPlayError::Mining(
                        crate::mining_progress::MiningRefusal::InvalidTiming,
                    ));
                }
                progress.prepare_bound_start_in_motion(
                    request.sequence,
                    target,
                    &self.actors,
                    resident.actor,
                    &self.world,
                    &self.ground,
                    state.context,
                    binding.profile,
                    binding.timing,
                    true,
                    grounded,
                )
            }
            1 => progress.prepare_direction(
                request.sequence,
                target,
                revision,
                self.world.revision(),
            ),
            2 => progress.prepare_cancel(request.sequence, target, &self.actors, &self.world),
            _ => return Err(SharedPlayError::UnsupportedAction(request.action)),
        }
        .map_err(SharedPlayError::Sequence)?;
        let outcome = match prepared.outcome() {
            Err(reason) => SharedDigOutcome::Refused(reason),
            Ok(_) => match request.action {
                0 => SharedDigOutcome::Started,
                1 => SharedDigOutcome::Direction,
                _ => SharedDigOutcome::Cancelled,
            },
        };
        // ACK is retained in the original sequence owner and serviced by the
        // earned group tick. Reserve the actual empty peer queue without
        // publishing an empty drag-clearing plan or pretending an ACK was sent.
        let peer = resident.peer.as_mut().ok_or(SharedPlayError::Target)?;
        let (_, limits) = peer.publication_limits();
        let plan = crate::peer_publication::PacketPlan::motion_tick(None, None, limits)
            .map_err(|_| SharedPlayError::Target)?;
        let reservation = peer
            .prepare_shared_publication(permit.generation(), plan)
            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Busy))?;
        let _known_outcome = prepared.commit();
        drop(reservation);
        self.finish_v2_play_transaction(fence)
            .map_err(SharedPlayError::Owner)?;
        Ok(outcome)
    }

    fn apply_v2_harvest(
        &mut self,
        permit: &mut SharedResidentPermit,
        observers: &[&SharedResidentPermit],
        sequence: Option<i32>,
        target: ironleaf_model::BlockPos,
        bindings: &crate::survival_projection::FiniteSurvivalBindings,
    ) -> Result<SharedDigOutcome, SharedPlayError> {
        let fence = self
            .begin_v2_play_transaction(permit)
            .map_err(SharedPlayError::Owner)?;
        let subscribers = self
            .validate_v2_world_subscribers(permit, observers)
            .map_err(SharedPlayError::Owner)?;
        self.validate_play_bindings(permit.player(), bindings)?;
        let binding = self.shared_mining_binding(permit.player(), target)?;
        let index = self
            .players
            .iter()
            .position(|resident| resident.identity == permit.player())
            .ok_or(SharedPlayError::Target)?;
        let policy = self.players[index]
            .mining_policy
            .ok_or(SharedPlayError::Target)?;
        let profile = policy.profile();
        let block_state = self
            .world
            .block(target)
            .map_err(|_| SharedPlayError::Target)?;
        let actor = self
            .actors
            .view(self.players[index].actor)
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Actor(error)))?;
        let actor_revision = actor.revision;
        let revision = actor_revision
            .checked_add(1)
            .ok_or(SharedPlayError::Overflow)?;
        let mut inventory = copy_inventory(actor.inventory)?;
        let mut menu = self.players[index].cursor.clone();
        let menu_revision = menu.revision();
        menu.advance_revision(menu_revision)
            .map_err(SharedPlayError::Transaction)?;
        let world = self
            .world
            .stage_changed(
                ironleaf_sim::BlockCommand {
                    position: target,
                    expected: block_state,
                    replacement: profile.states()[0],
                },
                MAX_WORLD_ENTRIES,
            )
            .map_err(SharedPlayError::Edit)?
            .into_parts()
            .0;
        let mut candidate = self
            .snapshot()
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Snapshot(error)))?;
        let state = self.v2_motion.as_ref().ok_or(SharedPlayError::Target)?;
        let actual_stamps: [Option<MotionStamp>; MAX_PLAYERS] = std::array::from_fn(|ordinal| {
            state.residents[ordinal]
                .as_ref()
                .map(|resident| MotionStamp {
                    snapshot: resident.motion.snapshot(),
                    tick: resident.motion.tick(),
                })
        });
        let next_world_revision = world.revision();
        let mut corrections: [Option<crate::teleport_pending::PreparedTeleport<'_>>; MAX_PLAYERS] =
            std::array::from_fn(|_| None);
        let (before, after) = self.players.split_at_mut(index);
        let (player, tail) = after.split_first_mut().ok_or(SharedPlayError::Target)?;
        let progress = match player.tracking.as_mut() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => progress,
            _ => return Err(SharedPlayError::Target),
        };
        let mining = if let Some(sequence) = sequence {
            let early = progress.pending_finish().is_none()
                && progress.attempt().is_some_and(|attempt| {
                    attempt.completion_at().is_some() && self.ground.tick() < attempt.ready_at()
                });
            if early {
                progress.prepare_pending_finish(
                    sequence,
                    target,
                    &self.actors,
                    &self.world,
                    &self.ground,
                )
            } else {
                progress.prepare_finish(sequence, target, &self.actors, &self.world, &self.ground)
            }
            .map_err(SharedPlayError::Sequence)?
        } else {
            progress
                .prepare_delayed_completion(&self.actors, &self.world, &self.ground)
                .map_err(SharedPlayError::Mining)?
        };
        // A refused finish has no world effect. Its real receipt remains pending
        // for a later earned tick after this bounded queue reservation commits.
        let proof = match mining.outcome() {
            Ok(Some(proof)) => proof,
            Ok(None) => {
                {
                    let peer = player.peer.as_mut().ok_or(SharedPlayError::Target)?;
                    let (_, limits) = peer.publication_limits();
                    let plan = crate::peer_publication::PacketPlan::motion_tick(None, None, limits)
                        .map_err(|_| SharedPlayError::Target)?;
                    let _reservation =
                        peer.prepare_shared_publication(permit.generation(), plan)
                            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Busy))?;
                    let _known = mining.commit();
                }
                self.finish_v2_play_transaction(fence)
                    .map_err(SharedPlayError::Owner)?;
                return Ok(SharedDigOutcome::Pending);
            }
            Err(reason) => {
                {
                    let peer = player.peer.as_mut().ok_or(SharedPlayError::Target)?;
                    let (_, limits) = peer.publication_limits();
                    let plan = crate::peer_publication::PacketPlan::motion_tick(None, None, limits)
                        .map_err(|_| SharedPlayError::Target)?;
                    let _reservation =
                        peer.prepare_shared_publication(permit.generation(), plan)
                            .map_err(|_| SharedPlayError::Owner(SharedOperationError::Busy))?;
                    let _known = mining.commit();
                }
                self.finish_v2_play_transaction(fence)
                    .map_err(SharedPlayError::Owner)?;
                return Ok(SharedDigOutcome::Refused(reason));
            }
        };
        if proof.profile() != binding.profile
            || proof.attempt().actor() != player.actor
            || proof.attempt().custody().target != target
            || proof.attempt().ready_at()
                != proof
                    .attempt()
                    .started_at()
                    .checked_add(u64::from(binding.cell.stop_ticks()))
                    .ok_or(SharedPlayError::Overflow)?
            || proof.attempt().completion_at()
                != Some(
                    proof
                        .attempt()
                        .started_at()
                        .checked_add(u64::from(binding.cell.full_ticks()))
                        .ok_or(SharedPlayError::Overflow)?,
                )
        {
            return Err(SharedPlayError::Target);
        }
        let mut ledger = self.ledger;
        ledger.revision = ledger
            .revision
            .checked_add(1)
            .ok_or(SharedPlayError::Overflow)?;
        let mut lost = if binding.cell.collectible() {
            ironleaf_storage::survival_record::MaterialUnits::default()
        } else {
            let units = profile.block_units(block_state);
            ironleaf_storage::survival_record::MaterialUnits {
                wood: units.wood,
                stone: units.stone,
            }
        };
        if let Some(held) = proof.attempt().held().filter(|held| held.wear().is_some()) {
            let wear = held.wear().ok_or(SharedPlayError::Target)?;
            let remaining = wear
                .maximum()
                .checked_sub(wear.damage())
                .ok_or(SharedPlayError::Overflow)?;
            let spent = binding.cell.wear_cost().min(remaining);
            let broke = spent > 0 && spent == remaining;
            let tool = usize::from(held.item() == profile.items().stone_pickaxe);
            ledger.tools[tool].spent_wear = ledger.tools[tool]
                .spent_wear
                .checked_add(u64::from(spent))
                .ok_or(SharedPlayError::Overflow)?;
            let after = if broke {
                ledger.tools[tool].broken = ledger.tools[tool]
                    .broken
                    .checked_add(1)
                    .ok_or(SharedPlayError::Overflow)?;
                let units = profile
                    .stack_units(held)
                    .map_err(|_| SharedPlayError::Target)?;
                lost.wood = lost
                    .wood
                    .checked_add(units.wood)
                    .ok_or(SharedPlayError::Overflow)?;
                lost.stone = lost
                    .stone
                    .checked_add(units.stone)
                    .ok_or(SharedPlayError::Overflow)?;
                None
            } else {
                Some(Stack::tool(
                    held.item(),
                    ToolWear::new(
                        wear.damage()
                            .checked_add(spent)
                            .ok_or(SharedPlayError::Overflow)?,
                        wear.maximum(),
                    )
                    .map_err(SharedPlayError::Stack)?,
                ))
            };
            inventory
                .set_slot(proof.attempt().selected_slot(), after)
                .map_err(SharedPlayError::Stack)?;
        }
        ledger.destroyed.wood = ledger
            .destroyed
            .wood
            .checked_add(lost.wood)
            .ok_or(SharedPlayError::Overflow)?;
        ledger.destroyed.stone = ledger
            .destroyed
            .stone
            .checked_add(lost.stone)
            .ok_or(SharedPlayError::Overflow)?;
        let ground_revision = self.ground.revision();
        let ground_tick = self.ground.tick();
        let ground_next = self.ground.next_id();
        let ground = if binding.cell.collectible() {
            Some(
                self.ground
                    .prepare_spawn(
                        ground_revision,
                        target,
                        Stack::new(binding.profile.resource(), 1)
                            .map_err(SharedPlayError::Stack)?,
                        policy.pickup_delay(),
                    )
                    .map_err(SharedPlayError::Ground)?,
            )
        } else {
            None
        };
        let item = ground
            .as_ref()
            .map(|ground| match ground.change() {
                ironleaf_sim::ground_items::GroundChange::Spawned(item) => Ok(item),
                _ => Err(SharedPlayError::Target),
            })
            .transpose()?;
        if let Some(ground) = &ground {
            candidate.ground = shared_live_ground::capture_entries(
                ground.preview(),
                ground_revision
                    .checked_add(1)
                    .ok_or(SharedPlayError::Overflow)?,
                ground_tick,
                ground_next
                    .checked_add(1)
                    .ok_or(SharedPlayError::Overflow)?,
            )
            .map_err(|error| SharedPlayError::Owner(SharedOperationError::Snapshot(error)))?;
        }
        update_candidate_actor(
            &mut candidate,
            player.identity,
            player.actor.slot(),
            revision,
            &inventory,
            menu.cursor(),
        )?;
        candidate.playable.world = world
            .prepare_coherent_checkpoint()
            .map_err(|_| SharedPlayError::Target)?
            .into_snapshot();
        candidate.ledger = ledger;
        validate_shared_alpha_record(&candidate, checkpoint_limits())
            .map_err(SharedPlayError::Record)?;
        let model = self
            .actors
            .prepare_replacement(
                player.actor,
                actor_revision,
                &mut player.cursor,
                menu_revision,
                inventory,
                menu,
                PLAYER_SLOTS,
            )
            .map_err(SharedPlayError::ActorInventory)?;
        let block = crate::peer_publication::BlockProjection {
            packed_position: ironleaf_java::packed_position::pack(target.x, target.y, target.z)
                .map_err(|_| SharedPlayError::Target)?,
            state_id: bindings
                .block_id(profile.states()[0])
                .map_err(SharedPlayError::Projection)?,
        };
        let mut outputs: [Option<crate::peer_inventory::PreparedSharedHarvestOutput<'_>>;
            MAX_PLAYERS] = std::array::from_fn(|_| None);
        outputs[index] = Some(
            player
                .peer
                .as_mut()
                .ok_or(SharedPlayError::Target)?
                .prepare_shared_harvest(
                    permit.generation(),
                    block,
                    Some((model.inventory(), model.cursor())),
                    item,
                    None,
                )
                .map_err(|_| SharedPlayError::Owner(SharedOperationError::Busy))?,
        );
        for (ordinal, observer) in before.iter_mut().enumerate().chain(
            tail.iter_mut()
                .enumerate()
                .map(|(offset, player)| (index + 1 + offset, player)),
        ) {
            let Some((identity, generation)) = subscribers[ordinal] else {
                continue;
            };
            if identity != observer.identity {
                return Err(SharedPlayError::Target);
            }
            let correction = stage_world_correction(
                observer
                    .v2_loading_permit
                    .as_mut()
                    .ok_or(SharedPlayError::Target)?
                    .correction_mut(),
                actual_stamps[ordinal].ok_or(SharedPlayError::Target)?,
                observer.motion.revision,
                next_world_revision,
            )?;
            let projection = correction.as_ref().map(correction_projection);
            outputs[ordinal] = Some(
                observer
                    .peer
                    .as_mut()
                    .ok_or(SharedPlayError::Target)?
                    .prepare_shared_harvest(generation, block, None, item, projection)
                    .map_err(|_| SharedPlayError::Owner(SharedOperationError::Busy))?,
            );
            corrections[ordinal] = correction;
        }
        // Every count, revision, ledger proof, identity and output byte is ready.
        model.commit();
        let _known_proof = mining.commit();
        if let Some(ground) = ground {
            ground.commit();
        }
        player.motion.revision = revision;
        self.world = world;
        self.ledger = ledger;
        for correction in corrections.into_iter().flatten() {
            correction.commit();
        }
        for output in outputs.into_iter().flatten() {
            output.commit();
        }
        for player in &mut self.players {
            if let Some(tracking) = &mut player.tracking {
                tracking.invalidate_world(self.world.revision());
            }
        }
        self.finish_v2_play_transaction(fence)
            .map_err(SharedPlayError::Owner)?;
        Ok(SharedDigOutcome::Harvested)
    }
}

impl SharedAlphaOwner {
    /// Service only already-consumed pending finish custody at its actual owned
    /// ground tick. This neither consumes a fresh client sequence nor grants time.
    /// Busy output leaves the original pending finish available for the next poll.
    pub fn service_v2_pending_harvest(
        &mut self,
        permit: &mut SharedResidentPermit,
        observers: &[&SharedResidentPermit],
        bindings: &crate::survival_projection::FiniteSurvivalBindings,
    ) -> Result<Option<SharedDigOutcome>, SharedPlayError> {
        let _fence = self
            .begin_v2_play_transaction(permit)
            .map_err(SharedPlayError::Owner)?;
        let resident = self
            .players
            .iter()
            .find(|resident| resident.identity == permit.player())
            .ok_or(SharedPlayError::Target)?;
        let pending = match resident.tracking.as_ref() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => {
                progress.pending_finish()
            }
            _ => return Err(SharedPlayError::Target),
        };
        let Some((_, attempt)) = pending else {
            return Ok(None);
        };
        let completion = attempt.completion_at().ok_or(SharedPlayError::Target)?;
        if self.ground.tick() < completion {
            return Ok(None);
        }
        self.apply_v2_harvest(permit, observers, None, attempt.custody().target, bindings)
            .map(Some)
    }
}

#[cfg(test)]
#[path = "shared_v2_play_tests.rs"]
mod tests;
