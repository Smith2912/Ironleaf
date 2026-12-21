//! Per-recipient wire checks. All mobs and terrain are disposable fixtures.
use super::fixtures::*;
use super::*;
use ClientboundMultiplayer as Msg;

const REMOTE: ChunkPos = ChunkPos { x: 32, z: 0 };

fn spawns(events: &[Msg]) -> Vec<i32> {
    events
        .iter()
        .filter_map(|event| match event {
            Msg::AddEntity { entity_id, .. } => Some(*entity_id),
            _ => None,
        })
        .collect()
}
fn removed(events: &[Msg]) -> Vec<i32> {
    events
        .iter()
        .filter_map(|event| match event {
            Msg::RemoveEntities(ids) => Some(ids.as_slice()),
            _ => None,
        })
        .flatten()
        .copied()
        .collect()
}
fn spawn(w: &mut MultiplayerWorld, ty: EntityTypeId, pos: [f64; 3]) -> Result<i32, String> {
    w.coordinator
        .runtime_mut()
        .overworld
        .entities
        .spawn_entity(ty, DIM, pos)
        .map_err(|e| format!("{e:?}"))
}

#[test]
fn distant_herd_costs_no_join_frames_and_reenters_exactly_once() -> Result<(), String> {
    let mut w =
        MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 2, 1)?;
    let mut herd = BTreeSet::new();
    let mut initial = None;
    for n in [0, 216, 512] {
        for j in herd.len()..n {
            let pos = [(j % 24 + 512) as f64 + 0.5, 85., (j / 24) as f64 + 0.5];
            herd.insert(spawn(&mut w, EntityTypeId::COW, pos)?);
        }
        let id = w.admit_player(PLAYER, "Walker".into(), Vec::new())?;
        let p = &w.players[&id];
        let size = (
            p.outbound.len(),
            p.outbound.iter().map(<[u8]>::len).sum::<usize>(),
        );
        eprintln!(
            "join herd={n} chunks={} frames={} bytes={}",
            p.sent_chunks.len(),
            size.0,
            size.1
        );
        assert_eq!(p.sent_chunks.len(), 9);
        assert_eq!(p.view.ids().count(), 0);
        assert!(size.0 < MAX_OUTBOUND_QUEUE_FRAMES / 2 && size.1 < 1024 * 1024);
        let control = *initial.get_or_insert(size.0);
        assert_eq!(size.0, control);
        assert!(spawns(&frames(&mut w, id)?).is_empty());
        w.refresh_entities_for(id);
        assert!(frames(&mut w, id)?.is_empty());
        if n < 512 {
            w.remove_player(id);
            continue;
        }
        let remote = [
            REMOTE,
            ChunkPos { x: 33, z: 0 },
            ChunkPos { x: 32, z: 1 },
            ChunkPos { x: 33, z: 1 },
        ];
        for _ in 0..2 {
            let p = w.players.get_mut(&id).ok_or("session")?;
            p.sent_chunks.extend(remote);
            let mut entered = Vec::new();
            for _ in 0..4 {
                w.refresh_entities_for(id);
                let q = &w.players[&id].outbound;
                assert!(q.len() <= MAX_OUTBOUND_QUEUE_FRAMES / 2);
                assert!(q.iter().map(<[u8]>::len).sum::<usize>() <= 1024 * 1024);
                entered.extend(spawns(&frames(&mut w, id)?));
            }
            assert_eq!(entered.len(), herd.len());
            assert_eq!(entered.into_iter().collect::<BTreeSet<_>>(), herd);
            let p = w.players.get_mut(&id).ok_or("session")?;
            for pos in remote {
                p.sent_chunks.remove(&pos);
            }
            w.refresh_entities_for(id);
            assert_eq!(
                removed(&frames(&mut w, id)?),
                herd.iter().copied().collect::<Vec<_>>()
            );
            w.refresh_entities_for(id);
            assert!(frames(&mut w, id)?.is_empty());
        }
        assert_eq!(
            w.coordinator
                .runtime()
                .overworld
                .entities
                .non_player_count(),
            herd.len()
        );
    }
    w.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[test]
fn partial_capacity_preserves_spawn_pairs_passengers_and_latest_position() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    let other = join(&mut w, [2; 16], "Builder")?;
    let pos = [514.5, 85.0, 0.5];
    let boat = spawn(&mut w, EntityTypeId::OAK_BOAT, pos)?;
    let cow = spawn(&mut w, EntityTypeId::COW, pos)?;
    w.coordinator
        .runtime_mut()
        .overworld
        .entities
        .mount_entity(cow, boat)
        .map_err(|e| format!("{e:?}"))?;
    let _ = frames(&mut w, other)?;
    let p = w.players.get_mut(&id).ok_or("session")?;
    p.sent_chunks.insert(REMOTE);
    p.outbound.clear();
    p.outbound.push_back(vec![0; 1024 * 1024]);
    assert!(!p.push_entity_frame(&[0]));
    // High-priority control frames can still use their reserved space.
    p.push_frame(vec![7]);
    assert_eq!(p.outbound.len(), 2);
    w.refresh_entities_for(id);
    assert_eq!(w.players[&id].view.ids().count(), 0);
    let p = w.players.get_mut(&id).ok_or("session")?;
    p.outbound.clear();
    p.outbound.resize(MAX_OUTBOUND_QUEUE_FRAMES / 2 - 1, vec![]);
    w.announce_entity(DIM, cow);
    assert!(!w.players[&id].view.knows(cow));
    w.players.get_mut(&id).ok_or("session")?.outbound.clear();
    w.coordinator
        .runtime_mut()
        .overworld
        .entities
        .get_mut(cow)
        .ok_or("cow")?
        .pos[0] += 1.0;
    w.refresh_entities_for(id);
    let events = frames(&mut w, id)?;
    assert_eq!(spawns(&events), [boat, cow]);
    assert!(events.iter().any(|msg|matches!(msg,Msg::AddEntity{entity_id,position,..} if *entity_id==cow && position[0]==515.5)));
    let link=events.iter().position(|msg|matches!(msg,Msg::SetPassengers{vehicle_id,passengers} if *vehicle_id==boat && passengers==&[cow])).ok_or("link")?;
    assert_eq!(spawns(&events[..link]), [boat, cow]);
    w.announce_entity(DIM, cow);
    w.refresh_entities_for(id);
    assert!(frames(&mut w, id)?.is_empty());
    w.refresh_entities_for(other);
    assert!(frames(&mut w, other)?.is_empty());

    let p = w.players.get_mut(&id).ok_or("session")?;
    p.outbound.resize(MAX_OUTBOUND_QUEUE_FRAMES / 2, vec![]);
    p.entity_metadata(cow, &[0]);
    w.coordinator
        .runtime_mut()
        .overworld
        .entities
        .get_mut(cow)
        .ok_or("cow")?
        .pos[0] += 0.25;
    w.refresh_entities_for(id);
    let p = w.players.get_mut(&id).ok_or("session")?;
    assert_eq!(p.outbound.len(), MAX_OUTBOUND_QUEUE_FRAMES / 2);
    p.outbound.clear();
    w.refresh_entities_for(id);
    let changed = frames(&mut w, id)?;
    assert_eq!(
        changed
            .iter()
            .filter(|msg| matches!(msg,Msg::SetEntityData{entity_id,..} if *entity_id==cow))
            .count(),
        1
    );
    assert!(changed.iter().any(|msg|matches!(msg,Msg::MoveEntityPos{entity_id,delta,..} if *entity_id==cow && delta[0]==1024)));
    let rider = w.coordinator.runtime().players[&PLAYER].entity_id;
    w.coordinator
        .runtime_mut()
        .overworld
        .entities
        .mount_entity(rider, boat)
        .map_err(|e| format!("{e:?}"))?;
    w.refresh_entities_for(id);
    assert!(frames(&mut w,id)?.iter().any(|msg|matches!(msg,Msg::SetPassengers{vehicle_id,passengers} if *vehicle_id==boat && passengers==&[cow,id])));
    w.coordinator
        .runtime_mut()
        .overworld
        .entities
        .get_mut(cow)
        .ok_or("cow")?
        .pos[0] = 530.0;
    w.refresh_entities_for(id);
    let events = frames(&mut w, id)?;
    assert_eq!(removed(&events), [cow]);
    assert!(
        events
            .iter()
            .any(|msg| matches!(msg,Msg::SetPassengers{passengers,..} if passengers==&[id]))
    );
    w.players
        .get_mut(&id)
        .ok_or("session")?
        .sent_chunks
        .insert(ChunkPos { x: 33, z: 0 });
    w.refresh_entities_for(id);
    let events = frames(&mut w, id)?;
    assert_eq!(spawns(&events), [cow]);
    assert!(
        events
            .iter()
            .any(|msg| matches!(msg,Msg::SetPassengers{passengers,..} if passengers==&[cow,id]))
    );
    w.refresh_entities_for(other);
    assert!(frames(&mut w, other)?.is_empty());
    Ok(())
}

#[test]
fn respawn_and_travel_retire_old_ids_before_showing_the_new_dimension() -> Result<(), String> {
    let mut w =
        MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 2, 1)?;
    let id = join(&mut w, PLAYER, "Walker")?;
    let origin = w.coordinator.runtime().default_spawn_location().1;
    let visible = spawn(&mut w, EntityTypeId::PIG, origin)?;
    let hidden = spawn(&mut w, EntityTypeId::COW, [514.5, 85.0, 0.5])?;
    w.refresh_entities_for(id);
    assert_eq!(spawns(&frames(&mut w, id)?), [visible]);
    w.kill_session_player(id);
    w.handle_respawn(id);
    let events = frames(&mut w, id)?;
    assert!(removed(&events).contains(&visible));
    assert!(!removed(&events).contains(&hidden));
    assert_eq!(spawns(&events).iter().filter(|&&x| x == visible).count(), 1);
    assert!(!spawns(&events).contains(&hidden));
    send_accept_tp(&mut w, id)?;
    let under = VanillaDimensionId::Nether;
    let dest = [8.5, 75.0, 8.5];
    let rt = w.coordinator.runtime_mut();
    let distant = rt
        .dim_runtime_mut(under)
        .entities
        .spawn_entity(EntityTypeId::ZOMBIE, under, [70.5, 75., 10.5])
        .map_err(|e| format!("{e:?}"))?;
    let local = rt
        .dim_runtime_mut(under)
        .entities
        .spawn_entity(EntityTypeId::PIG, under, dest)
        .map_err(|e| format!("{e:?}"))?;
    // Shards may reuse a numeric ID. A removal queued after its replacement
    // would remove a perfectly visible entity in the destination.
    for (dim, position, old, current, absent) in [
        (under, dest, visible, local, distant),
        (DIM, origin, local, visible, hidden),
    ] {
        w.coordinator
            .runtime_mut()
            .travel_player_dimension(PLAYER, dim, position)
            .map_err(|e| format!("{e:?}"))?;
        w.flush_all_runtime_events();
        w.refresh_entities_for(id);
        let events = frames(&mut w, id)?;
        let exit = events
            .iter()
            .position(|msg| matches!(msg,Msg::RemoveEntities(ids) if ids.contains(&old)))
            .ok_or("retire old id")?;
        let arrive = events
            .iter()
            .position(|msg| matches!(msg,Msg::AddEntity{entity_id,..} if *entity_id==current))
            .ok_or("arrival")?;
        assert!(exit < arrive);
        assert_eq!(spawns(&events).iter().filter(|&&x| x == current).count(), 1);
        assert!(!spawns(&events).contains(&absent));
        send_accept_tp(&mut w, id)?;
        w.refresh_entities_for(id);
        assert!(spawns(&frames(&mut w, id)?).is_empty());
    }
    Ok(())
}

#[test]
fn nearby_sounds_do_not_leak_ahead_of_chunks_or_after_exit() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    let cow = spawn(&mut w, EntityTypeId::COW, [6.5, 135.0, 8.5])?;
    let cp = ChunkPos { x: 0, z: 0 };
    let mut audio = mob_sounds::Tracker::default();
    for (n, inside) in [false, true, false].into_iter().enumerate() {
        let p = w.players.get_mut(&id).ok_or("player")?;
        if inside {
            p.sent_chunks.insert(cp);
        } else {
            p.sent_chunks.remove(&cp);
        }
        w.refresh_entities_for(id);
        let events = frames(&mut w, id)?;
        assert_eq!(spawns(&events).contains(&cow), inside);
        assert_eq!(removed(&events).contains(&cow), n == 2);
        let rt = w.coordinator.runtime_mut();
        for j in 1..=16 {
            let entity = rt.overworld.entities.get_mut(cow).ok_or("cow")?;
            entity.on_ground = true;
            entity.pos[0] += if j % 2 == 0 { 0.25 } else { -0.25 };
            audio.tick(rt, &mut w.players, (16 * n + j) as u64);
        }
        let cues = received_sounds(w.players.get_mut(&id).ok_or("player")?)?;
        assert_eq!(
            cues.iter().any(|cue| cue.0 == "minecraft:entity.cow.step"),
            inside
        );
        w.refresh_entities_for(id);
        assert!(spawns(&frames(&mut w, id)?).is_empty());
    }
    Ok(())
}
