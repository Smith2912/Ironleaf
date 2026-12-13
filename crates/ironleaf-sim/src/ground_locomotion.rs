//! Original bounded full-block body geometry and conservative ground movement.
//! The existing ground owner remains horizontal-only; no vanilla physics parity.
//! Ticks are supplied by the trusted server. Client tick notifications grant no credit.
use ironleaf_model::BlockPos;

pub const WALK_DISTANCE_PER_TICK: f64 = 0.35;
pub const CROUCH_DISTANCE_PER_TICK: f64 = 0.12;
// Permits MC 26.3 LivingEntity.jumpFromGround() +0.2 sprint-jump boost (~0.57/tick)
// while keeping anti-speedhack horizontal bounds tight.
pub const SPRINT_DISTANCE_PER_TICK: f64 = 0.62;
pub const MAXIMUM_OCCUPANCY_QUERIES: usize = 27;
/// Separate finite work bound for fractional full-block contact resolution.
pub const MAXIMUM_FULL_BLOCK_QUERIES: usize = 256;
pub const MAXIMUM_FULL_BLOCK_AXIS_TRAVEL: f64 = 4.0;
const HALF_WIDTH: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GroundControls {
    pub crouching: bool,
    pub sprinting: bool,
    /// The legacy ground owner retains this intent without vertical travel;
    /// the separate staged player-motion owner can consume a trusted-tick edge.
    pub jump_requested: bool,
}
impl GroundControls {
    pub fn distance_per_tick(self) -> f64 {
        if self.crouching {
            CROUCH_DISTANCE_PER_TICK
        } else if self.sprinting {
            SPRINT_DISTANCE_PER_TICK
        } else {
            WALK_DISTANCE_PER_TICK
        }
    }
    pub fn body_height(self) -> f64 {
        if self.crouching { 1.5 } else { 1.8 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroundMotionError {
    NonFinite,
    CoordinateRange,
    NonIntegralGround,
    StaleTick,
    JumpUnsupported,
    StepLimit,
    TravelAllowance,
    BodyCollision,
    UnsupportedGround,
    QueryLimit,
    InvalidQueryLimit,
    WorldUnavailable(BlockPos),
}

/// A readonly geometric result, not a tick, velocity or actor publication.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FullBlockMotionReport {
    pub position: [f64; 3],
    pub applied: [f64; 3],
    pub blocked_axes: [bool; 3],
    pub grounded: bool,
    pub queries: usize,
}

/// Resolve one bounded translation of the existing player body against full
/// block cubes. Resolve Y, then X, then Z, allowing tangential sliding; touching
/// faces are allowed, penetration is not. Exact end contact blocks its axis.
/// Support means any footprint overlap with a known full block directly below.
/// Unknown cells refuse the entire result, including after a nearer contact.
///
/// This primitive does not supply jump/gravity/time authority. Callers must
/// stage trusted physics, output and actor custody before publishing its result.
/// Queries must share one stable world view, revalidated before publication.
/// The original ground-only owner still rejects vertical travel until connected.
/// No caller state is mutated; query callback effects remain caller-owned.
pub fn resolve_full_block_motion(
    start: [f64; 3],
    delta: [f64; 3],
    controls: GroundControls,
    maximum_queries: usize,
    mut occupied: impl FnMut(BlockPos) -> Option<bool>,
) -> Result<FullBlockMotionReport, GroundMotionError> {
    if maximum_queries > MAXIMUM_FULL_BLOCK_QUERIES {
        return Err(GroundMotionError::InvalidQueryLimit);
    }
    if maximum_queries == 0 {
        return Err(GroundMotionError::QueryLimit);
    }
    if start
        .iter()
        .chain(delta.iter())
        .any(|value| !value.is_finite())
    {
        return Err(GroundMotionError::NonFinite);
    }
    if delta
        .iter()
        .any(|value| value.abs() > MAXIMUM_FULL_BLOCK_AXIS_TRAVEL)
    {
        return Err(GroundMotionError::StepLimit);
    }
    // Room for the body, four-cell translation and adjacent contact queries.
    let low = f64::from(i32::MIN) + 8.0;
    let high = f64::from(i32::MAX) - 8.0;
    for axis in 0..3 {
        if start[axis] < low
            || start[axis] > high
            || start[axis] + delta[axis] < low
            || start[axis] + delta[axis] > high
        {
            return Err(GroundMotionError::CoordinateRange);
        }
    }
    let mut query = FullBlockQuery {
        remaining: maximum_queries,
        used: 0,
        occupied: &mut occupied,
    };
    let mut position = start;
    let mut blocked_axes = [false; 3];
    full_block_body_clear(full_block_bounds(position, controls), &mut query)?;
    for axis in crate::entities::axis_step_order(delta) {
        let amount = delta[axis];
        if amount == 0.0 {
            continue;
        }
        let bounds = full_block_bounds(position, controls);
        let (mut first, mut last) = full_block_cells(bounds);
        if amount > 0.0 {
            // Include a cell touching the requested final face, so exact
            // landing/ceiling/wall contacts reset velocity in a later owner.
            last[axis] = (bounds.1[axis] + amount).floor() as i32;
        } else {
            first[axis] = (bounds.0[axis] + amount).ceil() as i32 - 1;
        }
        let requested = position[axis] + amount;
        let mut resolved = requested;
        for x in first[0]..=last[0] {
            for y in first[1]..=last[1] {
                for z in first[2]..=last[2] {
                    let cell = BlockPos { x, y, z };
                    if !query.at(cell)? {
                        continue;
                    }
                    let cell_min = [f64::from(x), f64::from(y), f64::from(z)];
                    if (0..3).any(|other| {
                        other != axis
                            && (bounds.1[other] <= cell_min[other]
                                || bounds.0[other] >= cell_min[other] + 1.0)
                    }) {
                        continue;
                    }
                    let upper = if axis == 1 {
                        controls.body_height()
                    } else {
                        HALF_WIDTH
                    };
                    let lower = if axis == 1 { 0.0 } else { -HALF_WIDTH };
                    if amount > 0.0
                        && bounds.1[axis] <= cell_min[axis]
                        && bounds.1[axis] + amount >= cell_min[axis]
                    {
                        let mut face = cell_min[axis] - upper;
                        // Correct only representational overshoot, without a
                        // geometric epsilon or a permitted penetration band.
                        for _ in 0..2 {
                            if face + upper <= cell_min[axis] {
                                break;
                            }
                            face = adjacent_float(face, false);
                        }
                        if face + upper > cell_min[axis] {
                            return Err(GroundMotionError::CoordinateRange);
                        }
                        resolved = resolved.min(face.max(position[axis]));
                        blocked_axes[axis] = true;
                    } else if amount < 0.0
                        && bounds.0[axis] >= cell_min[axis] + 1.0
                        && bounds.0[axis] + amount <= cell_min[axis] + 1.0
                    {
                        let mut face = cell_min[axis] + 1.0 - lower;
                        for _ in 0..2 {
                            if face + lower >= cell_min[axis] + 1.0 {
                                break;
                            }
                            face = adjacent_float(face, true);
                        }
                        if face + lower < cell_min[axis] + 1.0 {
                            return Err(GroundMotionError::CoordinateRange);
                        }
                        resolved = resolved.max(face.min(position[axis]));
                        blocked_axes[axis] = true;
                    }
                }
            }
        }
        position[axis] = resolved;
    }
    let bounds = full_block_bounds(position, controls);
    full_block_body_clear(bounds, &mut query)?;
    let mut grounded = false;
    if position[1] == position[1].floor() {
        let (first, last) = full_block_cells(bounds);
        for x in first[0]..=last[0] {
            for z in first[2]..=last[2] {
                grounded |= query.at(BlockPos {
                    x,
                    y: position[1] as i32 - 1,
                    z,
                })?;
            }
        }
    }
    Ok(FullBlockMotionReport {
        position,
        applied: std::array::from_fn(|axis| position[axis] - start[axis]),
        blocked_axes,
        grounded,
        queries: query.used,
    })
}

type FullBlockBounds = ([f64; 3], [f64; 3]);
fn full_block_bounds(position: [f64; 3], controls: GroundControls) -> FullBlockBounds {
    (
        [
            position[0] - HALF_WIDTH,
            position[1],
            position[2] - HALF_WIDTH,
        ],
        [
            position[0] + HALF_WIDTH,
            position[1] + controls.body_height(),
            position[2] + HALF_WIDTH,
        ],
    )
}
fn full_block_cells(bounds: FullBlockBounds) -> ([i32; 3], [i32; 3]) {
    (
        bounds.0.map(|value| value.floor() as i32),
        bounds.1.map(|value| value.ceil() as i32 - 1),
    )
}
fn full_block_body_clear<F: FnMut(BlockPos) -> Option<bool>>(
    bounds: FullBlockBounds,
    query: &mut FullBlockQuery<'_, F>,
) -> Result<(), GroundMotionError> {
    let (first, last) = full_block_cells(bounds);
    for x in first[0]..=last[0] {
        for y in first[1]..=last[1] {
            for z in first[2]..=last[2] {
                if query.at(BlockPos { x, y, z })? {
                    return Err(GroundMotionError::BodyCollision);
                }
            }
        }
    }
    Ok(())
}
struct FullBlockQuery<'a, F> {
    remaining: usize,
    used: usize,
    occupied: &'a mut F,
}
impl<F: FnMut(BlockPos) -> Option<bool>> FullBlockQuery<'_, F> {
    fn at(&mut self, position: BlockPos) -> Result<bool, GroundMotionError> {
        if self.remaining == 0 {
            return Err(GroundMotionError::QueryLimit);
        }
        self.remaining -= 1;
        self.used += 1;
        (self.occupied)(position).ok_or(GroundMotionError::WorldUnavailable(position))
    }
}
// Nearest representable finite neighbor. Inputs are finite validated coordinates.
fn adjacent_float(value: f64, up: bool) -> f64 {
    if value == 0.0 {
        return f64::from_bits(if up { 1 } else { (1u64 << 63) | 1 });
    }
    let bits = value.to_bits();
    f64::from_bits(if (value > 0.0) == up {
        bits + 1
    } else {
        bits - 1
    })
}

#[derive(Debug, PartialEq)]
pub struct GroundMotionState {
    position: [f64; 3],
    tick: u64,
    spent_distance: f64,
    controls: GroundControls,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundMotionReport {
    pub position: [f64; 3],
    pub tick: u64,
    pub spent_distance: f64,
    pub controls: GroundControls,
    pub queries: usize,
}

impl GroundMotionState {
    /// Ground is the top of a full block, hence integral foot Y. X/Z are fractional.
    /// Occupancy is checked when staging; construction grants no collision clearance.
    pub fn new(position: [f64; 3], tick: u64) -> Result<Self, GroundMotionError> {
        check_position(position)?;
        Ok(Self {
            position,
            tick,
            spent_distance: 0.0,
            controls: GroundControls::default(),
        })
    }
    pub fn position(&self) -> [f64; 3] {
        self.position
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn spent_distance(&self) -> f64 {
        self.spent_distance
    }
    pub fn controls(&self) -> GroundControls {
        self.controls
    }

    /// Mode switches preserve accumulated travel. Crouch takes precedence over sprint.
    /// Standing clearance is validated by stage_move, including a zero-distance move.
    pub fn set_controls(&mut self, controls: GroundControls) {
        self.controls = controls;
    }

    /// Explicit trusted-server tick publication. Equal ticks retain their spent credit;
    /// a forward jump supplies only one tick's allowance, never accumulated idle credit.
    pub fn advance_server_tick(&mut self, tick: u64) -> Result<(), GroundMotionError> {
        if tick < self.tick {
            return Err(GroundMotionError::StaleTick);
        }
        if tick > self.tick {
            self.tick = tick;
            self.spent_distance = 0.0;
        }
        Ok(())
    }

    /// Validate current stance/body/support without consuming distance or ticks.
    /// Occupancy effects remain caller-owned. Uses at most12 block queries.
    pub fn validate_body(
        &self,
        mut occupied: impl FnMut(BlockPos) -> bool,
    ) -> Result<usize, GroundMotionError> {
        check_swept(self.position, self.position, self.controls, &mut occupied)
    }

    /// Check a proposed stance before set_controls, preserving all current fields.
    pub fn validate_controls(
        &self,
        controls: GroundControls,
        mut occupied: impl FnMut(BlockPos) -> bool,
    ) -> Result<usize, GroundMotionError> {
        check_swept(self.position, self.position, controls, &mut occupied)
    }

    /// Stage against the authoritative stored position. The server-owned tick may
    /// advance but is published only on commit. Query effects are caller-owned;
    /// errors and dropped guards preserve every field of this state.
    ///
    /// Checks the enclosing swept rectangle, deliberately conservative at diagonal
    /// corners: a 0.6-wide body, height1.8 standing/1.5 crouched, with full support
    /// below every footprint cell. At most27 full-block occupancy queries; no heap.
    /// Preencode host correction/output first, then stage, apply the host position
    /// mutation, and commit only if that mutation succeeded. Never commit first.
    pub fn stage_move(
        &mut self,
        tick: u64,
        target: [f64; 3],
        mut occupied: impl FnMut(BlockPos) -> bool,
    ) -> Result<PreparedGroundMove<'_>, GroundMotionError> {
        if target.iter().any(|value| !value.is_finite()) {
            return Err(GroundMotionError::NonFinite);
        }
        if target[1] != self.position[1] {
            return Err(GroundMotionError::JumpUnsupported);
        }
        check_position(target)?;
        if tick < self.tick {
            return Err(GroundMotionError::StaleTick);
        }
        let dx = target[0] - self.position[0];
        let dz = target[2] - self.position[2];
        if dx.abs() > 1.0 || dz.abs() > 1.0 {
            return Err(GroundMotionError::StepLimit);
        }
        let distance = dx.hypot(dz);
        let spent = if tick == self.tick {
            self.spent_distance
        } else {
            0.0
        };
        let spent_distance = spent + distance;
        let remaining = (self.controls.distance_per_tick() - spent).max(0.0);
        if distance > remaining {
            return Err(GroundMotionError::TravelAllowance);
        }
        let queries = check_swept(self.position, target, self.controls, &mut occupied)?;
        let report = GroundMotionReport {
            position: target,
            tick,
            spent_distance,
            controls: self.controls,
            queries,
        };
        Ok(PreparedGroundMove {
            state: self,
            report,
        })
    }
}

fn check_swept(
    start: [f64; 3],
    target: [f64; 3],
    controls: GroundControls,
    occupied: &mut impl FnMut(BlockPos) -> bool,
) -> Result<usize, GroundMotionError> {
    let x0 = (start[0].min(target[0]) - HALF_WIDTH).floor() as i32;
    let x1 = (start[0].max(target[0]) + HALF_WIDTH).ceil() as i32 - 1;
    let z0 = (start[2].min(target[2]) - HALF_WIDTH).floor() as i32;
    let z1 = (start[2].max(target[2]) + HALF_WIDTH).ceil() as i32 - 1;
    let y0 = target[1] as i32;
    let y1 = (target[1] + controls.body_height()).ceil() as i32 - 1;
    let mut queries = 0;
    for x in x0..=x1 {
        for z in z0..=z1 {
            for y in y0..=y1 {
                if query(occupied, &mut queries, BlockPos { x, y, z })? {
                    return Err(GroundMotionError::BodyCollision);
                }
            }
            if !query(occupied, &mut queries, BlockPos { x, y: y0 - 1, z })? {
                return Err(GroundMotionError::UnsupportedGround);
            }
        }
    }
    Ok(queries)
}

fn check_position(position: [f64; 3]) -> Result<(), GroundMotionError> {
    if position.iter().any(|value| !value.is_finite()) {
        return Err(GroundMotionError::NonFinite);
    }
    // Leave room for body expansion, support, and checked float-to-cell conversion.
    let low = f64::from(i32::MIN) + 2.0;
    let high = f64::from(i32::MAX) - 2.0;
    if position.iter().any(|value| *value < low || *value > high) {
        return Err(GroundMotionError::CoordinateRange);
    }
    if position[1] != position[1].floor() {
        return Err(GroundMotionError::NonIntegralGround);
    }
    Ok(())
}
fn query(
    occupied: &mut impl FnMut(BlockPos) -> bool,
    queries: &mut usize,
    position: BlockPos,
) -> Result<bool, GroundMotionError> {
    if *queries >= MAXIMUM_OCCUPANCY_QUERIES {
        return Err(GroundMotionError::QueryLimit);
    }
    *queries += 1;
    Ok(occupied(position))
}

#[must_use = "apply host movement successfully before committing, or drop without mutation"]
#[derive(Debug)]
pub struct PreparedGroundMove<'a> {
    state: &'a mut GroundMotionState,
    report: GroundMotionReport,
}
impl PreparedGroundMove<'_> {
    pub fn preview(&self) -> GroundMotionReport {
        self.report
    }
    pub fn position(&self) -> [f64; 3] {
        self.report.position
    }
    pub fn controls(&self) -> GroundControls {
        self.report.controls
    }
    pub fn tick(&self) -> u64 {
        self.report.tick
    }
    pub fn spent_distance(&self) -> f64 {
        self.report.spent_distance
    }
    /// No callbacks, allocation, or fallible operations remain.
    pub fn commit(self) -> GroundMotionReport {
        self.state.position = self.report.position;
        self.state.tick = self.report.tick;
        self.state.spent_distance = self.report.spent_distance;
        self.report
    }
}
