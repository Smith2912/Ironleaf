//! Isolated, opt-in TCP fixture for tools/performance/socket_load.py.
//! No branch in the shipping listener. Only synthetic profiles on loopback.
//! Workload specification: https://docs.pumpkinmc.org/about/benchmarks
use super::*;
use ironleaf_java::{
    configuration_exchange::ExchangePhase,
    login::{self, ClientboundLogin, LoginLimits, ServerboundLogin},
};
use ironleaf_wire::frame::{decode_compressed, decode_uncompressed, encode_uncompressed};
use std::{
    io::{BufRead, ErrorKind, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
};

type Check<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
const TIMEOUT: Duration = Duration::from_secs(15);
const SMALL: FrameLimits = FrameLimits {
    maximum_body_bytes: 8192,
    maximum_length_prefix_bytes: 5,
};
const LOGIN: LoginLimits = LoginLimits {
    maximum_payload_bytes: 4000,
    maximum_array_bytes: 4000,
    maximum_rest_bytes: 4000,
};
const DIM: VanillaDimensionId = VanillaDimensionId::Overworld;
const VIEW: i32 = 8;
const MAX_BOTS: u8 = 250;
const COLD: ChunkPos = ChunkPos { x: 412, z: -300 };

fn destination() -> [f64; 3] {
    [
        f64::from(COLD.x * 16) + 8.5,
        135.,
        f64::from(COLD.z * 16) + 8.5,
    ]
}

fn check_square(world: &MultiplayerWorld, loaded: bool) {
    let state = world.coordinator.runtime().dimensions.dimension(DIM);
    for z in COLD.z - 13..=COLD.z + 13 {
        for x in COLD.x - 13..=COLD.x + 13 {
            assert_eq!(state.store().is_loaded(ChunkPos { x, z }), loaded);
        }
    }
}

fn diagnostic(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

fn settings(tcp: &TcpStream) -> Check<()> {
    tcp.set_nodelay(true)?;
    tcp.set_read_timeout(Some(TIMEOUT))?;
    tcp.set_write_timeout(Some(TIMEOUT))?;
    Ok(())
}

fn handshake(port: u16) -> Vec<u8> {
    let mut data = b"\x89\x06\x09localhost".to_vec();
    data.extend_from_slice(&port.to_be_bytes());
    data.push(2);
    data
}

fn write_login(tcp: &mut TcpStream, id: i32, data: &[u8]) -> Check<()> {
    tcp.write_all(&encode_uncompressed(id, data, SMALL).map_err(diagnostic)?)?;
    Ok(())
}

// A setup-only reader. Leave any coalesced bytes on the socket for Play.
fn read_one(tcp: &mut TcpStream, limits: FrameLimits) -> Check<Vec<u8>> {
    let mut prefix = [0_u8; 5];
    for i in 0..5 {
        tcp.read_exact(&mut prefix[i..=i])?;
        if prefix[i] & 128 == 0 {
            let size = usize::try_from(Reader::new(&prefix[..=i]).varint().map_err(diagnostic)?)?;
            if size == 0 || size > limits.maximum_body_bytes {
                return Err("invalid setup length".into());
            }
            let mut raw = vec![0; size + i + 1];
            raw[..=i].copy_from_slice(&prefix[..=i]);
            tcp.read_exact(&mut raw[i + 1..])?;
            return Ok(raw);
        }
    }
    Err("oversized setup prefix".into())
}

fn region(index: u8) -> (i32, i32) {
    let n = i32::from(index - 1) % 8;
    (8192 * (n % 4), 8192 * (n / 4))
}

fn login_peer(tcp: &mut TcpStream) -> Check<u8> {
    settings(tcp)?;
    let bytes = read_one(tcp, SMALL)?;
    let h = decode_uncompressed(&bytes, SMALL)
        .map_err(diagnostic)?
        .ok_or("handshake")?;
    if h.id != 0 || h.payload != handshake(tcp.local_addr()?.port()) {
        return Err("expected loopback protocol 777".into());
    }
    let bytes = read_one(tcp, SMALL)?;
    let hello = decode_uncompressed(&bytes, SMALL)
        .map_err(diagnostic)?
        .ok_or("hello")?;
    let ServerboundLogin::Hello { name, profile_id } =
        login::decode_serverbound(hello.id, hello.payload, LOGIN).map_err(diagnostic)?
    else {
        return Err("expected login start".into());
    };
    let index = profile_id[0];
    if !(1..=MAX_BOTS).contains(&index)
        || profile_id != [index; 16]
        || name != format!("Load{index:03}")
    {
        return Err("unknown synthetic profile".into());
    }
    let packet = ClientboundLogin::Compression {
        threshold: COMPRESSION_THRESHOLD as i32,
    };
    write_login(
        tcp,
        packet.id(),
        &login::encode_clientbound(&packet, LOGIN).map_err(diagnostic)?,
    )?;
    let finished = ClientboundLogin::Finished {
        name,
        profile_id,
        properties: login::Properties::from_slice(&[]).map_err(diagnostic)?,
        session_id: [0; 16],
    };
    let payload = login::encode_clientbound(&finished, LOGIN).map_err(diagnostic)?;
    tcp.write_all(&encode_play_frame(finished.id(), &payload)?)?;
    let ack = read_one(tcp, SMALL)?;
    let ack = decode_compressed(&ack, COMPRESSION_THRESHOLD, SMALL)
        .map_err(diagnostic)?
        .ok_or("login ack")?;
    if !matches!(
        login::decode_serverbound(ack.id, &ack.payload, LOGIN).map_err(diagnostic)?,
        ServerboundLogin::Acknowledged
    ) {
        return Err("login ack missing".into());
    }
    let mut exchange = core_exchange_with_compression(COMPRESSION_THRESHOLD, None)?;
    for _ in 0..8 {
        while let Some(out) = exchange.peek_output() {
            let size = out.len();
            tcp.write_all(out)?;
            exchange.consume_written(size).map_err(diagnostic)?;
        }
        let data = read_one(tcp, SMALL)?;
        if exchange.receive_consumed(&data).map_err(diagnostic)? != Some(data.len()) {
            return Err("truncated configuration".into());
        }
        if exchange.phase() == ExchangePhase::CandidateComplete {
            return Ok(index);
        }
    }
    Err("too many configuration messages".into())
}

struct Peer {
    tcp: TcpStream,
    id: i32,
    input: Vec<u8>,
    output: Vec<u8>,
    offset: usize,
    moves: u64,
    swings: u64,
    join_frames: usize,
    join_remaining: usize,
    peak_backlog: usize,
    loaded: bool,
}

impl Peer {
    fn admit(
        tcp: TcpStream,
        index: u8,
        world: &mut MultiplayerWorld,
        distant: bool,
    ) -> Check<Self> {
        tcp.set_nonblocking(true)?;
        // The specified 0.1-block circles stack every body at the same
        // point. Only the isolated load world raises the damage threshold
        // before the 25th body reaches a center. Keep the push solver on.
        let centers = if distant { 8 } else { 1 };
        if world.players.len() == 24 * centers {
            let rt = world.coordinator.runtime_mut();
            assert_eq!(rt.rule_i32("max_entity_cramming"), 24);
            rt.set_gamerule("max_entity_cramming", "256")?;
        }
        let uuid = [index; 16];
        let name = format!("Load{index:03}");
        let id = if world.players.len() < world.max_players {
            world.can_admit_player(&uuid)?;
            world.admit_player(uuid, name, Vec::new())?
        } else {
            world.admit_with_queue(uuid, name, Vec::new(), PlayQueue::for_stress_join())?
        };
        if distant {
            let (x, z) = region(index);
            world.teleport_player_to(id, DIM, x as f64 + 0.5, 120.0, z as f64 + 0.5, 0., 0.);
        }
        let stress = world.players.len() > world.max_players;
        let queue = &mut world.players.get_mut(&id).ok_or("missing player")?.outbound;
        let join_frames = queue.len();
        // Stress-only admissions can have more than a thousand mandatory
        // roster packets. Account for this prefix separately, drain it in
        // FIFO order and enforce the normal live limit on every later frame.
        let join_remaining = if stress {
            if queue.overflow().is_some()
                || join_frames > MAX_OUTBOUND_QUEUE_FRAMES + 8 * usize::from(MAX_BOTS)
            {
                return Err("oversized initial roster".into());
            }
            queue.finish_stress_join();
            join_frames
        } else {
            0
        };
        Ok(Self {
            tcp,
            id,
            input: Vec::with_capacity(1024),
            output: Vec::new(),
            offset: 0,
            moves: 0,
            swings: 0,
            join_frames,
            join_remaining,
            peak_backlog: 0,
            loaded: false,
        })
    }

    fn pump(&mut self, world: &mut MultiplayerWorld, clock: &mut TickClock) -> Check<()> {
        let start = Instant::now();
        // At most one read per turn. An incomplete legal frame always
        // leaves room for another read below the input backlog limit.
        if self.input.len() <= SMALL.maximum_body_bytes + 5 {
            let mut bytes = [0; 4096];
            match self.tcp.read(&mut bytes) {
                Ok(0) => return Err("client disconnected".into()),
                Ok(n) => self.input.extend_from_slice(&bytes[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        }
        if self.input.len() > 16 * 1024 {
            return Err("client input backlog".into());
        }
        let mut used = 0;
        for _ in 0..64 {
            if used == self.input.len() || (used > 0 && start.elapsed() >= SOCKET_SLICE) {
                break;
            }
            let Some(p) = decode_compressed(&self.input[used..], COMPRESSION_THRESHOLD, SMALL)
                .map_err(diagnostic)?
            else {
                break;
            };
            used += p.consumed;
            let before = world.players[&self.id].position;
            world.handle_client_packet(self.id, p.id, &p.payload);
            match p.id {
                multiplayer_packets::SERVERBOUND_PLAYER_LOADED_ID => self.loaded = true,
                multiplayer_packets::SERVERBOUND_MOVE_PLAYER_POS_ROT_ID => {
                    self.moves += u64::from(world.players[&self.id].position != before);
                }
                multiplayer_packets::SERVERBOUND_SWING_ID => self.swings += 1,
                _ => {}
            }
        }
        self.input.drain(..used);
        clock.peaks[5] = clock.peaks[5].max(start.elapsed());
        let output = Instant::now();
        self.flush(world)?;
        clock.peaks[6] = clock.peaks[6].max(output.elapsed());
        Ok(())
    }

    fn flush(&mut self, world: &mut MultiplayerWorld) -> Check<()> {
        let p = world.players.get_mut(&self.id).ok_or("missing client")?;
        if p.pending_disconnect || p.dead {
            return Err(format!(
                "player {} disconnected={} dead={} health={}",
                self.id, p.pending_disconnect, p.dead, p.health
            )
            .into());
        }
        let backlog = p
            .outbound
            .overflow()
            .unwrap_or(p.outbound.len())
            .saturating_sub(self.join_remaining);
        self.peak_backlog = self.peak_backlog.max(backlog);
        if backlog > MAX_OUTBOUND_QUEUE_FRAMES {
            return Err(format!(
                "player {} outbound backlog {backlog}, unsent={} chunks={} prefix={}",
                self.id,
                self.output.len() - self.offset,
                p.pending_chunks.len(),
                self.join_remaining
            )
            .into());
        }
        // Keep each buffer small. As in the Play task, yield on backpressure,
        // but give a writable stream a chance to finish a terrain batch
        // before the next tick adds more motion and swing messages.
        let start = Instant::now();
        for turn in 0..8 {
            if turn > 0 && start.elapsed() >= SOCKET_SLICE {
                break;
            }
            if self.output.len() == self.offset && !p.outbound.is_empty() {
                self.output.clear();
                self.offset = 0;
                let before = p.outbound.len();
                while let Some(frame) = p.take_play_batch() {
                    self.output.extend_from_slice(&frame);
                    if self.output.len() >= 64 * 1024 {
                        break;
                    }
                }
                self.join_remaining = self
                    .join_remaining
                    .saturating_sub(before - p.outbound.len());
            }
            if self.output.len() > self.offset {
                match self.tcp.write(&self.output[self.offset..]) {
                    Ok(0) => return Err("server write stopped".into()),
                    Ok(n) => self.offset += n,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e.into()),
                }
            }
            if self.output.len() != self.offset || p.outbound.is_empty() {
                break;
            }
        }
        Ok(())
    }
}

// Linux exports cumulative on-CPU and runnable-queue nanoseconds. Some
// containers disable the counters. Never substitute wall time for CPU.
fn scheduler_sample() -> Option<(u64, u64)> {
    let data = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    let mut fields = data.split_whitespace();
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}

// An independent sleeper on the same server CPU set. A late wake-up
// is evidence of scheduler noise, never a discount on measured tick gaps.
fn wake_probe() -> Check<Arc<AtomicU64>> {
    let peak = Arc::new(AtomicU64::new(0));
    let observer = Arc::downgrade(&peak);
    thread::Builder::new().spawn(move || {
        let interval = Duration::from_millis(5);
        loop {
            let start = Instant::now();
            thread::sleep(interval);
            let extra = start.elapsed().saturating_sub(interval);
            let Some(sample) = observer.upgrade() else {
                break;
            };
            sample.fetch_max(extra.as_micros() as u64, Ordering::Relaxed);
        }
    })?;
    Ok(peak)
}

struct TickClock {
    wake_us: Arc<AtomicU64>,
    scheduler: Option<(u64, u64)>,
    next: Instant,
    previous: Option<Instant>,
    ticks: VecDeque<(Duration, Duration)>,
    total: Duration,
    count: u64,
    worst: Duration,
    previous_work: Duration,
    worst_work: Duration,
    worst_scheduler: Option<(Duration, Duration)>,
    slow: u64,
    swing_ticks: u64,
    // Largest uninterrupted section in the entire window, including joins.
    peaks: [Duration; 8],
}

impl TickClock {
    fn reset_sample(&mut self) {
        self.wake_us.store(0, Ordering::Relaxed);
        self.ticks.clear();
        self.total = Duration::ZERO;
        self.count = 0;
        self.worst = Duration::ZERO;
        self.worst_work = Duration::ZERO;
        self.worst_scheduler = None;
        self.slow = 0;
        self.swing_ticks = 0;
        self.peaks.fill(Duration::ZERO);
    }

    fn run_due(&mut self, world: &mut MultiplayerWorld, peers: &mut [Peer]) -> Check<()> {
        let now = Instant::now();
        if now < self.next || world.players.is_empty() {
            return Ok(());
        }
        // A login prefix can outlast one write turn. If a tick became
        // due mid-sweep, do not stack two broadcasts on a writable peer.
        // Record the actual tick start after these nonblocking attempts.
        for peer in peers.iter_mut() {
            if world.players[&peer.id].outbound.needs_drain() {
                peer.flush(world)?;
            }
        }
        let start = Instant::now();
        let drain = start.duration_since(now);
        self.peaks[7] = self.peaks[7].max(drain);
        self.peaks[2] = self.peaks[2].max(drain);
        let now = start;
        let scheduler = scheduler_sample();
        self.swing_ticks += world
            .players
            .values()
            .filter(|p| p.pending_swing.is_some() && !p.dead)
            .count() as u64;
        let simulation = Instant::now();
        world.step_world_tick().inspect_err(|e| {
            eprintln!("tick {} failed: {e}", world.world_tick);
        })?;
        let work = simulation.elapsed();
        self.peaks[0] = self.peaks[0].max(work);
        if let Some(prev) = self.previous {
            let gap = now - prev;
            self.count += 1;
            self.total += gap;
            // A start-to-start interval includes the previous tick, not
            // the one just measured. Keep it across window boundaries.
            if gap > self.worst {
                self.worst = gap;
                self.worst_work = self.previous_work;
                self.worst_scheduler = self.scheduler.zip(scheduler).map(|((a, b), (c, d))| {
                    (
                        Duration::from_nanos(c.saturating_sub(a)),
                        Duration::from_nanos(d.saturating_sub(b)),
                    )
                });
            }
            if gap >= 2 * TICK_INTERVAL {
                self.slow += 1;
                if self.slow <= 32 {
                    let delta = self.scheduler.zip(scheduler).map(|((a, b), (c, d))| {
                        (
                            Duration::from_nanos(c.saturating_sub(a)),
                            Duration::from_nanos(d.saturating_sub(b)),
                        )
                    });
                    println!(
                        "STALL clients={} gap={gap:?} cpu_and_runqueue={delta:?}",
                        peers.len()
                    );
                }
            }
            if self.ticks.len() == 100 {
                self.ticks.pop_front();
            }
            self.ticks.push_back((work, gap));
        }
        self.previous_work = work;
        self.scheduler = scheduler;
        self.previous = Some(now);
        self.next += TICK_INTERVAL;
        if self.next <= now {
            self.next = now + TICK_INTERVAL;
        }
        // A tick can interrupt a socket sweep. Drain busy writers now,
        // before another wave of input can stack two ticks of broadcasts
        // on one writable peer. Never discard frames or block on a write.
        let io = Instant::now();
        for peer in peers {
            if world.players[&peer.id].outbound.len() >= MAX_OUTBOUND_QUEUE_FRAMES / 3 {
                peer.flush(world)?;
            }
        }
        let spent = io.elapsed();
        self.peaks[7] = self.peaks[7].max(spent);
        self.peaks[2] = self.peaks[2].max(spent);
        Ok(())
    }
}

fn report(world: &MultiplayerWorld, peers: &[Peer], clock: &TickClock) {
    let ticks = &clock.ticks;
    let [tick, admit, io, stream, idle, input, output, drain] =
        clock.peaks.map(|d| d.as_secs_f64() * 1e3);
    let mut times: Vec<_> = ticks.iter().map(|(d, _)| d.as_secs_f64() * 1e3).collect();
    times.sort_by(f64::total_cmp);
    let n = times.len();
    let percentile = |p| {
        times
            .get((n * p as usize).div_ceil(100).saturating_sub(1))
            .copied()
            .unwrap_or(0.0)
    };
    let elapsed = ticks.iter().map(|(_, gap)| gap.as_secs_f64()).sum::<f64>();
    let gap = ticks
        .iter()
        .map(|(_, g)| g.as_secs_f64() * 1e3)
        .fold(0., f64::max);
    let rt = world.coordinator.runtime();
    let state = rt.dimensions.dimension(DIM);
    let mut views = BTreeSet::new();
    let mut ready = 0;
    let mut simulation = i32::MAX;
    for peer in peers {
        let p = &world.players[&peer.id];
        views.insert(p.center_chunk);
        simulation = simulation.min(p.simulation_distance);
        ready += usize::from(
            peer.loaded
                && peer.join_remaining == 0
                && p.pending_teleport_id.is_none()
                && p.sent_chunks.len() == 289
                && p.pending_chunks.is_empty()
                && !p.chunk_flow.waiting(),
        );
    }
    let timing = &world.streams.timing;
    let wake = clock.wake_us.load(Ordering::Relaxed) as f64 / 1000.;
    let frame = timing.peak_frame.as_secs_f64() * 1e3;
    let terrain = timing.peak_terrain.as_secs_f64() * 1e3;
    let gap_work = clock.worst_work.as_secs_f64() * 1e3;
    let (gap_cpu, gap_wait) = clock.worst_scheduler.map_or((-1., -1.), |(cpu, wait)| {
        (cpu.as_secs_f64() * 1e3, wait.as_secs_f64() * 1e3)
    });
    let prepare = timing.prepare.as_secs_f64() * 1e3;
    let physics = timing.simulate.as_secs_f64() * 1e3;
    let publish = timing.sync.as_secs_f64() * 1e3;
    let [events, entities, audio, vitals, encode, fanout] = timing
        .sync_parts
        .map(|t| t.as_secs_f64() * 1e3 / timing.samples.max(1) as f64);
    let [setup, simulate, sync] = timing
        .totals
        .map(|t| t.as_secs_f64() * 1e3 / timing.samples.max(1) as f64);
    println!(
        "PERF sample clients={} ready={ready} regions={} sim={} ticks={n} avg_ms={:.5} p50_ms={:.5} p95_ms={:.5} p99_ms={:.5} max_ms={:.5} tps={:.3} max_gap_ms={gap:.3} window_ticks={} window_tps={:.4} window_gap_ms={:.3} gaps_100ms={} swing_ticks={} peak_tick_ms={tick:.3} peak_admit_ms={admit:.3} peak_io_ms={io:.3} peak_stream_ms={stream:.3} peak_frame_ms={frame:.3} peak_terrain_ms={terrain:.3} peak_idle_ms={idle:.3} peak_wake_ms={wake:.3} peak_gap_work_ms={gap_work:.3} peak_gap_cpu_ms={gap_cpu:.3} peak_gap_wait_ms={gap_wait:.3} peak_setup_ms={prepare:.3} peak_simulate_ms={physics:.3} peak_sync_ms={publish:.3} peak_input_ms={input:.3} peak_output_ms={output:.3} peak_drain_ms={drain:.3} moves={} min_moves={} swings={} min_swings={} max_join_frames={} peak_backlog={} corrections={} chunks={} resident={} entities={} max_cramming={} light_pending={} setup_ms={setup:.5} simulate_ms={simulate:.5} sync_ms={sync:.5} events_ms={events:.5} entities_ms={entities:.5} audio_ms={audio:.5} vitals_ms={vitals:.5} encode_ms={encode:.5} fanout_ms={fanout:.5}",
        peers.len(),
        views.len(),
        simulation.min(VIEW),
        times.iter().sum::<f64>() / n.max(1) as f64,
        percentile(50),
        percentile(95),
        percentile(99),
        percentile(100),
        n as f64 / elapsed.max(1e-6),
        clock.count,
        clock.count as f64 / clock.total.as_secs_f64().max(1e-6),
        clock.worst.as_secs_f64() * 1e3,
        clock.slow,
        clock.swing_ticks,
        peers.iter().map(|p| p.moves).sum::<u64>(),
        peers.iter().map(|p| p.moves).min().unwrap_or(0),
        peers.iter().map(|p| p.swings).sum::<u64>(),
        peers.iter().map(|p| p.swings).min().unwrap_or(0),
        peers.iter().map(|p| p.join_frames).max().unwrap_or(0),
        peers.iter().map(|p| p.peak_backlog).max().unwrap_or(0),
        world.streams.corrections,
        world.streams.generated,
        state.store().loaded_chunks(),
        rt.dim_runtime(DIM).entities.entities().len(),
        rt.rule_i32("max_entity_cramming"),
        u8::from(state.pending_stream_light().is_some()),
    );
}

#[test]
#[ignore = "isolated loopback child of tools/performance/socket_load.py"]
fn socket_benchmark_server() -> Check<()> {
    let mode = std::env::var("IRONLEAF_BENCHMARK")?;
    let distant = match mode.as_str() {
        "shared" | "boot" | "cold" => false,
        "regions" => true,
        _ => return Err("unknown benchmark mode".into()),
    };
    let cold = mode == "cold";
    let view = if cold { 12 } else { VIEW };
    let roster = (1..=MAX_BOTS)
        .map(|i| {
            let id = format!("{i:02x}").repeat(16);
            format!(
                "{}-{}-{}-{}-{}",
                &id[..8],
                &id[8..12],
                &id[12..16],
                &id[16..20],
                &id[20..]
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let cfg = RailwayConfig::from_uuid_sources(None, Some(&roster))
        .map_err(diagnostic)?
        .with_world_mode(crate::railway_config::RailwayWorldMode::OverworldMultiplayer)
        .with_world_seed(if cold { 0 } else { 42 });
    assert!(cfg.region_save_dir().is_none());
    let cap = if cold { 1 } else { usize::from(MAX_BOTS) };
    let bootstrap = if cold { 0 } else { 2 };
    let coordinator = MultiplayerWorldCoordinator::open_for_streaming(
        &cfg,
        YardPolicy::Material64,
        view,
        bootstrap,
        cap,
    )
    .map_err(diagnostic)?;
    // The wire contract advertises at most 64 slots. Beyond that, only this
    // in-memory coordinator accepts extra synthetic sessions for stress data.
    let advertised = cap.min(DEFAULT_MAX_PLAYERS);
    let mut world =
        MultiplayerWorld::open_with_coordinator(&cfg, advertised, view, Box::new(coordinator))?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    // Drive the bounded, blocking setup exchange outside the world loop.
    // There is only one setup thread and at most 16 outstanding sockets
    // across both channels, including the one currently being configured.
    let (setup, incoming) = mpsc::sync_channel::<TcpStream>(16);
    let (complete, admissions) = mpsc::sync_channel(16);
    let login = thread::Builder::new().spawn(move || {
        while let Ok(mut tcp) = incoming.recv() {
            let outcome = login_peer(&mut tcp).map(|index| (tcp, index));
            if complete.send(outcome).is_err() {
                break;
            }
        }
    })?;
    let mut pending = 0;
    let (tx, rx) = mpsc::sync_channel(4);
    thread::spawn(move || {
        for line in std::io::stdin()
            .lock()
            .take(4096)
            .lines()
            .map_while(Result::ok)
        {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let port = listener.local_addr()?.port();
    println!("PERF ready port={port}");
    let mut arrival = None;
    let mut probed = false;
    let mut peers = Vec::<Peer>::new();
    let start = Instant::now();
    let mut clock = TickClock {
        wake_us: wake_probe()?,
        scheduler: None,
        next: start,
        previous: None,
        ticks: VecDeque::with_capacity(100),
        total: Duration::ZERO,
        count: 0,
        worst: Duration::ZERO,
        previous_work: Duration::ZERO,
        worst_work: Duration::ZERO,
        worst_scheduler: None,
        slow: 0,
        swing_ticks: 0,
        peaks: [Duration::ZERO; 8],
    };
    let mut waiting = None;
    while start.elapsed() < Duration::from_secs(900) {
        match rx.try_recv() {
            Ok(cmd) if cmd == "stop" => {
                if pending != 0 {
                    return Err("shutdown during login".into());
                }
                drop(setup);
                login.join().map_err(|_| "login thread panicked")?;
                for peer in &peers {
                    let _ = peer.tcp.shutdown(std::net::Shutdown::Write);
                    world.remove_player(peer.id);
                }
                world.coordinator.shutdown().map_err(diagnostic)?;
                return Ok(());
            }
            Ok(cmd) if cmd == "ramp" => {
                clock.reset_sample();
                world.streams.timing = Default::default();
                println!("PERF ramp");
            }
            Ok(cmd) if cmd == "begin" => {
                clock.reset_sample();
                world.streams.timing = Default::default();
                for peer in &mut peers {
                    peer.moves = 0;
                    peer.swings = 0;
                    peer.peak_backlog = 0;
                }
                println!("PERF begin");
            }
            Ok(cmd) if cmd == "sample" => report(&world, &peers, &clock),
            Err(mpsc::TryRecvError::Empty) => {}
            _ => return Err("lost benchmark controller".into()),
        }
        clock.run_due(&mut world, &mut peers)?;
        if pending < 16 {
            match listener.accept() {
                Ok((_, _)) if !probed => probed = true,
                Ok((tcp, _)) if peers.len() + pending < cap && mode != "boot" => {
                    setup.try_send(tcp).map_err(|_| "login queue full")?;
                    pending += 1;
                }
                Ok(_) => return Err("unexpected connection".into()),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        }
        let admission = Instant::now();
        if waiting.is_none() {
            match admissions.try_recv() {
                Ok(result) => waiting = Some(result?),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => return Err("login thread stopped".into()),
            }
        }
        if let Some((tcp, index)) = waiting.take() {
            // Synthetic profiles always join at spawn. Like the shipping
            // listener, wait for the initial halo before synchronous encoding.
            let center =
                ironleaf_world::chunk_position(world.coordinator.runtime().default_spawn_pos);
            if !peers.is_empty() && !world.prepare_inner(DIM, center, 1)? {
                waiting = Some((tcp, index));
            } else {
                pending -= 1;
                let mut peer = Peer::admit(tcp, index, &mut world, distant).inspect_err(|e| {
                    eprintln!("admission failed after {} clients: {e}", peers.len());
                })?;
                if cold {
                    let [x, y, z] = destination();
                    check_square(&world, false);
                    let before = world.streams.generated;
                    let t0 = Instant::now();
                    world.teleport_player_to(peer.id, DIM, x, y, z, 0., 0.);
                    arrival = Some((t0, before));
                }
                // Match the Play task's first write immediately after
                // admission, before returning to the shared tick timer.
                peer.flush(&mut world)?;
                peers.push(peer);
            }
        }
        clock.peaks[1] = clock.peaks[1].max(admission.elapsed());
        // Return to the timer between bounded I/O batches. Continue the
        // sweep at the next peer even when a tick becomes due mid-pass.
        let mut first = 0;
        while first < peers.len() {
            clock.run_due(&mut world, &mut peers)?;
            let io = Instant::now();
            for peer in peers.iter_mut().skip(first).take(16) {
                peer.pump(&mut world, &mut clock).inspect_err(|e| {
                    eprintln!("peer {} at tick {}: {e}", peer.id, world.world_tick);
                })?;
                first += 1;
                if io.elapsed() >= SOCKET_SLICE {
                    break;
                }
            }
            clock.peaks[2] = clock.peaks[2].max(io.elapsed());
        }
        if let Some((t0, before)) = arrival {
            let p = &world.players[&peers[0].id];
            if p.sent_chunks.len() == 625 && p.pending_chunks.is_empty() && !p.chunk_flow.waiting()
            {
                let ms = t0.elapsed().as_secs_f64() * 1000.;
                let generated = world.streams.generated - before;
                assert!(generated >= 729);
                assert!(peers[0].loaded && p.pending_teleport_id.is_none());
                check_square(&world, true);
                let state = world.coordinator.runtime().dimensions.dimension(DIM);
                assert!(state.pending_stream_light().is_none());
                println!(
                    "PERF delivered ms={ms:.3} generated={generated} corrections={}",
                    world.streams.corrections
                );
                arrival = None;
            }
        }
        clock.run_due(&mut world, &mut peers)?;
        let stream = Instant::now();
        let retry = !peers.is_empty()
            && world.poll_stream_burst().inspect_err(|e| {
                eprintln!("streaming at tick {} failed: {e}", world.world_tick);
            })?;
        clock.peaks[3] = clock.peaks[3].max(stream.elapsed());
        let idle = Instant::now();
        if retry {
            thread::yield_now();
        } else {
            let pause = Duration::from_millis(1);
            if peers.is_empty() {
                thread::sleep(pause);
            } else {
                thread::sleep(pause.min(clock.next.saturating_duration_since(Instant::now())));
            }
        }
        clock.peaks[4] = clock.peaks[4].max(idle.elapsed());
    }
    Err("benchmark time budget exhausted".into())
}

fn configure(tcp: &mut TcpStream, port: u16, index: u8, view: i32) -> Check<()> {
    settings(tcp)?;
    write_login(tcp, 0, &handshake(port))?;
    let name = format!("Load{index:03}");
    let hello = ServerboundLogin::Hello {
        name: &name,
        profile_id: [index; 16],
    };
    let data = login::encode_serverbound(&hello, LOGIN).map_err(diagnostic)?;
    write_login(tcp, 0, &data)?;
    let raw = read_one(tcp, SMALL)?;
    let packet = decode_uncompressed(&raw, SMALL)
        .map_err(diagnostic)?
        .ok_or("compression")?;
    if packet.id != 3 || packet.payload != [128, 2] {
        return Err("expected compression at 256".into());
    }
    let raw = read_one(tcp, SMALL)?;
    let finish = decode_compressed(&raw, COMPRESSION_THRESHOLD, SMALL)
        .map_err(diagnostic)?
        .ok_or("login finished")?;
    if finish.id != 2 {
        return Err("login failed".into());
    }
    tcp.write_all(&encode_play_frame(3, &[])?)?;
    let mut info = *b"\x05en_us\x08\x00\x01\x7f\x01\x00\x01\x00";
    info[6] = u8::try_from(view)?;
    tcp.write_all(&encode_play_frame(0, &info)?)?;
    for _ in 0..1024 {
        let raw = read_one(tcp, wire_frame_limits())?;
        let packet = decode_compressed(&raw, COMPRESSION_THRESHOLD, wire_frame_limits())
            .map_err(diagnostic)?
            .ok_or("configuration")?;
        match packet.id {
            0x0f => tcp.write_all(&encode_play_frame(7, &packet.payload)?)?,
            3 => {
                tcp.write_all(&encode_play_frame(3, &[])?)?;
                return Ok(());
            }
            _ => {}
        }
    }
    Err("configuration incomplete".into())
}

fn play(packet: &ServerboundMultiplayer) -> Check<Vec<u8>> {
    let bytes = multiplayer_packets::encode_serverbound(packet).map_err(diagnostic)?;
    Ok(encode_play_frame(packet.id(), &bytes)?)
}

fn drive_client(port: u16, index: u8, distant: bool, cold: bool) -> Check<()> {
    let mut tcp = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    let view = if cold { 12 } else { VIEW };
    let expected = (view * 2 + 1).pow(2) as usize;
    configure(&mut tcp, port, index, view)?;
    tcp.set_read_timeout(Some(Duration::from_millis(5)))?;
    let mut chunks = BTreeSet::new();
    let mut ready = false;
    let mut origin: Option<[f64; 3]> = None;
    let mut joined = false;
    let mut angle = (0.37 * f64::from(index - 1)) % std::f64::consts::TAU;
    let mut input = Vec::new();
    let mut bytes = [0; 64 * 1024];
    let start = Instant::now();
    let mut next = start;
    while start.elapsed() < Duration::from_secs(900) {
        let now = Instant::now();
        if let Some([x, y, z]) = origin
            && now >= next
        {
            angle += 0.06;
            let mut frame = play(&ServerboundMultiplayer::MovePlayerPosRot {
                x: x + 0.1 * angle.cos(),
                y,
                z: z + 0.1 * angle.sin(),
                y_rot: angle.to_degrees() as f32,
                x_rot: 0.,
                on_ground: true,
                horizontal_collision: false,
            })?;
            frame.extend_from_slice(&play(&ServerboundMultiplayer::Swing)?);
            tcp.write_all(&frame)?;
            next += TICK_INTERVAL;
            if next <= now {
                next = now + TICK_INTERVAL;
            }
        }
        // A packet still wakes the reader immediately. Otherwise wake
        // for the next input deadline, not ten times per idle tick.
        if origin.is_some() {
            let wait = next.saturating_duration_since(Instant::now());
            tcp.set_read_timeout(Some(wait.max(Duration::from_millis(1))))?;
        }
        match tcp.read(&mut bytes) {
            Ok(0) => return Ok(()),
            Ok(n) => input.extend_from_slice(&bytes[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.into()),
        }
        let limits = wire_frame_limits();
        if input.len() > limits.maximum_body_bytes + 5 + bytes.len() {
            return Err("client frame backlog".into());
        }
        let mut used = 0;
        while used < input.len() {
            let Some(p) = decode_compressed(&input[used..], COMPRESSION_THRESHOLD, limits)
                .map_err(diagnostic)?
            else {
                break;
            };
            used += p.consumed;
            match p.id {
                multiplayer_packets::CLIENTBOUND_LOGIN_ID => joined = true,
                multiplayer_packets::CLIENTBOUND_PLAYER_POSITION_ID => {
                    let ClientboundMultiplayer::PlayerPosition { id, change, .. } =
                        multiplayer_packets::decode_clientbound(p.id, &p.payload)
                            .map_err(diagnostic)?
                    else {
                        return Err("expected teleport".into());
                    };
                    let [x, y, z] = change.position;
                    tcp.write_all(&play(&ServerboundMultiplayer::AcceptTeleportation {
                        id,
                        x,
                        y,
                        z,
                        y_rot: change.y_rot,
                        x_rot: change.x_rot,
                    })?)?;
                    let (rx, rz) = region(index);
                    let at_target = if cold {
                        change.position == destination()
                    } else {
                        !distant || [x, y, z] == [f64::from(rx) + 0.5, 120., f64::from(rz) + 0.5]
                    };
                    if origin.is_none() && at_target {
                        tcp.write_all(&play(&ServerboundMultiplayer::PlayerLoaded)?)?;
                        origin = Some(change.position);
                        next = Instant::now();
                    }
                }
                multiplayer_packets::CLIENTBOUND_CHUNK_BATCH_FINISHED_ID => {
                    tcp.write_all(&encode_play_frame(
                        multiplayer_packets::SERVERBOUND_CHUNK_BATCH_RECEIVED_ID,
                        &16_f32.to_be_bytes(),
                    )?)?;
                }
                multiplayer_packets::CLIENTBOUND_KEEP_ALIVE_ID => tcp.write_all(
                    &encode_play_frame(multiplayer_packets::SERVERBOUND_KEEP_ALIVE_ID, &p.payload)?,
                )?,
                multiplayer_packets::CLIENTBOUND_LEVEL_CHUNK_WITH_LIGHT_ID if !ready => {
                    let pos = p.payload.get(..8).ok_or("empty chunk")?;
                    let x = i32::from_be_bytes(pos[..4].try_into()?);
                    let z = i32::from_be_bytes(pos[4..].try_into()?);
                    if chunks.len() > 2 * expected {
                        return Err("view grew beyond fixture bound".into());
                    }
                    chunks.insert((x, z));
                }
                multiplayer_packets::CLIENTBOUND_DISCONNECT_ID => return Err("disconnected".into()),
                _ => {}
            }
        }
        input.drain(..used);
        if !ready
            && joined
            && chunks.len() >= expected
            && let Some([x, _, z]) = origin
        {
            let cx = (x.floor() as i32).div_euclid(16);
            let cz = (z.floor() as i32).div_euclid(16);
            if (-view..=view)
                .all(|dx| (-view..=view).all(|dz| chunks.contains(&(cx + dx, cz + dz))))
            {
                println!("PERF bot id={index} chunks={expected}");
                ready = true;
            }
        }
    }
    Err("client time budget exhausted".into())
}

#[test]
#[ignore = "isolated loopback child of tools/performance/socket_load.py"]
fn socket_benchmark_clients() -> Check<()> {
    let port = std::env::var("IRONLEAF_LOAD_PORT")?.parse::<u16>()?;
    let first = std::env::var("IRONLEAF_LOAD_FIRST")?.parse::<u8>()?;
    let count = std::env::var("IRONLEAF_LOAD_COUNT")?.parse::<u8>()?;
    let mode = std::env::var("IRONLEAF_BENCHMARK")?;
    let cold = mode == "cold";
    let distant = mode == "regions";
    if first == 0 || !(1..=50).contains(&count) || first.saturating_add(count) > MAX_BOTS + 1 {
        return Err("invalid client range".into());
    }
    let mut handles = Vec::new();
    for index in first..first + count {
        handles.push(thread::Builder::new().spawn(move || {
            let result = drive_client(port, index, distant, cold);
            if let Err(ref e) = result {
                eprintln!("PERF client_error id={index} cause={e}");
            }
            result
        })?);
        thread::sleep(Duration::from_millis(25));
    }
    for handle in handles {
        handle.join().map_err(|_| "client panicked")??;
    }
    Ok(())
}
