//! Explicit resource projection over existing original guarded host models.
//! Hand-only and finite tool/drop modes have separate constructors; native
//! admission remains an independent caller responsibility.
use super::*;
use ironleaf_integration::{
    action_sequence::{PreparedAction, PreparedControl},
    mining_progress::MiningProgress,
};

// Private finite publication adapter for the same peer. The nested variant is
// reborrowed from the enclosing resource action; no packet or model guard escapes.
enum ResourceSink<'s, 'p> {
    Direct(&'s mut ironleaf_integration::peer_inventory::HostPeerProtocol),
    Nested(&'s mut ironleaf_integration::peer_inventory::PreparedResourceAction<'p>),
}
enum ResourceOutput<'a> {
    Direct(ironleaf_integration::peer_inventory::PreparedHostPublication<'a>),
    Nested(ironleaf_integration::peer_inventory::PreparedResourceChild<'a>),
}
impl ResourceOutput<'_> {
    fn publish(self) {
        match self {
            Self::Direct(p) => p.publish(),
            Self::Nested(p) => p.publish(),
        }
    }
}
impl ResourceSink<'_, '_> {
    fn next_inventory_state(&self) -> Result<i32, GameplaySliceError> {
        match self {
            Self::Direct(p) => p.next_inventory_state(),
            Self::Nested(p) => p.next_inventory_state(),
        }
        .map_err(publication_error)
    }
    fn harvest(
        &mut self,
        block: ironleaf_integration::peer_inventory::BlockProjection,
        content: Option<ContainerContent>,
        drop: Option<ironleaf_integration::peer_inventory::SpawnProjection>,
        gl: GameplayLimits,
        il: InventoryLimits,
    ) -> Result<ResourceOutput<'_>, GameplaySliceError> {
        match self {
            Self::Direct(p) => p
                .prepare_harvest(block, content, drop, gl, il)
                .map(ResourceOutput::Direct),
            Self::Nested(p) => p
                .prepare_harvest(block, content, drop, gl, il)
                .map(ResourceOutput::Nested),
        }
        .map_err(publication_error)
    }
    fn controlled(
        &mut self,
        stamp: ControlledMenuPublication,
        projection: &ControlledMenuProjection,
        block: Option<ironleaf_integration::peer_inventory::BlockProjection>,
        ground: ironleaf_integration::peer_inventory::GroundDelta,
        gl: GameplayLimits,
        il: InventoryLimits,
    ) -> Result<ResourceOutput<'_>, GameplaySliceError> {
        match self {
            Self::Direct(p) => p
                .prepare_controlled_effect(stamp, projection, block, ground, gl, il)
                .map(ResourceOutput::Direct),
            Self::Nested(p) => p
                .prepare_controlled_effect(stamp, projection, block, ground, gl, il)
                .map(ResourceOutput::Nested),
        }
        .map_err(publication_error)
    }
}
struct ResourceFields<'a, A: SessionAuthority> {
    host: &'a mut A,
    controlled: &'a mut Option<ControlledProtocol>,
    locomotion: &'a mut Locomotion,
    sequence: &'a mut ActionTracking,
    visible: &'a mut ironleaf_integration::peer_inventory::VisibleItems,
    mapping: GameplayMapping,
    tool: Option<ToolProjection>,
    limits: GameplaySliceLimits,
    selected: u8,
}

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
            ironleaf_integration::peer_inventory::VisibleItems::validate_identity(
                item.id,
                player_entity,
            )
            .map_err(|_| GameplaySliceError::Mapping)?;
            Self::project_stack(mapping, Some(tool), Some(item.stack))?;
        }
        let snapshot = host
            .motion_snapshot()
            .ok_or(GameplaySliceError::Unsupported)?;
        let tick = host.motion_tick().ok_or(GameplaySliceError::Unsupported)?;
        let progress = MiningProgress::new(config.profile(), config.timing());
        Self::build_mode(
            host,
            mapping,
            limits,
            Locomotion::Motion(MotionIngress::new(MotionStamp { snapshot, tick })),
            Some(progress),
            Some(tool),
            None,
            None,
            player_entity,
        )
    }
}
impl<A: SessionAuthority> GameplaySlice<A> {
    /// Only trusted ticks schedule projection and pickup. At most one item is
    /// published or collected per call; a full/delayed/out-of-reach candidate
    /// changes nothing and cannot block the ordinary motion clock indefinitely.
    pub(super) fn resource_entities_tick(&mut self) -> Result<bool, GameplaySliceError> {
        for item in self
            .host
            .ground_items()
            .map_err(authority_motion)?
            .iter()
            .copied()
        {
            if !self.visible.contains(item.id) {
                if self.visible.is_full() {
                    return Err(GameplaySliceError::Mapping);
                }
                let (id, uuid) = self
                    .visible
                    .identity(item.id)
                    .map_err(|_| GameplaySliceError::Mapping)?;
                let stack = Self::project_stack(self.mapping, self.tool, Some(item.stack))?
                    .ok_or(GameplaySliceError::Mapping)?;
                let publication = self
                    .peer
                    .prepare_item_visibility(
                        ironleaf_integration::peer_inventory::SpawnProjection {
                            id,
                            uuid,
                            position: [
                                f64::from(item.position.x) + 0.5,
                                f64::from(item.position.y) + 0.25,
                                f64::from(item.position.z) + 0.5,
                            ],
                            stack,
                        },
                    )
                    .map_err(publication_error)?;
                let visibility = self
                    .visible
                    .prepare_insert(item.id)
                    .map_err(|_| GameplaySliceError::Mapping)?;
                visibility.commit();
                publication.publish();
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
                .inventory_state()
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
            let mut inventory = ironleaf_integration::peer_inventory::project_legacy_inventory(
                self.mapping,
                self.tool,
                candidate.inventory(),
                cursor,
            )
            .map_err(legacy_peer_error)?;
            inventory.state_id = state;
            ironleaf_integration::peer_inventory::preflight_legacy_inventory(
                &inventory,
                self.limits.inventory,
            )
            .map_err(publication_error)?;
            let (id, _) = self
                .visible
                .identity(ground_id)
                .map_err(|_| GameplaySliceError::Mapping)?;
            let ground = if let Some(after) = report.after {
                let stack = Self::project_stack(self.mapping, self.tool, Some(after.stack))?
                    .ok_or(GameplaySliceError::Mapping)?;
                ironleaf_integration::peer_inventory::PickupGround::Remaining { id, stack }
            } else {
                ironleaf_integration::peer_inventory::PickupGround::Collected {
                    id,
                    collector: self.visible.player_entity(),
                    amount: u8::try_from(report.removed.count())
                        .map_err(|_| GameplaySliceError::Mapping)?,
                }
            };
            let output = self
                .peer
                .prepare_pickup(inventory, ground, self.limits.inventory)
                .map_err(publication_error)?;
            let visibility = if report.after.is_none() && self.visible.contains(ground_id) {
                Some(
                    self.visible
                        .prepare_remove(ground_id)
                        .map_err(|_| GameplaySliceError::Mapping)?,
                )
            } else {
                None
            };
            candidate.commit();
            if let Some(visibility) = visibility {
                visibility.commit();
            }
            output.publish();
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
        let mut f = ResourceFields {
            host: &mut self.host,
            controlled: &mut self.controlled,
            locomotion: &mut self.locomotion,
            sequence: &mut self.sequence,
            visible: &mut self.visible,
            mapping: self.mapping,
            tool: self.tool,
            limits: self.limits,
            selected: self.selected,
        };
        let mut sink = ResourceSink::Direct(&mut self.peer);
        Self::publish_resource_harvest_with(&mut f, &mut sink, sequence, target, delayed)
    }
    fn publish_resource_harvest_with(
        f: &mut ResourceFields<'_, A>,
        sink: &mut ResourceSink<'_, '_>,
        sequence: i32,
        target: BlockPos,
        delayed: bool,
    ) -> Result<ironleaf_integration::fractional_survival::FractionalAction, GameplaySliceError>
    {
        let intent = f
            .host
            .harvest_intent(sequence, target)
            .map_err(authority_motion)?;
        let packed = packed_position::pack(target.x, target.y, target.z)
            .map_err(|_| GameplaySliceError::Mapping)?;
        // Preserve the original block codec refusal before preparing the model guard.
        gameplay::encode_clientbound(
            &ClientboundGameplay::BlockUpdate {
                packed_position: packed,
                state_id: f.mapping.default_id,
            },
            f.limits.gameplay,
        )
        .map_err(GameplaySliceError::Gameplay)?;
        let block = ironleaf_integration::peer_inventory::BlockProjection {
            packed_position: packed,
            state_id: f.mapping.default_id,
        };
        let ar = f
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let tick = f
            .host
            .motion_tick()
            .ok_or(GameplaySliceError::Unsupported)?;
        let cursor = f.host.cursor();
        let ActionTracking::Resource(progress) = &mut *f.sequence else {
            return Err(GameplaySliceError::Unsupported);
        };
        let candidate = if delayed {
            f.host.prepare_delayed_resource_harvest(progress, intent)
        } else {
            f.host.prepare_resource_harvest(progress, intent)
        }
        .map_err(authority_motion)?;
        let report = candidate.report();
        if f.tool.is_none() && (report.drop.is_some() || report.tool.is_some()) {
            return Err(GameplaySliceError::Mapping);
        }
        let mut published = None;
        let (content, drop_projection) = if report.tool.is_some() {
            let state = sink.next_inventory_state()?;
            let mut content = ironleaf_integration::peer_inventory::project_legacy_inventory(
                f.mapping,
                f.tool,
                candidate.inventory(),
                cursor,
            )
            .map_err(legacy_peer_error)?;
            content.state_id = state;
            ironleaf_integration::peer_inventory::preflight_legacy_inventory(
                &content,
                f.limits.inventory,
            )
            .map_err(publication_error)?;
            let drop_projection = if let Some(drop) = report.drop {
                if f.visible.is_full() || f.visible.contains(drop.id) {
                    return Err(GameplaySliceError::Mapping);
                }
                let (id, uuid) = f
                    .visible
                    .identity(drop.id)
                    .map_err(|_| GameplaySliceError::Mapping)?;
                let stack = Self::project_stack(f.mapping, f.tool, Some(drop.stack))?
                    .ok_or(GameplaySliceError::Mapping)?;
                published = Some(drop.id);
                Some(ironleaf_integration::peer_inventory::SpawnProjection {
                    id,
                    uuid,
                    position: [
                        f64::from(drop.position.x) + 0.5,
                        f64::from(drop.position.y) + 0.25,
                        f64::from(drop.position.z) + 0.5,
                    ],
                    stack,
                })
            } else {
                None
            };
            (Some(content), drop_projection)
        } else {
            (None, None)
        };
        let output = sink.harvest(
            block,
            content,
            drop_projection,
            f.limits.gameplay,
            f.limits.inventory,
        )?;
        let remaining_items =
            candidate.inventory().slots()[usize::from(f.selected)].map_or(0, Stack::count);
        let motion = candidate.motion();
        let visibility = published
            .map(|id| f.visible.prepare_insert(id))
            .transpose()
            .map_err(|_| GameplaySliceError::Mapping)?;
        candidate.commit();
        if let Some(snapshot) = motion {
            if let Locomotion::Motion(ingress) = &mut *f.locomotion {
                ingress.remember(MotionStamp { snapshot, tick });
            }
        }
        if let Some(visibility) = visibility {
            visibility.commit();
        }
        output.publish();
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
        let current =
            self.block_id(target)
                .map(|id| ironleaf_integration::peer_inventory::BlockProjection {
                    packed_position: value.packed_position,
                    state_id: id,
                });
        if let Some(block) = current {
            ironleaf_integration::peer_inventory::preflight_block_update(
                block,
                self.limits.gameplay,
            )
            .map_err(publication_error)?;
        }
        let inventory = if value.action >= 4 {
            let state = self
                .peer
                .next_inventory_state()
                .map_err(publication_error)?;
            self.count()?;
            let actor = self
                .host
                .actor()
                .map_err(|_| GameplaySliceError::ActorUnavailable)?;
            let mut content = ironleaf_integration::peer_inventory::project_legacy_inventory(
                self.mapping,
                self.tool,
                actor.inventory,
                self.host.cursor(),
            )
            .map_err(legacy_peer_error)?;
            content.state_id = state;
            ironleaf_integration::peer_inventory::preflight_legacy_inventory(
                &content,
                self.limits.inventory,
            )
            .map_err(publication_error)?;
            Some(content)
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
        let mut action = self
            .peer
            .prepare_resource_action(
                current,
                inventory,
                self.limits.gameplay,
                self.limits.inventory,
            )
            .map_err(publication_error)?;
        let result = if matches!(value.action, 0 | 3) && airborne {
            Err(ActionRefusal::UnsupportedMiningConditions)
        } else if value.action == 3 {
            match {
                let mut f = ResourceFields {
                    host: &mut self.host,
                    controlled: &mut self.controlled,
                    locomotion: &mut self.locomotion,
                    sequence: &mut self.sequence,
                    visible: &mut self.visible,
                    mapping: self.mapping,
                    tool: self.tool,
                    limits: self.limits,
                    selected: self.selected,
                };
                let mut sink = ResourceSink::Nested(&mut action);
                Self::publish_resource_harvest_with(
                    &mut f,
                    &mut sink,
                    value.sequence,
                    target,
                    false,
                )
            } {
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
        if result.is_err() {
            action.finish_refused();
        } else {
            action.finish_accepted();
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
        let mut f = ResourceFields {
            host: &mut self.host,
            controlled: &mut self.controlled,
            locomotion: &mut self.locomotion,
            sequence: &mut self.sequence,
            visible: &mut self.visible,
            mapping: self.mapping,
            tool: self.tool,
            limits: self.limits,
            selected: self.selected,
        };
        let mut sink = ResourceSink::Direct(&mut self.peer);
        Self::controlled_effect_with(&mut f, &mut sink, effect)
    }
    fn controlled_effect_with(
        f: &mut ResourceFields<'_, A>,
        sink: &mut ResourceSink<'_, '_>,
        effect: ControlledEffect,
    ) -> Result<
        Option<ironleaf_integration::fractional_survival::FractionalAction>,
        GameplaySliceError,
    > {
        let request = f.host.controlled_request().map_err(authority_motion)?;
        let view = f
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
        let old_position = f.host.position();
        let tick = f
            .host
            .motion_tick()
            .ok_or(GameplaySliceError::Unsupported)?;
        drop(view);
        let controlled = f
            .controlled
            .as_mut()
            .ok_or(GameplaySliceError::Unsupported)?;
        let stamp = controlled
            .binding
            .current()
            .map_err(|_| GameplaySliceError::Mapping)?;
        let ActionTracking::Resource(progress) = &mut *f.sequence else {
            return Err(GameplaySliceError::Unsupported);
        };
        let candidate = match effect {
            ControlledEffect::Harvest { sequence, target } => f
                .host
                .prepare_controlled_harvest(progress, request, sequence, target),
            ControlledEffect::Placement {
                sequence,
                support,
                face,
                offhand,
            } => f
                .host
                .prepare_controlled_placement(progress, request, sequence, support, face, offhand),
            ControlledEffect::Pickup(id) => f.host.prepare_controlled_pickup(progress, request, id),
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
        let event = candidate.block_event();
        let block = if let Some(event) = event {
            let ironleaf_sim::BlockOutcome::Applied { current, .. } = event.outcome else {
                return Err(GameplaySliceError::Mapping);
            };
            Some(ironleaf_integration::peer_inventory::BlockProjection {
                packed_position: packed_position::pack(
                    event.position.x,
                    event.position.y,
                    event.position.z,
                )
                .map_err(|_| GameplaySliceError::Mapping)?,
                state_id: controlled
                    .bindings
                    .block_id(current)
                    .map_err(|_| GameplaySliceError::Mapping)?,
            })
        } else {
            None
        };
        // The 7e12 single-ground-change guard permits at most one staged visibility change.
        let mut visibility_change: Option<(bool, u64)> = None;
        let mut ground = ironleaf_integration::peer_inventory::GroundDelta::None;
        for old in before.iter().flatten() {
            let after = candidate.ground().iter().find(|item| item.id == old.id);
            if after == Some(old) || !f.visible.contains(old.id) {
                continue;
            }
            let (id, _) = f
                .visible
                .identity(old.id)
                .map_err(|_| GameplaySliceError::Mapping)?;
            ground = if let Some(after) = after {
                ironleaf_integration::peer_inventory::GroundDelta::Remaining {
                    id,
                    stack: controlled
                        .bindings
                        .stack(after.stack)
                        .map_err(|_| GameplaySliceError::Mapping)?,
                }
            } else {
                visibility_change = Some((false, old.id));
                ironleaf_integration::peer_inventory::GroundDelta::Collected {
                    id,
                    collector: f.visible.player_entity(),
                    amount: u8::try_from(old.stack.count())
                        .map_err(|_| GameplaySliceError::Mapping)?,
                }
            };
        }
        for item in candidate.ground() {
            if before.iter().flatten().any(|old| old.id == item.id) {
                continue;
            }
            if f.visible.is_full() || f.visible.contains(item.id) {
                return Err(GameplaySliceError::Mapping);
            }
            let (id, uuid) = f
                .visible
                .identity(item.id)
                .map_err(|_| GameplaySliceError::Mapping)?;
            ground = ironleaf_integration::peer_inventory::GroundDelta::Spawned(
                ironleaf_integration::peer_inventory::SpawnProjection {
                    id,
                    uuid,
                    position: [
                        f64::from(item.position.x) + 0.5,
                        f64::from(item.position.y) + 0.25,
                        f64::from(item.position.z) + 0.5,
                    ],
                    stack: controlled
                        .bindings
                        .stack(item.stack)
                        .map_err(|_| GameplaySliceError::Mapping)?,
                },
            );
            visibility_change = Some((true, item.id));
        }
        let output = sink.controlled(
            next,
            &projection,
            block,
            ground,
            f.limits.gameplay,
            f.limits.inventory,
        )?;
        let motion = candidate.motion();
        if motion.is_some_and(|motion| {
            motion.position.map(f64::to_bits) != old_position.map(f64::to_bits)
        }) {
            return Err(GameplaySliceError::Unsupported);
        }
        let remaining_items =
            candidate.inventory().slots()[usize::from(f.selected)].map_or(0, Stack::count);
        let actor_revision = candidate.actor_report().revision;
        let visibility = match visibility_change {
            Some((true, id)) => Some(
                f.visible
                    .prepare_insert(id)
                    .map_err(|_| GameplaySliceError::Mapping)?,
            ),
            Some((false, id)) => Some(
                f.visible
                    .prepare_remove(id)
                    .map_err(|_| GameplaySliceError::Mapping)?,
            ),
            None => None,
        };
        candidate.commit();
        publication.commit();
        if let (Some(snapshot), Locomotion::Motion(ingress)) = (motion, &mut *f.locomotion) {
            ingress.remember(MotionStamp { snapshot, tick });
        }
        if let Some(visibility) = visibility {
            visibility.commit();
        }
        output.publish();
        Ok(event.map(
            |world| ironleaf_integration::fractional_survival::FractionalAction {
                world,
                actor_revision,
                remaining_items,
            },
        ))
    }
    pub(super) fn controlled_entities_tick(&mut self) -> Result<bool, GameplaySliceError> {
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
            if self.visible.contains(item.id) {
                continue;
            }
            if self.visible.is_full() {
                return Err(GameplaySliceError::Mapping);
            }
            let (id, uuid) = self
                .visible
                .identity(item.id)
                .map_err(|_| GameplaySliceError::Mapping)?;
            let stack = self
                .controlled
                .as_ref()
                .ok_or(GameplaySliceError::Unsupported)?
                .bindings
                .stack(item.stack)
                .map_err(|_| GameplaySliceError::Mapping)?;
            let publication = self
                .peer
                .prepare_item_visibility(ironleaf_integration::peer_inventory::SpawnProjection {
                    id,
                    uuid,
                    position: [
                        f64::from(item.position.x) + 0.5,
                        f64::from(item.position.y) + 0.25,
                        f64::from(item.position.z) + 0.5,
                    ],
                    stack,
                })
                .map_err(publication_error)?;
            let ground_id = item.id;
            drop(view);
            let visibility = self
                .visible
                .prepare_insert(ground_id)
                .map_err(|_| GameplaySliceError::Mapping)?;
            visibility.commit();
            publication.publish();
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
        let current =
            self.block_id(target)
                .map(|id| ironleaf_integration::peer_inventory::BlockProjection {
                    packed_position: value.packed_position,
                    state_id: id,
                });
        if let Some(block) = current {
            ironleaf_integration::peer_inventory::preflight_block_update(
                block,
                self.limits.gameplay,
            )
            .map_err(publication_error)?;
        }
        let mut action = self
            .peer
            .prepare_resource_action(current, None, self.limits.gameplay, self.limits.inventory)
            .map_err(publication_error)?;
        let result = if value.action == 3 {
            match {
                let mut f = ResourceFields {
                    host: &mut self.host,
                    controlled: &mut self.controlled,
                    locomotion: &mut self.locomotion,
                    sequence: &mut self.sequence,
                    visible: &mut self.visible,
                    mapping: self.mapping,
                    tool: self.tool,
                    limits: self.limits,
                    selected: self.selected,
                };
                let mut sink = ResourceSink::Nested(&mut action);
                Self::controlled_effect_with(
                    &mut f,
                    &mut sink,
                    ControlledEffect::Harvest {
                        sequence: Some(value.sequence),
                        target,
                    },
                )
            } {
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
            action.finish_refused();
        } else {
            action.finish_accepted();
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
            || self.peer.has_active_drag()
        {
            // Preserve the pending correction/menu/gesture and all legitimate
            // inventory, mining and sequence custody. No publication on refusal.
            return Ok(GameplayReport::Action {
                sequence: 0,
                result: Err(ActionRefusal::UnsupportedItemUse),
            });
        }
        self.apply_controlled_peer(
            ironleaf_integration::peer_inventory::ControlledPeerInput::HandSwap {
                selected: self.selected,
            },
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
                // Preserve count and current-menu projection checks and the
                // original inventory-before-hit codec failure order.
                self.count()?;
                let stamp = self
                    .controlled
                    .as_ref()
                    .ok_or(GameplaySliceError::Unsupported)?
                    .binding
                    .current()
                    .map_err(|_| GameplaySliceError::Mapping)?;
                if stamp.state_id() != self.peer.inventory_state() {
                    return Err(GameplaySliceError::Mapping);
                }
                let projection = self.controlled_projection()?;
                gameplay_inventory::encode_container_content(
                    &gameplay_inventory::ContainerContentEnvelope {
                        container_id: stamp.container_id(),
                        content: ContainerContent {
                            state_id: stamp.state_id(),
                            slots: *projection.slots(),
                            carried: projection.cursor(),
                        },
                    },
                    self.limits.inventory,
                )
                .map_err(GameplaySliceError::Inventory)?;
                let hit = self.block_id(support).map(|id| {
                    ironleaf_integration::peer_inventory::BlockProjection {
                        packed_position: value.packed_position,
                        state_id: id,
                    }
                });
                let output = self
                    .peer
                    .prepare_controlled_current(
                        stamp,
                        &projection,
                        hit,
                        self.limits.gameplay,
                        self.limits.inventory,
                    )
                    .map_err(publication_error)?;
                self.sequence
                    .stage_receipt(value.sequence)
                    .map_err(GameplaySliceError::Sequence)?
                    .commit();
                output.publish();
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
        let output = self
            .peer
            .prepare_menu_open(controlled.wire.0, next, &projection, self.limits.inventory)
            .map_err(publication_error)?;
        let receipt = self
            .sequence
            .stage_receipt(sequence)
            .map_err(GameplaySliceError::Sequence)?;
        candidate.commit();
        publication.commit();
        receipt.commit();
        self.sequence.cancel_mining();
        output.publish();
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
