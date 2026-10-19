//! Explicit resource projection over existing original guarded host models.
//! Hand-only and finite tool/drop modes have separate constructors; native
//! admission remains an independent caller responsibility.
use super::*;
use ironleaf_integration::{
    action_sequence::{PreparedAction, PreparedControl},
    mining_progress::MiningProgress,
};

#[derive(Debug)]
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
        if config.profile().resource_stack_limit() > 8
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
    fn drop_packets(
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
        for item in self.host.ground_items().iter().copied() {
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
        let n = self.host.ground_items().len();
        for (slot, item) in ids.iter_mut().zip(self.host.ground_items()) {
            *slot = item.id;
        }
        for ground_id in ids[..n].iter().copied() {
            let intent = self
                .host
                .pickup_intent(ground_id)
                .map_err(GameplaySliceError::Motion)?;
            let state = self
                .inventory_state
                .checked_add(1)
                .ok_or(GameplaySliceError::CounterOverflow)?;
            let cursor = self.host.cursor();
            let candidate = match self.host.prepare_resource_pickup(intent) {
                Ok(value) => value,
                Err(FractionalError::Reach) => continue,
                Err(FractionalError::Harvest(
                    ironleaf_integration::mining_harvest::HarvestError::Pickup(
                        ironleaf_integration::ground_pickup::PickupError::Ground(
                            ironleaf_sim::ground_items::GroundItemError::PickupDelayed { .. },
                        ),
                    ),
                )) => continue,
                Err(FractionalError::Harvest(
                    ironleaf_integration::mining_harvest::HarvestError::Pickup(
                        ironleaf_integration::ground_pickup::PickupError::Inventory(
                            ironleaf_integration::actors::ActorPickupError::Full,
                        ),
                    ),
                )) => continue,
                Err(error) => return Err(GameplaySliceError::Motion(error)),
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

    pub(super) fn resource_action(
        &mut self,
        value: gameplay::PlayerAction,
    ) -> Result<GameplayReport, GameplaySliceError> {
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
        let ar = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let wr = self.host.editor().revision();
        let motion_tick = self
            .host
            .motion_tick()
            .ok_or(GameplaySliceError::Unsupported)?;
        let cursor = self.host.cursor();
        let airborne =
            self.tool.is_some() && self.host.motion_snapshot().is_some_and(|s| !s.grounded);
        let ActionTracking::Resource(progress) = &mut self.sequence else {
            return Err(GameplaySliceError::Unsupported);
        };
        let mut changed = false;
        let mut replacement_motion = None;
        let mut success = None;
        let mut harvest_packets = [OutputPacket::EMPTY; OUTBOX_SLOTS];
        let mut harvest_count = 0;
        let mut harvest_state = None;
        let mut published_drop = None;
        let result = match value.action {
            0 | 3 if airborne => Err(ActionRefusal::UnsupportedMiningConditions),
            0 => match self
                .host
                .prepare_mining_start(progress, value.sequence, target)
            {
                Ok(candidate) => candidate
                    .commit()
                    .map(|_| None)
                    .map_err(ActionRefusal::Mining),
                Err(error) => Err(ActionRefusal::Model(FractionalFailure {
                    error,
                    correction: position,
                })),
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
                Err(error) => Err(ActionRefusal::Sequence(error)),
            },
            3 => {
                let intent = self
                    .host
                    .harvest_intent(value.sequence, target)
                    .map_err(GameplaySliceError::Motion)?;
                // Existing block encoding is the whole successful hand-only plan.
                let packet = OutputPacket::gameplay(
                    ClientboundGameplay::BlockUpdate {
                        packed_position: value.packed_position,
                        state_id: self.mapping.default_id,
                    },
                    self.limits.gameplay,
                )?;
                match self.host.prepare_resource_harvest(progress, intent) {
                    Ok(candidate) => {
                        if self.tool.is_none()
                            && (candidate.report().drop.is_some()
                                || candidate.report().tool.is_some())
                        {
                            return Err(GameplaySliceError::Mapping);
                        }
                        let report = candidate.report();
                        if report.tool.is_some() {
                            let state = self
                                .inventory_state
                                .checked_add(1)
                                .ok_or(GameplaySliceError::CounterOverflow)?;
                            harvest_packets[0] = OutputPacket::entity(
                                ironleaf_java::item_entities::ItemEntityPacket::Bundle,
                            )?;
                            harvest_packets[1] = packet;
                            harvest_packets[2] = Self::snapshot_for(
                                self.mapping,
                                self.tool,
                                self.limits.inventory,
                                state,
                                candidate.inventory(),
                                cursor,
                            )?;
                            harvest_count = 3;
                            if let Some(drop) = report.drop {
                                if self.visible_count >= self.visible_drops.len()
                                    || self.visible_drops[..self.visible_count].contains(&drop.id)
                                {
                                    return Err(GameplaySliceError::Mapping);
                                }
                                let pairing = Self::drop_packets(
                                    self.mapping,
                                    self.tool,
                                    drop,
                                    self.player_entity,
                                )?;
                                harvest_packets[3] = pairing[1];
                                harvest_packets[4] = pairing[2];
                                harvest_count = 5;
                                published_drop = Some(drop.id);
                            }
                            harvest_packets[harvest_count] = OutputPacket::entity(
                                ironleaf_java::item_entities::ItemEntityPacket::Bundle,
                            )?;
                            harvest_count += 1;
                            harvest_state = Some(state);
                        }
                        let remaining_items = candidate.inventory().slots()
                            [usize::from(self.selected)]
                        .map_or(0, Stack::count);
                        replacement_motion = candidate.motion();
                        candidate.commit();
                        changed = true;
                        success = Some(packet);
                        Ok(Some(SliceOutcome::Broken(
                            ironleaf_integration::fractional_survival::FractionalAction {
                                world: report.block,
                                actor_revision: report.tool.map_or(ar, |tool| tool.revision),
                                remaining_items,
                            },
                        )))
                    }
                    Err(error) => Err(ActionRefusal::Model(FractionalFailure {
                        error,
                        correction: position,
                    })),
                }
            }
            _ => Err(ActionRefusal::Sequence(SequenceError::UnsupportedAction)),
        };
        if result.is_err() && !unsequenced {
            // Some model refusals staged no receipt; a successful start refusal
            // already did. Never accept the same early finish after more ticks.
            if progress.last_sequence() != Some(value.sequence) {
                progress
                    .prepare_receipt(value.sequence)
                    .map_err(GameplaySliceError::Sequence)?
                    .commit();
            }
        }
        if let Some(snapshot) = replacement_motion {
            if let Locomotion::Motion(ingress) = &mut self.locomotion {
                ingress.remember(MotionStamp {
                    snapshot,
                    tick: motion_tick,
                });
            }
        }
        if harvest_count != 0 {
            if let Some(state) = harvest_state {
                self.inventory_state = state;
            }
            if let Some(id) = published_drop {
                self.visible_drops[self.visible_count] = id;
                self.visible_count += 1;
            }
            self.install(&harvest_packets[..harvest_count]);
            return Ok(GameplayReport::Action {
                sequence: value.sequence,
                result,
            });
        }
        let mut packets = [OutputPacket::EMPTY; 2];
        let mut count = 0;
        if let Some(packet) = if changed {
            success
        } else {
            current.filter(|_| result.is_err())
        } {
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
