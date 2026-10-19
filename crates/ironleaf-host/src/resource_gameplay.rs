//! Explicit hand-only resource projection over existing original host codecs.
//! Tools, ground entities and native admission remain unavailable in this mode.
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
            Self::project_stack(mapping, stack)?;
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
        let ActionTracking::Resource(progress) = &mut self.sequence else {
            return Err(GameplaySliceError::Unsupported);
        };
        let mut changed = false;
        let mut replacement_motion = None;
        let mut success = None;
        let result = match value.action {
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
                        if candidate.report().drop.is_some() || candidate.report().tool.is_some() {
                            return Err(GameplaySliceError::Mapping);
                        }
                        let report = candidate.report();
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
                                actor_revision: ar,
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
