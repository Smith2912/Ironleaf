//! Original bounded integer-cell point movement, not game physics or AABB motion.
use ironleaf_model::{BlockPos, BlockState, WorldError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionDelta {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionLimits {
    pub maximum_distance_cells: u32,
    pub maximum_queries: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionReport {
    pub position: BlockPos,
    pub blocked_axes: [bool; 3],
    pub queries: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionError {
    DistanceLimit,
    CoordinateOverflow,
    QueryLimit,
    World(WorldError),
    StartingBlocked,
}

fn blocked(
    position: BlockPos,
    queries: &mut usize,
    maximum_queries: usize,
    query: &mut impl FnMut(BlockPos) -> Result<BlockState, WorldError>,
    solid: &mut impl FnMut(BlockState) -> bool,
) -> Result<bool, MotionError> {
    if *queries >= maximum_queries {
        return Err(MotionError::QueryLimit);
    }
    *queries += 1; // The budget check makes increment representable.
    let state = query(position).map_err(MotionError::World)?;
    Ok(solid(state))
}

/// Validates requested distance/endpoints before queries. Queries start at the
/// actor, then walk unit cells on X, Y, Z. Solid stops only its current axis.
/// Every returned error preserves the actor; callback effects are not rolled back.
pub fn move_point(
    actor: &mut BlockPos,
    delta: MotionDelta,
    limits: MotionLimits,
    mut query: impl FnMut(BlockPos) -> Result<BlockState, WorldError>,
    mut solid: impl FnMut(BlockState) -> bool,
) -> Result<MotionReport, MotionError> {
    let distance = u64::from(delta.x.unsigned_abs())
        .checked_add(u64::from(delta.y.unsigned_abs()))
        .and_then(|value| value.checked_add(u64::from(delta.z.unsigned_abs())))
        .ok_or(MotionError::DistanceLimit)?;
    if distance > u64::from(limits.maximum_distance_cells) {
        return Err(MotionError::DistanceLimit);
    }
    // Conservative even when an intervening solid cell would stop the axis.
    actor
        .x
        .checked_add(delta.x)
        .ok_or(MotionError::CoordinateOverflow)?;
    actor
        .y
        .checked_add(delta.y)
        .ok_or(MotionError::CoordinateOverflow)?;
    actor
        .z
        .checked_add(delta.z)
        .ok_or(MotionError::CoordinateOverflow)?;
    let mut position = *actor;
    let mut queries = 0;
    if blocked(
        position,
        &mut queries,
        limits.maximum_queries,
        &mut query,
        &mut solid,
    )? {
        return Err(MotionError::StartingBlocked);
    }
    let mut blocked_axes = [false; 3];
    for (axis, amount) in [delta.x, delta.y, delta.z].into_iter().enumerate() {
        for _ in 0..amount.unsigned_abs() {
            let mut next = position;
            let coordinate = match axis {
                0 => &mut next.x,
                1 => &mut next.y,
                _ => &mut next.z,
            };
            *coordinate = coordinate
                .checked_add(amount.signum())
                .ok_or(MotionError::CoordinateOverflow)?;
            if blocked(
                next,
                &mut queries,
                limits.maximum_queries,
                &mut query,
                &mut solid,
            )? {
                blocked_axes[axis] = true;
                break;
            }
            position = next;
        }
    }
    *actor = position;
    Ok(MotionReport {
        position,
        blocked_axes,
        queries,
    })
}
