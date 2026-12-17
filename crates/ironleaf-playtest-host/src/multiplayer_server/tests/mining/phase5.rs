//! New and returning viewers start with exactly one current snapshot.
use super::fixtures::*;
use super::*;
use ClientboundMultiplayer as Msg;

mod combat;

fn appearance(events: &[Msg], actor: i32, spawn: bool, flags: u8, pose: EntityPose, living: u8) {
    let mut adds = Vec::new();
    let mut updates = Vec::new();
    for (idx, packet) in events.iter().enumerate() {
        match packet {
            Msg::AddEntity { entity_id, .. } if *entity_id == actor => adds.push(idx),
            Msg::SetEntityData { entity_id, entries }
                if *entity_id == actor
                    && entries
                        .iter()
                        .any(|e| matches!(e.value, EntityDataValue::Pose(_))) =>
            {
                updates.push(idx);
                for expected in [
                    EntityDataEntry::shared_flags(flags),
                    EntityDataEntry::pose(pose),
                    EntityDataEntry::living_flags(living),
                ] {
                    assert_eq!(
                        entries.iter().filter(|e| **e == expected).count(),
                        1,
                        "{entries:?}"
                    );
                }
            }
            _ => {}
        }
    }
    assert_eq!(adds.len(), usize::from(spawn));
    assert_eq!(updates.len(), 1, "metadata packet indices {updates:?}");
    if spawn {
        assert_eq!(updates[0], adds[0] + 1);
    }
}

fn input(w: &mut MultiplayerWorld, id: i32, shift: bool, sprint: bool) -> Result<(), String> {
    packet(
        w,
        id,
        ServerboundMultiplayer::PlayerInput(PlayerInputFlags {
            shift,
            sprint,
            ..PlayerInputFlags::default()
        }),
    )
}

#[test]
fn initial_pose_and_item_flags_reach_new_observers_and_follow_changes_once() -> Result<(), String> {
    let mut w =
        MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 4, 1)?;
    let id = join(&mut w, PLAYER, "Walker")?;
    ticks(&mut w, 1)?;
    let peer_uuid = [2; 16];
    for (shift, sprint, using, flags, pose, living) in [
        (true, false, false, 2, EntityPose::Crouching, 0),
        (false, true, false, 8, EntityPose::Standing, 0),
        (false, false, true, 0, EntityPose::Standing, 3),
    ] {
        input(&mut w, id, shift, sprint)?;
        if using {
            w.coordinator
                .runtime_mut()
                .players
                .get_mut(&PLAYER)
                .ok_or("actor")?
                .slots[40] = Some(stack("shield", 1)?);
            w.handle_use_item(id, Hand::Off, 1);
        }
        frames(&mut w, id)?;
        let peer = join(&mut w, peer_uuid, "Builder")?;
        let first = frames(&mut w, peer)?;
        appearance(&first, id, true, flags, pose, living);
        appearance(&frames(&mut w, id)?, peer, true, 0, EntityPose::Standing, 0);
        ticks(&mut w, 2)?;
        input(&mut w, id, shift, sprint)?;
        if using {
            dig(&mut w, id, 6, 1, 2)?;
        }
        input(&mut w, id, false, false)?;
        input(&mut w, id, false, false)?;
        ticks(&mut w, 1)?;
        appearance(
            &frames(&mut w, peer)?,
            id,
            false,
            0,
            EntityPose::Standing,
            0,
        );
        w.remove_player(peer);
    }
    Ok(())
}

#[test]
fn current_peer_pose_follows_respawns_and_dimension_reentry() -> Result<(), String> {
    let mut w =
        MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 4, 1)?;
    let id = join(&mut w, PLAYER, "Walker")?;
    let uuid = [2; 16];
    let peer = join(&mut w, uuid, "Builder")?;
    input(&mut w, id, true, false)?;
    frames(&mut w, peer)?;
    frames(&mut w, id)?;
    w.kill_session_player(peer);
    appearance(&frames(&mut w, id)?, peer, false, 0, EntityPose::Dying, 0);
    w.handle_respawn(peer);
    appearance(
        &frames(&mut w, id)?,
        peer,
        false,
        0,
        EntityPose::Standing,
        0,
    );
    appearance(
        &frames(&mut w, peer)?,
        id,
        true,
        2,
        EntityPose::Crouching,
        0,
    );
    send_accept_tp(&mut w, peer)?;
    let home = w.players[&peer].position;
    for (dim, position) in [(VanillaDimensionId::Nether, [8.5, 75., 8.5]), (DIM, home)] {
        w.coordinator
            .runtime_mut()
            .travel_player_dimension(uuid, dim, position)
            .map_err(|e| format!("{e:?}"))?;
        w.flush_all_runtime_events();
        send_accept_tp(&mut w, peer)?;
        let events = frames(&mut w, peer)?;
        if dim == DIM {
            appearance(&events, id, true, 2, EntityPose::Crouching, 0);
            appearance(&frames(&mut w, id)?, peer, true, 0, EntityPose::Standing, 0);
        } else {
            assert!(!events.iter().any(|msg|matches!(msg,Msg::AddEntity{entity_id,..}|Msg::SetEntityData{entity_id,..} if *entity_id==id)));
            frames(&mut w, id)?;
            input(&mut w, id, false, true)?;
            input(&mut w, id, true, false)?;
            assert!(
                !frames(&mut w, peer)?
                    .iter()
                    .any(|m| matches!(m,Msg::SetEntityData{entity_id,..} if *entity_id==id))
            );
        }
    }
    input(&mut w, id, false, false)?;
    input(&mut w, id, false, false)?;
    ticks(&mut w, 2)?;
    appearance(
        &frames(&mut w, peer)?,
        id,
        false,
        0,
        EntityPose::Standing,
        0,
    );
    Ok(())
}

#[test]
fn a_change_between_ticks_reaches_old_and_new_viewers_exactly_once() -> Result<(), String> {
    let mut w =
        MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 4, 1)?;
    let id = join(&mut w, PLAYER, "Swimmer")?;
    let watcher = join(&mut w, [2; 16], "Watcher")?;
    frames(&mut w, watcher)?;
    w.coordinator
        .runtime_mut()
        .players
        .get_mut(&PLAYER)
        .ok_or("actor")?
        .riptide_ticks = 10;
    let late = join(&mut w, [3; 16], "Newcomer")?;
    w.broadcast_player_shared_flags_if_changed(id);
    for viewer in [watcher, late] {
        appearance(
            &frames(&mut w, viewer)?,
            id,
            viewer == late,
            0,
            EntityPose::SpinAttack,
            4,
        );
    }
    w.coordinator
        .runtime_mut()
        .players
        .get_mut(&PLAYER)
        .ok_or("actor")?
        .riptide_ticks = 0;
    w.broadcast_player_shared_flags_if_changed(id);
    w.broadcast_player_shared_flags_if_changed(id);
    for viewer in [watcher, late] {
        appearance(
            &frames(&mut w, viewer)?,
            id,
            false,
            0,
            EntityPose::Standing,
            0,
        );
    }
    Ok(())
}

#[test]
fn initial_permission_counts_and_chat_match_the_configured_policy() -> Result<(), String> {
    use ServerboundMultiplayer as Request;
    use ironleaf_java::signed_chat::ChatError;
    // Reuse the Java crate's public test vectors, at their recorded time.
    let key = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ironleaf-java/src/signed_chat/authority.bin");
    let cfg = test_config()?
        .with_operator_uuids_csv("01010101-0101-0101-0101-010101010101")
        .and_then(|c| c.with_chat_authority(Some(key.as_os_str())))
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(cfg.multiplayer_permission_counts(), [2, 0, 1]);
    let mut w = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
    let author = join(&mut w, PLAYER, "Walker")?;
    let reader = join(&mut w, [2; 16], "Builder")?;
    assert_eq!(
        [w.players[&author].op_level, w.players[&reader].op_level],
        [4, 0]
    );
    frames(&mut w, reader)?;
    let session = || Request::ChatSessionUpdate {
        session_id: [2; 16],
        expires_at_ms: 5_000_000,
        public_key: include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ironleaf-java/src/signed_chat/player.bin"
        ))
        .to_vec(),
        key_signature: include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ironleaf-java/src/signed_chat/certificate.bin"
        ))
        .to_vec(),
    };
    assert_eq!(
        w.process_chat_at(reader, session(), 0),
        Err(ChatError::InvalidSession)
    );
    assert_eq!(
        w.process_chat_at(author, session(), 5_000_000),
        Err(ChatError::Expired)
    );
    assert_eq!(w.process_chat_at(author, session(), 0), Ok(()));
    let signature = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../ironleaf-java/src/signed_chat/hello.bin"
    ));
    let text = |signed: bool| Request::Chat {
        message: "hello".into(),
        timestamp_ms: 1_000_000,
        salt: 42,
        signature: signed.then(|| Box::new(*signature)),
        last_seen_offset: 0,
        last_seen_acknowledged: [0; 3],
        last_seen_checksum: 0,
    };
    assert_eq!(
        w.process_chat_at(author, text(false), 1_000_000),
        Err(ChatError::InvalidSignature)
    );
    assert_eq!(w.process_chat_at(author, text(true), 1_000_000), Ok(()));
    let packets = frames(&mut w, reader)?;
    let mut chats = packets.iter().filter_map(|pkt| match pkt {
        Msg::PlayerChat {
            sender,
            signature,
            body,
            ..
        } => Some((*sender, signature.as_deref(), body.content.as_str())),
        _ => None,
    });
    assert_eq!(chats.next(), Some((PLAYER, Some(signature), "hello")));
    assert!(chats.next().is_none());
    // The registered key belongs only to the sender. The other player
    // can still use the documented unsigned policy.
    assert_eq!(w.process_chat_at(reader, text(false), 1_000_000), Ok(()));
    let unsigned = frames(&mut w, author)?;
    assert!(unsigned.iter().any(|pkt| {
        matches!(
            pkt,
            Msg::PlayerChat { sender, signature: None, body, .. }
                if *sender == [2; 16] && body.content == "hello"
        )
    }));
    Ok(())
}

#[test]
fn straight_and_diagonal_grass_steps_keep_two_moving_players_in_sync() -> Result<(), String> {
    let mut w =
        MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 4, 1)?;
    let ids = [
        join(&mut w, PLAYER, "Walker")?,
        join(&mut w, [2; 16], "Sprinter")?,
    ];
    ticks(&mut w, 1)?;
    descend_after_stream(&mut w, ids)
}

// Also run at the end of each full-view benchmark, after the timings
// have been captured. Cross the x edge and x/z corner together and
// check the next forty ticks in both overlap and separated layouts.
pub(super) fn descend_after_stream(w: &mut MultiplayerWorld, ids: [i32; 2]) -> Result<(), String> {
    let floor = block("grass_block")?;
    let origins = ids.map(|id| w.players[&id].center_chunk.x * 16);
    let corrections = w.streams.corrections;
    for (i, id) in ids.into_iter().enumerate() {
        let base = origins[i];
        let state = w.coordinator.runtime_mut().dimensions.dimension_mut(DIM);
        for x in 14..=24 {
            let lane = if i == 0 { 3..=3 } else { x - 1..=x + 1 };
            for z in lane {
                state
                    .set_block_raw(
                        BlockPos {
                            x: base + x,
                            y: 134 - (x - 14) / 2,
                            z,
                        },
                        floor,
                    )
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        w.teleport_player_to(
            id,
            DIM,
            f64::from(base) + 15.85,
            135.,
            if i == 0 { 3.5 } else { 15.85 },
            0.,
            0.,
        );
        send_accept_tp(w, id)?;
        input(w, id, false, i == 1)?;
        frames(w, id)?;
    }
    let drops = [0., 0.0784, 0.233632, 0.46416, 0.76848, 1., 1., 1., 1., 1.];
    for step in 0..4 {
        for (tick, drop) in drops.into_iter().enumerate() {
            let d = 16.05 + f64::from(step) * 2. + tick as f64 * 0.2;
            let y = 135. - f64::from(step) - drop;
            let positions = [
                [f64::from(origins[0]) + d, y, 3.5],
                [f64::from(origins[1]) + d, y, d],
            ];
            for (id, pos) in ids.into_iter().zip(positions) {
                send(
                    w,
                    id,
                    ServerboundGameplay::Move(Movement {
                        position: Some(pos),
                        rotation: None,
                        flags: u8::from(drop == 0. || drop == 1.),
                    }),
                )?;
            }
            w.step_world_tick()?;
            for (id, pos) in ids.into_iter().zip(positions) {
                let p = &w.players[&id];
                assert_eq!(p.position, pos, "session {id}, step {step}, tick {tick}");
                assert!(!p.dead && !p.pending_disconnect && p.pending_teleport_id.is_none());
                let rp = &w.coordinator.runtime().players[&p.uuid];
                assert_eq!(rp.position, pos);
                assert_eq!(rp.health, 20.);
                assert_eq!(w.coordinator.player(&p.uuid).ok_or("shard")?.position, pos);
            }
            w.poll_chunk_streams()?;
            for id in ids {
                let p = w.players.get_mut(&id).ok_or("session")?;
                p.outbound.clear();
                if p.waiting_chunk_batch_ack {
                    w.handle_client_packet(id, 0x0b, &16_f32.to_be_bytes());
                }
            }
        }
    }
    assert_eq!(w.streams.corrections, corrections);
    println!(
        "paired_descent ticks=40 corrections=0 separation_blocks={}",
        origins[1] - origins[0]
    );
    Ok(())
}

#[test]
fn separated_windows_reuse_lighting_neighbors_in_positive_and_negative_chunks() {
    // Of the 1024 slots, two protected 21×21 regions leave 142 for
    // disposable chunks. Model 64 per viewer, with room for other work.
    for center in [ChunkPos { x: 32, z: 0 }, ChunkPos { x: -37, z: -9 }] {
        let mut view = Vec::new();
        for x in -12..=12 {
            for z in -12..=12 {
                view.push(ChunkPos {
                    x: center.x + x,
                    z: center.z + z,
                });
            }
        }
        let mut reversed = view.clone();
        reversed.reverse();
        sort_chunks_for_streaming(&mut view, center);
        sort_chunks_for_streaming(&mut reversed, center);
        assert_eq!(view, reversed);
        assert_eq!(view[0], center);
        let distance = |p: &ChunkPos| (p.x - center.x).pow(2) + (p.z - center.z).pow(2);
        assert!(
            view[..49]
                .windows(2)
                .all(|pair| distance(&pair[0]) <= distance(&pair[1]))
        );
        let mut cache = std::collections::VecDeque::new();
        let mut installs = 0;
        for chunk in view {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let x = chunk.x + dx - center.x;
                    let z = chunk.z + dz - center.z;
                    if x.abs().max(z.abs()) <= 10 || cache.contains(&(x, z)) {
                        continue;
                    }
                    if cache.len() == 64 {
                        cache.pop_front();
                    }
                    cache.push_back((x, z));
                    installs += 1;
                }
            }
        }
        // The 27×27 halo contains 288 positions outside the protected area.
        assert!((288..=330).contains(&installs), "{installs} outer installs");
    }
}
