//! Real TCP socket VarInt frame codec roundtrip integration test driving
//! `ServerboundMultiplayer -> MultiplayerWorldCoordinator / WorldRuntime -> ClientboundMultiplayer -> ILRG v3 reload`.
#![forbid(unsafe_code)]

use ironleaf_integration::world_runtime::{RuntimeEvent, RuntimeItemStack};
use ironleaf_java::{
    gameplay_inventory::VanillaItemStack,
    multiplayer_packets::{
        ChatVisibilityWire, ClientboundMultiplayer, CommandArgumentParserWire,
        CommandNodeEntryWire, CommandNodeStubWire, ContainerClickMode, GameModeWire, Hand,
        HumanoidArm, MerchantItemCost, MerchantOfferWire, NbtTextComponent, ParticleStatusWire,
        PlayerCommandAction, PlayerInputFlags, RespawnInfo, ServerboundMultiplayer,
        SignTextSlotWire, UntrustedSlotStackWire, decode_clientbound, decode_serverbound,
        encode_clientbound, encode_serverbound,
    },
};
use ironleaf_model::{
    BlockPos, DimensionId as VanillaDimensionId, VanillaBlockState, blocks, items,
};
use ironleaf_playtest_host::{
    multiplayer_host::MultiplayerWorldCoordinator,
    railway_config::{RailwayConfig, RailwayWorldMode},
    yard_policy::YardPolicy,
};
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::{
    entities::{
        EntityKindState, EntityTypeId, VillagerOffer, VillagerState,
        villager_trades::{VillagerBiomeType, VillagerProfession},
    },
    fluids::CardinalDirection,
    mob_behaviors::RiderVehicleInput,
    portals::DATA_KEPT_ALL,
    vanilla_recipes::RECIPE_INDEX,
};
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
            "ironleaf-live-tcp-{label}-{}-{}",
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

fn send_compressed_packet(stream: &mut TcpStream, id: i32, payload: &[u8]) -> Result<(), String> {
    let frame =
        encode_compressed(id, payload, COMPRESSION_THRESHOLD, frame_limits()).map_err(show)?;
    stream.write_all(&frame).map_err(|e| e.to_string())
}

fn read_one_compressed_frame(
    stream: &mut TcpStream,
    buf: &mut Vec<u8>,
) -> Result<(i32, Vec<u8>), String> {
    let limits = frame_limits();
    let mut tmp = [0u8; 4096];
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
            return Err("unexpected TCP EOF while reading compressed frame".to_owned());
        }
        buf.extend_from_slice(&tmp[..n]);
    }
}

#[test]
fn real_tcp_socket_roundtrip_handlers_and_ilrg_v3_reload() -> Result<(), String> {
    let save_dir = TempSaveDir::new("roundtrip")?;
    let u1_str = "01010101-0101-0101-0101-010101010101";
    let cfg = RailwayConfig::new(u1_str)
        .map_err(show)?
        .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
        .with_region_save_dir(Some(save_dir.0.clone()));

    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;

    let stick_recipe_id = RECIPE_INDEX
        .iter()
        .position(|r| r.name == "stick")
        .ok_or("missing stick recipe")? as i32;
    let emerald = items::item_from_name("emerald").ok_or("missing emerald")?;
    let bread = items::item_from_name("bread").ok_or("missing bread")?;
    let oak_planks = items::item_from_name("oak_planks").ok_or("missing oak_planks")?;
    let stone = items::item_from_name("stone").ok_or("missing stone")?;
    let iron_sword = items::item_from_name("iron_sword").ok_or("missing iron_sword")?;
    let diamond_sword = items::item_from_name("diamond_sword").ok_or("missing diamond_sword")?;
    let lapis = items::item_from_name("lapis_lazuli").ok_or("missing lapis_lazuli")?;

    let run_client = move || -> Result<(), String> {
        let mut stream = TcpStream::connect(addr).map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .map_err(|e| e.to_string())?;

        // Send a representative batch of ServerboundMultiplayer packets over real TCP VarInt frames.
        let outbound_packets: Vec<ServerboundMultiplayer> = vec![
            ServerboundMultiplayer::PlayerCommand {
                entity_id: 1_000_001,
                action: PlayerCommandAction::StartSprinting,
                data: 0,
            },
            ServerboundMultiplayer::PlayerInput(PlayerInputFlags {
                forward: true,
                backward: false,
                left: false,
                right: false,
                jump: true,
                shift: true,
                sprint: true,
            }),
            ServerboundMultiplayer::PaddleBoat {
                left: true,
                right: false,
            },
            ServerboundMultiplayer::MoveVehicle {
                position: [10.0, 65.0, 8.0],
                y_rot: 90.0,
                x_rot: 0.0,
                on_ground: true,
            },
            ServerboundMultiplayer::PlaceRecipe {
                container_id: 0,
                recipe_display_id: stick_recipe_id,
                use_max_items: false,
            },
            ServerboundMultiplayer::ContainerClick {
                container_id: 0,
                state_id: 1,
                slot_num: 0,
                button_num: 0,
                mode: ContainerClickMode::QuickMove,
                changed_slots: Vec::new(),
                carried: None,
            },
            ServerboundMultiplayer::ContainerButtonClick {
                container_id: 1,
                button_id: 2,
            },
            ServerboundMultiplayer::RenameItem {
                name: "SocketBlade".to_owned(),
            },
            ServerboundMultiplayer::SelectTrade { slot: 0 },
            ServerboundMultiplayer::Interact {
                entity_id: 1,
                hand: Hand::Main,
                location: [0.0; 3],
                using_secondary_action: false,
            },
        ];

        for pkt in &outbound_packets {
            let payload = encode_serverbound(pkt).map_err(show)?;
            send_compressed_packet(&mut stream, pkt.id(), &payload)?;
        }
        stream.flush().map_err(|e| e.to_string())?;

        // Read and decode all ClientboundMultiplayer responses echoed back by the server.
        let mut rx = Vec::new();
        let mut saw_merchant = false;
        let mut saw_weather = false;
        let mut saw_end_respawn = false;
        for _ in 0..3 {
            let (id, payload) = read_one_compressed_frame(&mut stream, &mut rx)?;
            match decode_clientbound(id, &payload).map_err(show)? {
                ClientboundMultiplayer::MerchantOffers { offers, .. } if offers.len() == 1 => {
                    saw_merchant = true;
                }
                ClientboundMultiplayer::GameEvent { event_id: 1, .. } => {
                    saw_weather = true;
                }
                ClientboundMultiplayer::Respawn(ref r)
                    if r.dimension_key == "minecraft:the_end" =>
                {
                    saw_end_respawn = true;
                }
                other => return Err(format!("unexpected clientbound response: {other:?}")),
            }
        }
        assert!(saw_merchant && saw_weather && saw_end_respawn);
        Ok(())
    };

    {
        let mut coord = MultiplayerWorldCoordinator::open_with_radii(
            &cfg,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            4,
        )
        .map_err(show)?;
        let uuid = [1_u8; 16];
        coord
            .admit_player_with_username(uuid, "Alice", None)
            .map_err(show)?;

        // Seed inventory, boat, villager, enchanting table, and anvil in WorldRuntime.
        {
            let rt = coord.runtime_mut();
            if let Some(p) = rt.players.get_mut(&uuid) {
                p.xp_level = 30;
                p.slots[0] = Some(RuntimeItemStack::new(oak_planks, 4));
                p.slots[1] = Some(RuntimeItemStack::new(iron_sword, 1));
                p.slots[2] = Some(RuntimeItemStack::new(lapis, 3));
                p.slots[3] = Some(RuntimeItemStack::new(emerald, 2));
                p.slots[4] = Some(RuntimeItemStack::with_damage(diamond_sword, 1, 77));
            }
            let boat_id = rt
                .spawn_mob(
                    VanillaDimensionId::Overworld,
                    EntityTypeId::OAK_BOAT,
                    [8.5, 65.0, 8.5],
                )
                .map_err(show)?;
            let _ = rt.interact_with_entity(uuid, boat_id, None).map_err(show)?;
            // Initialize player_menus entry for container_id == 0 before TCP PlaceRecipe arrives.
            let _ = rt.click_container(uuid, 0, 36, 0, ContainerClickMode::Pickup, false);
            let _ = rt.click_container(uuid, 0, 36, 0, ContainerClickMode::Pickup, false);
        }

        // Start the socket deadline after world generation and fixture setup.
        let client = std::thread::spawn(run_client);
        let (mut server_stream, _) = listener.accept().map_err(|e| e.to_string())?;
        server_stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .map_err(|e| e.to_string())?;

        let mut rx = Vec::new();
        for _ in 0..10 {
            let (id, payload) = read_one_compressed_frame(&mut server_stream, &mut rx)?;
            let pkt = decode_serverbound(id, &payload).map_err(show)?;
            let rt = coord.runtime_mut();
            match pkt {
                ServerboundMultiplayer::PlayerCommand {
                    action: PlayerCommandAction::StartSprinting,
                    ..
                } => {
                    if let Some(p) = rt.players.get_mut(&uuid) {
                        p.sprinting = true;
                    }
                }
                ServerboundMultiplayer::PlayerInput(flags) => {
                    if let Some(p) = rt.players.get_mut(&uuid) {
                        p.crouching = flags.shift;
                        p.sprinting = flags.sprint;
                    }
                    let _ = rt.step_player_mount_or_boat(
                        uuid,
                        RiderVehicleInput {
                            forward: flags.forward,
                            backward: flags.backward,
                            left: flags.left,
                            right: flags.right,
                            jump: flags.jump,
                            jump_charge: 100,
                        },
                        None,
                        None,
                    );
                }
                ServerboundMultiplayer::PaddleBoat { left, right } => {
                    assert!(rt.step_player_mount_or_boat(
                        uuid,
                        RiderVehicleInput::default(),
                        Some(left),
                        Some(right),
                    ));
                }
                ServerboundMultiplayer::MoveVehicle { position, .. } => {
                    rt.update_player_movement(uuid, position, 90.0, 0.0, true, None, None);
                }
                ServerboundMultiplayer::PlaceRecipe {
                    container_id,
                    recipe_display_id,
                    use_max_items,
                } => {
                    let res = rt
                        .place_recipe_in_open_grid(
                            uuid,
                            container_id as u8,
                            recipe_display_id as usize,
                            use_max_items,
                        )
                        .map_err(show)?;
                    assert!(res.accepted);
                }
                ServerboundMultiplayer::ContainerClick {
                    container_id,
                    slot_num,
                    button_num,
                    mode,
                    ..
                } => {
                    let res = rt
                        .click_container(
                            uuid,
                            container_id as u8,
                            slot_num,
                            button_num,
                            mode,
                            false,
                        )
                        .map_err(show)?;
                    assert!(res.accepted);
                }
                ServerboundMultiplayer::ContainerButtonClick { button_id, .. } => {
                    let enc_pos = BlockPos { x: 9, y: 65, z: 8 };
                    let enc_vs = blocks::block_from_name("enchanting_table")
                        .and_then(blocks::default_state)
                        .ok_or("missing enchanting_table")?;
                    rt.set_block(VanillaDimensionId::Overworld, enc_pos, enc_vs)
                        .map_err(show)?;
                    let opened = rt
                        .open_block_container(uuid, enc_pos)
                        .map_err(show)?
                        .ok_or("expected enchanting table")?;
                    let _ = rt
                        .click_container(
                            uuid,
                            opened.container_id,
                            2 + 27 + 1,
                            0,
                            ContainerClickMode::QuickMove,
                            false,
                        )
                        .map_err(show)?;
                    let _ = rt
                        .click_container(
                            uuid,
                            opened.container_id,
                            2 + 27 + 2,
                            0,
                            ContainerClickMode::QuickMove,
                            false,
                        )
                        .map_err(show)?;
                    let btn = rt
                        .click_container_button(uuid, opened.container_id, button_id)
                        .map_err(show)?;
                    assert!(btn.accepted);
                    let _ = rt.close_container(uuid);
                }
                ServerboundMultiplayer::RenameItem { name } => {
                    let anv_pos = BlockPos { x: 10, y: 65, z: 8 };
                    let stone_vs = blocks::block_from_name("stone")
                        .and_then(blocks::default_state)
                        .ok_or("missing stone")?;
                    let anv_vs = blocks::block_from_name("anvil")
                        .and_then(blocks::default_state)
                        .ok_or("missing anvil")?;
                    rt.set_block(
                        VanillaDimensionId::Overworld,
                        BlockPos { x: 10, y: 64, z: 8 },
                        stone_vs,
                    )
                    .map_err(show)?;
                    rt.set_block(VanillaDimensionId::Overworld, anv_pos, anv_vs)
                        .map_err(show)?;
                    let opened = rt
                        .open_block_container(uuid, anv_pos)
                        .map_err(show)?
                        .ok_or("expected anvil")?;
                    let _ = rt
                        .click_container(
                            uuid,
                            opened.container_id,
                            3 + 27 + 1,
                            0,
                            ContainerClickMode::QuickMove,
                            false,
                        )
                        .map_err(show)?;
                    let ren = rt.rename_open_anvil_item(uuid, &name).map_err(show)?;
                    assert!(ren.accepted);
                    let _ = rt.close_container(uuid);
                }
                ServerboundMultiplayer::SelectTrade { slot } => {
                    let vid = rt
                        .spawn_mob(
                            VanillaDimensionId::Overworld,
                            EntityTypeId::VILLAGER,
                            [9.0, 65.0, 9.0],
                        )
                        .map_err(show)?;
                    if let Some(ent) = rt
                        .dim_runtime_mut(VanillaDimensionId::Overworld)
                        .entities
                        .get_mut(vid)
                        && let EntityKindState::Mob(ref mut brain) = ent.kind
                    {
                        let mut vs = VillagerState::new(
                            VillagerBiomeType::Plains,
                            VillagerProfession::Farmer,
                        );
                        vs.offers.push(VillagerOffer {
                            trade_index: 0,
                            base_cost_a_item: emerald,
                            base_cost_a_count: 1,
                            cost_b_item: None,
                            cost_b_count: 0,
                            result_item: bread,
                            result_count: 4,
                            uses: 0,
                            max_uses: 16,
                            xp: 2,
                            special_price_diff: 0,
                            price_multiplier: 0.05,
                            demand: 0,
                            enchantment_id: None,
                            enchantment_level: 0,
                            potion_id: None,
                            exploration_decoration: None,
                        });
                        brain.villager = Some(Box::new(vs));
                    }
                    assert!(rt.interact_with_entity(uuid, vid, None).map_err(show)?);
                    let trade = rt.select_merchant_trade(uuid, slot).map_err(show)?;
                    assert!(trade.accepted);
                    let _ = rt.close_container(uuid);
                }
                ServerboundMultiplayer::Interact { .. } => {
                    // Exercise Stonecutter + BlastFurnace + Weather + Bed skip + EndDragonFight,
                    // then emit ClientboundMultiplayer frames over the real TCP socket.
                    let sc_pos = BlockPos { x: 11, y: 65, z: 8 };
                    let sc_vs = blocks::block_from_name("stonecutter")
                        .and_then(blocks::default_state)
                        .ok_or("missing stonecutter")?;
                    rt.set_block(VanillaDimensionId::Overworld, sc_pos, sc_vs)
                        .map_err(show)?;
                    if let Some(p) = rt.players.get_mut(&uuid) {
                        p.slots[5] = Some(RuntimeItemStack::new(stone, 1));
                    }
                    let sc = rt
                        .open_block_container(uuid, sc_pos)
                        .map_err(show)?
                        .ok_or("expected stonecutter")?;
                    let _ = rt
                        .click_container(
                            uuid,
                            sc.container_id,
                            2 + 27 + 5,
                            0,
                            ContainerClickMode::QuickMove,
                            false,
                        )
                        .map_err(show)?;
                    assert!(
                        rt.click_container_button(uuid, sc.container_id, 0)
                            .map_err(show)?
                            .accepted
                    );
                    let _ = rt.close_container(uuid);

                    // WeatherChanged + Bed night-skip + End travel + EndDragonFight.
                    rt.weather.set_rain(600);
                    rt.weather.rain_level = 0.35;
                    rt.step_tick().map_err(show)?;
                    let weather_ev = rt
                        .drain_events()
                        .into_iter()
                        .any(|ev| matches!(ev, RuntimeEvent::WeatherChanged { raining: true, .. }));
                    assert!(weather_ev);

                    rt.weather.set_clear(600);
                    rt.day_time = 14_000;
                    let bed_pos = BlockPos { x: 8, y: 65, z: 10 };
                    let bed_vs = blocks::block_from_name("red_bed")
                        .and_then(blocks::default_state)
                        .and_then(|s| blocks::with_property(s, "facing", "north"))
                        .and_then(|s| blocks::with_property(s, "occupied", "false"))
                        .and_then(|s| blocks::with_property(s, "part", "foot"))
                        .ok_or("missing red_bed")?;
                    for bp in [
                        bed_pos,
                        BlockPos {
                            x: bed_pos.x,
                            y: bed_pos.y,
                            z: bed_pos.z - 1,
                        },
                    ] {
                        rt.set_block(VanillaDimensionId::Overworld, bp, VanillaBlockState::AIR)
                            .map_err(show)?;
                    }
                    rt.set_block(VanillaDimensionId::Overworld, bed_pos, bed_vs)
                        .map_err(show)?;
                    assert!(
                        rt.interact_block_with_face(uuid, bed_pos, None, CardinalDirection::North)
                            .map_err(show)?
                    );
                    coord.sync_day_time_from_runtime();
                    coord.step_tick(&[]).map_err(show)?;
                    assert!(coord.day_time() < 100);
                    coord.step_tick(&[]).map_err(show)?;
                    assert!(coord.day_time() < 100);

                    let rt2 = coord.runtime_mut();
                    rt2.travel_player_dimension(uuid, VanillaDimensionId::End, [0.0, 65.0, 0.0])
                        .map_err(show)?;
                    assert_eq!(
                        rt2.players.get(&uuid).map(|p| p.dimension),
                        Some(VanillaDimensionId::End)
                    );
                    rt2.dragon_fight.dragon_killed = true;
                    rt2.dragon_fight.previously_killed = true;
                    rt2.dragon_fight.gateways = vec![0, 3];
                    coord.sync_day_time_from_runtime();
                }
                other => return Err(format!("unexpected serverbound packet: {other:?}")),
            }
        }

        let mer_cb = ClientboundMultiplayer::MerchantOffers {
            container_id: 1,
            offers: vec![MerchantOfferWire {
                base_cost_a: MerchantItemCost {
                    item_id: emerald.0 as i32,
                    count: 1,
                    components: Vec::new(),
                },
                result: VanillaItemStack {
                    count: 4,
                    item_id: bread.0 as i32,
                    added_components: Vec::new(),
                    removed_components: Vec::new(),
                },
                cost_b: None,
                out_of_stock: false,
                uses: 0,
                max_uses: 16,
                xp: 2,
                special_price_diff: 0,
                price_multiplier: 0.05,
                demand: 0,
            }],
            villager_level: 1,
            villager_xp: 0,
            show_progress: true,
            can_restock: true,
        };
        let weather_cb = ClientboundMultiplayer::GameEvent {
            event_id: 1,
            param: 0.0,
        };
        let respawn_cb = ClientboundMultiplayer::Respawn(RespawnInfo {
            dimension_type: 2,
            dimension_key: "minecraft:the_end".to_owned(),
            seed: 0,
            game_type: 0,
            previous_game_type: None,
            is_debug: false,
            is_flat: false,
            last_death_location: None,
            portal_cooldown: 300,
            sea_level: 0,
            data_to_keep: DATA_KEPT_ALL,
        });
        for cb in [&mer_cb, &weather_cb, &respawn_cb] {
            let payload = encode_clientbound(cb).map_err(show)?;
            send_compressed_packet(&mut server_stream, cb.id(), &payload)?;
        }
        server_stream.flush().map_err(|e| e.to_string())?;
        drop(server_stream);

        client
            .join()
            .map_err(|_| "client thread panicked".to_owned())??;

        coord.flush_persistence().map_err(show)?;
        coord.shutdown().map_err(show)?;
    }

    // Reload from ILRG v3 and verify damaged sword + EndDragonFight + End dimension survive.
    let mut reloaded = MultiplayerWorldCoordinator::open_with_radii(
        &cfg,
        SessionPolicy::Alpha30,
        YardPolicy::Material64,
        1,
        0,
        4,
    )
    .map_err(show)?;
    assert!(reloaded.runtime().players.is_empty());
    let saved = reloaded
        .loaded_checkpoint()
        .and_then(|cp| cp.players.iter().find(|p| p.player_uuid == [1; 16]))
        .ok_or("missing offline player")?;
    assert_eq!(saved.dimension_key, VanillaDimensionId::End.as_str());
    let tool = saved.slots[4].as_ref().ok_or("missing saved tool")?;
    assert_eq!(tool.item, diamond_sword.0);
    assert_eq!(tool.wear.as_ref().map(|w| w.damage), Some(77));
    reloaded
        .admit_player_with_username([1; 16], "Alice", None)
        .map_err(show)?;
    assert_eq!(
        reloaded
            .runtime()
            .players
            .get(&[1; 16])
            .and_then(|p| p.slots[4].as_ref())
            .map(|s| (s.item, s.damage)),
        Some((diamond_sword, 77))
    );
    assert!(reloaded.runtime().dragon_fight.dragon_killed);
    assert!(reloaded.runtime().dragon_fight.previously_killed);
    assert_eq!(reloaded.runtime().dragon_fight.gateways, vec![0, 3]);
    assert_eq!(
        reloaded
            .runtime()
            .players
            .get(&[1; 16])
            .map(|p| p.dimension),
        Some(VanillaDimensionId::End)
    );
    reloaded.shutdown().map_err(show)?;
    Ok(())
}

#[test]
fn live_tcp_phase2_protocol_roundtrip() -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(show)?;
    let addr = listener.local_addr().map_err(show)?;

    let server = std::thread::spawn(move || -> Result<(), String> {
        let (mut stream, _) = listener.accept().map_err(show)?;
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(show)?;

        // Decode 7 new Phase 2 Serverbound packets from the TCP stream.
        let mut srv_buf = Vec::new();
        let mut received = Vec::new();
        for _ in 0..7 {
            let (id, payload) = read_one_compressed_frame(&mut stream, &mut srv_buf)?;
            received.push(decode_serverbound(id, &payload).map_err(show)?);
        }
        assert!(matches!(
            received[0],
            ServerboundMultiplayer::AcceptTeleportation { id: 7, .. }
        ));
        assert!(matches!(
            received[1],
            ServerboundMultiplayer::PingRequest { time: 42_000 }
        ));
        assert!(matches!(
            received[2],
            ServerboundMultiplayer::ClientInformation {
                view_distance: 8,
                main_hand: HumanoidArm::Left,
                ..
            }
        ));
        assert!(matches!(
            received[3],
            ServerboundMultiplayer::PickItemFromBlock {
                pos: [1, 65, 2],
                include_data: false
            }
        ));
        assert!(matches!(
            received[4],
            ServerboundMultiplayer::ChangeGameMode {
                mode: GameModeWire::Creative
            }
        ));
        assert!(matches!(
            received[5],
            ServerboundMultiplayer::SetCreativeModeSlot { slot: 36, .. }
        ));
        assert!(matches!(
            received[6],
            ServerboundMultiplayer::SignUpdate {
                slot: SignTextSlotWire::Front,
                ..
            }
        ));

        // Send corresponding Clientbound Phase 2 packets back over TCP.
        let commands = ClientboundMultiplayer::Commands {
            entries: vec![
                CommandNodeEntryWire {
                    flags: 0,
                    children: vec![1],
                    redirect: None,
                    stub: CommandNodeStubWire::Root,
                },
                CommandNodeEntryWire {
                    flags: 1 | 0x04,
                    children: vec![],
                    redirect: None,
                    stub: CommandNodeStubWire::Literal {
                        name: "list".to_owned(),
                    },
                },
                CommandNodeEntryWire {
                    flags: 2 | 0x04,
                    children: vec![],
                    redirect: None,
                    stub: CommandNodeStubWire::Argument {
                        name: "msg".to_owned(),
                        parser: CommandArgumentParserWire::String { mode: 2 },
                        suggestion_id: None,
                    },
                },
            ],
            root_index: 0,
        };
        let pong = ClientboundMultiplayer::PongResponse { time: 42_000 };
        let batch_finish = ClientboundMultiplayer::ChunkBatchFinished { batch_size: 200 };
        let cooldown = ClientboundMultiplayer::Cooldown {
            cooldown_group: "minecraft:ender_pearl".to_owned(),
            duration: 20,
        };
        let disconnect = ClientboundMultiplayer::Disconnect {
            reason: NbtTextComponent::Plain("Clean phase2 disconnect".to_owned()),
        };

        for cb in [&commands, &pong, &batch_finish, &cooldown, &disconnect] {
            let payload = encode_clientbound(cb).map_err(show)?;
            send_compressed_packet(&mut stream, cb.id(), &payload)?;
        }
        stream.flush().map_err(show)?;
        Ok(())
    });

    let mut client = TcpStream::connect(addr).map_err(show)?;
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(show)?;
    let stone_item = items::item_from_name("stone").ok_or("missing stone")?;
    let sb_pkts = [
        ServerboundMultiplayer::AcceptTeleportation {
            id: 7,
            x: 0.5,
            y: 65.0,
            z: 0.5,
            y_rot: 0.0,
            x_rot: 0.0,
        },
        ServerboundMultiplayer::PingRequest { time: 42_000 },
        ServerboundMultiplayer::ClientInformation {
            language: "en_us".to_owned(),
            view_distance: 8,
            chat_visibility: ChatVisibilityWire::Full,
            chat_colors: true,
            model_customisation: 0x7f,
            main_hand: HumanoidArm::Left,
            text_filtering: false,
            allows_listing: true,
            particle_status: ParticleStatusWire::All,
        },
        ServerboundMultiplayer::PickItemFromBlock {
            pos: [1, 65, 2],
            include_data: false,
        },
        ServerboundMultiplayer::ChangeGameMode {
            mode: GameModeWire::Creative,
        },
        ServerboundMultiplayer::SetCreativeModeSlot {
            slot: 36,
            item: Some(UntrustedSlotStackWire {
                item_id: stone_item.0 as i32,
                count: 64,
                added_components: Vec::new(),
                removed_components: Vec::new(),
            }),
        },
        ServerboundMultiplayer::SignUpdate {
            pos: [1, 65, 3],
            lines: [
                "L1".to_owned(),
                "L2".to_owned(),
                "L3".to_owned(),
                "L4".to_owned(),
            ],
            slot: SignTextSlotWire::Front,
        },
    ];
    for sb in &sb_pkts {
        let payload = encode_serverbound(sb).map_err(show)?;
        send_compressed_packet(&mut client, sb.id(), &payload)?;
    }
    client.flush().map_err(show)?;

    let mut cli_buf = Vec::new();
    let mut cb_out = Vec::new();
    for _ in 0..5 {
        let (id, payload) = read_one_compressed_frame(&mut client, &mut cli_buf)?;
        cb_out.push(decode_clientbound(id, &payload).map_err(show)?);
    }
    assert!(matches!(
        cb_out[0],
        ClientboundMultiplayer::Commands { root_index: 0, .. }
    ));
    assert_eq!(
        cb_out[1],
        ClientboundMultiplayer::PongResponse { time: 42_000 }
    );
    assert_eq!(
        cb_out[2],
        ClientboundMultiplayer::ChunkBatchFinished { batch_size: 200 }
    );
    assert_eq!(
        cb_out[3],
        ClientboundMultiplayer::Cooldown {
            cooldown_group: "minecraft:ender_pearl".to_owned(),
            duration: 20,
        }
    );
    assert!(matches!(
        cb_out[4],
        ClientboundMultiplayer::Disconnect { .. }
    ));

    server
        .join()
        .map_err(|_| "server thread panicked".to_owned())??;
    Ok(())
}
