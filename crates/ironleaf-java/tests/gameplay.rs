//! Original finite vectors for M62 relayed layouts, not captured client traffic.
use ironleaf_java::gameplay::*;
use ironleaf_wire::{WireError, primitive::encode_varint};
fn limits() -> GameplayLimits {
    GameplayLimits {
        maximum_payload_bytes: 64,
    }
}
fn show(error: GameplayError) -> String {
    format!("{error:?}")
}
fn raw_varint(value: i32) -> Vec<u8> {
    let (bytes, length) = encode_varint(value);
    bytes[..length].to_vec()
}
fn use_packet() -> ServerboundGameplay {
    ServerboundGameplay::UseItemOn(UseItemOn {
        hand: 0,
        packed_position: i64::MIN,
        face: 0,
        relative_hit: [-0.0, 0.5, 1.0],
        inside: false,
        world_border_hit: true,
        sequence: 0,
    })
}
fn action_packet() -> ServerboundGameplay {
    ServerboundGameplay::Action(PlayerAction {
        action: 0,
        packed_position: 0,
        face: 0,
        sequence: 0,
    })
}

#[test]
fn movement_four_roles_have_exact_order_and_retain_missing_fields() -> Result<(), String> {
    for (position, rotation, id, length) in [
        (Some([-0.0, -1.25, f64::from_bits(1)]), None, 0x1e, 25),
        (
            Some([-0.0, -1.25, f64::from_bits(1)]),
            Some([-0.0, f32::MAX]),
            0x1f,
            33,
        ),
        (None, Some([-0.0, f32::MAX]), 0x20, 9),
        (None, None, 0x21, 1),
    ] {
        for flags in 0..=3 {
            let value = ServerboundGameplay::Move(Movement {
                position,
                rotation,
                flags,
            });
            assert_eq!(value.id(), id);
            let raw = encode_serverbound(&value, limits()).map_err(show)?;
            assert_eq!(raw.as_bytes().len(), length);
            let mut exact = Vec::new();
            if let Some(p) = position {
                for v in p {
                    exact.extend_from_slice(&v.to_bits().to_be_bytes());
                }
            }
            if let Some(p) = rotation {
                for v in p {
                    exact.extend_from_slice(&v.to_bits().to_be_bytes());
                }
            }
            exact.push(flags);
            assert_eq!(raw.as_bytes(), exact);
            let decoded = decode_serverbound(id, raw.as_bytes(), limits()).map_err(show)?;
            let ServerboundGameplay::Move(decoded) = decoded else {
                return Err("movement role".into());
            };
            assert_eq!(
                decoded.position.map(|p| p.map(f64::to_bits)),
                position.map(|p| p.map(f64::to_bits))
            );
            assert_eq!(
                decoded.rotation.map(|p| p.map(f32::to_bits)),
                rotation.map(|p| p.map(f32::to_bits))
            );
            assert_eq!(decoded.flags, flags);
        }
    }
    Ok(())
}

#[test]
fn actions_preserve_new_enum_face_sequence_and_opaque_signed_position() -> Result<(), String> {
    for action in 0..=8 {
        for face in 0..=5 {
            for sequence in [0, 127, 128, i32::MAX] {
                for packed_position in [i64::MIN, -1, i64::MAX] {
                    let value = ServerboundGameplay::Action(PlayerAction {
                        action,
                        packed_position,
                        face,
                        sequence,
                    });
                    assert_eq!(value.id(), 0x29);
                    let raw = encode_serverbound(&value, limits()).map_err(show)?;
                    let mut exact = vec![action];
                    exact.extend_from_slice(&packed_position.to_be_bytes());
                    exact.push(face);
                    exact.extend(raw_varint(sequence));
                    assert_eq!(raw.as_bytes(), exact);
                    assert_eq!(
                        decode_serverbound(0x29, raw.as_bytes(), limits()).map_err(show)?,
                        value
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn use_on_orders_hand_position_face_hit_two_booleans_and_sequence() -> Result<(), String> {
    for hand in 0..=1 {
        for face in 0..=5 {
            for inside in [false, true] {
                for world_border_hit in [false, true] {
                    let value = ServerboundGameplay::UseItemOn(UseItemOn {
                        hand,
                        packed_position: i64::MIN,
                        face,
                        relative_hit: [-0.0, 0.5, 1.0],
                        inside,
                        world_border_hit,
                        sequence: i32::MAX,
                    });
                    assert_eq!(value.id(), 0x42);
                    let raw = encode_serverbound(&value, limits()).map_err(show)?;
                    let mut exact = vec![hand];
                    exact.extend_from_slice(&i64::MIN.to_be_bytes());
                    exact.push(face);
                    for v in [-0.0f32, 0.5, 1.0] {
                        exact.extend_from_slice(&v.to_bits().to_be_bytes());
                    }
                    exact.extend([u8::from(inside), u8::from(world_border_hit)]);
                    exact.extend(raw_varint(i32::MAX));
                    assert_eq!(raw.as_bytes(), exact);
                    let decoded =
                        decode_serverbound(0x42, raw.as_bytes(), limits()).map_err(show)?;
                    assert_eq!(decoded, value);
                    let ServerboundGameplay::UseItemOn(v) = decoded else {
                        return Err("use role".into());
                    };
                    assert_eq!(v.relative_hit[0].to_bits(), (-0.0f32).to_bits());
                }
            }
        }
    }
    Ok(())
}

#[test]
fn acknowledgements_block_updates_and_signed_slot_bytes_are_directional() -> Result<(), String> {
    for sequence in [0, 127, 128, i32::MAX] {
        let value = ClientboundGameplay::Acknowledgement(sequence);
        assert_eq!(value.id(), 0x04);
        let raw = encode_clientbound(&value, limits()).map_err(show)?;
        assert_eq!(raw.as_bytes(), raw_varint(sequence));
        assert_eq!(
            decode_clientbound(0x04, raw.as_bytes(), limits()).map_err(show)?,
            value
        );
    }
    for packed_position in [i64::MIN, -1, 0, i64::MAX] {
        for state_id in [0, 128, i32::MAX] {
            let value = ClientboundGameplay::BlockUpdate {
                packed_position,
                state_id,
            };
            assert_eq!(value.id(), 0x08);
            let raw = encode_clientbound(&value, limits()).map_err(show)?;
            let mut exact = packed_position.to_be_bytes().to_vec();
            exact.extend(raw_varint(state_id));
            assert_eq!(raw.as_bytes(), exact);
            assert_eq!(
                decode_clientbound(0x08, raw.as_bytes(), limits()).map_err(show)?,
                value
            );
        }
    }
    for slot in 0..=8 {
        let value = ServerboundGameplay::SelectedSlot(slot);
        assert_eq!(value.id(), 0x36);
        let raw = encode_serverbound(&value, limits()).map_err(show)?;
        assert_eq!(raw.as_bytes(), slot.to_be_bytes());
        assert_eq!(
            decode_serverbound(0x36, raw.as_bytes(), limits()).map_err(show)?,
            value
        );
    }
    for slot in [i16::MIN, -1, 9, i16::MAX] {
        assert_eq!(
            decode_serverbound(0x36, &slot.to_be_bytes(), limits()).err(),
            Some(GameplayError::InvalidSlot(slot))
        );
        assert_eq!(
            encode_serverbound(&ServerboundGameplay::SelectedSlot(slot), limits()).err(),
            Some(GameplayError::InvalidSlot(slot))
        );
    }
    assert_eq!(
        decode_serverbound(0x04, &[0], limits()).err(),
        Some(GameplayError::UnknownPacketId(0x04))
    );
    assert_eq!(
        decode_clientbound(0x36, &[0, 0], limits()).err(),
        Some(GameplayError::UnknownPacketId(0x36))
    );
    Ok(())
}

#[test]
fn every_varint_field_rejects_nonminimal_and_negative_semantic_values() -> Result<(), String> {
    for (value, offsets) in [
        (action_packet(), vec![0, 10]),
        (use_packet(), vec![0, 9, 24]),
    ] {
        let raw = encode_serverbound(&value, limits()).map_err(show)?;
        for offset in offsets {
            let mut bad = raw.as_bytes().to_vec();
            bad.splice(offset..offset + 1, [0x80, 0]);
            assert_eq!(
                decode_serverbound(value.id(), &bad, limits()).err(),
                Some(GameplayError::NonCanonicalVarInt)
            );
        }
    }
    for (value, offset) in [
        (ClientboundGameplay::Acknowledgement(0), 0),
        (
            ClientboundGameplay::BlockUpdate {
                packed_position: 0,
                state_id: 0,
            },
            8,
        ),
    ] {
        let raw = encode_clientbound(&value, limits()).map_err(show)?;
        let mut bad = raw.as_bytes().to_vec();
        bad.splice(offset..offset + 1, [0x80, 0]);
        assert_eq!(
            decode_clientbound(value.id(), &bad, limits()).err(),
            Some(GameplayError::NonCanonicalVarInt)
        );
    }
    for (offset, expected) in [
        (0, GameplayError::InvalidAction(-1)),
        (10, GameplayError::InvalidSequence(-1)),
    ] {
        let mut raw = encode_serverbound(&action_packet(), limits())
            .map_err(show)?
            .as_bytes()
            .to_vec();
        raw.splice(offset..offset + 1, raw_varint(-1));
        assert_eq!(
            decode_serverbound(0x29, &raw, limits()).err(),
            Some(expected)
        );
    }
    for (offset, expected) in [
        (0, GameplayError::InvalidHand(-1)),
        (9, GameplayError::InvalidFace(-1)),
        (24, GameplayError::InvalidSequence(-1)),
    ] {
        let mut raw = encode_serverbound(&use_packet(), limits())
            .map_err(show)?
            .as_bytes()
            .to_vec();
        raw.splice(offset..offset + 1, raw_varint(-1));
        assert_eq!(
            decode_serverbound(0x42, &raw, limits()).err(),
            Some(expected)
        );
    }
    assert_eq!(
        decode_clientbound(0x04, &raw_varint(-1), limits()).err(),
        Some(GameplayError::InvalidSequence(-1))
    );
    let mut raw = vec![0; 8];
    raw.extend(raw_varint(-1));
    assert_eq!(
        decode_clientbound(0x08, &raw, limits()).err(),
        Some(GameplayError::InvalidStateId(-1))
    );
    assert_eq!(
        encode_clientbound(&ClientboundGameplay::Acknowledgement(-1), limits()).err(),
        Some(GameplayError::InvalidSequence(-1))
    );
    assert_eq!(
        encode_clientbound(
            &ClientboundGameplay::BlockUpdate {
                packed_position: 0,
                state_id: -1
            },
            limits()
        )
        .err(),
        Some(GameplayError::InvalidStateId(-1))
    );
    Ok(())
}

#[test]
fn enum_flags_and_boolean_bytes_reject_unrepresented_values() -> Result<(), String> {
    for bad in [4, 255] {
        let value = ServerboundGameplay::Move(Movement {
            position: None,
            rotation: None,
            flags: bad,
        });
        assert_eq!(
            encode_serverbound(&value, limits()).err(),
            Some(GameplayError::InvalidFlags(bad))
        );
        assert_eq!(
            decode_serverbound(0x21, &[bad], limits()).err(),
            Some(GameplayError::InvalidFlags(bad))
        );
    }
    for (offset, bad, expected) in [
        (0, 9, GameplayError::InvalidAction(9)),
        (9, 6, GameplayError::InvalidFace(6)),
        (9, 255, GameplayError::InvalidFace(255)),
    ] {
        let mut raw = encode_serverbound(&action_packet(), limits())
            .map_err(show)?
            .as_bytes()
            .to_vec();
        raw[offset] = bad;
        assert_eq!(
            decode_serverbound(0x29, &raw, limits()).err(),
            Some(expected)
        );
    }
    for (offset, bad, expected) in [
        (0, 2, GameplayError::InvalidHand(2)),
        (9, 6, GameplayError::InvalidFace(6)),
        (22, 2, GameplayError::InvalidBoolean(2)),
        (23, 255, GameplayError::InvalidBoolean(255)),
    ] {
        let mut raw = encode_serverbound(&use_packet(), limits())
            .map_err(show)?
            .as_bytes()
            .to_vec();
        raw[offset] = bad;
        assert_eq!(
            decode_serverbound(0x42, &raw, limits()).err(),
            Some(expected)
        );
    }
    for value in [
        ServerboundGameplay::Action(PlayerAction {
            action: 9,
            packed_position: 0,
            face: 0,
            sequence: 0,
        }),
        ServerboundGameplay::Action(PlayerAction {
            action: 0,
            packed_position: 0,
            face: 6,
            sequence: 0,
        }),
        ServerboundGameplay::UseItemOn(UseItemOn {
            hand: 2,
            packed_position: 0,
            face: 0,
            relative_hit: [0.0; 3],
            inside: false,
            world_border_hit: false,
            sequence: 0,
        }),
    ] {
        assert!(encode_serverbound(&value, limits()).is_err());
    }
    Ok(())
}

#[test]
fn all_scalar_axes_reject_nonfinite_and_hit_outside_original_unit_policy() -> Result<(), String> {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for axis in 0..3 {
            let mut p = [0.0; 3];
            p[axis] = bad;
            let value = ServerboundGameplay::Move(Movement {
                position: Some(p),
                rotation: None,
                flags: 0,
            });
            assert_eq!(
                encode_serverbound(&value, limits()).err(),
                Some(GameplayError::NonFinitePosition)
            );
            let mut raw = vec![0; 25];
            raw[axis * 8..axis * 8 + 8].copy_from_slice(&bad.to_bits().to_be_bytes());
            assert_eq!(
                decode_serverbound(0x1e, &raw, limits()).err(),
                Some(GameplayError::NonFinitePosition)
            );
        }
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for axis in 0..2 {
            let mut p = [0.0; 2];
            p[axis] = bad;
            let value = ServerboundGameplay::Move(Movement {
                position: None,
                rotation: Some(p),
                flags: 0,
            });
            assert_eq!(
                encode_serverbound(&value, limits()).err(),
                Some(GameplayError::NonFiniteRotation)
            );
            let mut raw = vec![0; 9];
            raw[axis * 4..axis * 4 + 4].copy_from_slice(&bad.to_bits().to_be_bytes());
            assert_eq!(
                decode_serverbound(0x20, &raw, limits()).err(),
                Some(GameplayError::NonFiniteRotation)
            );
        }
    }
    for valid in [
        -0.5f32,
        -0.25,
        0.0,
        0.5,
        1.0,
        1.25,
        1.5,
        -f32::from_bits(1),
        f32::from_bits(1.0f32.to_bits() + 1),
    ] {
        for axis in 0..3 {
            let mut packet = use_packet();
            if let ServerboundGameplay::UseItemOn(ref mut inner) = packet {
                inner.relative_hit[axis] = valid;
            }
            let encoded = encode_serverbound(&packet, limits()).map_err(show)?;
            assert_eq!(
                decode_serverbound(0x42, encoded.as_bytes(), limits()),
                Ok(packet)
            );
        }
    }
    for (bad, expected) in [
        (f32::NAN, GameplayError::NonFiniteHit),
        (f32::INFINITY, GameplayError::NonFiniteHit),
        (f32::NEG_INFINITY, GameplayError::NonFiniteHit),
        (-0.500001f32, GameplayError::HitOutsideUnit),
        (1.500001f32, GameplayError::HitOutsideUnit),
    ] {
        for axis in 0..3 {
            let mut raw = encode_serverbound(&use_packet(), limits())
                .map_err(show)?
                .as_bytes()
                .to_vec();
            raw[10 + axis * 4..14 + axis * 4].copy_from_slice(&bad.to_bits().to_be_bytes());
            assert_eq!(
                decode_serverbound(0x42, &raw, limits()).err(),
                Some(expected)
            );
            let mut relative_hit = [0.0; 3];
            relative_hit[axis] = bad;
            let value = ServerboundGameplay::UseItemOn(UseItemOn {
                hand: 0,
                packed_position: 0,
                face: 0,
                relative_hit,
                inside: false,
                world_border_hit: false,
                sequence: 0,
            });
            assert_eq!(encode_serverbound(&value, limits()).err(), Some(expected));
        }
    }
    Ok(())
}

#[test]
fn all_layouts_require_complete_payload_and_hard_caller_caps() -> Result<(), String> {
    let server = [
        ServerboundGameplay::Move(Movement {
            position: Some([0.0; 3]),
            rotation: None,
            flags: 0,
        }),
        ServerboundGameplay::Move(Movement {
            position: Some([0.0; 3]),
            rotation: Some([0.0; 2]),
            flags: 0,
        }),
        ServerboundGameplay::Move(Movement {
            position: None,
            rotation: Some([0.0; 2]),
            flags: 0,
        }),
        ServerboundGameplay::Move(Movement {
            position: None,
            rotation: None,
            flags: 0,
        }),
        action_packet(),
        use_packet(),
        ServerboundGameplay::SelectedSlot(0),
    ];
    for value in server {
        let raw = encode_serverbound(&value, limits()).map_err(show)?;
        for end in 0..raw.as_bytes().len() {
            assert_eq!(
                decode_serverbound(value.id(), &raw.as_bytes()[..end], limits()).err(),
                Some(GameplayError::Wire(WireError::Incomplete))
            );
        }
        let mut extra = raw.as_bytes().to_vec();
        extra.push(0);
        assert_eq!(
            decode_serverbound(value.id(), &extra, limits()).err(),
            Some(GameplayError::TrailingPayload)
        );
        let cap = GameplayLimits {
            maximum_payload_bytes: raw.as_bytes().len(),
        };
        encode_serverbound(&value, cap).map_err(show)?;
        decode_serverbound(value.id(), raw.as_bytes(), cap).map_err(show)?;
        if cap.maximum_payload_bytes > 1 {
            let cap = GameplayLimits {
                maximum_payload_bytes: cap.maximum_payload_bytes - 1,
            };
            assert_eq!(
                encode_serverbound(&value, cap).err(),
                Some(GameplayError::PayloadLimit)
            );
            assert_eq!(
                decode_serverbound(value.id(), raw.as_bytes(), cap).err(),
                Some(GameplayError::PayloadLimit)
            );
        }
    }
    for value in [
        ClientboundGameplay::Acknowledgement(i32::MAX),
        ClientboundGameplay::BlockUpdate {
            packed_position: 0,
            state_id: i32::MAX,
        },
    ] {
        let raw = encode_clientbound(&value, limits()).map_err(show)?;
        for end in 0..raw.as_bytes().len() {
            assert_eq!(
                decode_clientbound(value.id(), &raw.as_bytes()[..end], limits()).err(),
                Some(GameplayError::Wire(WireError::Incomplete))
            );
        }
        let mut extra = raw.as_bytes().to_vec();
        extra.push(0);
        assert_eq!(
            decode_clientbound(value.id(), &extra, limits()).err(),
            Some(GameplayError::TrailingPayload)
        );
    }
    for bad in [0, 65, usize::MAX] {
        let cap = GameplayLimits {
            maximum_payload_bytes: bad,
        };
        assert_eq!(
            decode_serverbound(0x21, &[0], cap).err(),
            Some(GameplayError::InvalidLimits)
        );
        assert_eq!(
            encode_serverbound(&action_packet(), cap).err(),
            Some(GameplayError::InvalidLimits)
        );
        assert_eq!(
            decode_clientbound(0x04, &[0], cap).err(),
            Some(GameplayError::InvalidLimits)
        );
        assert_eq!(
            encode_clientbound(&ClientboundGameplay::Acknowledgement(0), cap).err(),
            Some(GameplayError::InvalidLimits)
        );
    }
    assert_eq!(
        decode_serverbound(0x21, &[0; 65], limits()).err(),
        Some(GameplayError::PayloadLimit)
    );
    for (raw, expected) in [
        ([0x80; 5], WireError::VarIntTooLong),
        ([0xff, 0xff, 0xff, 0xff, 0x10], WireError::VarIntOverflow),
    ] {
        assert_eq!(
            decode_clientbound(0x04, &raw, limits()).err(),
            Some(GameplayError::Wire(expected))
        );
    }
    Ok(())
}
