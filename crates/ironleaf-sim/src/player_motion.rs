//! Original staged fixed-step player motion, without packet or clock authority.
//! A production profile and real-client compatibility still require qualification.
use crate::ground_locomotion::{
    GroundControls, GroundMotionError, MAXIMUM_FULL_BLOCK_AXIS_TRAVEL, MAXIMUM_FULL_BLOCK_QUERIES,
    resolve_full_block_motion,
};
use ironleaf_model::BlockPos;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionProfile {
    jump_impulse: f64,
    gravity: f64,
    vertical_drag: f64,
    maximum_fall_speed: f64,
}
impl MotionProfile {
    /// Trusted explicit parameters; there is no silently selected game profile.
    pub fn new(
        jump_impulse: f64,
        gravity: f64,
        vertical_drag: f64,
        maximum_fall_speed: f64,
    ) -> Result<Self, MotionError> {
        if [jump_impulse, gravity, vertical_drag, maximum_fall_speed]
            .iter()
            .any(|value| !value.is_finite())
            || jump_impulse <= 0.0
            || jump_impulse > MAXIMUM_FULL_BLOCK_AXIS_TRAVEL
            || gravity <= 0.0
            || gravity > 1.0
            || vertical_drag <= 0.0
            || vertical_drag > 1.0
            || maximum_fall_speed <= 0.0
            || maximum_fall_speed > MAXIMUM_FULL_BLOCK_AXIS_TRAVEL
        {
            return Err(MotionError::InvalidProfile);
        }
        Ok(Self {
            jump_impulse,
            gravity,
            vertical_drag,
            maximum_fall_speed,
        })
    }
}

/// Complete process-independent motion fields. Tick is rebased only by an
/// explicit restoring host; physical position/velocity/input state is retained.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionSnapshot {
    pub position: [f64; 3],
    pub vertical_velocity: f64,
    pub grounded: bool,
    pub jump_held: bool,
    pub controls: GroundControls,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionError {
    InvalidProfile,
    InvalidSnapshot,
    TickOverflow,
    UnexpectedTick { expected: u64, supplied: u64 },
    HorizontalAllowance,
    Geometry(GroundMotionError),
}
impl From<GroundMotionError> for MotionError {
    fn from(error: GroundMotionError) -> Self {
        Self::Geometry(error)
    }
}

#[derive(Debug, PartialEq)]
pub struct PlayerMotionState {
    profile: MotionProfile,
    snapshot: MotionSnapshot,
    tick: u64,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionChangeReport {
    pub snapshot: MotionSnapshot,
    pub tick: u64,
    pub jumped: bool,
    pub blocked_axes: [bool; 3],
    pub queries: usize,
}
impl PlayerMotionState {
    pub fn new(
        profile: MotionProfile,
        position: [f64; 3],
        tick: u64,
        occupied: impl FnMut(BlockPos) -> Option<bool>,
    ) -> Result<Self, MotionError> {
        let controls = GroundControls::default();
        let geometry = resolve_full_block_motion(
            position,
            [0.0; 3],
            controls,
            MAXIMUM_FULL_BLOCK_QUERIES,
            occupied,
        )?;
        Ok(Self {
            profile,
            snapshot: MotionSnapshot {
                position,
                vertical_velocity: 0.0,
                grounded: geometry.grounded,
                jump_held: false,
                controls,
            },
            tick,
        })
    }
    pub fn restore(
        profile: MotionProfile,
        snapshot: MotionSnapshot,
        tick: u64,
        occupied: impl FnMut(BlockPos) -> Option<bool>,
    ) -> Result<Self, MotionError> {
        if !snapshot.vertical_velocity.is_finite()
            || snapshot.vertical_velocity < -profile.maximum_fall_speed
            || snapshot.vertical_velocity > profile.jump_impulse
            || snapshot.grounded && snapshot.vertical_velocity != 0.0
        {
            return Err(MotionError::InvalidSnapshot);
        }
        let geometry = resolve_full_block_motion(
            snapshot.position,
            [0.0; 3],
            snapshot.controls,
            MAXIMUM_FULL_BLOCK_QUERIES,
            occupied,
        )?;
        // Contact below an upward-moving body is not a landing (for example,
        // moving sideways above a higher ledge during ascent).
        if (geometry.grounded && snapshot.vertical_velocity <= 0.0) != snapshot.grounded {
            return Err(MotionError::InvalidSnapshot);
        }
        Ok(Self {
            profile,
            snapshot,
            tick,
        })
    }
    pub fn snapshot(&self) -> MotionSnapshot {
        self.snapshot
    }
    /// Return the explicit profile retained by this owner without changing state.
    pub fn profile(&self) -> MotionProfile {
        self.profile
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Reconcile a staged world edit at the same physical position and trusted
    /// tick. Contact may change phase/settle velocity, but no gravity, movement,
    /// jump impulse or input-edge consumption occurs. Commit with that exact
    /// candidate world, or drop both previews unchanged.
    pub fn prepare_world_reconciliation(
        &mut self,
        occupied: impl FnMut(BlockPos) -> Option<bool>,
    ) -> Result<PreparedMotionChange<'_>, MotionError> {
        let geometry = resolve_full_block_motion(
            self.snapshot.position,
            [0.0; 3],
            self.snapshot.controls,
            MAXIMUM_FULL_BLOCK_QUERIES,
            occupied,
        )?;
        let grounded = geometry.grounded && self.snapshot.vertical_velocity <= 0.0;
        let snapshot = MotionSnapshot {
            grounded,
            vertical_velocity: if grounded {
                0.0
            } else {
                self.snapshot.vertical_velocity
            },
            ..self.snapshot
        };
        let report = MotionChangeReport {
            snapshot,
            tick: self.tick,
            jumped: false,
            blocked_axes: [false; 3],
            queries: geometry.queries,
        };
        Ok(PreparedMotionChange {
            owner: self,
            report,
        })
    }

    /// Retain input and validate stance without advancing time, applying an
    /// impulse or consuming the last trusted tick's jump edge. A changed support
    /// phase must first be reconciled by a trusted step; input cannot refresh it.
    pub fn prepare_controls(
        &mut self,
        controls: GroundControls,
        occupied: impl FnMut(BlockPos) -> Option<bool>,
    ) -> Result<PreparedMotionChange<'_>, MotionError> {
        let geometry = resolve_full_block_motion(
            self.snapshot.position,
            [0.0; 3],
            controls,
            MAXIMUM_FULL_BLOCK_QUERIES,
            occupied,
        )?;
        if (geometry.grounded && self.snapshot.vertical_velocity <= 0.0) != self.snapshot.grounded {
            return Err(MotionError::InvalidSnapshot);
        }
        let snapshot = MotionSnapshot {
            controls,
            ..self.snapshot
        };
        let report = MotionChangeReport {
            snapshot,
            tick: self.tick,
            jumped: false,
            blocked_axes: [false; 3],
            queries: geometry.queries,
        };
        Ok(PreparedMotionChange {
            owner: self,
            report,
        })
    }

    /// Exactly one admitted trusted-server tick. Equal, skipped and regressed
    /// tick IDs refuse rather than granting catch-up or idle credit. Horizontal
    /// intent shares the original stance allowance; no client grounding input.
    ///
    /// Jump is a grounded rising input edge; holding or repeating input cannot
    /// renew it in air or on landing. This explicit original tap-jump policy is
    /// not a claim of complete vanilla held-jump or movement compatibility.
    /// Move first, then apply gravity/drag to next velocity. Ceiling contact
    /// zeros upward velocity before gravity; landing stores exactly zero.
    pub fn prepare_step(
        &mut self,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        mut occupied: impl FnMut(BlockPos) -> Option<bool>,
    ) -> Result<PreparedMotionChange<'_>, MotionError> {
        let expected = self.tick.checked_add(1).ok_or(MotionError::TickOverflow)?;
        if next_tick != expected {
            return Err(MotionError::UnexpectedTick {
                expected,
                supplied: next_tick,
            });
        }
        if horizontal.iter().any(|value| !value.is_finite())
            || horizontal[0].hypot(horizontal[1]) > self.snapshot.controls.distance_per_tick()
        {
            return Err(MotionError::HorizontalAllowance);
        }
        let support = resolve_full_block_motion(
            self.snapshot.position,
            [0.0; 3],
            self.snapshot.controls,
            maximum_queries,
            &mut occupied,
        )?;
        let supported =
            support.grounded && (self.snapshot.grounded || self.snapshot.vertical_velocity <= 0.0);
        let jumped = supported && self.snapshot.controls.jump_requested && !self.snapshot.jump_held;
        let velocity = if jumped {
            self.profile.jump_impulse
        } else if supported {
            0.0
        } else {
            self.snapshot.vertical_velocity
        };
        let geometry = resolve_full_block_motion(
            self.snapshot.position,
            [horizontal[0], velocity, horizontal[1]],
            self.snapshot.controls,
            maximum_queries - support.queries,
            &mut occupied,
        )?;
        let after_collision = if geometry.blocked_axes[1] {
            0.0
        } else {
            velocity
        };
        let next_velocity = ((after_collision - self.profile.gravity) * self.profile.vertical_drag)
            .max(-self.profile.maximum_fall_speed);
        // Persist the phase for the *next* step alongside its velocity. Contact
        // at the apex can settle now; positive next velocity retains ascent.
        let grounded = geometry.grounded && (velocity <= 0.0 || next_velocity <= 0.0);
        let vertical_velocity = if grounded { 0.0 } else { next_velocity };
        let snapshot = MotionSnapshot {
            position: geometry.position,
            vertical_velocity,
            grounded,
            jump_held: self.snapshot.controls.jump_requested,
            controls: self.snapshot.controls,
        };
        let report = MotionChangeReport {
            snapshot,
            tick: next_tick,
            jumped,
            blocked_axes: geometry.blocked_axes,
            queries: support.queries + geometry.queries,
        };
        Ok(PreparedMotionChange {
            owner: self,
            report,
        })
    }
}

/// Original output/actor/world staging boundary: publish only after the caller
/// has admitted output and revalidated stable world and actor revisions. Drop
/// preserves all motion fields, tick and jump consumption. No allocation.
#[must_use = "commit only after host custody succeeds, otherwise discard unchanged"]
#[derive(Debug)]
pub struct PreparedMotionChange<'a> {
    owner: &'a mut PlayerMotionState,
    report: MotionChangeReport,
}
impl PreparedMotionChange<'_> {
    pub fn preview(&self) -> MotionChangeReport {
        self.report
    }
    pub fn commit(self) -> MotionChangeReport {
        self.owner.snapshot = self.report.snapshot;
        self.owner.tick = self.report.tick;
        self.report
    }
}
