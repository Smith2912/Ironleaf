//! Original readonly incoming body clearance against every existing actor.
use crate::{
    actor_sweep::{
        ActorSweepCredits, ActorSweepLimits, MAXIMUM_ACTOR_SWEEP_DISTANCE,
        MAXIMUM_ACTOR_SWEEP_LIVE, MAXIMUM_ACTOR_SWEEP_PAIRS, MAXIMUM_ACTOR_SWEEP_SLOTS,
    },
    actors::{ActorError, ActorHandle, Actors},
    block_selection::TICKS_PER_CELL,
    body_sweep::{SweepFraction, box_translation_time},
    occupancy::{BodyBox, BodyCatalog, MAXIMUM_BODY_BOXES, MAXIMUM_BODY_OFFSET_TICKS, TouchPolicy},
};
use ironleaf_model::BlockPos;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncomingBodyHit {
    pub handle: ActorHandle,
    pub incoming_box: usize,
    pub stationary_box: usize,
    pub time: SweepFraction,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncomingBodyReport {
    pub actor_change_revision: u64,
    pub inspected_slots: usize,
    pub box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncomingBodyError {
    InvalidLimits,
    InvalidBody,
    SlotLimit,
    ActorLimit,
    CoordinateOverflow,
    ComparisonLimit,
    SizeOverflow,
    WorkLimit,
    UnmappedActor(ActorHandle),
    Actor(ActorError),
    Blocked(IncomingBodyHit),
}

/// No mover is excluded. Missing existing mappings fail before known collisions,
/// even for an explicitly empty incoming body. Charges are logical allowances.
#[allow(clippy::too_many_arguments)]
pub fn inspect_incoming_body(
    actors: &Actors,
    bodies: &BodyCatalog,
    body: &[BodyBox],
    start: BlockPos,
    touch: TouchPolicy,
    limits: ActorSweepLimits,
    credits: &mut ActorSweepCredits,
) -> Result<IncomingBodyReport, IncomingBodyError> {
    if limits.maximum_distance_cells > MAXIMUM_ACTOR_SWEEP_DISTANCE
        || limits.maximum_slots > MAXIMUM_ACTOR_SWEEP_SLOTS
        || limits.maximum_box_pairs > MAXIMUM_ACTOR_SWEEP_PAIRS
    {
        return Err(IncomingBodyError::InvalidLimits);
    }
    if body.len() > MAXIMUM_BODY_BOXES {
        return Err(IncomingBodyError::InvalidBody);
    }
    for shape in body {
        for axis in 0..3 {
            if shape.min[axis] >= shape.max[axis]
                || shape.min[axis] < -MAXIMUM_BODY_OFFSET_TICKS
                || shape.max[axis] > MAXIMUM_BODY_OFFSET_TICKS
            {
                return Err(IncomingBodyError::InvalidBody);
            }
        }
    }
    let slots = actors.slot_count();
    if slots > limits.maximum_slots {
        return Err(IncomingBodyError::SlotLimit);
    }
    let live = actors.count();
    if live > MAXIMUM_ACTOR_SWEEP_LIVE {
        return Err(IncomingBodyError::ActorLimit);
    }
    let base = corner(start)?;
    let pairs = live
        .checked_mul(body.len())
        .and_then(|count| count.checked_mul(bodies.max_boxes_per_actor()))
        .ok_or(IncomingBodyError::SizeOverflow)?;
    if pairs > limits.maximum_box_pairs {
        return Err(IncomingBodyError::ComparisonLimit);
    }
    if credits.slots < slots || credits.box_pairs < pairs {
        return Err(IncomingBodyError::WorkLimit);
    }
    credits.slots -= slots;
    credits.box_pairs -= pairs;
    for slot in 0..slots {
        if let Some(handle) = actors.handle_at_slot(slot) {
            bodies
                .boxes(handle)
                .ok_or(IncomingBodyError::UnmappedActor(handle))?;
        }
    }
    // Zero displacement makes every admitted overlap's entry time zero. Stable
    // traversal chooses physical slot, incoming box, then stationary box.
    for slot in 0..slots {
        if let Some(handle) = actors.handle_at_slot(slot) {
            let fixed = bodies
                .boxes(handle)
                .ok_or(IncomingBodyError::UnmappedActor(handle))?;
            let position = actors
                .view(handle)
                .map_err(IncomingBodyError::Actor)?
                .position;
            let fixed_base = corner(position)?;
            for (incoming_box, shape) in body.iter().enumerate() {
                let min = offset(base, shape.min)?;
                let max = offset(base, shape.max)?;
                for (stationary_box, other) in fixed.iter().enumerate() {
                    let fixed_min = offset(fixed_base, other.min)?;
                    let fixed_max = offset(fixed_base, other.max)?;
                    if let Some(time) =
                        box_translation_time(min, max, [0; 3], fixed_min, fixed_max, touch)
                    {
                        return Err(IncomingBodyError::Blocked(IncomingBodyHit {
                            handle,
                            incoming_box,
                            stationary_box,
                            time,
                        }));
                    }
                }
            }
        }
    }
    Ok(IncomingBodyReport {
        actor_change_revision: actors.change_revision(),
        inspected_slots: slots,
        box_pairs: pairs,
    })
}
fn corner(position: BlockPos) -> Result<[i64; 3], IncomingBodyError> {
    let mut result = [0; 3];
    for (axis, value) in [position.x, position.y, position.z].into_iter().enumerate() {
        result[axis] = i64::from(value)
            .checked_mul(i64::from(TICKS_PER_CELL))
            .ok_or(IncomingBodyError::CoordinateOverflow)?;
    }
    Ok(result)
}
fn offset(base: [i64; 3], offsets: [i32; 3]) -> Result<[i64; 3], IncomingBodyError> {
    let mut result = [0; 3];
    for axis in 0..3 {
        result[axis] = base[axis]
            .checked_add(i64::from(offsets[axis]))
            .ok_or(IncomingBodyError::CoordinateOverflow)?;
    }
    Ok(result)
}
