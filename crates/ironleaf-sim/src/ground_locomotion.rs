//! Original conservative, ground-only movement policy; no vanilla physics parity.
//! Ticks are supplied by the trusted server. Client tick notifications grant no credit.
use ironleaf_model::BlockPos;

pub const WALK_DISTANCE_PER_TICK: f64 = 0.35;
pub const CROUCH_DISTANCE_PER_TICK: f64 = 0.12;
pub const SPRINT_DISTANCE_PER_TICK: f64 = 0.45;
pub const MAXIMUM_OCCUPANCY_QUERIES: usize = 27;
const HALF_WIDTH: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GroundControls {
    pub crouching: bool,
    pub sprinting: bool,
    /// Retained intent only. Vertical travel remains unsupported.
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
