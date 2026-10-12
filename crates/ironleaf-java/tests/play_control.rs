//! Pure synthetic boundary checks for the existing M44 keepalive candidate.
//! IDs and signed big-endian width come from docs/M44_PLAY_FACTS_RELAY.md.
//! Play ping/pong is deliberately absent: no play-specific contract is relayed.
use ironleaf_java::{configuration_nested::NestedLimits, play::*};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::WireError;

fn limits(maximum_payload_bytes: usize) -> PlayLimits {
    PlayLimits {
        nested: NestedLimits {
            maximum_payload_bytes,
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

#[test]
fn keepalive_signed_boundaries_have_exact_fixed_width_bytes() -> Result<(), PlayError> {
    let cases = [
        (i64::MIN, [0x80, 0, 0, 0, 0, 0, 0, 0]),
        (-1, [0xff; 8]),
        (0, [0; 8]),
        (0x0102_0304_0506_0708, [1, 2, 3, 4, 5, 6, 7, 8]),
        (i64::MAX, [0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]),
    ];
    for (value, bytes) in cases {
        let request = ClientboundPlay::KeepAlive(value);
        let response = ServerboundPlay::KeepAlive(value);
        assert_eq!(request.id(), 0x2d);
        assert_eq!(response.id(), 0x1c);
        assert_eq!(encode_clientbound(&request, limits(8))?, bytes);
        assert_eq!(encode_serverbound(&response, limits(8))?, bytes);
        assert!(matches!(
            decode_clientbound(0x2d, &bytes, limits(8))?,
            ClientboundPlay::KeepAlive(decoded) if decoded == value
        ));
        assert_eq!(decode_serverbound(0x1c, &bytes, limits(8))?, response);
    }
    Ok(())
}

#[test]
fn keepalive_rejects_every_truncation_and_extra_payload() {
    let bytes = [1, 2, 3, 4, 5, 6, 7, 8];
    for length in 0..8 {
        assert_eq!(
            decode_clientbound(0x2d, &bytes[..length], limits(9)).err(),
            Some(PlayError::Wire(WireError::Incomplete))
        );
        assert_eq!(
            decode_serverbound(0x1c, &bytes[..length], limits(9)).err(),
            Some(PlayError::Wire(WireError::Incomplete))
        );
    }
    let trailing = [1, 2, 3, 4, 5, 6, 7, 8, 0];
    assert_eq!(
        decode_clientbound(0x2d, &trailing, limits(9)).err(),
        Some(PlayError::TrailingPayload)
    );
    assert_eq!(
        decode_serverbound(0x1c, &trailing, limits(9)).err(),
        Some(PlayError::TrailingPayload)
    );
}

#[test]
fn keepalive_enforces_caller_payload_caps_in_both_directions() {
    for maximum in 1..8 {
        assert_eq!(
            decode_clientbound(0x2d, &[0; 8], limits(maximum)).err(),
            Some(PlayError::PayloadLimit)
        );
        assert_eq!(
            decode_serverbound(0x1c, &[0; 8], limits(maximum)).err(),
            Some(PlayError::PayloadLimit)
        );
        assert_eq!(
            encode_clientbound(&ClientboundPlay::KeepAlive(0), limits(maximum)),
            Err(PlayError::PayloadLimit)
        );
        assert_eq!(
            encode_serverbound(&ServerboundPlay::KeepAlive(0), limits(maximum)),
            Err(PlayError::PayloadLimit)
        );
    }
    assert_eq!(
        decode_clientbound(0x2d, &[0; 9], limits(8)).err(),
        Some(PlayError::PayloadLimit)
    );
    assert_eq!(
        decode_serverbound(0x1c, &[0; 9], limits(8)).err(),
        Some(PlayError::PayloadLimit)
    );
}
