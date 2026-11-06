//! Original explicit-profile controller sequences; no network/auth/client run.
use super::*;
use ironleaf_integration::{
    actors::ActorState, edit_owner::ChunkEditor, flat_initialization::FlatContext,
};
use ironleaf_model::ChunkPos;
use ironleaf_sim::player_motion::MotionProfile;
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn limits() -> GameplaySliceLimits {
    GameplaySliceLimits {
        gameplay: GameplayLimits {
            maximum_payload_bytes: 64,
        },
        inventory: InventoryLimits {
            maximum_payload_bytes: 512,
        },
    }
}
fn host() -> Result<SliceHost, String> {
    host_with_roof(false)
}
fn host_with_roof(roof: bool) -> Result<SliceHost, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.push((LocalBlockPos { x: 10, y: 1, z: 8 }, BlockState(9)));
    if roof {
        for x in 7..=8 {
            for z in 7..=8 {
                entries.push((LocalBlockPos { x, y: 3, z }, BlockState(9)));
            }
        }
    }
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries,
        },
        1024,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    let mut host = SliceHost::new_player_custody(
        (
            editor,
            ActorState {
                position: BlockPos { x: 8, y: 1, z: 8 },
                inventory,
            },
        ),
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: 0,
            maximum_y: 8,
        },
        BlockState(9),
        ItemId(23),
    )
    .map_err(show)?;
    host.enable_motion(MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)?)
        .map_err(show)?;
    Ok(host)
}
fn owner() -> Result<GameplaySlice, String> {
    owner_with_host(host()?)
}
fn owner_with_host(host: SliceHost) -> Result<GameplaySlice, String> {
    let mut owner = GameplaySlice::new_motion(
        host,
        GameplayMapping {
            default_state: BlockState(2),
            fill_state: BlockState(9),
            default_id: 0,
            fill_id: 1,
            item: ItemId(23),
            item_id: 1,
        },
        limits(),
    )
    .map_err(show)?;
    drain(&mut owner);
    Ok(owner)
}
fn drain(owner: &mut GameplaySlice) -> Vec<OutputPacket> {
    std::iter::from_fn(|| owner.pop_output()).collect()
}
fn send(owner: &mut GameplaySlice, value: ServerboundGameplay) -> Result<GameplayReport, String> {
    let bytes = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
    owner
        .trusted_payload(value.id(), bytes.as_bytes())
        .map_err(show)
}
fn movement(owner: &mut GameplaySlice, position: [f64; 3]) -> Result<GameplayReport, String> {
    send(
        owner,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some(position),
            rotation: Some([20.0, 10.0]),
            flags: 0,
        }),
    )
}
fn ack(owner: &mut GameplaySlice, id: i32, position: [f64; 3]) -> Result<GameplayReport, String> {
    let bytes = teleport::encode_accept(
        TeleportAccept {
            id,
            position,
            yaw: 20.0,
            pitch: 10.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    owner
        .trusted_payload(teleport::ACCEPT_ID, bytes.as_bytes())
        .map_err(show)
}
fn total(owner: &GameplaySlice) -> Result<u32, String> {
    Ok(owner
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .flatten()
        .map(|s| s.count())
        .sum::<u32>()
        + owner.host().cursor().map_or(0, Stack::count))
}

fn inventory_bytes(
    state: i32,
    slot: i16,
    button: u8,
    mode: u8,
    changes: &[(i16, Option<u8>)],
    cursor: Option<u8>,
) -> Vec<u8> {
    fn vi(bytes: &mut Vec<u8>, value: i32) {
        let (raw, n) = ironleaf_wire::primitive::encode_varint(value);
        bytes.extend_from_slice(&raw[..n]);
    }
    fn stack(bytes: &mut Vec<u8>, count: Option<u8>) {
        if let Some(count) = count {
            bytes.extend([1, 1, count, 0, 0]);
        } else {
            bytes.push(0);
        }
    }
    let mut bytes = vec![0];
    vi(&mut bytes, state);
    bytes.extend(slot.to_be_bytes());
    bytes.extend([button, mode]);
    vi(&mut bytes, changes.len() as i32);
    for (slot, count) in changes {
        bytes.extend(slot.to_be_bytes());
        stack(&mut bytes, *count);
    }
    stack(&mut bytes, cursor);
    bytes
}

#[test]
fn actual_inventory_drag_survives_a_silent_motion_tick() -> Result<(), String> {
    let mut owner = owner()?;
    let pickup = inventory_bytes(0, 36, 0, 0, &[(36, None)], Some(8));
    assert!(matches!(
        owner.trusted_payload(0x12, &pickup).map_err(show)?,
        GameplayReport::InventoryApplied { .. }
    ));
    drain(&mut owner);
    let state = owner.inventory_state();
    for (slot, button) in [(-999, 0), (9, 1)] {
        assert!(matches!(
            owner
                .trusted_payload(0x12, &inventory_bytes(state, slot, button, 5, &[], Some(8)))
                .map_err(show)?,
            GameplayReport::InventoryDragCollected { .. }
        ));
    }
    assert!(!owner.tick().map_err(show)?);
    assert_eq!(owner.queued_outputs(), 0);
    assert_eq!(owner.ground_tick(), 1);
    assert!(matches!(
        owner
            .trusted_payload(
                0x12,
                &inventory_bytes(state, -999, 2, 5, &[(9, Some(8))], None)
            )
            .map_err(show)?,
        GameplayReport::InventoryApplied { .. }
    ));
    assert_eq!(total(&owner)?, 8);
    assert_eq!(owner.host().cursor(), None);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[9].map(Stack::count),
        Some(8)
    );
    Ok(())
}

#[test]
fn looking_crouching_sprinting_and_queued_allowance_changes_share_server_clock()
-> Result<(), String> {
    let mut owner = owner()?;
    owner.trusted_ground_input(32 | 64 | 16).map_err(show)?;
    assert!(owner.ground_controls().crouching && owner.ground_controls().sprinting);
    movement(&mut owner, [8.1, 1.5, 8.0])?;
    send(
        &mut owner,
        ServerboundGameplay::Move(gameplay::Movement {
            position: None,
            rotation: Some([75.0, 120.0]),
            flags: 0,
        }),
    )?;
    assert_eq!(owner.rotation(), [75.0, 90.0]);
    assert_eq!(owner.ground_tick(), 0);
    owner.tick().map_err(show)?;
    owner.trusted_sprint(false).map_err(show)?;
    assert!(owner.ground_controls().crouching && !owner.ground_controls().sprinting);
    owner.trusted_ground_input(64).map_err(show)?;
    movement(&mut owner, [8.5, 1.875, 8.0])?;
    owner.tick().map_err(show)?;
    assert_eq!(owner.host().position(), [8.5, 1.875, 8.0]);
    assert_eq!(owner.ground_tick(), 2);
    movement(&mut owner, [8.9, 2.125, 8.0])?;
    owner.trusted_ground_input(32).map_err(show)?; // Previously valid sprint target is now too far.
    let before = owner.host().motion_snapshot();
    assert!(owner.tick().map_err(show)?);
    assert_eq!(owner.ground_tick(), 2);
    assert_eq!(owner.host().motion_snapshot(), before);
    assert!(owner.pending_teleport().is_some());
    assert_eq!(total(&owner)?, 8);
    Ok(())
}

#[test]
fn failed_deferred_stance_preserves_ack_physics_and_input_until_valid_retry() -> Result<(), String>
{
    let mut owner = owner_with_host(host_with_roof(true)?)?;
    owner.trusted_ground_input(32 | 16).map_err(show)?;
    owner.tick().map_err(show)?;
    let before = owner.host().motion_snapshot().ok_or("crouchedmidair")?;
    assert_eq!(before.position[1], 1.5);
    let id = owner.queue_initial_position().map_err(show)?;
    drain(&mut owner);
    owner.trusted_ground_input(0).map_err(show)?; // Standing now hits the roof.
    assert!(matches!(
        ack(&mut owner, id, before.position)?,
        GameplayReport::Teleport { result: Err(_), .. }
    ));
    assert_eq!(owner.host().motion_snapshot(), Some(before));
    assert_eq!(owner.ground_tick(), 1);
    let replacement = owner.pending_teleport().ok_or("replacement")?;
    drain(&mut owner);
    assert_eq!(replacement.motion_stamp().ok_or("stamp")?.snapshot, before);
    owner.trusted_ground_input(32).map_err(show)?;
    assert!(matches!(
        ack(&mut owner, replacement.id(), before.position)?,
        GameplayReport::MotionAcknowledged { .. }
    ));
    let after = owner.host().motion_snapshot().ok_or("after")?;
    assert_eq!(after.position, before.position);
    assert_eq!(after.vertical_velocity, before.vertical_velocity);
    assert_eq!(after.jump_held, before.jump_held);
    assert!(!after.controls.jump_requested);
    assert_eq!(owner.ground_tick(), 1);
    assert_eq!(total(&owner)?, 8);
    Ok(())
}

#[test]
fn complete_support_removal_reconciles_before_disconnect_and_trusted_fall() -> Result<(), String> {
    let mut owner = owner()?;
    let mut sequence = 0;
    for (x, z) in [(7, 7), (7, 8), (8, 7), (8, 8)] {
        let target = packed_position::pack(x, 0, z).map_err(show)?;
        for action in [0, 3] {
            sequence += 1;
            assert!(matches!(
                send(
                    &mut owner,
                    ServerboundGameplay::Action(gameplay::PlayerAction {
                        action,
                        packed_position: target,
                        face: 1,
                        sequence
                    })
                )?,
                GameplayReport::Action { result: Ok(_), .. }
            ));
            drain(&mut owner);
        }
    }
    assert!(
        !owner
            .host()
            .motion_snapshot()
            .ok_or("supportremoved")?
            .grounded
    );
    owner.tick().map_err(show)?;
    drain(&mut owner);
    owner.tick().map_err(show)?;
    drain(&mut owner);
    assert_eq!(owner.host().position()[1], 0.875);
    assert_eq!(total(&owner)?, 8);
    let snapshot = owner.host().motion_snapshot();
    let parts = owner.into_session_parts().map_err(show)?;
    assert_eq!(parts.motion, snapshot);
    assert_eq!(parts.actor.position.y, 0);
    Ok(())
}

#[test]
fn correction_freeze_coalesced_packets_and_ack_never_supply_time_or_repeat_jump()
-> Result<(), String> {
    let mut owner = owner()?;
    let initial = owner.queue_initial_position().map_err(show)?;
    drain(&mut owner);
    owner.trusted_ground_input(16).map_err(show)?; // Retained while ACK is pending.
    assert!(!owner.ground_controls().jump_requested);
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::PendingPosition)
    ));
    for _ in 0..20 {
        assert!(matches!(
            movement(&mut owner, [8.0, 3.0, 8.0])?,
            GameplayReport::DeferredMovement { .. }
        ));
    }
    assert_eq!(owner.ground_tick(), 0);
    assert_eq!(owner.host().position(), [8.0, 1.0, 8.0]);
    let wrong = ack(&mut owner, initial, [8.0, 2.0, 8.0])?;
    assert!(matches!(
        wrong,
        GameplayReport::Teleport { result: Err(_), .. }
    ));
    let replacement = owner.pending_teleport().ok_or("replacement")?;
    assert_eq!(replacement.motion_stamp().ok_or("stamp")?.tick, 0);
    drain(&mut owner);
    assert!(matches!(
        ack(&mut owner, replacement.id(), replacement.position())?,
        GameplayReport::MotionAcknowledged { .. }
    ));
    for n in 1..=20 {
        assert!(matches!(
            movement(&mut owner, [8.0 + f64::from(n) * 0.01, 1.5, 8.0])?,
            GameplayReport::MotionQueued { .. }
        ));
    }
    assert_eq!(owner.host().position(), [8.0, 1.0, 8.0]);
    assert_eq!(owner.ground_tick(), 0);
    owner.tick().map_err(show)?;
    assert_eq!(owner.host().position(), [8.2, 1.5, 8.0]);
    assert_eq!(owner.ground_tick(), 1);
    assert_eq!(
        owner
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .vertical_velocity,
        0.375
    );
    for _ in 0..18 {
        owner.tick().map_err(show)?;
        drain(&mut owner);
    }
    let snapshot = owner.host().motion_snapshot().ok_or("landed")?;
    assert!(snapshot.grounded && snapshot.jump_held);
    assert_eq!(snapshot.position[1], 1.0);
    assert_eq!(total(&owner)?, 8);
    let parts = owner.into_session_parts().map_err(show)?;
    assert_eq!(parts.motion, Some(snapshot));
    Ok(())
}

#[test]
fn forged_height_speed_collision_and_output_backpressure_publish_no_motion() -> Result<(), String> {
    for target in [[8.1, 7.0, 8.0], [12.0, 1.0, 8.0]] {
        let mut owner = owner()?;
        let before = owner.host().motion_snapshot();
        assert!(matches!(
            movement(&mut owner, target)?,
            GameplayReport::Movement { result: Err(_), .. }
        ));
        assert_eq!(owner.host().motion_snapshot(), before);
        assert_eq!(owner.ground_tick(), 0);
        let quota = owner.inputs;
        assert!(matches!(
            owner.trusted_ground_input(16),
            Err(GameplaySliceError::OutputPending)
        ));
        assert_eq!(owner.inputs, quota);
        let pending = owner.pending_teleport().ok_or("correction")?;
        let packets = drain(&mut owner);
        let decoded = teleport::decode_correction(
            packets[0].as_bytes(),
            TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(show)?;
        assert_eq!(decoded.state.position, [8.0, 1.0, 8.0]);
        assert_eq!(decoded.state.delta, [0.0; 3]);
        ack(&mut owner, pending.id(), pending.position())?;
        assert_eq!(owner.ground_tick(), 0);
    }
    Ok(())
}

#[test]
fn moving_jumping_inventory_dig_cancel_finish_placement_and_terminal_counts_work_together()
-> Result<(), String> {
    let mut owner = owner()?;
    owner.trusted_ground_input(16).map_err(show)?;
    movement(&mut owner, [8.1, 1.5, 8.0])?;
    owner.tick().map_err(show)?;
    let state = owner.inventory_state();
    assert!(matches!(
        owner
            .trusted_payload(
                0x12,
                &inventory_bytes(state, 36, 1, 0, &[(36, Some(4))], Some(4))
            )
            .map_err(show)?,
        GameplayReport::InventoryApplied { .. }
    ));
    drain(&mut owner);
    assert_eq!(owner.host().cursor().map(Stack::count), Some(4));
    let state = owner.inventory_state();
    assert!(matches!(
        owner
            .trusted_payload(
                0x12,
                &inventory_bytes(state, 9, 0, 0, &[(9, Some(4))], None)
            )
            .map_err(show)?,
        GameplayReport::InventoryApplied { .. }
    ));
    drain(&mut owner);
    assert_eq!(total(&owner)?, 8);
    let target = packed_position::pack(10, 1, 8).map_err(show)?;
    for (sequence, action) in [(1, 0), (2, 2), (3, 0), (4, 3)] {
        assert!(matches!(
            send(
                &mut owner,
                ServerboundGameplay::Action(gameplay::PlayerAction {
                    action,
                    packed_position: target,
                    face: 1,
                    sequence
                })
            )?,
            GameplayReport::Action { result: Ok(_), .. }
        ));
        drain(&mut owner);
        if sequence == 2 {
            assert_eq!(
                owner
                    .host()
                    .editor()
                    .block(BlockPos { x: 10, y: 1, z: 8 })
                    .map_err(show)?,
                BlockState(9)
            );
        }
    }
    assert_eq!(
        owner
            .host()
            .editor()
            .block(BlockPos { x: 10, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(2)
    );
    send(&mut owner, ServerboundGameplay::SelectedSlot(0))?;
    drain(&mut owner);
    assert!(matches!(
        send(
            &mut owner,
            ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
                hand: 0,
                packed_position: packed_position::pack(9, 0, 8).map_err(show)?,
                face: 1,
                relative_hit: [0.5; 3],
                inside: false,
                world_border_hit: false,
                sequence: 5
            })
        )?,
        GameplayReport::Action { result: Ok(_), .. }
    ));
    drain(&mut owner);
    assert_eq!(total(&owner)?, 7);
    owner.tick().map_err(show)?;
    drain(&mut owner);
    let snapshot = owner.host().motion_snapshot();
    let parts = owner.into_session_parts().map_err(show)?;
    assert_eq!(parts.motion, snapshot);
    assert_eq!(parts.cursor.cursor(), None);
    assert_eq!(
        parts
            .actor
            .inventory
            .slots()
            .iter()
            .flatten()
            .map(|stack| stack.count())
            .sum::<u32>(),
        7
    );
    assert_eq!(
        parts
            .editor
            .block(BlockPos { x: 9, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(9)
    );
    Ok(())
}
