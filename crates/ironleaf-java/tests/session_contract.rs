use ironleaf_java::{
    Phase, Session, SessionError, SessionEvent, StatusError, StatusInfo,
    profile::{ExperimentalSchema, SchemaError},
    status::encode_status_payload,
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed, encode_uncompressed},
    primitive::{Reader, StringLimits, encode_varint},
    profile::Target,
};

// Deliberately synthetic values; no Minecraft release/profile evidence.
fn schema() -> ExperimentalSchema {
    ExperimentalSchema {
        protocol_number: 17,
        handshake_id: 9,
        status_request_id: 3,
        status_ping_id: 4,
        status_response_id: 5,
        status_pong_id: 6,
        status_next_state: 7,
        login_next_state: 8,
        frame_limits: FrameLimits {
            maximum_body_bytes: 2048,
            maximum_length_prefix_bytes: 3,
        },
        address_limits: StringLimits {
            maximum_bytes: 32,
            maximum_utf16_units: 16,
        },
        status_json_limits: StringLimits {
            maximum_bytes: 1024,
            maximum_utf16_units: 1024,
        },
    }
}

fn info() -> StatusInfo<'static> {
    StatusInfo {
        description: "original status",
        version_name: "experimental",
        online: 2,
        maximum: 10,
    }
}

fn append_varint(bytes: &mut Vec<u8>, value: i32) {
    let (encoded, used) = encode_varint(value);
    bytes.extend_from_slice(&encoded[..used]);
}

fn handshake(protocol: i32, next: i32, address: &str) -> Result<Vec<u8>, WireError> {
    let mut bytes = Vec::new();
    append_varint(&mut bytes, protocol);
    append_varint(&mut bytes, address.len() as i32);
    bytes.extend_from_slice(address.as_bytes());
    bytes.extend_from_slice(&1234_u16.to_be_bytes());
    append_varint(&mut bytes, next);
    encode_uncompressed(schema().handshake_id, &bytes, schema().frame_limits)
}

#[test]
fn experimental_schema_is_validated_and_target_fails_closed() {
    assert!(matches!(
        Session::new_for_target(Target::Java26_3),
        Err(SchemaError::EvidenceRequired(Target::Java26_3))
    ));
    let mut invalid = schema();
    invalid.status_ping_id = invalid.status_request_id;
    assert!(matches!(
        Session::new_experimental(invalid),
        Err(SchemaError::AmbiguousPacketIds)
    ));
    invalid = schema();
    invalid.protocol_number = -1;
    assert!(matches!(
        Session::new_experimental(invalid),
        Err(SchemaError::InvalidNumbers)
    ));
    invalid = schema();
    invalid.login_next_state = invalid.status_next_state;
    assert!(matches!(
        Session::new_experimental(invalid),
        Err(SchemaError::AmbiguousNextState)
    ));
    invalid = schema();
    invalid.frame_limits.maximum_length_prefix_bytes = 0;
    assert!(matches!(
        Session::new_experimental(invalid),
        Err(SchemaError::InvalidLimits)
    ));
}

#[test]
fn complete_status_exchange_preserves_frames_and_echoes_ping() -> Result<(), SessionError> {
    let mut session =
        Session::new_experimental(schema()).map_err(|_| SessionError::UnexpectedPacket)?;
    let mut bytes = handshake(17, 7, "local").map_err(SessionError::Wire)?;
    let handshake_length = bytes.len();
    let request = encode_uncompressed(3, &[], schema().frame_limits)?;
    bytes.extend_from_slice(&request);
    let step = session
        .receive(&bytes, info())?
        .ok_or(SessionError::UnexpectedPacket)?;
    assert_eq!(step.consumed, handshake_length);
    assert_eq!(
        step.event,
        SessionEvent::Handshake {
            address: "local",
            port: 1234
        }
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    let step = session
        .receive(&bytes[step.consumed..], info())?
        .ok_or(SessionError::UnexpectedPacket)?;
    let SessionEvent::StatusResponse(response) = step.event else {
        return Err(SessionError::UnexpectedPacket);
    };
    let response = decode_uncompressed(&response, schema().frame_limits)?
        .ok_or(SessionError::UnexpectedPacket)?;
    assert_eq!(response.id, 5);
    let mut reader = Reader::new(response.payload);
    let json = reader.string_utf8(schema().status_json_limits)?;
    assert_eq!(
        json,
        "{\"version\":{\"name\":\"experimental\",\"protocol\":17},\"players\":{\"max\":10,\"online\":2,\"sample\":[]},\"description\":{\"text\":\"original status\"}}"
    );
    assert!(reader.remaining().is_empty());
    assert_eq!(session.phase(), Phase::AwaitPing);
    let ping = encode_uncompressed(4, &i64::MIN.to_be_bytes(), schema().frame_limits)?;
    let step = session
        .receive(&ping, info())?
        .ok_or(SessionError::UnexpectedPacket)?;
    let SessionEvent::Pong(pong) = step.event else {
        return Err(SessionError::UnexpectedPacket);
    };
    let packet =
        decode_uncompressed(&pong, schema().frame_limits)?.ok_or(SessionError::UnexpectedPacket)?;
    assert_eq!(packet.id, 6);
    assert_eq!(packet.payload, i64::MIN.to_be_bytes());
    assert_eq!(session.phase(), Phase::Closed);
    assert_eq!(session.receive(&ping, info()), Err(SessionError::Closed));
    Ok(())
}

#[test]
fn fragmented_handshake_and_semantic_errors_never_advance() -> Result<(), SessionError> {
    let mut session =
        Session::new_experimental(schema()).map_err(|_| SessionError::UnexpectedPacket)?;
    let valid = handshake(17, 7, "a")?;
    for end in 0..valid.len() {
        assert_eq!(session.receive(&valid[..end], info())?, None);
        assert_eq!(session.phase(), Phase::Handshake);
    }
    for (protocol, next, error) in [
        (
            18,
            7,
            SessionError::UnsupportedProtocol {
                received: 18,
                expected: 17,
            },
        ),
        (
            -1,
            7,
            SessionError::UnsupportedProtocol {
                received: -1,
                expected: 17,
            },
        ),
        (17, 8, SessionError::UnsupportedLogin),
        (17, 12, SessionError::InvalidNextState),
    ] {
        assert_eq!(
            session.receive(&handshake(protocol, next, "a")?, info()),
            Err(error)
        );
        assert_eq!(session.phase(), Phase::Handshake);
    }
    assert!(session.receive(&valid, info())?.is_some());
    assert_eq!(session.phase(), Phase::AwaitRequest);
    assert_eq!(
        session.receive(&valid, info()),
        Err(SessionError::UnexpectedPacket)
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    Ok(())
}

#[test]
fn complete_malformed_fields_are_errors_and_can_be_retried() -> Result<(), SessionError> {
    let mut session =
        Session::new_experimental(schema()).map_err(|_| SessionError::UnexpectedPacket)?;
    let bad_text = encode_uncompressed(9, &[17, 1, 0x80, 0, 1, 7], schema().frame_limits)?;
    assert_eq!(
        session.receive(&bad_text, info()),
        Err(SessionError::Wire(WireError::InvalidUtf8))
    );
    let partial = encode_uncompressed(9, &[17, 1, b'a', 0], schema().frame_limits)?;
    assert_eq!(
        session.receive(&partial, info()),
        Err(SessionError::Wire(WireError::Incomplete))
    );
    let trailing = encode_uncompressed(9, &[17, 1, b'a', 0, 1, 7, 0], schema().frame_limits)?;
    assert_eq!(
        session.receive(&trailing, info()),
        Err(SessionError::TrailingPayload)
    );
    let oversized = handshake(17, 7, "abcdefghijklmnopq")?;
    assert_eq!(
        session.receive(&oversized, info()),
        Err(SessionError::Wire(WireError::LimitExceeded))
    );
    assert_eq!(session.phase(), Phase::Handshake);
    assert!(session.receive(&handshake(17, 7, "ok")?, info())?.is_some());
    let early_ping = encode_uncompressed(4, &[0; 8], schema().frame_limits)?;
    assert_eq!(
        session.receive(&early_ping, info()),
        Err(SessionError::UnexpectedPacket)
    );
    let bad_request = encode_uncompressed(3, &[0], schema().frame_limits)?;
    assert_eq!(
        session.receive(&bad_request, info()),
        Err(SessionError::TrailingPayload)
    );
    let request = encode_uncompressed(3, &[], schema().frame_limits)?;
    let invalid_info = StatusInfo {
        online: 11,
        ..info()
    };
    assert_eq!(
        session.receive(&request, invalid_info),
        Err(SessionError::Status(StatusError::InvalidCounts))
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    assert!(session.receive(&request, info())?.is_some());
    assert_eq!(
        session.receive(&request, info()),
        Err(SessionError::UnexpectedPacket)
    );
    for end in 0..early_ping.len() {
        assert_eq!(session.receive(&early_ping[..end], info())?, None);
        assert_eq!(session.phase(), Phase::AwaitPing);
    }
    let short_ping = encode_uncompressed(4, &[0; 7], schema().frame_limits)?;
    assert_eq!(
        session.receive(&short_ping, info()),
        Err(SessionError::Wire(WireError::Incomplete))
    );
    let long_ping = encode_uncompressed(4, &[0; 9], schema().frame_limits)?;
    assert_eq!(
        session.receive(&long_ping, info()),
        Err(SessionError::TrailingPayload)
    );
    assert_eq!(session.phase(), Phase::AwaitPing);
    Ok(())
}

#[test]
fn json_escapes_controls_quotes_slashes_and_preserves_unicode() -> Result<(), WireError> {
    let info = StatusInfo {
        description: "\"\\\0\n\u{1f}\u{e9}\u{1f600}",
        version_name: "v/1",
        online: 0,
        maximum: u32::MAX,
    };
    let payload = encode_status_payload(info, 17, schema().status_json_limits)
        .map_err(|_| WireError::LimitExceeded)?;
    let mut reader = Reader::new(&payload);
    let json = reader.string_utf8(schema().status_json_limits)?;
    assert!(json.contains("\"text\":\"\\\"\\\\\\u0000\\u000a\\u001f\u{e9}\u{1f600}\""));
    assert!(json.contains("\"name\":\"v/1\""));
    assert!(json.contains("\"max\":4294967295"));
    assert!(!json.contains('\0'));
    let caps = StringLimits {
        maximum_bytes: json.len(),
        maximum_utf16_units: json.encode_utf16().count(),
    };
    assert!(encode_status_payload(info, 17, caps).is_ok());
    assert_eq!(
        encode_status_payload(
            info,
            17,
            StringLimits {
                maximum_bytes: caps.maximum_bytes - 1,
                ..caps
            }
        ),
        Err(StatusError::Wire(WireError::LimitExceeded))
    );
    assert_eq!(
        encode_status_payload(
            info,
            17,
            StringLimits {
                maximum_utf16_units: caps.maximum_utf16_units - 1,
                ..caps
            }
        ),
        Err(StatusError::Wire(WireError::LimitExceeded))
    );
    Ok(())
}

#[test]
fn outgoing_policy_failure_does_not_commit_request() -> Result<(), SessionError> {
    let mut narrow = schema();
    narrow.frame_limits.maximum_body_bytes = 32;
    let mut session =
        Session::new_experimental(narrow).map_err(|_| SessionError::UnexpectedPacket)?;
    session.receive(&handshake(17, 7, "a")?, info())?;
    let request = encode_uncompressed(3, &[], schema().frame_limits)?;
    assert_eq!(
        session.receive(&request, info()),
        Err(SessionError::Status(StatusError::Wire(
            WireError::LimitExceeded
        )))
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    let mut narrow = schema();
    narrow.status_json_limits.maximum_utf16_units = 10;
    let mut session =
        Session::new_experimental(narrow).map_err(|_| SessionError::UnexpectedPacket)?;
    session.receive(&handshake(17, 7, "a")?, info())?;
    assert_eq!(
        session.receive(&request, info()),
        Err(SessionError::Status(StatusError::Wire(
            WireError::LimitExceeded
        )))
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    Ok(())
}

#[test]
fn outgoing_frame_exact_edge_and_prefix_cap_are_preflighted() -> Result<(), SessionError> {
    let payload = encode_status_payload(info(), 17, schema().status_json_limits)
        .map_err(SessionError::Status)?;
    let (_, id_length) = encode_varint(schema().status_response_id);
    let body_length = id_length + payload.len();
    let mut exact = schema();
    exact.frame_limits.maximum_body_bytes = body_length;
    let mut session =
        Session::new_experimental(exact).map_err(|_| SessionError::UnexpectedPacket)?;
    session.receive(&handshake(17, 7, "a")?, info())?;
    let request = encode_uncompressed(3, &[], schema().frame_limits)?;
    assert!(session.receive(&request, info())?.is_some());
    let mut prefix = schema();
    prefix.frame_limits.maximum_length_prefix_bytes = 1;
    // This status body exceeds the one-byte prefix range even though the byte
    // policy is large. The count-only pass rejects before any output allocation.
    let large = StatusInfo {
        description: "a sufficiently long original description to force this response past a one-byte frame prefix",
        ..info()
    };
    let mut session =
        Session::new_experimental(prefix).map_err(|_| SessionError::UnexpectedPacket)?;
    session.receive(&handshake(17, 7, "a")?, info())?;
    assert_eq!(
        session.receive(&request, large),
        Err(SessionError::Status(StatusError::Wire(
            WireError::LimitExceeded
        )))
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    let mut tiny = schema();
    tiny.frame_limits.maximum_body_bytes = 32;
    tiny.status_json_limits = StringLimits {
        maximum_bytes: i32::MAX as usize,
        maximum_utf16_units: usize::MAX,
    };
    let mut session =
        Session::new_experimental(tiny).map_err(|_| SessionError::UnexpectedPacket)?;
    session.receive(&handshake(17, 7, "a")?, info())?;
    assert_eq!(
        session.receive(&request, large),
        Err(SessionError::Status(StatusError::Wire(
            WireError::LimitExceeded
        )))
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    Ok(())
}
