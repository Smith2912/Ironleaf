//! Track A Wave 2 live play-parity integration tests over real TCP VarInt compressed frames,
//! Brigadier command parsing/completion, `MultiplayerWorldCoordinator`, and `WorldRuntime`.
#![forbid(unsafe_code)]

use ironleaf_host::commands::{
    EffectSubcommand, FillMode, ParsedCommand, SetBlockMode, TeleportSpec, TimeQueryKind,
    TimeSubcommand, WeatherMode, XpAction, XpUnit, build_commands_packet, parse_command,
    suggest_command,
};
use ironleaf_integration::world_runtime::RuntimeItemStack;
use ironleaf_java::multiplayer_packets::{
    CLIENTBOUND_CHUNK_BATCH_FINISHED_ID, CLIENTBOUND_COMMAND_SUGGESTIONS_ID,
    CLIENTBOUND_COMMANDS_ID, CLIENTBOUND_COOLDOWN_ID, CLIENTBOUND_GAME_RULE_VALUES_ID,
    CLIENTBOUND_PLAYER_COMBAT_KILL_ID, CLIENTBOUND_UPDATE_ATTRIBUTES_ID, ClientCommandAction,
    ClientboundMultiplayer, ContainerClickMode, DifficultyWire, GameModeWire, NbtTextComponent,
    PlayerCommandAction, PositionMoveRotationWire, ServerboundMultiplayer, decode_clientbound,
    decode_serverbound, encode_clientbound, encode_serverbound,
};
use ironleaf_model::{BlockPos, DimensionId, blocks, items};
use ironleaf_playtest_host::{
    multiplayer_host::MultiplayerWorldCoordinator,
    railway_config::{RailwayConfig, RailwayWorldMode},
    yard_policy::YardPolicy,
};
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::combat_effects::EffectId;
use ironleaf_wire::frame::{FrameLimits, decode_compressed, encode_compressed};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

const COMPRESSION_THRESHOLD: usize = 256;

fn frame_limits() -> FrameLimits {
    FrameLimits {
        maximum_body_bytes: 2 * 1024 * 1024,
        maximum_length_prefix_bytes: 5,
    }
}

fn show<E: core::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

struct TempSaveDir(PathBuf);

impl TempSaveDir {
    fn new(label: &str) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let dir = std::env::temp_dir().join(format!(
            "ironleaf-track-a-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(Self(dir))
    }
}

impl Drop for TempSaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn send_packet(stream: &mut TcpStream, id: i32, payload: &[u8]) -> Result<(), String> {
    let frame =
        encode_compressed(id, payload, COMPRESSION_THRESHOLD, frame_limits()).map_err(show)?;
    stream.write_all(&frame).map_err(|e| e.to_string())
}

fn recv_packet(stream: &mut TcpStream, buf: &mut Vec<u8>) -> Result<(i32, Vec<u8>), String> {
    let limits = frame_limits();
    let mut tmp = [0_u8; 4096];
    loop {
        if let Some(pkt) = decode_compressed(buf, COMPRESSION_THRESHOLD, limits).map_err(show)? {
            let consumed = pkt.consumed;
            let id = pkt.id;
            let payload = pkt.payload.into_owned();
            buf.drain(..consumed);
            return Ok((id, payload));
        }
        let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("unexpected EOF reading compressed frame".to_owned());
        }
        buf.extend_from_slice(&tmp[..n]);
    }
}

fn open_test_coordinator(
    label: &str,
) -> Result<(TempSaveDir, MultiplayerWorldCoordinator), String> {
    let save_dir = TempSaveDir::new(label)?;
    let cfg = RailwayConfig::new("01010101-0101-0101-0101-010101010101")
        .map_err(show)?
        .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
        .with_region_save_dir(Some(save_dir.0.clone()));
    let coord = MultiplayerWorldCoordinator::open_with_radii(
        &cfg,
        SessionPolicy::Alpha30,
        YardPolicy::Material64,
        2,
        0,
        4,
    )
    .map_err(show)?;
    Ok((save_dir, coord))
}

#[test]
fn tcp_join_commands_attributes_gamerules_suggestions_and_chunk_batch_varint() -> Result<(), String>
{
    let (_save_dir, mut coord) = open_test_coordinator("join-wire")?;
    let uuid = [1_u8; 16];
    let admitted_entity_id = coord
        .admit_player_with_username(uuid, "Alice", None)
        .map_err(show)?
        .entity_id;

    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;

    let client = std::thread::spawn(move || -> Result<(), String> {
        let mut stream = TcpStream::connect(addr).map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .map_err(|e| e.to_string())?;

        let mut rx = Vec::new();
        let mut saw_commands = false;
        let mut saw_attributes = false;
        let mut saw_gamerules = false;
        let mut saw_big_chunk_batch = false;
        for _ in 0..4 {
            let (id, payload) = recv_packet(&mut stream, &mut rx)?;
            match decode_clientbound(id, &payload).map_err(show)? {
                ClientboundMultiplayer::Commands {
                    entries,
                    root_index,
                } => {
                    assert_eq!(id, CLIENTBOUND_COMMANDS_ID);
                    assert_eq!(root_index, 0);
                    assert!(entries.len() > 20);
                    saw_commands = true;
                }
                ClientboundMultiplayer::UpdateAttributes {
                    entity_id,
                    attributes,
                } => {
                    assert_eq!(id, CLIENTBOUND_UPDATE_ATTRIBUTES_ID);
                    assert_eq!(entity_id, admitted_entity_id);
                    assert!(!attributes.is_empty());
                    saw_attributes = true;
                }
                ClientboundMultiplayer::GameRuleValues { values } => {
                    assert_eq!(id, CLIENTBOUND_GAME_RULE_VALUES_ID);
                    assert_eq!(values.len(), 59);
                    saw_gamerules = true;
                }
                ClientboundMultiplayer::ChunkBatchFinished { batch_size } => {
                    assert_eq!(id, CLIENTBOUND_CHUNK_BATCH_FINISHED_ID);
                    assert!(
                        payload.len() >= 2,
                        "batch_size >= 128 must be multi-byte VarInt"
                    );
                    assert_eq!(batch_size, 200);
                    saw_big_chunk_batch = true;
                }
                other => return Err(format!("unexpected initial packet: {other:?}")),
            }
        }
        assert!(saw_commands && saw_attributes && saw_gamerules && saw_big_chunk_batch);

        let suggest = ServerboundMultiplayer::CommandSuggestion {
            id: 42,
            command: "/gamemode cr".to_owned(),
        };
        let payload = encode_serverbound(&suggest).map_err(show)?;
        send_packet(&mut stream, suggest.id(), &payload)?;
        stream.flush().map_err(|e| e.to_string())?;

        let (resp_id, resp_payload) = recv_packet(&mut stream, &mut rx)?;
        assert_eq!(resp_id, CLIENTBOUND_COMMAND_SUGGESTIONS_ID);
        match decode_clientbound(resp_id, &resp_payload).map_err(show)? {
            ClientboundMultiplayer::CommandSuggestions {
                id, suggestions, ..
            } => {
                assert_eq!(id, 42);
                assert!(suggestions.iter().any(|s| s.text == "creative"));
            }
            other => return Err(format!("expected CommandSuggestions, got {other:?}")),
        }
        Ok(())
    });

    let (mut server_stream, _) = listener.accept().map_err(|e| e.to_string())?;
    server_stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .map_err(|e| e.to_string())?;

    let initial_pkts = vec![
        build_commands_packet(2),
        ClientboundMultiplayer::UpdateAttributes {
            entity_id: admitted_entity_id,
            attributes: coord
                .runtime()
                .compute_player_attributes(uuid)
                .map_err(show)?,
        },
        ClientboundMultiplayer::GameRuleValues {
            values: coord.runtime().all_gamerule_pairs(),
        },
        ClientboundMultiplayer::ChunkBatchFinished { batch_size: 200 },
    ];
    for pkt in &initial_pkts {
        let payload = encode_clientbound(pkt).map_err(show)?;
        send_packet(&mut server_stream, pkt.id(), &payload)?;
    }
    server_stream.flush().map_err(|e| e.to_string())?;

    let mut rx = Vec::new();
    let (id, payload) = recv_packet(&mut server_stream, &mut rx)?;
    match decode_serverbound(id, &payload).map_err(show)? {
        ServerboundMultiplayer::CommandSuggestion { id, command } => {
            let rule_pairs = coord.runtime().all_gamerule_pairs();
            let rule_names: Vec<&str> = rule_pairs
                .iter()
                .map(|(k, _)| k.strip_prefix("minecraft:").unwrap_or(k.as_str()))
                .collect();
            let (start, length, suggestions) =
                suggest_command(&command, &["Alice"], &rule_names, 2);
            let resp = ClientboundMultiplayer::CommandSuggestions {
                id,
                start,
                length,
                suggestions,
            };
            let resp_payload = encode_clientbound(&resp).map_err(show)?;
            send_packet(&mut server_stream, resp.id(), &resp_payload)?;
            server_stream.flush().map_err(|e| e.to_string())?;
        }
        other => return Err(format!("expected CommandSuggestion, got {other:?}")),
    }

    client
        .join()
        .map_err(|_| "client thread panicked".to_owned())??;
    let _ = coord.shutdown();
    Ok(())
}

#[test]
fn end_to_end_commands_parse_and_execute_against_runtime() -> Result<(), String> {
    let (_save_dir, mut coord) = open_test_coordinator("commands-e2e")?;
    let u1 = [1_u8; 16];
    let p1_pos = coord
        .admit_player_with_username(u1, "Alice", None)
        .map_err(show)?
        .position;
    let dim = DimensionId::Overworld;

    // /gamemode
    match parse_command("/gamemode creative Alice").map_err(show)? {
        ParsedCommand::GameMode { mode, target } => {
            assert_eq!(mode, GameModeWire::Creative as u8);
            assert_eq!(target.as_deref(), Some("Alice"));
            if let Some(rp) = coord.runtime_mut().players.get_mut(&u1) {
                rp.creative = true;
                rp.allow_flight = true;
            }
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }

    // /give and /clear
    match parse_command("/give Alice diamond 5").map_err(show)? {
        ParsedCommand::Give {
            target,
            item,
            count,
        } => {
            assert_eq!(target, "Alice");
            let given = coord
                .runtime_mut()
                .give_player_item(u1, &item, count as u32)
                .map_err(show)?;
            assert_eq!(given, 5);
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }
    match parse_command("/clear Alice diamond 2").map_err(show)? {
        ParsedCommand::Clear {
            target,
            item,
            max_count,
        } => {
            assert_eq!(target.as_deref(), Some("Alice"));
            let cleared = coord
                .runtime_mut()
                .clear_player_items(u1, item.as_deref(), max_count.map(|c| c as u32))
                .map_err(show)?;
            assert_eq!(cleared, 2);
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }

    // /tp
    match parse_command("/tp ~2 80 ~-3").map_err(show)? {
        ParsedCommand::Teleport(TeleportSpec::Coords { x, y, z, .. }) => {
            let nx = x.resolve(p1_pos[0]);
            let ny = y.resolve(p1_pos[1]);
            let nz = z.resolve(p1_pos[2]);
            coord
                .set_player_position(u1, [nx, ny, nz], [0.0, 0.0])
                .map_err(show)?;
            assert!((coord.player(&u1).ok_or("missing p1")?.position[1] - 80.0).abs() < 1e-6);
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }

    // /time
    match parse_command("/time set noon").map_err(show)? {
        ParsedCommand::Time(TimeSubcommand::Set(v)) => {
            assert_eq!(v, 6000);
            let reply = coord.handle_command(u1, "time set 6000").map_err(show)?;
            assert!(reply.contains("6000"));
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }
    assert!(matches!(
        parse_command("/time query daytime").map_err(show)?,
        ParsedCommand::Time(TimeSubcommand::Query(TimeQueryKind::DayTime))
    ));

    // /weather
    match parse_command("/weather thunder 120").map_err(show)? {
        ParsedCommand::Weather {
            mode: WeatherMode::Thunder,
            duration_seconds: Some(120),
        } => {
            coord.runtime_mut().set_weather_state(true, true, 120 * 20);
            assert!(coord.runtime().weather.is_thundering());
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }

    // /gamerule
    match parse_command("/gamerule keep_inventory true").map_err(show)? {
        ParsedCommand::GameRule {
            rule,
            value: Some(val),
        } => {
            let set = coord
                .runtime_mut()
                .set_gamerule(&rule, &val)
                .map_err(show)?;
            assert_eq!(set, "true");
            assert!(coord.runtime().rule_bool("keep_inventory"));
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }

    // /effect
    match parse_command("/effect give Alice speed 15 1").map_err(show)? {
        ParsedCommand::Effect(EffectSubcommand::Give {
            effect,
            seconds,
            amplifier,
            ..
        }) => {
            coord
                .runtime_mut()
                .apply_status_effect_by_name(
                    u1,
                    &effect,
                    seconds.unwrap_or(30) as u32 * 20,
                    amplifier,
                    false,
                    true,
                )
                .map_err(show)?;
            assert!(
                coord
                    .runtime()
                    .players
                    .get(&u1)
                    .is_some_and(|rp| rp.effects.has(EffectId::SPEED))
            );
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }

    // /xp
    match parse_command("/xp add Alice 150 points").map_err(show)? {
        ParsedCommand::Experience {
            action: XpAction::Add,
            amount: 150,
            unit: XpUnit::Points,
            ..
        } => {
            let (_, total, _) = coord
                .runtime_mut()
                .set_or_add_xp(u1, 150, false, true)
                .map_err(show)?;
            assert!(total >= 150);
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }

    // /setblock & /fill
    match parse_command("/setblock 4 70 4 stone replace").map_err(show)? {
        ParsedCommand::SetBlock {
            x,
            y,
            z,
            block,
            mode: SetBlockMode::Replace,
        } => {
            let bp = BlockPos {
                x: x.value as i32,
                y: y.value as i32,
                z: z.value as i32,
            };
            coord
                .runtime_mut()
                .set_block_by_name(dim, bp, &block)
                .map_err(show)?;
            let stone_vs = blocks::block_from_name("stone").and_then(blocks::default_state);
            assert_eq!(coord.runtime().get_block(dim, bp).ok(), stone_vs);
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }
    match parse_command("/fill 0 70 0 1 70 1 oak_planks replace").map_err(show)? {
        ParsedCommand::Fill {
            x1,
            y1,
            z1,
            x2,
            y2,
            z2,
            block,
            mode: FillMode::Replace,
        } => {
            let count = coord
                .runtime_mut()
                .fill_blocks_by_name(
                    dim,
                    BlockPos {
                        x: x1.value as i32,
                        y: y1.value as i32,
                        z: z1.value as i32,
                    },
                    BlockPos {
                        x: x2.value as i32,
                        y: y2.value as i32,
                        z: z2.value as i32,
                    },
                    &block,
                )
                .map_err(show)?;
            assert_eq!(count, 4);
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }

    // /difficulty, /seed, /say, /kill
    match parse_command("/difficulty hard").map_err(show)? {
        ParsedCommand::Difficulty { level: Some(3) } => {
            assert_eq!(coord.runtime_mut().set_difficulty(3).map_err(show)?, 3);
            assert_eq!(
                DifficultyWire::from_i32(3).map_err(show)?,
                DifficultyWire::Hard
            );
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }
    assert!(matches!(
        parse_command("/seed").map_err(show)?,
        ParsedCommand::Seed
    ));
    assert!(matches!(
        parse_command("/say hello world").map_err(show)?,
        ParsedCommand::Say { message } if message == "hello world"
    ));
    match parse_command("/kill Alice").map_err(show)? {
        ParsedCommand::Kill { target } => {
            assert_eq!(target.as_deref(), Some("Alice"));
            let rt_eid = coord
                .runtime()
                .players
                .get(&u1)
                .ok_or("missing Alice runtime")?
                .entity_id;
            assert!(
                coord
                    .runtime_mut()
                    .kill_player_or_entity(dim, rt_eid)
                    .map_err(show)?
            );
            assert_eq!(
                coord.runtime().players.get(&u1).map(|rp| rp.health),
                Some(0.0)
            );
        }
        other => return Err(format!("unexpected parse: {other:?}")),
    }

    let _ = coord.shutdown();
    Ok(())
}

#[test]
fn movement_rubber_band_book_bundle_cooldown_and_combat_kill_parity() -> Result<(), String> {
    let (_save_dir, mut coord) = open_test_coordinator("parity-mechanics")?;
    let u1 = [1_u8; 16];
    let p1_entity_id = coord
        .admit_player_with_username(u1, "Bob", None)
        .map_err(show)?
        .entity_id;
    let rt = coord.runtime_mut();

    // Movement rubber-band after ClientLoaded
    assert!(rt.set_client_loaded(u1));
    let safe_pos = rt.players.get(&u1).ok_or("missing Bob")?.position;
    let bad = rt.validate_and_apply_player_move(
        u1,
        [safe_pos[0] + 60.0, safe_pos[1], safe_pos[2]],
        0.0,
        0.0,
        true,
        None,
        None,
    );
    assert!(!bad.accepted);
    assert!(bad.rubber_band.is_some());

    // EditBook (writable_book -> written_book)
    let writable = items::item_from_name("writable_book").ok_or("missing writable_book")?;
    let written = items::item_from_name("written_book").ok_or("missing written_book")?;
    if let Some(rp) = rt.players.get_mut(&u1) {
        rp.slots[0] = Some(RuntimeItemStack::new(writable, 1));
    }
    assert!(
        rt.edit_writable_book(
            u1,
            0,
            vec!["Page 1".to_owned()],
            Some("Ironleaf Chronicle".to_owned()),
            true,
        )
        .map_err(show)?
    );
    assert_eq!(
        rt.players
            .get(&u1)
            .and_then(|rp| rp.slots[0].as_ref())
            .map(|s| s.item),
        Some(written)
    );

    // BundleItemSelected
    let bundle = items::item_from_name("bundle").ok_or("missing bundle")?;
    let stick = items::item_from_name("stick").ok_or("missing stick")?;
    if let Some(rp) = rt.players.get_mut(&u1) {
        let mut bstack = RuntimeItemStack::new(bundle, 1);
        bstack.with_bundle_items(&[RuntimeItemStack::new(stick, 2)]);
        rp.slots[1] = Some(bstack);
    }
    assert!(rt.select_bundle_item(u1, 0, 37, 0).map_err(show)?);
    assert_eq!(rt.selected_bundle_item(u1, 37), 0);

    // Cooldown emission & packet roundtrip
    let pearl = items::item_from_name("ender_pearl").ok_or("missing ender_pearl")?;
    let cd_ticks = rt.trigger_default_item_cooldown(u1, pearl).map_err(show)?;
    assert_eq!(cd_ticks, 20);
    let notes = rt.drain_cooldown_notifications();
    assert_eq!(notes.len(), 1);
    let cd_pkt = ClientboundMultiplayer::Cooldown {
        cooldown_group: notes[0].cooldown_group.clone(),
        duration: notes[0].duration_ticks,
    };
    assert_eq!(cd_pkt.id(), CLIENTBOUND_COOLDOWN_ID);
    let cd_bytes = encode_clientbound(&cd_pkt).map_err(show)?;
    assert_eq!(
        decode_clientbound(cd_pkt.id(), &cd_bytes).map_err(show)?,
        cd_pkt
    );

    // PlayerCombatKill wire roundtrip + ClientCommand gamerules & LockDifficulty wire roundtrips
    let kill_pkt = ClientboundMultiplayer::PlayerCombatKill {
        player_id: p1_entity_id,
        message: NbtTextComponent::Plain("Bob fell from a high place".to_owned()),
    };
    assert_eq!(kill_pkt.id(), CLIENTBOUND_PLAYER_COMBAT_KILL_ID);
    let kill_bytes = encode_clientbound(&kill_pkt).map_err(show)?;
    assert_eq!(
        decode_clientbound(kill_pkt.id(), &kill_bytes).map_err(show)?,
        kill_pkt
    );

    let req_rules =
        ServerboundMultiplayer::ClientCommand(ClientCommandAction::RequestGameruleValues);
    let req_bytes = encode_serverbound(&req_rules).map_err(show)?;
    assert_eq!(
        decode_serverbound(req_rules.id(), &req_bytes).map_err(show)?,
        req_rules
    );

    let start_fly = ServerboundMultiplayer::PlayerCommand {
        entity_id: p1_entity_id,
        action: PlayerCommandAction::StartFallFlying,
        data: 0,
    };
    let fly_bytes = encode_serverbound(&start_fly).map_err(show)?;
    assert_eq!(
        decode_serverbound(start_fly.id(), &fly_bytes).map_err(show)?,
        start_fly
    );

    let pos_pkt = ClientboundMultiplayer::PlayerPosition {
        id: 7,
        change: PositionMoveRotationWire {
            position: safe_pos,
            delta_movement: [0.0; 3],
            y_rot: 0.0,
            x_rot: 0.0,
        },
        relatives: 0,
    };
    let pos_bytes = encode_clientbound(&pos_pkt).map_err(show)?;
    assert_eq!(
        decode_clientbound(pos_pkt.id(), &pos_bytes).map_err(show)?,
        pos_pkt
    );

    // Container state mismatch resync flag
    let _ = rt.click_container(u1, 0, 36, 0, ContainerClickMode::Pickup, false);
    let res = rt
        .click_container_with_state(u1, 0, 999, 36, 0, ContainerClickMode::Pickup, false)
        .map_err(show)?;
    assert!(res.needs_resync);

    let _ = coord.shutdown();
    Ok(())
}
