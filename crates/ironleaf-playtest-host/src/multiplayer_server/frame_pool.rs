//! Preserve whole wire frames when grouping a tick's player updates.
//! The queue counts packets and bytes independently of its write segments.
use super::{
    BTreeMap, ChunkPos, ClientboundMultiplayer, MAX_OUTBOUND_QUEUE_FRAMES, PlayerSessionState,
    VanillaDimensionId, VecDeque, encode_delta_coordinate, encode_multiplayer_frame, visibility,
};

use std::sync::Arc;

pub(super) const SEGMENT: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Batch {
    Owned(Vec<u8>),
    Chunk(Arc<[u8]>),
}

impl std::ops::Deref for Batch {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Owned(bytes) => bytes,
            Self::Chunk(bytes) => bytes,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Group {
    bytes: Batch,
    frames: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlayQueue {
    groups: VecDeque<Group>,
    frames: usize,
    bytes: usize,
    overflow: Option<usize>,
    reserved: usize,
    #[cfg(test)]
    roster: usize,
}

impl PlayQueue {
    pub(super) fn len(&self) -> usize {
        self.frames
    }

    pub(super) fn is_empty(&self) -> bool {
        self.frames == 0
    }

    pub(super) fn bytes(&self) -> usize {
        self.bytes
    }

    pub(super) fn overflow(&self) -> Option<usize> {
        self.overflow
    }

    // Leave room for each other player's body, head and swing, plus
    // time, health and other control frames. This only defers optional
    // updates. Mandatory groups still use the original hard limit.
    pub(super) fn reserve_players(&mut self, population: usize) {
        self.reserved = population
            .saturating_sub(1)
            .saturating_mul(3)
            .saturating_add(64);
    }

    pub(super) fn optional_limit(&self, ceiling: usize) -> usize {
        ceiling.min(MAX_OUTBOUND_QUEUE_FRAMES.saturating_sub(self.reserved))
    }

    // A partial login or tick write can leave less space than the next
    // broadcast needs. Give this socket a bounded retry before adding work.
    #[cfg(any(test, feature = "railway-playtest"))]
    pub(super) fn needs_drain(&self) -> bool {
        self.frames > self.optional_limit(MAX_OUTBOUND_QUEUE_FRAMES)
    }

    fn push(&mut self, bytes: Vec<u8>, frames: usize) {
        self.enqueue(Batch::Owned(bytes), frames);
    }

    // Each recipient accounts for the entire frame even though the
    // immutable payload can outlive its cache entry without a copy.
    pub(super) fn push_chunk(&mut self, bytes: Arc<[u8]>) {
        self.enqueue(Batch::Chunk(bytes), 1);
    }

    fn enqueue(&mut self, bytes: Batch, frames: usize) {
        let limit = MAX_OUTBOUND_QUEUE_FRAMES;
        #[cfg(test)]
        let limit = limit + self.roster;
        // Never deliver later deltas after a missing update. The socket
        // owner closes this session if a mandatory group does not fit.
        if self.overflow.is_some() || frames == 0 {
            return;
        }
        if self.frames + frames > limit {
            self.overflow = Some(self.frames + frames);
            return;
        }
        self.bytes += bytes.len();
        self.frames += frames;
        self.groups.push_back(Group { bytes, frames });
    }

    // Only extend a group created in this motion pass. Never append to
    // a login prefix, a control response or a previous tick's delta.
    pub(super) fn push_motion(&mut self, start: usize, bytes: &[u8], pool: &mut FramePool) {
        if self.frames > start
            && self.frames < MAX_OUTBOUND_QUEUE_FRAMES
            && self.overflow.is_none()
            && let Some(tail) = self.groups.back_mut()
            && let Batch::Owned(buffer) = &mut tail.bytes
            && buffer.len() + bytes.len() <= SEGMENT
        {
            buffer.extend_from_slice(bytes);
            tail.frames += 1;
            self.frames += 1;
            self.bytes += bytes.len();
        } else {
            self.push_back(pool.copy(bytes));
        }
    }

    pub(super) fn push_back(&mut self, bytes: Vec<u8>) {
        self.push(bytes, 1);
    }

    pub(super) fn extend(&mut self, frames: impl IntoIterator<Item = Vec<u8>>) {
        for frame in frames {
            self.push_back(frame);
        }
    }

    pub(super) fn pop_group(&mut self) -> Option<(Batch, usize)> {
        let group = self.groups.pop_front()?;
        self.frames -= group.frames;
        self.bytes -= group.bytes.len();
        #[cfg(test)]
        {
            self.roster = self.roster.saturating_sub(group.frames);
        }
        Some((group.bytes, group.frames))
    }

    pub(super) fn front(&self) -> Option<&[u8]> {
        self.groups.front().map(|group| &group.bytes[..])
    }
}

#[cfg(test)]
impl PlayQueue {
    // Extra room solely for the one-time roster in the synthetic load
    // test above 64 players. Retire each prefix frame as it leaves.
    pub(super) fn for_stress_join() -> Self {
        Self {
            roster: 8 * 250,
            ..Self::default()
        }
    }

    pub(super) fn finish_stress_join(&mut self) {
        self.roster = self.frames;
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &[u8]> {
        self.groups.iter().map(|group| &group.bytes[..])
    }

    pub(super) fn clear(&mut self) {
        assert_eq!(self.overflow, None);
        self.groups.clear();
        self.frames = 0;
        self.bytes = 0;
        self.roster = 0;
    }

    pub(super) fn resize(&mut self, size: usize, frame: Vec<u8>) {
        assert!(self.frames <= size && size <= MAX_OUTBOUND_QUEUE_FRAMES);
        self.extend(std::iter::repeat_n(frame, size - self.frames));
    }
}

#[derive(Default)]
struct MotionGroup {
    bytes: Vec<u8>,
    frames: usize,
    // Ascending entity ID, start offset and number of frames for that ID.
    sources: Vec<(i32, usize, usize)>,
}

#[derive(Default)]
pub(super) struct PlayerMoves(Vec<MotionGroup>);

impl PlayerMoves {
    // One contiguous update per source, in ascending entity order.
    fn append(&mut self, id: i32, frames: &[Option<Vec<u8>>], swing: Option<&Vec<u8>>) {
        let packets = frames.iter().flatten().chain(swing);
        let size = packets.clone().map(Vec::len).sum::<usize>();
        if size == 0 {
            return;
        }
        if self.0.last().is_none_or(|g| g.bytes.len() + size > SEGMENT) {
            self.0.push(MotionGroup::default());
        }
        let Some(group) = self.0.last_mut() else {
            return;
        };
        let count = packets.clone().count();
        group.sources.push((id, group.bytes.len(), count));
        group.frames += count;
        for frame in packets {
            group.bytes.extend_from_slice(frame);
        }
    }

    pub(super) fn enqueue(&self, viewer: i32, queue: &mut PlayQueue) {
        for group in &self.0 {
            let Ok(i) = group.sources.binary_search_by_key(&viewer, |s| s.0) else {
                queue.push(group.bytes.clone(), group.frames);
                continue;
            };
            let (_, start, skip) = group.sources[i];
            if group.frames > skip {
                let end = group.sources.get(i + 1).map_or(group.bytes.len(), |s| s.1);
                let mut bytes = Vec::with_capacity(group.bytes.len() - (end - start));
                bytes.extend_from_slice(&group.bytes[..start]);
                bytes.extend_from_slice(&group.bytes[end..]);
                queue.push(bytes, group.frames - skip);
            }
        }
    }
}

// Keep one chunk of overlap outside the largest terrain window.
pub(super) fn near(a: ChunkPos, b: ChunkPos, radius: i32) -> bool {
    let limit = radius.max(0) as u32 + 1;
    a.x.abs_diff(b.x).max(a.z.abs_diff(b.z)) <= limit
}

type View = (VanillaDimensionId, ChunkPos, ChunkPos);
type Players = BTreeMap<i32, PlayerSessionState>;

fn view(player: &PlayerSessionState) -> View {
    (
        player.dimension,
        visibility::chunk(player.last_broadcast_pos),
        player.current_chunk(),
    )
}

#[derive(Default)]
pub(super) struct MotionGroups(BTreeMap<View, PlayerMoves>);

impl MotionGroups {
    pub(super) fn deliver(self, players: &mut Players) {
        for (&id, player) in players {
            if let Some(moves) = self.0.get(&view(player)) {
                moves.enqueue(id, &mut player.outbound);
            }
            if player.dirty_motion && !player.dead {
                player.last_broadcast_pos = player.position;
            }
            player.dirty_motion = false;
            player.pending_swing = None;
        }
    }
}

// All viewers with the same transition share one ordered packet stream.
// A source crossing a chunk resets even remote replicas so a stale position
// can never appear in a later view. A viewer entering range also needs an
// absolute baseline for stationary sources whose earlier deltas it missed.
pub(super) fn motion_groups(players: &Players, radius: i32) -> MotionGroups {
    let mut groups = MotionGroups::default();
    if !players
        .values()
        .any(|p| !p.dead && (p.dirty_motion || p.pending_swing.is_some()))
    {
        return groups;
    }
    let mut changed = false;
    for player in players.values() {
        let key = view(player);
        changed |= key.1 != key.2;
        groups.0.entry(key).or_default();
    }
    for player in players.values() {
        let dirty = player.dirty_motion;
        let swing = player
            .pending_swing
            .as_ref()
            .filter(|(dim, _)| *dim == player.dimension)
            .map(|(_, bytes)| bytes);
        if player.dead || (!dirty && !changed && swing.is_none()) {
            continue;
        }
        let (dim, old, current) = view(player);
        let crossed = dirty && old != current;
        let dx = player.position[0] - player.last_broadcast_pos[0];
        let dy = player.position[1] - player.last_broadcast_pos[1];
        let dz = player.position[2] - player.last_broadcast_pos[2];
        let movement = if dirty
            && !crossed
            && let (Some(qx), Some(qy), Some(qz)) = (
                encode_delta_coordinate(dx),
                encode_delta_coordinate(dy),
                encode_delta_coordinate(dz),
            ) {
            encode_multiplayer_frame(&ClientboundMultiplayer::MoveEntityPosRot {
                entity_id: player.entity_id,
                delta: [qx, qy, qz],
                yaw: player.yaw,
                pitch: player.pitch,
                on_ground: player.grounded,
            })
            .ok()
        } else {
            None
        };
        let absolute = || {
            encode_multiplayer_frame(&ClientboundMultiplayer::EntityPositionSync {
                entity_id: player.entity_id,
                position: player.position,
                yaw: player.yaw,
                pitch: player.pitch,
                on_ground: player.grounded,
            })
            .ok()
        };
        let head = encode_multiplayer_frame(&ClientboundMultiplayer::RotateHead {
            entity_id: player.entity_id,
            head_yaw: player.yaw,
        })
        .ok();
        let relative = [movement, head.clone()];
        let mut reset = None;
        for (&(dimension, before, after), moves) in &mut groups.0 {
            let nearby = near(current, after, radius);
            if dimension != dim || (!crossed && !nearby) {
                continue;
            }
            let entered = before != after && !near(current, before, radius);
            let frames: &[Option<Vec<u8>>] = if !dirty && !entered {
                &[]
            } else if entered || relative[0].is_none() {
                reset.get_or_insert_with(|| [absolute(), head.clone()])
            } else {
                &relative
            };
            moves.append(player.entity_id, frames, if nearby { swing } else { None });
        }
    }
    groups
}

// Relative motion, head rotation and swing frames fit in 32 bytes.
const SMALL: usize = 32;
// Keep at most 32 KiB of spare payloads. The queue limit is unchanged.
const SPARES: usize = MAX_OUTBOUND_QUEUE_FRAMES;

#[derive(Default, Clone, Debug)]
pub(super) struct FramePool {
    spare: Vec<Vec<u8>>,
}

impl FramePool {
    pub(super) fn copy(&mut self, bytes: &[u8]) -> Vec<u8> {
        if bytes.len() > SMALL {
            return bytes.to_vec();
        }
        let mut frame = self
            .spare
            .pop()
            .unwrap_or_else(|| Vec::with_capacity(SMALL));
        frame.extend_from_slice(bytes);
        frame
    }

    /// Combine whole frames without waiting for more. Pass a larger frame
    /// straight to the socket pump, which retains partial writes.
    pub(super) fn take_wire_batch(&mut self, queue: &mut PlayQueue) -> Option<Batch> {
        let (first, _) = queue.pop_group()?;
        let Batch::Owned(mut batch) = first else {
            return Some(first);
        };
        // A busy movement batch would otherwise grow from 32 to 4096
        // bytes over seven reallocations. Keep the single-frame path free.
        if batch.capacity() == SMALL && queue.len() >= 8 {
            let extra = queue.len().min(SEGMENT / SMALL - 1) * SMALL;
            batch.reserve_exact(extra);
        }
        while let Some(next) = queue.front() {
            if batch.len() + next.len() > SEGMENT {
                break;
            }
            let (frame, _) = queue.pop_group()?;
            batch.extend_from_slice(&frame);
            if let Batch::Owned(mut frame) = frame
                && frame.capacity() == SMALL
                && self.spare.len() < SPARES
            {
                frame.clear();
                self.spare.push(frame);
            }
        }
        Some(Batch::Owned(batch))
    }

    #[cfg(test)]
    pub(super) fn take_batch(&mut self, queue: &mut PlayQueue) -> Option<Vec<u8>> {
        self.take_wire_batch(queue).map(|batch| match batch {
            Batch::Owned(bytes) => bytes,
            Batch::Chunk(bytes) => bytes.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_motion_resumes_with_an_absolute_position() -> Result<(), String> {
        use super::super::{MultiplayerWorld, YardPolicy, tests::test_config};
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 2)?;
        let a = world.admit_player([1; 16], "Alice".into(), Vec::new())?;
        let b = world.admit_player([2; 16], "Bob".into(), Vec::new())?;
        for (&id, p) in &mut world.players {
            p.outbound.clear();
            p.position = [if id == a { 0.5 } else { 64.0 }, 80., 0.5];
            p.last_broadcast_pos = p.position;
        }
        let move_x = |players: &mut Players, id, x| -> Result<(), String> {
            let p = players.get_mut(&id).ok_or("missing peer")?;
            p.position[0] = x;
            p.dirty_motion = true;
            motion_groups(players, 2).deliver(players);
            Ok(())
        };
        move_x(&mut world.players, a, 1.)?;
        world.handle_pvp_swing(a);
        motion_groups(&world.players, 2).deliver(&mut world.players);
        assert!(world.players[&b].outbound.is_empty());
        // The observer enters the overlap. Alice did not move this tick.
        move_x(&mut world.players, b, 63.75)?;
        let alice = &world.players[&a];
        let absolute = encode_multiplayer_frame(&ClientboundMultiplayer::EntityPositionSync {
            entity_id: a,
            position: alice.position,
            yaw: alice.yaw,
            pitch: alice.pitch,
            on_ground: alice.grounded,
        })?;
        let queue = &mut world.players.get_mut(&b).ok_or("missing Bob")?.outbound;
        assert_eq!(queue.len(), 2);
        assert!(queue.front().is_some_and(|f| f.starts_with(&absolute)));
        queue.clear();
        world.handle_pvp_swing(a);
        move_x(&mut world.players, a, 1.25)?;
        assert_eq!(world.players[&b].outbound.len(), 3);
        move_x(&mut world.players, a, -0.25)?;
        assert_eq!(world.players[&b].outbound.len(), 5);
        move_x(&mut world.players, a, -0.5)?;
        assert_eq!(world.players[&b].outbound.len(), 5);
        Ok(())
    }

    #[test]
    fn swing_bursts_keep_one_visual_per_tick() -> Result<(), String> {
        use super::super::{MultiplayerWorld, YardPolicy, tests::test_config};
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 2)?;
        let a = world.admit_player([1; 16], "Alice".into(), Vec::new())?;
        let b = world.admit_player([2; 16], "Bob".into(), Vec::new())?;
        for p in world.players.values_mut() {
            p.outbound.clear();
        }
        for tick in 1..=2 {
            for _ in 0..128 {
                world.handle_pvp_swing(a);
            }
            motion_groups(&world.players, 2).deliver(&mut world.players);
            assert_eq!(world.players[&b].outbound.len(), tick);
            assert!(world.players[&a].outbound.is_empty());
        }
        motion_groups(&world.players, 2).deliver(&mut world.players);
        assert_eq!(world.players[&b].outbound.len(), 2);
        let mut group = PlayerMoves::default();
        let swing = vec![3; 9];
        for id in 1..=250 {
            group.append(id, &[Some(vec![1; 17]), Some(vec![2; 6])], Some(&swing));
        }
        let mut q = PlayQueue::default();
        q.reserve_players(64);
        assert_eq!(q.optional_limit(512), 512);
        q.reserve_players(250);
        assert_eq!(q.optional_limit(512), 213);
        q.resize(q.optional_limit(512), vec![0]);
        assert!(!q.needs_drain());
        q.push_back(vec![0]);
        assert!(q.needs_drain());
        q.resize(q.optional_limit(512) + 64, vec![0]);
        group.enqueue(125, &mut q);
        assert_eq!(q.len(), MAX_OUTBOUND_QUEUE_FRAMES);
        assert_eq!(q.overflow(), None);
        Ok(())
    }

    #[test]
    fn reuses_only_completed_small_frames_and_bounds_retention() {
        let mut pool = FramePool::default();
        let mut queue = PlayQueue::default();
        let reusable = pool.copy(&[9; 31]);
        let allocation = reusable.as_ptr();
        queue.extend([vec![7], reusable]);
        let batch = pool.take_batch(&mut queue);
        assert_eq!(pool.spare.len(), 1);
        let shorter = pool.copy(&[5; 6]);
        assert_eq!(allocation, shorter.as_ptr());
        assert_eq!(shorter, [5; 6]);
        assert_eq!(batch, Some([&[7][..], &[9; 31]].concat()));
        for _ in 0..2 {
            queue.push_back(vec![2; SMALL + 1]);
            queue.extend((1..SPARES).map(|_| {
                let mut bytes = Vec::with_capacity(SMALL);
                bytes.push(1);
                bytes
            }));
            let sent = pool.take_batch(&mut queue).map(|v| v.len());
            assert_eq!(sent, Some(SPARES + SMALL));
        }
        assert_eq!(pool.spare.len(), SPARES);
        for spare in &pool.spare {
            assert!(spare.is_empty() && spare.capacity() == SMALL);
        }
        assert!(queue.is_empty());
    }

    #[test]
    fn ordered_player_groups_keep_exact_bytes_and_logical_pressure() -> Result<(), &'static str> {
        let mut movements = PlayerMoves::default();
        let mut reference = Vec::new();
        for id in 1..=250 {
            let frames = [
                Some(vec![id as u8; 30]),
                (id % 3 != 0).then_some(vec![id as u8; 5]),
            ];
            movements.append(id, &frames, None);
            reference.push((id, frames));
        }
        // Include the first and last source, a stationary observer,
        // and every group boundary. No recipient sees its own packets.
        for viewer in 1..=251 {
            let mut queue = PlayQueue::default();
            queue.push_back(vec![12]);
            movements.enqueue(viewer, &mut queue);
            queue.push_back(vec![34; SEGMENT + 1]);
            let mut bytes = vec![12];
            let mut count = 2;
            for (source, frames) in &reference {
                if *source != viewer {
                    for frame in frames.iter().flatten() {
                        bytes.extend_from_slice(frame);
                        count += 1;
                    }
                }
            }
            assert_eq!(queue.len(), count);
            assert_eq!(queue.bytes(), bytes.len() + SEGMENT + 1);
            assert_eq!(queue.overflow(), None);
            let mut pool = FramePool::default();
            let mut received = Vec::new();
            while queue.len() > 1 {
                let data = pool.take_batch(&mut queue).ok_or("missing group")?;
                assert!(data.len() <= SEGMENT);
                received.extend(data);
            }
            assert_eq!(received, bytes);
            assert_eq!(pool.take_batch(&mut queue), Some(vec![34; SEGMENT + 1]));
            assert!(queue.is_empty());
            assert_eq!(queue.bytes(), 0);
        }
        Ok(())
    }

    #[test]
    fn batched_deltas_round_trip_through_the_wire_decoder() -> Result<(), String> {
        use super::super::{
            ClientboundMultiplayer as Packet, encode_multiplayer_frame, tests::decode_all_outbound,
        };
        let mut moves = PlayerMoves::default();
        let mut singles = PlayQueue::default();
        for id in 1..=250 {
            let body = encode_multiplayer_frame(&Packet::MoveEntityPosRot {
                entity_id: id,
                delta: [id as i16, 0, -1],
                yaw: 80.,
                pitch: 10.,
                on_ground: true,
            })?;
            let head = encode_multiplayer_frame(&Packet::RotateHead {
                entity_id: id,
                head_yaw: 80.,
            })?;
            if id != 128 {
                singles.extend([body.clone(), head.clone()]);
            }
            moves.append(id, &[Some(body), Some(head)], None);
        }
        let mut grouped = PlayQueue::default();
        moves.enqueue(128, &mut grouped);
        assert!(grouped.groups.len() < 4);
        assert_eq!(grouped.len(), 498);
        assert_eq!(grouped.bytes(), singles.bytes());
        assert_eq!(
            decode_all_outbound(&mut grouped)?,
            decode_all_outbound(&mut singles)?
        );
        Ok(())
    }

    #[test]
    fn a_full_queue_never_accepts_part_of_a_group_or_later_deltas() {
        let mut moves = PlayerMoves::default();
        moves.append(1, &[Some(vec![1]), Some(vec![2])], None);
        moves.append(2, &[None, Some(vec![3])], None);
        let mut queue = PlayQueue::default();
        queue.resize(MAX_OUTBOUND_QUEUE_FRAMES - 2, vec![0]);
        let mut exact = queue.clone();
        moves.enqueue(2, &mut exact);
        assert_eq!(exact.len(), MAX_OUTBOUND_QUEUE_FRAMES);
        assert_eq!(exact.overflow(), None);
        moves.enqueue(3, &mut queue);
        assert_eq!(queue.len(), MAX_OUTBOUND_QUEUE_FRAMES - 2);
        assert_eq!(queue.overflow(), Some(MAX_OUTBOUND_QUEUE_FRAMES + 1));
        let mut pool = FramePool::default();
        let drained = pool.take_batch(&mut queue);
        assert_eq!(drained, Some(vec![0; MAX_OUTBOUND_QUEUE_FRAMES - 2]));
        queue.push_back(vec![4]);
        assert!(queue.is_empty());
        assert_eq!(queue.bytes(), 0);
    }

    #[test]
    fn shared_chunk_keeps_order_and_independent_offsets() -> Result<(), &'static str> {
        let chunk: Arc<[u8]> = vec![7; SEGMENT + 17].into();
        let mut queue = PlayQueue::default();
        queue.push_back(vec![1]);
        queue.push_chunk(Arc::clone(&chunk));
        queue.push_back(vec![2]);
        let mut second = queue.clone();
        drop(chunk);
        let mut pool = FramePool::default();
        for q in [&mut queue, &mut second] {
            assert_eq!(q.bytes(), SEGMENT + 19);
            assert_eq!(pool.take_batch(q), Some(vec![1]));
        }
        let a = pool.take_wire_batch(&mut queue).ok_or("first chunk")?;
        let b = pool.take_wire_batch(&mut second).ok_or("second chunk")?;
        assert_eq!(a.as_ptr(), b.as_ptr());
        assert_eq!(&a[SEGMENT..], &[7; 17]);
        drop(a);
        assert_eq!(b.len(), SEGMENT + 17);
        for q in [&mut queue, &mut second] {
            assert_eq!((q.len(), q.bytes()), (1, 1));
            assert_eq!(pool.take_batch(q), Some(vec![2]));
        }
        Ok(())
    }

    #[test]
    fn initial_stress_roster_never_lends_space_to_later_frames() {
        let mut queue = PlayQueue::for_stress_join();
        let roster = MAX_OUTBOUND_QUEUE_FRAMES + 30;
        queue.extend((0..roster).map(|_| vec![0]));
        queue.finish_stress_join();
        queue.extend((0..MAX_OUTBOUND_QUEUE_FRAMES).map(|_| vec![1]));
        for _ in 0..roster {
            assert_eq!(queue.pop_group(), Some((Batch::Owned(vec![0]), 1)));
        }
        assert_eq!(queue.len(), MAX_OUTBOUND_QUEUE_FRAMES);
        assert_eq!(queue.overflow(), None);
        queue.push_back(vec![5]);
        assert_eq!(queue.overflow(), Some(MAX_OUTBOUND_QUEUE_FRAMES + 1));
    }
}
