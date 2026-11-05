//! Original bounded trusted payload/model regressions. No authenticated network,
//! reference, server or client execution and no receipt-as-success assertion.
use ironleaf_host::{
    gameplay_slice::*,
    slice::{NetworkRefusal, SliceHost},
};
use ironleaf_integration::{
    edit_owner::PreparedCheckpoint,
    flat_initialization::FlatContext,
    section_projection::{MapLimits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
    teleport_pending::{PendingTeleport, TeleportPendingError},
};
use ironleaf_java::{
    gameplay::{
        self, ClientboundGameplay, GameplayLimits, Movement, PlayerAction, ServerboundGameplay,
        UseItemOn,
    },
    gameplay_inventory::{self, InventoryLimits, InventoryPayload},
    packed_position,
    teleport::{self, TeleportAccept, TeleportLimits},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::inventory::ItemId;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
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
fn fixture() -> Result<GameplaySlice, String> {
    fixture_with(limits(), 29)
}
fn fixture_with(policy: GameplaySliceLimits, fill_id: i32) -> Result<GameplaySlice, String> {
    fixture_with_hit(policy, fill_id, None)
}
fn fixture_with_hit(
    policy: GameplaySliceLimits,
    fill_id: i32,
    hit: Option<BlockPos>,
) -> Result<GameplaySlice, String> {
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 8,
    };
    let map = StateRegistryMap::new(
        &[
            StateMapping {
                state: BlockState(2),
                external_id: 17,
            },
            StateMapping {
                state: BlockState(9),
                external_id: 29,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)?;
    let mut pair = initialize_survival_slice(
        FlatSpec {
            position: ChunkPos { x: 0, z: 0 },
            base_y: 0,
            height: 1,
            default_state: BlockState(2),
            fill_state: BlockState(9),
        },
        context,
        &map,
        ItemId(23),
        FlatLimits {
            maximum_cells: 256,
            maximum_entries: 264,
        },
        &mut FlatCredits {
            cells: 256,
            entries: 256,
        },
    )
    .map_err(show)?;
    if let Some(position) = hit {
        if position.y != 0 {
            pair.0
                .apply(ironleaf_sim::BlockCommand {
                    position,
                    expected: BlockState(2),
                    replacement: BlockState(9),
                })
                .map_err(show)?;
        }
    }
    let mut owner = GameplaySlice::new(
        SliceHost::new(pair, context, BlockState(9), ItemId(23)).map_err(show)?,
        GameplayMapping {
            default_state: BlockState(2),
            fill_state: BlockState(9),
            default_id: 17,
            fill_id,
            item: ItemId(23),
            item_id: 41,
        },
        policy,
    )
    .map_err(show)?;
    drain(&mut owner);
    Ok(owner)
}
fn drain(owner: &mut GameplaySlice) -> Vec<OutputPacket> {
    let mut packets = Vec::new();
    while let Some(p) = owner.pop_output() {
        packets.push(p);
    }
    packets
}
fn send(owner: &mut GameplaySlice, value: ServerboundGameplay) -> Result<GameplayReport, String> {
    let p = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
    owner
        .trusted_payload(value.id(), p.as_bytes())
        .map_err(show)
}
fn position(x: i32, y: i32, z: i32) -> Result<i64, String> {
    packed_position::pack(x, y, z).map_err(show)
}
fn action(status: u8, seq: i32, x: i32, y: i32, z: i32) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::Action(PlayerAction {
        action: status,
        packed_position: position(x, y, z)?,
        face: 1,
        sequence: seq,
    }))
}
fn use_on(
    seq: i32,
    hit: [i32; 3],
    face: u8,
    hand: u8,
    border: bool,
) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::UseItemOn(UseItemOn {
        hand,
        packed_position: position(hit[0], hit[1], hit[2])?,
        face,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: border,
        sequence: seq,
    }))
}
fn ack(
    owner: &mut GameplaySlice,
    id: i32,
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
) -> Result<GameplayReport, String> {
    let p = teleport::encode_accept(
        TeleportAccept {
            id,
            position: pos,
            yaw,
            pitch,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    owner.trusted_payload(0, p.as_bytes()).map_err(show)
}
fn count(owner: &GameplaySlice) -> Result<u32, String> {
    Ok(owner.host().actor().map_err(show)?.inventory.slots()[0].map_or(0, |s| s.count()))
}
#[derive(Debug, PartialEq)]
struct Observed {
    world: PreparedCheckpoint,
    position: [f64; 3],
    rotation: [f32; 2],
    flags: u8,
    actor: u64,
    count: u32,
    selected: u8,
    state: i32,
    inputs: u32,
    pending: Option<PendingTeleport>,
    ack: Option<i32>,
    outputs: usize,
    actions: u32,
}
fn observe(o: &GameplaySlice) -> Result<Observed, String> {
    Ok(Observed {
        world: o.host().editor().prepare_checkpoint().map_err(show)?,
        position: o.host().position(),
        rotation: o.rotation(),
        flags: o.flags(),
        actor: o.host().actor().map_err(show)?.revision,
        count: count(o)?,
        selected: o.selected(),
        state: o.inventory_state(),
        inputs: o.accepted_inputs(),
        pending: o.pending_teleport(),
        ack: o.pending_ack(),
        outputs: o.queued_outputs(),
        actions: o.host().accepted_actions(),
    })
}
fn block(packet: &OutputPacket, expected: i64, state: i32) -> Result<(), String> {
    assert_eq!(packet.id, 8);
    match gameplay::decode_clientbound(packet.id, packet.as_bytes(), limits().gameplay)
        .map_err(show)?
    {
        ClientboundGameplay::BlockUpdate {
            packed_position,
            state_id,
        } => {
            assert_eq!(packed_position, expected);
            assert_eq!(state_id, state);
        }
        other => return Err(format!("block: {other:?}")),
    };
    Ok(())
}
fn slot_at(packet: &OutputPacket, state: i32, count: u8, selected: i16) -> Result<(), String> {
    assert_eq!(packet.id, 0x14);
    match gameplay_inventory::decode_inventory_payload(
        packet.id,
        packet.as_bytes(),
        limits().inventory,
    )
    .map_err(show)?
    {
        InventoryPayload::Slot(value) => {
            assert_eq!(value.slot, 36 + selected);
            assert_eq!(value.state_id, state);
            assert_eq!(
                value.stack.map(|s| (s.item_id, s.count)),
                if count == 0 { None } else { Some((41, count)) }
            );
        }
        other => return Err(format!("slot: {other:?}")),
    };
    Ok(())
}
fn tick(owner: &mut GameplaySlice, sequence: i32) -> Result<(), String> {
    assert_eq!(owner.pending_ack(), Some(sequence));
    assert!(owner.tick().map_err(show)?);
    let packets = drain(owner);
    assert_eq!(packets.len(), 1);
    match gameplay::decode_clientbound(4, packets[0].as_bytes(), limits().gameplay).map_err(show)? {
        ClientboundGameplay::Acknowledgement(seq) => assert_eq!(seq, sequence),
        _ => return Err("ack".into()),
    };
    assert!(!owner.tick().map_err(show)?);
    Ok(())
}

fn slot(packet: &OutputPacket, state: i32, count: u8) -> Result<(), String> {
    slot_at(packet, state, count, 0)
}

#[test]
fn actual_place_debits_one_and_break_removes_without_drops_then_tick_reports_receipt()
-> Result<(), String> {
    let mut owner = fixture()?;
    assert!(matches!(
        send(&mut owner, use_on(1, [9, 0, 8], 1, 0, false)?)?,
        GameplayReport::Action {
            result: Ok(Some(_)),
            ..
        }
    ));
    assert_eq!(
        owner
            .host()
            .editor()
            .block(BlockPos { x: 9, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(9)
    );
    assert_eq!(count(&owner)?, 7);
    assert_eq!(owner.inventory_state(), 1);
    assert_eq!(owner.host().editor().revision(), 1);
    let packets = drain(&mut owner);
    assert_eq!(
        packets.iter().map(|p| p.id).collect::<Vec<_>>(),
        [8, 8, 0x14]
    );
    block(&packets[0], position(9, 0, 8)?, 29)?;
    block(&packets[1], position(9, 1, 8)?, 29)?;
    slot(&packets[2], 1, 7)?;
    assert_eq!(packets[2].as_bytes(), &[0, 1, 0, 36, 7, 41, 0, 0]);
    tick(&mut owner, 1)?;
    assert!(matches!(
        send(&mut owner, action(0, 2, 9, 1, 8)?)?,
        GameplayReport::Action {
            result: Ok(None),
            ..
        }
    ));
    assert_eq!(owner.queued_outputs(), 0);
    assert_eq!(owner.host().editor().revision(), 1);
    assert!(matches!(
        send(&mut owner, action(3, 3, 9, 1, 8)?)?,
        GameplayReport::Action {
            result: Ok(Some(_)),
            ..
        }
    ));
    let packets = drain(&mut owner);
    assert_eq!(packets.len(), 1);
    block(&packets[0], position(9, 1, 8)?, 17)?;
    assert_eq!(owner.host().editor().revision(), 2);
    assert_eq!(
        owner
            .host()
            .editor()
            .block(BlockPos { x: 9, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(count(&owner)?, 7);
    assert_eq!(owner.inventory_state(), 1);
    assert_eq!(owner.pending_ack(), Some(3));
    tick(&mut owner, 3)?;
    Ok(())
}

#[test]
fn all_six_faces_use_the_checked_adjacent_model_target() -> Result<(), String> {
    for (face, hit) in [
        (0, [10, 2, 10]),
        (1, [10, 0, 10]),
        (2, [10, 1, 11]),
        (3, [10, 1, 9]),
        (4, [11, 1, 10]),
        (5, [9, 1, 10]),
    ] {
        let mut owner = fixture_with_hit(
            limits(),
            29,
            Some(BlockPos {
                x: hit[0],
                y: hit[1],
                z: hit[2],
            }),
        )?;
        assert!(matches!(
            send(&mut owner, use_on(1, hit, face, 0, false)?)?,
            GameplayReport::Action {
                result: Ok(Some(_)),
                ..
            }
        ));
        assert_eq!(
            owner
                .host()
                .editor()
                .block(BlockPos { x: 10, y: 1, z: 10 })
                .map_err(show)?,
            BlockState(9)
        );
        assert_eq!(count(&owner)?, 7);
        let packets = drain(&mut owner);
        assert_eq!(packets.len(), 3);
        block(&packets[1], position(10, 1, 10)?, 29)?;
        slot(&packets[2], 1, 7)?;
    }
    Ok(())
}

#[test]
fn policy_model_and_stale_sequence_refusals_never_claim_action_success() -> Result<(), String> {
    for (hand, selected, border) in [(1, 0, false), (0, 8, false), (0, 0, true)] {
        let mut owner = fixture()?;
        if selected != 0 {
            send(&mut owner, ServerboundGameplay::SelectedSlot(selected))?;
            drain(&mut owner);
        }
        let before = observe(&owner)?;
        assert!(matches!(
            send(&mut owner, use_on(1, [9, 0, 8], 1, hand, border)?)?,
            GameplayReport::Action { result: Err(_), .. }
        ));
        assert_eq!(
            owner.host().editor().prepare_checkpoint().map_err(show)?,
            before.world
        );
        assert_eq!(count(&owner)?, 8);
        assert_eq!(owner.inventory_state(), 0);
        assert_eq!(owner.host().actor().map_err(show)?.revision, before.actor);
        let packets = drain(&mut owner);
        slot_at(
            packets.last().ok_or("slot")?,
            0,
            if selected == 0 { 8 } else { 0 },
            selected,
        )?;
        tick(&mut owner, 1)?;
        let before = observe(&owner)?;
        let value = use_on(0, [9, 0, 8], 1, 0, false)?;
        let mut negative = gameplay::encode_serverbound(&value, limits().gameplay)
            .map_err(show)?
            .as_bytes()
            .to_vec();
        negative.pop();
        negative.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0x0f]);
        assert!(matches!(
            owner.trusted_payload(value.id(), &negative),
            Err(GameplaySliceError::Gameplay(
                gameplay::GameplayError::InvalidSequence(-1)
            ))
        ));
        assert_eq!(observe(&owner)?, before);
        for sequence in [0, 1] {
            let value = use_on(sequence, [9, 0, 8], 1, 0, false)?;
            let payload = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
            assert!(matches!(
                owner.trusted_payload(value.id(), payload.as_bytes()),
                Err(GameplaySliceError::Sequence(_))
            ));
            assert_eq!(observe(&owner)?, before);
        }
    }
    let mut owner = fixture()?;
    let before = owner.host().editor().prepare_checkpoint().map_err(show)?;
    assert!(matches!(
        send(&mut owner, use_on(1, [9, 2, 8], 0, 0, false)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::TargetUnavailable),
            ..
        }
    ));
    assert_eq!(
        owner.host().editor().prepare_checkpoint().map_err(show)?,
        before
    );
    assert_eq!(count(&owner)?, 8);
    assert_eq!(owner.inventory_state(), 0);
    let packets = drain(&mut owner);
    block(&packets[0], position(9, 2, 8)?, 17)?;
    block(&packets[1], position(9, 1, 8)?, 17)?;
    slot(&packets[2], 0, 8)?;
    tick(&mut owner, 1)?;
    let mut owner = fixture()?;
    // Removing the actor's support is a model refusal, nevertheless a receipt.
    send(&mut owner, action(0, 1, 8, 0, 8)?)?;
    assert!(matches!(
        send(&mut owner, action(3, 2, 8, 0, 8)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::PlayerBody),
            ..
        }
    ));
    assert_eq!(count(&owner)?, 8);
    assert_eq!(owner.host().editor().revision(), 0);
    let packets = drain(&mut owner);
    block(&packets[0], position(8, 0, 8)?, 29)?;
    tick(&mut owner, 2)?;
    Ok(())
}

#[test]
fn stale_attempts_unavailable_targets_and_abort_preserve_world_but_defer_maximum_receipt()
-> Result<(), String> {
    let mut owner = fixture()?;
    send(&mut owner, action(0, 1, 9, 0, 8)?)?;
    for x in [8.25, 8.5, 8.75, 9.0] {
        send(
            &mut owner,
            ServerboundGameplay::Move(Movement {
                // Cross a cell boundary over actual trusted-server ticks.
                position: Some([x, 1.0, 8.0]),
                rotation: None,
                flags: 0,
            }),
        )?;
        if x < 9.0 {
            owner.tick().map_err(show)?;
            drain(&mut owner);
        }
    }
    assert!(matches!(
        send(&mut owner, action(3, 2, 9, 0, 8)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::Sequence(_)),
            ..
        }
    ));
    assert_eq!(owner.host().editor().revision(), 0);
    drain(&mut owner);
    tick(&mut owner, 2)?;
    let before_abort = observe(&owner)?;
    // A valid ABORT clears custody even when its unused target is outside this
    // chunk. It changes no world/inventory/position and grants no target access.
    assert!(matches!(
        send(&mut owner, action(2, 3, 30, 0, 8)?)?,
        GameplayReport::Action {
            result: Ok(None),
            ..
        }
    ));
    assert_eq!(
        owner.host().editor().prepare_checkpoint().map_err(show)?,
        before_abort.world
    );
    assert_eq!(owner.host().position(), before_abort.position);
    assert_eq!(
        owner.host().actor().map_err(show)?.revision,
        before_abort.actor
    );
    assert_eq!(count(&owner)?, before_abort.count);
    assert_eq!(owner.queued_outputs(), 0);
    assert_eq!(owner.pending_ack(), Some(3));
    assert_eq!(owner.accepted_inputs(), before_abort.inputs + 1);
    assert!(matches!(
        send(&mut owner, action(3, 4, 9, 0, 8)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::Sequence(
                ironleaf_integration::action_sequence::SequenceError::MissingAttempt
            )),
            ..
        }
    ));
    drain(&mut owner);
    tick(&mut owner, 4)?;
    assert!(matches!(
        send(&mut owner, action(0, 5, 30, 0, 8)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::TargetUnavailable),
            ..
        }
    ));
    assert_eq!(owner.queued_outputs(), 0);
    assert!(matches!(
        send(&mut owner, action(3, 6, 30, 0, 8)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::Sequence(_)),
            ..
        }
    ));
    tick(&mut owner, 6)?;
    let mut far = fixture()?;
    assert!(matches!(
        send(&mut far, action(0, 1, 15, 0, 8)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::TargetUnavailable),
            ..
        }
    ));
    assert_eq!(far.host().editor().revision(), 0);
    drain(&mut far);
    assert!(matches!(
        send(&mut far, action(3, 2, 15, 0, 8)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::Sequence(_)),
            ..
        }
    ));
    drain(&mut far);
    tick(&mut far, 2)?;
    assert!(matches!(
        send(&mut far, action(6, 3, 9, 0, 8)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::Sequence(_)),
            ..
        }
    ));
    drain(&mut far);
    tick(&mut far, 3)?;
    let mut owner = fixture()?;
    send(&mut owner, action(0, 1, 9, 0, 8)?)?;
    send(&mut owner, use_on(2, [9, 0, 8], 1, 0, false)?)?;
    drain(&mut owner);
    assert!(matches!(
        send(&mut owner, action(3, 3, 9, 0, 8)?)?,
        GameplayReport::Action {
            result: Err(ActionRefusal::Sequence(_)),
            ..
        }
    ));
    drain(&mut owner);
    tick(&mut owner, 3)?;
    assert_eq!(owner.host().editor().revision(), 1);
    assert_eq!(count(&owner)?, 7);
    Ok(())
}

#[test]
fn pending_teleport_requires_matching_id_and_actual_model_acceptance_with_fresh_retry()
-> Result<(), String> {
    let mut owner = fixture()?;
    assert_eq!(owner.queue_initial_position().map_err(show)?, 1);
    let before = observe(&owner)?;
    assert!(matches!(
        owner.queue_initial_position(),
        Err(GameplaySliceError::OutputPending)
    ));
    assert_eq!(observe(&owner)?, before);
    let packets = drain(&mut owner);
    assert_eq!(packets.len(), 1);
    assert_eq!(packets[0].id, 0x49);
    let correction = teleport::decode_correction(
        packets[0].as_bytes(),
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert_eq!(correction.id, 1);
    assert_eq!(correction.state.position, [8.0, 1.0, 8.0]);
    assert_eq!(correction.state.delta, [0.0; 3]);
    assert_eq!(correction.flags, 0);
    let mut before = observe(&owner)?;
    for value in [
        ServerboundGameplay::Move(Movement {
            position: None,
            rotation: None,
            flags: 0,
        }),
        ServerboundGameplay::SelectedSlot(8),
        action(0, 1, 9, 0, 8)?,
    ] {
        let payload = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
        let result = owner.trusted_payload(value.id(), payload.as_bytes());
        if matches!(value, ServerboundGameplay::Move(_)) {
            assert!(matches!(
                result,
                Ok(GameplayReport::DeferredMovement {
                    reason: ironleaf_host::gameplay_slice::MovementDeferral::AwaitingCorrection
                })
            ));
            before.inputs += 1;
        } else {
            assert!(matches!(result, Err(GameplaySliceError::PendingPosition)));
        }
        assert_eq!(observe(&owner)?, before);
    }
    assert!(ack(&mut owner, 2, [8.0, 1.0, 8.0], 0.0, 0.0).is_err());
    assert_eq!(observe(&owner)?, before);
    let mut malformed = teleport::encode_accept(
        TeleportAccept {
            id: 1,
            position: [8.0, 1.0, 8.0],
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?
    .as_bytes()
    .to_vec();
    malformed[1..9].copy_from_slice(&f64::NAN.to_be_bytes());
    assert!(owner.trusted_payload(0, &malformed).is_err());
    assert_eq!(observe(&owner)?, before);
    assert!(matches!(
        ack(&mut owner, 1, [12.0, 1.0, 8.0], 99.0, 99.0)?,
        GameplayReport::Teleport {
            result: Err(_),
            pending_id: Some(2)
        }
    ));
    assert_eq!(owner.host().position(), before.position);
    assert_eq!(owner.host().actor().map_err(show)?.revision, before.actor);
    assert_eq!(owner.rotation(), before.rotation);
    assert_eq!(owner.accepted_inputs(), before.inputs + 1);
    let packets = drain(&mut owner);
    let retry = teleport::decode_correction(
        packets[0].as_bytes(),
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert_eq!(retry.id, 2);
    assert_eq!(retry.state.position, [8.0, 1.0, 8.0]);
    let before = observe(&owner)?;
    assert!(ack(&mut owner, 1, [8.0, 1.0, 8.0], 0.0, 0.0).is_err());
    assert_eq!(observe(&owner)?, before);
    assert!(matches!(
        ack(&mut owner, 2, [8.25, 1.0, 8.0], 350.0, 99.0)?,
        GameplayReport::Teleport {
            result: Ok(_),
            pending_id: None
        }
    ));
    assert_eq!(owner.host().position(), [8.25, 1.0, 8.0]);
    assert_eq!(owner.rotation(), [350.0, 90.0]);
    assert_eq!(owner.pending_teleport(), None);
    assert_eq!(owner.queued_outputs(), 0);
    assert_eq!(owner.accepted_inputs(), before.inputs + 1);
    let before = observe(&owner)?;
    let bytes = teleport::encode_accept(
        TeleportAccept {
            id: 2,
            position: [8.25, 1.0, 8.0],
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert!(matches!(
        owner.trusted_payload(0, bytes.as_bytes()),
        Err(GameplaySliceError::Pending(
            TeleportPendingError::MissingPending
        ))
    ));
    assert_eq!(observe(&owner)?, before);
    Ok(())
}

#[test]
fn refused_joint_movement_queues_only_authoritative_absolute_correction() -> Result<(), String> {
    let mut owner = fixture()?;
    send(
        &mut owner,
        ServerboundGameplay::Move(Movement {
            position: None,
            rotation: Some([20.0, 30.0]),
            flags: 1,
        }),
    )?;
    let before = observe(&owner)?;
    assert!(matches!(
        send(
            &mut owner,
            ServerboundGameplay::Move(Movement {
                position: Some([12.0, 1.0, 8.0]),
                rotation: Some([99.0, 99.0]),
                flags: 3
            })
        )?,
        GameplayReport::Movement { result: Err(_), .. }
    ));
    assert_eq!(owner.host().position(), before.position);
    assert_eq!(owner.rotation(), before.rotation);
    assert_eq!(owner.flags(), 1);
    assert_eq!(owner.host().actor().map_err(show)?.revision, before.actor);
    let packets = drain(&mut owner);
    let correction = teleport::decode_correction(
        packets[0].as_bytes(),
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert_eq!(correction.state.position, before.position);
    assert_eq!(
        [correction.state.yaw, correction.state.pitch],
        before.rotation
    );
    assert_eq!(correction.state.delta, [0.0; 3]);
    assert_eq!(correction.flags, 0);
    assert_eq!(
        owner.network_input(packets[0].as_bytes()),
        Err(NetworkRefusal::AuthenticationUnavailable)
    );
    ack(&mut owner, correction.id, before.position, 20.0, 30.0)?;
    assert_eq!(owner.pending_teleport(), None);
    Ok(())
}

#[test]
fn output_preflight_backpressure_and_lifetime_quota_refuse_without_consuming_input()
-> Result<(), String> {
    let mut owner = fixture_with(
        GameplaySliceLimits {
            gameplay: GameplayLimits {
                maximum_payload_bytes: 11,
            },
            ..limits()
        },
        i32::MAX,
    )?;
    let before = observe(&owner)?;
    let value = action(0, 1, 9, 0, 8)?;
    let p = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
    assert!(matches!(
        owner.trusted_payload(value.id(), p.as_bytes()),
        Err(GameplaySliceError::Gameplay(_))
    ));
    assert_eq!(observe(&owner)?, before);
    let mut owner = fixture()?;
    send(&mut owner, use_on(1, [9, 0, 8], 1, 0, false)?)?;
    let before = observe(&owner)?;
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::OutputPending)
    ));
    assert!(owner.trusted_payload(0x29, &[]).is_err());
    assert_eq!(observe(&owner)?, before);
    drain(&mut owner);
    tick(&mut owner, 1)?;
    let mut owner = fixture()?;
    for sequence in 0..i32::from(MAXIMUM_INPUTS) {
        send(
            &mut owner,
            action(if sequence % 2 == 0 { 0 } else { 2 }, sequence, 9, 0, 8)?,
        )?;
    }
    assert_eq!(owner.accepted_inputs(), u32::from(MAXIMUM_INPUTS));
    let before = observe(&owner)?;
    let value = action(0, 256, 9, 0, 8)?;
    let p = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
    assert!(matches!(
        owner.trusted_payload(value.id(), p.as_bytes()),
        Err(GameplaySliceError::InputLimit)
    ));
    assert_eq!(observe(&owner)?, before);
    tick(&mut owner, 255)?;
    Ok(())
}
