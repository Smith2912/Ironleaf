//! New and returning viewers start with exactly one current snapshot.
use super::fixtures::*;
use super::*;
use ClientboundMultiplayer as Msg;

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
