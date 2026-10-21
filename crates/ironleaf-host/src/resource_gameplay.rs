//! Explicit resource projection over existing original guarded host models.
//! Hand-only and finite tool/drop modes have separate constructors; native
//! admission remains an independent caller responsibility.
use super::*;
use ironleaf_integration::{
    action_sequence::{PreparedAction, PreparedControl},
    mining_progress::MiningProgress,
};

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
        for item in self.host.ground_items().map_err(authority_motion)?.iter().copied() {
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
        for (slot, item) in ids.iter_mut().zip(self.host.ground_items().map_err(authority_motion)?) {
            *slot = item.id;
        }
        for ground_id in ids[..n].iter().copied() {
            let intent = self
                .host
                .pickup_intent(ground_id)
                .map_err(authority_motion)?;
            let state = self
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
            self.inventory_state = state;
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
            self.inventory_state = state;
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
                            Err(error) => Err(ActionRefusal::Model(authority_legacy_failure(error, position))),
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
                    Err(error) => Err(ActionRefusal::Model(authority_legacy_failure(error, position))),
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
                    Err(error) => Err(ActionRefusal::Model(authority_legacy_failure(error, position))),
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
        if self.queued != 0 {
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
            self.inventory_state = state;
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
