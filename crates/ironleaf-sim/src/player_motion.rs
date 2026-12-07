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

    /// The configured first-step ascent before collision is resolved.
    pub fn jump_impulse(self) -> f64 {
        self.jump_impulse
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
    /// Remaining earned-step jump delay, retained with complete motion custody.
    pub jump_delay: u8,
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
    edge_support_tick: Option<u64>,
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
                jump_delay: 0,
                controls,
            },
            tick,
            edge_support_tick: None,
        })
    }
    pub fn restore(
        profile: MotionProfile,
        snapshot: MotionSnapshot,
        tick: u64,
        occupied: impl FnMut(BlockPos) -> Option<bool>,
    ) -> Result<Self, MotionError> {
        if snapshot.jump_delay > 10
            || !snapshot.vertical_velocity.is_finite()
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
            edge_support_tick: None,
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
            edge_support_tick: None,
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
        let edge_support_tick = self.edge_support_tick;
        Ok(PreparedMotionChange {
            owner: self,
            report,
            edge_support_tick,
        })
    }

    /// Stage one originally received control intent, one earned step and the
    /// owner's later accepted controls as one transaction. The complete live
    /// owner stays unchanged until the original guard commits. The fixed-size
    /// private draft preserves all motion fields; no restore or clock rebase.
    /// Every phase shares the caller's ONE bounded occupancy-query allowance.
    pub fn prepare_ordered_step(
        &mut self,
        next_tick: u64,
        horizontal: [f64; 2],
        queued_controls: GroundControls,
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
        if maximum_queries == 0 || maximum_queries > MAXIMUM_FULL_BLOCK_QUERIES {
            return Err(MotionError::Geometry(GroundMotionError::InvalidQueryLimit));
        }
        let latest_controls = self.snapshot.controls;
        let mut candidate = Self {
            profile: self.profile,
            snapshot: self.snapshot,
            tick: self.tick,
            edge_support_tick: self.edge_support_tick,
        };
        let mut queries = 0;
        let mut exhausted = false;
        let result = {
            let mut limited = |cell| {
                if queries == maximum_queries {
                    exhausted = true;
                    return None;
                }
                queries += 1;
                occupied(cell)
            };
            (|| {
                candidate
                    .prepare_controls(queued_controls, &mut limited)?
                    .commit();
                let step = candidate
                    .prepare_step(next_tick, horizontal, maximum_queries, &mut limited)?
                    .commit();
                // Recheck the later accepted stance at the NEW position. It
                // cannot leave a standing body inside a low ceiling merely
                // because the earlier crouched movement fitted there.
                candidate
                    .prepare_controls(latest_controls, &mut limited)?
                    .commit();
                Ok::<_, MotionError>(MotionChangeReport {
                    snapshot: candidate.snapshot,
                    tick: candidate.tick,
                    ..step
                })
            })()
        };
        if exhausted {
            return Err(MotionError::Geometry(GroundMotionError::QueryLimit));
        }
        let mut report = result?;
        report.queries = queries;
        Ok(PreparedMotionChange {
            owner: self,
            report,
            edge_support_tick: candidate.edge_support_tick,
        })
    }

    /// Exactly one admitted trusted-server tick. Equal, skipped and regressed
    /// tick IDs refuse rather than granting catch-up or idle credit. Horizontal
    /// intent shares the original stance allowance; no client grounding input.
    ///
    /// Held jump intent is reconsidered on authoritative support, with an
    /// original ten-step persisted cooldown. Input packets never consume
    /// that countdown or grant an extra impulse in air.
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
        let mut used = support.queries;
        let mut supported =
            support.grounded && (self.snapshot.grounded || self.snapshot.vertical_velocity <= 0.0);
        let mut jump_delay = if self.snapshot.controls.jump_requested {
            self.snapshot.jump_delay.saturating_sub(1)
        } else {
            0
        };
        let one_tick_fall_floor = -(self.profile.gravity * self.profile.vertical_drag + 1e-7);
        if !supported
            && self.snapshot.controls.jump_requested
            && jump_delay == 0
            && self.snapshot.vertical_velocity <= 0.0
            && self.snapshot.vertical_velocity >= one_tick_fall_floor
            && self.snapshot.position[1] == self.snapshot.position[1].floor()
        {
            if self.edge_support_tick == Some(self.tick) {
                supported = true;
            } else if horizontal[0] != 0.0 || horizontal[1] != 0.0 {
                let remaining = maximum_queries
                    .checked_sub(used)
                    .ok_or(GroundMotionError::QueryLimit)?;
                let dest = resolve_full_block_motion(
                    self.snapshot.position,
                    [horizontal[0], 0.0, horizontal[1]],
                    self.snapshot.controls,
                    remaining,
                    &mut occupied,
                )?;
                used += dest.queries;
                if !dest.blocked_axes[0] && !dest.blocked_axes[2] && dest.grounded {
                    supported = true;
                }
            }
        }
        let jumped = supported && self.snapshot.controls.jump_requested && jump_delay == 0;
        if jumped {
            jump_delay = 10;
        }
        let velocity = if jumped {
            self.profile.jump_impulse
        } else if supported {
            0.0
        } else {
            self.snapshot.vertical_velocity
        };
        // Every trial reads the same immutable world and spends from ONE query
        // allowance. No candidate can publish position, time or support here.
        let (geometry, queries) = {
            let mut resolve = |travel: [f64; 2]| {
                let remaining = maximum_queries
                    .checked_sub(used)
                    .ok_or(GroundMotionError::QueryLimit)?;
                let result = resolve_full_block_motion(
                    self.snapshot.position,
                    [travel[0], velocity, travel[1]],
                    self.snapshot.controls,
                    remaining,
                    &mut occupied,
                )?;
                used += result.queries;
                Ok::<_, GroundMotionError>(result)
            };
            let mut travel = horizontal;
            let mut result = resolve(travel)?;
            if supported && self.snapshot.controls.crouching && velocity <= 0.0 {
                // Retained26.3 finite facts: test each horizontal axis, then
                // their combination, reducing unsupported travel in0.05 units.
                // Current crouch allowance bounds each axis to at most3 trials.
                for active in [[true, false], [false, true], [true, true]] {
                    while (0..2).all(|axis| !active[axis] || travel[axis] != 0.0) {
                        let probe =
                            std::array::from_fn(
                                |axis| if active[axis] { travel[axis] } else { 0.0 },
                            );
                        if resolve(probe)?.grounded {
                            break;
                        }
                        for axis in 0..2 {
                            if active[axis] {
                                travel[axis] = if travel[axis].abs() <= 0.05 {
                                    0.0
                                } else {
                                    travel[axis] - travel[axis].signum() * 0.05
                                };
                            }
                        }
                    }
                }
                result = resolve(travel)?;
                result.blocked_axes[0] |= travel[0] != horizontal[0];
                result.blocked_axes[2] |= travel[1] != horizontal[1];
            }
            (result, used)
        };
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
        // Match MC 26.3's 1-tick post-support edge state when vertical contact
        // settled or held at an integral floor before horizontal travel moved off
        // the supporting block.
        let next_edge_support_tick = (!grounded
            && !jumped
            && (supported || (velocity < 0.0 && geometry.blocked_axes[1]))
            && geometry.position[1] == geometry.position[1].floor())
        .then_some(next_tick);
        let snapshot = MotionSnapshot {
            position: geometry.position,
            vertical_velocity,
            grounded,
            jump_held: self.snapshot.controls.jump_requested,
            jump_delay,
            controls: self.snapshot.controls,
        };
        let report = MotionChangeReport {
            snapshot,
            tick: next_tick,
            jumped,
            blocked_axes: geometry.blocked_axes,
            queries,
        };
        Ok(PreparedMotionChange {
            owner: self,
            report,
            edge_support_tick: next_edge_support_tick,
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
    edge_support_tick: Option<u64>,
}
impl PreparedMotionChange<'_> {
    pub fn preview(&self) -> MotionChangeReport {
        self.report
    }
    pub fn commit(self) -> MotionChangeReport {
        self.owner.snapshot = self.report.snapshot;
        self.owner.tick = self.report.tick;
        self.owner.edge_support_tick = self.edge_support_tick;
        self.report
    }
}

#[cfg(test)]
mod ordered_step_tests {
    use super::*;

    #[test]
    fn crouch_edge_repro_keeps_supported_body_on_single_block() -> Result<(), MotionError> {
        let ledge = |cell: BlockPos| Some(cell.y == 0 && cell.x == 0 && cell.z == 0);
        let mut owner = PlayerMotionState::new(profile()?, [1.25, 1.0, 0.5], 7, ledge)?;
        let controls = GroundControls {
            crouching: true,
            ..Default::default()
        };
        owner.prepare_controls(controls, ledge)?.commit();
        assert!(owner.snapshot().grounded);
        let report = owner.prepare_step(8, [0.12, 0.0], 256, ledge)?.commit();
        assert!(
            report.snapshot.grounded,
            "crouched step lost support: {report:?}"
        );
        assert!((report.snapshot.position[0] - 1.27).abs() < 1.0e-12);
        assert_eq!(report.snapshot.position[1], 1.0);
        Ok(())
    }

    #[test]
    fn crouch_edge_signed_axes_and_diagonal_keep_support() -> Result<(), MotionError> {
        let floor = |cell: BlockPos| Some(cell.y == 0 && cell.x == 0 && cell.z == 0);
        let crouch = GroundControls {
            crouching: true,
            ..Default::default()
        };
        for (start, travel, end) in [
            ([1.25, 0.5], [0.12, 0.0], [1.27, 0.5]),
            ([-0.25, 0.5], [-0.12, 0.0], [-0.27, 0.5]),
            ([0.5, 1.25], [0.0, 0.12], [0.5, 1.27]),
            ([0.5, -0.25], [0.0, -0.12], [0.5, -0.27]),
        ] {
            let mut owner =
                PlayerMotionState::new(profile()?, [start[0], 1.0, start[1]], 7, floor)?;
            owner.prepare_controls(crouch, floor)?.commit();
            let report = owner.prepare_step(8, travel, 256, floor)?.commit();
            assert!(report.snapshot.grounded);
            assert!((report.snapshot.position[0] - end[0]).abs() < 1.0e-12);
            assert!((report.snapshot.position[2] - end[1]).abs() < 1.0e-12);
        }
        // Either axis alone has support; only the combined diagonal leaves it.
        let corner = |cell: BlockPos| Some(cell.y == 0 && (cell.x == 0 || cell.z == 0));
        let mut owner = PlayerMotionState::new(profile()?, [1.25, 1.0, 1.25], 7, corner)?;
        owner.prepare_controls(crouch, corner)?.commit();
        let report = owner.prepare_step(8, [0.08, 0.08], 256, corner)?.commit();
        assert!(report.snapshot.grounded);
        assert!((report.snapshot.position[0] - 1.28).abs() < 1.0e-12);
        assert!((report.snapshot.position[2] - 1.28).abs() < 1.0e-12);
        assert!(report.blocked_axes[0] && report.blocked_axes[2]);
        Ok(())
    }

    #[test]
    fn crouch_edge_supported_diagonal_still_checks_independent_axes() -> Result<(), MotionError> {
        let diagonal_blocks = |cell: BlockPos| {
            Some(cell.y == 0 && ((cell.x == 0 && cell.z == 0) || (cell.x == 1 && cell.z == 1)))
        };
        let mut owner = PlayerMotionState::new(profile()?, [1.25, 1.0, 0.65], 7, diagonal_blocks)?;
        owner
            .prepare_controls(
                GroundControls {
                    crouching: true,
                    ..Default::default()
                },
                diagonal_blocks,
            )?
            .commit();
        let report = owner
            .prepare_step(8, [0.08, 0.08], 256, diagonal_blocks)?
            .commit();
        // Combined support on(1,0,1) cannot skip the unsupported X-only phase.
        // Its0.08 travel must back off to0.03, while the supported Z keeps0.08.
        assert!(report.snapshot.grounded);
        assert!(
            (report.snapshot.position[0] - 1.28).abs() < 1.0e-12,
            "axis-first backoff skipped: {report:?}"
        );
        assert!((report.snapshot.position[2] - 0.73).abs() < 1.0e-12);
        Ok(())
    }

    #[test]
    fn crouch_edge_standing_jump_air_and_support_loss_do_not_stick() -> Result<(), MotionError> {
        let ledge = |cell: BlockPos| Some(cell.y == 0 && cell.x == 0 && cell.z == 0);
        let crouch = GroundControls {
            crouching: true,
            ..Default::default()
        };
        for mode in 0..4 {
            let y = if mode == 2 { 1.5 } else { 1.0 };
            let mut owner = PlayerMotionState::new(profile()?, [1.25, y, 0.5], 7, ledge)?;
            let controls = match mode {
                0 => GroundControls::default(),
                1 => GroundControls {
                    jump_requested: true,
                    ..crouch
                },
                _ => crouch,
            };
            owner.prepare_controls(controls, ledge)?.commit();
            let report = if mode == 3 {
                owner
                    .prepare_world_reconciliation(|_| Some(false))?
                    .commit();
                owner
                    .prepare_step(8, [0.12, 0.0], 256, |_| Some(false))?
                    .commit()
            } else {
                owner.prepare_step(8, [0.12, 0.0], 256, ledge)?.commit()
            };
            assert!((report.snapshot.position[0] - 1.37).abs() < 1.0e-12);
            assert!(!report.snapshot.grounded);
            assert_eq!(report.jumped, mode == 1);
        }
        Ok(())
    }

    #[test]
    fn crouch_edge_all_short_budgets_unknown_queries_and_discard_are_atomic()
    -> Result<(), MotionError> {
        use std::cell::Cell;
        let ledge = |cell: BlockPos| Some(cell.y == 0 && cell.x == 0 && cell.z == 0);
        let mut owner = PlayerMotionState::new(profile()?, [1.25, 1.0, 0.5], 7, ledge)?;
        owner
            .prepare_controls(
                GroundControls {
                    crouching: true,
                    ..Default::default()
                },
                ledge,
            )?
            .commit();
        let before = (owner.snapshot(), owner.tick());
        let prepared = owner.prepare_step(8, [0.12, 0.0], 256, ledge)?;
        let queries = prepared.preview().queries;
        assert!(queries > 21 && queries <= 256);
        drop(prepared);
        assert_eq!((owner.snapshot(), owner.tick()), before);
        for budget in 0..queries {
            let count = Cell::new(0);
            assert!(
                owner
                    .prepare_step(8, [0.12, 0.0], budget, |cell| {
                        count.set(count.get() + 1);
                        ledge(cell)
                    })
                    .is_err()
            );
            assert!(count.get() <= budget);
            assert_eq!((owner.snapshot(), owner.tick()), before);
        }
        for unknown_at in 1..=queries {
            let count = Cell::new(0);
            assert!(
                owner
                    .prepare_step(8, [0.12, 0.0], 256, |cell| {
                        count.set(count.get() + 1);
                        if count.get() == unknown_at {
                            None
                        } else {
                            ledge(cell)
                        }
                    })
                    .is_err()
            );
            assert_eq!((owner.snapshot(), owner.tick()), before);
        }
        owner.prepare_step(8, [0.12, 0.0], queries, ledge)?.commit();
        assert!(owner.snapshot().grounded);
        assert_eq!(owner.tick(), 8);
        Ok(())
    }
    fn profile() -> Result<MotionProfile, MotionError> {
        MotionProfile::new(0.42, 0.08, 0.98, 1.2)
    }
    fn floor(cell: BlockPos) -> Option<bool> {
        Some(cell.y < 0)
    }
    fn fresh() -> Result<PlayerMotionState, MotionError> {
        PlayerMotionState::new(profile()?, [0.5, 0.0, 0.5], 7, floor)
    }

    #[test]
    fn held_jump_repeats_after_landing_without_a_new_key_edge() -> Result<(), MotionError> {
        let mut owner = fresh()?;
        owner
            .prepare_controls(
                GroundControls {
                    jump_requested: true,
                    ..Default::default()
                },
                floor,
            )?
            .commit();
        let mut jumps = 0;
        for tick in 8..48 {
            let step = owner.prepare_step(tick, [0.0; 2], 256, floor)?.commit();
            jumps += usize::from(step.jumped);
        }
        assert!(
            jumps >= 2,
            "held jumping must resume after authoritative landing"
        );
        Ok(())
    }

    #[test]
    fn low_ceiling_held_jump_uses_ten_tick_delay_and_discard_is_atomic() -> Result<(), MotionError>
    {
        fn low_ceiling(cell: BlockPos) -> Option<bool> {
            Some(cell.y < 0 || cell.y == 2)
        }
        let mut owner = PlayerMotionState::new(profile()?, [0.5, 0.0, 0.5], 7, low_ceiling)?;
        owner
            .prepare_controls(
                GroundControls {
                    jump_requested: true,
                    ..Default::default()
                },
                low_ceiling,
            )?
            .commit();
        let mut jumped_at = Vec::new();
        for tick in 8..29 {
            let before = owner.snapshot();
            let preview = owner.prepare_step(tick, [0.0; 2], 256, low_ceiling)?;
            let expected = preview.preview();
            drop(preview);
            assert_eq!(owner.snapshot(), before);
            assert_eq!(owner.tick(), tick - 1);
            let actual = owner
                .prepare_step(tick, [0.0; 2], 256, low_ceiling)?
                .commit();
            assert_eq!(actual, expected);
            if actual.jumped {
                jumped_at.push(tick);
            }
        }
        assert_eq!(jumped_at, [8, 18, 28]);
        Ok(())
    }
    fn sprint() -> GroundControls {
        GroundControls {
            sprinting: true,
            ..Default::default()
        }
    }

    #[test]
    fn prior_sprint_step_retains_later_walk_and_discard_preserves_complete_owner()
    -> Result<(), MotionError> {
        let mut owner = fresh()?;
        let before = fresh()?;
        let mut calls = 0;
        let candidate = owner.prepare_ordered_step(8, [0.4, 0.0], sprint(), 256, |cell| {
            calls += 1;
            floor(cell)
        })?;
        let preview = candidate.preview();
        assert_eq!(preview.snapshot.position, [0.9, 0.0, 0.5]);
        assert_eq!(preview.snapshot.controls, GroundControls::default());
        assert_eq!(preview.tick, 8);
        assert_eq!(preview.queries, calls);
        assert!(calls <= 256);
        drop(candidate);
        assert_eq!(owner, before);
        let report = owner
            .prepare_ordered_step(8, [0.4, 0.0], sprint(), 256, floor)?
            .commit();
        assert_eq!(report.snapshot, preview.snapshot);
        assert_eq!(owner.tick(), 8);
        Ok(())
    }

    #[test]
    fn aggregate_quotas_refuse_without_exceeding_queries_or_publishing_any_phase()
    -> Result<(), MotionError> {
        let mut oracle = fresh()?;
        let required = oracle
            .prepare_ordered_step(8, [0.4, 0.0], sprint(), 256, floor)?
            .preview()
            .queries;
        assert!(required > 0 && required <= 256);
        for quota in 0..required {
            let mut owner = fresh()?;
            let before = fresh()?;
            let mut calls = 0;
            let result = owner.prepare_ordered_step(8, [0.4, 0.0], sprint(), quota, |cell| {
                calls += 1;
                floor(cell)
            });
            assert!(
                matches!(
                    result,
                    Err(MotionError::Geometry(
                        GroundMotionError::QueryLimit | GroundMotionError::InvalidQueryLimit
                    ))
                ),
                "quota{quota}"
            );
            drop(result);
            assert!(calls <= quota, "quota{quota}, calls{calls}");
            assert_eq!(owner, before);
        }
        Ok(())
    }

    #[test]
    fn final_standing_pose_cannot_intersect_ceiling_after_a_valid_crouched_step()
    -> Result<(), MotionError> {
        fn ceiling(cell: BlockPos) -> Option<bool> {
            Some(cell.y < 0 || (cell.x == 1 && cell.y == 2))
        }
        let mut owner = PlayerMotionState::new(profile()?, [0.7, 0.4, 0.5], 7, ceiling)?;
        let before = PlayerMotionState::new(profile()?, [0.7, 0.4, 0.5], 7, ceiling)?;
        let crouch = GroundControls {
            crouching: true,
            ..Default::default()
        };
        assert!(matches!(
            owner.prepare_ordered_step(8, [0.1, 0.0], crouch, 256, ceiling),
            Err(MotionError::Geometry(GroundMotionError::BodyCollision))
        ));
        assert_eq!(owner, before);
        // The same real geometry permits the step when the later accepted
        // controls also remain crouched; no test-only collision bypass.
        owner.prepare_controls(crouch, ceiling)?.commit();
        let report = owner
            .prepare_ordered_step(8, [0.1, 0.0], crouch, 256, ceiling)?
            .commit();
        assert_eq!(report.snapshot.controls, crouch);
        assert!((report.snapshot.position[0] - 0.8).abs() < 1e-12);
        Ok(())
    }

    #[test]
    fn discarded_prior_jump_grants_no_impulse_and_committed_jump_cannot_repeat_in_air()
    -> Result<(), MotionError> {
        let mut owner = fresh()?;
        let before = fresh()?;
        let jump = GroundControls {
            jump_requested: true,
            ..Default::default()
        };
        let candidate = owner.prepare_ordered_step(8, [0.0; 2], jump, 256, floor)?;
        assert!(candidate.preview().jumped);
        assert!(candidate.preview().snapshot.jump_held);
        assert!(!candidate.preview().snapshot.controls.jump_requested);
        drop(candidate);
        assert_eq!(owner, before);
        owner
            .prepare_ordered_step(8, [0.0; 2], jump, 256, floor)?
            .commit();
        let report = owner
            .prepare_ordered_step(9, [0.0; 2], jump, 256, floor)?
            .commit();
        assert!(!report.jumped);
        assert_eq!(owner.tick(), 9);
        assert!(matches!(
            owner.prepare_ordered_step(9, [0.0; 2], jump, 256, floor),
            Err(MotionError::UnexpectedTick {
                expected: 10,
                supplied: 9
            })
        ));
        Ok(())
    }
    #[test]
    fn advisory_repeats_and_world_reconciliation_cannot_reduce_jump_cooldown()
    -> Result<(), MotionError> {
        fn ceiling(cell: BlockPos) -> Option<bool> {
            Some(cell.y < 0 || cell.y == 2)
        }
        let mut owner = PlayerMotionState::new(profile()?, [0.5, 0.0, 0.5], 7, ceiling)?;
        let controls = GroundControls {
            jump_requested: true,
            ..Default::default()
        };
        owner.prepare_controls(controls, ceiling)?.commit();
        assert!(
            owner
                .prepare_step(8, [0.0; 2], 256, ceiling)?
                .commit()
                .jumped
        );
        for _ in 0..40 {
            owner.prepare_controls(controls, ceiling)?.commit();
            owner.prepare_world_reconciliation(ceiling)?.commit();
        }
        assert_eq!(owner.tick(), 8);
        for tick in 9..18 {
            assert!(
                !owner
                    .prepare_step(tick, [0.0; 2], 256, ceiling)?
                    .commit()
                    .jumped
            );
        }
        let before = (owner.snapshot(), owner.tick(), owner.snapshot.jump_delay);
        drop(owner.prepare_step(18, [0.0; 2], 256, ceiling)?);
        assert_eq!(
            (owner.snapshot(), owner.tick(), owner.snapshot.jump_delay),
            before
        );
        assert!(
            owner
                .prepare_step(18, [0.0; 2], 256, ceiling)?
                .commit()
                .jumped
        );
        Ok(())
    }
    #[test]
    fn released_jump_resets_on_earned_step_and_restore_retains_airborne_physics()
    -> Result<(), MotionError> {
        fn ceiling(cell: BlockPos) -> Option<bool> {
            Some(cell.y < 0 || cell.y == 2)
        }
        let mut owner = PlayerMotionState::new(profile()?, [0.5, 0.0, 0.5], 7, ceiling)?;
        let controls = GroundControls {
            jump_requested: true,
            ..Default::default()
        };
        owner.prepare_controls(controls, ceiling)?.commit();
        owner.prepare_step(8, [0.0; 2], 256, ceiling)?.commit();
        owner
            .prepare_controls(GroundControls::default(), ceiling)?
            .commit();
        assert!(
            !owner
                .prepare_step(9, [0.0; 2], 256, ceiling)?
                .commit()
                .jumped
        );
        let landing = owner.prepare_step(10, [0.0; 2], 256, ceiling)?.commit();
        assert!(!landing.jumped);
        assert!(landing.snapshot.grounded);
        owner.prepare_controls(controls, ceiling)?.commit();
        assert!(
            owner
                .prepare_step(11, [0.0; 2], 256, ceiling)?
                .commit()
                .jumped
        );
        let mut air = fresh()?;
        air.prepare_controls(controls, floor)?.commit();
        air.prepare_step(8, [0.0; 2], 256, floor)?.commit();
        let mut restored =
            PlayerMotionState::restore(profile()?, air.snapshot(), air.tick(), floor)?;
        assert_eq!(restored.snapshot(), air.snapshot());
        assert!(
            !restored
                .prepare_step(9, [0.0; 2], 256, floor)?
                .commit()
                .jumped
        );
        Ok(())
    }

    #[test]
    fn transient_edge_step_and_destination_support_admit_jump_with_exact_impulse()
    -> Result<(), MotionError> {
        let ledge = |cell: BlockPos| Some(cell.y == 0 && cell.x == 0 && cell.z == 0);
        let jump = GroundControls {
            jump_requested: true,
            ..Default::default()
        };

        // 1. Step 1 tick off a supported ledge (`grounded` transiently false, `vy = -0.0784`),
        //    then immediately request a jump: must emit exact +jump_impulse ascent.
        let mut edge_owner = PlayerMotionState::new(profile()?, [1.25, 1.0, 0.5], 7, ledge)?;
        let stepped_off = edge_owner
            .prepare_step(8, [0.10, 0.0], 256, ledge)?
            .commit();
        assert!(!stepped_off.snapshot.grounded);
        assert!(stepped_off.snapshot.vertical_velocity < 0.0);
        edge_owner.prepare_controls(jump, ledge)?.commit();
        let edge_jumped = edge_owner
            .prepare_step(9, [0.05, 0.0], 256, ledge)?
            .commit();
        assert!(edge_jumped.jumped);
        assert!((edge_jumped.snapshot.position[0] - 1.40).abs() < 1e-12);
        assert!(
            (edge_jumped.snapshot.position[1] - (1.0 + profile()?.jump_impulse())).abs() < 1e-9
        );
        assert!(!edge_jumped.snapshot.grounded);

        // 2. Destination horizontal AABB rests on solid support at y=1 while start (`x=1.55`)
        //    has no direct block underneath (`grounded=false`, 1-tick post-support `vy=-0.0784`).
        let across_gap = |cell: BlockPos| {
            Some(cell.y == 0 && ((cell.x == 0 && cell.z == 0) || (cell.x == 2 && cell.z == 0)))
        };
        let one_tick_vy = -(0.08 * 0.9800000190734863);
        let mut dest_owner = PlayerMotionState::restore(
            profile()?,
            MotionSnapshot {
                position: [1.55, 1.0, 0.5],
                vertical_velocity: one_tick_vy,
                grounded: false,
                jump_held: false,
                jump_delay: 0,
                controls: jump,
            },
            0,
            across_gap,
        )?;
        let dest_jumped = dest_owner
            .prepare_step(1, [0.25, 0.0], 256, across_gap)?
            .commit();
        assert!(dest_jumped.jumped);
        assert!((dest_jumped.snapshot.position[0] - 1.80).abs() < 1e-12);
        assert!(
            (dest_jumped.snapshot.position[1] - (1.0 + profile()?.jump_impulse())).abs() < 1e-9
        );

        // 3. Solid collision remains strictly enforced when destination is blocked by a wall.
        let wall = |cell: BlockPos| {
            Some(
                (cell.y == 0 && ((cell.x == 0 || cell.x == 2) && cell.z == 0))
                    || (cell.y == 1 && cell.x == 2 && cell.z == 0),
            )
        };
        let sprint_jump = GroundControls {
            sprinting: true,
            jump_requested: true,
            ..Default::default()
        };
        let mut wall_owner = PlayerMotionState::new(profile()?, [1.25, 1.0, 0.5], 0, wall)?;
        wall_owner.prepare_step(1, [0.10, 0.0], 256, wall)?.commit();
        wall_owner.prepare_controls(sprint_jump, wall)?.commit();
        let blocked = wall_owner.prepare_step(2, [0.50, 0.0], 256, wall)?.commit();
        assert!(blocked.jumped);
        assert!(blocked.blocked_axes[0]);
        assert!(blocked.snapshot.position[0] <= 1.7 + 1e-12);
        Ok(())
    }

    #[test]
    fn midair_jump_and_expired_edge_fly_are_refused() -> Result<(), MotionError> {
        let ledge = |cell: BlockPos| Some(cell.y == 0 && cell.x == 0 && cell.z == 0);
        let jump = GroundControls {
            jump_requested: true,
            ..Default::default()
        };
        let one_tick_vy = -(0.08 * 0.9800000190734863);

        // 1. After 1 extra falling tick without jumping, edge tolerance expires and jump is refused.
        let mut expired = PlayerMotionState::new(profile()?, [1.25, 1.0, 0.5], 7, ledge)?;
        expired.prepare_step(8, [0.10, 0.0], 256, ledge)?.commit();
        let fell_one = expired.prepare_step(9, [0.0, 0.0], 256, ledge)?.commit();
        assert!(!fell_one.snapshot.grounded);
        expired.prepare_controls(jump, ledge)?.commit();
        let refused_edge = expired.prepare_step(10, [0.05, 0.0], 256, ledge)?.commit();
        assert!(!refused_edge.jumped);
        assert!(refused_edge.snapshot.position[1] < fell_one.snapshot.position[1]);

        // 2. Pure mid-air state (even at -0.0784 vy) with no solid support refuses jump/fly.
        let air_only = |_: BlockPos| Some(false);
        let mut midair = PlayerMotionState::restore(
            profile()?,
            MotionSnapshot {
                position: [5.0, 10.0, 5.0],
                vertical_velocity: one_tick_vy,
                grounded: false,
                jump_held: false,
                jump_delay: 0,
                controls: jump,
            },
            0,
            air_only,
        )?;
        let no_fly = midair.prepare_step(1, [0.2, 0.0], 256, air_only)?.commit();
        assert!(!no_fly.jumped);
        assert!((no_fly.snapshot.position[1] - (10.0 + one_tick_vy)).abs() < 1e-12);

        // 3. Ceiling bump during jump cannot immediately double-jump in mid-air.
        let ceiling_no_floor = |cell: BlockPos| {
            Some((cell.y == 0 && cell.x == 0 && cell.z == 0) || (cell.y == 3 && cell.x == 1))
        };
        let sprint_jump = GroundControls {
            sprinting: true,
            jump_requested: true,
            ..Default::default()
        };
        let mut double_jump =
            PlayerMotionState::new(profile()?, [0.85, 1.0, 0.5], 0, ceiling_no_floor)?;
        double_jump
            .prepare_controls(sprint_jump, ceiling_no_floor)?
            .commit();
        let first_jump = double_jump
            .prepare_step(1, [0.5, 0.0], 256, ceiling_no_floor)?
            .commit();
        assert!(first_jump.jumped);
        let hit_ceiling = double_jump
            .prepare_step(2, [0.2, 0.0], 256, ceiling_no_floor)?
            .commit();
        assert!(!hit_ceiling.snapshot.grounded);
        let second = double_jump
            .prepare_step(3, [0.0, 0.0], 256, ceiling_no_floor)?
            .commit();
        assert!(!second.jumped);
        Ok(())
    }
}
