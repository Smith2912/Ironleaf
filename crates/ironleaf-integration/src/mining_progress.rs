//! Original timed selected-tool custody over the existing action sequence.
//! Durations are explicit logical server intervals, never Minecraft timing facts.
use crate::{
    action_sequence::{
        ActionSequence, BreakAttempt, PreparedAction, PreparedControl, SequenceError,
    },
    actors::{ActorHandle, Actors},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::check_editor_boundary,
    mining_resources::MiningResourceProfile,
};
use ironleaf_model::BlockPos;
use ironleaf_sim::{ground_items::GroundItems, inventory::Stack};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningTiming {
    hand: u32,
    tool: u32,
    delayed: Option<(u32, u32)>,
    airborne: Option<AirborneTiming>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AirborneTiming {
    hand: u32,
    tool: u32,
    delayed: Option<(u32, u32)>,
}
impl MiningTiming {
    pub fn new(hand: u32, tool: u32) -> Result<Self, MiningRefusal> {
        if hand == 0 || tool == 0 {
            return Err(MiningRefusal::InvalidTiming);
        }
        Ok(Self {
            hand,
            tool,
            delayed: None,
            airborne: None,
        })
    }
    /// Instant-break timing: completes immediately on START (0 elapsed ticks).
    pub const fn instant() -> Self {
        Self {
            hand: 0,
            tool: 0,
            delayed: Some((0, 0)),
            airborne: Some(AirborneTiming {
                hand: 0,
                tool: 0,
                delayed: Some((0, 0)),
            }),
        }
    }
    pub const fn is_instant(self) -> bool {
        self.hand == 0 && self.tool == 0
    }
    /// Explicit full-progress intervals for a finish received before its stop
    /// gate. Existing policies remain refusal-only unless this is selected.
    pub fn with_delayed_completion(mut self, hand: u32, tool: u32) -> Result<Self, MiningRefusal> {
        if hand < self.hand || tool < self.tool {
            return Err(MiningRefusal::InvalidTiming);
        }
        self.delayed = Some((hand, tool));
        Ok(self)
    }
    /// Opt in to a separately resolved airborne policy. Legacy fixed timing
    /// retains its grounded-only contract. No caller may refresh an attempt's
    /// owner revisions by changing this configuration.
    pub fn with_airborne_timing(mut self, timing: Self) -> Result<Self, MiningRefusal> {
        if timing.airborne.is_some() || timing.delayed.is_some() != self.delayed.is_some() {
            return Err(MiningRefusal::InvalidTiming);
        }
        self.airborne = Some(AirborneTiming {
            hand: timing.hand,
            tool: timing.tool,
            delayed: timing.delayed,
        });
        Ok(self)
    }
    pub fn supports_airborne(self) -> bool {
        self.airborne.is_some()
    }
    fn deadlines(
        self,
        started: u64,
        tool: bool,
        grounded: bool,
    ) -> Result<(u64, Option<u64>), MiningRefusal> {
        let context = if grounded { None } else { self.airborne };
        let (hand, selected_tool, delayed) = context
            .map_or((self.hand, self.tool, self.delayed), |air| {
                (air.hand, air.tool, air.delayed)
            });
        let ready = started
            .checked_add(u64::from(if tool { selected_tool } else { hand }))
            .ok_or(MiningRefusal::ClockOverflow)?;
        let completion = delayed
            .map(|(hand, selected_tool)| {
                started
                    .checked_add(u64::from(if tool { selected_tool } else { hand }))
                    .ok_or(MiningRefusal::ClockOverflow)
            })
            .transpose()?;
        Ok((ready, completion))
    }
    pub fn hand_ticks(self) -> u32 {
        self.hand
    }
    pub fn tool_ticks(self) -> u32 {
        self.tool
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiningRefusal {
    InvalidTiming,
    SelectedSlot,
    ActorUnavailable,
    HeldItem,
    Boundary,
    Reach,
    Target,
    MissingAttempt,
    ClockOverflow,
    ClockRegression,
    NotReady,
    DelayedUnavailable,
    Sequence(SequenceError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedAttempt {
    profile: MiningResourceProfile,
    timing: MiningTiming,
    actor: ActorHandle,
    custody: BreakAttempt,
    selected: u8,
    held: Option<Stack>,
    started: u64,
    ready: u64,
    completion: Option<u64>,
    suitable_tool: bool,
}
impl TimedAttempt {
    pub fn actor(self) -> ActorHandle {
        self.actor
    }
    pub fn custody(self) -> BreakAttempt {
        self.custody
    }
    pub fn selected_slot(self) -> usize {
        usize::from(self.selected)
    }
    pub fn held(self) -> Option<Stack> {
        self.held
    }
    pub fn started_at(self) -> u64 {
        self.started
    }
    pub fn ready_at(self) -> u64 {
        self.ready
    }
    pub fn completion_at(self) -> Option<u64> {
        self.completion
    }
    pub fn suitable_tool(self) -> bool {
        self.suitable_tool
    }
}
/// Minted only by a validated timed finish. The composing mutation must recheck
/// actor/world/tool custody and consume its original sequence guard atomically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningProof {
    attempt: TimedAttempt,
    profile: MiningResourceProfile,
    observed_tick: u64,
}
impl MiningProof {
    pub fn attempt(self) -> TimedAttempt {
        self.attempt
    }
    pub fn profile(self) -> MiningResourceProfile {
        self.profile
    }
    pub fn observed_tick(self) -> u64 {
        self.observed_tick
    }
}
#[derive(Debug)]
pub struct MiningProgress {
    sequence: ActionSequence,
    active: Option<TimedAttempt>,
    pending_finish: Option<i32>,
    selected: u8,
    timing: MiningTiming,
    profile: MiningResourceProfile,
}

/// Private capability captured only from the existing complete proof checks
/// before an accounted pickup or actual motion locks the same owners. No
/// external constructor; neither composition accepts a caller revision refresh.
pub(crate) struct PickupWitness {
    attempt: TimedAttempt,
    profile: MiningResourceProfile,
    owner_profile: MiningResourceProfile,
    selected: u8,
    sequence: Option<i32>,
    acknowledgement: Option<i32>,
    pending_finish: Option<i32>,
    disposable_region: bool,
}
pub(crate) struct PreparedMiningPickup<'a> {
    sequence: crate::action_sequence::PreparedPickupAttempt<'a>,
    active: &'a mut Option<TimedAttempt>,
    next: TimedAttempt,
}
pub(crate) struct PreparedMiningMotion<'a> {
    sequence: crate::action_sequence::PreparedMotionAttempt<'a>,
    active: &'a mut Option<TimedAttempt>,
    next: Option<TimedAttempt>,
    pending_finish: &'a mut Option<i32>,
    next_pending: Option<i32>,
}
impl PreparedMiningMotion<'_> {
    /// The exact prior ACK was encoded before this composed commit.
    pub(crate) fn commit_shared_ack(self) {
        self.sequence.commit_shared_ack();
        *self.active = self.next;
        *self.pending_finish = self.next_pending;
    }
    pub(crate) fn commit(self) {
        self.sequence.commit();
        *self.active = self.next;
        *self.pending_finish = self.next_pending;
    }
}
impl PreparedMiningPickup<'_> {
    pub(crate) fn commit(self) {
        self.sequence.commit();
        *self.active = Some(self.next);
    }
}
enum SequenceGuard<'a> {
    Action(PreparedAction<'a>),
    Control(PreparedControl<'a>),
}
#[must_use = "admit the complete response/effect before commit, or discard unchanged"]
pub struct PreparedMiningChange<'a> {
    sequence: SequenceGuard<'a>,
    active: &'a mut Option<TimedAttempt>,
    next: Option<TimedAttempt>,
    pending_finish: &'a mut Option<i32>,
    next_pending: Option<i32>,
    outcome: Result<Option<MiningProof>, MiningRefusal>,
}
impl PreparedMiningChange<'_> {
    pub fn outcome(&self) -> Result<Option<MiningProof>, MiningRefusal> {
        self.outcome
    }
    pub fn commit(self) -> Result<Option<MiningProof>, MiningRefusal> {
        match self.sequence {
            SequenceGuard::Action(guard) => guard.commit(),
            SequenceGuard::Control(guard) => guard.commit(),
        }
        *self.active = self.next;
        *self.pending_finish = self.next_pending;
        self.outcome
    }
}
impl MiningProgress {
    pub(crate) fn prepare_motion_continuity<'a>(
        &'a mut self,
        witness: Option<PickupWitness>,
        movement: &crate::fractional_survival::PreparedSurvivalMotion<'_>,
    ) -> Result<Option<PreparedMiningMotion<'a>>, MiningRefusal> {
        let Some(witness) = witness else {
            return Ok(None);
        };
        if self.active != Some(witness.attempt)
            || self.profile != witness.owner_profile
            || witness.attempt.profile != witness.profile
            || self.selected != witness.selected
            || self.sequence.last_sequence() != witness.sequence
            || self.sequence.pending_ack() != witness.acknowledgement
            || self.pending_finish != witness.pending_finish
            || !movement.matches_mining_actor(witness.attempt.actor)
            || !movement.matches_mining_source(witness.attempt.custody)
        {
            return Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch));
        }
        let allow_airborne = witness.attempt.timing.supports_airborne();
        let keep = movement.preserves_mining_target(witness.attempt.custody.target, allow_airborne);
        let next = if keep {
            let mut next = witness.attempt;
            next.custody.actor_revision = movement.preview().actor_revision;
            (next.ready, next.completion) = next.timing.deadlines(
                next.started,
                next.suitable_tool,
                movement.preview().motion.snapshot.grounded,
            )?;
            Some(next)
        } else {
            None
        };
        let sequence = self
            .sequence
            .stage_motion_continuity(witness.attempt.custody, movement, allow_airborne)
            .map_err(MiningRefusal::Sequence)?;
        Ok(Some(PreparedMiningMotion {
            sequence,
            active: &mut self.active,
            next,
            pending_finish: &mut self.pending_finish,
            next_pending: if keep { witness.pending_finish } else { None },
        }))
    }
    pub(crate) fn prepare_shared_motion_continuity<'a>(
        &'a mut self,
        witness: PickupWitness,
        movement: &crate::shared_alpha_owner::SharedMotionWitness<'_>,
    ) -> Result<PreparedMiningMotion<'a>, MiningRefusal> {
        if self.active != Some(witness.attempt)
            || witness.attempt.profile != witness.profile
            || self.selected != witness.selected
            || self.sequence.last_sequence() != witness.sequence
            || self.sequence.pending_ack() != witness.acknowledgement
            || self.pending_finish != witness.pending_finish
            || !movement.matches_mining_actor(witness.attempt.actor)
            || !movement.matches_mining_source(witness.attempt.custody)
        {
            return Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch));
        }
        let allow_airborne = witness.attempt.timing.supports_airborne();
        let keep = movement.preserves_mining_target(witness.attempt.custody.target, allow_airborne);
        let next = if keep {
            let mut next = witness.attempt;
            next.custody.actor_revision = movement.actor_revision();
            (next.ready, next.completion) = next.timing.deadlines(
                next.started,
                next.suitable_tool,
                movement.motion_report().snapshot.grounded,
            )?;
            Some(next)
        } else {
            None
        };
        let sequence = self
            .sequence
            .stage_shared_motion_continuity(witness.attempt.custody, movement, allow_airborne)
            .map_err(MiningRefusal::Sequence)?;
        Ok(PreparedMiningMotion {
            sequence,
            active: &mut self.active,
            next,
            pending_finish: &mut self.pending_finish,
            next_pending: if keep { witness.pending_finish } else { None },
        })
    }
    /// Only the actual controlled movement compositor can supply this capability.
    /// The legacy global-policy path above deliberately remains unchanged.
    pub(crate) fn prepare_controlled_motion_continuity<'a>(
        &'a mut self,
        witness: Option<PickupWitness>,
        capability: &crate::fractional_survival::ControlledMotionCapability<'_, '_>,
    ) -> Result<Option<PreparedMiningMotion<'a>>, MiningRefusal> {
        let Some(witness) = witness else {
            return Ok(None);
        };
        let movement = capability.movement();
        if self.active != Some(witness.attempt)
            || witness.attempt.profile != witness.profile
            || self.selected != witness.selected
            || self.sequence.last_sequence() != witness.sequence
            || self.sequence.pending_ack() != witness.acknowledgement
            || self.pending_finish != witness.pending_finish
            || !movement.matches_mining_actor(witness.attempt.actor)
            || !movement.matches_mining_source(witness.attempt.custody)
        {
            return Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch));
        }
        let allow_airborne = witness.attempt.timing.supports_airborne();
        let keep = movement.preserves_mining_target(witness.attempt.custody.target, allow_airborne);
        let next = if keep {
            let mut next = witness.attempt;
            next.custody.actor_revision = movement.preview().actor_revision;
            (next.ready, next.completion) = next.timing.deadlines(
                next.started,
                next.suitable_tool,
                movement.preview().motion.snapshot.grounded,
            )?;
            Some(next)
        } else {
            None
        };
        let sequence = self
            .sequence
            .stage_motion_continuity(witness.attempt.custody, movement, allow_airborne)
            .map_err(MiningRefusal::Sequence)?;
        Ok(Some(PreparedMiningMotion {
            sequence,
            active: &mut self.active,
            next,
            pending_finish: &mut self.pending_finish,
            next_pending: if keep { witness.pending_finish } else { None },
        }))
    }
    pub(crate) fn pickup_witness(
        &self,
        actors: &Actors,
        editor: &ChunkEditor,
        ground: &GroundItems,
    ) -> Option<PickupWitness> {
        let target = self.active?.custody.target;
        let attempt = self.checked_attempt(target, actors, editor, ground).ok()?;
        Some(PickupWitness {
            attempt,
            profile: attempt.profile,
            owner_profile: self.profile,
            selected: self.selected,
            sequence: self.sequence.last_sequence(),
            acknowledgement: self.sequence.pending_ack(),
            pending_finish: self.pending_finish,
            disposable_region: editor.is_disposable_region(),
        })
    }
    pub(crate) fn prepare_pickup_rebase<'a>(
        &'a mut self,
        witness: Option<PickupWitness>,
        pickup: &crate::mining_harvest::PreparedAccountedPickup<'_>,
    ) -> Result<Option<PreparedMiningPickup<'a>>, MiningRefusal> {
        let Some(witness) = witness else {
            return Ok(None);
        };
        let report = pickup.report();
        // Rebase eligibility is not pickup permission. Existing legitimate tool
        // pickup commits without refreshing the attempt, as the old API does.
        let resource_item = report.removed.item() == self.profile.resource()
            || (witness.disposable_region
                && crate::normal_region::is_region_resource_item(report.removed.item()));
        if !resource_item || report.removed.wear().is_some() {
            return Ok(None);
        }
        // A pickup which merges into the held stack legitimately invalidates
        // captured count custody. It must not gain a refreshed mining proof.
        if pickup
            .preview_inventory()
            .slots()
            .get(usize::from(self.selected))
            .copied()
            != Some(witness.attempt.held)
        {
            return Ok(None);
        }
        if self.active != Some(witness.attempt)
            || self.profile != witness.owner_profile
            || witness.attempt.profile != witness.profile
            || self.selected != witness.selected
            || self.sequence.last_sequence() != witness.sequence
            || self.sequence.pending_ack() != witness.acknowledgement
            || self.pending_finish != witness.pending_finish
            || report.inventory.handle != witness.attempt.actor
            || witness.attempt.custody.actor_revision.checked_add(1)
                != Some(report.inventory.revision)
        {
            return Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch));
        }
        let mut next = witness.attempt;
        next.custody.actor_revision = report.inventory.revision;
        let sequence = self
            .sequence
            .stage_pickup_rebase(witness.attempt.custody, pickup)
            .map_err(MiningRefusal::Sequence)?;
        Ok(Some(PreparedMiningPickup {
            sequence,
            active: &mut self.active,
            next,
        }))
    }
    pub fn profile(&self) -> MiningResourceProfile {
        self.profile
    }
    /// Shared survival uses its one global ledger and the actual original
    /// ground-pickup guard. No detached revision or alternate resource owner
    /// may refresh this witness; all original timing/ACK fields stay unchanged.
    pub(crate) fn prepare_shared_pickup_rebase<'a>(
        &'a mut self,
        witness: Option<PickupWitness>,
        pickup: &crate::shared_alpha_owner::SharedV2PickupCapability<'_, '_>,
    ) -> Result<Option<PreparedMiningPickup<'a>>, MiningRefusal> {
        let Some(witness) = witness else {
            return Ok(None);
        };
        if pickup.removed().wear().is_some()
            || pickup.held(usize::from(self.selected)) != Some(witness.attempt.held)
        {
            return Ok(None);
        }
        if self.active != Some(witness.attempt)
            || witness.attempt.profile != witness.profile
            || self.selected != witness.selected
            || self.sequence.last_sequence() != witness.sequence
            || self.sequence.pending_ack() != witness.acknowledgement
            || self.pending_finish != witness.pending_finish
            || pickup.report().handle != witness.attempt.actor
            || witness.attempt.custody.world_revision != pickup.world_revision()
            || witness.attempt.custody.actor_revision.checked_add(1)
                != Some(pickup.report().revision)
            || !pickup.valid_decrement()
        {
            return Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch));
        }
        let mut next = witness.attempt;
        next.custody.actor_revision = pickup.report().revision;
        let sequence = self
            .sequence
            .stage_shared_pickup_rebase(witness.attempt.custody, pickup)
            .map_err(MiningRefusal::Sequence)?;
        Ok(Some(PreparedMiningPickup {
            sequence,
            active: &mut self.active,
            next,
        }))
    }
    pub(crate) fn prepare_survival_pickup_rebase<'a>(
        &'a mut self,
        witness: Option<PickupWitness>,
        pickup: &crate::fractional_survival::ControlledPickupCapability<'_, '_>,
    ) -> Result<Option<PreparedMiningPickup<'a>>, MiningRefusal> {
        let Some(witness) = witness else {
            return Ok(None);
        };
        if pickup.removed().wear().is_some()
            || pickup.held(usize::from(self.selected)) != Some(witness.attempt.held)
        {
            return Ok(None);
        }
        if self.active != Some(witness.attempt)
            || witness.attempt.profile != witness.profile
            || self.selected != witness.selected
            || self.sequence.last_sequence() != witness.sequence
            || self.sequence.pending_ack() != witness.acknowledgement
            || self.pending_finish != witness.pending_finish
            || pickup.report().handle != witness.attempt.actor
            || witness.attempt.custody.world_revision != pickup.world_revision()
            || witness.attempt.custody.actor_revision.checked_add(1)
                != Some(pickup.report().revision)
            || !pickup.valid_decrement()
        {
            return Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch));
        }
        let mut next = witness.attempt;
        next.custody.actor_revision = pickup.report().revision;
        let sequence = self
            .sequence
            .stage_survival_pickup_rebase(witness.attempt.custody, pickup)
            .map_err(MiningRefusal::Sequence)?;
        Ok(Some(PreparedMiningPickup {
            sequence,
            active: &mut self.active,
            next,
        }))
    }
    pub fn timing(&self) -> MiningTiming {
        self.timing
    }
    pub fn new(profile: MiningResourceProfile, timing: MiningTiming) -> Self {
        Self {
            sequence: ActionSequence::new(),
            active: None,
            pending_finish: None,
            selected: 0,
            timing,
            profile,
        }
    }
    pub fn selected_slot(&self) -> u8 {
        self.selected
    }
    pub fn attempt(&self) -> Option<TimedAttempt> {
        self.active
    }
    pub fn pending_finish(&self) -> Option<(i32, TimedAttempt)> {
        self.pending_finish.zip(self.active)
    }
    pub fn last_sequence(&self) -> Option<i32> {
        self.sequence.last_sequence()
    }
    pub fn pending_ack(&self) -> Option<i32> {
        self.sequence.pending_ack()
    }
    pub fn take_tick_ack(&mut self) -> Option<i32> {
        self.sequence.take_tick_ack()
    }
    /// Host receipt-only decisions share the same prediction high-water mark.
    pub fn prepare_receipt(&mut self, sequence: i32) -> Result<PreparedAction<'_>, SequenceError> {
        self.sequence.stage_receipt(sequence)
    }
    pub fn prepare_placement(
        &mut self,
        sequence: i32,
    ) -> Result<PreparedAction<'_>, SequenceError> {
        self.sequence.stage_placement(sequence)
    }
    /// Direction changes never restart the attempt or advance its ready time.
    pub fn prepare_direction(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        let next = self.active;
        let next_pending = self.pending_finish;
        let guard = if sequence == 0 {
            SequenceGuard::Control(self.sequence.stage_control(
                1,
                target,
                actor_revision,
                world_revision,
            )?)
        } else {
            SequenceGuard::Action(self.sequence.stage_action(
                sequence,
                1,
                target,
                actor_revision,
                world_revision,
            )?)
        };
        Ok(PreparedMiningChange {
            sequence: guard,
            active: &mut self.active,
            next,
            pending_finish: &mut self.pending_finish,
            next_pending,
            outcome: Ok(None),
        })
    }
    pub fn invalidate_world(&mut self, revision: u64) {
        if self
            .active
            .is_some_and(|attempt| attempt.custody.world_revision != revision)
        {
            self.cancel();
        }
    }
    /// Every accepted selection change invalidates progress, including a switch
    /// away and back. Invalid selection preserves all fields and grants nothing.
    pub fn select_slot(&mut self, slot: u8) -> Result<(), MiningRefusal> {
        if slot >= 9 {
            return Err(MiningRefusal::SelectedSlot);
        }
        if slot != self.selected {
            self.cancel();
            self.selected = slot;
        }
        Ok(())
    }
    pub fn cancel(&mut self) {
        self.sequence.cancel_attempt();
        self.active = None;
        self.pending_finish = None;
    }
    fn refuse(
        &mut self,
        sequence: i32,
        reason: MiningRefusal,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        let next = self.active;
        let next_pending = self.pending_finish;
        let guard = self.sequence.stage_receipt(sequence)?;
        Ok(PreparedMiningChange {
            sequence: SequenceGuard::Action(guard),
            active: &mut self.active,
            next,
            pending_finish: &mut self.pending_finish,
            next_pending,
            outcome: Err(reason),
        })
    }
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_start(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actors: &Actors,
        actor: ActorHandle,
        editor: &ChunkEditor,
        ground: &GroundItems,
        context: FlatContext,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        self.prepare_start_in_motion(
            sequence, target, actors, actor, editor, ground, context, true,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_start_in_motion(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actors: &Actors,
        actor: ActorHandle,
        editor: &ChunkEditor,
        ground: &GroundItems,
        context: FlatContext,
        grounded: bool,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        self.prepare_bound_start_in_motion(
            sequence,
            target,
            actors,
            actor,
            editor,
            ground,
            context,
            self.profile,
            self.timing,
            false,
            grounded,
        )
    }
    /// Trusted multi-material compositor only. Retains its original grounded
    /// contract while sharing the context-aware kernel with existing motion.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_bound_start(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actors: &Actors,
        actor: ActorHandle,
        editor: &ChunkEditor,
        ground: &GroundItems,
        context: FlatContext,
        profile: MiningResourceProfile,
        timing: MiningTiming,
        other_held_materials: bool,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        self.prepare_bound_start_in_motion(
            sequence,
            target,
            actors,
            actor,
            editor,
            ground,
            context,
            profile,
            timing,
            other_held_materials,
            true,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn validate_bound_start(
        &self,
        target: BlockPos,
        actors: &Actors,
        actor: ActorHandle,
        editor: &ChunkEditor,
        ground: &GroundItems,
        context: FlatContext,
        profile: MiningResourceProfile,
        timing: MiningTiming,
        other_held_materials: bool,
        grounded: bool,
    ) -> Result<TimedAttempt, MiningRefusal> {
        let actor_view = actors
            .view(actor)
            .map_err(|_| MiningRefusal::ActorUnavailable)?;
        check_editor_boundary(editor, context, actor_view.position)
            .map_err(|_| MiningRefusal::Boundary)?;
        check_editor_boundary(editor, context, target).map_err(|_| MiningRefusal::Boundary)?;
        let distance = [
            i64::from(target.x) - i64::from(actor_view.position.x),
            i64::from(target.y) - i64::from(actor_view.position.y),
            i64::from(target.z) - i64::from(actor_view.position.z),
        ];
        let max_axis = if editor.is_disposable_region() { 7 } else { 3 };
        if distance.iter().any(|value| value.abs() > max_axis) {
            return Err(MiningRefusal::Reach);
        }
        if editor.default_state() == profile.material()
            || editor.block(target).ok() != Some(profile.material())
        {
            return Err(MiningRefusal::Target);
        }
        let held = actor_view
            .inventory
            .slots()
            .get(usize::from(self.selected))
            .copied()
            .ok_or(MiningRefusal::SelectedSlot)?;
        let suitable_tool = match held {
            None => false,
            Some(stack)
                if (stack.item() == profile.resource()
                    || (editor.is_disposable_region()
                        && crate::normal_region::is_region_resource_item(stack.item())))
                    && stack.wear().is_none()
                    && stack.count() <= profile.resource_stack_limit() =>
            {
                false
            }
            Some(stack)
                if stack.item() == profile.tool()
                    && stack.count() == 1
                    && stack
                        .wear()
                        .is_some_and(|wear| wear.maximum() == profile.tool_durability()) =>
            {
                // Every non-instant region block uses the held region tool (spending
                // 1 durability on break and applying that tool's effective/wrong rate).
                editor.entry_ceiling() != crate::edit_owner::FULL_DEPTH_REGION_ENTRIES
                    || profile.material() != crate::normal_region::SHORT_GRASS
            }
            Some(_) if other_held_materials => false,
            _ => return Err(MiningRefusal::HeldItem),
        };
        let started = ground.tick();
        let (ready, completion) = timing.deadlines(started, suitable_tool, grounded)?;
        Ok(TimedAttempt {
            profile,
            timing,
            actor,
            custody: BreakAttempt {
                target,
                actor_revision: actor_view.revision,
                world_revision: editor.revision(),
            },
            selected: self.selected,
            held,
            started,
            ready,
            completion,
            suitable_tool,
        })
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_bound_start_in_motion(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actors: &Actors,
        actor: ActorHandle,
        editor: &ChunkEditor,
        ground: &GroundItems,
        context: FlatContext,
        profile: MiningResourceProfile,
        timing: MiningTiming,
        other_held_materials: bool,
        grounded: bool,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        // Negative/replayed predictions refuse before world, inventory or clock work.
        drop(self.sequence.stage_receipt(sequence)?);
        let candidate = match self.validate_bound_start(
            target,
            actors,
            actor,
            editor,
            ground,
            context,
            profile,
            timing,
            other_held_materials,
            grounded,
        ) {
            Ok(candidate) => candidate,
            Err(reason) => return self.refuse(sequence, reason),
        };
        let guard = self.sequence.stage_action(
            sequence,
            0,
            target,
            candidate.custody.actor_revision,
            candidate.custody.world_revision,
        )?;
        Ok(PreparedMiningChange {
            sequence: SequenceGuard::Action(guard),
            active: &mut self.active,
            next: Some(candidate),
            pending_finish: &mut self.pending_finish,
            next_pending: None,
            outcome: Ok(None),
        })
    }
    /// Atomic instant break on START for zero-hardness blocks (e.g. SHORT_GRASS).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_bound_instant_finish(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actors: &Actors,
        actor: ActorHandle,
        editor: &ChunkEditor,
        ground: &GroundItems,
        context: FlatContext,
        profile: MiningResourceProfile,
        timing: MiningTiming,
        other_held_materials: bool,
        grounded: bool,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        drop(self.sequence.stage_receipt(sequence)?);
        if !timing.is_instant() {
            return self.refuse(sequence, MiningRefusal::InvalidTiming);
        }
        let candidate = match self.validate_bound_start(
            target,
            actors,
            actor,
            editor,
            ground,
            context,
            profile,
            timing,
            other_held_materials,
            grounded,
        ) {
            Ok(candidate) => candidate,
            Err(reason) => return self.refuse(sequence, reason),
        };
        let proof = MiningProof {
            attempt: candidate,
            profile,
            observed_tick: candidate.started,
        };
        let guard = self.sequence.stage_instant_break(
            sequence,
            target,
            candidate.custody.actor_revision,
            candidate.custody.world_revision,
        )?;
        Ok(PreparedMiningChange {
            sequence: SequenceGuard::Action(guard),
            active: &mut self.active,
            next: None,
            pending_finish: &mut self.pending_finish,
            next_pending: None,
            outcome: Ok(Some(proof)),
        })
    }
    fn checked_attempt(
        &self,
        target: BlockPos,
        actors: &Actors,
        editor: &ChunkEditor,
        ground: &GroundItems,
    ) -> Result<TimedAttempt, MiningRefusal> {
        let attempt = self.active.ok_or(MiningRefusal::MissingAttempt)?;
        let actor = actors
            .view(attempt.actor)
            .map_err(|_| MiningRefusal::ActorUnavailable)?;
        if self.sequence.attempt() != Some(attempt.custody)
            || actor.revision != attempt.custody.actor_revision
            || editor.revision() != attempt.custody.world_revision
        {
            return Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch));
        }
        if target != attempt.custody.target {
            return Err(MiningRefusal::Sequence(SequenceError::TargetMismatch));
        }
        if attempt.selected != self.selected
            || actor
                .inventory
                .slots()
                .get(usize::from(self.selected))
                .copied()
                != Some(attempt.held)
        {
            return Err(MiningRefusal::HeldItem);
        }
        if ground.tick() < attempt.started {
            return Err(MiningRefusal::ClockRegression);
        }
        if editor.block(target).ok() != Some(attempt.profile.material()) {
            return Err(MiningRefusal::Target);
        }
        Ok(attempt)
    }
    /// Accept exactly one early finish as receipt plus pending custody. No
    /// world/item effect or time is granted; dropping the guard changes nothing.
    pub fn prepare_pending_finish(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actors: &Actors,
        editor: &ChunkEditor,
        ground: &GroundItems,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        drop(self.sequence.stage_receipt(sequence)?);
        let checked = self
            .checked_attempt(target, actors, editor, ground)
            .and_then(|attempt| {
                if self.pending_finish.is_some()
                    || attempt.completion.is_none()
                    || ground.tick() >= attempt.ready
                {
                    return Err(MiningRefusal::DelayedUnavailable);
                }
                Ok(attempt)
            });
        let attempt = match checked {
            Ok(attempt) => attempt,
            Err(reason) => return self.refuse(sequence, reason),
        };
        let guard = self.sequence.stage_receipt(sequence)?;
        Ok(PreparedMiningChange {
            sequence: SequenceGuard::Action(guard),
            active: &mut self.active,
            next: Some(attempt),
            pending_finish: &mut self.pending_finish,
            next_pending: Some(sequence),
            outcome: Ok(None),
        })
    }
    /// Trusted tick completion uses the already-consumed finish, never a fresh
    /// or replayed client sequence. Every original custody field is rechecked.
    pub fn prepare_delayed_completion(
        &mut self,
        actors: &Actors,
        editor: &ChunkEditor,
        ground: &GroundItems,
    ) -> Result<PreparedMiningChange<'_>, MiningRefusal> {
        self.pending_finish.ok_or(MiningRefusal::MissingAttempt)?;
        let target = self
            .active
            .ok_or(MiningRefusal::MissingAttempt)?
            .custody
            .target;
        let attempt = self.checked_attempt(target, actors, editor, ground)?;
        let completion = attempt
            .completion
            .ok_or(MiningRefusal::DelayedUnavailable)?;
        if ground.tick() < completion {
            return Err(MiningRefusal::NotReady);
        }
        let proof = MiningProof {
            attempt,
            profile: attempt.profile,
            observed_tick: ground.tick(),
        };
        let guard = self
            .sequence
            .stage_completion(attempt.custody)
            .map_err(MiningRefusal::Sequence)?;
        Ok(PreparedMiningChange {
            sequence: SequenceGuard::Control(guard),
            active: &mut self.active,
            next: None,
            pending_finish: &mut self.pending_finish,
            next_pending: None,
            outcome: Ok(Some(proof)),
        })
    }
    pub fn prepare_finish(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actors: &Actors,
        editor: &ChunkEditor,
        ground: &GroundItems,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        drop(self.sequence.stage_receipt(sequence)?);
        let checked = (|| {
            let attempt = self.checked_attempt(target, actors, editor, ground)?;
            if self.pending_finish.is_some() {
                return Err(MiningRefusal::DelayedUnavailable);
            }
            if ground.tick() < attempt.ready {
                return Err(MiningRefusal::NotReady);
            }
            Ok(MiningProof {
                attempt,
                profile: attempt.profile,
                observed_tick: ground.tick(),
            })
        })();
        let proof = match checked {
            Ok(proof) => proof,
            Err(reason) => return self.refuse(sequence, reason),
        };
        let guard = self.sequence.stage_action(
            sequence,
            3,
            target,
            proof.attempt.custody.actor_revision,
            proof.attempt.custody.world_revision,
        )?;
        Ok(PreparedMiningChange {
            sequence: SequenceGuard::Action(guard),
            active: &mut self.active,
            next: None,
            pending_finish: &mut self.pending_finish,
            next_pending: None,
            outcome: Ok(Some(proof)),
        })
    }
    pub fn prepare_cancel(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actors: &Actors,
        editor: &ChunkEditor,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        let attempt = self.active;
        let (actor_revision, world_revision) = match attempt {
            Some(attempt) => (
                actors
                    .view(attempt.actor)
                    .map_or(attempt.custody.actor_revision, |actor| actor.revision),
                editor.revision(),
            ),
            None => (0, editor.revision()),
        };
        if sequence == 0 {
            let guard = self
                .sequence
                .stage_control(2, target, actor_revision, world_revision)?;
            Ok(PreparedMiningChange {
                sequence: SequenceGuard::Control(guard),
                active: &mut self.active,
                next: None,
                pending_finish: &mut self.pending_finish,
                next_pending: None,
                outcome: Ok(None),
            })
        } else {
            let guard =
                self.sequence
                    .stage_action(sequence, 2, target, actor_revision, world_revision)?;
            Ok(PreparedMiningChange {
                sequence: SequenceGuard::Action(guard),
                active: &mut self.active,
                next: None,
                pending_finish: &mut self.pending_finish,
                next_pending: None,
                outcome: Ok(None),
            })
        }
    }
}
const _: () = assert!(core::mem::size_of::<MiningProgress>() <= 512);
const _: () = assert!(core::mem::size_of::<PreparedMiningChange<'static>>() <= 1024);
