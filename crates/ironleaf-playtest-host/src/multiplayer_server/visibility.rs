//! Per-connection delivery of non-player entities. An entry denotes a
//! complete spawn already in this connection's ordered output stream.
//! The runtime remains authoritative while a slow connection catches up.
use super::*;
use ironleaf_integration::world_runtime::WorldRuntime;
use ironleaf_sim::entities::EntityInstance;

type Presence = (i32, [u8; 16], ChunkPos);

// One read-only entity index and one packet cache per dimension per
// tick. The references prevent reusing wire bytes after a world mutation.
pub(super) struct Live<'a> {
    entities: BTreeMap<i32, &'a EntityInstance>,
    presence: Vec<Presence>,
    squares: BTreeMap<(ChunkPos, u32), Vec<Presence>>,
    motion: movement::TickMotion,
    has_riders: bool,
}

pub(super) fn live(rt: &WorldRuntime, dim: VanillaDimensionId) -> Live<'_> {
    let entities: BTreeMap<_, _> = rt
        .dim_runtime(dim)
        .entities
        .entities()
        .iter()
        .filter(|e| !e.removed && e.type_id != EntityTypeId::PLAYER)
        .map(|e| (e.id, e))
        .collect();
    let motion = movement::TickMotion::new(&entities);
    let has_riders = entities.values().any(|e| !e.passenger_ids.is_empty());
    let presence = entities
        .iter()
        .map(|(&id, e)| (id, e.uuid, chunk(e.pos)))
        .collect();
    Live {
        entities,
        presence,
        squares: BTreeMap::new(),
        motion,
        has_riders,
    }
}

impl From<&EntityInstance> for movement::Pose {
    fn from(e: &EntityInstance) -> Self {
        Self {
            position: e.pos,
            yaw: e.yaw,
            pitch: e.pitch,
            head_yaw: e.head_yaw,
            on_ground: e.on_ground,
        }
    }
}

const OPTIONAL_FRAME_LIMIT: usize = MAX_OUTBOUND_QUEUE_FRAMES / 2;
// Leave room for up to 512 movement packets and critical replies.
const OPTIONAL_BYTE_LIMIT: usize = 1024 * 1024;
const MOTION_RESERVE: usize = OPTIONAL_FRAME_LIMIT * 128;

#[derive(Clone, Debug, Default)]
pub(super) struct View {
    // At most the shard's 512 live non-player slots. Retire missing and
    // recycled IDs before admitting any newly visible entity.
    known: BTreeMap<i32, [u8; 16]>,
    // Only the client keeps a dying body. The server frees its slot and
    // awards drops immediately. This map is a subset of known.
    dying: BTreeMap<i32, u64>,
    metadata: BTreeSet<i32>,
    // Death reports arrive after this tick's removal events.
    retired: BTreeSet<i32>,
    links: BTreeMap<i32, Vec<i32>>,
}

impl View {
    // Both lists use ascending wire IDs. Merge them once, retiring
    // replaced UUIDs before any new spawns. An absent dying entity stays
    // visible until its deadline unless another entity reuses that ID.
    fn changes(
        &self,
        live: &[(i32, [u8; 16], ChunkPos)],
        tick: u64,
        visible: impl Fn(ChunkPos) -> bool,
    ) -> (Vec<i32>, Vec<i32>) {
        let mut known = self.known.iter().peekable();
        let mut exits = Vec::new();
        let mut arrivals = Vec::new();
        let expired = |id: &i32| self.dying.get(id).is_none_or(|&until| tick >= until);
        for &(id, uuid, pos) in live {
            while let Some((&old, _)) = known.next_if(|entry| *entry.0 < id) {
                if expired(&old) {
                    exits.push(old);
                }
            }
            let inside = visible(pos);
            if let Some((_, previous)) = known.next_if(|entry| *entry.0 == id) {
                if inside && *previous == uuid && !self.dying(id) {
                    continue;
                }
                exits.push(id);
            }
            if inside {
                arrivals.push(id);
            }
        }
        for (&old, _) in known {
            if expired(&old) {
                exits.push(old);
            }
        }
        (exits, arrivals)
    }

    pub(super) fn ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.known.keys().copied()
    }
    pub(super) fn knows(&self, id: i32) -> bool {
        self.known.contains_key(&id)
    }
    pub(super) fn dying(&self, id: i32) -> bool {
        self.dying.contains_key(&id)
    }
    pub(super) fn just_removed(&self, id: i32) -> bool {
        self.retired.contains(&id)
    }
    pub(super) fn finish_audio(&mut self) {
        self.retired.clear();
    }
}

struct Budget {
    bytes_left: usize,
}

impl Budget {
    fn new(player: &PlayerSessionState) -> Self {
        if player.outbound.len() >= player.outbound.optional_limit(OPTIONAL_FRAME_LIMIT) {
            return Self { bytes_left: 0 };
        }
        let bytes_left = OPTIONAL_BYTE_LIMIT.saturating_sub(player.outbound.bytes());
        Self { bytes_left }
    }

    fn admits(&mut self, p: &PlayerSessionState, frames: usize, bytes: usize) -> bool {
        if p.pending_disconnect
            || p.outbound.len() + frames > p.outbound.optional_limit(OPTIONAL_FRAME_LIMIT)
            || self.bytes_left < bytes
        {
            return false;
        }
        self.bytes_left -= bytes;
        true
    }
}

pub(super) fn chunk([x, _, z]: [f64; 3]) -> ChunkPos {
    ChunkPos {
        x: (x.floor() as i32).div_euclid(16),
        z: (z.floor() as i32).div_euclid(16),
    }
}

// The sent set is stable for most ticks. Cache proof of a complete
// square only until the center changes or the set can be mutated.
#[derive(Clone, Debug, Default)]
pub(crate) struct SentChunks {
    positions: BTreeSet<ChunkPos>,
    checked: Option<(ChunkPos, Option<u32>)>,
}

impl SentChunks {
    fn full_radius(&mut self, center: ChunkPos) -> Option<u32> {
        if let Some((previous, radius)) = self.checked
            && previous == center
        {
            return radius;
        }
        let radius = full_square(&self.positions, center);
        self.checked = Some((center, radius));
        radius
    }
}

impl std::ops::Deref for SentChunks {
    type Target = BTreeSet<ChunkPos>;

    fn deref(&self) -> &Self::Target {
        &self.positions
    }
}

impl std::ops::DerefMut for SentChunks {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.checked = None;
        &mut self.positions
    }
}

// A full square permits two integer differences per membership check.
// Prove both cardinality and containment with the actual sent set. A
// partially drained queue or an old center always has an exact fallback.
fn full_square(sent: &BTreeSet<ChunkPos>, center: ChunkPos) -> Option<u32> {
    let width = sent.len().isqrt();
    if width.is_multiple_of(2) || width * width != sent.len() || width > 25 {
        return None;
    }
    let r = (width / 2) as u32;
    sent.iter()
        .all(|p| p.x.abs_diff(center.x).max(p.z.abs_diff(center.z)) <= r)
        .then_some(r)
}

impl PlayerSessionState {
    pub(super) fn received_terrain(&self, position: [f64; 3]) -> bool {
        self.sent_chunks.contains(&chunk(position))
    }

    fn enter(&mut self, snapshot: &RuntimeEntitySnapshot, budget: &mut Budget) -> bool {
        let id = snapshot.entity_id;
        if snapshot.type_id == EntityTypeId::PLAYER
            || self.view.knows(id)
            || !self.received_terrain(snapshot.position)
        {
            return true;
        }
        if self.view.known.len() >= ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD {
            return false;
        }
        let Some(frames) = encode_entity_spawn_frames(snapshot) else {
            return false;
        };
        if !budget.admits(self, frames.len(), frames.iter().map(Vec::len).sum()) {
            return false;
        }
        self.outbound.extend(frames);
        self.movement.spawn(snapshot);
        self.view.known.insert(id, snapshot.uuid);
        true
    }

    pub(super) fn begin_death(&mut self, id: i32, tick: u64, frame: &[u8]) {
        if self.view.knows(id) && !self.view.dying(id) && self.push_entity_frame(frame) {
            self.view.dying.insert(id, tick.saturating_add(20));
            self.movement.remove(id);
            self.view.metadata.remove(&id);
            self.view.links.remove(&id);
        }
    }

    pub(super) fn forget_entities(&mut self, ids: Vec<i32>) -> bool {
        if ids.is_empty() {
            return true;
        }
        let Ok(frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::RemoveEntities(ids.clone()))
        else {
            return false;
        };
        if !Budget::new(self).admits(self, 1, frame.len()) {
            return false;
        }
        self.push_frame(frame);
        for id in ids {
            self.view.dying.remove(&id);
            if self.view.known.remove(&id).is_some()
                && self.view.retired.len()
                    < ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD
            {
                self.view.retired.insert(id);
            }
            self.movement.remove(id);
            self.view.metadata.remove(&id);
            self.view.links.remove(&id);
        }
        true
    }

    pub(super) fn push_entity_frame(&mut self, frame: &[u8]) -> bool {
        if !Budget::new(self).admits(self, 1, frame.len()) {
            return false;
        }
        self.push_frame(frame.to_vec());
        true
    }

    pub(super) fn entity_metadata(&mut self, id: i32, frame: &[u8]) {
        if !self.view.knows(id) {
            return;
        }
        if !self.push_entity_frame(frame) {
            // A partial update can be superseded by more changes. Send the
            // full, current metadata next time this reader has room.
            self.view.metadata.insert(id);
        }
    }

    fn vehicle_links(
        &mut self,
        vehicle: i32,
        passengers: &[i32],
        wire: &BTreeMap<i32, i32>,
        budget: &mut Budget,
        force: bool,
    ) {
        if !self.view.knows(vehicle) {
            return;
        }
        let visible: Vec<_> = passengers
            .iter()
            .filter_map(|id| {
                wire.get(id)
                    .copied()
                    .or_else(|| self.view.knows(*id).then_some(*id))
            })
            .collect();
        if !force && self.view.links.get(&vehicle).map_or(&[][..], Vec::as_slice) == visible {
            return;
        }
        if let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetPassengers {
            vehicle_id: vehicle,
            passengers: visible.clone(),
        }) && budget.admits(self, 1, frame.len())
        {
            self.push_frame(frame);
            if visible.is_empty() {
                self.view.links.remove(&vehicle);
            } else {
                self.view.links.insert(vehicle, visible);
            }
        }
    }

    pub(super) fn sync_entities(
        &mut self,
        rt: &WorldRuntime,
        wire: &BTreeMap<i32, i32>,
        live: &mut Live<'_>,
    ) {
        if self.pending_disconnect {
            return;
        }
        let entities = &live.entities;
        let center = self.center_chunk;
        let radius = if live.presence.len() >= 32 && self.pending_chunks.is_empty() {
            self.sent_chunks.full_radius(center)
        } else {
            None
        };
        // Share a sorted projection only for proven squares during this
        // dimension update. A dying body still needs the global ID list
        // to notice immediate ID reuse outside the recipient's terrain.
        let visible = |pos: ChunkPos| match radius {
            Some(r) => pos.x.abs_diff(center.x).max(pos.z.abs_diff(center.z)) <= r,
            None => self.sent_chunks.contains(&pos),
        };
        let (exits, arrivals) = if let Some(r) = radius
            && self.view.dying.is_empty()
            && (live.squares.len() < 16 || live.squares.contains_key(&(center, r)))
        {
            let square = live.squares.entry((center, r)).or_insert_with(|| {
                live.presence
                    .iter()
                    .copied()
                    .filter(|e| visible(e.2))
                    .collect()
            });
            self.view.changes(square, rt.world_tick, |_| true)
        } else {
            self.view.changes(&live.presence, rt.world_tick, visible)
        };
        if !self.forget_entities(exits) {
            return;
        }
        let mut budget = Budget::new(self);
        for id in arrivals {
            if self.outbound.len() >= self.outbound.optional_limit(OPTIONAL_FRAME_LIMIT) {
                break;
            }
            if let Some(snapshot) = rt.entity_snapshot(self.dimension, id)
                && !self.enter(&snapshot, &mut budget)
            {
                break;
            }
        }

        // Parent and rider must both have a spawn in this stream. Recompute
        // even when a previous passenger event preceded either spawn.
        if live.has_riders || !self.view.links.is_empty() {
            for (&id, ent) in entities {
                if !ent.passenger_ids.is_empty() || self.view.links.contains_key(&id) {
                    self.vehicle_links(id, &ent.passenger_ids, wire, &mut budget, false);
                }
            }
        }
        while let Some(&id) = self.view.metadata.first() {
            if let Some(snap) = rt.entity_snapshot(self.dimension, id)
                && let Some(frame) = encode_raw_entity_data_frame(id, &snap.encoded_metadata)
            {
                if !budget.admits(self, 1, frame.len()) {
                    break;
                }
                self.push_frame(frame);
            }
            self.view.metadata.remove(&id);
        }
        if budget.bytes_left < MOTION_RESERVE
            || self.outbound.len() >= self.outbound.optional_limit(OPTIONAL_FRAME_LIMIT)
        {
            return;
        }
        if !self.view.known.is_empty() {
            self.movement.sync_tick(
                &mut live.motion,
                &mut self.outbound,
                &mut self.frames,
                |_| true,
            );
        }
    }
}

impl MultiplayerWorld {
    pub(super) fn wire_player_ids(&self, dim: VanillaDimensionId) -> BTreeMap<i32, i32> {
        self.coordinator
            .runtime()
            .players
            .values()
            .filter(|rp| rp.dimension == dim)
            .filter_map(|rp| Some((rp.entity_id, *self.uuid_to_entity.get(&rp.uuid)?)))
            .collect()
    }
    pub(super) fn refresh_entities_for(&mut self, id: i32) {
        let Some(dim) = self.players.get(&id).map(|p| p.dimension) else {
            return;
        };
        let wire = self.wire_player_ids(dim);
        if let Some(p) = self.players.get_mut(&id) {
            let rt = self.coordinator.runtime();
            p.sync_entities(rt, &wire, &mut live(rt, dim));
        }
    }

    pub(super) fn announce_entity(&mut self, dim: VanillaDimensionId, id: i32) {
        let rt = self.coordinator.runtime();
        let Some(ent) = rt.dim_runtime(dim).entities.get(id) else {
            return;
        };
        if ent.type_id == EntityTypeId::PLAYER || ent.removed {
            return;
        }
        let mut snapshot = None;
        for p in self
            .players
            .values_mut()
            .filter(|p| p.dimension == dim && !p.pending_disconnect)
        {
            if p.view.knows(id)
                || !p.received_terrain(ent.pos)
                || p.outbound.len() >= p.outbound.optional_limit(OPTIONAL_FRAME_LIMIT)
            {
                continue;
            }
            if snapshot.is_none() {
                snapshot = rt.entity_snapshot(dim, id);
            }
            if let Some(snap) = &snapshot {
                p.enter(snap, &mut Budget::new(p));
            }
        }
    }

    pub(super) fn send_riders(
        &mut self,
        dim: VanillaDimensionId,
        vehicle: i32,
        passengers: &[i32],
    ) {
        let wire = self.wire_player_ids(dim);
        for p in self
            .players
            .values_mut()
            .filter(|p| p.dimension == dim && p.view.knows(vehicle))
        {
            p.vehicle_links(vehicle, passengers, &wire, &mut Budget::new(p), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_requires_the_entire_square_at_the_current_center() {
        let center = ChunkPos { x: -31, z: -38 };
        let mut sent = BTreeSet::new();
        assert_eq!(full_square(&sent, center), None);
        for r in 0..=12 {
            for x in center.x - r..=center.x + r {
                for z in center.z - r..=center.z + r {
                    sent.insert(ChunkPos { x, z });
                }
            }
            assert_eq!(full_square(&sent, center), Some(r as u32));
            let shifted = ChunkPos {
                x: center.x + 1,
                ..center
            };
            assert_eq!(full_square(&sent, shifted), None);
        }
        sent.remove(&center);
        assert_eq!(full_square(&sent, center), None);
        sent.insert(ChunkPos { x: 1, z: -38 });
        assert_eq!(full_square(&sent, center), None);
    }

    #[test]
    fn sent_square_cache_rechecks_shifts_and_same_size_replacements() {
        let center = ChunkPos { x: -4, z: 1 };
        let shifted = ChunkPos { x: -3, z: 1 };
        let mut sent = SentChunks::default();
        sent.extend((-5..=-3).flat_map(|x| (0..=2).map(move |z| ChunkPos { x, z })));
        assert_eq!(sent.full_radius(center), Some(1));
        assert_eq!(sent.full_radius(center), Some(1));
        assert_eq!(sent.full_radius(shifted), None);
        assert_eq!(sent.full_radius(center), Some(1));
        let mut copy = sent.clone();
        let far = ChunkPos { x: -6, z: 2 };
        sent.remove(&shifted);
        sent.insert(far);
        assert_eq!(sent.len(), 9);
        assert_eq!(sent.full_radius(center), None);
        sent.retain(|&p| p != far);
        sent.extend([shifted]);
        assert_eq!(sent.full_radius(center), Some(1));
        sent.clear();
        assert_eq!(sent.full_radius(center), None);
        assert_eq!(copy.full_radius(center), Some(1));
    }

    #[test]
    fn visibility_merge_matches_individual_id_and_terrain_lookups() {
        let visible = |p: ChunkPos| p.x >= 0;
        for seen in 0..64 {
            let mut view = View::default();
            for id in 0..6 {
                if seen & (1 << id) != 0 {
                    view.known.insert(id, [id as u8; 16]);
                    if id % 3 == 0 {
                        view.dying.insert(id, 20);
                    }
                }
            }
            for mask in 0..64 {
                let live: Vec<_> = (0..6)
                    .filter(|&id| mask & (1 << id) != 0)
                    .map(|id| {
                        let uuid = if id == 4 { [17; 16] } else { [id as u8; 16] };
                        (id, uuid, ChunkPos { x: id - 2, z: 0 })
                    })
                    .collect();
                for tick in [19, 20] {
                    let mut retained = view.known.clone();
                    retained.retain(|&id, uuid| {
                        let entity = live.iter().find(|e| e.0 == id);
                        if let Some(until) = view.dying.get(&id) {
                            tick < *until && entity.is_none()
                        } else {
                            entity.is_some_and(|e| e.1 == *uuid && visible(e.2))
                        }
                    });
                    let exits: Vec<_> =
                        view.ids().filter(|id| !retained.contains_key(id)).collect();
                    let enters: Vec<_> = live
                        .iter()
                        .filter(|e| !retained.contains_key(&e.0) && visible(e.2))
                        .map(|e| e.0)
                        .collect();
                    let changes = view.changes(&live, tick, visible);
                    assert_eq!(changes, (exits, enters));
                    if view.dying.is_empty() {
                        let inside: Vec<_> =
                            live.iter().copied().filter(|e| visible(e.2)).collect();
                        assert_eq!(view.changes(&inside, tick, |_| true), changes);
                    }
                }
            }
        }
    }
}
