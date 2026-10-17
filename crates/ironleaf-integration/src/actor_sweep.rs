//! Original bounded translation against stationary actor bodies.
use crate::{
    actors::{ActorError, ActorHandle, Actors},
    block_selection::TICKS_PER_CELL,
    body_sweep::{SweepFraction, box_translation_time},
    occupancy::{BodyCatalog, TouchPolicy},
};
use ironleaf_model::BlockPos;
use ironleaf_sim::movement::MotionDelta;
pub const MAXIMUM_ACTOR_SWEEP_DISTANCE: u32 = 64;
pub const MAXIMUM_ACTOR_SWEEP_SLOTS: usize = 4096;
pub const MAXIMUM_ACTOR_SWEEP_PAIRS: usize = 16_384;
pub const MAXIMUM_ACTOR_SWEEP_LIVE: usize = 256;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorSweepLimits {
    pub maximum_distance_cells: u32,
    pub maximum_slots: usize,
    pub maximum_box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorSweepCredits {
    pub slots: usize,
    pub box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorSweepHit {
    pub handle: ActorHandle,
    pub moving_box: usize,
    pub stationary_box: usize,
    pub time: SweepFraction,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorSweepReport {
    pub start: BlockPos,
    pub end: BlockPos,
    pub actor_change_revision: u64,
    pub inspected_slots: usize,
    pub box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorSweepError {
    InvalidLimits,
    SlotLimit,
    ActorLimit,
    DistanceLimit,
    CoordinateOverflow,
    ComparisonLimit,
    SizeOverflow,
    WorkLimit,
    UnmappedActor(ActorHandle),
    Actor(ActorError),
    Blocked(ActorSweepHit),
}
#[allow(clippy::too_many_arguments)]
pub fn inspect_actor_sweep(
    actors: &Actors,
    bodies: &BodyCatalog,
    mover: ActorHandle,
    delta: MotionDelta,
    touch: TouchPolicy,
    limits: ActorSweepLimits,
    credits: &mut ActorSweepCredits,
) -> Result<ActorSweepReport, ActorSweepError> {
    if limits.maximum_distance_cells > MAXIMUM_ACTOR_SWEEP_DISTANCE
        || limits.maximum_slots > MAXIMUM_ACTOR_SWEEP_SLOTS
        || limits.maximum_box_pairs > MAXIMUM_ACTOR_SWEEP_PAIRS
    {
        return Err(ActorSweepError::InvalidLimits);
    }
    let slots = actors.slot_count();
    if slots > limits.maximum_slots {
        return Err(ActorSweepError::SlotLimit);
    }
    let live = actors.count();
    if live > MAXIMUM_ACTOR_SWEEP_LIVE {
        return Err(ActorSweepError::ActorLimit);
    }
    let start = actors.view(mover).map_err(ActorSweepError::Actor)?.position;
    let moving = bodies
        .boxes(mover)
        .ok_or(ActorSweepError::UnmappedActor(mover))?;
    let movement = [delta.x, delta.y, delta.z];
    let distance: u64 = movement
        .iter()
        .map(|value| u64::from(value.unsigned_abs()))
        .sum();
    if distance > u64::from(limits.maximum_distance_cells) {
        return Err(ActorSweepError::DistanceLimit);
    }
    let end = BlockPos {
        x: start
            .x
            .checked_add(delta.x)
            .ok_or(ActorSweepError::CoordinateOverflow)?,
        y: start
            .y
            .checked_add(delta.y)
            .ok_or(ActorSweepError::CoordinateOverflow)?,
        z: start
            .z
            .checked_add(delta.z)
            .ok_or(ActorSweepError::CoordinateOverflow)?,
    };
    let origin = corner(start)?;
    let delta_ticks = movement.map(|value| i64::from(value) * i64::from(TICKS_PER_CELL));
    let others = live.checked_sub(1).ok_or(ActorSweepError::SizeOverflow)?;
    let pairs = others
        .checked_mul(moving.len())
        .and_then(|count| count.checked_mul(bodies.max_boxes_per_actor()))
        .ok_or(ActorSweepError::SizeOverflow)?;
    if pairs > limits.maximum_box_pairs {
        return Err(ActorSweepError::ComparisonLimit);
    }
    if credits.slots < slots || credits.box_pairs < pairs {
        return Err(ActorSweepError::WorkLimit);
    }
    credits.slots -= slots;
    credits.box_pairs -= pairs;
    // Required even with an empty mover; missing evidence is never implicit empty.
    for slot in 0..slots {
        if let Some(handle) = actors.handle_at_slot(slot) {
            bodies
                .boxes(handle)
                .ok_or(ActorSweepError::UnmappedActor(handle))?;
        }
    }
    let mut best: Option<ActorSweepHit> = None;
    for slot in 0..slots {
        if let Some(handle) = actors.handle_at_slot(slot) {
            if handle == mover {
                continue;
            }
            let fixed = bodies
                .boxes(handle)
                .ok_or(ActorSweepError::UnmappedActor(handle))?;
            let position = actors
                .view(handle)
                .map_err(ActorSweepError::Actor)?
                .position;
            let base = corner(position)?;
            for (moving_box, shape) in moving.iter().enumerate() {
                let min = offset(origin, shape.min)?;
                let max = offset(origin, shape.max)?;
                for (stationary_box, other) in fixed.iter().enumerate() {
                    let fixed_min = offset(base, other.min)?;
                    let fixed_max = offset(base, other.max)?;
                    if let Some(time) =
                        box_translation_time(min, max, delta_ticks, fixed_min, fixed_max, touch)
                    {
                        if best
                            .as_ref()
                            .is_none_or(|previous| time.less(previous.time))
                        {
                            best = Some(ActorSweepHit {
                                handle,
                                moving_box,
                                stationary_box,
                                time,
                            });
                        }
                    }
                }
            }
        }
    }
    if let Some(hit) = best {
        return Err(ActorSweepError::Blocked(hit));
    }
    Ok(ActorSweepReport {
        start,
        end,
        actor_change_revision: actors.change_revision(),
        inspected_slots: slots,
        box_pairs: pairs,
    })
}
fn corner(position: BlockPos) -> Result<[i64; 3], ActorSweepError> {
    let mut result = [0; 3];
    for (axis, value) in [position.x, position.y, position.z].into_iter().enumerate() {
        result[axis] = i64::from(value)
            .checked_mul(i64::from(TICKS_PER_CELL))
            .ok_or(ActorSweepError::CoordinateOverflow)?;
    }
    Ok(result)
}
fn offset(base: [i64; 3], offsets: [i32; 3]) -> Result<[i64; 3], ActorSweepError> {
    let mut result = [0; 3];
    for axis in 0..3 {
        result[axis] = base[axis]
            .checked_add(i64::from(offsets[axis]))
            .ok_or(ActorSweepError::CoordinateOverflow)?;
    }
    Ok(result)
}
