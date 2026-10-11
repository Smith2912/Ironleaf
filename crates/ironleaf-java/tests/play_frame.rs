//! Candidate frame assertions, compiled/linked only; no transport or phase runs.
use ironleaf_java::{configuration_nested::NestedLimits, play::*, play_frame::*};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::{WireError, frame::FrameLimits};
const FRAME: FrameLimits = FrameLimits {
    maximum_body_bytes: 1024,
    maximum_length_prefix_bytes: 3,
};
fn limits() -> PlayLimits {
    PlayLimits {
        nested: NestedLimits {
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
        },
        maximum_sections_bytes: 1024,
        maximum_light_array_bytes: 2048,
    }
}
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
#[test]
fn literal_keepalive_frames_fragment_coalesce_and_preserve_signed_bits() -> Result<(), String> {
    let packet = [9, 0x2d, 0x80, 0, 0, 0, 0, 0, 0, 0];
    for end in 0..packet.len() {
        assert!(
            decode_candidate_clientbound_play_frame(&packet[..end], FRAME, limits())
                .map_err(show)?
                .is_none()
        );
    }
    let mut coalesced = packet.to_vec();
    coalesced.extend_from_slice(&[9, 0x2d, 0, 0, 0, 0, 0, 0, 0, 1]);
    let decoded = decode_candidate_clientbound_play_frame(&coalesced, FRAME, limits())
        .map_err(show)?
        .ok_or("missing")?;
    assert_eq!(decoded.consumed, 10);
    assert!(matches!(
        decoded.payload,
        ClientboundPlay::KeepAlive(i64::MIN)
    ));
    assert_eq!(
        encode_candidate_clientbound_play_frame(&decoded.payload, FRAME, limits()).map_err(show)?,
        packet
    );
    let reply = ServerboundPlay::KeepAlive(-1);
    let wire = encode_candidate_serverbound_play_frame(&reply, FRAME, limits()).map_err(show)?;
    assert_eq!(wire, [9, 0x1c, 255, 255, 255, 255, 255, 255, 255, 255]);
    let decoded = decode_candidate_serverbound_play_frame(&wire, FRAME, limits())
        .map_err(show)?
        .ok_or("missing")?;
    assert_eq!(decoded.payload, reply);
    assert_eq!(decoded.consumed, 10);
    Ok(())
}
#[test]
fn malformed_unknown_and_invalid_policy_frames_acknowledge_nothing() -> Result<(), String> {
    assert_eq!(
        decode_candidate_clientbound_play_frame(&[1, 0x32], FRAME, limits()).err(),
        Some(CandidatePlayFrameError::Payload(
            PlayError::UnknownPacketId(0x32)
        ))
    );
    assert_eq!(
        decode_candidate_serverbound_play_frame(&[1, 0x1c], FRAME, limits()).err(),
        Some(CandidatePlayFrameError::Payload(PlayError::Wire(
            WireError::Incomplete
        )))
    );
    assert_eq!(
        decode_candidate_clientbound_play_frame(&[0], FRAME, limits()).err(),
        Some(CandidatePlayFrameError::Wire(WireError::EmptyFrame))
    );
    let mut invalid = limits();
    invalid.maximum_light_array_bytes = 2049;
    assert_eq!(
        decode_candidate_clientbound_play_frame(&[], FRAME, invalid).err(),
        Some(CandidatePlayFrameError::Payload(PlayError::InvalidLimits))
    );
    assert_eq!(
        decode_candidate_serverbound_play_frame(&[], FRAME, invalid).err(),
        Some(CandidatePlayFrameError::Payload(PlayError::InvalidLimits))
    );
    assert_eq!(
        encode_candidate_clientbound_play_frame(
            &ClientboundPlay::KeepAlive(0),
            FrameLimits {
                maximum_body_bytes: 8,
                ..FRAME
            },
            limits()
        )
        .err(),
        Some(CandidatePlayFrameError::Wire(WireError::LimitExceeded))
    );
    assert_eq!(
        encode_candidate_serverbound_play_frame(
            &ServerboundPlay::KeepAlive(0),
            FrameLimits {
                maximum_length_prefix_bytes: 0,
                ..FRAME
            },
            limits()
        )
        .err(),
        Some(CandidatePlayFrameError::Wire(WireError::LimitExceeded))
    );
    Ok(())
}
#[test]
fn outbound_position_bits_connect_through_candidate_frames_without_semantics() -> Result<(), String>
{
    let p = PositionCorrection {
        teleport_id: -1,
        position_bits: [0x8000000000000000, 0x7ff8000000000123, 0x7ff0000000000000],
        delta_bits: [1, 2, 3],
        rotation_bits: [0x80000000, 0x7fc00123],
        flags: u32::MAX,
    };
    let wire =
        encode_candidate_clientbound_play_frame(&ClientboundPlay::Position(p), FRAME, limits())
            .map_err(show)?;
    assert_eq!(&wire[..2], &[66, 0x49]); // body: ID1 + teleport5 + fixed60.
    let decoded = decode_candidate_clientbound_play_frame(&wire, FRAME, limits())
        .map_err(show)?
        .ok_or("missing")?;
    assert!(matches!(decoded.payload,ClientboundPlay::Position(v) if v==p));
    let p = AcceptedPosition {
        teleport_id: i32::MIN,
        position_bits: [1, 2, 3],
        rotation_bits: [4, 5],
    };
    let wire = encode_candidate_serverbound_play_frame(
        &ServerboundPlay::AcceptPosition(p),
        FRAME,
        limits(),
    )
    .map_err(show)?;
    assert_eq!(&wire[..2], &[38, 0]); // ID1 + teleport5 + fixed32.
    assert_eq!(
        decode_candidate_serverbound_play_frame(&wire, FRAME, limits())
            .map_err(show)?
            .ok_or("missing")?
            .payload,
        ServerboundPlay::AcceptPosition(p)
    );
    Ok(())
}
