//! Bounded ingress metadata, never movement authority or a source of clock credit.
//!
//! Callers supply only trusted, committed stamps and validate host revisions,
//! finite per-segment bounds before queueing intent here. Geometry and reported
//! height are checked by the actual prepared trusted step before publication.
//! The recent-height window
//! tolerates asynchronous reports; accepting a height never adopts that report as
//! the owned position. Sixteen ordered positions preserve ordinary TCP jitter bursts;
//! they grant neither a server interval nor an allowance. Callers commit the
//! corresponding transaction before removing one position. Correction discards
//! pending intent only, preserving the current authoritative stamp and history.

use ironleaf_integration::teleport_pending::MotionStamp;
use ironleaf_sim::ground_locomotion::GroundControls;

const RECENT_HEIGHTS: usize = 8;
const QUEUED_POSITIONS: usize = 16;
const VERTICAL_TOLERANCE: f64 = 1e-7;
const JUMP_FLOOR_TICKS: u8 = 16;
const EMPTY_CONTROLS: GroundControls = GroundControls {
    crouching: false,
    sprinting: false,
    jump_requested: false,
};

/// Constructed only from this ingress's already committed server control stamp.
/// Retained input is not a model, step credit, or externally minted owner.
#[derive(Debug, Clone, Copy)]
pub(crate) struct QueuedMotion {
    position: [f64; 3],
    controls: GroundControls,
}
impl QueuedMotion {
    pub(crate) fn position(self) -> [f64; 3] {
        self.position
    }
    pub(crate) fn controls(self) -> GroundControls {
        self.controls
    }
}

#[derive(Debug)]
pub(crate) struct MotionIngress {
    last: MotionStamp,
    heights: [f64; RECENT_HEIGHTS],
    height_count: u8,
    next_height: u8,
    positions: [[f64; 3]; QUEUED_POSITIONS],
    position_controls: [GroundControls; QUEUED_POSITIONS],
    position_count: u8,
    deferred_controls: Option<GroundControls>,
    height_diagnostics: u8,
    jump_floor_y: f64,
    jump_floor_remaining: u8,
    edge_step_tick: Option<u64>,
    // Minted only by GameplaySlice::tick after its resource output commits.
    // This is a single reserved server interval, never accumulated peer credit.
    owed_tick: Option<u64>,
}

impl MotionIngress {
    /// Begin with one trusted current height, without allocating a report history.
    pub(crate) fn new(stamp: MotionStamp) -> Self {
        let mut heights = [0.0; RECENT_HEIGHTS];
        heights[0] = stamp.snapshot.position[1];
        Self {
            last: stamp,
            heights,
            height_count: 1,
            next_height: 1,
            positions: [[0.0; 3]; QUEUED_POSITIONS],
            position_controls: [EMPTY_CONTROLS; QUEUED_POSITIONS],
            position_count: 0,
            deferred_controls: None,
            height_diagnostics: 0,
            jump_floor_y: 0.0,
            jump_floor_remaining: 0,
            edge_step_tick: None,
            owed_tick: None,
        }
    }

    pub(crate) fn stamp(&self) -> MotionStamp {
        self.last
    }

    pub(crate) fn owed_tick(&self) -> Option<u64> {
        self.owed_tick
    }

    pub(crate) fn owe_tick(&mut self, next: u64) {
        self.owed_tick = Some(next);
    }

    pub(crate) fn complete_tick(&mut self) {
        self.owed_tick = None;
    }

    /// Remember only an already committed server stamp. This supplies no time.
    /// A same-tick control/phase update replaces the current stamp without
    /// consuming history; regressed ticks refuse without changing any metadata.
    pub(crate) fn remember(&mut self, stamp: MotionStamp) -> bool {
        if stamp.tick < self.last.tick {
            return false;
        }
        let advances = stamp.tick > self.last.tick;
        let elapsed = stamp.tick - self.last.tick;
        self.last = stamp;
        self.jump_floor_remaining -= elapsed.min(u64::from(self.jump_floor_remaining)) as u8;
        if stamp.snapshot.grounded {
            self.jump_floor_remaining = 0;
        }
        if advances || stamp.snapshot.grounded {
            self.edge_step_tick = None;
        }
        if advances {
            self.heights[usize::from(self.next_height)] = stamp.snapshot.position[1];
            self.next_height = (self.next_height + 1) % RECENT_HEIGHTS as u8;
            self.height_count = (self.height_count + 1).min(RECENT_HEIGHTS as u8);
        }
        true
    }

    pub(crate) fn remember_step(&mut self, stamp: MotionStamp, jumped: bool) {
        let origin = self.last.snapshot;
        if self.remember(stamp) && origin.grounded && !stamp.snapshot.grounded {
            if jumped {
                self.jump_floor_y = origin.position[1];
                self.jump_floor_remaining = JUMP_FLOOR_TICKS;
            } else if (stamp.snapshot.position[1] - origin.position[1]).abs() <= VERTICAL_TOLERANCE
                && stamp.snapshot.position[1] == stamp.snapshot.position[1].floor()
            {
                self.edge_step_tick = Some(stamp.tick);
            }
        }
    }

    /// A confirmed jump can outlast the ordinary recent-height window.
    /// The caller must still check support at the reported footprint.
    pub(crate) fn matching_jump_floor(&self, reported_y: f64) -> Option<f64> {
        (self.jump_floor_remaining != 0
            && !self.last.snapshot.grounded
            && self.last.snapshot.vertical_velocity < 0.0
            && (reported_y - self.jump_floor_y).abs() <= VERTICAL_TOLERANCE)
            .then_some(self.jump_floor_y)
    }

    /// Match a finite report to finite predicted or recent authoritative Y.
    /// Neither a match nor a mismatch changes custody, history or logical time.
    pub(crate) fn accepts_vertical(&self, reported_y: f64, predicted_y: f64) -> bool {
        if !reported_y.is_finite() || !predicted_y.is_finite() {
            return false;
        }
        let matches = |height: f64| (reported_y - height).abs() <= VERTICAL_TOLERANCE;
        matches(predicted_y)
            || matches(self.last.snapshot.position[1])
            || self.heights[..usize::from(self.height_count)]
                .iter()
                .copied()
                .any(matches)
    }

    /// A position can precede its jump input. Recognize only the first ascent
    /// from current trusted support, without granting the impulse or accepting Y.
    pub(crate) fn awaits_jump_input(&self, reported_y: f64, impulse: f64) -> bool {
        let snapshot = self.last.snapshot;
        let height = snapshot.position[1];
        let edge_supported =
            self.edge_step_tick == Some(self.last.tick) && snapshot.vertical_velocity <= 0.0;
        (snapshot.grounded || edge_supported)
            && !snapshot.controls.jump_requested
            && snapshot.jump_delay <= 1
            && reported_y > height
            && (reported_y - (height + impulse)).abs() <= VERTICAL_TOLERANCE
    }

    /// Associate a newly admitted jump with the first matching queued report.
    /// Preserve the stance and horizontal bounds captured with that report.
    pub(crate) fn pair_jump_input(&mut self, impulse: f64) {
        if let Some(index) = self.positions[..usize::from(self.position_count)]
            .iter()
            .position(|position| self.awaits_jump_input(position[1], impulse))
        {
            self.position_controls[index].jump_requested = true;
        }
    }

    /// Two bounded records for the disposable yard. Heights are deltas from
    /// authoritative position in thousandths of a block.
    pub(crate) fn report_height_refusal(
        &mut self,
        stage: &'static str,
        reported_y: f64,
        predicted_y: f64,
        step_controls: GroundControls,
    ) {
        use std::io::Write;

        if self.height_diagnostics >= 2 {
            return;
        }
        self.height_diagnostics += 1;
        let snapshot = self.last.snapshot;
        let delta = |y: f64| ((y - snapshot.position[1]) * 1000.0).round() as i16;
        let _ = writeln!(
            std::io::stderr().lock(),
            "Original motion diagnostic stage={stage} grounded={} jump={} step_jump={} queued={} reported_milli={} predicted_milli={}",
            snapshot.grounded,
            snapshot.controls.jump_requested,
            step_controls.jump_requested,
            self.position_count,
            delta(reported_y),
            delta(predicted_y)
        );
    }

    /// Retain finite ordered intent without changing physics or overwriting a
    /// previous packet on capacity refusal. Exact duplicates add no queue entry.
    pub(crate) fn queue_position(&mut self, target: [f64; 3]) -> bool {
        if target.iter().any(|value| !value.is_finite()) {
            return false;
        }
        if self.last_position() == Some(target)
            && self.position_controls[usize::from(self.position_count - 1)]
                == self.last.snapshot.controls
        {
            return true;
        }
        let index = usize::from(self.position_count);
        if index == self.positions.len() {
            return false;
        }
        self.positions[index] = target;
        self.position_controls[index] = self.last.snapshot.controls;
        self.position_count += 1;
        true
    }

    pub(crate) fn pending_position(&self) -> Option<[f64; 3]> {
        (self.position_count != 0).then_some(self.positions[0])
    }
    pub(crate) fn pending_motion(&self) -> Option<QueuedMotion> {
        self.pending_position().map(|position| QueuedMotion {
            position,
            controls: self.position_controls[0],
        })
    }
    /// Preserve the explicit generic non-resource motion contract. It keeps one
    /// latest intent and still supplies no interval or model permission.
    pub(crate) fn coalesce_position(&mut self, target: [f64; 3]) -> bool {
        if target.iter().any(|value| !value.is_finite()) {
            return false;
        }
        self.positions = [[0.0; 3]; QUEUED_POSITIONS];
        self.positions[0] = target;
        self.position_controls = [EMPTY_CONTROLS; QUEUED_POSITIONS];
        self.position_controls[0] = self.last.snapshot.controls;
        self.position_count = 1;
        true
    }
    pub(crate) fn last_position(&self) -> Option<[f64; 3]> {
        self.position_count
            .checked_sub(1)
            .map(|index| self.positions[usize::from(index)])
    }
    pub(crate) fn pop_position(&mut self) {
        if self.position_count != 0 {
            self.positions
                .copy_within(1..usize::from(self.position_count), 0);
            self.position_controls
                .copy_within(1..usize::from(self.position_count), 0);
            self.position_count -= 1;
            self.positions[usize::from(self.position_count)] = [0.0; 3];
            self.position_controls[usize::from(self.position_count)] = EMPTY_CONTROLS;
        }
    }

    pub(crate) fn clear_horizontal(&mut self) {
        self.positions = [[0.0; 3]; QUEUED_POSITIONS];
        self.position_controls = [EMPTY_CONTROLS; QUEUED_POSITIONS];
        self.position_count = 0;
        self.jump_floor_remaining = 0;
        self.edge_step_tick = None;
    }

    pub(crate) fn defer_controls(&mut self, controls: GroundControls) {
        self.deferred_controls = Some(controls);
    }

    pub(crate) fn deferred_controls(&self) -> Option<GroundControls> {
        self.deferred_controls
    }

    pub(crate) fn clear_deferred_controls(&mut self) {
        self.deferred_controls = None;
    }
}

const _: () = assert!(core::mem::size_of::<MotionIngress>() <= 640);

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_sim::player_motion::MotionSnapshot;

    fn stamp(y: f64, tick: u64) -> MotionStamp {
        MotionStamp {
            snapshot: MotionSnapshot {
                position: [2.0, y, 3.0],
                vertical_velocity: 0.25,
                grounded: false,
                jump_held: false,
                jump_delay: 0,
                controls: GroundControls::default(),
            },
            tick,
        }
    }

    #[test]
    fn eight_height_window_includes_current_once_and_evicts_oldest() {
        let mut ingress = MotionIngress::new(stamp(0.0, 0));
        assert!(ingress.accepts_vertical(0.0, 100.0));
        // Unused array entries must never be exposed as remembered heights.
        let fresh = MotionIngress::new(stamp(20.0, 0));
        assert!(!fresh.accepts_vertical(0.0, 100.0));
        for tick in 1..=7 {
            ingress.remember(stamp(tick as f64, tick));
        }
        for y in 0..=7 {
            assert!(ingress.accepts_vertical(f64::from(y), 100.0));
        }
        ingress.remember(stamp(8.0, 8));
        assert!(!ingress.accepts_vertical(0.0, 100.0));
        for tick in 9..=24 {
            ingress.remember(stamp(tick as f64, tick));
        }
        assert_eq!(ingress.stamp(), stamp(24.0, 24));
        assert!(!ingress.accepts_vertical(16.0, 100.0));
        for y in 17..=24 {
            assert!(ingress.accepts_vertical(f64::from(y), 100.0));
        }
        assert!(ingress.accepts_vertical(100.0, 100.0));
        assert!(!ingress.accepts_vertical(25.0, 100.0));
    }

    #[test]
    fn jumped_floor_is_descent_only_and_does_not_survive_correction_or_expiry() {
        let mut grounded = stamp(1.0, 0);
        grounded.snapshot.grounded = true;
        grounded.snapshot.vertical_velocity = 0.0;
        let mut descent = stamp(2.02442408821368, 8);
        descent.snapshot.vertical_velocity = -0.22768848754498797;
        for correction in [true, false] {
            let mut ingress = MotionIngress::new(grounded);
            ingress.remember_step(stamp(1.4199999868869781, 1), true);
            assert_eq!(ingress.matching_jump_floor(1.0), None);
            assert!(ingress.remember(descent));
            assert_eq!(ingress.matching_jump_floor(1.0), Some(1.0));
            assert_eq!(ingress.matching_jump_floor(0.875), None);
            if correction {
                ingress.clear_horizontal();
            } else {
                let mut expired = descent;
                expired.tick = 17;
                assert!(ingress.remember(expired));
            }
            assert_eq!(ingress.matching_jump_floor(1.0), None);
        }
    }

    #[test]
    fn vertical_match_has_finite_inclusive_tolerance_without_mutation() {
        let ingress = MotionIngress::new(stamp(0.0, 11));
        let outside = f64::from_bits(VERTICAL_TOLERANCE.to_bits() + 1);
        for sign in [-1.0, 1.0] {
            assert!(ingress.accepts_vertical(sign * VERTICAL_TOLERANCE, 100.0));
            assert!(!ingress.accepts_vertical(sign * outside, 100.0));
            assert!(ingress.accepts_vertical(sign * VERTICAL_TOLERANCE, 0.0));
        }
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!ingress.accepts_vertical(invalid, 0.0));
            assert!(!ingress.accepts_vertical(0.0, invalid));
        }
        assert!(!ingress.accepts_vertical(f64::MAX, -f64::MAX));
        assert_eq!(ingress.stamp(), stamp(0.0, 11));
    }

    #[test]
    fn same_tick_control_flood_keeps_history_and_regression_keeps_every_field() {
        let mut ingress = MotionIngress::new(stamp(0.0, 0));
        for tick in 1..=7 {
            assert!(ingress.remember(stamp(tick as f64, tick)));
        }
        assert!(ingress.queue_position([10.0, 7.0, 11.0]));
        ingress.defer_controls(GroundControls::default());
        let mut current = stamp(7.0, 7);
        for index in 0..32 {
            current.snapshot.controls.jump_requested = index % 2 == 0;
            current.snapshot.controls.crouching = index % 3 == 0;
            assert!(ingress.remember(current));
            assert!(ingress.accepts_vertical(0.0, 100.0));
        }
        assert_eq!(ingress.stamp(), current);
        let before = (ingress.heights, ingress.height_count, ingress.next_height);
        assert!(!ingress.remember(stamp(-10.0, 6)));
        assert_eq!(ingress.stamp(), current);
        assert_eq!(
            (ingress.heights, ingress.height_count, ingress.next_height),
            before
        );
        assert_eq!(ingress.pending_position(), Some([10.0, 7.0, 11.0]));
        assert_eq!(ingress.deferred_controls(), Some(GroundControls::default()));
        assert!(!ingress.accepts_vertical(-10.0, 100.0));
        assert!(ingress.remember(stamp(8.0, 8)));
        assert!(!ingress.accepts_vertical(0.0, 100.0));
        assert!(ingress.accepts_vertical(1.0, 100.0));
    }

    #[test]
    fn ordered_intent_and_latest_controls_keep_time_and_history_unchanged() {
        let original = stamp(5.0, 42);
        let mut ingress = MotionIngress::new(original);
        assert_eq!(ingress.pending_position(), None);
        assert_eq!(ingress.deferred_controls(), None);
        let controls = GroundControls {
            crouching: true,
            sprinting: false,
            jump_requested: true,
        };
        assert!(ingress.queue_position([4.0, 5.0, 6.0]));
        ingress.defer_controls(GroundControls::default());
        assert!(ingress.queue_position([7.0, 6.0, 9.0]));
        ingress.defer_controls(controls);
        assert_eq!(ingress.pending_position(), Some([4.0, 5.0, 6.0]));
        assert_eq!(ingress.last_position(), Some([7.0, 6.0, 9.0]));
        assert_eq!(ingress.deferred_controls(), Some(controls));
        assert_eq!(ingress.stamp(), original);
        assert!(!ingress.accepts_vertical(6.0, 100.0));
        ingress.remember(stamp(5.25, 43));
        assert_eq!(ingress.pending_position(), Some([4.0, 5.0, 6.0]));
        ingress.pop_position();
        assert_eq!(ingress.pending_position(), Some([7.0, 6.0, 9.0]));
        assert_eq!(ingress.deferred_controls(), Some(controls));
        ingress.clear_horizontal();
        assert_eq!(ingress.pending_position(), None);
        assert_eq!(ingress.deferred_controls(), Some(controls));
        ingress.clear_deferred_controls();
        assert_eq!(ingress.deferred_controls(), None);
        assert_eq!(ingress.stamp(), stamp(5.25, 43));
        assert!(ingress.accepts_vertical(5.0, 100.0));
    }

    #[test]
    fn full_or_nonfinite_position_refuses_without_overwriting_any_retained_intent() {
        let original = stamp(5.0, 42);
        let mut ingress = MotionIngress::new(original);
        for index in 0..QUEUED_POSITIONS {
            assert!(ingress.queue_position([index as f64, 5.0, 3.0]));
        }
        let before = (ingress.positions, ingress.position_count);
        assert!(ingress.queue_position([15.0, 5.0, 3.0])); // Exact duplicate.
        assert!(!ingress.queue_position([16.0, 5.0, 3.0]));
        assert!(!ingress.queue_position([f64::NAN, 5.0, 3.0]));
        assert_eq!((ingress.positions, ingress.position_count), before);
        assert_eq!(ingress.stamp(), original);
        for index in 0..QUEUED_POSITIONS {
            assert_eq!(ingress.pending_position(), Some([index as f64, 5.0, 3.0]));
            ingress.pop_position();
        }
        assert!(ingress.pending_position().is_none());
        assert_eq!(ingress.stamp(), original);
    }

    #[test]
    fn explicit_generic_motion_coalesces_one_intent_without_flood_clock_credit() {
        let original = stamp(5.0, 42);
        let mut ingress = MotionIngress::new(original);
        for index in 0..100 {
            assert!(ingress.coalesce_position([f64::from(index), 5.0, 3.0]));
            assert_eq!(ingress.position_count, 1);
        }
        assert_eq!(ingress.pending_position(), Some([99.0, 5.0, 3.0]));
        assert_eq!(ingress.stamp(), original);
        let before = (ingress.positions, ingress.position_count);
        assert!(!ingress.coalesce_position([f64::INFINITY, 5.0, 3.0]));
        assert_eq!((ingress.positions, ingress.position_count), before);
    }

    #[test]
    fn queued_control_witness_keeps_prior_accepted_stamp_and_latest_intent_separate() {
        let mut prior = stamp(5.0, 42);
        prior.snapshot.controls.sprinting = true;
        let mut ingress = MotionIngress::new(prior);
        assert!(ingress.queue_position([2.2, 5.0, 3.0]));
        let mut latest = prior;
        latest.snapshot.controls.sprinting = false;
        latest.snapshot.controls.crouching = true;
        assert!(ingress.remember(latest));
        assert_eq!(
            ingress.pending_motion().map(|motion| motion.controls()),
            Some(prior.snapshot.controls)
        );
        // Identical coordinates with a different accepted control stamp are a
        // distinct retained intent; they are not a duplicate of the old one.
        assert!(ingress.queue_position([2.2, 5.0, 3.0]));
        assert_eq!(ingress.position_count, 2);
        ingress.pop_position();
        assert_eq!(
            ingress.pending_motion().map(|motion| motion.controls()),
            Some(latest.snapshot.controls)
        );
        assert_eq!(ingress.stamp(), latest);
        let before = (
            ingress.positions,
            ingress.position_controls,
            ingress.position_count,
        );
        assert!(!ingress.remember(stamp(-100.0, 41)));
        assert_eq!(
            (
                ingress.positions,
                ingress.position_controls,
                ingress.position_count
            ),
            before
        );
        assert_eq!(ingress.stamp(), latest);
    }

    #[test]
    fn edge_step_grants_one_tick_awaiting_jump_and_expires_on_fall_or_correction() {
        let impulse = 0.41999998688697815;
        let mut grounded = stamp(1.0, 0);
        grounded.snapshot.grounded = true;
        grounded.snapshot.vertical_velocity = 0.0;

        let mut stepped_off = stamp(1.0, 1);
        stepped_off.snapshot.grounded = false;
        stepped_off.snapshot.vertical_velocity = -0.0784;

        let mut ingress = MotionIngress::new(grounded);
        ingress.remember_step(stepped_off, false);
        assert!(ingress.awaits_jump_input(1.0 + impulse, impulse));
        assert!(!ingress.awaits_jump_input(1.0 + impulse + 0.1, impulse));

        // Advancing another ungrounded tick clears the 1-tick edge tolerance.
        let mut falling = stamp(0.9216, 2);
        falling.snapshot.vertical_velocity = -0.1552;
        assert!(ingress.remember(falling));
        assert!(!ingress.awaits_jump_input(0.9216 + impulse, impulse));

        // Correction (`clear_horizontal`) also clears edge tolerance immediately.
        let mut corrected = MotionIngress::new(grounded);
        corrected.remember_step(stepped_off, false);
        assert!(corrected.awaits_jump_input(1.0 + impulse, impulse));
        corrected.clear_horizontal();
        assert!(!corrected.awaits_jump_input(1.0 + impulse, impulse));

        // Fresh mid-air state without prior ground never awaits jump input.
        let midair = MotionIngress::new(stepped_off);
        assert!(!midair.awaits_jump_input(1.0 + impulse, impulse));
    }
}
