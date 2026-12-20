//! Opt-in wall-clock tests. Run in release mode, with one test thread.
use super::*;

mod socket_load;

#[test]
#[ignore = "one idle warm-up, then two 25x25 joins with 75 ms acknowledgement delay"]
fn stream_warm_view() -> Result<(), String> {
    let cfg = super::super::tests::test_config()?;
    let mut world = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 12)?;
    let dim = VanillaDimensionId::Overworld;
    let rt = world.coordinator.runtime_mut();
    rt.spawn_mob(dim, EntityTypeId::COW, [6.5, 75., 8.5])
        .map_err(|e| format!("{e:?}"))?;
    let before = rt.to_checkpoint_v3(1).map_err(|e| format!("{e:?}"))?;
    let start = Instant::now();
    world.begin_idle_view();
    assert!(world.warming_view());
    while world.warming_view() {
        assert!(start.elapsed() < Duration::from_secs(180));
        world.poll_chunk_streams()?;
        std::thread::sleep(Duration::from_millis(1));
    }
    let elapsed = start.elapsed();
    let rt = world.coordinator.runtime();
    let after = rt.to_checkpoint_v3(1).map_err(|e| format!("{e:?}"))?;
    assert!(before == after, "idle terrain changed the checkpoint");
    let state = rt.dimensions.dimension(dim);
    assert!(!state.is_mob_ticking(rt.default_spawn_pos));
    eprintln!(
        "idle_prepare_ms={} generated={} checkpoint_unchanged=true",
        elapsed.as_millis(),
        world.streams.generated
    );

    // A cached packet must not mask a later edit.
    let center = ironleaf_world::chunk_position(rt.default_spawn_pos);
    let mut block = rt.default_spawn_pos;
    block.y = 160;
    let old = world.stage_chunk_frame(center)?;
    let stone = vanilla_blocks::default_state_by_name("stone").ok_or("stone")?;
    world
        .coordinator
        .runtime_mut()
        .set_block(dim, block, stone)
        .map_err(|e| format!("{e:?}"))?;
    assert!(old != world.stage_chunk_frame(center)?);

    let generated = world.streams.generated;
    for serial in [true, false] {
        let start = Instant::now();
        let id = world.admit_player([1; 16], "Test".to_owned(), Vec::new())?;
        let join = start.elapsed();
        let viewer = world.players.get_mut(&id).ok_or("viewer")?;
        assert_eq!(viewer.sent_chunks.len(), 9);
        viewer.chunk_flow.stop_and_wait = serial;
        viewer.outbound.clear();
        let teleport = viewer.pending_teleport_id.ok_or("teleport")?;
        world.handle_accept_teleportation(id, teleport, None);
        world.handle_client_packet(id, multiplayer_packets::SERVERBOUND_PLAYER_LOADED_ID, &[]);
        let delay = Duration::from_millis(75);
        let mut deadlines = VecDeque::from([Instant::now() + delay]);
        let mut next = Instant::now();
        let mut first_201 = None;
        let mut peak = 0;
        let mut sent = 9;
        let mut ticks = 0;
        while sent < 625 {
            let now = Instant::now();
            assert!(start.elapsed() < Duration::from_secs(60));
            while deadlines.front().is_some_and(|&at| at <= now) {
                deadlines.pop_front();
                world.handle_client_packet(id, 0x0b, &16_f32.to_be_bytes());
            }
            if now >= next {
                world.step_world_tick()?;
                ticks += 1;
                next += Duration::from_millis(50);
            }
            world.poll_chunk_streams()?;
            let p = world.players.get_mut(&id).ok_or("lost viewer")?;
            assert!(!p.pending_disconnect);
            if p.sent_chunks.len() > sent {
                assert!(p.sent_chunks.len() - sent <= STREAMING_BATCH_CHUNKS);
                deadlines.push_back(Instant::now() + delay);
                sent = p.sent_chunks.len();
                if sent >= 201 {
                    first_201.get_or_insert(start.elapsed().as_millis());
                }
            }
            assert_eq!(deadlines.len(), p.chunk_flow.outstanding.len());
            peak = peak.max(deadlines.len());
            p.outbound.clear();
            std::thread::sleep(Duration::from_millis(1));
        }
        let elapsed = start.elapsed();
        assert_eq!(peak, if serial { 1 } else { PIPELINE_BATCHES });
        assert_eq!(world.streams.generated, generated);
        assert_eq!(world.streams.corrections, 0);
        eprintln!(
            "warm serial={serial} join_us={} first201_ms={first_201:?} all625_ms={} ack_ms=75 peak={peak} ticks={ticks}",
            join.as_micros(),
            elapsed.as_millis()
        );
        world.remove_player(id);
    }
    Ok(())
}

#[test]
#[ignore = "wall-clock chunk streaming benchmark"]
fn stream_cold_view() -> Result<(), String> {
    stream_view(0, 201)
}

#[test]
#[ignore = "single player moving to an entirely unexplored 25x25 view"]
fn stream_unexplored_view() -> Result<(), String> {
    let cfg = super::super::tests::test_config()?;
    let mut world = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 12)?;
    let id = world.admit_player([1; 16], "Test".to_owned(), Vec::new())?;
    let dim = VanillaDimensionId::Overworld;
    world.handle_accept_teleportation(id, 1, None);
    world.handle_client_packet(id, multiplayer_packets::SERVERBOUND_PLAYER_LOADED_ID, &[]);
    world.handle_client_packet(id, 0x0b, &16_f32.to_be_bytes());
    let center = ChunkPos { x: 412, z: -300 };
    let store = world
        .coordinator
        .runtime()
        .dimensions
        .dimension(dim)
        .store();
    for z in center.z - 13..=center.z + 13 {
        for x in center.x - 13..=center.x + 13 {
            assert!(!store.is_loaded(ChunkPos { x, z }));
        }
    }

    // Include the teleport, all 729 terrain jobs (625 + lighting halo),
    // simulation, edit replay and compression. No idle preparation.
    let before = world.streams.generated;
    let prepared = |w: &MultiplayerWorld| {
        w.coordinator
            .runtime()
            .overworld
            .adapter
            .as_ref()
            .map_or(0, |a| a.prepared_frame_hits())
    };
    let hits = prepared(&world);
    let start = Instant::now();
    let x = f64::from(center.x * 16) + 8.5;
    let z = f64::from(center.z * 16) + 8.5;
    world.teleport_player_to(id, dim, x, 135., z, 0., 0.);
    if let Some(tid) = world.players[&id].pending_teleport_id {
        world.handle_accept_teleportation(id, tid, None);
    }
    assert_eq!(world.players[&id].center_chunk, center);
    let mut next = start;
    let mut ticks = Vec::new();
    let mut milestones = [None; 4];
    let mut first_install = None;
    let mut last_install = Duration::ZERO;
    let mut poll_time = Duration::ZERO;
    let mut sleep_time = Duration::ZERO;
    let mut polls = 0_usize;
    let mut lighting_polls = 0_usize;
    while start.elapsed() < Duration::from_secs(180) {
        let now = Instant::now();
        if now >= next {
            world.step_world_tick()?;
            ticks.push(now.elapsed());
            next += Duration::from_millis(50);
            if next <= now {
                next = now + Duration::from_millis(50);
            }
        }
        let previous = world.streams.generated;
        let poll = Instant::now();
        world.poll_chunk_streams()?;
        poll_time += poll.elapsed();
        polls += 1;
        if previous != world.streams.generated {
            last_install = start.elapsed();
            first_install.get_or_insert(last_install);
        }
        let state = world.coordinator.runtime().dimensions.dimension(dim);
        lighting_polls += usize::from(state.pending_stream_light().is_some());
        let p = world.players.get_mut(&id).ok_or("player dropped")?;
        assert!(!p.pending_disconnect);
        for (time, count) in milestones.iter_mut().zip([1, 9, 201, 625]) {
            if p.sent_chunks.len() >= count {
                time.get_or_insert(start.elapsed());
            }
        }
        if milestones[3].is_some() {
            break;
        }
        p.outbound.clear();
        let keepalive = p.last_keepalive_id;
        if p.chunk_flow.waiting() {
            world.handle_client_packet(id, 0x0b, &16_f32.to_be_bytes());
        }
        if let Some(k) = keepalive {
            world.handle_client_packet(id, 0x1c, &k.to_be_bytes());
        }
        let pause = Instant::now();
        std::thread::sleep(Duration::from_millis(1));
        sleep_time += pause.elapsed();
    }
    let elapsed = start.elapsed();
    let generated = world.streams.generated - before;
    // Terrain workers also run during these waits. Sleeping time is not
    // an estimate of the gain from removing the scheduler delay.
    eprintln!(
        "cold timeline cores={} first_install={first_install:?} last_install={last_install:?} polls={polls} lighting_pending={lighting_polls} poll_wall={poll_time:?} sleep_wall={sleep_time:?} tick_wall={:?} frame_wall={:?} prepared_hits={}",
        std::thread::available_parallelism().map_or(1, |n| n.get()),
        ticks.iter().sum::<Duration>(),
        world.streams.frame_wall,
        prepared(&world).saturating_sub(hits)
    );
    ticks.sort_unstable();
    let n = ticks.len();
    eprintln!(
        "unexplored streaming at_1_9_201_625={milestones:?} generated={generated} tps={:.2} tick_p99={:?} max_slice={:?}",
        n as f64 / elapsed.as_secs_f64(),
        ticks[n * 99 / 100],
        world.streams.max_slice
    );
    let viewer = &world.players[&id];
    assert_eq!(viewer.sent_chunks.len(), 625);
    assert!(viewer.pending_chunks.is_empty());
    assert!(generated >= 729);
    let state = world.coordinator.runtime().dimensions.dimension(dim);
    assert!(state.pending_stream_light().is_none());
    for z in center.z - 13..=center.z + 13 {
        for x in center.x - 13..=center.x + 13 {
            let pos = ChunkPos { x, z };
            assert!(state.store().is_loaded(pos));
            if x.abs_diff(center.x).max(z.abs_diff(center.z)) <= 12 {
                assert!(viewer.sent_chunks.contains(&pos));
            }
        }
    }
    // Compare only after the normal measured view has completed.
    if std::env::var_os("IRONLEAF_COMPARE_CODEC").is_some() {
        let mut corpus = Vec::with_capacity(625);
        for z in center.z - 12..=center.z + 12 {
            for x in center.x - 12..=center.x + 12 {
                let frame = world.stage_chunk_frame_in_dim(dim, ChunkPos { x, z })?;
                let packet = ironleaf_wire::frame::decode_compressed(
                    &frame,
                    COMPRESSION_THRESHOLD,
                    wire_frame_limits(),
                )
                .map_err(|e| format!("{e:?}"))?
                .ok_or("truncated chunk")?;
                assert_eq!(
                    packet.id,
                    multiplayer_packets::CLIENTBOUND_LEVEL_CHUNK_WITH_LIGHT_ID
                );
                assert!(packet.payload.len() < 128 * 1024);
                let (prefix, len) = encode_varint(packet.id);
                let mut body = Vec::with_capacity(len + packet.payload.len());
                body.extend_from_slice(&prefix[..len]);
                body.extend_from_slice(&packet.payload);
                corpus.push(body);
            }
        }
        use ironleaf_wire::zlib::{compress_bounded, decompress_zlib};
        for limit in [32, 16, 8, 4, 2, 2, 4, 8, 16, 32] {
            let start = Instant::now();
            let packets: Vec<_> = corpus
                .iter()
                .map(|body| compress_bounded(body, limit))
                .collect::<Result<_, _>>()
                .map_err(|e| format!("{e:?}"))?;
            let wall = start.elapsed();
            let bytes: usize = packets.iter().map(Vec::len).sum();
            eprintln!("codec limit={limit} bytes={bytes} elapsed={wall:?}");
            for (packet, source) in packets.iter().zip(&corpus) {
                let check = decompress_zlib(packet, source.len()).map_err(|e| format!("{e:?}"))?;
                assert!(check == *source);
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "cold 25x25 control with no preexisting herd"]
fn stream_full_cold_view() -> Result<(), String> {
    stream_trial(0, 625, true)?;
    stream_trial(0, 625, false)
}

#[test]
#[ignore = "wall-clock chunk streaming benchmark with an existing herd"]
fn stream_crowded_view() -> Result<(), String> {
    stream_view(300, 201)
}

#[test]
#[ignore = "full radius-12 view under the shard entity limit"]
fn stream_full_view_at_entity_limit() -> Result<(), String> {
    stream_view(
        ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD,
        625,
    )
}

fn stream_view(animals: usize, target: usize) -> Result<(), String> {
    stream_trial(animals, target, false)
}

fn stream_trial(animals: usize, target: usize, serial: bool) -> Result<(), String> {
    let cfg = super::super::tests::test_config()?;
    let started = Instant::now();
    let mut world = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 12)?;
    world.streams.serial_control = serial;
    let eid = world.admit_player([1; 16], "Test".to_owned(), Vec::new())?;
    assert_eq!(world.streams.queues.iter().all(VecDeque::is_empty), serial);
    world.handle_accept_teleportation(eid, 1, None);
    world.handle_client_packet(eid, multiplayer_packets::SERVERBOUND_PLAYER_LOADED_ID, &[]);
    let player = world.players.get(&eid).ok_or("missing player")?;
    let dim = player.dimension;
    let [x, y, z] = player.position;
    for i in 0..animals {
        let pos = [
            x + (i % 20) as f64 * 2.0 - 20.0,
            y + 1.0,
            z + (i / 20) as f64 * 2.0 - 15.0,
        ];
        world
            .coordinator
            .runtime_mut()
            .spawn_mob(dim, EntityTypeId::COW, pos)
            .map_err(|e| format!("{e:?}"))?;
    }
    let start = Instant::now();
    let mut last = start;
    let mut next = start;
    let mut gaps = Vec::new();
    let mut ticks = Vec::new();
    let mut streams_over_50ms = 0usize;
    let period = Duration::from_millis(50);
    let mut sent = 0;
    let generated_before = world.streams.generated;
    let mut first_install = None;
    let mut first_201 = None;
    while sent < target && start.elapsed() < Duration::from_secs(180) {
        let now = Instant::now();
        if now >= next {
            gaps.push(now - last);
            last = now;
            next += period;
            if next <= now {
                next = now + period;
            }
            let offset = if ticks.len() % 2 == 0 { 0.1 } else { 0.0 };
            world.handle_movement(
                eid,
                Movement {
                    position: Some([x + offset, y, z]),
                    rotation: None,
                    flags: 1,
                },
            );
            world.handle_movement(
                eid,
                Movement {
                    position: None,
                    rotation: Some([ticks.len() as f32 % 360.0, 0.0]),
                    flags: 1,
                },
            );
            world.step_world_tick()?;
            ticks.push(now.elapsed());
            let expected = [x + offset, y, z];
            assert_eq!(world.players[&eid].position, expected);
            assert_eq!(
                world.coordinator.runtime().players[&[1; 16]].position,
                expected
            );
            assert_eq!(
                world
                    .coordinator
                    .player(&[1; 16])
                    .ok_or("missing shard player")?
                    .position,
                expected
            );
        }
        let polled = Instant::now();
        world.poll_chunk_streams()?;
        if first_install.is_none() && world.streams.generated > generated_before {
            first_install = Some(start.elapsed());
        }
        streams_over_50ms += usize::from(polled.elapsed() >= Duration::from_millis(50));
        let p = world.players.get_mut(&eid).ok_or("lost player")?;
        assert!(!p.pending_disconnect, "disconnected after {sent} chunks");
        sent = p.sent_chunks.len();
        if sent >= 201 && first_201.is_none() {
            first_201 = Some(start.elapsed());
        }
        p.outbound.clear();
        let keepalive = p.last_keepalive_id;
        if p.chunk_flow.waiting() {
            world.handle_client_packet(eid, 0x0b, &16_f32.to_be_bytes());
        }
        if let Some(id) = keepalive {
            world.handle_client_packet(eid, 0x1c, &id.to_be_bytes());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let elapsed = start.elapsed();
    gaps.sort_unstable();
    ticks.sort_unstable();
    let n = ticks.len();
    assert!(n > 0);
    let entities = world
        .coordinator
        .runtime()
        .dim_runtime(dim)
        .entities
        .entities();
    eprintln!(
        "serial={serial} first_install={first_install:?} first_201={first_201:?} herd={animals} setup={:?} chunks={sent} elapsed={elapsed:?} ticks={n} tps={:.2} tick_p50={:?} tick_p99={:?} tick_max={:?} gap_p99={:?} gap_max={:?} stream_max={:?} streams_over_50ms={streams_over_50ms} entities={}",
        start - started,
        n as f64 / elapsed.as_secs_f64(),
        ticks[n / 2],
        ticks[n * 99 / 100],
        ticks[n - 1],
        gaps[n * 99 / 100],
        gaps[n - 1],
        world.streams.max_slice,
        entities.len()
    );
    assert!(sent >= target);
    assert_eq!(world.streams.corrections, 0);
    Ok(())
}

// Exercise the network movement handlers and both simulation layers while
// the two players request different, overlapping streams of cold terrain.
#[test]
#[ignore = "two players crossing eight chunk borders with a mixed herd"]
fn sprint_two_clients() -> Result<(), String> {
    let cfg = super::super::tests::test_config()?;
    let mut world = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 12)?;
    let dim = VanillaDimensionId::Overworld;
    let runner = world.admit_player([1; 16], "Runner".to_owned(), Vec::new())?;
    let walker = world.admit_player([2; 16], "Walker".to_owned(), Vec::new())?;
    // A flat path above the forest isolates position corrections from
    // collisions. These changes exist only inside the benchmark runtime.
    let stone = vanilla_blocks::default_state_by_name("stone").ok_or("missing stone")?;
    let runtime = world.coordinator.runtime_mut();
    for z in 0..=9 {
        let chunk = ChunkPos { x: 3, z };
        runtime
            .ensure_chunk(dim, chunk)
            .map_err(|e| e.to_string())?;
        let state = runtime.dimensions.dimension_mut(dim);
        for x in 48..53 {
            for z in z * 16..(z + 1) * 16 {
                state
                    .set_block_raw(BlockPos { x, y: 119, z }, stone)
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        state.recompute_light_with_neighbors(chunk);
    }
    let herd = [
        EntityTypeId::HORSE,
        EntityTypeId::PIG,
        EntityTypeId::COW,
        EntityTypeId::CHICKEN,
    ];
    for i in 0..300 {
        let pos = [
            24.5 + 2.0 * (i % 20) as f64,
            71.0,
            1.5 + 2.0 * (i / 20) as f64,
        ];
        runtime
            .spawn_mob(dim, herd[i % herd.len()], pos)
            .map_err(|e| e.to_string())?;
    }
    let clients = [
        (runner, [1; 16], 48.607, 0.28),
        (walker, [2; 16], 51.5, 0.21),
    ];
    for (id, _, x, _) in clients {
        world.handle_accept_teleportation(id, 1, None);
        world.handle_client_packet(id, multiplayer_packets::SERVERBOUND_PLAYER_LOADED_ID, &[]);
        world.teleport_player_to(id, dim, x, 120.0, 7.3, 0.0, 0.0);
        let tid = world.players[&id]
            .pending_teleport_id
            .ok_or("missing teleport")?;
        world.handle_accept_teleportation(id, tid, None);
        world.handle_client_packet(id, 0x0b, &16_f32.to_be_bytes());
    }
    let start = Instant::now();
    let mut next = start;
    let mut ack = [start; 2];
    let mut ticks = Vec::new();
    let mut streams_over_50ms = 0usize;
    let mut previous = start;
    let mut longest_gap = Duration::ZERO;
    let mut last = [None; 2];
    let mut windows = [0; 2];
    while start.elapsed() < Duration::from_secs(180) {
        let now = Instant::now();
        if now >= next {
            longest_gap = longest_gap.max(now.duration_since(previous));
            previous = now;
            next += TICK_INTERVAL;
            if next <= now {
                next = now + TICK_INTERVAL;
            }
            let tick = ticks.len() + 1;
            let positions = clients
                .map(|(_, _, x, speed)| [x, 120.0, f64::min(143.3, 7.3 + speed * tick as f64)]);
            for ((id, ..), pos) in clients.into_iter().zip(positions) {
                world.handle_movement(
                    id,
                    Movement {
                        position: Some(pos),
                        rotation: None,
                        flags: 1,
                    },
                );
                world.handle_movement(
                    id,
                    Movement {
                        position: None,
                        rotation: Some([0.0, 0.0]),
                        flags: 1,
                    },
                );
            }
            world.step_world_tick()?;
            ticks.push(now.elapsed());
            for (i, (id, uuid, ..)) in clients.into_iter().enumerate() {
                let expected = positions[i];
                assert_eq!(
                    world.coordinator.runtime().players[&uuid].position,
                    expected,
                    "runtime tick {tick}"
                );
                assert_eq!(
                    world
                        .coordinator
                        .player(&uuid)
                        .ok_or("missing shard player")?
                        .position,
                    expected,
                    "shard tick {tick}"
                );
                assert_eq!(world.players[&id].position, expected, "session tick {tick}");
                let center = world.players[&id].center_chunk;
                if last[i] != Some(center) {
                    windows[i] += 1;
                    last[i] = Some(center);
                }
            }
        }
        let polled = Instant::now();
        world.poll_chunk_streams()?;
        streams_over_50ms += usize::from(polled.elapsed() >= Duration::from_millis(50));
        for (i, (id, ..)) in clients.into_iter().enumerate() {
            let p = world.players.get_mut(&id).ok_or("lost player")?;
            assert!(!p.pending_disconnect);
            let keepalive = p.last_keepalive_id;
            p.outbound.clear();
            if p.chunk_flow.waiting() && Instant::now() >= ack[i] {
                world.handle_client_packet(id, 0x0b, &16_f32.to_be_bytes());
                ack[i] = Instant::now() + Duration::from_millis(75);
            }
            if let Some(k) = keepalive {
                world.handle_client_packet(id, 0x1c, &k.to_be_bytes());
            }
        }
        if ticks.len() > 660
            && clients
                .iter()
                .all(|(id, ..)| world.players[id].sent_chunks.len() == 625)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let elapsed = start.elapsed();
    ticks.sort_unstable();
    let n = ticks.len();
    assert!(n > 660);
    eprintln!(
        "sprint wall={elapsed:?} tps={} tick_p50={:?} p99={:?} max={:?} slice_max={:?} gap_max={longest_gap:?} streams_over_50ms={streams_over_50ms} total_frames={} corrections={} chunk_windows={windows:?}",
        n as f64 / elapsed.as_secs_f64(),
        ticks[n / 2],
        ticks[n * 99 / 100],
        ticks[n - 1],
        world.streams.max_slice,
        world.streams.sent,
        world.streams.corrections
    );
    let timing = &world.streams.timing;
    eprintln!(
        "ticks_ge_50ms={} slow_tick_prepare_us={} slow_tick_simulate_us={} slow_tick_sync_us={}",
        timing.over_budget,
        timing.prepare.as_micros(),
        timing.simulate.as_micros(),
        timing.sync.as_micros()
    );
    assert_eq!(windows, [9, 9]);
    assert_eq!(world.streams.corrections, 0);
    for (id, ..) in clients {
        assert_eq!(world.players[&id].sent_chunks.len(), 625);
    }
    Ok(())
}
