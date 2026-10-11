//! Original point-cell movement against currently resident chunks, without I/O.
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::movement::{MotionDelta, MotionError, MotionLimits, MotionReport, move_point};

use crate::session::WorldSession;

/// The caller supplies collision meaning for opaque original block-state IDs.
/// Does not load chunks, edit world state, advance session steps or persist actors.
/// Failed motion preserves the actor; caller callback side effects are not rolled back.
pub fn move_session_point(
    session: &WorldSession,
    actor: &mut BlockPos,
    delta: MotionDelta,
    limits: MotionLimits,
    solid: impl FnMut(BlockState) -> bool,
) -> Result<MotionReport, MotionError> {
    move_point(
        actor,
        delta,
        limits,
        |position| session.block(position),
        solid,
    )
}
