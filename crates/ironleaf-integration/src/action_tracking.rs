//! Original shared action-state wrapper; no clock or authentication authority.
use crate::action_sequence::{ActionSequence, PreparedAction, PreparedControl, SequenceError};
use crate::mining_progress::{MiningProgress, MiningRefusal};
use ironleaf_model::BlockPos;

#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "fixed bounded same-owner action state stays inline to avoid allocation on custody/output paths"
)]
pub enum ActionTracking {
    Legacy(ActionSequence),
    Resource(MiningProgress),
}
impl ActionTracking {
    pub fn pending_ack(&self) -> Option<i32> {
        match self {
            Self::Legacy(value) => value.pending_ack(),
            Self::Resource(value) => value.pending_ack(),
        }
    }
    pub fn take_tick_ack(&mut self) -> Option<i32> {
        match self {
            Self::Legacy(value) => value.take_tick_ack(),
            Self::Resource(value) => value.take_tick_ack(),
        }
    }
    pub fn invalidate_world(&mut self, revision: u64) {
        match self {
            Self::Legacy(value) => value.invalidate_world(revision),
            Self::Resource(value) => value.invalidate_world(revision),
        }
    }
    /// A committed held-item custody change invalidates mining, while keeping
    /// the last prediction and its pending acknowledgement intact.
    pub fn cancel_mining(&mut self) {
        match self {
            Self::Legacy(value) => value.cancel_attempt(),
            Self::Resource(value) => value.cancel(),
        }
    }
    pub fn stage_action(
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
    pub fn stage_control(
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
    pub fn stage_placement(
        &mut self,
        sequence: i32,
    ) -> Result<PreparedAction<'_>, SequenceError> {
        match self {
            Self::Legacy(value) => value.stage_placement(sequence),
            Self::Resource(value) => value.prepare_placement(sequence),
        }
    }
    pub fn stage_receipt(
        &mut self,
        sequence: i32,
    ) -> Result<PreparedAction<'_>, SequenceError> {
        match self {
            Self::Legacy(value) => value.stage_receipt(sequence),
            Self::Resource(value) => value.prepare_receipt(sequence),
        }
    }
    pub fn select(&mut self, selected: u8) -> Result<(), MiningRefusal> {
        if let Self::Resource(value) = self {
            value.select_slot(selected)?;
        }
        Ok(())
    }
}
