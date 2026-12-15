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
            assert_eq!(replies, [Ack(1), air, Ack(2)]);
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
    assert_eq!(dig_replies(&mut w, id)?, [air, Ack(1)]);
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

fn login(w: &mut MultiplayerWorld, uuid: [u8; 16], name: &str) -> Result<i32, String> {
    let id = w.admit_player(uuid, name.into(), Vec::new())?;
    send_accept_tp(w, id)?;
    w.coordinator.runtime_mut().set_client_loaded(uuid);
    Ok(id)
}

fn initial_packets(
    w: &mut MultiplayerWorld,
    id: i32,
    mode: GameModeWire,
    dim: VanillaDimensionId,
) -> Result<Vec<ClientboundMultiplayer>, String> {
    let raw = decode_all_outbound(&mut w.players.get_mut(&id).ok_or("session")?.outbound)?;
    let data = &raw.iter().find(|(pid, _)| *pid == 0x32).ok_or("join")?.1;
    let decoded = ironleaf_java::join::decode_join(
        data,
        JoinLimits {
            maximum_payload_bytes: ironleaf_java::join::MAXIMUM_PAYLOAD_BYTES,
            maximum_dimensions: ironleaf_java::join::MAXIMUM_DIMENSIONS,
            maximum_identifier_bytes: ironleaf_java::join::MAXIMUM_IDENTIFIER_BYTES,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    let info = decoded.fields().spawn;
    assert_eq!(
        (info.current_mode, info.dimension_key),
        (mode as u8, dim.as_str())
    );
    Ok(raw
        .into_iter()
        .filter_map(|(pid, data)| multiplayer_packets::decode_clientbound(pid, &data).ok())
        .collect())
}

#[test]
fn settings_and_both_player_modes_survive_reconnect_and_two_full_checkpoints() -> Result<(), String>
{
    let root = SaveDir::new("phase4-rules")?;
    let mut w = root.open()?;
    let owner = login(&mut w, PLAYER, "Walker")?;
    let other = [2; 16];
    let guest = login(&mut w, other, "Builder")?;
    w.set_player_op_level(owner, 4);
    w.handle_command(owner, "difficulty hard");
    packet(
        &mut w,
        owner,
        ServerboundMultiplayer::LockDifficulty { locked: true },
    )?;
    for rule in [
        "keep_inventory true",
        "advance_time false",
        "advance_weather false",
        "spawn_mobs false",
        "block_drops false",
        "random_tick_speed 19",
        "players_nether_portal_default_delay 23",
        "command_block_output false",
    ] {
        w.handle_command(owner, &format!("gamerule {rule}"));
    }
    w.set_player_game_mode(owner, GameModeWire::Creative);
    w.set_player_game_mode(guest, GameModeWire::Spectator);
    let marker = BlockPos { x: 5, y: 113, z: 5 };
    replace(&mut w, marker, block("gold_block")?)?;
    let rt = w.coordinator.runtime_mut();
    rt.players.get_mut(&PLAYER).ok_or("Walker")?.slots[8] = Some(stack("emerald", 6)?);
    rt.players.get_mut(&other).ok_or("Builder")?.slots[7] = Some(stack("iron_ingot", 9)?);
    let settings = rt.all_gamerule_pairs();
    w.remove_player(owner);
    w.remove_player(guest);
    for pass in 0..3 {
        assert_eq!(w.coordinator.runtime().all_gamerule_pairs(), settings);
        let a = login(&mut w, PLAYER, "Walker")?;
        let b = login(&mut w, other, "Builder")?;
        for (eid, mode) in [(a, GameModeWire::Creative), (b, GameModeWire::Spectator)] {
            let expected_build = mode == GameModeWire::Creative;
            let messages = initial_packets(&mut w, eid, mode, DIM)?;
            assert!(messages.iter().any(|f| matches!(
                f,
                ClientboundMultiplayer::ChangeDifficulty {
                    difficulty: DifficultyWire::Hard,
                    locked: true
                }
            )));
            assert!(messages.iter().any(
                |f| matches!(f,ClientboundMultiplayer::GameRuleValues{values} if *values==settings)
            ));
            assert!(messages.iter().any(|f| matches!(f,ClientboundMultiplayer::PlayerAbilities {invulnerable:true,can_fly:true,instabuild,flying,..} if *instabuild==expected_build && *flying!=expected_build)));
            assert!(
                messages
                    .iter()
                    .any(|f| matches!(f, ClientboundMultiplayer::SetTime { rate: 0.0, .. }))
            );
            assert!(
                w.coordinator
                    .player(&w.players[&eid].uuid)
                    .ok_or("session")?
                    .invulnerable
            );
        }
        let t = w.coordinator.day_time();
        ticks(&mut w, 2)?;
        assert_eq!(w.coordinator.day_time(), t);
        let rt = w.coordinator.runtime();
        assert!(rt.keep_inventory());
        assert_eq!(rt.config.random_tick_speed, 19);
        assert_eq!(rt.players[&PLAYER].slots[8], Some(stack("emerald", 6)?));
        assert_eq!(rt.players[&other].slots[7], Some(stack("iron_ingot", 9)?));
        assert!(rt.players[&PLAYER].creative && rt.players[&other].spectator);
        assert_eq!(blockname(&w, marker), "gold_block");
        w.handle_command(a, "difficulty easy");
        assert_eq!(w.coordinator.runtime().difficulty(), 3);
        // On each save one player is offline. Alternate which record is
        // merged into the live snapshot to catch mode swaps by vector index.
        w.remove_player(if pass == 0 { a } else { b });
        w.coordinator.mark_dirty();
        if pass == 2 {
            break;
        }
        save(w)?;
        w = root.open()?;
    }
    Ok(())
}

fn hearts_on_wire(w: &mut MultiplayerWorld, uuid: [u8; 16]) -> Result<Option<f32>, String> {
    let id = w.uuid_to_entity[&uuid];
    Ok(frames(w, id)?
        .into_iter()
        .rev()
        .find_map(|packet| match packet {
            ClientboundMultiplayer::SetEntityData { entity_id, entries } if entity_id == id => {
                entries
                    .into_iter()
                    .find_map(|entry| match (entry.id, entry.value) {
                        (data_idx::PLAYER_ABSORPTION, EntityDataValue::Float(value)) => Some(value),
                        _ => None,
                    })
            }
            _ => None,
        }))
}

#[test]
fn absorption_keeps_full_partial_and_zero_through_reconnect_autosave_and_expiry()
-> Result<(), String> {
    let root = SaveDir::new("phase4-hearts")?;
    let copy = SaveDir::new("phase4-auto-hearts")?;
    let mut w = root.open()?;
    let cases = [
        (PLAYER, "Walker", 4.),
        ([2; 16], "Builder", 1.),
        ([3; 16], "Traveler", 0.),
    ];
    for (uuid, name, _) in cases {
        join(&mut w, uuid, name)?;
    }
    ticks(&mut w, 1)?;
    let rt = w.coordinator.runtime_mut();
    for (uuid, _, remaining) in cases {
        rt.apply_status_effect_by_name(uuid, "absorption", 25, 0, false, true)
            .map_err(|e| format!("{e:?}"))?;
        if remaining < 4. {
            rt.apply_player_damage(uuid, 4. - remaining, SimDamageKind::Melee, None)
                .map_err(|e| format!("{e:?}"))?;
        }
        assert_eq!(rt.players[&uuid].absorption, remaining);
    }
    ticks(&mut w, 4)?;
    for (uuid, name, remaining) in cases {
        assert_eq!(hearts_on_wire(&mut w, uuid)?, Some(remaining));
        w.remove_player(w.uuid_to_entity[&uuid]);
        join(&mut w, uuid, name)?;
        assert_eq!(hearts_on_wire(&mut w, uuid)?, Some(remaining));
        assert_eq!(w.coordinator.runtime().players[&uuid].absorption, remaining);
    }
    w.coordinator.set_auto_checkpoint_interval(Some(1));
    ticks(&mut w, 1)?;
    w.coordinator
        .flush_persistence()
        .map_err(|e| format!("{e:?}"))?
        .ok_or("no autosave")?;
    std::fs::copy(root.0.join("region.ilrg"), copy.0.join("region.ilrg"))
        .map_err(|e| e.to_string())?;
    save(w)?;
    for dir in [&root, &copy] {
        let mut w = dir.open()?;
        for (uuid, name, remaining) in cases {
            join(&mut w, uuid, name)?;
            let p = &w.coordinator.runtime().players[&uuid];
            assert_eq!(p.absorption, remaining);
            assert!(p.effects.has(EffectId::ABSORPTION));
            assert_eq!(hearts_on_wire(&mut w, uuid)?, Some(remaining));
        }
        ticks(&mut w, 25)?;
        for (uuid, _, remaining) in cases {
            let p = &w.coordinator.runtime().players[&uuid];
            assert_eq!(p.absorption, 0.);
            assert!(!p.effects.has(EffectId::ABSORPTION));
            if remaining > 0. {
                assert_eq!(hearts_on_wire(&mut w, uuid)?, Some(0.));
            }
        }
        save(w)?;
    }
    Ok(())
}

fn spawn_packet(
    packets: &[ClientboundMultiplayer],
    dim: VanillaDimensionId,
    spawn: BlockPos,
) -> bool {
    packets.iter().any(|msg| {
        matches!(msg,
        ClientboundMultiplayer::SetDefaultSpawnPosition{dimension_key,pos,..}
        if dimension_key==dim.as_str() && *pos==[spawn.x,spawn.y,spawn.z])
    })
}
#[test]
fn fresh_joins_follow_moved_world_spawn_while_return_and_personal_spawns_stay_distinct()
-> Result<(), String> {
    let root = SaveDir::new("phase4-spawn")?;
    let mut w = root.open()?;
    let id = join(&mut w, PLAYER, "Walker")?;
    at_bench(&mut w, id)?;
    let home = w.players[&id].position;
    let spawn = BlockPos {
        x: 50,
        y: 135,
        z: -18,
    };
    let private = BlockPos { x: 6, y: 135, z: 8 };
    let arrival = [50.5, 135., -17.5];
    let center = ChunkPos { x: 3, z: -2 };
    w.set_player_op_level(id, 4);
    replace(&mut w, BlockPos { y: 134, ..spawn }, block("stone")?)?;
    w.handle_command(id, "setworldspawn 50 135 -18");
    w.coordinator
        .runtime_mut()
        .set_player_spawnpoint(PLAYER, DIM, private, true)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        w.coordinator.runtime().default_spawn_location(),
        (DIM, arrival)
    );
    for (guest, name) in [([2; 16], "Builder"), ([3; 16], "Traveler")] {
        let b = join(&mut w, guest, name)?;
        assert!(spawn_packet(
            &initial_packets(&mut w, b, GameModeWire::Survival, DIM)?,
            DIM,
            spawn
        ));
        assert_eq!(w.players[&b].center_chunk, center);
        assert!(w.players[&b].sent_chunks.contains(&center));
        ticks(&mut w, 2)?;
        assert_eq!(w.players[&b].position, arrival);
        assert_eq!(
            w.coordinator.player(&guest).ok_or("shard")?.position,
            arrival
        );
        w.kill_session_player(b);
        w.finish_respawn(b);
        assert_eq!(w.players[&b].position, arrival);
        assert!(spawn_packet(&frames(&mut w, b)?, DIM, spawn));
        if guest == [2; 16] {
            save(w)?;
            w = root.open()?;
        }
    }
    let id = join(&mut w, PLAYER, "Walker")?;
    assert_eq!(w.players[&id].position, home);
    assert!(spawn_packet(
        &initial_packets(&mut w, id, GameModeWire::Survival, DIM)?,
        DIM,
        spawn
    ));
    w.kill_session_player(id);
    w.finish_respawn(id);
    assert_eq!(w.players[&id].position, [6.5, 135., 8.5]);
    assert!(spawn_packet(&frames(&mut w, id)?, DIM, spawn));
    Ok(())
}

#[test]
fn first_join_honors_non_overworld_spawn_dimension_after_restart() -> Result<(), String> {
    let root = SaveDir::new("phase4-nether-home")?;
    let mut w = root.open()?;
    let spawn = BlockPos { x: 38, y: 92, z: 5 };
    let dim = VanillaDimensionId::Nether;
    let rt = w.coordinator.runtime_mut();
    for (y, name) in [(91, "stone"), (92, "air"), (93, "air")] {
        rt.set_block(dim, BlockPos { y, ..spawn }, block(name)?)
            .map_err(|e| format!("{e:?}"))?;
    }
    rt.set_world_spawn(dim, spawn);
    save(w)?;
    let mut w = root.open()?;
    let id = join(&mut w, PLAYER, "Walker")?;
    let packets = initial_packets(&mut w, id, GameModeWire::Survival, dim)?;
    assert!(spawn_packet(&packets, dim, spawn));
    let center = ChunkPos { x: 2, z: 0 };
    assert!(w.players[&id].sent_chunks.contains(&center));
    ticks(&mut w, 2)?;
    assert_eq!(w.players[&id].dimension, dim);
    assert_eq!(w.players[&id].position, [38.5, 92., 5.5]);
    assert_eq!(w.coordinator.runtime().players[&PLAYER].dimension, dim);
    Ok(())
}

const CORNER: [(i32, i32); 4] = [(2, 5), (3, 5), (2, 6), (3, 6)];
struct Corner {
    cells: Vec<(VanillaBlockState, u8, u8)>,
    packets: Vec<Vec<u8>>,
}

fn stream_corner(w: &mut MultiplayerWorld, reverse: bool) -> Result<(), String> {
    let rt = w.coordinator.runtime_mut();
    let mut route = CORNER;
    if reverse {
        route.reverse();
    }
    let start = Instant::now();
    for (x, z) in route {
        let chunk = ChunkPos { x, z };
        while !rt
            .prepare_streamed_chunk(DIM, chunk)
            .map_err(|e| e.to_string())?
        {
            if start.elapsed() > Duration::from_secs(180) {
                return Err(format!("stalled at {chunk:?}"));
            }
            if !rt.poll_streamed_chunk(DIM).map_err(|e| e.to_string())? {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
    Ok(())
}

fn capture_corner(w: &mut MultiplayerWorld) -> Result<Corner, String> {
    // Capture the incremental light before packet encoding can relight a chunk.
    let rt = w.coordinator.runtime();
    let mut cells = Vec::with_capacity(CORNER.len() * 256 * 384);
    for (cx, cz) in CORNER {
        let light = rt
            .dimensions
            .dimension(DIM)
            .light_data(ChunkPos { x: cx, z: cz })
            .ok_or("missing light")?;
        for z in 0..16_u8 {
            for x in 0..16_u8 {
                for y in -64..320 {
                    let pos = BlockPos {
                        x: 16 * cx + i32::from(x),
                        y,
                        z: 16 * cz + i32::from(z),
                    };
                    cells.push((
                        rt.get_block(DIM, pos).map_err(|e| e.to_string())?,
                        light.sky_light(x, y, z),
                        light.block_light(x, y, z),
                    ));
                }
            }
        }
    }
    let mut packets = Vec::new();
    for (x, z) in CORNER {
        packets.push(w.stage_chunk_frame_in_dim(DIM, ChunkPos { x, z })?);
    }
    Ok(Corner { cells, packets })
}

fn same_corner(a: &Corner, b: &Corner) {
    assert_eq!(a.cells.len(), 393_216);
    assert_eq!(a.cells.len(), b.cells.len());
    for (i, (left, right)) in a.cells.iter().zip(&b.cells).enumerate() {
        if left != right {
            let (cx, cz) = CORNER[i / (256 * 384)];
            let x = cx * 16 + (i / 384 % 16) as i32;
            let y = (i % 384) as i32 - 64;
            let z = cz * 16 + (i / 384 / 16 % 16) as i32;
            assert_eq!(left, right, "block, sky and block light at {x}, {y}, {z}");
        }
    }
    assert!(a.packets == b.packets, "encoded chunk packets changed");
}

#[test]
fn streamed_forest_survives_eviction_and_two_disk_reloads_in_opposite_orders() -> Result<(), String>
{
    let dir = SaveDir::new("phase4-forest")?;
    let cfg = test_config()?
        .with_region_save_dir(Some(dir.0.clone()))
        .with_world_seed(0);
    let open = || MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 4);
    let mut w = open()?;
    stream_corner(&mut w, false)?;
    let edits = [
        (
            BlockPos {
                x: 47,
                y: 112,
                z: 95,
            },
            "gold_block",
        ),
        (
            BlockPos {
                x: 48,
                y: 112,
                z: 95,
            },
            "glowstone",
        ),
        (
            BlockPos {
                x: 48,
                y: 24,
                z: 96,
            },
            "air",
        ),
    ];
    let rt = w.coordinator.runtime_mut();
    for (pos, name) in edits {
        let block = vanilla_blocks::default_state_by_name(name).ok_or("block")?;
        rt.set_block(DIM, pos, block).map_err(|e| e.to_string())?;
        assert_eq!(rt.overworld.block_deltas.get(&pos), Some(&block));
    }
    let first = capture_corner(&mut w)?;
    let rt = w.coordinator.runtime_mut();
    for (x, z) in CORNER {
        assert!(rt.dimensions.unload_chunk(DIM, ChunkPos { x, z }));
    }
    stream_corner(&mut w, true)?;
    same_corner(&first, &capture_corner(&mut w)?);
    save(w)?;
    for reverse in [false, true] {
        let mut w = open()?;
        stream_corner(&mut w, reverse)?;
        for (pos, name) in edits {
            assert_eq!(blockname(&w, pos), name);
        }
        same_corner(&first, &capture_corner(&mut w)?);
        save(w)?;
    }
    Ok(())
}

#[test]
fn golden_apples_grant_absorption_once_and_milk_clears_saved_hearts() -> Result<(), String> {
    let root = SaveDir::new("phase4-apple")?;
    let mut w = root.open()?;
    let id = join(&mut w, PLAYER, "Keeper")?;
    ticks(&mut w, 1)?;
    let consume = |w: &mut MultiplayerWorld, id, name: &str| -> Result<(), String> {
        frames(w, id)?;
        let slot = usize::from(w.players[&id].selected_slot);
        let rp = w
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&PLAYER)
            .ok_or("player")?;
        rp.slots[slot] = Some(stack(name, 1)?);
        rp.food = 12;
        w.handle_use_item(id, Hand::Main, 1);
        assert!(w.players[&id].active_use.is_some(), "use {name}");
        w.world_tick += 40;
        w.sync_open_machines_and_active_actions();
        assert!(w.players[&id].active_use.is_none());
        assert_ne!(item(w, slot), name);
        Ok(())
    };
    consume(&mut w, id, "golden_apple")?;
    assert_eq!(w.coordinator.runtime().players[&PLAYER].absorption, 4.);
    assert_eq!(hearts_on_wire(&mut w, PLAYER)?, Some(4.));
    w.coordinator
        .runtime_mut()
        .apply_player_damage(PLAYER, 3., SimDamageKind::Melee, None)
        .map_err(|e| format!("{e:?}"))?;
    consume(&mut w, id, "golden_apple")?;
    assert_eq!(w.coordinator.runtime().players[&PLAYER].absorption, 1.);
    consume(&mut w, id, "enchanted_golden_apple")?;
    assert_eq!(w.coordinator.runtime().players[&PLAYER].absorption, 13.);
    assert_eq!(hearts_on_wire(&mut w, PLAYER)?, Some(13.));
    save(w)?;
    let mut w = root.open()?;
    let id = join(&mut w, PLAYER, "Keeper")?;
    assert_eq!(hearts_on_wire(&mut w, PLAYER)?, Some(13.));
    consume(&mut w, id, "milk_bucket")?;
    assert_eq!(w.coordinator.runtime().players[&PLAYER].absorption, 0.);
    assert_eq!(hearts_on_wire(&mut w, PLAYER)?, Some(0.));
    save(w)?;
    let mut w = root.open()?;
    join(&mut w, PLAYER, "Keeper")?;
    let rp = &w.coordinator.runtime().players[&PLAYER];
    assert!(!rp.effects.has(EffectId::ABSORPTION));
    assert_eq!(rp.absorption, 0.);
    Ok(())
}

#[test]
fn survival_damage_spends_hearts_once_and_cannot_replay_a_stale_health_value() -> Result<(), String>
{
    let root = SaveDir::new("phase4-vitals")?;
    let mut w = root.open()?;
    let id = join(&mut w, PLAYER, "Keeper")?;
    ticks(&mut w, 1)?;
    let pos = w.players[&id].position;
    let head = BlockPos {
        x: pos[0].floor() as i32,
        y: (pos[1] + 1.62).floor() as i32,
        z: pos[2].floor() as i32,
    };
    replace(&mut w, head, block("water")?)?;
    w.coordinator
        .runtime_mut()
        .apply_status_effect_by_name(PLAYER, "absorption", 600, 0, false, true)
        .map_err(|e| format!("{e:?}"))?;
    w.flush_all_runtime_events();
    frames(&mut w, id)?;
    let test_hit = |w: &mut MultiplayerWorld,
                    water: bool,
                    starve: bool,
                    damage: bool,
                    hearts: f32,
                    hp: f32|
     -> Result<(), String> {
        w.handle_command(id, &format!("gamerule drowning_damage {damage}"));
        assert_eq!(w.coordinator.runtime().rule_bool("drowning_damage"), damage);
        let rp = w
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&PLAYER)
            .ok_or("runtime")?;
        rp.air_ticks = 0;
        rp.drown_timer = 19;
        rp.food = if starve { 0 } else { 10 };
        rp.saturation = 0.;
        rp.starve_timer = if starve { 79 } else { 0 };
        w.coordinator
            .sync_runtime_player_vitals_to_coordinator(PLAYER);
        frames(w, id)?;
        ticks(w, 1)?;
        let rp = &w.coordinator.runtime().players[&PLAYER];
        assert_eq!(w.players[&id].block_head_in_water, water);
        assert_eq!((rp.absorption, rp.health), (hearts, hp));
        assert_eq!(w.coordinator.player(&PLAYER).ok_or("mirror")?.health, hp);
        assert_eq!(w.players[&id].health, hp);
        let mut drown_events = 0;
        for frame in frames(w, id)? {
            match frame {
                ClientboundMultiplayer::SetHealth { health, .. } => assert_eq!(health, hp),
                ClientboundMultiplayer::EntityEvent {
                    entity_id,
                    event_id: 67,
                } if entity_id == id => drown_events += 1,
                _ => {}
            }
        }
        assert_eq!(drown_events, usize::from(water && damage));
        Ok(())
    };
    test_hit(&mut w, true, false, false, 4., 20.)?;
    test_hit(&mut w, true, false, true, 2., 20.)?;
    replace(&mut w, head, block("air")?)?;
    test_hit(&mut w, false, true, true, 1., 20.)?;
    replace(&mut w, head, block("water")?)?;
    test_hit(&mut w, true, false, true, 0., 19.)?;
    save(w)?;
    let mut w = root.open()?;
    join(&mut w, PLAYER, "Keeper")?;
    let rp = &w.coordinator.runtime().players[&PLAYER];
    assert_eq!((rp.absorption, rp.health), (0., 19.));
    Ok(())
}
