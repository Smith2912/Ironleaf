//! Keep terrain generation out of packet handlers and the 50ms simulation.
//! Only the main thread installs completed chunks, replays edits and sends
//! frames. Never commit a position until its entire batch has been framed.
use super::*;

const STREAM_SLICE: Duration = Duration::from_millis(5);
// Leave room for one fresh light initialization and a propagation slice.
const LIGHT_RESERVE: Duration = Duration::from_millis(2);

// The first batch after join or respawn is a barrier. A large view may
// subsequently overlap at most four batches, if the client asks for full
// batches and the previous frames have drained from the session queue.
const PIPELINE_BYTES: usize = 1024 * 1024;
const PIPELINE_BATCHES: usize = 4;

#[derive(Clone, Debug, Default)]
pub(super) struct ChunkFlow {
    outstanding: VecDeque<usize>,
    rate: usize,
    blocked: bool,
    // At most one outstanding demand hint per viewer. No job ownership.
    offered: Option<(ChunkPos, Instant)>,
    #[cfg(test)]
    stop_and_wait: bool,
}

impl ChunkFlow {
    pub(super) fn initial() -> Self {
        Self {
            outstanding: VecDeque::from([PIPELINE_BYTES]),
            ..Self::default()
        }
    }

    pub(super) fn acknowledge(&mut self, rate: f32) {
        if rate.is_finite() && rate > 0.0 && self.outstanding.pop_front().is_some() {
            self.rate = (rate as usize).clamp(1, STREAMING_BATCH_CHUNKS);
            self.blocked = false;
        }
    }

    pub(super) fn waiting(&self) -> bool {
        !self.outstanding.is_empty()
    }

    fn allowance(&self, large: bool, drained: bool) -> usize {
        if !self.waiting() {
            return PIPELINE_BYTES;
        }
        #[cfg(test)]
        if self.stop_and_wait {
            return 0;
        }
        if !large
            || !drained
            || self.blocked
            || self.rate < STREAMING_BATCH_CHUNKS
            || self.outstanding.len() >= PIPELINE_BATCHES
        {
            return 0;
        }
        PIPELINE_BYTES.saturating_sub(self.outstanding.iter().sum())
    }

    fn limit(&self) -> usize {
        if self.rate == 0 {
            STREAMING_BATCH_CHUNKS
        } else {
            self.rate
        }
    }
}

#[test]
fn chunk_flow_obeys_feedback_bytes_and_initial_barrier() {
    let mut flow = ChunkFlow::initial();
    for rate in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
        flow.acknowledge(rate);
        assert_eq!(flow.allowance(true, true), 0);
    }
    flow.acknowledge(16.);
    flow.outstanding.push_back(1000);
    assert_eq!(flow.allowance(false, true), 0);
    assert_eq!(flow.allowance(true, false), 0);
    assert_eq!(flow.allowance(true, true), PIPELINE_BYTES - 1000);
    flow.outstanding.push_back(PIPELINE_BYTES - 1000);
    assert_eq!(flow.allowance(true, true), 0);
    flow.acknowledge(2.);
    assert_eq!(flow.limit(), 2);
    assert_eq!(flow.allowance(true, true), 0);
    flow.acknowledge(2.);
    flow.acknowledge(16.);
    assert_eq!(flow.limit(), 2, "ignore unsolicited acknowledgements");
    flow.outstanding.push_back(1);
    flow.acknowledge(16.);
    flow.outstanding.extend([1; PIPELINE_BATCHES]);
    assert_eq!(flow.allowance(true, true), 0);
    flow.acknowledge(16.);
    assert!(flow.allowance(true, true) > 0);
}

#[cfg(test)]
mod benchmarks;
const DIMENSIONS: [VanillaDimensionId; 3] = [
    VanillaDimensionId::Overworld,
    VanillaDimensionId::Nether,
    VanillaDimensionId::End,
];

/// Durations from the same slowest successful tick in the current sample.
/// Keep constant space even when an entire interval exceeds the budget.
#[derive(Default)]
pub(super) struct TickTiming {
    pub over_budget: u32,
    pub prepare: Duration,
    pub simulate: Duration,
    pub sync: Duration,
    #[cfg(test)]
    pub totals: [Duration; 3],
    #[cfg(test)]
    pub sync_parts: [Duration; 6],
    #[cfg(test)]
    pub samples: u64,
    #[cfg(test)]
    pub peak_frame: Duration,
    #[cfg(test)]
    pub peak_terrain: Duration,
}

impl TickTiming {
    pub fn record(&mut self, prepare: Duration, simulate: Duration, sync: Duration) {
        #[cfg(test)]
        {
            self.totals[0] += prepare;
            self.totals[1] += simulate;
            self.totals[2] += sync;
            self.samples += 1;
        }
        let total = prepare + simulate + sync;
        if total >= TICK_INTERVAL {
            self.over_budget = self.over_budget.saturating_add(1);
        }
        if total > self.prepare + self.simulate + self.sync {
            self.prepare = prepare;
            self.simulate = simulate;
            self.sync = sync;
        }
    }
}

#[test]
fn slowest_tick_keeps_its_own_breakdown() {
    let ms = Duration::from_millis;
    let mut timing = TickTiming::default();
    timing.record(ms(2), ms(40), ms(8));
    timing.record(ms(20), ms(28), ms(11));
    timing.record(ms(0), ms(0), ms(49));
    assert_eq!(timing.over_budget, 2);
    assert_eq!(
        (timing.prepare, timing.simulate, timing.sync),
        (ms(20), ms(28), ms(11))
    );
}

// Let sockets run between useful slices. Bound both re-polls and cumulative
// work so an always-ready terrain queue still returns to the timer driver.
#[derive(Default)]
struct StreamBurst {
    retries: u8,
    spent: Duration,
}

impl StreamBurst {
    fn retry(&mut self, progressed: bool, spent: Duration) -> bool {
        self.spent += spent;
        if progressed && self.retries < 2 && self.spent < STREAM_SLICE {
            self.retries += 1;
            true
        } else {
            *self = Self::default();
            false
        }
    }
}

#[test]
fn stream_burst_stops_on_wait_or_budget() {
    let mut burst = StreamBurst::default();
    let ms = Duration::from_millis;
    assert!(!burst.retry(false, ms(0)));
    assert!(burst.retry(true, ms(1)));
    assert!(burst.retry(true, ms(1)));
    assert!(!burst.retry(true, ms(1)));
    assert!(burst.retry(true, ms(2)));
    assert!(!burst.retry(true, ms(3)));
    assert!(burst.retry(true, ms(1)));
    assert!(!burst.retry(false, ms(0)));
    assert!(!burst.retry(true, STREAM_SLICE));
}

#[test]
fn slow_tick_only_pauses_speculation_for_two_intervals() {
    let mut state = StreamState::default();
    let start = Instant::now();
    let ms = Duration::from_millis;
    state.observe_tick(start, start + ms(10));
    assert!(!state.prefetch_paused(start + ms(10)));
    state.observe_tick(start + ms(50), start + ms(90));
    assert!(state.prefetch_paused(start + ms(189)));
    assert!(!state.prefetch_paused(start + ms(190)));
    state.observe_tick(start + ms(200), start + ms(201));
    assert!(state.prefetch_paused(start + ms(300)));
    assert!(!state.prefetch_paused(start + ms(301)));
}

#[derive(Default)]
pub(super) struct StreamState {
    pub timing: TickTiming,
    burst: StreamBurst,
    last_tick: Option<Instant>,
    pause_prefetch_until: Option<Instant>,
    last_player: Option<i32>,
    next_dimension: usize,
    cold: BTreeMap<VanillaDimensionId, VecDeque<ChunkPos>>,
    // Planned Overworld views share per-worker queues. Each square has
    // at most 27² positions and the combined halos must fit in memory.
    queues: Vec<VecDeque<ChunkPos>>,
    idle_view: VecDeque<ChunkPos>,
    #[cfg(test)]
    serial_control: bool,
    #[cfg(test)]
    frame_wall: Duration,
    #[cfg(test)]
    queued_chunk_bytes: usize,
    pending_respawns: VecDeque<i32>,
    pub respawns: usize,
    pub cold_respawns: usize,
    pub max_respawn: Duration,
    pub corrections: usize,
    pub block_corrections: usize,
    pub downhill_corrections: usize,
    pub edge_descents: usize,
    pub entity_hits: usize,
    pub mob_sounds: usize,
    pub sent: usize,
    pub generated: usize,
    pub max_slice: Duration,
}

impl StreamState {
    // Back off only speculative worker refills after an expensive or late
    // tick. Still poll completed work, lighting and on-demand requests.
    // Expire by time so even an empty world can resume prefetch.
    pub(super) fn observe_tick(&mut self, start: Instant, end: Instant) {
        let late = self
            .last_tick
            .replace(start)
            .is_some_and(|prev| start.duration_since(prev) >= Duration::from_millis(75));
        if late || end.duration_since(start) >= Duration::from_millis(40) {
            self.pause_prefetch_until = Some(end + 2 * TICK_INTERVAL);
        }
    }

    fn prefetch_paused(&self, now: Instant) -> bool {
        self.pause_prefetch_until.is_some_and(|until| now < until)
    }

    fn plan_queues(
        &mut self,
        state: &ironleaf_world::dimensions::DimensionState,
        center: ChunkPos,
        radius: u32,
        pending: &VecDeque<ChunkPos>,
    ) {
        self.queues
            .resize_with(state.terrain_worker_limit(), VecDeque::new);
        // Preserve each worker's original request order, including halo work.
        // The wire queue is still consumed strictly from the front.
        let mut seen = [[false; 27]; 27];
        for p in pending.iter().take(625) {
            if p.x.abs_diff(center.x).max(p.z.abs_diff(center.z)) > radius {
                continue;
            }
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let pos = ChunkPos {
                        x: p.x.saturating_add(dx),
                        z: p.z.saturating_add(dz),
                    };
                    let x = (pos.x - center.x + 13) as usize;
                    let z = (pos.z - center.z + 13) as usize;
                    if !std::mem::replace(&mut seen[z][x], true) && !state.store().is_loaded(pos) {
                        self.queues[state.terrain_worker_index(pos)].push_back(pos);
                    }
                }
            }
        }
    }
}

impl MultiplayerWorld {
    // One disposable view, started once after the listener opens. Prefer
    // the sole returning player's saved Overworld location if unambiguous.
    // A login interrupts this work. Never run ticks or checkpoint here.
    #[cfg(any(test, feature = "railway-playtest"))]
    pub(super) fn begin_idle_view(&mut self) {
        let radius = self.streaming_radius;
        if !self.players.is_empty() || !(8..=12).contains(&radius) {
            return;
        }
        let dim = VanillaDimensionId::Overworld;
        let rt = self.coordinator.runtime();
        let roster = self
            .coordinator
            .loaded_checkpoint()
            .map(|s| s.players.as_slice());
        let center = match roster {
            Some([p]) if VanillaDimensionId::from_key(&p.dimension_key) == Some(dim) => ChunkPos {
                x: (p.position[0].floor() as i32) >> 4,
                z: (p.position[2].floor() as i32) >> 4,
            },
            _ if rt.default_spawn_dim == dim => {
                ironleaf_world::chunk_position(rt.default_spawn_pos)
            }
            _ => return,
        };
        let state = self.coordinator.runtime_mut().dimensions.dimension_mut(dim);
        if !state.split_single_view(center, radius as u32) {
            return;
        }
        let mut view = VecDeque::with_capacity(625);
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                view.push_back(ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                });
            }
        }
        sort_chunks_for_streaming(view.make_contiguous(), center);
        self.streams
            .plan_queues(state, center, radius as u32, &view);
        self.streams.idle_view = view;
    }

    #[cfg(any(test, feature = "railway-playtest"))]
    pub(super) fn warming_view(&self) -> bool {
        !self.streams.idle_view.is_empty()
    }

    pub(super) fn stop_idle_view(&mut self) {
        self.streams.idle_view.clear();
        for queue in &mut self.streams.queues {
            queue.clear();
        }
    }

    // At most one frame per idle poll. Use the normal edit replay,
    // lighting and bounded frame cache, without creating a fake player.
    fn prepare_idle_frame(&mut self) -> Result<(), &'static str> {
        let dim = VanillaDimensionId::Overworld;
        let Some(&pos) = self.streams.idle_view.front() else {
            return Ok(());
        };
        if self
            .coordinator
            .runtime_mut()
            .prepare_streamed_chunk(dim, pos)
            .map_err(|_| "idle view terrain unavailable")?
        {
            self.coordinator
                .runtime_mut()
                .stage_shared_chunk(dim, pos, MAXIMUM_VANILLA_CHUNK_BYTES, COMPRESSION_THRESHOLD)
                .map_err(|_| "idle chunk compression failed")?;
            self.streams.idle_view.pop_front();
        }
        self.prepare_simulation(dim)
    }

    pub(super) fn simulation_distance(&self, dim: VanillaDimensionId, joining: bool) -> i32 {
        // Players sharing an identical chunk center share one simulation
        // square. A new arrival reserves a square until its center is known.
        let centers: BTreeSet<_> = self
            .players
            .values()
            .filter(|p| p.dimension == dim && !p.pending_disconnect)
            .map(|p| p.center_chunk)
            .collect();
        let viewers = centers.len() + usize::from(joining);
        self.coordinator
            .runtime()
            .dimensions
            .dimension(dim)
            .simulation_radius(viewers, self.streaming_radius.max(0) as u32) as i32
    }

    /// Publish the same radius we protect. Resizing a dimension must also
    /// refresh stationary viewers and players returning from another world.
    pub(super) fn refresh_chunk_priorities(&mut self, dim: VanillaDimensionId) {
        let distance = self.simulation_distance(dim, false);
        let population = self.players.values().filter(|p| p.dimension == dim).count();
        let mut centers = Vec::new();
        for player in self
            .players
            .values_mut()
            .filter(|p| p.dimension == dim && !p.pending_disconnect)
        {
            player.outbound.reserve_players(population);
            if !centers.contains(&player.center_chunk) {
                centers.push(player.center_chunk);
            }
            if player.simulation_distance != distance
                && let Ok(frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::SetSimulationDistance {
                        simulation_distance: distance,
                    })
            {
                player.push_frame(frame);
                player.simulation_distance = distance;
            }
        }
        let rt = self.coordinator.runtime_mut();
        let spawn = (dim == rt.default_spawn_dim)
            .then(|| ironleaf_world::chunk_position(rt.default_spawn_pos));
        let cold = rt
            .dimensions
            .dimension_mut(dim)
            .prioritize_simulation_chunks(
                &centers,
                self.streaming_radius.max(0) as u32,
                distance as u32,
                spawn,
            );
        self.streams.cold.insert(dim, cold.into());
        if dim != VanillaDimensionId::Overworld {
            return;
        }
        for queue in &mut self.streams.queues {
            queue.clear();
        }
        #[cfg(test)]
        if self.streams.serial_control {
            return;
        }
        let state = rt.dimensions.dimension_mut(dim);
        let radius = self.streaming_radius.max(0) as u32;
        let waiting = |p: &PlayerSessionState| {
            p.dimension == dim && !p.pending_disconnect && !p.pending_chunks.is_empty()
        };
        if !self.players.values().any(waiting) {
            return;
        }
        let enabled = match centers.as_slice() {
            [] => false,
            [center] => state.split_single_view(*center, radius),
            many => state.split_disjoint_views(many, radius),
        };
        if !enabled {
            return;
        }
        // Multiple disjoint halos may share a worker queue. Clients at
        // the same center share the longest pending terrain request.
        for center in centers {
            let viewer = self
                .players
                .values()
                .filter(|p| p.dimension == dim && !p.pending_disconnect && p.center_chunk == center)
                .max_by_key(|p| p.pending_chunks.len());
            if let Some(viewer) = viewer {
                self.streams
                    .plan_queues(state, center, radius, &viewer.pending_chunks);
            }
        }
    }

    // A client may request a smaller view or already hold a previously
    // evicted outer chunk. Neither case generates a new wire request.
    fn prepare_simulation(&mut self, dim: VanillaDimensionId) -> Result<(), &'static str> {
        let state = self.coordinator.runtime_mut().dimensions.dimension_mut(dim);
        if dim == VanillaDimensionId::Overworld && !self.streams.prefetch_paused(Instant::now()) {
            for queue in &mut self.streams.queues {
                while let Some(&pos) = queue.front() {
                    if !state.store().is_loaded(pos) {
                        state
                            .request_view_chunks(queue)
                            .map_err(|_| "view terrain request failed")?;
                        break;
                    }
                    queue.pop_front();
                }
            }
        }
        let Some(cold) = self.streams.cold.get_mut(&dim) else {
            return Ok(());
        };
        while let Some(&pos) = cold.front() {
            if !state.store().is_loaded(pos) {
                state
                    .request_chunk(pos)
                    .map_err(|_| "simulation terrain request failed")?;
                break;
            }
            cold.pop_front();
        }
        Ok(())
    }

    /// A saved player can be well outside the boot area. Finish generating
    /// their initial 3x3 batch and light halo before the synchronous join.
    #[cfg(feature = "railway-playtest")]
    pub(super) fn prepare_join_terrain(&mut self, uuid: &[u8; 16]) -> Result<bool, &'static str> {
        if self.warming_view() {
            self.stop_idle_view();
        }
        let (dim, pos) = self
            .coordinator
            .saved_location(uuid)
            .unwrap_or_else(|| self.coordinator.runtime().default_spawn_location());
        let center = ChunkPos {
            x: (pos[0].floor() as i32) >> 4,
            z: (pos[2].floor() as i32) >> 4,
        };
        let runtime = self.coordinator.runtime_mut();
        if runtime
            .poll_streamed_chunk(dim)
            .map_err(|_| "join terrain installation failed")?
        {
            self.streams.generated += 1;
        }
        self.prepare_inner(dim, center, self.streaming_radius.min(1))
    }

    fn prepare_inner(
        &mut self,
        dim: VanillaDimensionId,
        center: ChunkPos,
        radius: i32,
    ) -> Result<bool, &'static str> {
        let runtime = self.coordinator.runtime_mut();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let chunk = ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                };
                if !runtime
                    .prepare_streamed_chunk(dim, chunk)
                    .map_err(|_| "initial terrain request failed")?
                {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    // Request only missing chunks. Do not move a dead player, consume a
    // respawn anchor or send any part of the batch until it is ready.
    fn try_respawn(&mut self, id: i32) -> Result<bool, &'static str> {
        let Some(p) = self
            .players
            .get(&id)
            .filter(|p| p.dead && !p.pending_disconnect)
        else {
            return Ok(true);
        };
        let rt = self.coordinator.runtime();
        let personal = rt.players.get(&p.uuid).and_then(|rp| rp.respawn);
        let default = (
            rt.default_spawn_dim,
            ironleaf_world::chunk_position(rt.default_spawn_pos),
        );
        let radius = self.streaming_radius.min(1);
        if let Some((dim, block, forced)) = personal {
            // A charged anchor can select an adjacent block across a seam.
            let extra = i32::from(
                !forced
                    && dim == VanillaDimensionId::Nether
                    && [block.x, block.z]
                        .iter()
                        .any(|v| matches!(v.rem_euclid(16), 0 | 15)),
            );
            if !self.prepare_inner(dim, ironleaf_world::chunk_position(block), radius + extra)? {
                return Ok(false);
            }
        }
        // A destroyed bed or empty anchor can fall back to world spawn.
        if !matches!(personal, Some((_, _, true)))
            && !self.prepare_inner(default.0, default.1, radius)?
        {
            return Ok(false);
        }
        let start = Instant::now();
        self.finish_respawn(id);
        if self.players.get(&id).is_some_and(|p| p.dead) {
            return Err("failed to complete prepared respawn");
        }
        self.streams.respawns += 1;
        self.streams.max_respawn = self.streams.max_respawn.max(start.elapsed());
        Ok(true)
    }

    pub(super) fn handle_respawn(&mut self, id: i32) {
        if self.streams.pending_respawns.contains(&id) {
            return;
        }
        match self.try_respawn(id) {
            Ok(true) => {}
            Ok(false) => {
                self.streams.cold_respawns += 1;
                self.streams.pending_respawns.push_back(id);
            }
            Err(reason) => eprintln!("Ironleaf respawn warning: {reason}"),
        }
    }

    pub(super) fn cancel_respawn(&mut self, id: i32) {
        self.streams.pending_respawns.retain(|&p| p != id);
    }

    // Schedule optional wire work only after edit replay and the last
    // lighting slice for this column. It cannot gate player progress.
    fn poll_view_terrain(&mut self, dim: VanillaDimensionId) -> Result<bool, &'static str> {
        let rt = self.coordinator.runtime_mut();
        #[cfg(test)]
        let started = Instant::now();
        let pending = rt.dimensions.dimension(dim).pending_stream_light();
        let installed = rt
            .poll_streamed_chunk(dim)
            .map_err(|_| "terrain generation or installation failed")?;
        let state = rt.dimensions.dimension(dim);
        if let Some(finished) = pending
            && dim == VanillaDimensionId::Overworld
            && ironleaf_world::dimensions::TerrainCapacity::detect().frame_workers() > 0
            && state.pending_stream_light().is_none()
            && let Some(adapter) = &mut rt.overworld.adapter
        {
            adapter.prepare_visible_frames(
                state,
                &rt.overworld.block_entities,
                finished,
                COMPRESSION_THRESHOLD,
            );
        }
        #[cfg(test)]
        {
            let t = &mut self.streams.timing;
            t.peak_terrain = t.peak_terrain.max(started.elapsed());
        }
        Ok(installed)
    }

    /// Return true when the listener should yield and retry without
    /// waiting for its timer. Errors and stalled polls reset the burst.
    pub(super) fn poll_stream_burst(&mut self) -> Result<bool, &'static str> {
        let before = (self.streams.generated, self.streams.sent);
        let start = Instant::now();
        let result = self.poll_chunk_streams();
        let progressed = result.is_ok() && before != (self.streams.generated, self.streams.sent);
        let retry = self.streams.burst.retry(progressed, start.elapsed());
        result.map(|()| retry)
    }

    /// Amortize the ready-list scan across up to four different sockets.
    /// All batches share one wall-time slice and the same fair cursor.
    pub(super) fn poll_chunk_streams(&mut self) -> Result<(), &'static str> {
        let start = Instant::now();
        let mut extra_polls = 24;
        for _ in 0..DIMENSIONS.len() {
            let dim = DIMENSIONS[self.streams.next_dimension];
            self.streams.next_dimension = (self.streams.next_dimension + 1) % DIMENSIONS.len();
            if self.poll_view_terrain(dim)? {
                self.streams.generated += 1;
                // Refill the freed worker before encoding packets. The
                // runtime has already replayed edits on this installation.
                if dim == VanillaDimensionId::Overworld
                    && self.streams.queues.iter().any(|queue| !queue.is_empty())
                    && start.elapsed() < STREAM_SLICE
                {
                    self.prepare_simulation(dim)?;
                    // Pending light gates the whole dimension's packet queue.
                    // Spend one of the existing extra polls before sending so
                    // a fresh install need not stall every ready frame.
                    let rt = self.coordinator.runtime_mut();
                    if start.elapsed() + LIGHT_RESERVE < STREAM_SLICE
                        && rt
                            .dimensions
                            .dimension(dim)
                            .pending_stream_light()
                            .is_some()
                    {
                        let installed = self.poll_view_terrain(dim)?;
                        debug_assert!(!installed);
                        extra_polls -= 1;
                    }
                }
            }
            // A slice of lighting can use this poll even if no generation
            // result arrived. Resume with the next dimension next time.
            if start.elapsed() >= STREAM_SLICE {
                self.streams.max_slice = self.streams.max_slice.max(start.elapsed());
                return Ok(());
            }
        }
        if !self.streams.idle_view.is_empty() {
            if self.players.is_empty() {
                return self.prepare_idle_frame();
            }
            self.stop_idle_view();
        }
        // Advance at most one respawn per poll. A cold destination does
        // not prevent another listener from receiving ready chunks.
        if let Some(id) = self.streams.pending_respawns.pop_front() {
            if !self.try_respawn(id)? {
                self.streams.pending_respawns.push_back(id);
            }
            if start.elapsed() >= STREAM_SLICE {
                self.streams.max_slice = self.streams.max_slice.max(start.elapsed());
                return Ok(());
            }
        }
        let mut ready: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                !p.pending_disconnect
                    && !p.dead
                    && !p.pending_chunks.is_empty()
                    && p.outbound.len() + STREAMING_BATCH_CHUNKS + 2
                        <= p.outbound.optional_limit(MAX_OUTBOUND_QUEUE_FRAMES)
            })
            .map(|(&id, _)| id)
            .collect();
        if let Some(last) = self.streams.last_player {
            let offset = ready.partition_point(|&id| id <= last);
            ready.rotate_left(offset);
        }
        let mut batches = 0;
        for id in ready {
            if batches == 4 || start.elapsed() >= STREAM_SLICE {
                break;
            }
            self.streams.last_player = Some(id);
            let sent = self.pump_chunk_batches(id, start)?;
            if sent > 0 {
                self.streams.sent += sent;
                batches += 1;
            }
        }
        if start.elapsed() < STREAM_SLICE {
            for dim in DIMENSIONS {
                self.prepare_simulation(dim)?;
            }
        }
        // Continue a split view only after every dimension, respawns and
        // outgoing packets have had their turn. Bound both work and time.
        // The runtime applies edits before the following lighting slice.
        for _ in 0..extra_polls {
            let mut progressed = false;
            for dim in DIMENSIONS {
                if start.elapsed() + LIGHT_RESERVE >= STREAM_SLICE {
                    break;
                }
                let split = dim == VanillaDimensionId::Overworld
                    && self.streams.queues.iter().any(|queue| !queue.is_empty());
                let rt = self.coordinator.runtime_mut();
                let lighting = rt
                    .dimensions
                    .dimension(dim)
                    .pending_stream_light()
                    .is_some();
                if !lighting && !split {
                    continue;
                }
                let installed = self.poll_view_terrain(dim)?;
                progressed |= lighting || installed;
                if installed {
                    self.streams.generated += 1;
                    if start.elapsed() < STREAM_SLICE {
                        self.prepare_simulation(dim)?;
                    }
                }
            }
            if !progressed {
                break;
            }
        }
        self.streams.max_slice = self.streams.max_slice.max(start.elapsed());
        Ok(())
    }

    fn defer_frame(&mut self, id: i32, pos: ChunkPos) -> bool {
        let rt = self.coordinator.runtime_mut();
        let Some(adapter) = &mut rt.overworld.adapter else {
            return false;
        };
        if self.players.len() <= 1
            || ironleaf_world::dimensions::TerrainCapacity::detect().frame_workers() == 0
        {
            return adapter.preparing_frame(pos, COMPRESSION_THRESHOLD);
        }
        let Some(player) = self.players.get_mut(&id) else {
            return false;
        };
        let slot = &mut player.chunk_flow.offered;
        let prior = slot.take().filter(|(p, _)| *p == pos);
        let since = prior.map_or_else(Instant::now, |(_, time)| time);
        // Other viewers may retry the same column. Bound our own wait
        // even if several jobs for that column time out in succession.
        if since.elapsed() >= Duration::from_millis(25)
            || !adapter.defer_stream_frame(
                rt.dimensions.dimension(VanillaDimensionId::Overworld),
                &rt.overworld.block_entities,
                pos,
                COMPRESSION_THRESHOLD,
                prior.is_some(),
            )
        {
            return false;
        }
        *slot = Some((pos, since));
        true
    }

    fn pump_chunk_batches(&mut self, id: i32, start: Instant) -> Result<usize, &'static str> {
        let Some(p) = self.players.get(&id) else {
            return Ok(0);
        };
        let dim = p.dimension;
        let waiting = p.chunk_flow.waiting();
        let budget = p
            .chunk_flow
            .allowance(self.streaming_radius >= 8, p.outbound.is_empty());
        // During prefetch, the worker queues already cover the outstanding
        // terrain. Avoid probing up to 16 overlapping light neighborhoods
        // per blocked socket on every pass. An unplanned view still needs
        // demand requests while it waits for an acknowledgement.
        if budget == 0
            && dim == VanillaDimensionId::Overworld
            && self.streams.queues.iter().any(|queue| !queue.is_empty())
        {
            return Ok(0);
        }
        let limit = p.chunk_flow.limit().min(p.pending_chunks.len());
        let mut bytes = 0;
        let mut blocked = false;
        let mut frames = Vec::new();
        for index in 0..limit {
            let Some(&pos) = self
                .players
                .get(&id)
                .and_then(|p| p.pending_chunks.get(index))
            else {
                break;
            };
            // Keep terrain moving while the network window is full.
            let ready = self
                .coordinator
                .runtime_mut()
                .prepare_streamed_chunk(dim, pos)
                .map_err(|_| "failed to schedule chunk")?;
            if !ready || start.elapsed() >= STREAM_SLICE {
                break;
            }
            if budget == 0 {
                continue;
            }
            if dim == VanillaDimensionId::Overworld && self.defer_frame(id, pos) {
                break;
            }
            #[cfg(test)]
            let encode = Instant::now();
            let frame = self
                .coordinator
                .runtime_mut()
                .stage_shared_chunk(dim, pos, MAXIMUM_VANILLA_CHUNK_BYTES, COMPRESSION_THRESHOLD)
                .map_err(|_| "failed to stage vanilla chunk")?;
            #[cfg(test)]
            {
                let elapsed = encode.elapsed();
                self.streams.frame_wall += elapsed;
                let t = &mut self.streams.timing;
                t.peak_frame = t.peak_frame.max(elapsed);
            }
            // A legal oversized frame can travel alone. Avoid re-encoding a
            // frame that does not fit until the next acknowledgement.
            if bytes + frame.len() > budget && (waiting || !frames.is_empty()) {
                blocked = true;
                break;
            }
            bytes += frame.len();
            frames.push(frame);
            if bytes >= budget {
                break;
            }
        }
        let count = frames.len();
        if count == 0 && !blocked {
            return Ok(0);
        }
        let p = self
            .players
            .get_mut(&id)
            .ok_or("player left during chunk batch")?;
        if count == 0 {
            p.chunk_flow.blocked = true;
            return Ok(0);
        }
        let begin = encode_play_frame(0x0c, &[])?;
        let finish = encode_multiplayer_frame(&ClientboundMultiplayer::ChunkBatchFinished {
            batch_size: count as i32,
        })?;
        p.chunk_flow.blocked = blocked;
        p.chunk_flow.outstanding.push_back(bytes);
        #[cfg(test)]
        {
            self.streams.queued_chunk_bytes = self.streams.queued_chunk_bytes.saturating_add(bytes);
        }
        p.sent_chunks.extend(p.pending_chunks.drain(..count));
        p.push_frame(begin);
        for frame in frames {
            p.outbound.push_chunk(frame);
        }
        p.push_frame(finish);
        Ok(count)
    }
}
