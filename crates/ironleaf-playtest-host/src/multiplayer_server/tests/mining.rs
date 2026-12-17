use super::*;

mod fixtures;
mod phase1;
mod phase2;
mod phase3;
mod phase4;
mod phase5;
mod phase7;

const PLAYER: [u8; 16] = [1; 16];
const DIM: VanillaDimensionId = VanillaDimensionId::Overworld;
const TARGET: BlockPos = BlockPos { x: 7, y: 135, z: 8 };
const LIMITS: GameplayLimits = GameplayLimits {
    maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
};

fn send(world: &mut MultiplayerWorld, eid: i32, packet: ServerboundGameplay) -> Result<(), String> {
    let data = gameplay::encode_serverbound(&packet, LIMITS).map_err(|e| format!("{e:?}"))?;
    world.handle_client_packet(eid, packet.id(), data.as_bytes());
    Ok(())
}

fn dig(
    world: &mut MultiplayerWorld,
    eid: i32,
    action: u8,
    face: u8,
    sequence: i32,
) -> Result<(), String> {
    send(
        world,
        eid,
        ServerboundGameplay::Action(PlayerAction {
            action,
            packed_position: packed_position::pack(TARGET.x, TARGET.y, TARGET.z)
                .map_err(|e| format!("{e:?}"))?,
            face,
            sequence,
        }),
    )
}

fn prepare(
    world: &mut MultiplayerWorld,
    eid: i32,
    state: VanillaBlockState,
    tool: Option<&str>,
) -> Result<(), String> {
    let rt = world.coordinator.runtime_mut();
    rt.set_block(DIM, TARGET, state)
        .map_err(|e| format!("{e:?}"))?;
    let player = rt.players.get_mut(&PLAYER).ok_or("player")?;
    player.slots[3] = match tool {
        Some(name) => Some(RuntimeItemStack::new(
            vanilla_items::item_from_name(name).ok_or("tool")?,
            1,
        )),
        None => None,
    };
    world.flush_runtime_events_for_player(PLAYER);
    send(world, eid, ServerboundGameplay::SelectedSlot(3))?;
    set_grounded(world, eid, true)?;
    world
        .players
        .get_mut(&eid)
        .ok_or("session")?
        .outbound
        .clear();
    Ok(())
}

fn set_grounded(world: &mut MultiplayerWorld, eid: i32, grounded: bool) -> Result<(), String> {
    send(
        world,
        eid,
        ServerboundGameplay::Move(Movement {
            position: None,
            rotation: None,
            flags: u8::from(grounded),
        }),
    )
}

fn block(name: &str) -> Result<VanillaBlockState, String> {
    vanilla_blocks::default_state_by_name(name).ok_or_else(|| format!("unknown block {name}"))
}

fn ticks(world: &mut MultiplayerWorld, count: u32) -> Result<(), String> {
    for _ in 0..count {
        world.step_world_tick()?;
    }
    Ok(())
}

fn drops(world: &MultiplayerWorld, name: &str) -> u32 {
    world
        .coordinator
        .runtime()
        .overworld
        .entities
        .entities()
        .iter()
        .filter_map(|entity| {
            if let EntityKindState::Item(item) = &entity.kind
                && vanilla_items::item_name(item.item) == Some(name)
            {
                return Some(u32::from(item.count));
            }
            None
        })
        .sum()
}

#[test]
fn survival_digs_send_air_before_the_stop_ack_and_drop_once() -> Result<(), String> {
    use ClientboundGameplay::{Acknowledgement as Ack, BlockUpdate};
    let (mut world, eid) = flat_mob_arena()?;
    let packed_position =
        packed_position::pack(TARGET.x, TARGET.y, TARGET.z).map_err(|e| format!("{e:?}"))?;
    let log = vanilla_blocks::with_property(block("oak_log")?, "axis", "x").ok_or("log axis")?;
    let mut seq = 1;
    for (state, tool, duration, drop) in [
        (block("stone")?, Some("wooden_pickaxe"), 23, "cobblestone"),
        (block("dirt")?, None, 15, "dirt"),
        (log, None, 60, "oak_log"),
        (block("jungle_log")?, None, 60, "jungle_log"),
    ] {
        prepare(&mut world, eid, state, tool)?;
        dig(&mut world, eid, 0, 4, seq)?;
        assert_eq!(
            world.players[&eid].mining.map(|m| m.required_ticks),
            Some(duration)
        );
        ticks(&mut world, duration / 2)?;
        dig(&mut world, eid, 1, 1, seq + 1)?; // Change face while holding mine.
        ticks(&mut world, duration - duration / 2)?;
        dig(&mut world, eid, 3, 1, seq + 2)?;

        let frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("session")?.outbound)?;
        let replies: Vec<_> = frames.iter().filter_map(|(id, bytes)| {
            gameplay::decode_clientbound(*id, bytes, LIMITS).ok()
        }).filter(|msg| !matches!(msg, BlockUpdate { packed_position: pos, .. } if *pos != packed_position)).collect();
        assert_eq!(
            replies,
            [
                Ack(seq),
                Ack(seq + 1),
                BlockUpdate {
                    packed_position,
                    state_id: 0
                },
                Ack(seq + 2),
            ]
        );
        assert_eq!(
            world.current_block_at_in_dim(DIM, TARGET),
            Some(VanillaBlockState::AIR)
        );
        assert!(world.players[&eid].mining.is_none());
        // A repeated stop must not charge a second point of wear or duplicate loot.
        dig(&mut world, eid, 3, 1, seq + 3)?;
        assert_eq!(drops(&world, drop), 1, "{drop}");
        if tool.is_some() {
            assert_eq!(
                world.coordinator.runtime().players[&PLAYER]
                    .held_item()
                    .ok_or("pick")?
                    .damage,
                1
            );
        }
        seq += 4;
    }
    world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[test]
fn landing_and_surfacing_restore_normal_mining_speed() -> Result<(), String> {
    let (mut world, eid) = flat_mob_arena()?;
    let head = BlockPos { x: 4, y: 136, z: 8 };
    for underwater in [false, true] {
        prepare(&mut world, eid, block("dirt")?, None)?;
        if underwater {
            world
                .coordinator
                .runtime_mut()
                .set_block(DIM, head, block("water")?)
                .map_err(|e| format!("{e:?}"))?;
        } else {
            set_grounded(&mut world, eid, false)?;
        }
        dig(&mut world, eid, 0, 4, 1)?;
        assert_eq!(
            world.players[&eid].mining.map(|m| m.required_ticks),
            Some(75)
        );
        ticks(&mut world, 3)?;
        if underwater {
            world
                .coordinator
                .runtime_mut()
                .set_block(DIM, head, VanillaBlockState::AIR)
                .map_err(|e| format!("{e:?}"))?;
        } else {
            set_grounded(&mut world, eid, true)?;
        }
        ticks(&mut world, 15)?;
        assert_eq!(
            world.players[&eid].mining.map(|m| m.required_ticks),
            Some(15)
        );
        dig(&mut world, eid, 3, 4, 2)?;
        assert_eq!(
            world.current_block_at_in_dim(DIM, TARGET),
            Some(VanillaBlockState::AIR)
        );
    }
    world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[test]
fn rejected_digs_preserve_the_target_tool_and_loot() -> Result<(), String> {
    let (mut world, eid) = flat_mob_arena()?;
    let stone = block("stone")?;
    prepare(&mut world, eid, stone, Some("wooden_pickaxe"))?;

    // Stopping early, then trying to finish an aborted dig much later.
    dig(&mut world, eid, 0, 4, 1)?;
    dig(&mut world, eid, 3, 4, 2)?;
    assert_eq!(world.current_block_at_in_dim(DIM, TARGET), Some(stone));
    dig(&mut world, eid, 0, 4, 3)?;
    dig(&mut world, eid, 2, 4, 4)?;
    world.world_tick += 60;
    dig(&mut world, eid, 3, 4, 5)?;
    assert_eq!(world.current_block_at_in_dim(DIM, TARGET), Some(stone));

    // Another player replaces dirt with stone before the stop arrives.
    prepare(&mut world, eid, block("dirt")?, Some("wooden_pickaxe"))?;
    dig(&mut world, eid, 0, 4, 6)?;
    world.world_tick += 15;
    world
        .coordinator
        .runtime_mut()
        .set_block(DIM, TARGET, stone)
        .map_err(|e| format!("{e:?}"))?;
    dig(&mut world, eid, 3, 4, 7)?;
    assert_eq!(world.current_block_at_in_dim(DIM, TARGET), Some(stone));
    assert_eq!(
        world.coordinator.runtime().players[&PLAYER]
            .held_item()
            .ok_or("pick")?
            .damage,
        0
    );
    assert_eq!(drops(&world, "cobblestone"), 0);

    let rt = world.coordinator.runtime();
    for name in [
        "air",
        "bedrock",
        "barrier",
        "bubble_column",
        "water",
        "lava",
    ] {
        assert!(!rt.permits_break_at(PLAYER, TARGET, block(name)?));
    }
    for name in ["water", "lava"] {
        let flowing = vanilla_blocks::with_property(block(name)?, "level", "3").ok_or("level")?;
        assert!(!rt.permits_break_at(PLAYER, TARGET, flowing));
    }
    let stairs = vanilla_blocks::with_waterlogged(block("oak_stairs")?, true).ok_or("stairs")?;
    assert!(rt.permits_break_at(PLAYER, TARGET, stairs));
    world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
    Ok(())
}
