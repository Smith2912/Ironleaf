//! Bounded ingress metadata, never movement authority or a source of clock credit.
//!
//! Callers supply only trusted, committed stamps and validate host revisions,
//! geometry and incoming intent before queueing it here. The recent-height window
//! tolerates asynchronous reports; accepting a height never adopts that report as
//! the owned position. Coalescing keeps the latest absolute X/Z target and controls
//! for one server step, not one step or allowance per received packet. Callers
//! commit the corresponding transaction before clearing queued intent.

use ironleaf_integration::teleport_pending::MotionStamp;
use ironleaf_sim::ground_locomotion::GroundControls;

const RECENT_HEIGHTS: usize = 8;
const VERTICAL_TOLERANCE: f64 = 1e-7;

#[derive(Debug)]
pub(crate) struct MotionIngress {
    last: MotionStamp,
    heights: [f64; RECENT_HEIGHTS],
    height_count: u8,
    next_height: u8,
    pending_horizontal: Option<[f64; 2]>,
    deferred_controls: Option<GroundControls>,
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
            pending_horizontal: None,
            deferred_controls: None,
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
        self.last = stamp;
        if advances {
            self.heights[usize::from(self.next_height)] = stamp.snapshot.position[1];
            self.next_height = (self.next_height + 1) % RECENT_HEIGHTS as u8;
            self.height_count = (self.height_count + 1).min(RECENT_HEIGHTS as u8);
        }
        true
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

    /// Coalesce a caller-validated absolute X/Z target, without advancing physics.
    pub(crate) fn queue_horizontal(&mut self, target: [f64; 2]) {
        self.pending_horizontal = Some(target);
    }

    pub(crate) fn pending_horizontal(&self) -> Option<[f64; 2]> {
        self.pending_horizontal
    }

    pub(crate) fn clear_horizontal(&mut self) {
        self.pending_horizontal = None;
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

const _: () = assert!(core::mem::size_of::<MotionIngress>() <= 256);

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
        ingress.queue_horizontal([10.0, 11.0]);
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
        assert_eq!(ingress.pending_horizontal(), Some([10.0, 11.0]));
        assert_eq!(ingress.deferred_controls(), Some(GroundControls::default()));
        assert!(!ingress.accepts_vertical(-10.0, 100.0));
        assert!(ingress.remember(stamp(8.0, 8)));
        assert!(!ingress.accepts_vertical(0.0, 100.0));
        assert!(ingress.accepts_vertical(1.0, 100.0));
    }

    #[test]
    fn latest_intent_and_controls_coalesce_without_time_or_history_credit() {
        let original = stamp(5.0, 42);
        let mut ingress = MotionIngress::new(original);
        assert_eq!(ingress.pending_horizontal(), None);
        assert_eq!(ingress.deferred_controls(), None);
        let controls = GroundControls {
            crouching: true,
            sprinting: false,
            jump_requested: true,
        };
        ingress.queue_horizontal([4.0, 6.0]);
        ingress.defer_controls(GroundControls::default());
        ingress.queue_horizontal([7.0, 9.0]);
        ingress.defer_controls(controls);
        assert_eq!(ingress.pending_horizontal(), Some([7.0, 9.0]));
        assert_eq!(ingress.deferred_controls(), Some(controls));
        assert_eq!(ingress.stamp(), original);
        assert!(!ingress.accepts_vertical(6.0, 100.0));
        ingress.remember(stamp(5.25, 43));
        assert_eq!(ingress.pending_horizontal(), Some([7.0, 9.0]));
        assert_eq!(ingress.deferred_controls(), Some(controls));
        ingress.clear_horizontal();
        assert_eq!(ingress.pending_horizontal(), None);
        assert_eq!(ingress.deferred_controls(), Some(controls));
        ingress.clear_deferred_controls();
        assert_eq!(ingress.deferred_controls(), None);
        assert_eq!(ingress.stamp(), stamp(5.25, 43));
        assert!(ingress.accepts_vertical(5.0, 100.0));
    }
}
