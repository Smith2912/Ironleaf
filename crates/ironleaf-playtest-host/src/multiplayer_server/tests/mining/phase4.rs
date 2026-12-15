//! Phase 4 regressions use disposable worlds and the real packet handlers.
use super::fixtures::*;
use super::*;

fn dig_replies(w: &mut MultiplayerWorld, id: i32) -> Result<Vec<ClientboundGameplay>, String> {
    let target =
        packed_position::pack(TARGET.x, TARGET.y, TARGET.z).map_err(|e| format!("{e:?}"))?;
    Ok(
        decode_all_outbound(&mut w.players.get_mut(&id).ok_or("player")?.outbound)?
            .into_iter()
            .filter_map(|(id, bytes)| gameplay::decode_clientbound(id, &bytes, LIMITS).ok())
            .filter(|msg| match msg {
                ClientboundGameplay::Acknowledgement(_) => true,
                ClientboundGameplay::BlockUpdate {
                    packed_position, ..
                } => *packed_position == target,
                _ => false,
            })
            .collect(),
    )
}

fn wear(w: &MultiplayerWorld) -> Result<u16, String> {
    Ok(w.coordinator.runtime().players[&PLAYER].slots[3]
        .as_ref()
        .ok_or("pick")?
        .damage)
}

#[test]
fn dig_credits_previous_work_when_fatigue_ends_and_charges_exactly_once() -> Result<(), String> {
    use ClientboundGameplay::{Acknowledgement as Ack, BlockUpdate};
    let (mut w, id) = flat_mob_arena()?;
    let other = peer(&mut w)?;
    let air = BlockUpdate {
        packed_position: packed_position::pack(TARGET.x, TARGET.y, TARGET.z)
            .map_err(|e| format!("{e:?}"))?,
        state_id: 0,
    };
    for (duration, finish) in [(100, false), (3, true)] {
        let rt = w.coordinator.runtime_mut();
        rt.clear_status_effects(PLAYER, None)
            .map_err(|e| format!("{e:?}"))?;
        rt.apply_status_effect_by_name(PLAYER, "mining_fatigue", duration, 0, false, true)
            .map_err(|e| format!("{e:?}"))?;
        prepare(&mut w, id, block("stone")?, Some("wooden_pickaxe"))?;
        frames(&mut w, other)?;
        dig(&mut w, id, 0, 1, 1)?;
        assert_eq!(w.players[&id].mining.ok_or("dig")?.required_ticks, 75);
        ticks(&mut w, 27)?;
        assert_eq!(
            w.players[&id].mining.ok_or("dig")?.required_ticks,
            if finish { 23 } else { 75 }
        );
        dig(&mut w, id, 3, 1, 2)?;
        assert_eq!(blockname(&w, TARGET), if finish { "air" } else { "stone" });
        let replies = dig_replies(&mut w, id)?;
        if finish {
            assert_eq!(replies, [Ack(1), air.clone(), Ack(2)]);
            let stages: Vec<_> = frames(&mut w, other)?
                .into_iter()
                .filter_map(|msg| match msg {
                    ClientboundMultiplayer::BlockDestruction {
                        breaker_id,
                        progress,
                        ..
                    } if breaker_id == id => Some(progress),
                    _ => None,
                })
                .collect();
            assert!(
                stages.len() > 3 && stages.ends_with(&[9, 255]),
                "{stages:?}"
            );
            assert!(stages.windows(2).all(|v| v[1] > v[0]));
        }
        dig(&mut w, id, 3, 1, 3)?;
        assert_eq!(balance(&w, "cobblestone"), u32::from(finish));
        assert_eq!(wear(&w)?, u16::from(finish));
    }
    Ok(())
}

#[test]
fn haste_start_expiry_and_tool_changes_during_mining() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    prepare(&mut w, id, block("stone")?, Some("wooden_pickaxe"))?;
    dig(&mut w, id, 0, 1, 1)?;
    ticks(&mut w, 5)?;
    let start = w.players[&id].mining.ok_or("dig")?.required_ticks;
    w.coordinator
        .runtime_mut()
        .apply_status_effect_by_name(PLAYER, "haste", 8, 1, false, true)
        .map_err(|e| format!("{e:?}"))?;
    ticks(&mut w, 3)?;
    assert!(w.players[&id].mining.ok_or("dig")?.required_ticks < start);
    ticks(&mut w, 7)?;
    let mining = w.players[&id].mining.ok_or("dig")?;
    assert_eq!(mining.required_ticks, start);
    // Some time spent at the higher rate suffices for the server's 70% tolerance.
    assert!(mining.can_finish(TARGET, block("stone")?, w.world_tick));
    send(&mut w, id, ServerboundGameplay::SelectedSlot(2))?;
    send(&mut w, id, ServerboundGameplay::SelectedSlot(3))?;
    assert!(w.players[&id].mining.is_none());
    dig(&mut w, id, 3, 1, 2)?;
    assert_eq!(blockname(&w, TARGET), "stone");
    assert_eq!(wear(&w)?, 0);
    dig(&mut w, id, 0, 1, 3)?;
    ticks(&mut w, 24)?;
    w.coordinator
        .runtime_mut()
        .players
        .get_mut(&PLAYER)
        .ok_or("player")?
        .slots[3] = Some(stack("stone_pickaxe", 1)?);
    dig(&mut w, id, 3, 1, 4)?;
    assert_eq!(blockname(&w, TARGET), "stone");
    assert_eq!(wear(&w)?, 0);
    assert_eq!(balance(&w, "cobblestone"), 0);
    Ok(())
}

#[test]
fn creative_start_updates_both_viewers_and_stop_cannot_break_a_replacement() -> Result<(), String> {
    use ClientboundGameplay::{Acknowledgement as Ack, BlockUpdate};
    let (mut w, id) = flat_mob_arena()?;
    let other = peer(&mut w)?;
    w.set_player_game_mode(id, GameModeWire::Creative);
    prepare(&mut w, id, block("stone")?, Some("wooden_pickaxe"))?;
    dig_replies(&mut w, other)?;
    dig(&mut w, id, 0, 1, 1)?;
    assert_eq!(blockname(&w, TARGET), "air");
    assert!(w.players[&id].mining.is_none());
    let air = BlockUpdate {
        packed_position: packed_position::pack(TARGET.x, TARGET.y, TARGET.z)
            .map_err(|e| format!("{e:?}"))?,
        state_id: 0,
    };
    assert_eq!(dig_replies(&mut w, id)?, [air.clone(), Ack(1)]);
    assert_eq!(dig_replies(&mut w, other)?, [air]);
    prepare(&mut w, id, block("dirt")?, Some("wooden_pickaxe"))?;
    dig_replies(&mut w, other)?;
    dig(&mut w, id, 3, 1, 2)?;
    assert_eq!(dig_replies(&mut w, id)?, [Ack(2)]);
    assert!(dig_replies(&mut w, other)?.is_empty());
    assert_eq!(blockname(&w, TARGET), "dirt");
    assert_eq!(balance(&w, "cobblestone"), 0);
    assert_eq!(wear(&w)?, 0);
    for (mode, name) in [
        (GameModeWire::Creative, "bedrock"),
        (GameModeWire::Adventure, "stone"),
        (GameModeWire::Spectator, "stone"),
    ] {
        w.set_player_game_mode(id, mode);
        prepare(&mut w, id, block(name)?, Some("wooden_pickaxe"))?;
        dig(&mut w, id, 0, 1, 3)?;
        assert!(w.players[&id].mining.is_none());
        dig(&mut w, id, 3, 1, 4)?;
        assert_eq!(blockname(&w, TARGET), name);
        assert_eq!(wear(&w)?, 0);
    }
    Ok(())
}

#[test]
fn block_drops_disables_generated_items_without_waiving_wear() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    for rule in ["false", "true"] {
        w.handle_command(id, &format!("gamerule block_drops {rule}"));
        assert_eq!(
            w.coordinator
                .runtime()
                .get_gamerule("block_drops")
                .as_deref(),
            Some(rule)
        );
        prepare(&mut w, id, block("stone")?, Some("wooden_pickaxe"))?;
        dig(&mut w, id, 0, 1, 1)?;
        ticks(&mut w, 23)?;
        dig(&mut w, id, 3, 1, 2)?;
        assert_eq!(blockname(&w, TARGET), "air");
        assert_eq!(balance(&w, "cobblestone"), u32::from(rule == "true"));
        assert_eq!(wear(&w)?, 1);
    }
    Ok(())
}

#[test]
fn portals_respect_entry_and_both_delays_before_generating_the_destination() -> Result<(), String> {
    for (mode, allowed, custom, limit) in [
        ("survival", false, None, 85),
        ("creative", false, None, 3),
        ("creative", true, None, 1),
        ("survival", true, None, 80),
        ("survival", true, Some(7), 7),
        ("creative", true, Some(3), 3),
    ] {
        let (mut w, id) = flat_mob_arena()?;
        w.handle_command(id, &format!("gamemode {mode}"));
        w.handle_command(
            id,
            &format!("gamerule allow_entering_nether_using_portals {allowed}"),
        );
        if let Some(n) = custom {
            let key = if mode == "creative" {
                "players_nether_portal_creative_delay"
            } else {
                "players_nether_portal_default_delay"
            };
            w.handle_command(id, &format!("gamerule {key} {n}"));
        }
        let bottom = BlockPos { x: 4, y: 135, z: 8 };
        let obsidian = block("obsidian")?;
        let portal = block("nether_portal")?;
        let state = w.coordinator.runtime_mut().dimensions.dimension_mut(DIM);
        for x in 3..=6 {
            for y in 134..=138 {
                let which = if x == 3 || x == 6 || y == 134 || y == 138 {
                    obsidian
                } else {
                    portal
                };
                state
                    .set_block_raw(BlockPos { x, y, z: 8 }, which)
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        assert_eq!(w.current_block_at_in_dim(DIM, bottom), Some(portal));
        assert_eq!(
            w.coordinator.runtime().players[&PLAYER].creative,
            mode == "creative"
        );
        assert_eq!(
            w.coordinator
                .runtime()
                .rule_bool("allow_entering_nether_using_portals"),
            allowed
        );

        let dest = VanillaDimensionId::Nether;
        let count = |w: &MultiplayerWorld| {
            w.coordinator
                .runtime()
                .dimensions
                .dimension(dest)
                .store()
                .loaded_chunks()
        };
        let before = count(&w);
        for tick in 1..=limit {
            w.step_world_tick()?;
            let entered = allowed && tick == limit;
            assert_eq!(
                w.coordinator.runtime().players[&PLAYER].dimension,
                if entered { dest } else { DIM },
                "{mode} tick {tick}"
            );
            if !entered {
                assert_eq!(count(&w), before);
            }
        }
    }
    Ok(())
}

#[test]
fn roofed_room_respects_peaceful_and_spawn_monsters_without_removing_animals() -> Result<(), String>
{
    use ironleaf_sim::entities::EntityCategory;
    for (difficulty, rule) in [
        ("normal", "true"),
        ("normal", "false"),
        ("peaceful", "true"),
    ] {
        let (mut w, id) = flat_mob_arena()?;
        let floor = block("stone")?;
        let rt = w.coordinator.runtime_mut();
        for cx in -2..=2 {
            for cz in -2..=2 {
                let chunk = ChunkPos { x: cx, z: cz };
                rt.ensure_chunk(DIM, chunk).map_err(|e| e.to_string())?;
                let state = rt.dimensions.dimension_mut(DIM);
                for x in (cx * 16)..(cx * 16 + 16) {
                    for z in (cz * 16)..(cz * 16 + 16) {
                        for y in [134, 139] {
                            state
                                .set_block_raw(BlockPos { x, y, z }, floor)
                                .map_err(|e| format!("{e:?}"))?;
                        }
                    }
                }
                state.recompute_light_with_neighbors(chunk);
            }
        }
        let monsters = |w: &MultiplayerWorld| {
            w.coordinator
                .runtime()
                .overworld
                .entities
                .entities()
                .iter()
                .filter(|e| !e.removed && e.meta().category == EntityCategory::Monster)
                .count()
        };
        w.handle_command(id, &format!("difficulty {difficulty}"));
        w.handle_command(id, &format!("gamerule spawn_monsters {rule}"));
        w.handle_command(id, "gamerule spawn_mobs true");
        let rt = w.coordinator.runtime();
        let level = rt.difficulty();
        assert_eq!(level, if difficulty == "peaceful" { 0 } else { 2 });
        assert_eq!(rt.rule_bool("spawn_monsters"), rule == "true");
        assert!(rt.rule_bool("spawn_mobs"));
        assert_eq!(monsters(&w), 0);

        let cow = w
            .coordinator
            .runtime_mut()
            .spawn_mob(DIM, EntityTypeId::COW, [8.5, 135., 8.5])
            .map_err(|e| format!("{e:?}"))?;
        ticks(&mut w, 20)?;
        assert_eq!(monsters(&w) > 0, difficulty == "normal" && rule == "true");
        assert!(w.coordinator.runtime().entity_snapshot(DIM, cow).is_some());
    }
    Ok(())
}

#[test]
fn mob_drops_controls_loot_and_experience_without_preventing_death() -> Result<(), String> {
    for rule in ["true", "false"] {
        let (mut w, id) = flat_mob_arena()?;
        w.handle_command(id, &format!("gamerule mob_drops {rule}"));
        assert_eq!(
            w.coordinator.runtime().rule_bool("mob_drops"),
            rule == "true"
        );
        let rt = w.coordinator.runtime_mut();
        let pig = rt
            .spawn_mob(DIM, EntityTypeId::PIG, [6.5, 135.0, 8.5])
            .map_err(|e| format!("{e:?}"))?;
        rt.overworld
            .entities
            .get_mut(pig)
            .ok_or("missing target")?
            .health = 0.1;
        w.flush_runtime_events_for_player(PLAYER);

        packet(
            &mut w,
            id,
            ServerboundMultiplayer::Attack { entity_id: pig },
        )?;
        assert!(w.coordinator.runtime().entity_snapshot(DIM, pig).is_none());
        assert_eq!(balance(&w, "porkchop") > 0, rule == "true");
        let xp = w
            .coordinator
            .runtime()
            .overworld
            .entities
            .entities()
            .iter()
            .any(|e| !e.removed && e.type_id == EntityTypeId::EXPERIENCE_ORB);
        assert_eq!(xp, rule == "true");
    }
    Ok(())
}

fn at_bench(w: &mut MultiplayerWorld, id: i32) -> Result<(), String> {
    ticks(w, 1)?;
    let loc = [4.5, 135., 8.5];
    w.players.get_mut(&id).ok_or("actor")?.position = loc;
    w.coordinator
        .set_player_position(PLAYER, loc, [0.; 2])
        .map_err(|e| format!("{e:?}"))?;
    for x in 3..=8 {
        replace(w, BlockPos { x, y: 134, z: 8 }, block("stone")?)?;
    }
    Ok(())
}

#[test]
fn enchanting_spends_levels_points_and_lapis_once_even_across_restart() -> Result<(), String> {
    use ironleaf_sim::combat_effects::{
        level_from_total_xp, total_xp_for_level, xp_for_next_level,
    };
    let root = SaveDir::new("phase4-enchant")?;
    let mut w = root.open()?;
    let id = join(&mut w, PLAYER, "Walker")?;
    at_bench(&mut w, id)?;
    let mut final_points = 0;
    // No levels, insufficient lapis, invalid button, and all three valid costs.
    for (level, lapis, button, paid) in [
        (0, 3, 2, 0),
        (30, 2, 2, 0),
        (30, 3, 3, 0),
        (30, 3, 0, 1),
        (30, 3, 1, 2),
        (30, 3, 2, 3),
    ] {
        prepare(&mut w, id, block("enchanting_table")?, None)?;
        let rt = w.coordinator.runtime_mut();
        let partial = if paid == 2 {
            xp_for_next_level(level) / 2
        } else {
            0
        };
        let start = total_xp_for_level(level) + partial;
        rt.set_or_add_xp(PLAYER, start as i32, false, false)
            .map_err(|e| format!("{e:?}"))?;
        let p = rt.players.get_mut(&PLAYER).ok_or("player")?;
        p.slots.fill(None);
        p.slots[0] = Some(stack("iron_sword", 1)?);
        p.slots[1] = Some(stack("lapis_lazuli", lapis)?);
        let cid = open(&mut w, id, TARGET)?;
        click(&mut w, id, cid, 29, ContainerClickMode::QuickMove)?;
        click(&mut w, id, cid, 30, ContainerClickMode::QuickMove)?;
        frames(&mut w, id)?;
        packet(
            &mut w,
            id,
            ServerboundMultiplayer::ContainerButtonClick {
                container_id: cid,
                button_id: button,
            },
        )?;
        let remaining = level - paid;
        let expected = total_xp_for_level(remaining)
            + if partial == 0 {
                0
            } else {
                xp_for_next_level(remaining).div_ceil(2)
            };
        let bar = level_from_total_xp(expected);
        let shown: Vec<_> = frames(&mut w, id)?
            .into_iter()
            .filter_map(|msg| match msg {
                ClientboundMultiplayer::SetExperience {
                    level,
                    total_experience,
                    progress,
                } => Some((level, total_experience, progress)),
                _ => None,
            })
            .collect();
        if paid != 0 {
            assert!(!shown.is_empty(), "button {button}");
            assert!(
                shown
                    .iter()
                    .all(|p| *p == (remaining as i32, expected as i32, bar.1)),
                "{shown:?}"
            );
        }
        click(&mut w, id, cid, 0, ContainerClickMode::QuickMove)?;
        close(&mut w, id, cid)?;
        let p = &w.coordinator.runtime().players[&PLAYER];
        assert_eq!(
            (p.xp_level, p.xp_total, p.xp_progress),
            (remaining, expected, bar.1),
            "button {button}"
        );
        assert_eq!(
            p.slots
                .iter()
                .flatten()
                .any(|s| !s.enchantments().is_empty()),
            paid != 0
        );
        assert_eq!(balance(&w, "lapis_lazuli"), lapis - paid);
        final_points = expected;
    }
    save(w)?;
    let mut w = root.open()?;
    join(&mut w, PLAYER, "Walker")?;
    let p = &w.coordinator.runtime().players[&PLAYER];
    assert_eq!((p.xp_level, p.xp_total), (27, final_points));
    let (level, total, _) = w
        .coordinator
        .runtime_mut()
        .set_or_add_xp(PLAYER, 1, false, true)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!((level, total), (27, final_points + 1));
    Ok(())
}

#[test]
fn disabling_block_loot_keeps_stored_items_and_suppresses_detached_torches() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    w.handle_command(id, "gamerule block_drops false");
    prepare(&mut w, id, block("chest")?, None)?;
    w.coordinator
        .runtime_mut()
        .overworld
        .chest_slots
        .get_mut(&TARGET)
        .ok_or("chest")?[0] = Some(stack("emerald", 9)?);
    dig(&mut w, id, 0, 1, 1)?;
    ticks(&mut w, 80)?;
    dig(&mut w, id, 3, 1, 2)?;
    assert_eq!(blockname(&w, TARGET), "air");
    assert_eq!(balance(&w, "chest"), 0);
    assert_eq!(balance(&w, "emerald"), 9);
    let above = BlockPos {
        y: TARGET.y + 1,
        ..TARGET
    };
    for (value, n) in [("false", 0), ("true", 1)] {
        w.coordinator
            .runtime_mut()
            .set_gamerule("block_drops", value)?;
        replace(&mut w, TARGET, block("stone")?)?;
        replace(&mut w, above, block("torch")?)?;
        replace(&mut w, TARGET, VanillaBlockState::AIR)?;
        assert_eq!(blockname(&w, above), "air");
        assert_eq!(balance(&w, "torch"), n);
    }
    Ok(())
}

#[test]
fn commands_identify_stored_only_rules_on_change_and_query() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    let rules = w.coordinator.runtime().all_gamerule_pairs();
    assert_eq!(
        rules
            .iter()
            .filter(|(k, _)| GameRuleMap::has_runtime_effect(k))
            .count(),
        30
    );
    frames(&mut w, id)?;
    for (cmd, inactive) in [
        ("gamerule command_block_output false", true),
        ("gamerule command_block_output", true),
        ("gamerule spawn_monsters false", false),
        ("gamerule minecraft:mob_drops", false),
    ] {
        w.handle_command(id, cmd);
        let replies = frames(&mut w, id)?;
        let msg = replies
            .iter()
            .find_map(|f| match f {
                ClientboundMultiplayer::SystemChat {
                    content: NbtTextComponent::Plain(v),
                    ..
                } => Some(v),
                _ => None,
            })
            .ok_or("missing feedback")?;
        assert!(msg.starts_with("Gamerule "), "{msg}");
        assert_eq!(msg.contains("no gameplay effect"), inactive);
    }
    Ok(())
}

fn check_machine(w: &MultiplayerWorld, burning: bool) -> Result<(), String> {
    use ironleaf_model::LightLookup;
    let rt = w.coordinator.runtime();
    let machine = rt.overworld.furnaces.get(&TARGET).ok_or("machine")?;
    assert_eq!(machine.burn_time > 0, burning);
    let state = w
        .current_block_at_in_dim(DIM, TARGET)
        .ok_or("missing state")?;
    assert_eq!(
        vanilla_blocks::get_property(state, "lit"),
        Some(if burning { "true" } else { "false" })
    );
    assert_eq!(
        rt.dimensions.dimension(DIM).block_light(TARGET) > 0,
        burning
    );
    Ok(())
}

fn expect_light(
    w: &mut MultiplayerWorld,
    id: i32,
    burning: bool,
    updates: usize,
) -> Result<(), String> {
    let target =
        packed_position::pack(TARGET.x, TARGET.y, TARGET.z).map_err(|e| format!("{e:?}"))?;
    let (mut changed, mut lights) = (0, 0);
    for (pid, b) in decode_all_outbound(&mut w.players.get_mut(&id).ok_or("session")?.outbound)? {
        if let Ok(ClientboundGameplay::BlockUpdate {
            packed_position,
            state_id,
        }) = gameplay::decode_clientbound(pid, &b, LIMITS)
            && packed_position == target
        {
            changed += 1;
            assert_eq!(
                vanilla_blocks::get_property(VanillaBlockState(state_id as u32), "lit"),
                Some(if burning { "true" } else { "false" })
            );
        }
        if pid == multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID
            && matches!(
                multiplayer_packets::decode_clientbound(pid, &b),
                Ok(ClientboundMultiplayer::LightUpdate {
                    chunk_x: 0,
                    chunk_z: 0,
                    ..
                })
            )
        {
            lights += 1;
        }
    }
    assert_eq!((changed, lights), (updates, updates), "receiver {id}");
    Ok(())
}

#[test]
fn fuel_and_light_are_independent_of_zero_one_or_two_viewers() -> Result<(), String> {
    let (mut w, id) = flat_mob_arena()?;
    let other = peer(&mut w)?;
    w.coordinator
        .runtime_mut()
        .set_gamerule("random_tick_speed", "0")?;
    for (name, input) in [
        ("furnace", "raw_iron"),
        ("smoker", "beef"),
        ("blast_furnace", "raw_iron"),
    ] {
        for n in 0..=2 {
            replace(&mut w, TARGET, VanillaBlockState::AIR)?;
            prepare(&mut w, id, block(name)?, None)?;
            let mut windows = Vec::new();
            for viewer in [id, other].into_iter().take(n) {
                windows.push((viewer, open(&mut w, viewer, TARGET)?));
            }
            let f = w
                .coordinator
                .runtime_mut()
                .overworld
                .furnaces
                .get_mut(&TARGET)
                .ok_or("machine")?;
            f.input = Some(stack(input, 1)?);
            f.fuel = Some(stack("stick", 1)?);
            for session in [id, other] {
                w.players
                    .get_mut(&session)
                    .ok_or("session")?
                    .outbound
                    .clear();
            }
            for (burning, updates) in [(true, 1), (true, 0), (false, 1), (false, 0)] {
                if !burning && updates == 1 {
                    let f = w
                        .coordinator
                        .runtime_mut()
                        .overworld
                        .furnaces
                        .get_mut(&TARGET)
                        .ok_or("machine")?;
                    assert!(f.cook_progress > 0 && f.fuel.is_none());
                    f.burn_time = 1;
                }
                ticks(&mut w, 1)?;
                check_machine(&w, burning)?;
                for session in [id, other] {
                    expect_light(&mut w, session, burning, updates)?;
                }
            }
            for (viewer, cid) in windows {
                close(&mut w, viewer, cid)?;
            }
        }
    }
    Ok(())
}

#[test]
fn closed_furnace_saves_fire_and_goes_dark_after_the_last_fuel_tick() -> Result<(), String> {
    let root = SaveDir::new("phase4-furnace")?;
    let mut w = root.open()?;
    let id = join(&mut w, PLAYER, "Walker")?;
    at_bench(&mut w, id)?;
    w.coordinator
        .runtime_mut()
        .set_gamerule("random_tick_speed", "0")?;
    prepare(&mut w, id, block("furnace")?, None)?;
    let p = w
        .coordinator
        .runtime_mut()
        .players
        .get_mut(&PLAYER)
        .ok_or("player")?;
    p.slots[0] = Some(stack("raw_iron", 1)?);
    p.slots[1] = Some(stack("stick", 1)?);
    let cid = open(&mut w, id, TARGET)?;
    click(&mut w, id, cid, 30, ContainerClickMode::QuickMove)?;
    click(&mut w, id, cid, 31, ContainerClickMode::QuickMove)?;
    close(&mut w, id, cid)?;
    ticks(&mut w, 4)?;
    check_machine(&w, true)?;
    let before = w.coordinator.runtime().overworld.furnaces[&TARGET].clone();
    save(w)?;
    let mut w = root.open()?;
    join(&mut w, PLAYER, "Walker")?;
    check_machine(&w, true)?;
    assert_eq!(w.coordinator.runtime().overworld.furnaces[&TARGET], before);
    ticks(&mut w, u32::from(before.burn_time))?;
    check_machine(&w, false)?;
    save(w)?;
    let mut w = root.open()?;
    join(&mut w, PLAYER, "Walker")?;
    check_machine(&w, false)?;
    Ok(())
}
