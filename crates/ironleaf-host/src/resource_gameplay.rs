//! Explicit resource projection over existing original guarded host models.
//! Hand-only and finite tool/drop modes have separate constructors; native
//! admission remains an independent caller responsibility.
use super::*;
use ironleaf_integration::{
    action_sequence::{PreparedAction, PreparedControl},
    mining_progress::MiningProgress,
};

// Refuse a malformed multi-item candidate before encoding or indexing its outbox.
fn require_single_ground_change(
    before: &[Option<ironleaf_sim::ground_items::GroundItem>],
    after: &[ironleaf_sim::ground_items::GroundItem],
) -> Result<(), GameplaySliceError> {
    let mut changed = 0usize;
    for old in before.iter().flatten() {
        if after.iter().find(|item| item.id == old.id) != Some(old) {
            changed += 1;
            if changed > 1 {
                return Err(GameplaySliceError::Mapping);
            }
        }
    }
    for item in after {
        if !before.iter().flatten().any(|old| old.id == item.id) {
            changed += 1;
            if changed > 1 {
                return Err(GameplaySliceError::Mapping);
            }
        }
    }
    Ok(())
}

fn require_packet_room(count: usize, additional: usize) -> Result<(), GameplaySliceError> {
    if count
        .checked_add(additional)
        .is_some_and(|end| end <= OUTBOX_SLOTS)
    {
        Ok(())
    } else {
        Err(GameplaySliceError::Mapping)
    }
}

/// Last committed resource-action observation. Numeric custody metadata only;
/// it is historical evidence, never a clock, replay or output-admission grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningActionTrace {
    pub action: u8,
    pub sequence: i32,
    pub tick: Option<u64>,
    pub selected: u8,
    pub held: Option<Stack>,
    pub grounded: Option<bool>,
    pub attempt: Option<ironleaf_integration::mining_progress::TimedAttempt>,
    pub outcome: &'static str,
    pub correction_pending: bool,
}

#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "fixed bounded same-owner action state stays inline to avoid allocation on custody/output paths"
)]
pub(super) enum ActionTracking {
    Legacy(ActionSequence),
    Resource(MiningProgress),
}
impl ActionTracking {
    pub(super) fn pending_ack(&self) -> Option<i32> {
        match self {
            Self::Legacy(value) => value.pending_ack(),
            Self::Resource(value) => value.pending_ack(),
        }
    }
    pub(super) fn take_tick_ack(&mut self) -> Option<i32> {
        match self {
            Self::Legacy(value) => value.take_tick_ack(),
            Self::Resource(value) => value.take_tick_ack(),
        }
    }
    pub(super) fn invalidate_world(&mut self, revision: u64) {
        match self {
            Self::Legacy(value) => value.invalidate_world(revision),
            Self::Resource(value) => value.invalidate_world(revision),
        }
    }
    /// A committed held-item custody change invalidates mining, while keeping
    /// the last prediction and its pending acknowledgement intact.
    pub(super) fn cancel_mining(&mut self) {
        match self {
            Self::Legacy(value) => value.cancel_attempt(),
            Self::Resource(value) => value.cancel(),
        }
    }
    pub(super) fn stage_action(
        &mut self,
        sequence: i32,
        action: u8,
        target: BlockPos,
        ar: u64,
        wr: u64,
    ) -> Result<PreparedAction<'_>, SequenceError> {
        match self {
            Self::Legacy(value) => value.stage_action(sequence, action, target, ar, wr),
            Self::Resource(_) => Err(SequenceError::UnsupportedAction),
        }
    }
    pub(super) fn stage_control(
        &mut self,
        action: u8,
        target: BlockPos,
        ar: u64,
        wr: u64,
    ) -> Result<PreparedControl<'_>, SequenceError> {
        match self {
            Self::Legacy(value) => value.stage_control(action, target, ar, wr),
            Self::Resource(_) => Err(SequenceError::UnsupportedAction),
        }
    }
    pub(super) fn stage_placement(
        &mut self,
        sequence: i32,
    ) -> Result<PreparedAction<'_>, SequenceError> {
        match self {
            Self::Legacy(value) => value.stage_placement(sequence),
            Self::Resource(value) => value.prepare_placement(sequence),
        }
    }
    pub(super) fn stage_receipt(
        &mut self,
        sequence: i32,
    ) -> Result<PreparedAction<'_>, SequenceError> {
        match self {
            Self::Legacy(value) => value.stage_receipt(sequence),
            Self::Resource(value) => value.prepare_receipt(sequence),
        }
    }
    pub(super) fn select(&mut self, selected: u8) -> Result<(), GameplaySliceError> {
        if let Self::Resource(value) = self {
            value
                .select_slot(selected)
                .map_err(|_| GameplaySliceError::Unsupported)?;
        }
        Ok(())
    }
}

impl<A: SessionAuthority> GameplaySlice<A> {
    pub fn mining_attempt(&self) -> Option<ironleaf_integration::mining_progress::TimedAttempt> {
        match &self.sequence {
            ActionTracking::Resource(progress) => progress.attempt(),
            ActionTracking::Legacy(_) => None,
        }
    }
    pub fn pending_mining_finish(
        &self,
    ) -> Option<(i32, ironleaf_integration::mining_progress::TimedAttempt)> {
        match &self.sequence {
            ActionTracking::Resource(progress) => progress.pending_finish(),
            ActionTracking::Legacy(_) => None,
        }
    }
    pub fn last_mining_action(&self) -> Option<MiningActionTrace> {
        self.last_mining_action
    }
    pub fn mining_actions(&self) -> u16 {
        self.mining_actions
    }
}
impl GameplaySlice {
    /// Complete original resource controller with explicit tool and stationary
    /// dropped-item projection. Native selection remains an independent choice.
    pub fn new_resource_motion(
        host: SliceHost,
        mapping: GameplayMapping,
        tool: ToolProjection,
        limits: GameplaySliceLimits,
        player_entity: i32,
    ) -> Result<Self, GameplaySliceError> {
        let config = host
            .resource_config()
            .ok_or(GameplaySliceError::Unsupported)?;
        if config.profile().resource_stack_limit()
            > u32::from(gameplay_inventory::MAXIMUM_STACK_COUNT)
            || tool.item != config.profile().tool()
            || tool.durability != config.profile().tool_durability()
            || tool.item_id < 0
            || tool.item_id == mapping.item_id
            || tool.item == mapping.item
            || player_entity <= 0
            || host.ground_items().len() > 256
        {
            return Err(GameplaySliceError::Mapping);
        }
        for item in host.ground_items() {
            Self::drop_identity(item.id, player_entity)?;
            Self::project_stack(mapping, Some(tool), Some(item.stack))?;
        }
        let snapshot = host
            .motion_snapshot()
            .ok_or(GameplaySliceError::Unsupported)?;
        let tick = host.motion_tick().ok_or(GameplaySliceError::Unsupported)?;
        let progress = MiningProgress::new(config.profile(), config.timing());
        let mut owner = Self::build(
            host,
            mapping,
            limits,
            Locomotion::Motion(MotionIngress::new(MotionStamp { snapshot, tick })),
            Some(progress),
            Some(tool),
        )?;
        owner.player_entity = player_entity;
        Ok(owner)
    }
}
impl<A: SessionAuthority> GameplaySlice<A> {
    /// Original stable per-ground-ID identity in this single-player chunk. The
    /// namespace UUID uses a custom-version nibble; it is not account identity.
    fn drop_identity(id: u64, player: i32) -> Result<(i32, [u8; 16]), GameplaySliceError> {
        let entity = i32::try_from(id)
            .ok()
            .and_then(|id| id.checked_add(16))
            .filter(|id| *id > 16 && *id != player)
            .ok_or(GameplaySliceError::Mapping)?;
        let mut uuid = [
            0x49, 0x72, 0x6f, 0x6e, 0x6c, 0x65, 0x8f, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        uuid[8..].copy_from_slice(&id.to_be_bytes());
        Ok((entity, uuid))
    }
    pub(super) fn drop_packets(
        mapping: GameplayMapping,
        tool: Option<ToolProjection>,
        item: ironleaf_sim::ground_items::GroundItem,
        player: i32,
    ) -> Result<[OutputPacket; 4], GameplaySliceError> {
        use ironleaf_java::item_entities::ItemEntityPacket as E;
        let (id, uuid) = Self::drop_identity(item.id, player)?;
        let stack = Self::project_stack(mapping, tool, Some(item.stack))?
            .ok_or(GameplaySliceError::Mapping)?;
        Ok([
            OutputPacket::entity(E::Bundle)?,
            OutputPacket::entity(E::Spawn {
                id,
                uuid,
                position: [
                    f64::from(item.position.x) + 0.5,
                    f64::from(item.position.y) + 0.25,
                    f64::from(item.position.z) + 0.5,
                ],
            })?,
            OutputPacket::entity(E::Stack { id, stack })?,
            OutputPacket::entity(E::Bundle)?,
        ])
    }
    /// Only trusted ticks schedule projection and pickup. At most one item is
    /// published or collected per call; a full/delayed/out-of-reach candidate
    /// changes nothing and cannot block the ordinary motion clock indefinitely.
    pub(super) fn resource_entities_tick(&mut self) -> Result<bool, GameplaySliceError> {
        use ironleaf_java::item_entities::ItemEntityPacket as E;
        for item in self
            .host
            .ground_items()
            .map_err(authority_motion)?
            .iter()
            .copied()
        {
            if !self.visible_drops[..self.visible_count].contains(&item.id) {
                if self.visible_count >= self.visible_drops.len() {
                    return Err(GameplaySliceError::Mapping);
                }
                let packets =
                    Self::drop_packets(self.mapping, self.tool, item, self.player_entity)?;
                self.visible_drops[self.visible_count] = item.id;
                self.visible_count += 1;
                self.install(&packets);
                return Ok(true);
            }
        }
        let mut ids = [0u64; 256];
        let n = self.host.ground_items().map_err(authority_motion)?.len();
        for (slot, item) in ids
            .iter_mut()
            .zip(self.host.ground_items().map_err(authority_motion)?)
        {
            *slot = item.id;
        }
        for ground_id in ids[..n].iter().copied() {
            let intent = self
                .host
                .pickup_intent(ground_id)
                .map_err(authority_motion)?;
            let state = self
                .peer
                .inventory_state
                .checked_add(1)
                .ok_or(GameplaySliceError::CounterOverflow)?;
            let cursor = self.host.cursor();
            let prepared = match &mut self.sequence {
                ActionTracking::Resource(progress) => self
                    .host
                    .prepare_resource_pickup_with_mining(progress, intent),
                ActionTracking::Legacy(_) => self.host.prepare_resource_pickup(intent),
            };
            let candidate = match prepared {
                Ok(value) => value,
                Err(AuthorityError::Model(FractionalError::Reach)) => continue,
                Err(AuthorityError::Model(FractionalError::Harvest(
                    ironleaf_integration::mining_harvest::HarvestError::Pickup(
                        ironleaf_integration::ground_pickup::PickupError::Ground(
                            ironleaf_sim::ground_items::GroundItemError::PickupDelayed { .. },
                        ),
                    ),
                ))) => continue,
                Err(AuthorityError::Model(FractionalError::Harvest(
                    ironleaf_integration::mining_harvest::HarvestError::Pickup(
                        ironleaf_integration::ground_pickup::PickupError::Inventory(
                            ironleaf_integration::actors::ActorPickupError::Full,
                        ),
                    ),
                ))) => continue,
                Err(error) => return Err(authority_motion(error)),
            };
            let report = candidate.report();
            let inventory = Self::snapshot_for(
                self.mapping,
                self.tool,
                self.limits.inventory,
                state,
                candidate.inventory(),
                cursor,
            )?;
            let (id, _) = Self::drop_identity(ground_id, self.player_entity)?;
            let mut packets = [OutputPacket::EMPTY; 5];
            packets[0] = OutputPacket::entity(E::Bundle)?;
            packets[1] = inventory;
            let length = if let Some(after) = report.after {
                let stack = Self::project_stack(self.mapping, self.tool, Some(after.stack))?
                    .ok_or(GameplaySliceError::Mapping)?;
                packets[2] = OutputPacket::entity(E::Stack { id, stack })?;
                packets[3] = OutputPacket::entity(E::Bundle)?;
                4
            } else {
                packets[2] = OutputPacket::entity(E::Collect {
                    id,
                    collector: self.player_entity,
                    amount: u8::try_from(report.removed.count())
                        .map_err(|_| GameplaySliceError::Mapping)?,
                })?;
                packets[3] = OutputPacket::entity(E::Remove { id })?;
                packets[4] = OutputPacket::entity(E::Bundle)?;
                5
            };
            candidate.commit();
            if report.after.is_none() {
                if let Some(index) = self.visible_drops[..self.visible_count]
                    .iter()
                    .position(|id| *id == ground_id)
                {
                    self.visible_count -= 1;
                    self.visible_drops[index] = self.visible_drops[self.visible_count];
                    self.visible_drops[self.visible_count] = 0;
                }
            }
            self.peer.inventory_state = state;
            self.install(&packets[..length]);
            return Ok(true);
        }
        Ok(false)
    }
}
impl GameplaySlice {
    /// Private trusted staging, using only the existing component-free item and
    /// block projectors. This cannot grant general resource/native admission.
    pub fn new_resource_hand_motion(
        host: SliceHost,
        mapping: GameplayMapping,
        limits: GameplaySliceLimits,
    ) -> Result<Self, GameplaySliceError> {
        let config = host
            .resource_config()
            .ok_or(GameplaySliceError::Unsupported)?;
        if !host.ground_items().is_empty() || config.profile().resource_stack_limit() > 8 {
            return Err(GameplaySliceError::Mapping);
        }
        let actor = host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?;
        for stack in actor
            .inventory
            .slots()
            .iter()
            .copied()
            .chain([host.cursor()])
        {
            Self::project_stack(mapping, None, stack)?;
        }
        let snapshot = host
            .motion_snapshot()
            .ok_or(GameplaySliceError::Unsupported)?;
        let tick = host.motion_tick().ok_or(GameplaySliceError::Unsupported)?;
        let progress = MiningProgress::new(config.profile(), config.timing());
        Self::build(
            host,
            mapping,
            limits,
            Locomotion::Motion(MotionIngress::new(MotionStamp { snapshot, tick })),
            Some(progress),
            None,
        )
    }
}
impl<A: SessionAuthority> GameplaySlice<A> {
    /// Both packet and trusted-tick finishes publish the same completely
    /// encoded transaction. Output admission precedes every world/item effect.
    fn publish_resource_harvest(
        &mut self,
        sequence: i32,
        target: BlockPos,
        delayed: bool,
    ) -> Result<ironleaf_integration::fractional_survival::FractionalAction, GameplaySliceError>
    {
        use ironleaf_java::item_entities::ItemEntityPacket as E;
        let intent = self
            .host
            .harvest_intent(sequence, target)
            .map_err(authority_motion)?;
        let packed = packed_position::pack(target.x, target.y, target.z)
            .map_err(|_| GameplaySliceError::Mapping)?;
        let block = OutputPacket::gameplay(
            ClientboundGameplay::BlockUpdate {
                packed_position: packed,
                state_id: self.mapping.default_id,
            },
            self.limits.gameplay,
        )?;
        let ar = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let tick = self
            .host
            .motion_tick()
            .ok_or(GameplaySliceError::Unsupported)?;
        let cursor = self.host.cursor();
        let ActionTracking::Resource(progress) = &mut self.sequence else {
            return Err(GameplaySliceError::Unsupported);
        };
        let candidate = if delayed {
            self.host.prepare_delayed_resource_harvest(progress, intent)
        } else {
            self.host.prepare_resource_harvest(progress, intent)
        }
        .map_err(authority_motion)?;
        let report = candidate.report();
        if self.tool.is_none() && (report.drop.is_some() || report.tool.is_some()) {
            return Err(GameplaySliceError::Mapping);
        }
        let mut packets = [OutputPacket::EMPTY; OUTBOX_SLOTS];
        let mut length = 1;
        packets[0] = block;
        let mut state = None;
        let mut published = None;
        if report.tool.is_some() {
            let next_state = self
                .peer
                .inventory_state
                .checked_add(1)
                .ok_or(GameplaySliceError::CounterOverflow)?;
            packets[0] = OutputPacket::entity(E::Bundle)?;
            packets[1] = block;
            packets[2] = Self::snapshot_for(
                self.mapping,
                self.tool,
                self.limits.inventory,
                next_state,
                candidate.inventory(),
                cursor,
            )?;
            length = 3;
            if let Some(drop) = report.drop {
                if self.visible_count >= self.visible_drops.len()
                    || self.visible_drops[..self.visible_count].contains(&drop.id)
                {
                    return Err(GameplaySliceError::Mapping);
                }
                let pair = Self::drop_packets(self.mapping, self.tool, drop, self.player_entity)?;
                packets[3] = pair[1];
                packets[4] = pair[2];
                length = 5;
                published = Some(drop.id);
            }
            packets[length] = OutputPacket::entity(E::Bundle)?;
            length += 1;
            state = Some(next_state);
        }
        let remaining_items =
            candidate.inventory().slots()[usize::from(self.selected)].map_or(0, Stack::count);
        let motion = candidate.motion();
        candidate.commit();
        if let Some(snapshot) = motion {
            if let Locomotion::Motion(ingress) = &mut self.locomotion {
                ingress.remember(MotionStamp { snapshot, tick });
            }
        }
        if let Some(state) = state {
            self.peer.inventory_state = state;
        }
        if let Some(id) = published {
            self.visible_drops[self.visible_count] = id;
            self.visible_count += 1;
        }
        self.install(&packets[..length]);
        Ok(
            ironleaf_integration::fractional_survival::FractionalAction {
                world: report.block,
                actor_revision: report.tool.map_or(ar, |tool| tool.revision),
                remaining_items,
            },
        )
    }
    /// A pending effect cannot manufacture another client sequence or clock.
    /// Invalidated custody is cancelled; output/capacity failures stay retryable.
    pub(super) fn resource_mining_tick(&mut self) -> Result<bool, GameplaySliceError> {
        use ironleaf_integration::mining_harvest::HarvestError;
        use ironleaf_integration::mining_progress::MiningRefusal;
        let ActionTracking::Resource(progress) = &mut self.sequence else {
            return Ok(false);
        };
        let Some((sequence, attempt)) = progress.pending_finish() else {
            return Ok(false);
        };
        if self.tool.is_some()
            && !progress.timing().supports_airborne()
            && self
                .host
                .motion_snapshot()
                .is_some_and(|state| !state.grounded)
        {
            progress.cancel();
            return Ok(false);
        }
        let Some(completion) = attempt.completion_at() else {
            return Err(GameplaySliceError::Unsupported);
        };
        if self
            .host
            .motion_tick()
            .ok_or(GameplaySliceError::Unsupported)?
            < completion
        {
            return Ok(false);
        }
        match self.publish_resource_harvest(sequence, attempt.custody().target, true) {
            Ok(_) => Ok(true),
            Err(GameplaySliceError::Motion(FractionalError::Reach))
            | Err(GameplaySliceError::Motion(FractionalError::Harvest(HarvestError::Mining(
                MiningRefusal::ActorUnavailable
                | MiningRefusal::HeldItem
                | MiningRefusal::Target
                | MiningRefusal::MissingAttempt
                | MiningRefusal::Sequence(_),
            )))) => {
                if let ActionTracking::Resource(progress) = &mut self.sequence {
                    progress.cancel();
                }
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }
    pub(super) fn resource_action(
        &mut self,
        value: gameplay::PlayerAction,
    ) -> Result<GameplayReport, GameplaySliceError> {
        use ironleaf_integration::mining_harvest::HarvestError;
        use ironleaf_integration::mining_progress::MiningRefusal;
        if value.sequence == 0 && matches!(value.action, 4..=8) {
            return self.unsequenced_action(value);
        }
        let p = packed_position::unpack(value.packed_position);
        let target = BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let unsequenced = value.sequence == 0 && matches!(value.action, 1 | 2 | 4..=8);
        if !unsequenced {
            drop(
                self.sequence
                    .stage_receipt(value.sequence)
                    .map_err(GameplaySliceError::Sequence)?,
            );
        }
        let current = self
            .block_id(target)
            .map(|id| self.update(value.packed_position, id))
            .transpose()?;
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
        let position = self.host.position();
        let mining_trace = if matches!(value.action, 0..=3) {
            Some(MiningActionTrace {
                action: value.action,
                sequence: value.sequence,
                tick: self.host.motion_tick(),
                selected: self.selected,
                held: self
                    .host
                    .actor()
                    .map_err(|_| GameplaySliceError::ActorUnavailable)?
                    .inventory
                    .slots()
                    .get(usize::from(self.selected))
                    .copied()
                    .flatten(),
                grounded: self.host.motion_snapshot().map(|s| s.grounded),
                attempt: match &self.sequence {
                    ActionTracking::Resource(p) => p.attempt(),
                    _ => None,
                },
                outcome: "observed",
                correction_pending: self.teleport.pending().is_some(),
            })
        } else {
            None
        };
        let ar = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let wr = self.host.editor().revision();
        let airborne = self.tool.is_some()
            && matches!(&self.sequence, ActionTracking::Resource(progress) if !progress.timing().supports_airborne())
            && self.host.motion_snapshot().is_some_and(|s| !s.grounded);
        let result = if matches!(value.action, 0 | 3) && airborne {
            Err(ActionRefusal::UnsupportedMiningConditions)
        } else if value.action == 3 {
            match self.publish_resource_harvest(value.sequence, target, false) {
                Ok(report) => Ok(Some(SliceOutcome::Broken(report))),
                Err(GameplaySliceError::Motion(FractionalError::Harvest(
                    HarvestError::Mining(MiningRefusal::NotReady),
                ))) => {
                    let ActionTracking::Resource(progress) = &mut self.sequence else {
                        return Err(GameplaySliceError::Unsupported);
                    };
                    if progress.attempt().and_then(|a| a.completion_at()).is_none() {
                        Err(ActionRefusal::Model(FractionalFailure {
                            error: FractionalError::Harvest(HarvestError::Mining(
                                MiningRefusal::NotReady,
                            )),
                            correction: position,
                        }))
                    } else {
                        match self.host.prepare_pending_mining_finish(
                            progress,
                            value.sequence,
                            target,
                        ) {
                            Ok(candidate) => candidate
                                .commit()
                                .map(|_| None)
                                .map_err(ActionRefusal::Mining),
                            Err(error) => Err(ActionRefusal::Model(authority_legacy_failure(
                                error, position,
                            ))),
                        }
                    }
                }
                Err(GameplaySliceError::Motion(error)) => {
                    Err(ActionRefusal::Model(FractionalFailure {
                        error,
                        correction: position,
                    }))
                }
                Err(error) => return Err(error),
            }
        } else {
            let ActionTracking::Resource(progress) = &mut self.sequence else {
                return Err(GameplaySliceError::Unsupported);
            };
            match value.action {
                0 => match self
                    .host
                    .prepare_mining_start(progress, value.sequence, target)
                {
                    Ok(candidate) => candidate
                        .commit()
                        .map(|_| None)
                        .map_err(ActionRefusal::Mining),
                    Err(error) => Err(ActionRefusal::Model(authority_legacy_failure(
                        error, position,
                    ))),
                },
                1 => match progress.prepare_direction(value.sequence, target, ar, wr) {
                    Ok(candidate) => candidate
                        .commit()
                        .map(|_| None)
                        .map_err(ActionRefusal::Mining),
                    Err(error) => Err(ActionRefusal::Sequence(error)),
                },
                2 => match self
                    .host
                    .prepare_mining_cancel(progress, value.sequence, target)
                {
                    Ok(candidate) => candidate
                        .commit()
                        .map(|_| None)
                        .map_err(ActionRefusal::Mining),
                    Err(AuthorityError::Sequence(error)) => Err(ActionRefusal::Sequence(error)),
                    Err(error) => Err(ActionRefusal::Model(authority_legacy_failure(
                        error, position,
                    ))),
                },
                _ => Err(ActionRefusal::Sequence(SequenceError::UnsupportedAction)),
            }
        };
        if result.is_err() && !unsequenced {
            let ActionTracking::Resource(progress) = &mut self.sequence else {
                return Err(GameplaySliceError::Unsupported);
            };
            if progress.last_sequence() != Some(value.sequence) {
                progress
                    .prepare_receipt(value.sequence)
                    .map_err(GameplaySliceError::Sequence)?
                    .commit();
            }
        }
        if let Some(mut trace) = mining_trace {
            trace.attempt = match &self.sequence {
                ActionTracking::Resource(p) => p.attempt().or(trace.attempt),
                _ => trace.attempt,
            };
            trace.outcome = match &result {
                Ok(Some(_)) => "broken",
                Ok(None) => "accepted",
                Err(ActionRefusal::UnsupportedMiningConditions) => "unsupported-context",
                Err(_) => "refused",
            };
            self.last_mining_action = Some(trace);
            self.mining_actions = self.mining_actions.saturating_add(1);
        }
        if self.peer.queued != 0 {
            return Ok(GameplayReport::Action {
                sequence: value.sequence,
                result,
            });
        }
        let mut packets = [OutputPacket::EMPTY; 2];
        let mut count = 0;
        if let Some(packet) = current.filter(|_| result.is_err()) {
            packets[count] = packet;
            count += 1;
        }
        if let Some((state, packet)) = inventory {
            self.peer.inventory_state = state;
            packets[count] = packet;
            count += 1;
        }
        if count != 0 {
            self.install(&packets[..count]);
        }
        Ok(GameplayReport::Action {
            sequence: value.sequence,
            result,
        })
    }
}

fn client_mining_refusal(error: ironleaf_integration::mining_progress::MiningRefusal) -> bool {
    use ironleaf_integration::{
        action_sequence::SequenceError as S, mining_progress::MiningRefusal as M,
    };
    matches!(
        error,
        M::HeldItem
            | M::Boundary
            | M::Reach
            | M::Target
            | M::MissingAttempt
            | M::NotReady
            | M::DelayedUnavailable
            | M::Sequence(S::MissingAttempt | S::TargetMismatch)
    )
}
fn client_controlled_action_refusal(
    error: &ironleaf_integration::fractional_survival::ControlledError,
) -> bool {
    use ironleaf_integration::fractional_survival::{ControlledError as C, FractionalError as F};
    match error {
        C::Reach | C::Target | C::Tool | C::Table | C::Context => true,
        C::Fractional(
            F::Reach | F::Boundary | F::Collision | F::Occupied | F::GroundHeight | F::ActionLimit,
        ) => true,
        C::Mining(error) => client_mining_refusal(*error),
        _ => false,
    }
}
fn commit_controlled_mining(
    candidate: ironleaf_integration::mining_progress::PreparedMiningChange<'_>,
) -> Result<Result<(), ironleaf_integration::mining_progress::MiningRefusal>, GameplaySliceError> {
    if let Err(error) = candidate.outcome() {
        if !client_mining_refusal(error) {
            return Err(GameplaySliceError::Controlled(
                ironleaf_integration::fractional_survival::ControlledError::Mining(error),
            ));
        }
    }
    Ok(candidate.commit().map(|_| ()))
}
#[derive(Clone, Copy)]
enum ControlledEffect {
    Harvest {
        sequence: Option<i32>,
        target: BlockPos,
    },
    Placement {
        sequence: i32,
        support: BlockPos,
        face: u8,
        offhand: bool,
    },
    Pickup(u64),
}
impl<A: SessionAuthority> GameplaySlice<A> {
    /// Original model guard, one menu publication and the existing outbox. All
    /// world/inventory/entity bytes precede either consuming owner commit.
    fn controlled_effect(
        &mut self,
        effect: ControlledEffect,
    ) -> Result<
        Option<ironleaf_integration::fractional_survival::FractionalAction>,
        GameplaySliceError,
    > {
        use ironleaf_java::item_entities::ItemEntityPacket as E;
        let request = self.host.controlled_request().map_err(authority_motion)?;
        let view = self
            .host
            .borrow_controlled_snapshot()
            .map_err(authority_motion)?;
        let mut before = [None; 256];
        if view.ground().items().len() > before.len() {
            return Err(GameplaySliceError::Mapping);
        }
        for (slot, item) in before.iter_mut().zip(view.ground().items()) {
            *slot = Some(*item);
        }
        let old_position = self.host.position();
        let tick = self
            .host
            .motion_tick()
            .ok_or(GameplaySliceError::Unsupported)?;
        drop(view);
        let controlled = self
            .controlled
            .as_mut()
            .ok_or(GameplaySliceError::Unsupported)?;
        let stamp = controlled
            .binding
            .current()
            .map_err(|_| GameplaySliceError::Mapping)?;
        let ActionTracking::Resource(progress) = &mut self.sequence else {
            return Err(GameplaySliceError::Unsupported);
        };
        let candidate = match effect {
            ControlledEffect::Harvest { sequence, target } => self
                .host
                .prepare_controlled_harvest(progress, request, sequence, target),
            ControlledEffect::Placement {
                sequence,
                support,
                face,
                offhand,
            } => self
                .host
                .prepare_controlled_placement(progress, request, sequence, support, face, offhand),
            ControlledEffect::Pickup(id) => {
                self.host.prepare_controlled_pickup(progress, request, id)
            }
        }
        .map_err(authority_motion)?;
        require_single_ground_change(&before, candidate.ground())?;
        let projection = if stamp.kind() == ControlledMenuKind::Recovery {
            controlled.bindings.project_recovery_prepared(&candidate)
        } else {
            controlled.bindings.project_prepared(&candidate)
        }
        .map_err(|_| GameplaySliceError::Mapping)?;
        let publication = controlled
            .binding
            .prepare_publication(stamp)
            .map_err(|_| GameplaySliceError::Mapping)?;
        let next = publication.publication();
        let mut packets = [OutputPacket::EMPTY; OUTBOX_SLOTS];
        require_packet_room(0, 2)?;
        packets[0] = OutputPacket::entity(E::Bundle)?;
        packets[1] = Self::controlled_content(&projection, next, self.limits.inventory)?;
        let mut count = 2;
        let event = candidate.block_event();
        if let Some(event) = event {
            let ironleaf_sim::BlockOutcome::Applied { current, .. } = event.outcome else {
                return Err(GameplaySliceError::Mapping);
            };
            let packed =
                packed_position::pack(event.position.x, event.position.y, event.position.z)
                    .map_err(|_| GameplaySliceError::Mapping)?;
            require_packet_room(count, 1)?;
            packets[count] = OutputPacket::gameplay(
                ClientboundGameplay::BlockUpdate {
                    packed_position: packed,
                    state_id: controlled
                        .bindings
                        .block_id(current)
                        .map_err(|_| GameplaySliceError::Mapping)?,
                },
                self.limits.gameplay,
            )?;
            count += 1;
        }
        let mut visible = self.visible_drops;
        let mut visible_count = self.visible_count;
        for old in before.iter().flatten() {
            let after = candidate.ground().iter().find(|item| item.id == old.id);
            if after == Some(old) {
                continue;
            }
            if !visible[..visible_count].contains(&old.id) {
                continue;
            }
            let (id, _) = Self::drop_identity(old.id, self.player_entity)?;
            if let Some(after) = after {
                require_packet_room(count, 1)?;
                packets[count] = OutputPacket::entity(E::Stack {
                    id,
                    stack: controlled
                        .bindings
                        .stack(after.stack)
                        .map_err(|_| GameplaySliceError::Mapping)?,
                })?;
                count += 1;
            } else {
                require_packet_room(count, 2)?;
                packets[count] = OutputPacket::entity(E::Collect {
                    id,
                    collector: self.player_entity,
                    amount: u8::try_from(old.stack.count())
                        .map_err(|_| GameplaySliceError::Mapping)?,
                })?;
                packets[count + 1] = OutputPacket::entity(E::Remove { id })?;
                count += 2;
                let index = visible[..visible_count]
                    .iter()
                    .position(|value| *value == old.id)
                    .ok_or(GameplaySliceError::Mapping)?;
                visible_count -= 1;
                visible[index] = visible[visible_count];
                visible[visible_count] = 0;
            }
        }
        for item in candidate.ground() {
            if before.iter().flatten().any(|old| old.id == item.id) {
                continue;
            }
            if visible_count >= visible.len() || visible[..visible_count].contains(&item.id) {
                return Err(GameplaySliceError::Mapping);
            }
            let (id, uuid) = Self::drop_identity(item.id, self.player_entity)?;
            require_packet_room(count, 2)?;
            packets[count] = OutputPacket::entity(E::Spawn {
                id,
                uuid,
                position: [
                    f64::from(item.position.x) + 0.5,
                    f64::from(item.position.y) + 0.25,
                    f64::from(item.position.z) + 0.5,
                ],
            })?;
            packets[count + 1] = OutputPacket::entity(E::Stack {
                id,
                stack: controlled
                    .bindings
                    .stack(item.stack)
                    .map_err(|_| GameplaySliceError::Mapping)?,
            })?;
            count += 2;
            visible[visible_count] = item.id;
            visible_count += 1;
        }
        require_packet_room(count, 1)?;
        packets[count] = OutputPacket::entity(E::Bundle)?;
        count += 1;
        let motion = candidate.motion();
        if motion.is_some_and(|motion| {
            motion.position.map(f64::to_bits) != old_position.map(f64::to_bits)
        }) {
            return Err(GameplaySliceError::Unsupported);
        }
        let remaining_items =
            candidate.inventory().slots()[usize::from(self.selected)].map_or(0, Stack::count);
        let actor_revision = candidate.actor_report().revision;
        candidate.commit();
        publication.commit();
        if let (Some(snapshot), Locomotion::Motion(ingress)) = (motion, &mut self.locomotion) {
            ingress.remember(MotionStamp { snapshot, tick });
        }
        self.visible_drops = visible;
        self.visible_count = visible_count;
        self.peer.inventory_state = next.state_id();
        *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
        self.install(&packets[..count]);
        Ok(event.map(
            |world| ironleaf_integration::fractional_survival::FractionalAction {
                world,
                actor_revision,
                remaining_items,
            },
        ))
    }
    pub(super) fn controlled_entities_tick(&mut self) -> Result<bool, GameplaySliceError> {
        use ironleaf_java::item_entities::ItemEntityPacket as E;
        let view = self
            .host
            .borrow_controlled_snapshot()
            .map_err(authority_motion)?;
        let mut ids = [0; 256];
        let count = view.ground().items().len();
        if count > ids.len() {
            return Err(GameplaySliceError::Mapping);
        }
        for (slot, item) in ids.iter_mut().zip(view.ground().items()) {
            *slot = item.id;
        }
        for item in view.ground().items() {
            if self.visible_drops[..self.visible_count].contains(&item.id) {
                continue;
            }
            if self.visible_count >= self.visible_drops.len() {
                return Err(GameplaySliceError::Mapping);
            }
            let (id, uuid) = Self::drop_identity(item.id, self.player_entity)?;
            let stack = self
                .controlled
                .as_ref()
                .ok_or(GameplaySliceError::Unsupported)?
                .bindings
                .stack(item.stack)
                .map_err(|_| GameplaySliceError::Mapping)?;
            let packets = [
                OutputPacket::entity(E::Bundle)?,
                OutputPacket::entity(E::Spawn {
                    id,
                    uuid,
                    position: [
                        f64::from(item.position.x) + 0.5,
                        f64::from(item.position.y) + 0.25,
                        f64::from(item.position.z) + 0.5,
                    ],
                })?,
                OutputPacket::entity(E::Stack { id, stack })?,
                OutputPacket::entity(E::Bundle)?,
            ];
            let ground_id = item.id;
            drop(view);
            self.visible_drops[self.visible_count] = ground_id;
            self.visible_count += 1;
            self.install(&packets);
            return Ok(true);
        }
        drop(view);
        for id in ids[..count].iter().copied() {
            match self.controlled_effect(ControlledEffect::Pickup(id)) {
                Ok(_) => return Ok(true),
                Err(GameplaySliceError::Controlled(
                    ironleaf_integration::fractional_survival::ControlledError::Reach
                    | ironleaf_integration::fractional_survival::ControlledError::Inventory(
                        ironleaf_sim::inventory::InventoryError::CountCapacity,
                    )
                    | ironleaf_integration::fractional_survival::ControlledError::Ground(
                        ironleaf_sim::ground_items::GroundItemError::PickupDelayed { .. },
                    ),
                )) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(false)
    }
    pub(super) fn controlled_mining_tick(&mut self) -> Result<bool, GameplaySliceError> {
        let ActionTracking::Resource(progress) = &self.sequence else {
            return Ok(false);
        };
        let Some((_, attempt)) = progress.pending_finish() else {
            return Ok(false);
        };
        if attempt
            .completion_at()
            .is_none_or(|at| self.host.motion_tick().is_none_or(|tick| tick < at))
        {
            return Ok(false);
        }
        match self.controlled_effect(ControlledEffect::Harvest {
            sequence: None,
            target: attempt.custody().target,
        }) {
            Ok(_) => Ok(true),
            Err(GameplaySliceError::Controlled(error))
                if client_controlled_action_refusal(&error)
                    && !matches!(
                        error,
                        ironleaf_integration::fractional_survival::ControlledError::Mining(
                            ironleaf_integration::mining_progress::MiningRefusal::NotReady
                        )
                    ) =>
            {
                self.sequence.cancel_mining();
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }
    pub(super) fn controlled_action(
        &mut self,
        value: gameplay::PlayerAction,
    ) -> Result<GameplayReport, GameplaySliceError> {
        // This hand control has no block prediction/receipt. In particular its
        // packet position cannot select an inventory slot or earn a dig ACK.
        if value.action == 7 && value.sequence == 0 {
            return self.controlled_hand_swap();
        }
        let p = packed_position::unpack(value.packed_position);
        let target = BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let current = self
            .block_id(target)
            .map(|id| self.update(value.packed_position, id))
            .transpose()?;
        let result = if value.action == 3 {
            match self.controlled_effect(ControlledEffect::Harvest {
                sequence: Some(value.sequence),
                target,
            }) {
                Ok(action) => Ok(action.map(SliceOutcome::Broken)),
                Err(GameplaySliceError::Controlled(
                    ironleaf_integration::fractional_survival::ControlledError::Mining(
                        ironleaf_integration::mining_progress::MiningRefusal::NotReady,
                    ),
                )) => {
                    let ActionTracking::Resource(progress) = &mut self.sequence else {
                        return Err(GameplaySliceError::Unsupported);
                    };
                    let candidate = self
                        .host
                        .prepare_controlled_pending_finish(progress, value.sequence, target)
                        .map_err(authority_motion)?;
                    commit_controlled_mining(candidate)?
                        .map(|_| None)
                        .map_err(ActionRefusal::Mining)
                }
                Err(GameplaySliceError::Controlled(error))
                    if client_controlled_action_refusal(&error) =>
                {
                    Err(ActionRefusal::Controlled(error))
                }
                Err(error) => return Err(error),
            }
        } else if matches!(value.action, 0..=2) {
            let ar = self.host.actor().map_err(authority_motion)?.revision;
            let wr = self.host.editor().revision();
            let ActionTracking::Resource(progress) = &mut self.sequence else {
                return Err(GameplaySliceError::Unsupported);
            };
            match value.action {
                0 => commit_controlled_mining(
                    self.host
                        .prepare_controlled_start_in_motion(progress, value.sequence, target)
                        .map_err(authority_motion)?,
                )?
                .map(|_| None)
                .map_err(ActionRefusal::Mining),
                1 => commit_controlled_mining(
                    progress
                        .prepare_direction(value.sequence, target, ar, wr)
                        .map_err(GameplaySliceError::Sequence)?,
                )?
                .map(|_| None)
                .map_err(ActionRefusal::Mining),
                2 => commit_controlled_mining(
                    self.host
                        .prepare_controlled_cancel(progress, value.sequence, target)
                        .map_err(authority_motion)?,
                )?
                .map(|_| None)
                .map_err(ActionRefusal::Mining),
                _ => unreachable!(),
            }
        } else {
            Err(ActionRefusal::UnsupportedItemUse)
        };
        if result.is_err() {
            let receipted = matches!(&self.sequence, ActionTracking::Resource(progress) if progress.last_sequence() == Some(value.sequence));
            if value.sequence > 0 && !receipted {
                self.sequence
                    .stage_receipt(value.sequence)
                    .map_err(GameplaySliceError::Sequence)?
                    .commit();
            }
            if let Some(packet) = current {
                self.install(&[packet]);
            }
        }
        Ok(GameplayReport::Action {
            sequence: value.sequence,
            result,
        })
    }
    fn controlled_hand_swap(&mut self) -> Result<GameplayReport, GameplaySliceError> {
        let player = self
            .controlled
            .as_ref()
            .ok_or(GameplaySliceError::Unsupported)?
            .binding
            .current()
            .map_err(|_| GameplaySliceError::Mapping)?
            .kind()
            == ControlledMenuKind::Player;
        let context = self
            .host
            .borrow_controlled_snapshot()
            .map_err(authority_motion)?
            .context();
        if !player
            || context != ControlledMenuContext::Player
            || self.teleport.pending().is_some()
            || self.close_pending
            || self.peer.inventory_drag.is_some()
        {
            // Preserve the pending correction/menu/gesture and all legitimate
            // inventory, mining and sequence custody. No publication on refusal.
            return Ok(GameplayReport::Action {
                sequence: 0,
                result: Err(ActionRefusal::UnsupportedItemUse),
            });
        }
        self.controlled_transact_inventory(
            ControlledAction::Inventory(InventoryAction::SwapOffhand {
                slot: usize::from(self.selected),
            }),
            None,
        )?;
        Ok(GameplayReport::Action {
            sequence: 0,
            result: Ok(None),
        })
    }
    pub(super) fn controlled_placement(
        &mut self,
        value: gameplay::UseItemOn,
    ) -> Result<GameplayReport, GameplaySliceError> {
        drop(
            self.sequence
                .stage_placement(value.sequence)
                .map_err(GameplaySliceError::Sequence)?,
        );
        let p = packed_position::unpack(value.packed_position);
        let support = BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        if value.hand > 1 || value.world_border_hit {
            return Err(GameplaySliceError::Unsupported);
        }
        let view = self
            .host
            .borrow_controlled_snapshot()
            .map_err(authority_motion)?;
        let either_held = [usize::from(self.selected), 40]
            .iter()
            .any(|slot| view.actor().inventory.slots()[*slot].is_some());
        let opens = value.hand == 0
            && !(self.locomotion.controls().crouching && either_held)
            && view.world().block(support).ok() == Some(view.config().profile().states()[5])
            && view.context() == ControlledMenuContext::Player;
        drop(view);
        if opens {
            return self.controlled_open_table(support, value.sequence);
        }
        match self.controlled_effect(ControlledEffect::Placement {
            sequence: value.sequence,
            support,
            face: value.face,
            offhand: value.hand == 1,
        }) {
            Ok(action) => Ok(GameplayReport::Action {
                sequence: value.sequence,
                result: Ok(action.map(SliceOutcome::Placed)),
            }),
            Err(GameplaySliceError::Controlled(error))
                if client_controlled_action_refusal(&error) =>
            {
                // Correction derives from current authoritative cells, never the
                // intended replacement. Sequence publication follows encoding.
                let inventory = self.snapshot(self.peer.inventory_state, self.count()?)?;
                let hit = self
                    .block_id(support)
                    .map(|id| self.update(value.packed_position, id))
                    .transpose()?;
                self.sequence
                    .stage_receipt(value.sequence)
                    .map_err(GameplaySliceError::Sequence)?
                    .commit();
                if let Some(hit) = hit {
                    self.install(&[hit, inventory]);
                } else {
                    self.install(&[inventory]);
                }
                Ok(GameplayReport::Action {
                    sequence: value.sequence,
                    result: Err(ActionRefusal::Controlled(error)),
                })
            }
            Err(error) => Err(error),
        }
    }
    fn controlled_open_table(
        &mut self,
        target: BlockPos,
        sequence: i32,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let request = self.host.controlled_request().map_err(authority_motion)?;
        let controlled = self
            .controlled
            .as_mut()
            .ok_or(GameplaySliceError::Unsupported)?;
        let stamp = controlled
            .binding
            .current()
            .map_err(|_| GameplaySliceError::Mapping)?;
        if stamp.kind() != ControlledMenuKind::Player {
            return Err(GameplaySliceError::Unsupported);
        }
        let candidate = self
            .host
            .prepare_controlled_inventory(request, ControlledAction::OpenTable(target))
            .map_err(authority_motion)?;
        let projection = controlled
            .bindings
            .project_prepared(&candidate)
            .map_err(|_| GameplaySliceError::Mapping)?;
        let publication = controlled
            .binding
            .prepare_open_table(stamp)
            .map_err(|_| GameplaySliceError::Mapping)?;
        let next = publication.publication();
        let open = controlled.wire.lifecycle(next, true)?;
        let inventory = Self::controlled_content(&projection, next, self.limits.inventory)?;
        let receipt = self
            .sequence
            .stage_receipt(sequence)
            .map_err(GameplaySliceError::Sequence)?;
        candidate.commit();
        publication.commit();
        receipt.commit();
        self.sequence.cancel_mining();
        self.peer.inventory_state = next.state_id();
        *self.peer.inventory_clicks = InventoryClickHistory::EMPTY;
        self.install(&[open, inventory]);
        Ok(GameplayReport::Action {
            sequence,
            result: Ok(None),
        })
    }
}

#[cfg(test)]
mod controlled_packet_bounds_tests {
    use super::*;
    use ironleaf_sim::ground_items::GroundItem;

    fn item(id: u64) -> Result<GroundItem, String> {
        Ok(GroundItem {
            id,
            position: BlockPos { x: 1, y: 1, z: 1 },
            stack: Stack::new(ItemId(23), 1).map_err(|error| format!("{error:?}"))?,
            available_at: 0,
        })
    }

    #[test]
    fn multi_item_candidate_refuses_before_output_and_single_changes_fit() -> Result<(), String> {
        let first = item(1)?;
        let second = item(2)?;
        let before = [Some(first), Some(second)];
        assert!(require_single_ground_change(&before, &[first, second]).is_ok());
        assert!(require_single_ground_change(&before, &[first]).is_ok());
        assert!(require_single_ground_change(&before, &[]).is_err());
        assert!(require_single_ground_change(&[], &[first, second]).is_err());
        assert!(require_single_ground_change(&[Some(first)], &[second]).is_err());
        assert!(require_packet_room(OUTBOX_SLOTS - 2, 2).is_ok());
        assert!(require_packet_room(OUTBOX_SLOTS - 1, 2).is_err());
        assert!(require_packet_room(usize::MAX, 1).is_err());
        Ok(())
    }
}
