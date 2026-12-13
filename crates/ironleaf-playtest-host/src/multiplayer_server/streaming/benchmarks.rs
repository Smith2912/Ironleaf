//! Opt-in wall-clock tests. Run in release mode, with one test thread.
use super::*;

#[test]
#[ignore = "wall-clock chunk streaming benchmark"]
fn stream_cold_view() -> Result<(), String> {
    stream_view(0, 201)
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
    let cfg = super::super::tests::test_config()?;
    let started = Instant::now();
    let mut world = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 12)?;
    let eid = world.admit_player([1; 16], "Test".to_owned(), Vec::new())?;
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
    let period = Duration::from_millis(50);
    let mut sent = 0;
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
        }
        world.poll_chunk_streams()?;
        let p = world.players.get_mut(&eid).ok_or("lost player")?;
        assert!(!p.pending_disconnect, "disconnected after {sent} chunks");
        sent = p.sent_chunks.len();
        p.outbound.clear();
        let keepalive = p.last_keepalive_id;
        if p.waiting_chunk_batch_ack {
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
        "herd={animals} setup={:?} chunks={sent} elapsed={elapsed:?} ticks={n} tps={:.2} tick_p50={:?} tick_p99={:?} tick_max={:?} gap_p99={:?} gap_max={:?} stream_max={:?} entities={}",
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
