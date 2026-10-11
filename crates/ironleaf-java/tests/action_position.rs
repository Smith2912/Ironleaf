//! Original candidate-layout fixtures; no captured movement/action traffic.
use ironleaf_java::{
    action_position::*,
    configuration_nested::NestedLimits,
    play::{self, AcceptedPosition, ClientboundPlay, PlayError, PlayLimits, ServerboundPlay},
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::WireError;

fn limits() -> PlayLimits {
    PlayLimits {
        nested: NestedLimits {
            maximum_payload_bytes: 65,
            maximum_entries: 0,
            maximum_text_bytes: 0,
            maximum_nbt_bytes: 0,
            maximum_nbt_nodes: 0,
            maximum_work_units: 0,
            nbt: NbtLimits {
                maximum_bytes: 0,
                maximum_depth: 1,
                maximum_tags: 0,
                maximum_collection_length: 0,
                maximum_string_bytes: 0,
            },
        },
        maximum_sections_bytes: 0,
        maximum_light_array_bytes: 0,
    }
}
fn acceptance(id: i32, position: [f64; 3], rotation: [f32; 2]) -> Result<Vec<u8>, String> {
    play::encode_serverbound(
        &ServerboundPlay::AcceptPosition(AcceptedPosition {
            teleport_id: id,
            position_bits: position.map(f64::to_bits),
            rotation_bits: rotation.map(f32::to_bits),
        }),
        limits(),
    )
    .map_err(|error| format!("{error:?}"))
}
fn update() -> PositionUpdate {
    PositionUpdate {
        teleport_id: i32::MIN,
        position: [-0.0, -1.25, f64::MAX],
        delta: [f64::from_bits(1), 0.0, -3.5],
        rotation: [-0.0, f32::MAX],
        flags: u32::MAX,
    }
}

#[test]
fn finite_acceptance_preserves_signed_ids_fractional_and_extreme_bits() -> Result<(), String> {
    let position = [-0.0, -1.25, f64::from_bits(1)];
    let rotation = [-0.0, f32::MAX];
    for id in [i32::MIN, -1, 0, 127, 128, i32::MAX] {
        let raw = acceptance(id, position, rotation)?;
        let decoded =
            decode_position_acceptance(0, &raw, limits()).map_err(|error| format!("{error:?}"))?;
        assert_eq!(decoded.teleport_id, id);
        assert_eq!(
            decoded.position.map(f64::to_bits),
            position.map(f64::to_bits)
        );
        assert_eq!(
            decoded.rotation.map(f32::to_bits),
            rotation.map(f32::to_bits)
        );
    }
    Ok(())
}

#[test]
fn correction_encodes_exact_existing_fields_without_flag_interpretation() -> Result<(), String> {
    let value = update();
    let raw = encode_position_update(&value, limits()).map_err(|error| format!("{error:?}"))?;
    assert_eq!(raw.len(), 65);
    assert_eq!(&raw[..5], &[0x80, 0x80, 0x80, 0x80, 0x08]);
    let mut expected = Vec::from([0x80, 0x80, 0x80, 0x80, 0x08]);
    for scalar in value.position.into_iter().chain(value.delta) {
        expected.extend_from_slice(&scalar.to_bits().to_be_bytes());
    }
    for scalar in value.rotation {
        expected.extend_from_slice(&scalar.to_bits().to_be_bytes());
    }
    expected.extend_from_slice(&value.flags.to_be_bytes());
    assert_eq!(raw, expected);
    match play::decode_clientbound(0x49, &raw, limits()).map_err(|error| format!("{error:?}"))? {
        ClientboundPlay::Position(decoded) => {
            assert_eq!(decoded.position_bits, value.position.map(f64::to_bits));
            assert_eq!(decoded.delta_bits, value.delta.map(f64::to_bits));
            assert_eq!(decoded.rotation_bits, value.rotation.map(f32::to_bits));
            assert_eq!(decoded.flags, u32::MAX);
        }
        _ => return Err("unexpected correction family".into()),
    }
    Ok(())
}

#[test]
fn acceptance_rejects_each_nonfinite_axis_and_rotation() -> Result<(), String> {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for axis in 0..3 {
            let mut position = [0.0; 3];
            position[axis] = bad;
            let raw = acceptance(0, position, [0.0; 2])?;
            assert_eq!(
                decode_position_acceptance(0, &raw, limits()).err(),
                Some(ActionPositionError::NonFinitePosition)
            );
        }
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for axis in 0..2 {
            let mut rotation = [0.0; 2];
            rotation[axis] = bad;
            let raw = acceptance(0, [0.0; 3], rotation)?;
            assert_eq!(
                decode_position_acceptance(0, &raw, limits()).err(),
                Some(ActionPositionError::NonFiniteRotation)
            );
        }
    }
    Ok(())
}

#[test]
fn correction_nonfinite_preflight_refuses_each_component_group() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for axis in 0..3 {
            let mut value = update();
            value.position[axis] = bad;
            assert_eq!(
                encode_position_update(&value, limits()).err(),
                Some(ActionPositionError::NonFinitePosition)
            );
            let mut value = update();
            value.delta[axis] = bad;
            assert_eq!(
                encode_position_update(&value, limits()).err(),
                Some(ActionPositionError::NonFiniteDelta)
            );
        }
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for axis in 0..2 {
            let mut value = update();
            value.rotation[axis] = bad;
            assert_eq!(
                encode_position_update(&value, limits()).err(),
                Some(ActionPositionError::NonFiniteRotation)
            );
        }
    }
}

#[test]
fn malformed_wrong_roles_and_exact_payload_caps_preserve_strict_codec() -> Result<(), String> {
    let raw = acceptance(-1, [0.0; 3], [0.0; 2])?;
    assert_eq!(raw.len(), 37);
    for end in 0..raw.len() {
        assert_eq!(
            decode_position_acceptance(0, &raw[..end], limits()).err(),
            Some(ActionPositionError::Play(PlayError::Wire(
                WireError::Incomplete
            )))
        );
    }
    let mut trailing = raw.clone();
    trailing.push(0);
    assert_eq!(
        decode_position_acceptance(0, &trailing, limits()).err(),
        Some(ActionPositionError::Play(PlayError::TrailingPayload))
    );
    for (bad, error) in [
        ([0x80; 5], WireError::VarIntTooLong),
        ([0xff, 0xff, 0xff, 0xff, 0x10], WireError::VarIntOverflow),
    ] {
        assert_eq!(
            decode_position_acceptance(0, &bad, limits()).err(),
            Some(ActionPositionError::Play(PlayError::Wire(error)))
        );
    }
    for id in [-1, 0x1c, 0x49, i32::MAX] {
        assert_eq!(
            decode_position_acceptance(id, &raw, limits()).err(),
            Some(ActionPositionError::UnexpectedPacketId(id))
        );
    }
    let mut cap = limits();
    cap.nested.maximum_payload_bytes = 37;
    decode_position_acceptance(0, &raw, cap).map_err(|error| format!("{error:?}"))?;
    cap.nested.maximum_payload_bytes = 36;
    assert_eq!(
        decode_position_acceptance(0, &raw, cap).err(),
        Some(ActionPositionError::Play(PlayError::PayloadLimit))
    );
    let mut cap = limits();
    cap.nested.maximum_payload_bytes = 64;
    assert_eq!(
        encode_position_update(&update(), cap).err(),
        Some(ActionPositionError::Play(PlayError::PayloadLimit))
    );
    let mut invalid = limits();
    invalid.maximum_light_array_bytes = 2049;
    assert_eq!(
        decode_position_acceptance(0, &raw, invalid).err(),
        Some(ActionPositionError::Play(PlayError::InvalidLimits))
    );
    assert_eq!(
        encode_position_update(&update(), invalid).err(),
        Some(ActionPositionError::Play(PlayError::InvalidLimits))
    );
    Ok(())
}
