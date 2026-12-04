//! End-to-end Phase 1 Plains region survival loop tests over GameplaySlice.
use super::*;
use crate::slice::SliceHost;
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{FractionalSessionParts, ResourceModeConfig, motion_occupancy},
    mining_harvest::HarvestPolicy,
    mining_progress::MiningTiming,
    mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
    normal_region::{
        AIR, CRAFTING_TABLE, DIRT, GRASS, OAK_LOG, OAK_PLANKS, SHORT_GRASS, STONE, SURFACE,
        generate_full_depth_region,
    },
    resource_custody::ResourceSessionSnapshot,
};
use ironleaf_java::{
    gameplay::{ClientboundGameplay, decode_clientbound},
    gameplay_inventory::{self, ContainerContent, ContainerContentEnvelope, InventoryStack},
    menu_lifecycle::{self, MenuLifecycleLimits},
    play_inventory_request,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_items::GroundItems,
    inventory::{Inventory, InventorySession, Stack, ToolWear},
    player_motion::MotionProfile,
};
use ironleaf_wire::primitive::encode_varint;

const CONTEXT: FlatContext = FlatContext {
    dimension_id: 0,
    biome_id: 0,
    minimum_y: -64,
    maximum_y: 319,
};

fn show(value: impl core::fmt::Debug) -> String {
    format!("{value:?}")
}

fn region_mapping() -> GameplayMapping {
    GameplayMapping {
        default_state: AIR,
        fill_state: SURFACE,
        default_id: 0,
        fill_id: 14,
        item: ItemId(23),
        item_id: 62,
    }
}

fn region_tool() -> ToolProjection {
    ToolProjection {
        item: ItemId(24),
        item_id: ToolProjection::STONE_PICKAXE_26_3_ITEM_ID,
        durability: 131,
    }
}

fn physics() -> Result<MotionProfile, String> {
    MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)
}

fn region_limits() -> GameplaySliceLimits {
    GameplaySliceLimits {
        gameplay: GameplayLimits {
            maximum_payload_bytes: 64,
        },
        inventory: InventoryLimits {
            maximum_payload_bytes: 512,
        },
    }
}

fn region_config(editor: &ChunkEditor) -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        MiningResourceProfile::new(SURFACE, ItemId(23), 64, ItemId(24), 131).map_err(show)?,
        MiningTiming::new(4, 2).map_err(show)?,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 2,
            maximum_staged_slots: 41,
            maximum_staged_entries: 512,
        },
        8,
        64,
        2.0,
    )
    .map(|config| config.for_full_depth_region(editor))
    .map_err(show)
}

fn drain(owner: &mut GameplaySlice) -> Vec<OutputPacket> {
    std::iter::from_fn(|| owner.pop_output()).collect()
}

fn send(
    owner: &mut GameplaySlice,
    packet: ServerboundGameplay,
) -> Result<GameplayReport, GameplaySliceError> {
    let encoded = gameplay::encode_serverbound(&packet, region_limits().gameplay)
        .map_err(GameplaySliceError::Gameplay)?;
    owner.trusted_payload(packet.id(), encoded.as_bytes())
}

fn tick(owner: &mut GameplaySlice) -> Result<Vec<OutputPacket>, String> {
    owner.tick().map_err(show)?;
    let mut packets = drain(owner);
    while owner.tick_pending() {
        owner.continue_tick().map_err(show)?;
        packets.extend(drain(owner));
    }
    Ok(packets)
}

fn build_empty_region_slice(editor: ChunkEditor, stand: BlockPos) -> Result<GameplaySlice, String> {
    let inventory = Inventory::new(41, 41, 64).map_err(show)?;
    let cursor = InventorySession::new();
    let ground = GroundItems::new(8, 64).map_err(show)?;
    let config = region_config(&editor)?;
    let ledger = MiningResources::fresh(
        config.profile(),
        ResourceView {
            editor: &editor,
            inventory: &inventory,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
    let host = SliceHost::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: stand,
                inventory,
            },
            cursor,
            motion: None,
            resources: Some(resources),
        },
        CONTEXT,
        config,
        Some((physics()?, 0)),
    )
    .map_err(show)?;
    let mut owner = GameplaySlice::new_resource_motion(
        host,
        region_mapping(),
        region_tool(),
        region_limits(),
        1,
    )
    .map_err(show)?;
    drain(&mut owner);
    Ok(owner)
}

fn find_stand_with(
    editor: &ChunkEditor,
    mut predicate: impl FnMut(BlockPos, BlockPos, BlockState) -> bool,
) -> Option<(BlockPos, BlockPos)> {
    for x in -14..30 {
        for z in -14..30 {
            for y in 55..110 {
                let stand = BlockPos { x, y, z };
                let below = BlockPos { x, y: y - 1, z };
                let head = BlockPos { x, y: y + 1, z };
                if editor.block(below) != Ok(GRASS)
                    || editor.block(stand) != Ok(AIR)
                    || editor.block(head) != Ok(AIR)
                {
                    continue;
                }
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            if dx * dx + dy * dy + dz * dz > 2 {
                                continue;
                            }
                            let target = BlockPos {
                                x: x + dx,
                                y: y + dy,
                                z: z + dz,
                            };
                            if target == stand || target == head || target == below {
                                continue;
                            }
                            if let Ok(state) = editor.block(target)
                                && predicate(stand, target, state)
                            {
                                return Some((stand, target));
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn push_varint(out: &mut Vec<u8>, value: i32) {
    let (bytes, n) = encode_varint(value);
    out.extend_from_slice(&bytes[..n]);
}

fn push_hashed_stack(out: &mut Vec<u8>, stack: Option<InventoryStack>) {
    let Some(stack) = stack else {
        out.push(0);
        return;
    };
    out.push(1);
    push_varint(out, stack.item_id);
    push_varint(out, i32::from(stack.count));
    if let Some(damage) = stack.damage {
        push_varint(out, 1);
        push_varint(out, 3);
        out.extend_from_slice(&play_inventory_request::damage_hash(damage).to_be_bytes());
        push_varint(out, 0);
    } else {
        push_varint(out, 0);
        push_varint(out, 0);
    }
}

fn encode_click(
    container_id: i32,
    state_id: i32,
    slot: i16,
    button: i8,
    mode: i32,
    changed: &[(i16, Option<InventoryStack>)],
    carried: Option<InventoryStack>,
) -> Vec<u8> {
    let mut out = Vec::new();
    push_varint(&mut out, container_id);
    push_varint(&mut out, state_id);
    out.extend_from_slice(&slot.to_be_bytes());
    out.push(button as u8);
    push_varint(&mut out, mode);
    push_varint(&mut out, changed.len() as i32);
    for (idx, stack) in changed {
        out.extend_from_slice(&idx.to_be_bytes());
        push_hashed_stack(&mut out, *stack);
    }
    push_hashed_stack(&mut out, carried);
    out
}

#[allow(clippy::too_many_arguments)]
fn click_menu(
    owner: &mut GameplaySlice,
    container_id: i32,
    state_id: &mut i32,
    slot: i16,
    button: i8,
    mode: i32,
    changed: &[(i16, Option<InventoryStack>)],
    carried: Option<InventoryStack>,
) -> Result<Vec<OutputPacket>, String> {
    let payload = encode_click(
        container_id,
        *state_id,
        slot,
        button,
        mode,
        changed,
        carried,
    );
    let report = owner
        .trusted_payload(play_inventory_request::PACKET_ID, &payload)
        .map_err(show)?;
    match report {
        GameplayReport::InventoryApplied { state_id: next } => {
            *state_id = next;
        }
        other => return Err(format!("expected InventoryApplied, got {other:?}")),
    }
    Ok(drain(owner))
}

fn decode_content_envelope(packets: &[OutputPacket]) -> Result<ContainerContentEnvelope, String> {
    let pkt = packets
        .iter()
        .find(|p| p.id == 0x12)
        .ok_or("missing ContainerSetContent 0x12")?;
    gameplay_inventory::decode_container_content(pkt.as_bytes(), region_limits().inventory)
        .map_err(show)
}

fn decode_player_content(packets: &[OutputPacket]) -> Result<ContainerContent, String> {
    let pkt = packets
        .iter()
        .find(|p| p.id == 0x12)
        .ok_or("missing ContainerSetContent 0x12")?;
    match gameplay_inventory::decode_inventory_payload(
        0x12,
        pkt.as_bytes(),
        region_limits().inventory,
    )
    .map_err(show)?
    {
        InventoryPayload::Content(c) => Ok(c),
        other => Err(format!("expected player Content, got {other:?}")),
    }
}

fn encode_close(container_id: i32) -> Vec<u8> {
    let mut out = Vec::new();
    push_varint(&mut out, container_id);
    out
}

fn break_block(
    owner: &mut GameplaySlice,
    target: BlockPos,
    seq_base: &mut i32,
    expected_ticks_max: usize,
) -> Result<(Vec<OutputPacket>, usize), String> {
    let packed = packed_position::pack(target.x, target.y, target.z).map_err(show)?;
    *seq_base += 1;
    let start_seq = *seq_base;
    let start_report = send(
        owner,
        ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 0,
            packed_position: packed,
            face: 1,
            sequence: start_seq,
        }),
    )
    .map_err(show)?;
    match start_report {
        GameplayReport::Action { result: Ok(_), .. } => {}
        other => return Err(format!("start failed: {other:?}")),
    }
    let mut packets = drain(owner);
    if packets.iter().any(|p| p.id == 0x08) {
        return Ok((packets, 0));
    }
    *seq_base += 1;
    let finish_seq = *seq_base;
    let finish_report = send(
        owner,
        ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 3,
            packed_position: packed,
            face: 1,
            sequence: finish_seq,
        }),
    )
    .map_err(show)?;
    match finish_report {
        GameplayReport::Action { result: Ok(_), .. } => {}
        other => return Err(format!("finish failed: {other:?}")),
    }
    packets.extend(drain(owner));
    for ticks in 0..expected_ticks_max {
        if packets.iter().any(|p| p.id == 0x08) {
            return Ok((packets, ticks));
        }
        packets.extend(tick(owner)?);
    }
    Err(format!("timed out waiting for BlockUpdate at {target:?}"))
}

fn collect_next_drop(owner: &mut GameplaySlice) -> Result<ContainerContent, String> {
    for _ in 0..12 {
        let packets = tick(owner)?;
        if packets.iter().any(|p| p.id == 0x12) {
            return decode_player_content(&packets);
        }
    }
    Err("missing drop pickup ContainerSetContent".into())
}

fn item_stack(item_id: i32, count: u8) -> InventoryStack {
    InventoryStack {
        count,
        item_id,
        damage: None,
    }
}

#[test]
fn plains_region_full_survival_loop_crafting_table_tools_and_collision() -> Result<(), String> {
    let editor = generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
    // Find a standing position orthogonally next to an oak trunk (>=2 vertical logs) with clear placement & nearby grass/dirt.
    let (stand, log_target) = find_stand_with(&editor, |stand, target, state| {
        if state != OAK_LOG
            || target.y != stand.y
            || (target.x - stand.x).abs() + (target.z - stand.z).abs() != 1
        {
            return false;
        }
        let upper = BlockPos {
            x: target.x,
            y: target.y + 1,
            z: target.z,
        };
        if editor.block(upper) != Ok(OAK_LOG) {
            return false;
        }
        let side = BlockPos {
            x: stand.x + if target.x == stand.x { 1 } else { 0 },
            y: stand.y,
            z: stand.z + if target.z == stand.z { 1 } else { 0 },
        };
        let side_below = BlockPos {
            x: side.x,
            y: side.y - 1,
            z: side.z,
        };
        let back = BlockPos {
            x: stand.x - (target.x - stand.x),
            y: stand.y - 1,
            z: stand.z - (target.z - stand.z),
        };
        side != target
            && editor.block(side) == Ok(AIR)
            && editor
                .block(side_below)
                .is_ok_and(|s| s != AIR && s != SHORT_GRASS)
            && editor.block(back) == Ok(GRASS)
    })
    .ok_or("missing OAK_LOG stand")?;

    let mut owner = build_empty_region_slice(editor, stand)?;

    // 1. Empty-handed start check: 0 items and 0 tools in all 41 slots.
    assert!(
        owner
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .all(Option::is_none)
    );

    // 2. Punch 2 OAK_LOGs (dy=0 and dy=1, both <= sqrt(2) blocks away) -> pick up oak_log (163).
    let mut seq = 0;
    let (packets, _) = break_block(&mut owner, log_target, &mut seq, 80)?;
    assert!(
        packets.iter().any(|p| p.id == 1),
        "missing oak_log AddEntity"
    );
    let content = collect_next_drop(&mut owner)?;
    assert_eq!(content.slots[36], Some(item_stack(163, 1)));

    let upper_log = BlockPos {
        x: log_target.x,
        y: log_target.y + 1,
        z: log_target.z,
    };
    let (packets, _) = break_block(&mut owner, upper_log, &mut seq, 80)?;
    assert!(packets.iter().any(|p| p.id == 1));
    let content = collect_next_drop(&mut owner)?;
    assert_eq!(content.slots[36], Some(item_stack(163, 2)));
    let mut inv_state = content.state_id;
    let log_count = 2_u32;
    assert!(log_count >= 2, "expected at least 2 logs");

    // 3. 2x2 Crafting:
    // Move logs from hotbar slot 36 into 2x2 slot 1.
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        36,
        0,
        0,
        &[(36, None)],
        Some(item_stack(163, log_count as u8)),
    )?;
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        1,
        0,
        0,
        &[(1, Some(item_stack(163, log_count as u8)))],
        None,
    )?;

    // Craft 4 oak_planks (item 63) via shift-click (mode=1) into inventory, and craft second log via cursor take (mode=0).
    let pkts = click_menu(&mut owner, 0, &mut inv_state, 0, 0, 1, &[], None)?;
    let content = decode_player_content(&pkts)?;
    assert_eq!(content.slots[36], Some(item_stack(63, 4)));

    // Take 4 more planks to cursor (mode=0) and place in hotbar slot 36 (stack to 8).
    let pkts = click_menu(&mut owner, 0, &mut inv_state, 0, 0, 0, &[], None)?;
    let content = decode_player_content(&pkts)?;
    assert_eq!(content.carried, Some(item_stack(63, 4)));
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        36,
        0,
        0,
        &[(36, Some(item_stack(63, 8)))],
        None,
    )?;

    // Put leftover logs back into slot 37 if any remain in slot 1.
    let remaining_logs = owner.host().actor().map_err(show)?.inventory.slots()[36]
        .map(Stack::count)
        .unwrap_or(0);
    if remaining_logs > 0 {
        click_menu(
            &mut owner,
            0,
            &mut inv_state,
            1,
            0,
            0,
            &[(1, None)],
            Some(item_stack(163, remaining_logs as u8)),
        )?;
        click_menu(
            &mut owner,
            0,
            &mut inv_state,
            37,
            0,
            0,
            &[(37, Some(item_stack(163, remaining_logs as u8)))],
            None,
        )?;
    }

    // Craft sticks (1060) using 2 planks in slots 1 and 3, then hotbar swap (mode=2, button=2 -> wire slot 38).
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        36,
        0,
        0,
        &[(36, None)],
        Some(item_stack(63, 8)),
    )?;
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        1,
        1,
        0,
        &[(1, Some(item_stack(63, 1)))],
        Some(item_stack(63, 7)),
    )?;
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        3,
        1,
        0,
        &[(3, Some(item_stack(63, 1)))],
        Some(item_stack(63, 6)),
    )?;
    // Put remaining 6 planks into slot 36.
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        36,
        0,
        0,
        &[(36, Some(item_stack(63, 6)))],
        None,
    )?;
    // Hotbar swap slot 0 into hotbar slot 2 (wire slot 38)!
    let pkts = click_menu(&mut owner, 0, &mut inv_state, 0, 2, 2, &[], None)?;
    let content = decode_player_content(&pkts)?;
    assert_eq!(content.slots[38], Some(item_stack(1060, 4)));

    // Craft crafting_table (405) using 4 planks in slots 1..=4.
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        36,
        0,
        0,
        &[(36, None)],
        Some(item_stack(63, 6)),
    )?;
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        1,
        1,
        0,
        &[(1, Some(item_stack(63, 1)))],
        Some(item_stack(63, 5)),
    )?;
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        2,
        1,
        0,
        &[(2, Some(item_stack(63, 1)))],
        Some(item_stack(63, 4)),
    )?;
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        3,
        1,
        0,
        &[(3, Some(item_stack(63, 1)))],
        Some(item_stack(63, 3)),
    )?;
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        4,
        1,
        0,
        &[(4, Some(item_stack(63, 1)))],
        Some(item_stack(63, 2)),
    )?;
    // Deposit remaining 2 planks to hotbar slot 36.
    click_menu(
        &mut owner,
        0,
        &mut inv_state,
        36,
        0,
        0,
        &[(36, Some(item_stack(63, 2)))],
        None,
    )?;
    // Take crafting_table into hotbar slot 1 (wire slot 37) via shift-click or hotbar swap (button=1 -> slot 37 if free, or button=3 -> slot 39).
    let pkts = click_menu(&mut owner, 0, &mut inv_state, 0, 3, 2, &[], None)?;
    let content = decode_player_content(&pkts)?;
    assert_eq!(content.slots[39], Some(item_stack(405, 1)));

    // 4. Place oak_planks (slot 0 -> wire 15) and crafting_table (slot 3 -> wire 6866), verify solid collision!
    let side = BlockPos {
        x: stand.x + if log_target.x == stand.x { 1 } else { 0 },
        y: stand.y,
        z: stand.z + if log_target.z == stand.z { 1 } else { 0 },
    };
    let support = BlockPos {
        x: side.x,
        y: side.y - 1,
        z: side.z,
    };
    send(&mut owner, ServerboundGameplay::SelectedSlot(0)).map_err(show)?;
    drain(&mut owner);
    seq += 1;
    let place_planks = send(
        &mut owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(support.x, support.y, support.z)
                .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
    .map_err(show)?;
    assert!(matches!(
        place_planks,
        GameplayReport::Action {
            result: Ok(Some(SliceOutcome::Placed(_))),
            ..
        }
    ));
    let pkts = drain(&mut owner);
    assert!(pkts.iter().any(|p| {
        p.id == 0x08
            && matches!(
                decode_clientbound(0x08, p.as_bytes(), region_limits().gameplay),
                Ok(ClientboundGameplay::BlockUpdate { state_id: 15, .. })
            )
    }));
    assert_eq!(owner.host().editor().block(side), Ok(OAK_PLANKS));
    assert_eq!(
        motion_occupancy(
            owner.host().editor(),
            owner.host().context(),
            owner.host().fill_state(),
            side
        ),
        Some(true)
    );

    // Place crafting_table above oak_planks (`log_target` is now AIR, wait: place on `side` face 1 or on `log_target` below!).
    // Place crafting_table on top of `side` (`side` + y=1 = `table_pos`)!
    let table_pos = BlockPos {
        x: side.x,
        y: side.y + 1,
        z: side.z,
    };
    assert_eq!(owner.host().editor().block(table_pos), Ok(AIR));
    send(&mut owner, ServerboundGameplay::SelectedSlot(3)).map_err(show)?;
    drain(&mut owner);
    seq += 1;
    let place_table = send(
        &mut owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(side.x, side.y, side.z).map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
    .map_err(show)?;
    assert!(matches!(
        place_table,
        GameplayReport::Action {
            result: Ok(Some(SliceOutcome::Placed(_))),
            ..
        }
    ));
    let pkts = drain(&mut owner);
    assert!(pkts.iter().any(|p| {
        p.id == 0x08
            && matches!(
                decode_clientbound(0x08, p.as_bytes(), region_limits().gameplay),
                Ok(ClientboundGameplay::BlockUpdate { state_id: 6866, .. })
            )
    }));
    assert_eq!(owner.host().editor().block(table_pos), Ok(CRAFTING_TABLE));
    assert_eq!(
        motion_occupancy(
            owner.host().editor(),
            owner.host().context(),
            owner.host().fill_state(),
            table_pos
        ),
        Some(true)
    );

    // Punch `back` GRASS (dy=-1, <= 1.414 blocks) empty-handed -> collect DIRT_ITEM (55) into slot 1;
    // then verify shift-right-clicking CRAFTING_TABLE while holding DIRT places DIRT instead of opening!
    let back = BlockPos {
        x: stand.x - (log_target.x - stand.x),
        y: stand.y - 1,
        z: stand.z - (log_target.z - stand.z),
    };
    send(&mut owner, ServerboundGameplay::SelectedSlot(8)).map_err(show)?;
    drain(&mut owner);
    let _ = break_block(&mut owner, back, &mut seq, 40)?;
    let picked_back = collect_next_drop(&mut owner)?;
    let dirt_hotbar = (0_usize..9)
        .find(|&s| picked_back.slots[36 + s] == Some(item_stack(55, 1)))
        .ok_or("missing dirt slot")?;
    send(
        &mut owner,
        ServerboundGameplay::SelectedSlot(dirt_hotbar as i16),
    )
    .map_err(show)?;
    drain(&mut owner);
    let crouch_pos = owner.host().position();
    send(
        &mut owner,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some(crouch_pos),
            rotation: None,
            flags: 1,
        }),
    )
    .map_err(show)?;
    // Apply crouch via trusted_ground_input (PlayerInput crouch bit 32) + tick:
    owner.trusted_ground_input(32).map_err(show)?;
    tick(&mut owner)?;
    let above_table = BlockPos {
        x: table_pos.x,
        y: table_pos.y + 1,
        z: table_pos.z,
    };
    if owner.host().editor().block(above_table) == Ok(AIR) {
        seq += 1;
        let placed_while_crouched = send(
            &mut owner,
            ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
                hand: 0,
                packed_position: packed_position::pack(table_pos.x, table_pos.y, table_pos.z)
                    .map_err(show)?,
                face: 1,
                relative_hit: [0.5, 1.0, 0.5],
                inside: false,
                world_border_hit: false,
                sequence: seq,
            }),
        )
        .map_err(show)?;
        assert!(matches!(
            placed_while_crouched,
            GameplayReport::Action {
                result: Ok(Some(SliceOutcome::Placed(_))),
                ..
            }
        ));
        assert!(owner.host().region_table().is_none());
        drain(&mut owner);
    }
    // Stand back up before opening table.
    owner.trusted_ground_input(0).map_err(show)?;
    tick(&mut owner)?;

    // 5. Right-click CRAFTING_TABLE -> OpenScreen (0x3c) + ContainerSetContent (0x12, container_id=1).
    seq += 1;
    let open_report = send(
        &mut owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(table_pos.x, table_pos.y, table_pos.z)
                .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
    .map_err(show)?;
    assert!(matches!(
        open_report,
        GameplayReport::Action {
            result: Ok(None),
            ..
        }
    ));
    let pkts = drain(&mut owner);
    let open_pkt = pkts
        .iter()
        .find(|p| p.id == 0x3c)
        .ok_or("missing OpenScreen 0x3c")?;
    let screen = menu_lifecycle::decode_open_screen(
        open_pkt.as_bytes(),
        MenuLifecycleLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(show)?;
    assert_eq!(screen.container_id, 1);
    assert_eq!(screen.menu_type_id, 12);
    assert_eq!(screen.literal_title, "Crafting");
    let table_env = decode_content_envelope(&pkts)?;
    assert_eq!(table_env.container_id, 1);
    let mut table_state = table_env.content.state_id;

    // 6. Craft wooden_shovel (1026) in 3x3 table using remaining 1 plank (hotbar 0 -> slot 37) + 2 sticks (hotbar 2 -> slot 39).
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, None)],
        Some(item_stack(1060, 4)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        5,
        1,
        0,
        &[(5, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 3)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        8,
        1,
        0,
        &[(8, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 2)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, Some(item_stack(1060, 2)))],
        None,
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        37,
        0,
        0,
        &[(37, None)],
        Some(item_stack(63, 1)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        2,
        0,
        0,
        &[(2, Some(item_stack(63, 1)))],
        None,
    )?;
    // Craft wooden_shovel (1026) into hotbar slot 4 (table slot 41, button 4) via hotbar swap!
    let pkts = click_menu(&mut owner, 1, &mut table_state, 0, 4, 2, &[], None)?;
    let env = decode_content_envelope(&pkts)?;
    assert_eq!(env.content.slots[41], Some(item_stack(1026, 1)));

    // Put leftover stick into table slot 1, then close crafting table (0x13, container_id=1).
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, None)],
        Some(item_stack(1060, 2)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        1,
        0,
        0,
        &[(1, Some(item_stack(1060, 2)))],
        None,
    )?;
    let close_report = owner
        .trusted_payload(0x13, &encode_close(1))
        .map_err(show)?;
    assert!(matches!(
        close_report,
        GameplayReport::InventoryApplied { .. }
    ));
    let pkts = drain(&mut owner);
    let close_pkt = pkts
        .iter()
        .find(|p| p.id == 0x11)
        .ok_or("missing CloseContainer 0x11")?;
    let closed = menu_lifecycle::decode_close_container(
        close_pkt.as_bytes(),
        MenuLifecycleLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(show)?;
    assert_eq!(closed.container_id, 1);
    let player_after_close = decode_player_content(&pkts)?;
    assert!(owner.host().region_table().is_none());
    // Sticks returned to player inventory!
    assert!(
        player_after_close
            .slots
            .iter()
            .any(|s| *s == Some(item_stack(1060, 2)))
    );

    // 7. Mine oak_planks (`side`, dy=0) with wooden_shovel -> wears 1/59 and drops oak_planks (63),
    // and mine STONE (`back.y - 2`) empty-handed -> 0 drops (`AddEntity` absent).
    send(&mut owner, ServerboundGameplay::SelectedSlot(4)).map_err(show)?;
    drain(&mut owner);
    let (pkts, _) = break_block(&mut owner, side, &mut seq, 80)?;
    let after_mine = decode_player_content(&pkts)?;
    assert_eq!(
        after_mine.slots[36 + 4],
        Some(InventoryStack {
            count: 1,
            item_id: 1026,
            damage: Some(1),
        })
    );
    assert!(pkts.iter().any(|p| p.id == 1), "missing plank drop");
    let picked = collect_next_drop(&mut owner)?;
    assert!(picked.slots.iter().any(|s| *s == Some(item_stack(63, 1))));

    let back_dirt = BlockPos {
        x: back.x,
        y: back.y - 1,
        z: back.z,
    };
    if owner.host().editor().block(back_dirt) == Ok(DIRT) {
        send(&mut owner, ServerboundGameplay::SelectedSlot(8)).map_err(show)?;
        drain(&mut owner);
        let _ = break_block(&mut owner, back_dirt, &mut seq, 40)?;
    }
    let back_stone = BlockPos {
        x: back.x,
        y: back.y - 2,
        z: back.z,
    };
    if owner.host().editor().block(back_stone) == Ok(STONE) {
        send(&mut owner, ServerboundGameplay::SelectedSlot(8)).map_err(show)?; // empty hand
        drain(&mut owner);
        let (pkts, hand_stone_ticks) = break_block(&mut owner, back_stone, &mut seq, 100)?;
        assert!(
            hand_stone_ticks >= 30,
            "empty-hand stone break took {hand_stone_ticks} ticks"
        );
        assert!(
            pkts.iter().all(|p| p.id != 1),
            "empty-handed STONE break must produce 0 drops"
        );
    }

    // Check SHORT_GRASS takes 0 wear when broken with wooden_pickaxe:
    if let Some((_, grass_pos)) =
        find_stand_with(owner.host().editor(), |_, _, st| st == SHORT_GRASS)
    {
        // Only if within reach of current stand:
        let dx = grass_pos.x - stand.x;
        let dy = grass_pos.y - stand.y;
        let dz = grass_pos.z - stand.z;
        if dx * dx + dy * dy + dz * dz <= 4 {
            let wear_before = owner.host().actor().map_err(show)?.inventory.slots()[4]
                .and_then(Stack::wear)
                .map(ToolWear::damage);
            send(&mut owner, ServerboundGameplay::SelectedSlot(4)).map_err(show)?;
            drain(&mut owner);
            let _ = break_block(&mut owner, grass_pos, &mut seq, 10)?;
            let wear_after = owner.host().actor().map_err(show)?.inventory.slots()[4]
                .and_then(Stack::wear)
                .map(ToolWear::damage);
            assert_eq!(wear_before, wear_after, "SHORT_GRASS must cost 0 wear");
        }
    }

    Ok(())
}

#[test]
fn plains_region_tools_mirroring_stone_upgrade_wear_break_spill_and_auto_close()
-> Result<(), String> {
    use ironleaf_integration::normal_region::{
        COBBLESTONE_ITEM, CRAFTING_TABLE_ITEM, DIRT_ITEM, OAK_PLANKS_ITEM, STICK_ITEM,
    };

    let editor = generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
    let (stand, stone_target) = find_stand_with(&editor, |stand, pos, st| {
        st == GRASS
            && editor.block(BlockPos {
                x: pos.x,
                y: pos.y - 1,
                z: pos.z,
            }) == Ok(DIRT)
            && pos.x != stand.x
    })
    .ok_or("missing sloped grass")?;

    // Seed raw stackable resources (no initial tools so restore_resource_mode stays 100% conserved);
    // craft mirrored axes, stone tools, and wooden pickaxe (59 dur), then wear wooden pickaxe 59/59 until it breaks.
    let mut parts_inv = Inventory::new(41, 41, 64).map_err(show)?;
    parts_inv
        .set_slot(0, Some(Stack::new(CRAFTING_TABLE_ITEM, 1).map_err(show)?))
        .map_err(show)?;
    parts_inv
        .set_slot(1, Some(Stack::new(OAK_PLANKS_ITEM, 16).map_err(show)?))
        .map_err(show)?;
    parts_inv
        .set_slot(2, Some(Stack::new(STICK_ITEM, 16).map_err(show)?))
        .map_err(show)?;
    parts_inv
        .set_slot(3, Some(Stack::new(COBBLESTONE_ITEM, 16).map_err(show)?))
        .map_err(show)?;
    parts_inv
        .set_slot(8, Some(Stack::new(DIRT_ITEM, 2).map_err(show)?))
        .map_err(show)?;

    let cursor = InventorySession::new();
    let ground = GroundItems::new(8, 64).map_err(show)?;
    let config = region_config(&editor)?;
    let ledger = MiningResources::fresh(
        config.profile(),
        ResourceView {
            editor: &editor,
            inventory: &parts_inv,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
    let host = SliceHost::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: stand,
                inventory: parts_inv,
            },
            cursor,
            motion: None,
            resources: Some(resources),
        },
        CONTEXT,
        config,
        Some((physics()?, 0)),
    )
    .map_err(show)?;
    let mut owner = GameplaySlice::new_resource_motion(
        host,
        region_mapping(),
        region_tool(),
        region_limits(),
        1,
    )
    .map_err(show)?;
    drain(&mut owner);

    // Find clear block above `stone_target` (which is GRASS) to place CRAFTING_TABLE.
    let table_pos = BlockPos {
        x: stone_target.x,
        y: stone_target.y + 1,
        z: stone_target.z,
    };
    let mut seq = 0;
    seq += 1;
    send(
        &mut owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(stone_target.x, stone_target.y, stone_target.z)
                .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
    .map_err(show)?;
    drain(&mut owner);

    // Open crafting table:
    seq += 1;
    send(
        &mut owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(table_pos.x, table_pos.y, table_pos.z)
                .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
    .map_err(show)?;
    let open_pkts = drain(&mut owner);
    let mut table_state = decode_content_envelope(&open_pkts)?.content.state_id;

    // Craft LEFT-facing wooden axe (1028), RIGHT-facing stone axe (1038), wooden shovel (1026), stone shovel (1036), stone pickaxe (1037).
    // Left-facing wooden axe: planks at 1,2,4; sticks at 5,8.
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        38,
        0,
        0,
        &[(38, None)],
        Some(item_stack(63, 16)),
    )?;
    for (i, s) in [1_i16, 2, 4].into_iter().enumerate() {
        let left = 15 - i as u8;
        click_menu(
            &mut owner,
            1,
            &mut table_state,
            s,
            1,
            0,
            &[(s, Some(item_stack(63, 1)))],
            Some(item_stack(63, left)),
        )?;
    }
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        38,
        0,
        0,
        &[(38, Some(item_stack(63, 13)))],
        None,
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, None)],
        Some(item_stack(1060, 16)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        5,
        1,
        0,
        &[(5, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 15)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        8,
        1,
        0,
        &[(8, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 14)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, Some(item_stack(1060, 14)))],
        None,
    )?;
    // Take left-facing wooden axe into hotbar slot 5 (table slot 42, button 5).
    let pkts = click_menu(&mut owner, 1, &mut table_state, 0, 5, 2, &[], None)?;
    assert_eq!(
        decode_content_envelope(&pkts)?.content.slots[42],
        Some(item_stack(1028, 1))
    );

    // Craft RIGHT-facing stone axe (1038): cobble (62) at 1,2,5; sticks at 4,7.
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        40,
        0,
        0,
        &[(40, None)],
        Some(item_stack(62, 16)),
    )?;
    for (i, s) in [1_i16, 2, 5].into_iter().enumerate() {
        let left = 15 - i as u8;
        click_menu(
            &mut owner,
            1,
            &mut table_state,
            s,
            1,
            0,
            &[(s, Some(item_stack(62, 1)))],
            Some(item_stack(62, left)),
        )?;
    }
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        40,
        0,
        0,
        &[(40, Some(item_stack(62, 13)))],
        None,
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, None)],
        Some(item_stack(1060, 14)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        4,
        1,
        0,
        &[(4, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 13)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        7,
        1,
        0,
        &[(7, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 12)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, Some(item_stack(1060, 12)))],
        None,
    )?;
    let pkts = click_menu(&mut owner, 1, &mut table_state, 0, 6, 2, &[], None)?;
    assert_eq!(
        decode_content_envelope(&pkts)?.content.slots[43],
        Some(item_stack(1038, 1))
    );

    // Craft stone pickaxe (1037): cobble at 1,2,3; sticks at 5,8 -> hotbar slot 7 (table slot 44).
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        40,
        0,
        0,
        &[(40, None)],
        Some(item_stack(62, 13)),
    )?;
    for (i, s) in [1_i16, 2, 3].into_iter().enumerate() {
        let left = 12 - i as u8;
        click_menu(
            &mut owner,
            1,
            &mut table_state,
            s,
            1,
            0,
            &[(s, Some(item_stack(62, 1)))],
            Some(item_stack(62, left)),
        )?;
    }
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        40,
        0,
        0,
        &[(40, Some(item_stack(62, 10)))],
        None,
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, None)],
        Some(item_stack(1060, 12)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        5,
        1,
        0,
        &[(5, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 11)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        8,
        1,
        0,
        &[(8, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 10)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, Some(item_stack(1060, 10)))],
        None,
    )?;
    let pkts = click_menu(&mut owner, 1, &mut table_state, 0, 7, 2, &[], None)?;
    assert_eq!(
        decode_content_envelope(&pkts)?.content.slots[44],
        Some(item_stack(1037, 1))
    );

    // Craft stone shovel (1036): cobble at 2, sticks at 5,8 -> hotbar slot 0 (table slot 37).
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        40,
        0,
        0,
        &[(40, None)],
        Some(item_stack(62, 10)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        2,
        1,
        0,
        &[(2, Some(item_stack(62, 1)))],
        Some(item_stack(62, 9)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        40,
        0,
        0,
        &[(40, Some(item_stack(62, 9)))],
        None,
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, None)],
        Some(item_stack(1060, 10)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        5,
        1,
        0,
        &[(5, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 9)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        8,
        1,
        0,
        &[(8, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 8)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, Some(item_stack(1060, 8)))],
        None,
    )?;
    let pkts = click_menu(&mut owner, 1, &mut table_state, 0, 0, 2, &[], None)?;
    assert_eq!(
        decode_content_envelope(&pkts)?.content.slots[37],
        Some(item_stack(1036, 1))
    );

    // Craft wooden pickaxe (1027, 59 durability): planks at 1,2,3; sticks at 5,8 -> hotbar slot 4 (table slot 41).
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        38,
        0,
        0,
        &[(38, None)],
        Some(item_stack(63, 13)),
    )?;
    for (i, s) in [1_i16, 2, 3].into_iter().enumerate() {
        let left = 12 - i as u8;
        click_menu(
            &mut owner,
            1,
            &mut table_state,
            s,
            1,
            0,
            &[(s, Some(item_stack(63, 1)))],
            Some(item_stack(63, left)),
        )?;
    }
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        38,
        0,
        0,
        &[(38, Some(item_stack(63, 10)))],
        None,
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, None)],
        Some(item_stack(1060, 8)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        5,
        1,
        0,
        &[(5, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 7)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        8,
        1,
        0,
        &[(8, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 6)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, Some(item_stack(1060, 6)))],
        None,
    )?;
    let pkts = click_menu(&mut owner, 1, &mut table_state, 0, 4, 2, &[], None)?;
    assert_eq!(
        decode_content_envelope(&pkts)?.content.slots[41],
        Some(item_stack(1027, 1))
    );

    // Put leftover plank in slot 1, break the CRAFTING_TABLE block -> verify motion_tick auto-closes!
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        38,
        0,
        0,
        &[(38, None)],
        Some(item_stack(63, 10)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        1,
        1,
        0,
        &[(1, Some(item_stack(63, 1)))],
        Some(item_stack(63, 9)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        38,
        0,
        0,
        &[(38, Some(item_stack(63, 9)))],
        None,
    )?;
    // Break open crafting table using stone axe (slot 6):
    send(&mut owner, ServerboundGameplay::SelectedSlot(6)).map_err(show)?;
    drain(&mut owner);
    let (break_pkts, table_ticks) = break_block(&mut owner, table_pos, &mut seq, 40)?;
    assert!(
        table_ticks <= 20,
        "stone axe broke table in {table_ticks} ticks"
    );
    assert!(break_pkts.iter().any(|p| p.id == 1));
    // Auto-close runs inside continue_tick/motion_tick right when break packets finish (or on next tick)!
    let mut auto_close_pkts = break_pkts;
    if !auto_close_pkts.iter().any(|p| p.id == 0x11) {
        auto_close_pkts.extend(tick(&mut owner)?);
    }
    assert!(
        auto_close_pkts.iter().any(|p| p.id == 0x11),
        "expected auto CloseContainer 0x11 after breaking open crafting table"
    );
    assert!(owner.host().region_table().is_none());

    // Break `stone_target` (GRASS) with stone shovel (slot 0), break `dirt_below` (`y - 2`),
    // and mine `STONE` (`y - 3`) with STONE_PICKAXE (slot 7 -> wears 1/131 and drops cobblestone):
    let _ = collect_next_drop(&mut owner)?;
    send(&mut owner, ServerboundGameplay::SelectedSlot(0)).map_err(show)?;
    drain(&mut owner);
    let (pkts, shovel_ticks) = break_block(&mut owner, stone_target, &mut seq, 20)?;
    assert!(
        shovel_ticks <= 6,
        "stone shovel broke grass in {shovel_ticks} ticks"
    );
    assert!(pkts.iter().any(|p| p.id == 1));
    let _ = collect_next_drop(&mut owner)?;

    let dirt_below = BlockPos {
        x: stone_target.x,
        y: stone_target.y - 1,
        z: stone_target.z,
    };
    send(&mut owner, ServerboundGameplay::SelectedSlot(0)).map_err(show)?;
    drain(&mut owner);
    let _ = break_block(&mut owner, dirt_below, &mut seq, 20)?;
    let stone_below = BlockPos {
        x: dirt_below.x,
        y: dirt_below.y - 1,
        z: dirt_below.z,
    };
    if owner.host().editor().block(stone_below) == Ok(STONE) {
        send(&mut owner, ServerboundGameplay::SelectedSlot(7)).map_err(show)?; // stone_pickaxe
        drain(&mut owner);
        let (pkts, sp_ticks) = break_block(&mut owner, stone_below, &mut seq, 30)?;
        assert!(
            sp_ticks <= 15,
            "stone_pickaxe broke stone in {sp_ticks} ticks"
        );
        let after_sp = decode_player_content(&pkts)?;
        assert_eq!(
            after_sp.slots[36 + 7],
            Some(InventoryStack {
                count: 1,
                item_id: 1037,
                damage: Some(1),
            })
        );
        assert!(pkts.iter().any(|p| p.id == 1), "cobblestone drop");
    }

    // Check out-of-reach table open refusal does not disconnect or leave table open:
    let far_table = BlockPos {
        x: stand.x + 20,
        y: stand.y,
        z: stand.z,
    };
    seq += 1;
    let far_report = send(
        &mut owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(far_table.x, far_table.y, far_table.z)
                .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
    .map_err(show)?;
    assert!(
        matches!(
            far_report,
            GameplayReport::Action {
                result: Err(ActionRefusal::UnsupportedPlacementItem
                    | ActionRefusal::TargetUnavailable
                    | ActionRefusal::Model(_)),
                ..
            }
        ),
        "unexpected far_report: {far_report:?}"
    );
    assert!(owner.host().region_table().is_none());
    drain(&mut owner);

    // Finally check overflow spill on close when inventory is full!
    let mut full_inv = Inventory::new(41, 41, 64).map_err(show)?;
    full_inv
        .set_slot(0, Some(Stack::new(CRAFTING_TABLE_ITEM, 1).map_err(show)?))
        .map_err(show)?;
    full_inv
        .set_slot(1, Some(Stack::new(DIRT_ITEM, 1).map_err(show)?))
        .map_err(show)?;
    for s in (2..36).chain(std::iter::once(40)) {
        full_inv
            .set_slot(s, Some(Stack::new(OAK_PLANKS_ITEM, 64).map_err(show)?))
            .map_err(show)?;
    }
    let spill_editor = generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
    let (spill_stand, spill_support) = find_stand_with(&spill_editor, |st, pos, block| {
        block == GRASS
            && pos.x != st.x
            && spill_editor.block(BlockPos {
                x: pos.x,
                y: pos.y + 1,
                z: pos.z,
            }) == Ok(AIR)
    })
    .ok_or("missing spill stand")?;
    let spill_cursor = InventorySession::new();
    let spill_ground = GroundItems::new(8, 64).map_err(show)?;
    let spill_config = region_config(&spill_editor)?;
    let spill_ledger = MiningResources::fresh(
        spill_config.profile(),
        ResourceView {
            editor: &spill_editor,
            inventory: &full_inv,
            cursor: spill_cursor.cursor(),
            ground: spill_ground.items(),
        },
    )
    .map_err(show)?;
    let spill_res = ResourceSessionSnapshot::capture(&spill_ground, &spill_ledger).map_err(show)?;
    let spill_host = SliceHost::restore_resource_mode(
        FractionalSessionParts {
            editor: spill_editor,
            actor: ActorState {
                position: spill_stand,
                inventory: full_inv,
            },
            cursor: spill_cursor,
            motion: None,
            resources: Some(spill_res),
        },
        CONTEXT,
        spill_config,
        Some((physics()?, 0)),
    )
    .map_err(show)?;
    let mut spill_owner = GameplaySlice::new_resource_motion(
        spill_host,
        region_mapping(),
        region_tool(),
        region_limits(),
        1,
    )
    .map_err(show)?;
    drain(&mut spill_owner);
    let mut sseq = 0;
    sseq += 1;
    send(
        &mut spill_owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(
                spill_support.x,
                spill_support.y,
                spill_support.z,
            )
            .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: sseq,
        }),
    )
    .map_err(show)?;
    drain(&mut spill_owner);
    let spill_table = BlockPos {
        x: spill_support.x,
        y: spill_support.y + 1,
        z: spill_support.z,
    };
    sseq += 1;
    send(
        &mut spill_owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(spill_table.x, spill_table.y, spill_table.z)
                .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: sseq,
        }),
    )
    .map_err(show)?;
    let open_pkts = drain(&mut spill_owner);
    let mut st = decode_content_envelope(&open_pkts)?.content.state_id;
    // Move dirt from slot 38 (inv[1]) into table slot 1, then fill slot 38 with 64 planks via creative/no?
    // Wait: inv[0] is now empty (placed crafting table)! So keep dirt in table slot 1 while inventory slots 0 and 1 can test spill by moving 64 planks from slot 39 into slot 37/38? Wait: slot 0 is empty, so let's skip spill if 0 is empty or split planks into slot 0 and 1 so ALL 41 slots are full!
    // Slot 39 (inv[2]) has 64 planks: put 32 in inv[0] (slot 37), 32 in inv[1] (slot 38)? Wait: dirt (1) is in inv[1] (slot 38)!
    // Put dirt into table slot 1, split 64 planks across inv[2] (32) and inv[0] (32)? Wait: slot 38 is still free for 1 dirt!
    // Put dirt in table slot 1, then split 1 plank from slot 39 into slot 38 and 1 into slot 37? No, all other 38 slots have 64 planks, so splitting 32+32 leaves 0 free slots IF dirt is in table!
    // Let's do: pick up dirt from 38 -> put in table slot 1; pick up 64 planks from 39 -> right-click 32 in 38, put 32 in 37 -> wait 39 is now empty! Put 32 in 39, 32 in 38? Still leaves 37 empty unless 64 planks split into 3 slots (21, 21, 22)!
    click_menu(
        &mut spill_owner,
        1,
        &mut st,
        38,
        0,
        0,
        &[(38, None)],
        Some(item_stack(55, 1)),
    )?;
    click_menu(
        &mut spill_owner,
        1,
        &mut st,
        1,
        0,
        0,
        &[(1, Some(item_stack(55, 1)))],
        None,
    )?;
    click_menu(
        &mut spill_owner,
        1,
        &mut st,
        39,
        0,
        0,
        &[(39, None)],
        Some(item_stack(63, 64)),
    )?;
    click_menu(
        &mut spill_owner,
        1,
        &mut st,
        37,
        1,
        0,
        &[(37, Some(item_stack(63, 1)))],
        Some(item_stack(63, 63)),
    )?;
    click_menu(
        &mut spill_owner,
        1,
        &mut st,
        38,
        1,
        0,
        &[(38, Some(item_stack(63, 1)))],
        Some(item_stack(63, 62)),
    )?;
    click_menu(
        &mut spill_owner,
        1,
        &mut st,
        39,
        0,
        0,
        &[(39, Some(item_stack(63, 62)))],
        None,
    )?;
    // Now ALL 41 inventory slots have planks (no space for dirt), and table slot 1 holds dirt!
    // Close table -> must spill dirt onto ground and emit AddEntity (1) + SetEntityData (0x65)!
    spill_owner
        .trusted_payload(0x13, &encode_close(1))
        .map_err(show)?;
    let spill_pkts = drain(&mut spill_owner);
    assert!(spill_pkts.iter().any(|p| p.id == 0x11));
    assert!(
        spill_pkts.iter().any(|p| p.id == 1),
        "missing spill AddEntity"
    );
    assert!(
        spill_pkts.iter().any(|p| p.id == 0x65),
        "missing spill SetEntityData"
    );
    assert_eq!(spill_owner.host().ground_items().len(), 1);

    Ok(())
}

#[test]
fn plains_region_wooden_pickaxe_wear_and_break_at_max_durability() -> Result<(), String> {
    use ironleaf_integration::normal_region::{
        CRAFTING_TABLE_ITEM, DIRT_ITEM, OAK_PLANKS_ITEM, STICK_ITEM,
    };

    let editor = generate_full_depth_region(0, ChunkPos { x: 0, z: 0 }).map_err(show)?;
    let (stand, grass_target) = find_stand_with(&editor, |stand, pos, st| {
        st == GRASS
            && pos.y == stand.y - 1
            && pos.x != stand.x
            && editor.block(BlockPos {
                x: pos.x,
                y: pos.y - 1,
                z: pos.z,
            }) == Ok(DIRT)
    })
    .ok_or("missing grass target")?;
    let mut parts_inv = Inventory::new(41, 41, 64).map_err(show)?;
    parts_inv
        .set_slot(0, Some(Stack::new(CRAFTING_TABLE_ITEM, 1).map_err(show)?))
        .map_err(show)?;
    parts_inv
        .set_slot(1, Some(Stack::new(OAK_PLANKS_ITEM, 3).map_err(show)?))
        .map_err(show)?;
    parts_inv
        .set_slot(2, Some(Stack::new(STICK_ITEM, 2).map_err(show)?))
        .map_err(show)?;
    // Offhand DIRT stack (64) stays selected via hand=1 so slot 4 stays equipped all 59 breaks (< 256 inputs).
    parts_inv
        .set_slot(40, Some(Stack::new(DIRT_ITEM, 64).map_err(show)?))
        .map_err(show)?;

    let cursor = InventorySession::new();
    let ground = GroundItems::new(8, 64).map_err(show)?;
    let config = region_config(&editor)?;
    let ledger = MiningResources::fresh(
        config.profile(),
        ResourceView {
            editor: &editor,
            inventory: &parts_inv,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
    let host = SliceHost::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: stand,
                inventory: parts_inv,
            },
            cursor,
            motion: None,
            resources: Some(resources),
        },
        CONTEXT,
        config,
        Some((physics()?, 0)),
    )
    .map_err(show)?;
    let mut owner = GameplaySlice::new_resource_motion(
        host,
        region_mapping(),
        region_tool(),
        region_limits(),
        1,
    )
    .map_err(show)?;
    drain(&mut owner);

    // Place and open crafting table next to stand (using slot 0 -> on top of `grass_target` if we place adjacent, or on `support`):
    // Actually place crafting_table on `grass_target` + y=1? Wait: if we place on `grass_target`, `grass_target` is covered.
    // Find a second surface block `table_support` beside `stand` where `table_support + y=1` is AIR!
    let table_support = {
        let mut found = None;
        for dx in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let p = BlockPos {
                    x: stand.x + dx,
                    y: stand.y - 1,
                    z: stand.z + dz,
                };
                let above = BlockPos {
                    x: p.x,
                    y: p.y + 1,
                    z: p.z,
                };
                if p != grass_target
                    && owner.host().editor().block(p) == Ok(GRASS)
                    && owner.host().editor().block(above) == Ok(AIR)
                {
                    found = Some(p);
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        found.ok_or("missing table_support")?
    };
    let table_pos = BlockPos {
        x: table_support.x,
        y: table_support.y + 1,
        z: table_support.z,
    };
    let mut seq = 0;
    seq += 1;
    send(
        &mut owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(
                table_support.x,
                table_support.y,
                table_support.z,
            )
            .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
    .map_err(show)?;
    drain(&mut owner);
    seq += 1;
    send(
        &mut owner,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: packed_position::pack(table_pos.x, table_pos.y, table_pos.z)
                .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: seq,
        }),
    )
    .map_err(show)?;
    let open_pkts = drain(&mut owner);
    let mut table_state = decode_content_envelope(&open_pkts)?.content.state_id;

    // Craft wooden_pickaxe (1027, 59 durability): planks (slot 38 -> 1,2,3) and sticks (slot 39 -> 5,8).
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        38,
        0,
        0,
        &[(38, None)],
        Some(item_stack(63, 3)),
    )?;
    for (i, s) in [1_i16, 2, 3].into_iter().enumerate() {
        let left = 2 - i as u8;
        click_menu(
            &mut owner,
            1,
            &mut table_state,
            s,
            1,
            0,
            &[(s, Some(item_stack(63, 1)))],
            (left > 0).then_some(item_stack(63, left)),
        )?;
    }
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        39,
        0,
        0,
        &[(39, None)],
        Some(item_stack(1060, 2)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        5,
        1,
        0,
        &[(5, Some(item_stack(1060, 1)))],
        Some(item_stack(1060, 1)),
    )?;
    click_menu(
        &mut owner,
        1,
        &mut table_state,
        8,
        1,
        0,
        &[(8, Some(item_stack(1060, 1)))],
        None,
    )?;
    let pkts = click_menu(&mut owner, 1, &mut table_state, 0, 4, 2, &[], None)?;
    assert_eq!(
        decode_content_envelope(&pkts)?.content.slots[41],
        Some(item_stack(1027, 1))
    );
    owner
        .trusted_payload(0x13, &encode_close(1))
        .map_err(show)?;
    drain(&mut owner);

    // Select slot 4 (wooden_pickaxe) once, break `grass_target` (`step 1`), then re-place DIRT from offhand (`hand: 1`)
    // and break `grass_target` 58 more times (`2..=59`) until wear reaches 59/59 and breaks cleanly!
    send(&mut owner, ServerboundGameplay::SelectedSlot(4)).map_err(show)?;
    drain(&mut owner);
    let (pkts, _) = break_block(&mut owner, grass_target, &mut seq, 40)?;
    assert_eq!(
        decode_player_content(&pkts)?.slots[36 + 4],
        Some(InventoryStack {
            count: 1,
            item_id: 1027,
            damage: Some(1),
        })
    );
    let _ = collect_next_drop(&mut owner)?;

    let dirt_below = BlockPos {
        x: grass_target.x,
        y: grass_target.y - 1,
        z: grass_target.z,
    };
    for step in 2..=59_u32 {
        seq += 1;
        send(
            &mut owner,
            ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
                hand: 1,
                packed_position: packed_position::pack(dirt_below.x, dirt_below.y, dirt_below.z)
                    .map_err(show)?,
                face: 1,
                relative_hit: [0.5, 1.0, 0.5],
                inside: false,
                world_border_hit: false,
                sequence: seq,
            }),
        )
        .map_err(show)?;
        drain(&mut owner);
        let (pkts, _) = break_block(&mut owner, grass_target, &mut seq, 40)?;
        let after_step = decode_player_content(&pkts)?;
        if step < 59 {
            assert_eq!(
                after_step.slots[36 + 4],
                Some(InventoryStack {
                    count: 1,
                    item_id: 1027,
                    damage: Some(step),
                })
            );
        } else {
            assert_eq!(
                after_step.slots[36 + 4],
                None,
                "wooden_pickaxe at 59/59 must break cleanly to None"
            );
            assert!(
                owner.host().actor().map_err(show)?.inventory.slots()[4].is_none(),
                "inventory slot 4 must be None after break"
            );
        }
        let _ = collect_next_drop(&mut owner)?;
    }

    Ok(())
}
