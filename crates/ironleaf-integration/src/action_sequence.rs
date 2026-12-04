//! Fixed-size original break and deferred receipt policy informed by M62 facts.
//! Strict sequence ordering and supported actions are original host policy.
//! No authentication, timers, dig progress, drops or mutation-success proof.
use ironleaf_model::BlockPos;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreakAttempt {
    pub target: BlockPos,
    pub actor_revision: u64,
    pub world_revision: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionDecision {
    Started,
    DirectionChanged,
    Aborted,
    Break(BreakAttempt),
    Placement,
    Receipt,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceError {
    NegativeSequence,
    StaleSequence,
    UnsupportedAction,
    MissingAttempt,
    TargetMismatch,
    RevisionMismatch,
}

/// One current attempt and one maximum pending receipt; no queue or allocation.
#[derive(Debug, Default)]
pub struct ActionSequence {
    last_sequence: Option<i32>,
    pending_ack: Option<i32>,
    attempt: Option<BreakAttempt>,
}
#[derive(Debug, Clone, Copy)]
struct Candidate {
    sequence: i32,
    attempt: Option<BreakAttempt>,
    decision: ActionDecision,
}

/// Exclusive fixed-size candidate. Dropping it preserves all tracking fields.
/// The host stages this before model mutation, then commits the receipt even if
/// that model operation refuses. An acknowledgement proves receipt, not success.
#[must_use = "commit the accepted receipt after model handling or discard unchanged"]
#[derive(Debug)]
pub struct PreparedAction<'a> {
    owner: &'a mut ActionSequence,
    candidate: Candidate,
}
/// A nonpredictive client control owns only cancellation/direction custody.
/// Committing cannot create a receipt or change the prediction high-water mark.
#[must_use = "commit the validated control or drop it without changing custody"]
pub struct PreparedControl<'a> {
    owner: &'a mut ActionSequence,
    attempt: Option<BreakAttempt>,
    decision: ActionDecision,
}

/// Crate-private half of an actual accounted-pickup composition. It changes no
/// sequence/ACK and cannot be minted from a caller-supplied revision refresh.
pub(crate) struct PreparedPickupAttempt<'a> {
    owner: &'a mut ActionSequence,
    next: BreakAttempt,
}
impl PreparedPickupAttempt<'_> {
    pub(crate) fn commit(self) {
        self.owner.attempt = Some(self.next);
    }
}
/// Only the actual prepared motion owner can supply a revision transition.
pub(crate) struct PreparedMotionAttempt<'a> {
    owner: &'a mut ActionSequence,
    next: Option<BreakAttempt>,
}
impl PreparedMotionAttempt<'_> {
    pub(crate) fn commit_shared_ack(self) {
        self.owner.attempt = self.next;
        self.owner.pending_ack = None;
    }
    pub(crate) fn commit(self) {
        self.owner.attempt = self.next;
    }
}
impl PreparedControl<'_> {
    pub fn decision(&self) -> ActionDecision {
        self.decision
    }
    pub fn commit(self) {
        self.owner.attempt = self.attempt;
    }
}
impl PreparedAction<'_> {
    pub fn decision(&self) -> ActionDecision {
        self.candidate.decision
    }
    pub fn sequence(&self) -> i32 {
        self.candidate.sequence
    }
    /// No allocation, callback or returned error occurs after host model mutation.
    pub fn commit(self) {
        self.owner.last_sequence = Some(self.candidate.sequence);
        self.owner.pending_ack = Some(self.candidate.sequence);
        self.owner.attempt = self.candidate.attempt;
    }
}
impl ActionSequence {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn last_sequence(&self) -> Option<i32> {
        self.last_sequence
    }
    pub fn pending_ack(&self) -> Option<i32> {
        self.pending_ack
    }
    pub fn attempt(&self) -> Option<BreakAttempt> {
        self.attempt
    }
    /// Trusted selection/correction cancellation preserves receipt and replay
    /// high-water custody. Clearing an attempt can never grant a block effect.
    pub fn cancel_attempt(&mut self) {
        self.attempt = None;
    }
    pub(crate) fn stage_motion_continuity<'a>(
        &'a mut self,
        expected: BreakAttempt,
        movement: &crate::fractional_survival::PreparedSurvivalMotion<'_>,
        allow_airborne: bool,
    ) -> Result<PreparedMotionAttempt<'a>, SequenceError> {
        if self.attempt != Some(expected) || !movement.matches_mining_source(expected) {
            return Err(SequenceError::RevisionMismatch);
        }
        let next = movement
            .preserves_mining_target(expected.target, allow_airborne)
            .then_some(BreakAttempt {
                actor_revision: movement.preview().actor_revision,
                ..expected
            });
        Ok(PreparedMotionAttempt { owner: self, next })
    }
    pub(crate) fn stage_shared_motion_continuity<'a>(
        &'a mut self,
        expected: BreakAttempt,
        movement: &crate::shared_alpha_owner::SharedMotionWitness<'_>,
        allow_airborne: bool,
    ) -> Result<PreparedMotionAttempt<'a>, SequenceError> {
        if self.attempt != Some(expected) || !movement.matches_mining_source(expected) {
            return Err(SequenceError::RevisionMismatch);
        }
        let next = movement
            .preserves_mining_target(expected.target, allow_airborne)
            .then_some(BreakAttempt {
                actor_revision: movement.actor_revision(),
                ..expected
            });
        Ok(PreparedMotionAttempt { owner: self, next })
    }
    pub(crate) fn stage_pickup_rebase<'a>(
        &'a mut self,
        expected: BreakAttempt,
        pickup: &crate::mining_harvest::PreparedAccountedPickup<'_>,
    ) -> Result<PreparedPickupAttempt<'a>, SequenceError> {
        if self.attempt != Some(expected) {
            return Err(SequenceError::RevisionMismatch);
        }
        let report = pickup.report().inventory;
        if expected.actor_revision.checked_add(1) != Some(report.revision) || report.accepted == 0 {
            return Err(SequenceError::RevisionMismatch);
        }
        Ok(PreparedPickupAttempt {
            owner: self,
            next: BreakAttempt {
                actor_revision: report.revision,
                ..expected
            },
        })
    }
    pub(crate) fn stage_survival_pickup_rebase<'a>(
        &'a mut self,
        expected: BreakAttempt,
        pickup: &crate::fractional_survival::ControlledPickupCapability<'_, '_>,
    ) -> Result<PreparedPickupAttempt<'a>, SequenceError> {
        if self.attempt != Some(expected)
            || !pickup.valid_decrement()
            || expected.actor_revision.checked_add(1) != Some(pickup.report().revision)
        {
            return Err(SequenceError::RevisionMismatch);
        }
        Ok(PreparedPickupAttempt {
            owner: self,
            next: BreakAttempt {
                actor_revision: pickup.report().revision,
                ..expected
            },
        })
    }
    /// Only the actual shared prepared pickup may advance a retained attempt.
    /// This preserves sequence/ACK state and cannot refresh from caller revisions.
    pub(crate) fn stage_shared_pickup_rebase<'a>(
        &'a mut self,
        expected: BreakAttempt,
        pickup: &crate::shared_alpha_owner::SharedV2PickupCapability<'_, '_>,
    ) -> Result<PreparedPickupAttempt<'a>, SequenceError> {
        let report = pickup.report();
        if self.attempt != Some(expected)
            || !pickup.valid_decrement()
            || expected.world_revision != pickup.world_revision()
            || expected.actor_revision.checked_add(1) != Some(report.revision)
            || report.accepted == 0
        {
            return Err(SequenceError::RevisionMismatch);
        }
        Ok(PreparedPickupAttempt {
            owner: self,
            next: BreakAttempt {
                actor_revision: report.revision,
                ..expected
            },
        })
    }
    /// Trusted completion of an already-received finish. This cannot advance a
    /// client sequence or mint another receipt; the original attempt must match.
    pub(crate) fn stage_completion(
        &mut self,
        expected: BreakAttempt,
    ) -> Result<PreparedControl<'_>, SequenceError> {
        let attempt = self.attempt.ok_or(SequenceError::MissingAttempt)?;
        if attempt.target != expected.target {
            return Err(SequenceError::TargetMismatch);
        }
        if attempt != expected {
            return Err(SequenceError::RevisionMismatch);
        }
        Ok(PreparedControl {
            owner: self,
            attempt: None,
            decision: ActionDecision::Break(attempt),
        })
    }
    /// Only direction and abort controls; never start, finish or retarget.
    /// Cancellation can clear matching stale custody but cannot grant an effect.
    pub fn stage_control(
        &mut self,
        status: u8,
        target: BlockPos,
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedControl<'_>, SequenceError> {
        if !matches!(status, 1 | 2) {
            return Err(SequenceError::UnsupportedAction);
        }
        let attempt = self.attempt.ok_or(SequenceError::MissingAttempt)?;
        if attempt.target != target {
            return Err(SequenceError::TargetMismatch);
        }
        if status == 1
            && (attempt.actor_revision != actor_revision
                || attempt.world_revision != world_revision)
        {
            return Err(SequenceError::RevisionMismatch);
        }
        Ok(PreparedControl {
            owner: self,
            attempt: if status == 2 { None } else { Some(attempt) },
            decision: if status == 2 {
                ActionDecision::Aborted
            } else {
                ActionDecision::DirectionChanged
            },
        })
    }
    fn validate_sequence(&self, sequence: i32) -> Result<(), SequenceError> {
        if sequence < 0 {
            return Err(SequenceError::NegativeSequence);
        }
        if self.last_sequence.is_some_and(|last| sequence <= last) {
            return Err(SequenceError::StaleSequence);
        }
        Ok(())
    }
    pub fn stage_action(
        &mut self,
        sequence: i32,
        status: u8,
        target: BlockPos,
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedAction<'_>, SequenceError> {
        self.validate_sequence(sequence)?;
        let (attempt, decision) = match status {
            0 => (
                Some(BreakAttempt {
                    target,
                    actor_revision,
                    world_revision,
                }),
                ActionDecision::Started,
            ),
            1 => {
                let attempt = self.attempt.ok_or(SequenceError::MissingAttempt)?;
                if attempt.target != target {
                    return Err(SequenceError::TargetMismatch);
                }
                if attempt.actor_revision != actor_revision
                    || attempt.world_revision != world_revision
                {
                    return Err(SequenceError::RevisionMismatch);
                }
                (Some(attempt), ActionDecision::DirectionChanged)
            }
            2 => (None, ActionDecision::Aborted),
            3 => {
                let attempt = self.attempt.ok_or(SequenceError::MissingAttempt)?;
                if attempt.target != target {
                    return Err(SequenceError::TargetMismatch);
                }
                if attempt.actor_revision != actor_revision
                    || attempt.world_revision != world_revision
                {
                    return Err(SequenceError::RevisionMismatch);
                }
                (None, ActionDecision::Break(attempt))
            }
            _ => return Err(SequenceError::UnsupportedAction),
        };
        Ok(PreparedAction {
            owner: self,
            candidate: Candidate {
                sequence,
                attempt,
                decision,
            },
        })
    }
    /// Atomic instant break on START without creating an ongoing attempt.
    pub(crate) fn stage_instant_break(
        &mut self,
        sequence: i32,
        target: BlockPos,
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedAction<'_>, SequenceError> {
        self.validate_sequence(sequence)?;
        Ok(PreparedAction {
            owner: self,
            candidate: Candidate {
                sequence,
                attempt: None,
                decision: ActionDecision::Break(BreakAttempt {
                    target,
                    actor_revision,
                    world_revision,
                }),
            },
        })
    }
    /// Record a parsed, sequence-valid request that host policy refuses (for
    /// example an unsupported action or stale break target/revision). It changes
    /// no attempt and proves no acceptance. Negative/stale sequences still fail.
    pub fn stage_receipt(&mut self, sequence: i32) -> Result<PreparedAction<'_>, SequenceError> {
        self.validate_sequence(sequence)?;
        let attempt = self.attempt;
        Ok(PreparedAction {
            owner: self,
            candidate: Candidate {
                sequence,
                attempt,
                decision: ActionDecision::Receipt,
            },
        })
    }
    /// Stage a placement receipt without prematurely invalidating a break. The
    /// host calls invalidate_world after model handling and receipt installation.
    pub fn stage_placement(&mut self, sequence: i32) -> Result<PreparedAction<'_>, SequenceError> {
        self.validate_sequence(sequence)?;
        let attempt = self.attempt;
        Ok(PreparedAction {
            owner: self,
            candidate: Candidate {
                sequence,
                attempt,
                decision: ActionDecision::Placement,
            },
        })
    }
    /// A failed/no-change placement preserves the attempt. An actual new world
    /// revision invalidates it. Actor revision changes are checked at STOP.
    pub fn invalidate_world(&mut self, actual_revision: u64) {
        if self
            .attempt
            .is_some_and(|attempt| attempt.world_revision != actual_revision)
        {
            self.attempt = None;
        }
    }
    /// Explicit listener-tick consumption only; never automatic or success proof.
    pub fn take_tick_ack(&mut self) -> Option<i32> {
        self.pending_ack.take()
    }
}
const _: () = assert!(core::mem::size_of::<ActionSequence>() <= 80);
const _: () = assert!(core::mem::size_of::<PreparedAction<'static>>() <= 128);
