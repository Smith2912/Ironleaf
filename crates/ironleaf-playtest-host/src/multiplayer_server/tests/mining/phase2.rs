//! Regressions for independent players, dimensions and restarts.
use super::fixtures::*;
use super::*;

// Two full, disjoint 25x25 client windows and a cold teleport. No network or production access.
#[test]
#[ignore = "release-only, wall clock and up to two full view windows"]
fn simulation_separate_views() -> Result<(), String> {
    simulation_view_run(520.5)
}
#[test]
#[ignore = "overlap control for independent view windows"]
fn simulation_overlap_views() -> Result<(), String> {
    simulation_view_run(12.5)
}
fn simulation_view_run(destination_x: f64) -> Result<(), String> {
    use std::time::{Duration, Instant};
    let cfg = test_config()?;
    let mut w = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 12)?;
    let dim = VanillaDimensionId::Overworld;
    let a = w.admit_player([1; 16], "Near".into(), Vec::new())?;
    let b = w.admit_player([2; 16], "Far".into(), Vec::new())?;
    w.coordinator
        .runtime_mut()
        .set_gamerule("spawn_mobs", "false")?;
    for id in [a, b] {
        if let Some(tid) = w.players[&id].pending_teleport_id {
            w.handle_accept_teleportation(id, tid, None);
        }
        w.handle_client_packet(id, multiplayer_packets::SERVERBOUND_PLAYER_LOADED_ID, &[]);
        w.handle_client_packet(id, 0x0b, &16_f32.to_be_bytes());
    }
    w.step_world_tick()?;
    let clock = Instant::now();
    w.teleport_player_to(b, dim, destination_x, 135., 8.5, 0., 0.);
    println!(
        "views teleport_us={} center={:?}",
        clock.elapsed().as_micros(),
        w.players[&b].center_chunk
    );
    if let Some(tid) = w.players[&b].pending_teleport_id {
        w.handle_accept_teleportation(b, tid, None);
    }
    let ids = [a, b];
    let t = Instant::now();
    let mut next = t;
    let mut prev = t;
    let mut streams_over_50ms = 0usize;
    let mut gaps = Vec::new();
    let mut costs = Vec::new();
    let mut first = [None, None];
    let mut finished = [None, None];
    let mut early = [None, None];
    let mut ack = [t; 2];
    let mut player_positions = Vec::new();
    for p in ids {
        player_positions.push(w.players[&p].position);
    }
    while t.elapsed() < Duration::from_secs(235) {
        let now = Instant::now();
        if now >= next {
            gaps.push(now.duration_since(prev).as_micros());
            prev = now;
            next += Duration::from_millis(50);
            if next <= now {
                next = now + Duration::from_millis(50);
            }
            w.step_world_tick()?;
            costs.push(now.elapsed().as_micros());
        }
        let polled = Instant::now();
        w.poll_chunk_streams()?;
        streams_over_50ms += usize::from(polled.elapsed() >= Duration::from_millis(50));
        for (i, id) in ids.into_iter().enumerate() {
            let p = w.players.get_mut(&id).ok_or("player dropped")?;
            if p.pending_disconnect {
                return Err(format!("disconnected {}", p.sent_chunks.len()));
            }
            let n = p.sent_chunks.len();
            if n > 9 {
                first[i].get_or_insert(t.elapsed().as_millis());
            }
            if n >= 201 {
                early[i].get_or_insert(t.elapsed().as_millis());
            }
            if n >= 625 {
                finished[i].get_or_insert(t.elapsed().as_millis());
            }
            p.outbound.clear();
            let keepalive = p.last_keepalive_id;
            if p.chunk_flow.waiting() && Instant::now() >= ack[i] {
                w.handle_client_packet(id, 0x0b, &16_f32.to_be_bytes());
                ack[i] = Instant::now() + Duration::from_millis(75);
            }
            if let Some(k) = keepalive {
                w.handle_client_packet(id, 0x1c, &k.to_be_bytes());
            }
        }
        if finished.iter().all(Option::is_some) {
            break;
        }
        std::thread::park_timeout(Duration::from_millis(1));
    }
    let elapsed = t.elapsed();
    gaps.sort_unstable();
    costs.sort_unstable();
    let n = gaps.len();
    assert!(n > 5);
    println!(
        "views first_ms={first:?} at201_ms={early:?} at625_ms={finished:?} elapsed_ms={} n={n} tps={:.2} tick_p99_us={} tick_max_us={} gap_p99_us={} gap_max_us={} over75={} over100={} max_slice_us={} streams_over_50ms={streams_over_50ms} corrections={} generated={}",
        elapsed.as_millis(),
        n as f64 / elapsed.as_secs_f64(),
        costs[n * 99 / 100],
        costs[n - 1],
        gaps[n * 99 / 100],
        gaps[n - 1],
        gaps.iter().filter(|&&d| d > 75000).count(),
        gaps.iter().filter(|&&d| d > 100000).count(),
        w.streams.max_slice.as_micros(),
        w.streams.corrections,
        w.streams.generated
    );
    // Forty stationary world ticks allow pending work to settle.
    let mut stationary = Instant::now();
    // Two full 27×27 lighting footprints need up to 1458 distinct chunks.
    // Leave headroom for the initial window, teleport and cache turnover.
    assert!(w.streams.generated <= 1700, "excess terrain reloads");
    let old_generated = w.streams.generated;
    for _ in 0..40 {
        w.step_world_tick()?;
        stationary += Duration::from_millis(50);
        while Instant::now() < stationary {
            w.poll_chunk_streams()?;
            for id in ids {
                let p = w.players.get_mut(&id).ok_or("session")?;
                p.outbound.clear();
                let keepalive = p.last_keepalive_id;
                if p.chunk_flow.waiting() {
                    w.handle_client_packet(id, 0x0b, &16_f32.to_be_bytes());
                }
                if let Some(k) = keepalive {
                    w.handle_client_packet(id, 0x1c, &k.to_be_bytes());
                }
            }
            std::thread::park_timeout(Duration::from_millis(1));
        }
    }
    println!(
        "views stationary_40_ticks_generated={} destination_x={destination_x}",
        w.streams.generated - old_generated
    );
    assert_eq!(w.streams.generated, old_generated);
    let rt = w.coordinator.runtime();
    let store = rt.dimensions.dimension(dim).store();
    for (ix, id) in ids.into_iter().enumerate() {
        let p = &w.players[&id];
        let center = p.center_chunk;
        let mut missing = 0;
        let mut inner = 0;
        let mut adjacent = 0;
        let mut sample = None;
        for pos in p.sent_chunks.iter() {
            let r = pos.x.abs_diff(center.x).max(pos.z.abs_diff(center.z));
            if !store.is_loaded(*pos) {
                missing += 1;
                if r <= 10 {
                    inner += 1;
                }
                if r <= 1 {
                    adjacent += 1;
                }
                if sample.is_none() || r <= 10 {
                    let query = BlockPos {
                        x: pos.x * 16 + 4,
                        y: -64,
                        z: pos.z * 16 + 4,
                    };
                    sample = Some((query, w.current_block_at_in_dim(dim, query)));
                }
            }
        }
        assert_eq!(p.position, player_positions[ix]);
        assert_eq!(p.simulation_distance, 10);
        assert_eq!(p.sent_chunks.len(), 625);
        assert_eq!(inner, 0);
        assert_eq!(adjacent, 0);
        if let Some((query, block)) = sample {
            assert!(
                block.is_none(),
                "evicted terrain at {query:?} must be unavailable"
            );
        }
        println!(
            "views viewer={ix} center={center:?} sent={} pending={} loaded_store={} absent={missing} absent_r10={inner} absent_r1={adjacent} sample={sample:?} stationary={}",
            p.sent_chunks.len(),
            p.pending_chunks.len(),
            store.loaded_chunks(),
            p.position == player_positions[ix]
        );
    }
    assert_eq!(w.streams.corrections, 0);
    super::phase5::descend_after_stream(&mut w, ids)?;
    w.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[test]
fn crop_ticks_follow_players_and_stop_after_departure() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    let plots = [ChunkPos { x: 0, z: 0 }, ChunkPos { x: 3, z: 5 }];
    let farmland =
        vanilla_blocks::with_property(block("farmland")?, "moisture", "7").ok_or("farmland")?;
    let wheat = block("wheat")?;
    let crops = |chunk: ChunkPos| {
        (1..=12).flat_map(move |x| {
            (1..=12).map(move |z| BlockPos {
                x: x + chunk.x * 16,
                y: 135,
                z: z + chunk.z * 16,
            })
        })
    };
    let rt = w.coordinator.runtime_mut();
    rt.day_time = 6000;
    for chunk in plots {
        rt.ensure_chunk(DIM, chunk).map_err(|e| format!("{e:?}"))?;
        let state = rt.dimensions.dimension_mut(DIM);
        for pos in crops(chunk) {
            state
                .set_block_raw(BlockPos { y: 134, ..pos }, farmland)
                .map_err(|e| format!("{e:?}"))?;
            state
                .set_block_raw(pos, wheat)
                .map_err(|e| format!("{e:?}"))?;
        }
        state.recompute_light_with_neighbors(chunk);
    }
    let grown = |w: &MultiplayerWorld| {
        plots.map(|chunk| {
            crops(chunk)
                .filter(|&pos| {
                    w.current_block_at_in_dim(DIM, pos).is_some_and(|s| {
                        vanilla_blocks::get_property(s, "age").is_some_and(|age| age != "0")
                    })
                })
                .count()
        })
    };
    replace(
        &mut w,
        BlockPos {
            x: 48,
            y: 134,
            z: 95,
        },
        block("grass_block")?,
    )?;
    w.teleport_player_to(id, DIM, 48.607, 135., 95.30, 0., 0.);
    send_accept_tp(&mut w, id)?;
    w.coordinator
        .runtime_mut()
        .set_gamerule("random_tick_speed", "0")?;
    ticks(&mut w, 10)?;
    assert_eq!(grown(&w), [0, 0]);
    w.coordinator
        .runtime_mut()
        .set_gamerule("random_tick_speed", "3")?;
    for _ in 0..12 {
        ticks(&mut w, 30)?;
        if grown(&w)[1] > 0 {
            break;
        }
    }
    let [inactive, normal] = grown(&w);
    assert_eq!(inactive, 0);
    assert!(normal > 0);
    w.coordinator
        .runtime_mut()
        .set_gamerule("random_tick_speed", "128")?;
    ticks(&mut w, 90)?;
    let [near, far] = grown(&w);
    assert_eq!(near, 0);
    assert!(far > normal);
    let other = peer(&mut w)?;
    ticks(&mut w, 90)?;
    let [both, later] = grown(&w);
    assert!(both > 0 && later > far);
    w.remove_player(other);
    ticks(&mut w, 40)?;
    assert_eq!(grown(&w)[0], both);
    let _ = peer(&mut w)?;
    ticks(&mut w, 90)?;
    assert!(grown(&w)[0] > both);
    Ok(())
}

#[test]
fn simulation_budget_tracks_membership_without_changing_view_radius() -> Result<(), String> {
    // Each full simulation square uses 441 chunks, with 75 in reserve.
    // Exercise the first actual reduction for this container's budget.
    let capacity = ironleaf_world::dimensions::TerrainCapacity::detect();
    let (threshold, reduced, at_cap) = match capacity.chunks_per_dimension {
        1024 => (3_u8, 8, 1),
        2048 => (5, 9, 2),
        3072 => (7, 9, 2),
        4096 => (10, 9, 3),
        n => return Err(format!("unexpected chunk budget {n}")),
    };
    let mut cfg = test_config()?;
    for i in 4..=threshold {
        let part = format!("{i:02x}").repeat(2);
        let uuid = format!("{part}{part}-{part}-{part}-{part}-{part}{part}{part}");
        cfg = cfg
            .with_allowed_uuids_csv(&uuid)
            .map_err(|e| format!("{e:?}"))?;
    }
    let mut w = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 64, 12)?;
    let a = join(&mut w, PLAYER, "Walker")?;
    let _ = frames(&mut w, a)?;
    let mut others = Vec::new();
    for i in 2..=threshold {
        others.push(join(&mut w, [i; 16], &format!("Guest{i}"))?);
    }
    let center = w.players[&a].center_chunk;
    for p in w.players.values() {
        assert_eq!(p.center_chunk, center);
        assert_eq!(p.simulation_distance, 10);
    }
    let updates = |w: &mut MultiplayerWorld| -> Result<Vec<i32>, String> {
        Ok(frames(w, a)?
            .into_iter()
            .filter_map(|packet| match packet {
                ClientboundMultiplayer::SetSimulationDistance {
                    simulation_distance,
                } => Some(simulation_distance),
                _ => None,
            })
            .collect())
    };
    assert!(updates(&mut w)?.is_empty());
    for (index, &id) in others.iter().enumerate() {
        let x = 512.0 * (index + 1) as f64 + 8.5;
        w.teleport_player_to(id, DIM, x, 135., 8.5, 0., 0.);
        send_accept_tp(&mut w, id)?;
    }
    assert_eq!(updates(&mut w)?, [reduced]);
    assert!(w.players.values().all(|p| p.simulation_distance == reduced));
    w.remove_player(others.pop().ok_or("missing distant player")?);
    assert_eq!(updates(&mut w)?, [10]);
    assert!(w.players.values().all(|p| p.simulation_distance == 10));
    let ds = w.coordinator.runtime().dimensions.dimension(DIM);
    assert_eq!(ds.simulation_radius(64, 12), at_cap);
    assert_eq!(w.streaming_radius, 12);
    let far = BlockPos {
        x: 8192,
        y: -64,
        z: 0,
    };
    assert!(w.current_block_at_in_dim(DIM, far).is_none());
    Ok(())
}

#[test]
fn one_landing_authority_honors_mode_and_rules() -> Result<(), String> {
    for (creative, enabled, drop) in [
        (false, true, 7),
        (false, false, 7),
        (true, true, 7),
        (false, false, 28),
        (true, true, 28),
        (false, true, 28),
    ] {
        let (mut w, id) = flat_mob_arena()?;
        if creative {
            w.set_player_game_mode(id, GameModeWire::Creative);
        }
        w.coordinator
            .runtime_mut()
            .set_gamerule("fall_damage", if enabled { "true" } else { "false" })?;
        let pos = [4.5, 135. + f64::from(drop), 8.5];
        w.coordinator
            .set_player_position(PLAYER, pos, [0.; 2])
            .map_err(|e| format!("{e:?}"))?;
        w.players.get_mut(&id).ok_or("p")?.position = pos;
        let _ = frames(&mut w, id)?;
        let mut y = pos[1];
        let mut v = 0.0;
        for _ in 0..40 {
            v = (v + 0.08) * 0.98;
            y = (y - v).max(135.);
            send(
                &mut w,
                id,
                ServerboundGameplay::Move(Movement {
                    position: Some([pos[0], y, pos[2]]),
                    rotation: None,
                    flags: u8::from(y == 135.),
                }),
            )?;
            ticks(&mut w, 1)?;
            if y == 135. {
                break;
            }
        }
        let health: Vec<_> = frames(&mut w, id)?
            .iter()
            .filter_map(|m| match m {
                ClientboundMultiplayer::SetHealth { health, .. } => Some(*health),
                _ => None,
            })
            .collect();
        let s = &w.players[&id];
        let rt = &w.coordinator.runtime().players[&PLAYER];
        let expected = if !enabled || creative {
            20.
        } else if drop == 7 {
            16.
        } else {
            0.
        };
        assert_eq!(s.position[1], 135.);
        assert_eq!(w.streams.corrections, 0);
        assert_eq!(
            s.health, expected,
            "distance={drop} creative={creative} enabled={enabled} wire={health:?}"
        );
        assert_eq!(s.dead, expected == 0.);
        assert_eq!(rt.health, expected);
        assert_eq!(
            w.coordinator.player(&PLAYER).ok_or("player")?.health,
            expected
        );
        if expected < 20. {
            assert_eq!(
                health.iter().filter(|&&h| h == expected).count(),
                1,
                "{health:?}"
            );
        } else {
            assert!(health.iter().all(|&h| h == 20.));
        }
    }
    Ok(())
}

#[test]
fn mixed_player_and_zombie_damage_reopens_at_packet_health() -> Result<(), String> {
    let root = SaveDir::new("mixed-hits")?;
    let mut w = root.open()?;
    let actor = join(&mut w, PLAYER, "Walker")?;
    let other = [2; 16];
    let target = peer(&mut w)?;
    let loc = [4.5, 135., 8.5];
    w.players.get_mut(&actor).ok_or("actor")?.position = loc;
    w.coordinator
        .set_player_position(PLAYER, loc, [0.; 2])
        .map_err(|e| format!("{e:?}"))?;
    let rt = w.coordinator.runtime_mut();
    rt.set_gamerule("natural_health_regeneration", "false")?;
    rt.day_time = 18000;
    for x in 3..=7 {
        rt.dimensions
            .dimension_mut(DIM)
            .set_block_raw(BlockPos { x, y: 134, z: 8 }, block("stone")?)
            .map_err(|e| format!("{e:?}"))?;
    }
    let p = rt.players.get_mut(&PLAYER).ok_or("actor")?;
    p.slots.fill(None);
    p.slots[0] = Some(stack("iron_sword", 1)?);
    send(&mut w, actor, ServerboundGameplay::SelectedSlot(0))?;
    ticks(&mut w, 24)?;
    frames(&mut w, target)?;
    packet(
        &mut w,
        actor,
        ServerboundMultiplayer::Attack { entity_id: target },
    )?;
    let verify = |w: &mut MultiplayerWorld, expected: f32| -> Result<(), String> {
        let health = frames(w, target)?
            .into_iter()
            .filter_map(|ev| match ev {
                ClientboundMultiplayer::SetHealth { health, .. } => Some(health),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(health, [expected]);
        assert_eq!(w.players[&target].health, expected);
        assert_eq!(
            w.coordinator.player(&other).ok_or("defender")?.health,
            expected
        );
        assert_eq!(w.coordinator.runtime().players[&other].health, expected);
        Ok(())
    };
    verify(&mut w, 14.)?;
    ticks(&mut w, 24)?;
    w.coordinator
        .runtime_mut()
        .spawn_mob(DIM, EntityTypeId::ZOMBIE, [6.65, 135., 8.5])
        .map_err(|e| format!("{e:?}"))?;
    ticks(&mut w, 1)?;
    verify(&mut w, 11.)?;
    w.remove_player(target);
    save(w)?;
    let mut w = root.open()?;
    let target = join(&mut w, other, "Builder")?;
    assert_eq!(w.players[&target].health, 11.);
    assert_eq!(w.coordinator.runtime().players[&other].health, 11.);
    Ok(())
}

#[test]
fn walls_block_melee_and_knockback_until_the_doorway_opens() -> Result<(), String> {
    for x in [5, 16] {
        let (mut w, id) = flat_mob_arena()?;
        let pos = [f64::from(x) - 0.5, 135., 8.5];
        w.coordinator
            .set_player_position(PLAYER, pos, [0.; 2])
            .map_err(|e| format!("{e:?}"))?;
        w.players.get_mut(&id).ok_or("player")?.position = pos;
        let rt = w.coordinator.runtime_mut();
        rt.ensure_chunk(DIM, ChunkPos { x: x / 16, z: 0 })
            .map_err(|e| format!("{e:?}"))?;
        let ds = rt.dimensions.dimension_mut(DIM);
        for z in 7..=9 {
            for y in 134..=137 {
                ds.set_block_raw(BlockPos { x, y, z }, block("stone")?)
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        ds.set_block_raw(
            BlockPos {
                x: x + 1,
                y: 134,
                z: 8,
            },
            block("stone")?,
        )
        .map_err(|e| format!("{e:?}"))?;
        rt.spawn_mob(DIM, EntityTypeId::ZOMBIE, [f64::from(x) + 1.36, 135., 8.5])
            .map_err(|e| format!("{e:?}"))?;
        ticks(&mut w, 1)?;
        assert_eq!(w.players[&id].position, pos);
        assert_eq!(w.players[&id].health, 20.);
        assert!(!frames(&mut w, id)?.iter().any(
            |ev| matches!(ev,ClientboundMultiplayer::DamageEvent{entity_id,..} if *entity_id==id)
        ));
        for y in 135..=136 {
            replace(&mut w, BlockPos { x, y, z: 8 }, VanillaBlockState::AIR)?;
        }
        ticks(&mut w, 1)?;
        assert_eq!(w.players[&id].health, 17.);
    }
    Ok(())
}

type MapImage = (i32, i8, Vec<u8>);
fn images(w: &mut MultiplayerWorld, id: i32) -> Result<Vec<MapImage>, String> {
    Ok(frames(w, id)?
        .into_iter()
        .filter_map(|m| match m {
            ClientboundMultiplayer::MapItemData {
                map_id,
                decorations: Some(d),
                color_patch: Some(p),
                ..
            } => Some((map_id, d.first()?.x, p.map_colors)),
            _ => None,
        })
        .collect())
}

#[test]
fn independent_surveys_and_explicit_copies_survive_two_restarts() -> Result<(), String> {
    use ironleaf_storage::region_checkpoint::FIRST_SURVEY_ID;
    let root = SaveDir::new("maps")?;
    let mut w = root.open()?;
    let mut expected = Vec::new();
    for (n, uuid, name) in [(0, PLAYER, "Walker"), (1, [2; 16], "Builder")] {
        let id = join(&mut w, uuid, name)?;
        ticks(&mut w, 1)?;
        if n == 1 {
            w.coordinator
                .runtime_mut()
                .ensure_chunk(DIM, ChunkPos { x: 8, z: 0 })
                .map_err(|e| format!("{e:?}"))?;
            w.teleport_player_to(id, DIM, 136.5, 135., 8.5, 0., 0.);
            send_accept_tp(&mut w, id)?;
            w.players
                .get_mut(&id)
                .ok_or("session")?
                .sent_chunks
                .insert(ChunkPos { x: 8, z: 0 });
        }
        w.coordinator
            .runtime_mut()
            .players
            .get_mut(&uuid)
            .ok_or("player")?
            .slots[40] = Some(stack("map", 1)?);
        w.handle_use_item(id, Hand::Off, 1);
        let mut map = images(&mut w, id)?;
        assert_eq!(map.len(), 1);
        assert_eq!(map[0].0, FIRST_SURVEY_ID + n);
        assert!(map[0].2.iter().any(|&b| b != 0));
        expected.push(map.remove(0));
    }
    assert_ne!(
        w.coordinator.runtime().surveys[0].origin,
        w.coordinator.runtime().surveys[1].origin
    );
    let saved = w.coordinator.runtime().surveys.clone();
    for _ in 0..2 {
        save(w)?;
        w = root.open()?;
        assert_eq!(w.coordinator.runtime().surveys, saved);
        let a = join(&mut w, PLAYER, "Walker")?;
        let b = join(&mut w, [2; 16], "Builder")?;
        ticks(&mut w, 6)?;
        for (id, n) in [(a, 0), (b, 1)] {
            let held = images(&mut w, id)?;
            assert!(!held.is_empty());
            assert!(held.iter().all(|map| map == &expected[n]));
        }
    }
    let b = w.uuid_to_entity[&[2; 16]];
    let copy = w.coordinator.runtime().players[&PLAYER].slots[40].clone();
    w.coordinator
        .runtime_mut()
        .players
        .get_mut(&[2; 16])
        .ok_or("peer")?
        .slots[40] = copy;
    ticks(&mut w, 5)?;
    let maps = images(&mut w, b)?;
    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0].0, expected[0].0);
    assert_eq!(maps[0].2, expected[0].2);
    assert_ne!(maps[0].1, expected[0].1);
    Ok(())
}

#[test]
fn occupied_cells_reject_placements_for_both_players_and_partial_shapes() -> Result<(), String> {
    let (mut w, a) = flat_mob_arena()?;
    let b = peer(&mut w)?;
    for (x, what) in [(4, "stone"), (5, "stone"), (5, "oak_slab"), (6, "stone")] {
        let pos = BlockPos { x, ..TARGET };
        prepare(&mut w, a, VanillaBlockState::AIR, Some(what))?;
        use_on(&mut w, a, BlockPos { y: 134, ..pos }, x)?;
        if x == 6 {
            assert_eq!(blockname(&w, pos), what);
            assert_eq!(item(&w, 3), "empty");
        } else {
            assert_eq!(blockname(&w, pos), "air");
            assert_eq!(item(&w, 3), what);
        }
    }
    // A refused door must undo both predicted halves before the ack.
    let base = BlockPos {
        x: 5,
        y: 134,
        ..TARGET
    };
    let top = BlockPos { y: 136, ..base };
    replace(&mut w, top, block("stone")?)?;
    prepare(&mut w, a, VanillaBlockState::AIR, Some("oak_door"))?;
    use_on(&mut w, a, base, 23)?;
    let raw = decode_all_outbound(&mut w.players.get_mut(&a).ok_or("actor")?.outbound)?;
    let replies: Vec<_> = raw
        .iter()
        .filter_map(|(id, data)| gameplay::decode_clientbound(*id, data, LIMITS).ok())
        .collect();
    let ack = replies
        .iter()
        .position(|packet| *packet == ClientboundGameplay::Acknowledgement(23))
        .ok_or("ack")?;
    for pos in [BlockPos { y: 135, ..base }, top] {
        assert!(replies[..ack].contains(&ClientboundGameplay::BlockUpdate {
            packed_position:
                packed_position::pack(pos.x, pos.y, pos.z).map_err(|e| format!("{e:?}"))?,
            state_id: w.current_block_at_in_dim(DIM, pos).ok_or("state")?.0 as i32,
        }));
    }
    assert_eq!(item(&w, 3), "oak_door");
    replace(&mut w, top, VanillaBlockState::AIR)?;
    let loc = [5.5, 135.5, 8.5];
    w.players.get_mut(&b).ok_or("peer")?.position = loc;
    w.coordinator
        .set_player_position([2; 16], loc, [0.; 2])
        .map_err(|e| format!("{e:?}"))?;
    w.coordinator.runtime_mut().update_player_movement(
        [2; 16],
        loc,
        0.,
        0.,
        true,
        Some(true),
        None,
    );
    prepare(&mut w, a, VanillaBlockState::AIR, Some("stone"))?;
    let floor = BlockPos {
        x: 5,
        y: 134,
        ..TARGET
    };
    use_on(&mut w, a, floor, 7)?;
    assert_eq!(item(&w, 3), "stone");
    prepare(&mut w, a, VanillaBlockState::AIR, Some("oak_slab"))?;
    use_on(&mut w, a, floor, 8)?;
    assert_eq!(item(&w, 3), "empty");
    assert_eq!(blockname(&w, BlockPos { x: 5, ..TARGET }), "oak_slab");
    Ok(())
}

#[test]
fn supported_doors_commit_together_and_yield_one_item_on_support_loss() -> Result<(), String> {
    let root = SaveDir::new("paired-doors")?;
    let mut w = root.open()?;
    let a = join(&mut w, PLAYER, "Walker")?;
    ticks(&mut w, 1)?;
    let loc = [4.5, 135., 8.5];
    w.coordinator
        .set_player_position(PLAYER, loc, [0.; 2])
        .map_err(|e| format!("{e:?}"))?;
    w.players.get_mut(&a).ok_or("actor")?.position = loc;
    let cases = [
        ("oak_door", "stone"),
        ("birch_door", "stone"),
        ("iron_door", "stone"),
        ("oak_door", "grass_block"),
        ("birch_door", "grass_block"),
        ("iron_door", "grass_block"),
    ];
    let mut saved = Vec::new();
    for (idx, (door, ground)) in cases.into_iter().enumerate() {
        let base = BlockPos {
            x: 6,
            y: 134,
            z: 6 + idx as i32,
        };
        let lo = BlockPos { y: 135, ..base };
        let hi = BlockPos { y: 136, ..base };
        replace(&mut w, base, block(ground)?)?;
        prepare(&mut w, a, VanillaBlockState::AIR, Some(door))?;
        use_on(&mut w, a, base, idx as i32 + 1)?;
        assert_eq!([blockname(&w, lo), blockname(&w, hi)], [door, door]);
        assert_eq!(item(&w, 3), "empty");
        use_on(&mut w, a, hi, idx as i32 + 11)?;
        for pos in [lo, hi] {
            let state = w.current_block_at_in_dim(DIM, pos).ok_or("door")?;
            assert_eq!(
                vanilla_blocks::get_property(state, "open"),
                Some(if door == "iron_door" { "false" } else { "true" })
            );
        }
        saved.push((base, lo, hi, door));
    }
    ticks(&mut w, 2)?;
    save(w)?;
    let mut w = root.open()?;
    let _a = join(&mut w, PLAYER, "Walker")?;
    for (base, lo, hi, door) in saved {
        assert_eq!([blockname(&w, lo), blockname(&w, hi)], [door, door]);
        let before = drops(&w, door);
        replace(&mut w, base, VanillaBlockState::AIR)?;
        assert_eq!([blockname(&w, lo), blockname(&w, hi)], ["air", "air"]);
        assert_eq!(drops(&w, door), before + 1);
    }
    Ok(())
}

#[test]
fn opposite_chest_halves_share_physical_slots_and_keep_independent_windows() -> Result<(), String> {
    let (mut w, a) = flat_mob_arena()?;
    let b = peer(&mut w)?;
    let east = BlockPos {
        x: TARGET.x + 1,
        ..TARGET
    };
    let chest = vanilla_blocks::with_property(block("chest")?, "facing", "north").ok_or("north")?;
    let left = vanilla_blocks::with_property(chest, "type", "left").ok_or("left")?;
    let right = vanilla_blocks::with_property(chest, "type", "right").ok_or("right")?;
    replace(&mut w, east, right)?;
    prepare(&mut w, a, left, None)?;
    let rt = w.coordinator.runtime_mut();
    for uuid in [PLAYER, [2; 16]] {
        rt.players.get_mut(&uuid).ok_or("player")?.slots.fill(None);
    }
    rt.players.get_mut(&PLAYER).ok_or("builder")?.slots[0] = Some(stack("diamond", 5)?);
    let cid = open(&mut w, a, TARGET)?;
    let first = open(&mut w, b, east)?;
    close(&mut w, b, first)?;
    let other = open(&mut w, b, east)?;
    assert_ne!(cid, other);
    let _ = frames(&mut w, a)?;
    let _ = frames(&mut w, b)?;
    for (actor, window, slot, physical, qty) in [
        (a, cid, 81, 0, 5),
        (b, other, 0, 0, 0),
        (b, other, 27, 27, 5),
        (a, cid, 27, 27, 0),
    ] {
        let mode = if actor == a {
            ContainerClickMode::QuickMove
        } else {
            ContainerClickMode::Pickup
        };
        click(&mut w, actor, window, slot, mode)?;
        for (id, uuid, window) in [(a, PLAYER, cid), (b, [2; 16], other)] {
            let menu = w
                .coordinator
                .runtime()
                .menu_slots(uuid, window)
                .ok_or("menu")?;
            assert_eq!(menu.len(), 90);
            assert_eq!(
                menu[physical].as_ref().map_or(0, |s| i32::from(s.count)),
                qty
            );
            let updates = frames(&mut w, id)?;
            assert!(updates.iter().any(|ev|matches!(ev,
                ClientboundMultiplayer::ContainerSetSlot{container_id,slot,item,..}
                if *container_id==window && *slot==physical as i16 && item.as_ref().map_or(0,|s|s.count)==qty
            )), "viewer={id} expected slot {physical} x {qty}");
        }
    }
    close(&mut w, b, other)?;
    close(&mut w, a, cid)?;
    assert_eq!(balance(&w, "diamond"), 5);
    assert!(w.coordinator.runtime().players[&[2; 16]].cursor.is_none());
    assert!([TARGET, east].iter().all(|p| {
        w.coordinator.runtime().overworld.chest_slots[p]
            .iter()
            .all(Option::is_none)
    }));
    Ok(())
}

// Exercise both play streams and two disk reloads without live accounts.
// The full 25x25 streaming measurement is run separately in release mode.
#[test]
fn two_players_split_trade_respawn_and_reconnect_after_restart() -> Result<(), String> {
    let root = SaveDir::new("multiplayer-round-trip")?;
    let ids = [PLAYER, [2; 16]];
    let names = ["Walker", "Builder"];
    let count = |w: &MultiplayerWorld, index: usize| {
        w.coordinator.runtime().players[&ids[index]]
            .slots
            .iter()
            .flatten()
            .filter(|s| vanilla_items::item_name(s.item) == Some("diamond"))
            .map(|s| u32::from(s.count))
            .sum::<u32>()
    };
    let tp = |w: &mut MultiplayerWorld, id: i32, x: f64| -> Result<(), String> {
        w.teleport_player_to(id, DIM, x, 135., 8.5, 0., 0.);
        send_accept_tp(w, id)?;
        assert_eq!(w.players[&id].center_chunk.x, (x as i32).div_euclid(16));
        Ok(())
    };
    for pass in 0..=2 {
        let mut w = root.open()?;
        let peers = [
            join(&mut w, ids[0], names[0])?,
            join(&mut w, ids[1], names[1])?,
        ];
        ticks(&mut w, 1)?;
        let rt = w.coordinator.runtime_mut();
        rt.set_gamerule("natural_health_regeneration", "false")?;
        if pass == 0 {
            rt.ensure_chunk(DIM, ChunkPos { x: 32, z: 0 })
                .map_err(|e| format!("{e:?}"))?;
            for x in [4, 5, 6, 7, 517] {
                rt.set_block(DIM, BlockPos { x, y: 134, z: 8 }, block("stone")?)
                    .map_err(|e| format!("{e:?}"))?;
            }
            rt.set_block(DIM, TARGET, block("chest")?)
                .map_err(|e| format!("{e:?}"))?;
            for uuid in ids {
                rt.players.get_mut(&uuid).ok_or("player")?.slots.fill(None);
            }
            rt.players.get_mut(&PLAYER).ok_or("actor")?.slots[0] = Some(stack("diamond", 5)?);
        }
        assert_eq!(blockname(&w, TARGET), "chest");
        let giver = pass % 2;
        let receiver = 1 - giver;
        assert_eq!((count(&w, giver), count(&w, receiver)), (5, 0));
        if pass == 2 {
            save(w)?;
            break;
        }
        tp(&mut w, peers[0], 4.5)?;
        tp(&mut w, peers[1], 517.5)?;
        ticks(&mut w, 2)?;
        assert_eq!(
            w.players[&peers[1]].position[0] - w.players[&peers[0]].position[0],
            513.
        );
        tp(&mut w, peers[1], 5.5)?;
        ticks(&mut w, 2)?;
        let windows = [
            open(&mut w, peers[0], TARGET)?,
            open(&mut w, peers[1], TARGET)?,
        ];
        let slot = w
            .coordinator
            .runtime()
            .menu_slots(ids[giver], windows[giver])
            .ok_or("menu")?
            .iter()
            .position(|s| {
                s.as_ref()
                    .is_some_and(|s| vanilla_items::item_name(s.item) == Some("diamond"))
            })
            .ok_or("missing stack")?;
        click(
            &mut w,
            peers[giver],
            windows[giver],
            slot as i16,
            ContainerClickMode::QuickMove,
        )?;
        click(
            &mut w,
            peers[receiver],
            windows[receiver],
            0,
            ContainerClickMode::QuickMove,
        )?;
        for idx in 0..2 {
            close(&mut w, peers[idx], windows[idx])?;
        }
        assert_eq!((count(&w, giver), count(&w, receiver)), (0, 5));
        ticks(&mut w, 25)?;
        let id = peers[giver];
        w.coordinator
            .set_player_health_dead(ids[giver], 0.5)
            .map_err(|e| format!("{e:?}"))?;
        w.players.get_mut(&id).ok_or("victim")?.health = 0.5;
        frames(&mut w, id)?;
        packet(
            &mut w,
            peers[receiver],
            ServerboundMultiplayer::Attack { entity_id: id },
        )?;
        assert!(w.players[&id].dead);
        packet(
            &mut w,
            id,
            ServerboundMultiplayer::ClientCommand(ClientCommandAction::PerformRespawn),
        )?;
        send_accept_tp(&mut w, id)?;
        assert_eq!(
            frames(&mut w, id)?
                .iter()
                .filter(|f| matches!(f, ClientboundMultiplayer::Respawn(_)))
                .count(),
            1
        );
        assert_eq!(w.players[&id].health, 20.);
        w.remove_player(id);
        join(&mut w, ids[giver], names[giver])?;
        assert_eq!((count(&w, giver), count(&w, receiver)), (0, 5));
        assert_eq!(w.streams.corrections, 0);
        save(w)?;
    }
    Ok(())
}
