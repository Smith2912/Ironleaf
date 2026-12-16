//! Movement baselines belong to the receiving connection. A busy client may
//! miss an update that another client has already queued.
use super::{
    BTreeMap, ClientboundMultiplayer as Packet, MAX_OUTBOUND_QUEUE_FRAMES, RuntimeEntitySnapshot,
    VecDeque, encode_multiplayer_frame, multiplayer_packets::pack_degrees,
};

const MOVEMENT_LIMIT: usize = MAX_OUTBOUND_QUEUE_FRAMES / 2;

#[derive(Clone, Copy, Debug)]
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

    pub fn sync<T: Copy + Into<Pose>>(
        &mut self,
        live: &BTreeMap<i32, T>,
        queue: &mut VecDeque<Vec<u8>>,
        visible: impl Fn([f64; 3]) -> bool,
    ) {
        self.sent.retain(|id, _| live.contains_key(id));
        // Resume at the first skipped entity so a crowd cannot permanently
        // starve later IDs. Preserve headroom for critical gameplay frames.
        for (&id, &entity) in live.range(self.next..).chain(live.range(..self.next)) {
            // All recipients share this dimension index. A missing baseline
            // means this reader has not received the spawn yet.
            if !self.sent.contains_key(&id) {
                continue;
            }
            let pose = entity.into();
            // Keep the client's last position until it or the current
            // position is in view. A return must not replay seconds of
            // skipped movement as a single relative walking step.
            if !visible(pose.position)
                && let Some(last) = self.sent.get_mut(&id)
                && !visible(last.pose.position)
            {
                last.deferred |= last.pose.position != pose.position;
                continue;
            }
            if !self.send(id, pose, queue) {
                self.next = id;
                return;
            }
        }
        self.next = 0;
    }

    pub fn send(&mut self, entity_id: i32, pose: Pose, queue: &mut VecDeque<Vec<u8>>) -> bool {
        let prev = self
            .sent
            .get(&entity_id)
            .filter(|p| !p.deferred)
            .map(|p| p.pose);
        let body = pose.body(entity_id, prev);
        let head = prev
            .is_none_or(|p| pack_degrees(p.head_yaw) != pack_degrees(pose.head_yaw))
            .then_some(Packet::RotateHead {
                entity_id,
                head_yaw: pose.head_yaw,
            });
        if body.is_none() && head.is_none() {
            return true;
        }
        if queue.len() + usize::from(body.is_some()) + usize::from(head.is_some()) > MOVEMENT_LIMIT
        {
            return false;
        }
        let encode = |p: Packet| encode_multiplayer_frame(&p);
        if let (Ok(body), Ok(head)) = (body.map(encode).transpose(), head.map(encode).transpose()) {
            queue.extend(body);
            queue.extend(head);
            self.sent.insert(entity_id, pose.into());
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

    fn packets(queue: &mut VecDeque<Vec<u8>>) -> Result<Vec<Packet>, String> {
        decode_all_outbound(queue)?
            .into_iter()
            .map(|(id, payload)| decode_clientbound(id, &payload).map_err(|e| format!("{e:?}")))
            .collect()
    }

    #[test]
    fn long_walk_does_not_drift_or_resend_unchanged_angles() -> Result<(), String> {
        let mut tracker = Tracker::default();
        let mut queue = VecDeque::new();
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
        let mut queue = VecDeque::new();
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
        let mut full = VecDeque::new();
        let mut queue = VecDeque::new();
        all.sync(&live, &mut full, |_| true);
        nearby.sync(&live, &mut queue, |p| p[0] < 64.0);
        let bytes = |frames: &VecDeque<Vec<u8>>| frames.iter().map(Vec::len).sum::<usize>();
        eprintln!(
            "512 moving mobs, all visible vs 16 visible: {} vs {} bytes",
            bytes(&full),
            bytes(&queue)
        );
        assert_eq!(full.len(), 512);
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
        let mut queue = VecDeque::new();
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
