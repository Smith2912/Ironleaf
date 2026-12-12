//! Pure bounded first-frame assertions; no socket, authentication or reference process.
use ironleaf_java::{
    configuration::{ClientboundConfiguration, ConfigurationError, ConfigurationLimits},
    configuration_frame::*,
    configuration_nested::{NestedError, NestedLimits},
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::{WireError, frame::FrameLimits};
const FRAME: FrameLimits = FrameLimits {
    maximum_body_bytes: 1024,
    maximum_length_prefix_bytes: 3,
};
fn simple() -> ConfigurationLimits {
    ConfigurationLimits {
        maximum_payload_bytes: 1024,
        maximum_rest_bytes: 1024,
        maximum_cookie_bytes: 512,
        maximum_list_entries: 64,
    }
}
fn nested() -> NestedLimits {
    NestedLimits {
        maximum_payload_bytes: 1024,
        maximum_entries: 64,
        maximum_text_bytes: 1024,
        maximum_nbt_bytes: 1024,
        maximum_nbt_nodes: 64,
        maximum_work_units: 131072,
        nbt: NbtLimits {
            maximum_bytes: 1024,
            maximum_depth: 8,
            maximum_tags: 64,
            maximum_collection_length: 64,
            maximum_string_bytes: 512,
        },
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
#[test]
fn fragmented_frame_retains_all_input_and_first_coalesced_frame_only() -> Result<(), String> {
    // Uncompressed body: CB08 + presence(true) + literal UUID16.
    let packet = [
        18, 8, 1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ];
    for end in 0..packet.len() {
        assert!(
            decode_candidate_clientbound_configuration_frame(
                &packet[..end],
                FRAME,
                simple(),
                nested()
            )
            .map_err(show)?
            .is_none()
        );
    }
    let mut coalesced = packet.to_vec();
    coalesced.extend_from_slice(&[1, 3]);
    let first =
        decode_candidate_clientbound_configuration_frame(&coalesced, FRAME, simple(), nested())
            .map_err(show)?
            .ok_or("missing first frame")?;
    assert_eq!(first.consumed, packet.len());
    assert!(matches!(
        first.payload,
        CandidateConfigurationPayload::Nested(_)
    ));
    let second = decode_candidate_clientbound_configuration_frame(
        &coalesced[first.consumed..],
        FRAME,
        simple(),
        nested(),
    )
    .map_err(show)?
    .ok_or("missing second frame")?;
    assert_eq!(second.consumed, 2);
    assert!(matches!(
        second.payload,
        CandidateConfigurationPayload::Simple(ClientboundConfiguration::Finish)
    ));
    // Parsed Finish is only a value, with no phase owner in this function.
    Ok(())
}
#[test]
fn malformed_and_disputed_frames_provide_no_consumption_acknowledgement() -> Result<(), String> {
    assert_eq!(
        decode_candidate_clientbound_configuration_frame(&[3, 8, 0, 0], FRAME, simple(), nested())
            .err(),
        Some(CandidateConfigurationFrameError::Nested(
            NestedError::TrailingPayload
        ))
    );
    assert_eq!(
        decode_candidate_clientbound_configuration_frame(&[1, 0x11], FRAME, simple(), nested())
            .err(),
        Some(CandidateConfigurationFrameError::Simple(
            ConfigurationError::Wire(WireError::Incomplete)
        ))
    );
    assert_eq!(
        decode_candidate_clientbound_configuration_frame(&[1, 0x13], FRAME, simple(), nested())
            .err(),
        Some(CandidateConfigurationFrameError::Simple(
            ConfigurationError::Nbt(ironleaf_nbt::NbtError::Wire(WireError::Incomplete))
        ))
    );
    assert_eq!(
        decode_candidate_clientbound_configuration_frame(&[1, 0x15], FRAME, simple(), nested())
            .err(),
        Some(CandidateConfigurationFrameError::Simple(
            ConfigurationError::UnknownPacketId(0x15)
        ))
    );
    assert_eq!(
        decode_candidate_clientbound_configuration_frame(&[2, 8, 1], FRAME, simple(), nested())
            .err(),
        Some(CandidateConfigurationFrameError::Nested(NestedError::Wire(
            WireError::Incomplete
        )))
    );
    assert_eq!(
        decode_candidate_clientbound_configuration_frame(&[0], FRAME, simple(), nested()).err(),
        Some(CandidateConfigurationFrameError::Wire(
            WireError::EmptyFrame
        ))
    );
    Ok(())
}
#[test]
fn both_policies_validate_before_incomplete_or_other_family_input() -> Result<(), String> {
    let invalid_simple = ConfigurationLimits {
        maximum_payload_bytes: 0,
        ..simple()
    };
    assert_eq!(
        decode_candidate_clientbound_configuration_frame(&[], FRAME, invalid_simple, nested())
            .err(),
        Some(CandidateConfigurationFrameError::Simple(
            ConfigurationError::InvalidLimits
        ))
    );
    let invalid_nested = NestedLimits {
        maximum_payload_bytes: 0,
        ..nested()
    };
    assert_eq!(
        decode_candidate_clientbound_configuration_frame(&[1, 3], FRAME, simple(), invalid_nested)
            .err(),
        Some(CandidateConfigurationFrameError::Nested(
            NestedError::InvalidLimits
        ))
    );
    let frame = [9, 4, 0x80, 0, 0, 0, 0, 0, 0, 0];
    let value = decode_candidate_clientbound_configuration_frame(&frame, FRAME, simple(), nested())
        .map_err(show)?
        .ok_or("missing keepalive")?;
    assert!(matches!(
        value.payload,
        CandidateConfigurationPayload::Simple(ClientboundConfiguration::KeepAlive(i64::MIN))
    ));
    assert_eq!(value.consumed, frame.len());
    Ok(())
}

#[test]
fn framed_encoding_matches_literal_finish_offer_and_nested_registry_roles() -> Result<(), String> {
    let empty = ironleaf_java::configuration::KnownPacks::from_encoded(&[0], 0).map_err(show)?;
    for (packet, expected) in [
        (ClientboundConfiguration::Finish, vec![1, 3]),
        (ClientboundConfiguration::KnownPacks(empty), vec![2, 15, 0]),
    ] {
        assert_eq!(
            encode_candidate_clientbound_configuration_frame(
                &CandidateConfigurationPayload::Simple(packet),
                FRAME,
                simple(),
                nested()
            )
            .map_err(show)?,
            expected
        );
    }
    // Original fictional registry entry with present unnamed empty compound.
    let payload = [1, b'r', 1, 1, b'e', 1, 10, 0];
    let packet = ironleaf_java::configuration_nested::decode_clientbound(7, &payload, nested())
        .map_err(show)?;
    assert_eq!(
        encode_candidate_clientbound_configuration_frame(
            &CandidateConfigurationPayload::Nested(packet),
            FRAME,
            simple(),
            nested()
        )
        .map_err(show)?,
        [9, 7, 1, b'r', 1, 1, b'e', 1, 10, 0]
    );
    assert!(
        encode_candidate_clientbound_configuration_frame(
            &CandidateConfigurationPayload::Simple(ClientboundConfiguration::Finish),
            FRAME,
            simple(),
            ironleaf_java::configuration_nested::NestedLimits {
                maximum_payload_bytes: 0,
                ..nested()
            }
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn serverbound_first_frame_retains_fragments_coalesced_tail_and_rejects_trailing_ack()
-> Result<(), String> {
    let input = [2, 7, 0, 1, 3];
    for end in 0..3 {
        assert!(
            decode_candidate_serverbound_configuration_frame(&input[..end], FRAME, simple())
                .map_err(show)?
                .is_none()
        );
    }
    let first = decode_candidate_serverbound_configuration_frame(&input, FRAME, simple())
        .map_err(show)?
        .ok_or("first")?;
    assert_eq!(first.consumed, 3);
    assert!(
        matches!(first.payload,ironleaf_java::configuration::ServerboundConfiguration::KnownPacks(packs) if packs.is_empty())
    );
    let second =
        decode_candidate_serverbound_configuration_frame(&input[first.consumed..], FRAME, simple())
            .map_err(show)?
            .ok_or("ack")?;
    assert_eq!(second.consumed, 2);
    assert!(matches!(
        second.payload,
        ironleaf_java::configuration::ServerboundConfiguration::FinishAcknowledged
    ));
    assert!(matches!(
        decode_candidate_serverbound_configuration_frame(&[2, 3, 0], FRAME, simple()),
        Err(CandidateConfigurationFrameError::Simple(
            ConfigurationError::TrailingPayload
        ))
    ));
    assert!(
        decode_candidate_serverbound_configuration_frame(
            &[],
            FRAME,
            ConfigurationLimits {
                maximum_payload_bytes: 0,
                ..simple()
            }
        )
        .is_err()
    );
    Ok(())
}
