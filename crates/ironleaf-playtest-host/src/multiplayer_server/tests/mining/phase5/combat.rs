//! Equipment and contact regressions shared by player and mob attacks.

use super::*;

fn kit_for_duel(w: &mut MultiplayerWorld, actor: i32, other: [u8; 16]) -> Result<(), String> {
    let rt = w.coordinator.runtime_mut();
    rt.set_gamerule("natural_health_regeneration", "false")?;
    let a = rt.players.get_mut(&PLAYER).ok_or("attacker")?;
    a.slots.fill(None);
    a.slots[0] = Some(stack("iron_sword", 1)?);
    let d = rt.players.get_mut(&other).ok_or("defender")?;
    d.slots.fill(None);
    d.slots[38] = Some(stack("iron_chestplate", 1)?);
    send(w, actor, ServerboundGameplay::SelectedSlot(0))?;
    ticks(w, 24)?;
    frames(w, actor)?;
    Ok(())
}

#[test]
fn edge_rejected_pvp_preserves_health_equipment_and_cooldown() -> Result<(), String> {
    let (mut w, actor) = flat_mob_arena()?;
    let defender = peer(&mut w)?;
    let other = [2; 16];
    kit_for_duel(&mut w, actor, other)?;
    frames(&mut w, defender)?;
    w.coordinator.runtime_mut().set_gamerule("pvp", "false")?;
    let before = w.coordinator.runtime().players[&PLAYER].last_attack_tick;
    packet(
        &mut w,
        actor,
        ServerboundMultiplayer::Attack {
            entity_id: defender,
        },
    )?;
    ticks(&mut w, 1)?;
    assert_eq!(w.players[&defender].health, 20.);
    assert_eq!(w.coordinator.player(&other).ok_or("peer")?.health, 20.);
    let rt = w.coordinator.runtime();
    assert_eq!(rt.players[&other].health, 20.);
    assert_eq!(rt.players[&PLAYER].last_attack_tick, before);
    assert_eq!(
        rt.players[&PLAYER].slots[0].as_ref().ok_or("sword")?.damage,
        0
    );
    assert_eq!(
        rt.players[&other].slots[38].as_ref().ok_or("iron")?.damage,
        0
    );
    assert!(
        !frames(&mut w, defender)?
            .iter()
            .any(|ev| matches!(ev,Msg::DamageEvent{entity_id,..} if *entity_id==defender))
    );
    Ok(())
}

// Read the component-aware inventory packets. The general frame helper
// intentionally skips content which the basic item codec cannot express.
fn assert_wear_packets(
    w: &mut MultiplayerWorld,
    id: i32,
    menu_slot: usize,
    item: &str,
) -> Result<(), String> {
    use ironleaf_java::gameplay_inventory::{
        decode_vanilla_container_content, decode_vanilla_container_slot,
    };

    let queue = &mut w.players.get_mut(&id).ok_or("viewer")?.outbound;
    let limits = InventoryLimits::vanilla_extended();
    let mut seen = 0;
    for (packet_id, payload) in decode_all_outbound(queue)? {
        let stack = match packet_id {
            0x12 => {
                let content = decode_vanilla_container_content(&payload, limits)
                    .map_err(|e| format!("{e:?}"))?;
                if content.container_id != 0 {
                    continue;
                }
                content
                    .slots
                    .get(menu_slot)
                    .cloned()
                    .ok_or("missing menu slot")?
            }
            0x14 => {
                let update = decode_vanilla_container_slot(&payload, limits)
                    .map_err(|e| format!("{e:?}"))?;
                if update.container_id != 0 || update.slot != menu_slot as i16 {
                    continue;
                }
                update.stack
            }
            _ => continue,
        };
        let s = RuntimeItemStack::from_java_stack(&stack.ok_or("lost item")?).ok_or("stack")?;
        assert_eq!(vanilla_items::item_name(s.item), Some(item));
        assert_eq!((s.count, s.damage), (1, 1));
        seen += 1;
    }
    assert!(seen > 0, "missing {item} update");
    Ok(())
}

fn saved_duel(root: &SaveDir) -> Result<(MultiplayerWorld, i32, i32), String> {
    let mut w = root.open()?;
    let actor = join(&mut w, PLAYER, "Walker")?;
    let defender = peer(&mut w)?;
    let other = [2; 16];
    let loc = [4.5, 135., 8.5];
    w.players.get_mut(&actor).ok_or("actor")?.position = loc;
    w.coordinator
        .set_player_position(PLAYER, loc, [0.; 2])
        .map_err(|e| format!("{e:?}"))?;
    for x in 3..=7 {
        w.coordinator
            .runtime_mut()
            .dimensions
            .dimension_mut(DIM)
            .set_block_raw(BlockPos { x, y: 134, z: 8 }, block("stone")?)
            .map_err(|e| format!("{e:?}"))?;
    }
    kit_for_duel(&mut w, actor, other)?;
    frames(&mut w, defender)?;
    Ok((w, actor, defender))
}

#[test]
fn edge_equipment_is_charged_only_once_on_a_landed_hit() -> Result<(), String> {
    let root = SaveDir::new("gear")?;
    let live = SaveDir::new("gear-autosave")?;
    let (mut w, actor, defender) = saved_duel(&root)?;
    let other = [2; 16];
    w.coordinator.set_auto_checkpoint_interval(Some(1));
    for _ in 0..2 {
        packet(
            &mut w,
            actor,
            ServerboundMultiplayer::Attack {
                entity_id: defender,
            },
        )?;
    }
    assert_wear_packets(&mut w, actor, 36, "iron_sword")?;
    assert_wear_packets(&mut w, defender, 6, "iron_chestplate")?;
    let h = w.players[&defender].health;
    assert!(h > 14. && h < 20., "mitigated {h}");
    let verify = |w: &MultiplayerWorld| -> Result<(), String> {
        let rt = w.coordinator.runtime();
        assert_eq!(rt.players[&other].health, h);
        assert_eq!(
            rt.players[&PLAYER].slots[0].as_ref().ok_or("sword")?.damage,
            1
        );
        assert_eq!(
            rt.players[&other].slots[38].as_ref().ok_or("iron")?.damage,
            1
        );
        Ok(())
    };
    verify(&w)?;
    ticks(&mut w, 1)?;
    verify(&w)?;
    w.coordinator
        .flush_persistence()
        .map_err(|e| format!("{e:?}"))?
        .ok_or("no autosave")?;
    std::fs::copy(root.0.join("region.ilrg"), live.0.join("region.ilrg"))
        .map_err(|e| e.to_string())?;
    w.remove_player(defender);
    w.remove_player(actor);
    save(w)?;
    for dir in [&live, &root] {
        let mut w = dir.open()?;
        join(&mut w, PLAYER, "Walker")?;
        let id = join(&mut w, other, "Builder")?;
        assert_eq!(w.players[&id].health, h);
        verify(&w)?;
        save(w)?;
    }
    Ok(())
}

#[test]
fn edge_zombie_respects_door_panel_and_can_hit_over_low_cover() -> Result<(), String> {
    for barrier in ["closed", "opened", "slab"] {
        let (mut w, id) = flat_mob_arena()?;
        let pos = [15.5, 135., 8.5];
        w.coordinator
            .set_player_position(PLAYER, pos, [0.; 2])
            .map_err(|e| format!("{e:?}"))?;
        w.players.get_mut(&id).ok_or("player")?.position = pos;
        let rt = w.coordinator.runtime_mut();
        rt.ensure_chunk(DIM, ChunkPos { x: 1, z: 0 })
            .map_err(|e| e.to_string())?;
        let state = rt.dimensions.dimension_mut(DIM);
        for x in 16..=18 {
            state
                .set_block_raw(BlockPos { x, y: 134, z: 8 }, block("stone")?)
                .map_err(|e| format!("{e:?}"))?;
        }
        for (y, part) in [(135, "lower"), (136, "upper")] {
            let key = BlockPos { x: 16, y, z: 8 };
            let cover = if barrier == "slab" {
                if y == 135 {
                    block("stone_slab")?
                } else {
                    VanillaBlockState::AIR
                }
            } else {
                let mut door = block("oak_door")?;
                for (name, value) in [
                    ("facing", "east"),
                    ("half", part),
                    ("open", if barrier == "opened" { "true" } else { "false" }),
                ] {
                    door = vanilla_blocks::with_property(door, name, value).ok_or("door state")?;
                }
                door
            };
            state
                .set_block_raw(key, cover)
                .map_err(|e| format!("{e:?}"))?;
        }
        rt.spawn_mob(DIM, EntityTypeId::ZOMBIE, [17.36, 135., 8.5])
            .map_err(|e| e.to_string())?;
        frames(&mut w, id)?;
        ticks(&mut w, 1)?;
        let allowed = barrier != "closed";
        assert_eq!(
            w.players[&id].health,
            if allowed { 17. } else { 20. },
            "{barrier}"
        );
        let hits = frames(&mut w, id)?
            .iter()
            .filter(|ev| matches!(ev,Msg::DamageEvent{entity_id,..} if *entity_id==id))
            .count();
        assert_eq!(hits, usize::from(allowed), "{barrier}");
    }
    Ok(())
}

#[test]
fn edge_falls_over_a_chunk_seam_honor_water_and_remaining_absorption() -> Result<(), String> {
    for (water, hearts, expected) in [
        (false, 0., 16.),
        (true, 0., 20.),
        (false, 2., 18.),
        (false, 4., 20.),
    ] {
        let (mut w, id) = flat_mob_arena()?;
        let pos = [15.35, 142., 8.5];
        w.coordinator
            .set_player_position(PLAYER, pos, [0.; 2])
            .map_err(|e| format!("{e:?}"))?;
        w.players.get_mut(&id).ok_or("player")?.position = pos;
        let rt = w.coordinator.runtime_mut();
        rt.ensure_chunk(DIM, ChunkPos { x: 1, z: 0 })
            .map_err(|e| e.to_string())?;
        let state = rt.dimensions.dimension_mut(DIM);
        for x in 16..=19 {
            for z in 7..=9 {
                state
                    .set_block_raw(BlockPos { x, y: 134, z }, block("stone")?)
                    .map_err(|e| format!("{e:?}"))?;
                if water {
                    state
                        .set_block_raw(BlockPos { x, y: 135, z }, block("water")?)
                        .map_err(|e| format!("{e:?}"))?;
                }
            }
        }
        if hearts > 0. {
            rt.apply_status_effect_by_name(PLAYER, "absorption", 200, 0, false, true)
                .map_err(|e| e.to_string())?;
            rt.players.get_mut(&PLAYER).ok_or("player")?.absorption = hearts;
        }
        frames(&mut w, id)?;
        let mut y = pos[1];
        let mut v = 0.;
        for t in 1..=40 {
            v = (v + 0.08) * 0.98;
            y = (y - v).max(135.);
            send(
                &mut w,
                id,
                ServerboundGameplay::Move(Movement {
                    position: Some([pos[0] + 0.14 * f64::from(t), y, pos[2]]),
                    rotation: None,
                    flags: u8::from(y == 135.),
                }),
            )?;
            ticks(&mut w, 1)?;
            if y == 135. {
                break;
            }
        }
        assert_eq!(w.players[&id].center_chunk.x, 1);
        assert_eq!(w.players[&id].position[1], 135.);
        assert_eq!(w.streams.corrections, 0);
        assert_eq!(w.players[&id].health, expected, "{water} {hearts}");
        assert_eq!(
            w.coordinator.player(&PLAYER).ok_or("coord")?.health,
            expected
        );
        let rp = &w.coordinator.runtime().players[&PLAYER];
        assert_eq!(
            (rp.health, rp.absorption, rp.fall_distance),
            (expected, 0., 0.)
        );
        let cp = w
            .coordinator
            .runtime()
            .to_checkpoint_v3(1)
            .map_err(|e| e.to_string())?;
        let saved = cp
            .players
            .iter()
            .find(|p| p.player_uuid == PLAYER)
            .ok_or("saved player")?;
        assert_eq!(saved.health, expected);
        assert_eq!(saved.gameplay.as_ref().ok_or("gameplay")?.absorption, 0.);
        let hp = frames(&mut w, id)?
            .into_iter()
            .filter_map(|ev| match ev {
                Msg::SetHealth { health, .. } if health != 20. => Some(health),
                _ => None,
            })
            .collect::<Vec<_>>();
        if expected < 20. {
            assert_eq!(hp, [expected]);
        } else {
            assert!(hp.is_empty());
        }
    }
    Ok(())
}

#[test]
fn edge_distant_rejection_does_not_spend_a_weapon_or_consume_delay() -> Result<(), String> {
    let (mut w, a) = flat_mob_arena()?;
    let b = peer(&mut w)?;
    let other = [2; 16];
    kit_for_duel(&mut w, a, other)?;
    let outside = [9., 135., 8.5];
    w.coordinator
        .set_player_position(other, outside, [0.; 2])
        .map_err(|e| format!("{e:?}"))?;
    w.players.get_mut(&b).ok_or("other")?.position = outside;
    let rt = w.coordinator.runtime();
    let attack_before = rt.players[&PLAYER].last_attack_tick;
    let held_before = rt.players[&PLAYER].slots[0].clone();
    let worn_before = rt.players[&other].slots[38].clone();
    packet(&mut w, a, ServerboundMultiplayer::Attack { entity_id: b })?;
    let rt = w.coordinator.runtime();
    assert_eq!(rt.players[&other].health, 20.);
    assert_eq!(rt.players[&PLAYER].slots[0], held_before);
    assert_eq!(rt.players[&other].slots[38], worn_before);
    assert_eq!(rt.players[&PLAYER].last_attack_tick, attack_before);
    Ok(())
}

#[test]
fn edge_attacks_share_immunity_in_both_orders() -> Result<(), String> {
    for player_first in [true, false] {
        let (mut w, a) = flat_mob_arena()?;
        let b = peer(&mut w)?;
        let other = [2; 16];
        kit_for_duel(&mut w, a, other)?;
        w.coordinator
            .runtime_mut()
            .players
            .get_mut(&other)
            .ok_or("peer")?
            .slots[38] = None;
        frames(&mut w, b)?;
        if player_first {
            packet(&mut w, a, ServerboundMultiplayer::Attack { entity_id: b })?;
        }
        w.coordinator
            .runtime_mut()
            .spawn_mob(DIM, EntityTypeId::ZOMBIE, [6.65, 135., 8.5])
            .map_err(|e| e.to_string())?;
        ticks(&mut w, 1)?;
        if !player_first {
            packet(&mut w, a, ServerboundMultiplayer::Attack { entity_id: b })?;
        }
        let expected = if player_first { 14. } else { 17. };
        let rt = w.coordinator.runtime();
        assert_eq!(
            rt.players[&other].health, expected,
            "player first={player_first}"
        );
        assert_eq!(w.players[&b].health, expected);
        assert_eq!(
            w.coordinator.player(&other).ok_or("coord")?.health,
            expected
        );
        assert_eq!(
            rt.players[&PLAYER].slots[0].as_ref().ok_or("sword")?.damage,
            u16::from(player_first)
        );
        let hp = frames(&mut w, b)?
            .into_iter()
            .filter_map(|ev| match ev {
                Msg::SetHealth { health, .. } => Some(health),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(hp, [expected]);
    }
    Ok(())
}

#[test]
fn edge_direct_hits_honor_the_same_refusals_and_immunity() -> Result<(), String> {
    use ironleaf_integration::world_runtime::WorldRuntime;
    let (mut w, actor) = flat_mob_arena()?;
    peer(&mut w)?;
    let other = [2; 16];
    kit_for_duel(&mut w, actor, other)?;
    let rt = w.coordinator.runtime_mut();
    let a = rt.players[&PLAYER].entity_id;
    let b = rt.players[&other].entity_id;
    let before = rt.players[&PLAYER].last_attack_tick;
    let attack = |rt: &mut WorldRuntime, id, damage| {
        rt.attack_entity(PLAYER, id, damage)
            .map_err(|e| e.to_string())
    };
    assert!(!attack(rt, a, None)?);
    assert!(!attack(rt, -1, None)?);
    assert!(!attack(rt, b, Some(f32::NAN))?);
    assert!(!attack(rt, b, Some(-1.))?);
    rt.players.get_mut(&other).ok_or("peer")?.creative = true;
    assert!(!attack(rt, b, None)?);
    rt.players.get_mut(&other).ok_or("peer")?.creative = false;
    assert_eq!(rt.players[&PLAYER].health, 20.);
    assert_eq!(rt.players[&PLAYER].last_attack_tick, before);
    assert_eq!(rt.players[&other].health, 20.);
    assert!(attack(rt, b, None)?);
    let hp = rt.players[&other].health;
    assert!(hp > 14. && hp < 20.);
    assert!(!attack(rt, b, None)?);
    assert_eq!(rt.players[&other].health, hp);
    assert_eq!(
        rt.players[&PLAYER].slots[0].as_ref().ok_or("sword")?.damage,
        1
    );
    assert_eq!(
        rt.players[&other].slots[38].as_ref().ok_or("iron")?.damage,
        1
    );
    Ok(())
}

#[test]
fn edge_durability_honors_component_removals_overrides_and_breakage() -> Result<(), String> {
    use ironleaf_java::gameplay_inventory::{self as c, ItemDataComponent as Component};
    let (mut w, _actor) = flat_mob_arena()?;
    let a = w
        .coordinator
        .runtime_mut()
        .players
        .get_mut(&PLAYER)
        .ok_or("player")?;
    a.selected_slot = 0;
    let base = stack("iron_sword", 1)?.to_java_stack();
    for kind in ["unbreakable", "removed", "custom", "disabled"] {
        let mut tool = base.clone();
        match kind {
            "unbreakable" => tool.added_components.push(Component::unbreakable()),
            "removed" => tool.removed_components.push(c::DATA_COMPONENT_WEAPON),
            _ => tool.added_components.push(Component::Weapon(c::WeaponData {
                damage_per_attack: if kind == "custom" { 3 } else { 0 },
                disable_blocking_seconds: c::FiniteF32::new(0.).map_err(|e| format!("{e:?}"))?,
            })),
        }
        a.slots[0] = Some(RuntimeItemStack::from_java_stack(&tool).ok_or("custom item")?);
        let changed = a.damage_held_weapon();
        assert_eq!(changed, kind == "custom", "{kind}");
        let stack = a.slots[0].as_ref().ok_or("tool")?;
        assert_eq!(stack.damage, if kind == "custom" { 3 } else { 0 }, "{kind}");
        assert_eq!(
            RuntimeItemStack::from_java_stack(&stack.to_java_stack())
                .ok_or("round trip")?
                .damage,
            stack.damage
        );
    }
    let mut axe = stack("iron_axe", 1)?;
    axe.damage = axe.max_damage().checked_sub(2).ok_or("max")?;
    a.slots[0] = Some(axe);
    a.creative = true;
    assert!(!a.damage_held_weapon());
    a.creative = false;
    assert!(a.damage_held_weapon());
    assert!(a.slots[0].is_none());
    Ok(())
}

#[test]
fn edge_absorbed_player_hits_sync_hearts_with_health_before_the_next_tick() -> Result<(), String> {
    let root = SaveDir::new("absorbed-duel")?;
    let (mut w, actor, defender) = saved_duel(&root)?;
    let other = [2; 16];
    let rt = w.coordinator.runtime_mut();
    rt.players.get_mut(&other).ok_or("peer")?.slots[38] = None;
    rt.apply_status_effect_by_name(other, "absorption", 240, 1, false, true)
        .map_err(|e| e.to_string())?;
    ticks(&mut w, 1)?;
    assert_eq!(w.players[&defender].last_absorption, 8.);
    for (hp, hearts, wear) in [(20., 2., 1), (16., 0., 2)] {
        frames(&mut w, defender)?;
        packet(
            &mut w,
            actor,
            ServerboundMultiplayer::Attack {
                entity_id: defender,
            },
        )?;
        let mut health = Vec::new();
        let mut yellow = Vec::new();
        for ev in frames(&mut w, defender)? {
            match ev {
                Msg::SetHealth { health: value, .. } => health.push(value),
                Msg::SetEntityData { entity_id, entries } if entity_id == defender => {
                    for entry in entries {
                        if let (data_idx::PLAYER_ABSORPTION, EntityDataValue::Float(value)) =
                            (entry.id, entry.value)
                        {
                            yellow.push(value);
                        }
                    }
                }
                _ => {}
            }
        }
        assert_eq!(health, [hp]);
        assert_eq!(yellow, [hearts]);
        let rt = w.coordinator.runtime();
        assert_eq!(
            rt.players[&PLAYER].slots[0].as_ref().ok_or("sword")?.damage,
            wear
        );
        assert_eq!(rt.players[&other].health, hp);
        assert_eq!(rt.players[&other].absorption, hearts);
        assert_eq!(w.coordinator.player(&other).ok_or("peer")?.health, hp);
        ticks(&mut w, 24)?;
        assert_eq!(
            (
                w.players[&defender].health,
                w.players[&defender].last_absorption
            ),
            (hp, hearts)
        );
    }
    w.remove_player(defender);
    save(w)?;
    let mut w = root.open()?;
    let id = join(&mut w, other, "Builder")?;
    let p = &w.coordinator.runtime().players[&other];
    assert!(p.effects.has(EffectId::ABSORPTION));
    assert_eq!((p.health, p.absorption), (16., 0.));
    assert_eq!(
        (w.players[&id].health, w.players[&id].last_absorption),
        (16., 0.)
    );
    save(w)?;
    Ok(())
}
