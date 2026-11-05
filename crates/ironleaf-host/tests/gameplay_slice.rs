//! Original fictional payload/model fixtures; no network/authentication execution.
use ironleaf_host::{
    gameplay_slice::*,
    slice::{NetworkRefusal, SliceHost},
};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    gameplay::{self, GameplayLimits, Movement, PlayerAction, ServerboundGameplay, UseItemOn},
    gameplay_inventory::{InventoryLimits, InventoryPayload, decode_inventory_payload},
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::inventory::ItemId;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn fixture(limits: GameplaySliceLimits) -> Result<GameplaySlice, String> {
    fixture_mapped(limits, mapping()).map_err(show)
}
fn mapping() -> GameplayMapping {
    GameplayMapping {
        default_state: BlockState(2),
        fill_state: BlockState(9),
        default_id: 17,
        fill_id: 29,
        item: ItemId(23),
        item_id: 41,
    }
}
fn fixture_mapped(
    limits: GameplaySliceLimits,
    mapping: GameplayMapping,
) -> Result<GameplaySlice, GameplaySliceError> {
    let host = staged().map_err(|_| GameplaySliceError::ActorUnavailable)?;
    GameplaySlice::new(host, mapping, limits)
}
fn staged() -> Result<SliceHost, String> {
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
    let pair = initialize_survival_slice(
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
    SliceHost::new(pair, context, BlockState(9), ItemId(23)).map_err(show)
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
fn drain(owner: &mut GameplaySlice) -> Vec<OutputPacket> {
    let mut output = Vec::new();
    while let Some(packet) = owner.pop_output() {
        output.push(packet);
    }
    output
}
fn send(owner: &mut GameplaySlice, value: ServerboundGameplay) -> Result<GameplayReport, String> {
    let payload = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
    owner
        .trusted_payload(value.id(), payload.as_bytes())
        .map_err(show)
}

#[test]
fn initial_snapshot_selected_and_closed_network_have_explicit_custody() -> Result<(), String> {
    let mut owner = fixture(limits())?;
    assert!(matches!(
        owner.trusted_payload(0x21, &[0]),
        Err(GameplaySliceError::OutputPending)
    ));
    for input in [&[][..], &[0xff][..], &[0; 65][..]] {
        assert_eq!(
            owner.network_input(input),
            Err(NetworkRefusal::AuthenticationUnavailable)
        );
    }
    assert_eq!(owner.accepted_inputs(), 0);
    assert_eq!(owner.queued_outputs(), 2);
    let packets = drain(&mut owner);
    assert_eq!(
        packets.iter().map(|p| p.id).collect::<Vec<_>>(),
        [0x12, 0x6b]
    );
    match decode_inventory_payload(0x12, packets[0].as_bytes(), limits().inventory).map_err(show)? {
        InventoryPayload::Content(value) => {
            assert_eq!(value.state_id, 0);
            assert_eq!(value.slots[36].ok_or("slot36")?.count, 8);
            assert_eq!(value.slots[36].ok_or("slot36")?.item_id, 41);
            assert!(
                value
                    .slots
                    .iter()
                    .enumerate()
                    .all(|(i, s)| i == 36 || s.is_none())
            );
        }
        _ => return Err("snapshot".into()),
    }
    assert_eq!(packets[1].as_bytes(), &[0]);
    assert!(!owner.tick().map_err(show)?);
    Ok(())
}

#[test]
fn optional_movement_fields_retain_values_and_joint_refusal_preserves_metadata()
-> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    send(
        &mut owner,
        ServerboundGameplay::Move(Movement {
            position: Some([8.2, 1.0, 8.1]),
            rotation: Some([10.0, 20.0]),
            flags: 3,
        }),
    )?;
    assert_eq!(owner.host().position(), [8.2, 1.0, 8.1]);
    assert_eq!(owner.host().actor().map_err(show)?.revision, 0);
    send(
        &mut owner,
        ServerboundGameplay::Move(Movement {
            position: None,
            rotation: Some([11.0, 21.0]),
            flags: 1,
        }),
    )?;
    send(
        &mut owner,
        ServerboundGameplay::Move(Movement {
            position: None,
            rotation: None,
            flags: 0,
        }),
    )?;
    assert_eq!(owner.host().actor().map_err(show)?.revision, 0);
    assert_eq!(owner.rotation(), [11.0, 21.0]);
    match send(
        &mut owner,
        ServerboundGameplay::Move(Movement {
            position: Some([12.0, 1.0, 8.0]),
            rotation: Some([99.0, 99.0]),
            flags: 3,
        }),
    )? {
        GameplayReport::Movement {
            result: Err(refusal),
            ..
        } => assert_eq!(refusal.correction, [8.2, 1.0, 8.1]),
        other => return Err(format!("refusal: {other:?}")),
    }
    assert_eq!(owner.rotation(), [11.0, 21.0]);
    assert_eq!(owner.flags(), 0);
    assert_eq!(owner.host().actor().map_err(show)?.revision, 0);
    let before = owner.accepted_inputs();
    assert!(owner.trusted_payload(0x1e, &[0; 24]).is_err());
    assert_eq!(owner.accepted_inputs(), before);
    Ok(())
}

#[test]
fn selected_empty_hotbar_and_finite_input_allowance_do_not_fabricate_inventory()
-> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    send(&mut owner, ServerboundGameplay::SelectedSlot(8))?;
    assert_eq!(owner.selected(), 8);
    assert_eq!(owner.inventory_state(), 0);
    assert_eq!(drain(&mut owner)[0].as_bytes(), &[8]);
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[0]
            .ok_or("stack")?
            .count(),
        8
    );
    for _ in 1..MAXIMUM_INPUTS {
        send(
            &mut owner,
            ServerboundGameplay::Move(Movement {
                position: None,
                rotation: None,
                flags: 0,
            }),
        )?;
    }
    assert_eq!(owner.accepted_inputs(), u32::from(MAXIMUM_INPUTS));
    assert!(matches!(
        owner.trusted_payload(0x21, &[0]),
        Err(GameplaySliceError::InputLimit)
    ));
    assert_eq!(owner.host().actor().map_err(show)?.revision, 0);
    assert_eq!(owner.pending_ack(), None);
    Ok(())
}

#[test]
fn network_coordinate_roles_remain_closed_without_receipt_or_effects() -> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    let before = owner.host().editor().prepare_checkpoint().map_err(show)?;
    for value in [
        ServerboundGameplay::Action(PlayerAction {
            action: 0,
            packed_position: i64::MIN,
            face: 1,
            sequence: 0,
        }),
        ServerboundGameplay::Action(PlayerAction {
            action: 3,
            packed_position: 0,
            face: 1,
            sequence: i32::MAX,
        }),
        ServerboundGameplay::UseItemOn(UseItemOn {
            hand: 0,
            packed_position: i64::MAX,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        }),
    ] {
        let bytes = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
        assert_eq!(
            owner.network_input(bytes.as_bytes()),
            Err(NetworkRefusal::AuthenticationUnavailable)
        );
        assert_eq!(
            owner.host().editor().prepare_checkpoint().map_err(show)?,
            before
        );
        assert_eq!(owner.host().position(), [8.0, 1.0, 8.0]);
        assert_eq!(owner.host().actor().map_err(show)?.revision, 0);
        assert_eq!(
            owner.host().actor().map_err(show)?.inventory.slots()[0]
                .ok_or("stack")?
                .count(),
            8
        );
        assert_eq!(owner.accepted_inputs(), 0);
        assert_eq!(owner.queued_outputs(), 0);
        assert_eq!(owner.pending_ack(), None);
        assert!(!owner.tick().map_err(show)?);
    }
    Ok(())
}

#[test]
fn constructor_validates_controller_mapping_and_complete_initial_output_limits()
-> Result<(), String> {
    for mapping in [
        GameplayMapping {
            default_state: BlockState(99),
            ..mapping()
        },
        GameplayMapping {
            fill_state: BlockState(99),
            ..mapping()
        },
        GameplayMapping {
            item: ItemId(99),
            ..mapping()
        },
        GameplayMapping {
            default_id: -1,
            ..mapping()
        },
        GameplayMapping {
            fill_id: -1,
            ..mapping()
        },
        GameplayMapping {
            item_id: -1,
            ..mapping()
        },
        GameplayMapping {
            fill_id: 17,
            ..mapping()
        },
    ] {
        assert!(matches!(
            fixture_mapped(limits(), mapping),
            Err(GameplaySliceError::Mapping)
        ));
    }
    // One populated one-byte-ID stack replaces one empty slot: 50+3=53 bytes.
    let exact = GameplaySliceLimits {
        inventory: InventoryLimits {
            maximum_payload_bytes: 53,
        },
        ..limits()
    };
    let mut owner = fixture(exact)?;
    assert_eq!(drain(&mut owner)[0].as_bytes().len(), 53);
    for policy in [
        GameplaySliceLimits {
            inventory: InventoryLimits {
                maximum_payload_bytes: 52,
            },
            ..limits()
        },
        GameplaySliceLimits {
            inventory: InventoryLimits {
                maximum_payload_bytes: 513,
            },
            ..limits()
        },
        GameplaySliceLimits {
            gameplay: GameplayLimits {
                maximum_payload_bytes: 0,
            },
            ..limits()
        },
        GameplaySliceLimits {
            gameplay: GameplayLimits {
                maximum_payload_bytes: 65,
            },
            ..limits()
        },
    ] {
        assert!(fixture_mapped(policy, mapping()).is_err());
    }
    Ok(())
}

#[test]
fn correction_pending_defers_all_valid_movement_variants_without_custody_mutation()
-> Result<(), String> {
    let mut owner = fixture(limits())?;
    drain(&mut owner);
    send(
        &mut owner,
        ServerboundGameplay::Move(Movement {
            position: Some([100.0, 1.0, 8.0]),
            rotation: None,
            flags: 0,
        }),
    )?;
    drain(&mut owner);
    let pending = owner.pending_teleport().ok_or("correction")?.id();
    let position = owner.host().position();
    let actor = owner.host().actor().map_err(show)?.revision;
    let world = owner.host().editor().revision();
    let rotation = owner.rotation();
    let flags = owner.flags();
    let inputs = owner.accepted_inputs();
    for movement in [
        Movement {
            position: None,
            rotation: None,
            flags: 1,
        },
        Movement {
            position: Some([8.25, 1.0, 8.0]),
            rotation: None,
            flags: 0,
        },
        Movement {
            position: None,
            rotation: Some([20.0, 40.0]),
            flags: 0,
        },
        Movement {
            position: Some([8.25, 1.0, 8.0]),
            rotation: Some([20.0, 40.0]),
            flags: 0,
        },
    ] {
        assert!(matches!(
            send(&mut owner, ServerboundGameplay::Move(movement))?,
            GameplayReport::DeferredMovement {
                reason: MovementDeferral::AwaitingCorrection
            }
        ));
        assert_eq!(owner.host().position(), position);
        assert_eq!(owner.host().actor().map_err(show)?.revision, actor);
        assert_eq!(owner.host().editor().revision(), world);
        assert_eq!(owner.rotation(), rotation);
        assert_eq!(owner.flags(), flags);
        assert_eq!(
            owner.pending_teleport().ok_or("retained correction")?.id(),
            pending
        );
        assert_eq!(owner.queued_outputs(), 0);
        assert_eq!(owner.pending_ack(), None);
    }
    assert_eq!(owner.accepted_inputs(), inputs + 4);
    assert!(matches!(
        owner.trusted_payload(0x21, &[4]),
        Err(GameplaySliceError::Gameplay(_))
    ));
    assert!(matches!(
        owner.trusted_payload(0x1e, &[0]),
        Err(GameplaySliceError::Gameplay(_))
    ));
    assert!(matches!(
        owner.trusted_payload(ServerboundGameplay::SelectedSlot(0).id(), &[0, 0]),
        Err(GameplaySliceError::PendingPosition)
    ));
    let nonfinite = [
        f64::NAN.to_be_bytes().as_slice(),
        1.0_f64.to_be_bytes().as_slice(),
        8.0_f64.to_be_bytes().as_slice(),
        &[0],
    ]
    .concat();
    assert!(matches!(
        owner.trusted_payload(0x1e, &nonfinite),
        Err(GameplaySliceError::Gameplay(_))
    ));
    assert_eq!(owner.accepted_inputs(), inputs + 4);
    Ok(())
}
