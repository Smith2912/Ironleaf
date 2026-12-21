//! Movement baselines belong to the receiving connection. A busy client may
//! miss an update that another client has already queued.
use super::frame_pool::FramePool;
use super::{
    BTreeMap, ClientboundMultiplayer as Packet, MAX_OUTBOUND_QUEUE_FRAMES, PlayQueue,
    RuntimeEntitySnapshot, encode_multiplayer_frame, multiplayer_packets::pack_degrees,
};

const MOVEMENT_LIMIT: usize = MAX_OUTBOUND_QUEUE_FRAMES / 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pose {
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub on_ground: bool,
}

impl Pose {
    fn delta(self, previous: Self) -> Option<[i16; 3]> {
        // Round the two endpoints on the client's 1/4096 grid. Rounding
        // individual displacements would accumulate drift over long walks.
        let fixed = |x: f64| (x * 4096.0 + 0.5).floor();
        let mut delta = [0; 3];
        for (axis, d) in delta.iter_mut().enumerate() {
            let change = fixed(self.position[axis]) - fixed(previous.position[axis]);
            if !(f64::from(i16::MIN)..=f64::from(i16::MAX)).contains(&change) {
                return None;
            }
            *d = change as i16;
        }
        Some(delta)
    }

    fn body(self, entity_id: i32, previous: Option<Self>) -> Option<Packet> {
        let Self {
            position,
            yaw,
            pitch,
            on_ground,
            ..
        } = self;
        let Some((prev, delta)) = previous.and_then(|p| Some((p, self.delta(p)?))) else {
            return Some(Packet::EntityPositionSync {
                entity_id,
                position,
                yaw,
                pitch,
                on_ground,
            });
        };
        let turned = pack_degrees(prev.yaw) != pack_degrees(yaw)
            || pack_degrees(prev.pitch) != pack_degrees(pitch);
        match (delta != [0; 3], turned) {
            (true, true) => Some(Packet::MoveEntityPosRot {
                entity_id,
                delta,
                yaw,
                pitch,
                on_ground,
            }),
            (true, false) => Some(Packet::MoveEntityPos {
                entity_id,
                delta,
                on_ground,
            }),
            (false, true) => Some(Packet::MoveEntityRot {
                entity_id,
                yaw,
                pitch,
                on_ground,
            }),
            (false, false) if prev.on_ground != on_ground => Some(Packet::MoveEntityPos {
                entity_id,
                delta,
                on_ground,
            }),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Baseline {
    pose: Pose,
    deferred: bool,
}

impl From<Pose> for Baseline {
    fn from(pose: Pose) -> Self {
        Self {
            pose,
            deferred: false,
        }
    }
}

// One record per live non-player entity, scoped to a single dimension
// update. Recipients can share wire bytes only from the same baseline.
pub(super) struct TickMotion(Vec<Update>);

impl TickMotion {
    pub(super) fn new<T: Copy + Into<Pose>>(live: &BTreeMap<i32, T>) -> Self {
        Self(
            live.iter()
                .map(|(&id, &e)| Update::new(id, e.into()))
                .collect(),
        )
    }
}

struct Update {
    id: i32,
    pose: Pose,
    encoded: Option<Encoded>,
}

struct Encoded {
    previous: Option<Pose>,
    frames: [Option<Vec<u8>>; 2],
}

enum Delivery {
    Sent,
    Unchanged,
    Full,
}

impl Update {
    fn new(id: i32, pose: Pose) -> Self {
        Self {
            id,
            pose,
            encoded: None,
        }
    }

    fn enqueue(
        &mut self,
        previous: Option<Pose>,
        start: usize,
        queue: &mut PlayQueue,
        pool: &mut FramePool,
    ) -> Delivery {
        if previous == Some(self.pose) {
            return Delivery::Unchanged;
        }
        let encoded = match &self.encoded {
            Some(hit) if hit.previous == previous => hit,
            _ => {
                let body = self.pose.body(self.id, previous);
                let head = previous
                    .is_none_or(|p| pack_degrees(p.head_yaw) != pack_degrees(self.pose.head_yaw))
                    .then_some(Packet::RotateHead {
                        entity_id: self.id,
                        head_yaw: self.pose.head_yaw,
                    });
                let encode = |p: Packet| encode_multiplayer_frame(&p);
                let (Ok(body), Ok(head)) =
                    (body.map(encode).transpose(), head.map(encode).transpose())
                else {
                    return Delivery::Unchanged;
                };
                self.encoded.insert(Encoded {
                    previous,
                    frames: [body, head],
                })
            }
        };
        let count = encoded.frames.iter().flatten().count();
        if count == 0 {
            return Delivery::Unchanged;
        }
        if queue.len() + count > queue.optional_limit(MOVEMENT_LIMIT) {
            return Delivery::Full;
        }
        for frame in encoded.frames.iter().flatten() {
            queue.push_motion(start, frame, pool);
        }
        Delivery::Sent
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Tracker {
    sent: BTreeMap<i32, Baseline>,
    next: i32,
}

impl Tracker {
    pub fn spawn(&mut self, snap: &RuntimeEntitySnapshot) {
        self.sent.insert(
            snap.entity_id,
            Pose {
                position: snap.position,
                yaw: snap.yaw,
                pitch: snap.pitch,
                head_yaw: snap.head_yaw,
                on_ground: false,
            }
            .into(),
        );
    }

    pub fn remove(&mut self, id: i32) {
        self.sent.remove(&id);
    }

    pub(super) fn sync_tick(
        &mut self,
        motion: &mut TickMotion,
        queue: &mut PlayQueue,
        pool: &mut FramePool,
        visible: impl Fn([f64; 3]) -> bool,
    ) {
        // The visibility pass retires any missing or recycled ID before
        // motion runs. Resume at the first skipped ID after congestion.
        let start = queue.len();
        let cursor = motion.0.partition_point(|u| u.id < self.next);
        let (prefix, suffix) = motion.0.split_at_mut(cursor);
        // Both sides are sorted by entity ID. Walk them together so a
        // distant region does not cost a tree lookup per invisible mob.
        for segment in [suffix, prefix] {
            let (Some(first), Some(end)) = (segment.first(), segment.last()) else {
                continue;
            };
            let sent = self.sent.range_mut(first.id..=end.id);
            let mut updates = segment.iter_mut().peekable();
            for (&id, last) in sent {
                while updates.peek().is_some_and(|u| u.id < id) {
                    updates.next();
                }
                let Some(update) = updates.next_if(|u| u.id == id) else {
                    continue;
                };
                if !visible(update.pose.position) && !visible(last.pose.position) {
                    last.deferred |= last.pose.position != update.pose.position;
                    continue;
                }
                let previous = (!last.deferred).then_some(last.pose);
                match update.enqueue(previous, start, queue, pool) {
                    Delivery::Sent => *last = update.pose.into(),
                    Delivery::Unchanged => {}
                    Delivery::Full => {
                        self.next = update.id;
                        return;
                    }
                }
            }
        }
        self.next = 0;
    }

    #[cfg(test)]
    fn sync(
        &mut self,
        live: &BTreeMap<i32, Pose>,
        queue: &mut PlayQueue,
        visible: impl Fn([f64; 3]) -> bool,
    ) {
        // Standalone motion tests have no visibility owner.
        self.sent.retain(|id, _| live.contains_key(id));
        self.sync_tick(
            &mut TickMotion::new(live),
            queue,
            &mut FramePool::default(),
            visible,
        );
    }

    #[cfg(test)]
    pub(super) fn send(&mut self, id: i32, pose: Pose, queue: &mut PlayQueue) -> bool {
        let previous = self.sent.get(&id).filter(|p| !p.deferred).map(|p| p.pose);
        let mut pool = FramePool::default();
        match Update::new(id, pose).enqueue(previous, queue.len(), queue, &mut pool) {
            Delivery::Full => return false,
            Delivery::Unchanged => {}
            Delivery::Sent => {
                self.sent.insert(id, pose.into());
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{multiplayer_packets::decode_clientbound, tests::decode_all_outbound};
    use super::*;

    const START: Pose = Pose {
        position: [-42.03125, 62.0, 5.5],
        yaw: 0.0,
        pitch: 0.0,
        head_yaw: 0.0,
        on_ground: true,
    };

    fn packets(queue: &mut PlayQueue) -> Result<Vec<Packet>, String> {
        decode_all_outbound(queue)?
            .into_iter()
            .map(|(id, payload)| decode_clientbound(id, &payload).map_err(|e| format!("{e:?}")))
            .collect()
    }

    #[test]
    fn shared_motion_respects_missed_packets_and_separate_baselines() -> Result<(), String> {
        let mut first = Tracker::default();
        first.sent.insert(1, START.into());
        let mut second = first.clone();
        let mut delayed = first.clone();
        let mut pool = FramePool::default();
        let mut pose = START;
        pose.position[2] += 0.25;
        let mut tick = TickMotion::new(&BTreeMap::from([(1, pose)]));
        let mut a = PlayQueue::default();
        let mut b = PlayQueue::default();
        first.sync_tick(&mut tick, &mut a, &mut pool, |_| true);
        second.sync_tick(&mut tick, &mut b, &mut pool, |_| true);
        assert_eq!(a, b);
        a.resize(MOVEMENT_LIMIT, Vec::new());
        delayed.sync_tick(&mut tick, &mut a, &mut pool, |_| true);
        assert_eq!(delayed.sent[&1].pose, START);
        pose.position[2] += 0.25;
        let mut tick = TickMotion::new(&BTreeMap::from([(1, pose)]));
        for (tracker, expected) in [
            (&mut first, 1024),
            (&mut delayed, 2048),
            (&mut second, 1024),
        ] {
            a.clear();
            tracker.sync_tick(&mut tick, &mut a, &mut pool, |_| true);
            assert!(matches!(
                packets(&mut a)?.as_slice(),
                [Packet::MoveEntityPos { delta: [0, 0, dz], .. }] if *dz == expected
            ));
        }
        Ok(())
    }

    #[test]
    fn sparse_views_resume_in_order_with_gaps_on_both_sides() -> Result<(), String> {
        let mut tracker = Tracker {
            next: 6,
            ..Tracker::default()
        };
        for id in [1, 4, 5, 8, 13] {
            tracker.sent.insert(id, START.into());
        }
        let mut pose = START;
        pose.position[0] += 0.5;
        let live = BTreeMap::from([2, 4, 6, 8, 11, 13, 19].map(|id| (id, pose)));
        let mut queue = PlayQueue::default();
        tracker.sync_tick(
            &mut TickMotion::new(&live),
            &mut queue,
            &mut FramePool::default(),
            |_| true,
        );
        let ids: Vec<_> = packets(&mut queue)?
            .into_iter()
            .filter_map(|packet| match packet {
                Packet::MoveEntityPos { entity_id, .. } => Some(entity_id),
                _ => None,
            })
            .collect();
        assert_eq!(ids, [8, 13, 4]);
        assert_eq!(tracker.next, 0);
        Ok(())
    }

    #[test]
    fn long_walk_does_not_drift_or_resend_unchanged_angles() -> Result<(), String> {
        let mut tracker = Tracker::default();
        let mut queue = PlayQueue::default();
        tracker.sent.insert(7, START.into());
        let mut client_x = START.position[0];
        let mut pose = START;
        for tick in 1..=1200 {
            pose.position[0] = START.position[0] + f64::from(tick) * 0.113;
            assert!(tracker.send(7, pose, &mut queue));
            let updates = packets(&mut queue)?;
            let [
                Packet::MoveEntityPos {
                    entity_id: 7,
                    delta: [dx, 0, 0],
                    on_ground: true,
                },
            ] = updates.as_slice()
            else {
                return Err(format!("unexpected movement at tick {tick}"));
            };
            client_x += f64::from(*dx) / 4096.0;
            assert!((client_x - pose.position[0]).abs() <= 0.5 / 4096.0);
        }
        pose.head_yaw = 45.0;
        tracker.send(7, pose, &mut queue);
        assert!(matches!(
            packets(&mut queue)?.as_slice(),
            [Packet::RotateHead { .. }]
        ));
        pose.yaw = 90.0;
        tracker.send(7, pose, &mut queue);
        assert!(matches!(
            packets(&mut queue)?.as_slice(),
            [Packet::MoveEntityRot { .. }]
        ));
        pose.on_ground = false;
        tracker.send(7, pose, &mut queue);
        assert!(matches!(
            packets(&mut queue)?.as_slice(),
            [Packet::MoveEntityPos {
                delta: [0, 0, 0],
                on_ground: false,
                ..
            }]
        ));
        tracker.send(7, pose, &mut queue);
        assert!(queue.is_empty());
        Ok(())
    }

    #[test]
    fn teleport_resets_the_baseline_and_removal_forgets_it() -> Result<(), String> {
        let mut tracker = Tracker::default();
        let mut queue = PlayQueue::default();
        tracker.sent.insert(7, START.into());
        let mut pose = START;
        pose.position[0] += 8.0;
        tracker.send(7, pose, &mut queue);
        assert!(matches!(
            packets(&mut queue)?.as_slice(),
            [Packet::EntityPositionSync { .. }]
        ));
        pose.position[0] -= 0.25;
        pose.pitch = 45.0;
        tracker.send(7, pose, &mut queue);
        assert!(matches!(
            packets(&mut queue)?.as_slice(),
            [Packet::MoveEntityPosRot {
                delta: [-1024, 0, 0],
                ..
            }]
        ));
        tracker.sync(&BTreeMap::<_, Pose>::new(), &mut queue, |_| true);
        assert!(tracker.sent.is_empty());
        Ok(())
    }

    #[test]
    fn only_visible_mobs_stream_motion_and_reentry_resyncs() -> Result<(), String> {
        let mut nearby = Tracker::default();
        let mut live = BTreeMap::new();
        for id in 1..=512 {
            let mut pose = START;
            pose.position[0] = if id <= 16 { 8.0 } else { 96.0 };
            nearby.sent.insert(id, pose.into());
            pose.position[0] += 0.125;
            live.insert(id, pose);
        }
        let mut all = nearby.clone();
        let mut full = PlayQueue::default();
        let mut queue = PlayQueue::default();
        all.sync(&live, &mut full, |_| true);
        nearby.sync(&live, &mut queue, |p| p[0] < 64.0);
        let bytes = |frames: &PlayQueue| frames.iter().map(<[u8]>::len).sum::<usize>();
        eprintln!(
            "512 moving mobs, all visible vs 16 visible: {} vs {} bytes",
            bytes(&full),
            bytes(&queue)
        );
        assert_eq!(full.len(), 512);
        assert!(full.iter().count() < 8);
        assert!(
            full.iter()
                .all(|g| g.len() <= super::super::frame_pool::SEGMENT)
        );
        assert_eq!(packets(&mut full)?.len(), 512);
        assert_eq!(queue.len(), 16);
        assert!(packets(&mut queue)?.iter().all(|p| matches!(
            p,
            Packet::MoveEntityPos {
                entity_id: 1..=16,
                delta: [512, 0, 0],
                ..
            }
        )));
        // One mob approaches, another leaves. The remaining 495 stay out
        // of view. The viewer must not see a stale animal at the old spot.
        live.get_mut(&17).ok_or("missing animal")?.position[0] = 63.875;
        live.get_mut(&1).ok_or("missing animal")?.position[0] = 96.0;
        nearby.sync(&live, &mut queue, |p| p[0] < 64.0);
        let moved = packets(&mut queue)?;
        assert!(matches!(
            moved.as_slice(),
            [
                Packet::EntityPositionSync { entity_id: 1, .. },
                Packet::EntityPositionSync { entity_id: 17, .. },
                Packet::RotateHead { entity_id: 17, .. },
            ]
        ));
        // The viewer approaches a mob that moved less than a block while
        // its terrain was missing. A full queue must not lose the resync.
        live.retain(|id, _| *id == 18);
        queue.resize(MOVEMENT_LIMIT, Vec::new());
        nearby.sync(&live, &mut queue, |_| true);
        queue.clear();
        nearby.sync(&live, &mut queue, |_| true);
        assert!(matches!(
            packets(&mut queue)?.as_slice(),
            [
                Packet::EntityPositionSync {
                    entity_id: 18,
                    position: [96.125, ..],
                    ..
                },
                Packet::RotateHead { entity_id: 18, .. },
            ]
        ));
        nearby.sync(&live, &mut queue, |_| true);
        assert!(queue.is_empty());
        Ok(())
    }

    #[test]
    fn crowded_queue_resumes_at_first_skipped_mob() -> Result<(), String> {
        let mut tracker = Tracker::default();
        let mut queue = PlayQueue::default();
        let mut live = BTreeMap::new();
        for id in 1..=512 {
            tracker.sent.insert(id, START.into());
            live.insert(
                id,
                Pose {
                    position: [START.position[0] + 0.125, 62.0, 5.5],
                    head_yaw: 90.0,
                    ..START
                },
            );
        }
        tracker.sync(&live, &mut queue, |_| true);
        assert_eq!(queue.len(), MOVEMENT_LIMIT);
        queue.clear();
        for p in live.values_mut() {
            p.position[0] += 0.125;
            p.head_yaw = 180.0;
        }
        tracker.sync(&live, &mut queue, |_| true);
        assert_eq!(queue.len(), MOVEMENT_LIMIT);
        let updates = packets(&mut queue)?;
        assert!(matches!(
            updates.last(),
            Some(Packet::RotateHead { entity_id: 512, .. })
        ));
        assert!(matches!(
            updates[updates.len() - 2],
            Packet::MoveEntityPos {
                entity_id: 512,
                delta: [1024, 0, 0],
                ..
            }
        ));
        Ok(())
    }
}
