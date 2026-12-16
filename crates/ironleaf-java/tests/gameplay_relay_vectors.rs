//! Parent-relayed source-derived synthetic frames; no oracle, client capture or
//! reference implementation import. Packed (1,64,2) is only one literal association;
//! no general bit-offset rule or coordinate decoder is inferred.
use ironleaf_java::{
    gameplay::{self, *},
    gameplay_inventory::{self, *},
};
use ironleaf_wire::frame::{FrameLimits, Packet, decode_uncompressed, encode_uncompressed};
#[derive(Clone, Copy)]
enum Role {
    Serverbound,
    Clientbound,
    Inventory,
    Unsupported,
}
struct Vector {
    name: &'static str,
    role: Role,
    hex: &'static str,
}
const VECTORS: [Vector; 19] = [
    Vector {
        name: "status_both",
        role: Role::Serverbound,
        hex: "022103",
    },
    Vector {
        name: "position_ground",
        role: Role::Serverbound,
        hex: "1a1e3fe00000000000004050000000000000bfe000000000000001",
    },
    Vector {
        name: "rotation_collision",
        role: Role::Serverbound,
        hex: "0a2042b40000c1f0000002",
    },
    Vector {
        name: "position_rotation_both",
        role: Role::Serverbound,
        hex: "221f3fe00000000000004050000000000000bfe000000000000042b40000c1f0000003",
    },
    Vector {
        name: "stop_up_seq128",
        role: Role::Serverbound,
        hex: "0d29030000004000002040018001",
    },
    Vector {
        name: "use_on_seq1",
        role: Role::Serverbound,
        hex: "1a42000000004000002040013f0000003f8000003f000000000001",
    },
    Vector {
        name: "use_on_border_seq128",
        role: Role::Serverbound,
        hex: "1b42000000004000002040013f0000003f8000003f00000000018001",
    },
    Vector {
        name: "select_hotbar8",
        role: Role::Serverbound,
        hex: "03360008",
    },
    Vector {
        name: "ack_seq128",
        role: Role::Clientbound,
        hex: "03048001",
    },
    Vector {
        name: "block_update_air",
        role: Role::Clientbound,
        hex: "0a08000000400000204000",
    },
    Vector {
        name: "slot_empty",
        role: Role::Inventory,
        hex: "06140001002400",
    },
    Vector {
        name: "slot_fixture_item5",
        role: Role::Inventory,
        hex: "09140001002401050000",
    },
    Vector {
        name: "slot_stone",
        role: Role::Inventory,
        hex: "09140001002401010000",
    },
    Vector {
        name: "raw_inventory_empty",
        role: Role::Unsupported,
        hex: "036e0000",
    },
    Vector {
        name: "held_hotbar0",
        role: Role::Inventory,
        hex: "026b00",
    },
    Vector {
        name: "cursor_empty",
        role: Role::Unsupported,
        hex: "026200",
    },
    Vector {
        name: "snapshot_empty",
        role: Role::Inventory,
        hex: "331200012e0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    },
    Vector {
        name: "snapshot_fixture_item5",
        role: Role::Inventory,
        hex: "361200012e0000000000000000000000000000000000000000000000000000000000000000000000000105000000000000000000000000",
    },
    Vector {
        name: "snapshot_stone",
        role: Role::Inventory,
        hex: "361200012e0000000000000000000000000000000000000000000000000000000000000000000000000101000000000000000000000000",
    },
];
const PACKED_LITERAL: i64 = 0x0000_0040_0000_2040;
fn frames() -> FrameLimits {
    FrameLimits {
        maximum_body_bytes: 513,
        maximum_length_prefix_bytes: 5,
    }
}
fn gameplay_limits() -> GameplayLimits {
    GameplayLimits {
        maximum_payload_bytes: 64,
    }
}
fn inventory_limits() -> InventoryLimits {
    InventoryLimits {
        maximum_payload_bytes: 512,
    }
}
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn bytes(hex: &str) -> Result<Vec<u8>, String> {
    if !hex.is_ascii() || !hex.len().is_multiple_of(2) || hex.len() > 128 {
        return Err("invalid finite vector".into());
    }
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let text = core::str::from_utf8(pair).map_err(show)?;
            u8::from_str_radix(text, 16).map_err(show)
        })
        .collect()
}
fn exact_frame(raw: &[u8]) -> Result<Packet<'_>, String> {
    let packet = decode_uncompressed(raw, frames())
        .map_err(show)?
        .ok_or("incomplete vector")?;
    if packet.consumed != raw.len() {
        return Err("trailing frame input".into());
    }
    Ok(packet)
}
fn expected_server(name: &str, value: &ServerboundGameplay) -> Result<(), String> {
    match (name, value) {
        ("status_both", ServerboundGameplay::Move(v)) => {
            assert_eq!(v.position, None);
            assert_eq!(v.rotation, None);
            assert_eq!(v.flags, 3);
        }
        ("position_ground", ServerboundGameplay::Move(v)) => {
            assert_eq!(v.position, Some([0.5, 64.0, -0.5]));
            assert_eq!(v.rotation, None);
            assert_eq!(v.flags, 1);
        }
        ("rotation_collision", ServerboundGameplay::Move(v)) => {
            assert_eq!(v.position, None);
            assert_eq!(v.rotation, Some([90.0, -30.0]));
            assert_eq!(v.flags, 2);
        }
        ("position_rotation_both", ServerboundGameplay::Move(v)) => {
            assert_eq!(v.position, Some([0.5, 64.0, -0.5]));
            assert_eq!(v.rotation, Some([90.0, -30.0]));
            assert_eq!(v.flags, 3);
        }
        ("stop_up_seq128", ServerboundGameplay::Action(v)) => {
            assert_eq!(
                *v,
                PlayerAction {
                    action: 3,
                    packed_position: PACKED_LITERAL,
                    face: 1,
                    sequence: 128
                }
            );
        }
        ("use_on_seq1" | "use_on_border_seq128", ServerboundGameplay::UseItemOn(v)) => {
            assert_eq!(v.hand, 0);
            assert_eq!(v.packed_position, PACKED_LITERAL);
            assert_eq!(v.face, 1);
            assert_eq!(v.relative_hit, [0.5, 1.0, 0.5]);
            assert!(!v.inside);
            assert_eq!(v.world_border_hit, name == "use_on_border_seq128");
            assert_eq!(v.sequence, if name == "use_on_seq1" { 1 } else { 128 });
        }
        ("select_hotbar8", ServerboundGameplay::SelectedSlot(v)) => assert_eq!(*v, 8),
        _ => return Err(format!("unexpected serverbound role: {name}")),
    }
    Ok(())
}
fn expected_client(name: &str, value: &ClientboundGameplay) -> Result<(), String> {
    match (name, value) {
        ("ack_seq128", ClientboundGameplay::Acknowledgement(v)) => assert_eq!(*v, 128),
        (
            "block_update_air",
            ClientboundGameplay::BlockUpdate {
                packed_position,
                state_id,
            },
        ) => {
            assert_eq!(*packed_position, PACKED_LITERAL);
            assert_eq!(*state_id, 0);
        }
        _ => return Err(format!("unexpected clientbound role: {name}")),
    }
    Ok(())
}
fn expected_inventory(name: &str, value: &InventoryPayload) -> Result<(), String> {
    match (name, value) {
        ("held_hotbar0", InventoryPayload::Selected(v)) => assert_eq!(*v, 0),
        ("slot_empty" | "slot_fixture_item5" | "slot_stone", InventoryPayload::Slot(v)) => {
            assert_eq!(v.state_id, 1);
            assert_eq!(v.slot, 36);
            let expected = match name {
                "slot_empty" => None,
                "slot_fixture_item5" => Some(InventoryStack {
                    count: 1,
                    item_id: 5,
                    damage: None,
                }),
                _ => Some(InventoryStack {
                    count: 1,
                    item_id: 1,
                    damage: None,
                }),
            };
            assert_eq!(v.stack, expected);
        }
        (
            "snapshot_empty" | "snapshot_fixture_item5" | "snapshot_stone",
            InventoryPayload::Content(v),
        ) => {
            assert_eq!(v.state_id, 1);
            assert_eq!(v.slots.len(), 46);
            let expected = match name {
                "snapshot_empty" => None,
                "snapshot_fixture_item5" => Some(InventoryStack {
                    count: 1,
                    item_id: 5,
                    damage: None,
                }),
                _ => Some(InventoryStack {
                    count: 1,
                    item_id: 1,
                    damage: None,
                }),
            };
            for (index, slot) in v.slots.iter().enumerate() {
                assert_eq!(*slot, if index == 36 { expected } else { None });
            }
        }
        _ => return Err(format!("unexpected inventory role: {name}")),
    }
    Ok(())
}

#[test]
fn nineteen_parent_frames_retain_supported_and_unknown_payload_roles() -> Result<(), String> {
    let mut unsupported = 0;
    for vector in &VECTORS {
        let raw = bytes(vector.hex)?;
        let packet = exact_frame(&raw)?;
        assert_eq!(
            encode_uncompressed(packet.id, packet.payload, frames()).map_err(show)?,
            raw,
            "{}",
            vector.name
        );
        let encoded = match vector.role {
            Role::Serverbound => {
                let value =
                    gameplay::decode_serverbound(packet.id, packet.payload, gameplay_limits())
                        .map_err(show)?;
                expected_server(vector.name, &value)?;
                assert_eq!(value.id(), packet.id);
                gameplay::encode_serverbound(&value, gameplay_limits())
                    .map_err(show)?
                    .as_bytes()
                    .to_vec()
            }
            Role::Clientbound => {
                let value =
                    gameplay::decode_clientbound(packet.id, packet.payload, gameplay_limits())
                        .map_err(show)?;
                expected_client(vector.name, &value)?;
                assert_eq!(value.id(), packet.id);
                gameplay::encode_clientbound(&value, gameplay_limits())
                    .map_err(show)?
                    .as_bytes()
                    .to_vec()
            }
            Role::Inventory => {
                let value = gameplay_inventory::decode_inventory_payload(
                    packet.id,
                    packet.payload,
                    inventory_limits(),
                )
                .map_err(show)?;
                expected_inventory(vector.name, &value)?;
                assert_eq!(value.id(), packet.id);
                gameplay_inventory::encode_inventory_payload(&value, inventory_limits())
                    .map_err(show)?
            }
            Role::Unsupported => {
                unsupported += 1;
                let expected = match vector.name {
                    "raw_inventory_empty" => {
                        assert_eq!(packet.id, 0x6e);
                        &[0, 0][..]
                    }
                    "cursor_empty" => {
                        assert_eq!(packet.id, 0x62);
                        &[0][..]
                    }
                    _ => return Err("unsupported vector name".into()),
                };
                assert_eq!(packet.payload, expected);
                assert_eq!(
                    gameplay::decode_clientbound(packet.id, packet.payload, gameplay_limits())
                        .err(),
                    Some(GameplayError::UnknownPacketId(packet.id))
                );
                assert_eq!(
                    gameplay_inventory::decode_inventory_payload(
                        packet.id,
                        packet.payload,
                        inventory_limits()
                    )
                    .err(),
                    Some(InventoryCodecError::UnknownPacketId(packet.id))
                );
                // The frame envelope alone can roundtrip opaque bytes; this does
                // not add a payload codec or infer either incomplete layout.
                packet.payload.to_vec()
            }
        };
        assert_eq!(
            encode_uncompressed(packet.id, &encoded, frames()).map_err(show)?,
            raw,
            "{}",
            vector.name
        );
    }
    assert_eq!(unsupported, 2);
    Ok(())
}

#[test]
fn every_relay_transport_prefix_is_incomplete_and_extra_frame_input_stays_separate()
-> Result<(), String> {
    for vector in &VECTORS {
        let raw = bytes(vector.hex)?;
        for end in 0..raw.len() {
            assert!(
                decode_uncompressed(&raw[..end], frames())
                    .map_err(show)?
                    .is_none(),
                "{} prefix {end}",
                vector.name
            );
        }
        let mut joined = raw.clone();
        joined.extend_from_slice(&[2, 0x21, 0]);
        let first = decode_uncompressed(&joined, frames())
            .map_err(show)?
            .ok_or("missing first")?;
        assert_eq!(first.consumed, raw.len());
        assert_eq!(first.payload, &raw[2..]);
        assert_eq!(
            exact_frame(&joined).err().as_deref(),
            Some("trailing frame input")
        );
        let second = exact_frame(&joined[first.consumed..])?;
        assert_eq!(second.id, 0x21);
        assert_eq!(second.payload, &[0]);
    }
    Ok(())
}

#[test]
fn supported_relay_payloads_reject_trailing_bytes_inside_adjusted_frame() -> Result<(), String> {
    for vector in &VECTORS {
        let raw = bytes(vector.hex)?;
        let packet = exact_frame(&raw)?;
        let mut payload = packet.payload.to_vec();
        payload.push(0);
        let enlarged = encode_uncompressed(packet.id, &payload, frames()).map_err(show)?;
        let complete = exact_frame(&enlarged)?;
        match vector.role {
            Role::Serverbound => assert_eq!(
                gameplay::decode_serverbound(complete.id, complete.payload, gameplay_limits())
                    .err(),
                Some(GameplayError::TrailingPayload),
                "{}",
                vector.name
            ),
            Role::Clientbound => assert_eq!(
                gameplay::decode_clientbound(complete.id, complete.payload, gameplay_limits())
                    .err(),
                Some(GameplayError::TrailingPayload),
                "{}",
                vector.name
            ),
            Role::Inventory => assert_eq!(
                gameplay_inventory::decode_inventory_payload(
                    complete.id,
                    complete.payload,
                    inventory_limits()
                )
                .err(),
                Some(InventoryCodecError::TrailingPayload),
                "{}",
                vector.name
            ),
            Role::Unsupported => {
                assert_eq!(
                    gameplay::decode_clientbound(complete.id, complete.payload, gameplay_limits())
                        .err(),
                    Some(GameplayError::UnknownPacketId(complete.id))
                );
                assert_eq!(
                    gameplay_inventory::decode_inventory_payload(
                        complete.id,
                        complete.payload,
                        inventory_limits()
                    )
                    .err(),
                    Some(InventoryCodecError::UnknownPacketId(complete.id))
                );
            }
        }
    }
    Ok(())
}
