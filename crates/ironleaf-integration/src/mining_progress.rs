//! Original timed selected-tool custody over the existing action sequence.
//! Durations are explicit logical server intervals, never Minecraft timing facts.
use crate::{
    action_sequence::{
        ActionSequence, BreakAttempt, PreparedAction, PreparedControl, SequenceError,
    },
    actors::{ActorHandle, Actors},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    mining_resources::MiningResourceProfile,
    survival_slice::check_survival_boundary,
};
use ironleaf_model::BlockPos;
use ironleaf_sim::{ground_items::GroundItems, inventory::Stack};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningTiming {
    hand: u32,
    tool: u32,
}
impl MiningTiming {
    pub fn new(hand: u32, tool: u32) -> Result<Self, MiningRefusal> {
        if hand == 0 || tool == 0 {
            return Err(MiningRefusal::InvalidTiming);
        }
        Ok(Self { hand, tool })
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
    Sequence(SequenceError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedAttempt {
    actor: ActorHandle,
    custody: BreakAttempt,
    selected: u8,
    held: Option<Stack>,
    started: u64,
    ready: u64,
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
    selected: u8,
    timing: MiningTiming,
    profile: MiningResourceProfile,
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
        self.outcome
    }
}
impl MiningProgress {
    pub fn profile(&self) -> MiningResourceProfile {
        self.profile
    }
    pub fn timing(&self) -> MiningTiming {
        self.timing
    }
    pub fn new(profile: MiningResourceProfile, timing: MiningTiming) -> Self {
        Self {
            sequence: ActionSequence::new(),
            active: None,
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
    }
    fn refuse(
        &mut self,
        sequence: i32,
        reason: MiningRefusal,
    ) -> Result<PreparedMiningChange<'_>, SequenceError> {
        let next = self.active;
        let guard = self.sequence.stage_receipt(sequence)?;
        Ok(PreparedMiningChange {
            sequence: SequenceGuard::Action(guard),
            active: &mut self.active,
            next,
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
        // Negative/replayed predictions refuse before world, inventory or clock work.
        drop(self.sequence.stage_receipt(sequence)?);
        let candidate = (|| {
            let actor_view = actors
                .view(actor)
                .map_err(|_| MiningRefusal::ActorUnavailable)?;
            check_survival_boundary(editor.position(), context, actor_view.position)
                .map_err(|_| MiningRefusal::Boundary)?;
            check_survival_boundary(editor.position(), context, target)
                .map_err(|_| MiningRefusal::Boundary)?;
            let distance = [
                i64::from(target.x) - i64::from(actor_view.position.x),
                i64::from(target.y) - i64::from(actor_view.position.y),
                i64::from(target.z) - i64::from(actor_view.position.z),
            ];
            if distance.iter().any(|value| value.abs() > 3) {
                return Err(MiningRefusal::Reach);
            }
            if editor.default_state() == self.profile.material()
                || editor.block(target).ok() != Some(self.profile.material())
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
                    if stack.item() == self.profile.resource()
                        && stack.wear().is_none()
                        && stack.count() <= self.profile.resource_stack_limit() =>
                {
                    false
                }
                Some(stack)
                    if stack.item() == self.profile.tool()
                        && stack.count() == 1
                        && stack.wear().is_some_and(|wear| {
                            wear.maximum() == self.profile.tool_durability()
                        }) =>
                {
                    true
                }
                _ => return Err(MiningRefusal::HeldItem),
            };
            let started = ground.tick();
            let duration = if suitable_tool {
                self.timing.tool
            } else {
                self.timing.hand
            };
            let ready = started
                .checked_add(u64::from(duration))
                .ok_or(MiningRefusal::ClockOverflow)?;
            Ok(TimedAttempt {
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
                suitable_tool,
            })
        })();
        let candidate = match candidate {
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
            outcome: Ok(None),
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
            let attempt = self.active.ok_or(MiningRefusal::MissingAttempt)?;
            let actor = actors
                .view(attempt.actor)
                .map_err(|_| MiningRefusal::ActorUnavailable)?;
            let decision = self
                .sequence
                .stage_action(sequence, 3, target, actor.revision, editor.revision())
                .map_err(MiningRefusal::Sequence)?;
            drop(decision);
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
            if ground.tick() < attempt.ready {
                return Err(MiningRefusal::NotReady);
            }
            if editor.block(target).ok() != Some(self.profile.material()) {
                return Err(MiningRefusal::Target);
            }
            Ok(MiningProof {
                attempt,
                profile: self.profile,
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
                outcome: Ok(None),
            })
        }
    }
}
const _: () = assert!(core::mem::size_of::<MiningProgress>() <= 512);
const _: () = assert!(core::mem::size_of::<PreparedMiningChange<'static>>() <= 1024);
