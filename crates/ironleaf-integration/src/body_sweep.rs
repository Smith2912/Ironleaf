//! Original readonly whole-segment body translation; no sliding or game physics.
use crate::{
    block_selection::{ShapeCatalog, TICKS_PER_CELL},
    occupancy::{BodyBox, MAXIMUM_BODY_BOXES, MAXIMUM_BODY_OFFSET_TICKS, TouchPolicy},
    session::WorldSession,
};
use ironleaf_model::{BlockPos, BlockState, WorldError};
use ironleaf_sim::movement::MotionDelta;

pub const MAXIMUM_SWEEP_DISTANCE: u32 = 64;
pub const MAXIMUM_SWEEP_CELLS: usize = 4096;
pub const MAXIMUM_SWEEP_PAIRS: usize = 262_144;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SweepLimits {
    pub maximum_distance_cells: u32,
    pub maximum_candidate_cells: usize,
    pub maximum_box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SweepCredits {
    pub cells: usize,
    pub box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SweepFraction {
    numerator: u64,
    denominator: u64,
}
impl SweepFraction {
    pub fn numerator(self) -> u64 {
        self.numerator
    }
    pub fn denominator(self) -> u64 {
        self.denominator
    }
    pub(crate) fn less(self, other: Self) -> bool {
        i128::from(self.numerator) * i128::from(other.denominator)
            < i128::from(other.numerator) * i128::from(self.denominator)
    }
    fn from_time(time: Time) -> Self {
        let numerator = time.numerator as u64;
        let denominator = time.denominator as u64;
        let mut a = numerator;
        let mut b = denominator;
        while b != 0 {
            let remainder = a % b;
            a = b;
            b = remainder;
        }
        Self {
            numerator: numerator / a,
            denominator: denominator / a,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SweepHit {
    pub position: BlockPos,
    pub body_box: usize,
    pub world_box: usize,
    pub time: SweepFraction,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SweepReport {
    pub start: BlockPos,
    pub end: BlockPos,
    pub world_step: u64,
    pub world_owner: u64,
    pub charged_cells: usize,
    pub box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepError {
    InvalidLimits,
    BodyLimit,
    InvalidBody,
    DistanceLimit,
    CoordinateOverflow,
    CandidateLimit,
    ComparisonLimit,
    SizeOverflow,
    WorkLimit,
    World {
        position: BlockPos,
        error: WorldError,
    },
    UnmappedState(BlockState),
    Blocked(SweepHit),
}
#[derive(Clone, Copy)]
struct Time {
    numerator: i64,
    denominator: i64,
}
impl Time {
    fn less(self, other: Self) -> bool {
        i128::from(self.numerator) * i128::from(other.denominator)
            < i128::from(other.numerator) * i128::from(self.denominator)
    }
}
const ZERO: Time = Time {
    numerator: 0,
    denominator: 1,
};
const ONE: Time = Time {
    numerator: 1,
    denominator: 1,
};

#[allow(clippy::too_many_arguments)]
pub fn inspect_body_sweep(
    session: &WorldSession,
    catalog: &ShapeCatalog,
    body: &[BodyBox],
    start: BlockPos,
    delta: MotionDelta,
    touch: TouchPolicy,
    limits: SweepLimits,
    credits: &mut SweepCredits,
) -> Result<SweepReport, SweepError> {
    if limits.maximum_distance_cells > MAXIMUM_SWEEP_DISTANCE
        || limits.maximum_candidate_cells > MAXIMUM_SWEEP_CELLS
        || limits.maximum_box_pairs > MAXIMUM_SWEEP_PAIRS
    {
        return Err(SweepError::InvalidLimits);
    }
    if body.len() > MAXIMUM_BODY_BOXES {
        return Err(SweepError::BodyLimit);
    }
    for shape in body {
        for axis in 0..3 {
            if shape.min[axis] >= shape.max[axis]
                || shape.min[axis] < -MAXIMUM_BODY_OFFSET_TICKS
                || shape.max[axis] > MAXIMUM_BODY_OFFSET_TICKS
            {
                return Err(SweepError::InvalidBody);
            }
        }
    }
    let movement = [delta.x, delta.y, delta.z];
    let distance: u64 = movement
        .iter()
        .map(|value| u64::from(value.unsigned_abs()))
        .sum();
    if distance > u64::from(limits.maximum_distance_cells) {
        return Err(SweepError::DistanceLimit);
    }
    let end = BlockPos {
        x: start
            .x
            .checked_add(delta.x)
            .ok_or(SweepError::CoordinateOverflow)?,
        y: start
            .y
            .checked_add(delta.y)
            .ok_or(SweepError::CoordinateOverflow)?,
        z: start
            .z
            .checked_add(delta.z)
            .ok_or(SweepError::CoordinateOverflow)?,
    };
    let start_ticks = corner(start)?;
    let end_ticks = corner(end)?;
    let motion_ticks = movement.map(|value| i64::from(value) * i64::from(TICKS_PER_CELL));
    let mut low = [0i32; 3];
    let mut high = [0i32; 3];
    let mut volume = if body.is_empty() { 0 } else { 1usize };
    if !body.is_empty() {
        for axis in 0..3 {
            let mut minimum = i64::MAX;
            let mut maximum = i64::MIN;
            for shape in body {
                let min = start_ticks[axis]
                    .min(end_ticks[axis])
                    .checked_add(i64::from(shape.min[axis]))
                    .ok_or(SweepError::CoordinateOverflow)?;
                let max = start_ticks[axis]
                    .max(end_ticks[axis])
                    .checked_add(i64::from(shape.max[axis]))
                    .ok_or(SweepError::CoordinateOverflow)?;
                minimum = minimum.min(min);
                maximum = maximum.max(max);
            }
            let unit = i64::from(TICKS_PER_CELL);
            let mut first = minimum.div_euclid(unit);
            let last = match touch {
                TouchPolicy::Blocks => {
                    if minimum.rem_euclid(unit) == 0 {
                        first = first.checked_sub(1).ok_or(SweepError::CoordinateOverflow)?;
                    }
                    maximum.div_euclid(unit)
                }
                TouchPolicy::Allows => maximum
                    .checked_sub(1)
                    .ok_or(SweepError::CoordinateOverflow)?
                    .div_euclid(unit),
            };
            low[axis] = i32::try_from(first).map_err(|_| SweepError::CoordinateOverflow)?;
            high[axis] = i32::try_from(last).map_err(|_| SweepError::CoordinateOverflow)?;
            let extent = usize::try_from(last - first + 1).map_err(|_| SweepError::SizeOverflow)?;
            volume = volume.checked_mul(extent).ok_or(SweepError::SizeOverflow)?;
        }
    }
    if volume > limits.maximum_candidate_cells {
        return Err(SweepError::CandidateLimit);
    }
    let pairs = volume
        .checked_mul(body.len())
        .and_then(|value| value.checked_mul(catalog.max_boxes_per_state()))
        .ok_or(SweepError::SizeOverflow)?;
    if pairs > limits.maximum_box_pairs {
        return Err(SweepError::ComparisonLimit);
    }
    let charged_cells = volume.checked_add(2).ok_or(SweepError::SizeOverflow)?;
    if credits.cells < charged_cells || credits.box_pairs < pairs {
        return Err(SweepError::WorkLimit);
    }
    credits.cells -= charged_cells;
    credits.box_pairs -= pairs;
    for position in [start, end] {
        session
            .block(position)
            .map_err(|error| SweepError::World { position, error })?;
    }
    if !body.is_empty() {
        // All resident/mapping evidence is required before accepting any hit.
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    let position = BlockPos { x, y, z };
                    let state = session
                        .block(position)
                        .map_err(|error| SweepError::World { position, error })?;
                    catalog
                        .shapes(state)
                        .ok_or(SweepError::UnmappedState(state))?;
                }
            }
        }
        let mut best: Option<(SweepHit, Time)> = None;
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    let position = BlockPos { x, y, z };
                    let state = session
                        .block(position)
                        .map_err(|error| SweepError::World { position, error })?;
                    let shapes = catalog
                        .shapes(state)
                        .ok_or(SweepError::UnmappedState(state))?;
                    let world_ticks = corner(position)?;
                    for (body_box, moving) in body.iter().enumerate() {
                        let min = add_offsets(start_ticks, moving.min)?;
                        let max = add_offsets(start_ticks, moving.max)?;
                        for (world_box, shape) in shapes.iter().enumerate() {
                            let world_min = add_offsets(world_ticks, shape.min.map(i32::from))?;
                            let world_max = add_offsets(world_ticks, shape.max.map(i32::from))?;
                            if let Some(time) =
                                intersection(min, max, motion_ticks, world_min, world_max, touch)
                            {
                                if best
                                    .as_ref()
                                    .is_none_or(|(_, previous)| time.less(*previous))
                                {
                                    best = Some((
                                        SweepHit {
                                            position,
                                            body_box,
                                            world_box,
                                            time: SweepFraction::from_time(time),
                                        },
                                        time,
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some((hit, _)) = best {
            return Err(SweepError::Blocked(hit));
        }
    }
    Ok(SweepReport {
        start,
        end,
        world_step: session.step(),
        world_owner: session.checkpoint_owner(),
        charged_cells,
        box_pairs: pairs,
    })
}
fn corner(position: BlockPos) -> Result<[i64; 3], SweepError> {
    let mut result = [0; 3];
    for (axis, value) in [position.x, position.y, position.z].into_iter().enumerate() {
        result[axis] = i64::from(value)
            .checked_mul(i64::from(TICKS_PER_CELL))
            .ok_or(SweepError::CoordinateOverflow)?;
    }
    Ok(result)
}
fn add_offsets(base: [i64; 3], offsets: [i32; 3]) -> Result<[i64; 3], SweepError> {
    let mut result = [0; 3];
    for axis in 0..3 {
        result[axis] = base[axis]
            .checked_add(i64::from(offsets[axis]))
            .ok_or(SweepError::CoordinateOverflow)?;
    }
    Ok(result)
}
fn intersection(
    min: [i64; 3],
    max: [i64; 3],
    delta: [i64; 3],
    world_min: [i64; 3],
    world_max: [i64; 3],
    touch: TouchPolicy,
) -> Option<Time> {
    let mut entry = ZERO;
    let mut exit = ONE;
    for axis in 0..3 {
        let low = world_min[axis];
        let high = world_max[axis];
        if delta[axis] == 0 {
            let overlaps = match touch {
                TouchPolicy::Blocks => min[axis] <= high && low <= max[axis],
                TouchPolicy::Allows => min[axis] < high && low < max[axis],
            };
            if !overlaps {
                return None;
            }
            continue;
        }
        let (near, far) = if delta[axis] > 0 {
            (
                Time {
                    numerator: low - max[axis],
                    denominator: delta[axis],
                },
                Time {
                    numerator: high - min[axis],
                    denominator: delta[axis],
                },
            )
        } else {
            (
                Time {
                    numerator: min[axis] - high,
                    denominator: -delta[axis],
                },
                Time {
                    numerator: max[axis] - low,
                    denominator: -delta[axis],
                },
            )
        };
        if entry.less(near) {
            entry = near;
        }
        if far.less(exit) {
            exit = far;
        }
        if exit.less(entry) {
            return None;
        }
    }
    match touch {
        TouchPolicy::Blocks if !exit.less(entry) => Some(entry),
        TouchPolicy::Allows if entry.less(exit) => Some(entry),
        _ => None,
    }
}

// Internal callers validate i32 cell corners, bounded admitted offsets and
// <=64-cell Manhattan translations first. Differences fit <2^43, nonzero
// denominators <=65536, and i128 cross-products are safe. Not a public parser.
pub(crate) fn box_translation_time(
    min: [i64; 3],
    max: [i64; 3],
    delta_ticks: [i64; 3],
    fixed_min: [i64; 3],
    fixed_max: [i64; 3],
    touch: TouchPolicy,
) -> Option<SweepFraction> {
    intersection(min, max, delta_ticks, fixed_min, fixed_max, touch).map(SweepFraction::from_time)
}
