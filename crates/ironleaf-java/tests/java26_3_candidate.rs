//! Original isolated regressions from factual references and authored vectors.
//! One replay below uses parent-provided captured inputs; no reference runs here.
use ironleaf_java::{
    Phase, Session, SessionError, SessionEvent, StatusError, StatusInfo,
    candidate::{CandidateLimits, Java26_3StatusCandidate},
    profile::SchemaError,
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed, encode_uncompressed},
    primitive::{Reader, StringLimits, encode_varint},
    profile::Target,
};

const FRAME: FrameLimits = FrameLimits {
    maximum_body_bytes: 2_097_151,
    maximum_length_prefix_bytes: 3,
};
const REQUEST: &[u8] = &[1, 0];
const HANDSHAKE: &[u8] = &[8, 0, 0x89, 0x06, 1, b'a', 0xff, 0xff, 1];
fn info() -> StatusInfo<'static> {
    StatusInfo {
        description: "original candidate",
        version_name: "candidate",
        online: 0,
        maximum: 1,
    }
}
fn candidate() -> Result<Java26_3StatusCandidate, SessionError> {
    Java26_3StatusCandidate::new(CandidateLimits::reference_maximum())
        .map_err(|_| SessionError::UnexpectedPacket)
}
fn varint(bytes: &mut Vec<u8>, value: i32) {
    let (encoded, used) = encode_varint(value);
    bytes.extend_from_slice(&encoded[..used]);
}
fn handshake(protocol: i32, address: &[u8], port: u16, next: i32) -> Result<Vec<u8>, WireError> {
    let mut payload = Vec::new();
    varint(&mut payload, protocol);
    varint(
        &mut payload,
        i32::try_from(address.len()).map_err(|_| WireError::LimitExceeded)?,
    );
    payload.extend_from_slice(address);
    payload.extend_from_slice(&port.to_be_bytes());
    varint(&mut payload, next);
    encode_uncompressed(0, &payload, FRAME)
}
fn awaiting_ping() -> Result<Java26_3StatusCandidate, SessionError> {
    let mut session = candidate()?;
    session.receive(HANDSHAKE, info())?;
    session.receive(REQUEST, info())?;
    Ok(session)
}

#[test]
fn parent_supplied_discovery_inputs_replay_both_ports_and_exact_ping() -> Result<(), SessionError> {
    // Parent-supplied official input capture: localhost:25575, -1/status + request.
    // Hex: 1300ffffffff0f096c6f63616c686f737463e7010100.
    let official = [
        0x13, 0, 0xff, 0xff, 0xff, 0xff, 0x0f, 9, b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's',
        b't', 0x63, 0xe7, 1, 1, 0,
    ];
    let mut candidate_port = official;
    candidate_port[18] = 0xe8; // Parent's candidate input differed only at port25576.
    let ping = [9, 1, 1, 2, 3, 4, 5, 6, 7, 8];
    for (input, port) in [(official, 25575), (candidate_port, 25576)] {
        let mut session = candidate()?;
        let handshake = session
            .receive(&input, info())?
            .ok_or(SessionError::UnexpectedPacket)?;
        assert_eq!(handshake.consumed, 20);
        assert_eq!(
            handshake.event,
            SessionEvent::Handshake {
                address: "localhost",
                port,
            }
        );
        let response = session
            .receive(&input[handshake.consumed..], info())?
            .ok_or(SessionError::UnexpectedPacket)?;
        assert_eq!(response.consumed, 2);
        let SessionEvent::StatusResponse(bytes) = response.event else {
            return Err(SessionError::UnexpectedPacket);
        };
        let packet = decode_uncompressed(&bytes, FRAME)?.ok_or(SessionError::UnexpectedPacket)?;
        assert_eq!(packet.id, 0);
        let mut reader = Reader::new(packet.payload);
        let json = reader.string_utf8(StringLimits {
            maximum_bytes: 98_301,
            maximum_utf16_units: 32_767,
        })?;
        // Local configuration is intentionally independent of the official JSON.
        assert!(json.contains("\"protocol\":777"));
        assert!(reader.remaining().is_empty());
        let pong = session
            .receive(&ping, info())?
            .ok_or(SessionError::UnexpectedPacket)?;
        assert_eq!(pong.consumed, ping.len());
        assert_eq!(pong.event, SessionEvent::Pong(ping.to_vec()));
        assert_eq!(session.phase(), Phase::Closed);
        assert_eq!(session.receive(&ping, info()), Err(SessionError::Closed));
    }
    Ok(())
}

#[test]
fn parent_supplied_neighbor_versions_and_early_ping_replay_both_ports() -> Result<(), SessionError>
{
    // Parent-relayed handshake literals use localhost:25575; candidate uses25576.
    // 776+request: 10008806096c6f63616c686f737463e7010100.
    // 778+request: 10008a06096c6f63616c686f737463e7010100.
    // 777+early ping: 10008906096c6f63616c686f737463e70109010102030405060708.
    let original = [
        0x10, 0, 0x88, 6, 9, b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', 0x63, 0xe7, 1,
    ];
    let ping = [9, 1, 1, 2, 3, 4, 5, 6, 7, 8];
    for port in [25575u16, 25576] {
        for (protocol_low, status_first) in [(0x88, true), (0x8a, true), (0x89, false)] {
            let mut input = original;
            input[2] = protocol_low;
            input[15] = port.to_be_bytes()[1];
            let mut session = candidate()?;
            let step = session
                .receive(&input, info())?
                .ok_or(SessionError::UnexpectedPacket)?;
            assert_eq!(step.consumed, input.len());
            assert_eq!(
                step.event,
                SessionEvent::Handshake {
                    address: "localhost",
                    port
                }
            );
            if status_first {
                let step = session
                    .receive(REQUEST, info())?
                    .ok_or(SessionError::UnexpectedPacket)?;
                let SessionEvent::StatusResponse(bytes) = step.event else {
                    return Err(SessionError::UnexpectedPacket);
                };
                let packet =
                    decode_uncompressed(&bytes, FRAME)?.ok_or(SessionError::UnexpectedPacket)?;
                assert_eq!(packet.id, 0);
                let mut reader = Reader::new(packet.payload);
                let json = reader.string_utf8(StringLimits {
                    maximum_bytes: 98_301,
                    maximum_utf16_units: 32_767,
                })?;
                assert!(json.contains("\"protocol\":777"));
                assert!(reader.remaining().is_empty());
                assert_eq!(session.phase(), Phase::AwaitPing);
            } else {
                assert_eq!(session.phase(), Phase::AwaitRequest);
            }
            let pong = session
                .receive(&ping, info())?
                .ok_or(SessionError::UnexpectedPacket)?;
            assert_eq!(pong.event, SessionEvent::Pong(ping.to_vec()));
            assert_eq!(pong.consumed, ping.len());
            assert_eq!(session.phase(), Phase::Closed);
            assert_eq!(session.receive(REQUEST, info()), Err(SessionError::Closed));
        }
    }
    Ok(())
}

#[test]
fn candidate_status_version_matrix_is_original_policy_beyond_finite_observations()
-> Result<(), SessionError> {
    // All-i32 acceptance is our bounded status policy, not universal reference proof.
    for protocol in [i32::MIN, -2, -1, 0, 776, 777, 778, i32::MAX] {
        let mut session = candidate()?;
        assert!(
            session
                .receive(&handshake(protocol, b"a", 1, 1)?, info())?
                .is_some()
        );
        assert_eq!(session.phase(), Phase::AwaitRequest);
        let response = session
            .receive(REQUEST, info())?
            .ok_or(SessionError::UnexpectedPacket)?;
        let SessionEvent::StatusResponse(bytes) = response.event else {
            return Err(SessionError::UnexpectedPacket);
        };
        let packet = decode_uncompressed(&bytes, FRAME)?.ok_or(SessionError::UnexpectedPacket)?;
        let mut reader = Reader::new(packet.payload);
        assert!(
            reader
                .string_utf8(StringLimits {
                    maximum_bytes: 98_301,
                    maximum_utf16_units: 32_767,
                })?
                .contains("\"protocol\":777")
        );
        assert!(reader.remaining().is_empty());
        assert_eq!(session.phase(), Phase::AwaitPing);
    }
    Ok(())
}

#[test]
fn early_ping_requires_exact_payload_and_ignores_unused_status_rendering()
-> Result<(), SessionError> {
    let invalid_info = StatusInfo {
        online: 2,
        maximum: 1,
        ..info()
    };
    let mut session = Java26_3StatusCandidate::new(CandidateLimits {
        maximum_status_json_bytes: 1,
        ..CandidateLimits::reference_maximum()
    })
    .map_err(|_| SessionError::UnexpectedPacket)?;
    session.receive(HANDSHAKE, invalid_info)?;
    let ping = [9, 1, 1, 2, 3, 4, 5, 6, 7, 8];
    for end in 0..ping.len() {
        assert_eq!(session.receive(&ping[..end], invalid_info)?, None);
        assert_eq!(session.phase(), Phase::AwaitRequest);
    }
    for payload in [&[0; 7][..], &[0; 9][..]] {
        let expected = if payload.len() == 7 {
            SessionError::Wire(WireError::Incomplete)
        } else {
            SessionError::TrailingPayload
        };
        assert_eq!(
            session.receive(&encode_uncompressed(1, payload, FRAME)?, invalid_info),
            Err(expected)
        );
        assert_eq!(session.phase(), Phase::AwaitRequest);
    }
    assert_eq!(
        session.receive(&[2, 0, 0], invalid_info),
        Err(SessionError::TrailingPayload)
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    assert_eq!(
        session.receive(REQUEST, invalid_info),
        Err(SessionError::Status(StatusError::InvalidCounts))
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    let pong = session
        .receive(&ping, invalid_info)?
        .ok_or(SessionError::UnexpectedPacket)?;
    assert_eq!(pong.event, SessionEvent::Pong(ping.to_vec()));
    assert_eq!(session.phase(), Phase::Closed);
    Ok(())
}

#[test]
fn resolved_target_matches_status_candidate() -> Result<(), SessionError> {
    let mut target =
        Session::new_for_target(Target::Java26_3).map_err(|_| SessionError::UnexpectedPacket)?;
    let mut expected = candidate()?;
    for frame in [
        handshake(777, b"a", 25565, 3)?,
        handshake(777, b"a", 25565, 2)?,
        handshake(-1, b"a", 25565, 1)?,
        REQUEST.to_vec(),
        vec![9, 1, 1, 2, 3, 4, 5, 6, 7, 8],
    ] {
        assert_eq!(
            target.receive(&frame, info()),
            expected.receive(&frame, info())
        );
    }
    assert_eq!(target.phase(), Phase::Closed);
    Ok(())
}

#[test]
fn candidate_caps_are_validated() {
    let maximum = CandidateLimits::reference_maximum();
    assert_eq!(maximum.maximum_frame_body_bytes, 2_097_151);
    assert_eq!(maximum.maximum_status_json_bytes, 98_301);
    for limits in [
        CandidateLimits {
            maximum_frame_body_bytes: 0,
            ..maximum
        },
        CandidateLimits {
            maximum_frame_body_bytes: 2_097_152,
            ..maximum
        },
        CandidateLimits {
            maximum_status_json_bytes: 0,
            ..maximum
        },
        CandidateLimits {
            maximum_status_json_bytes: 98_302,
            ..maximum
        },
    ] {
        assert!(matches!(
            Java26_3StatusCandidate::new(limits),
            Err(SchemaError::InvalidLimits)
        ));
    }
    assert!(
        Java26_3StatusCandidate::new(CandidateLimits {
            maximum_frame_body_bytes: 1,
            maximum_status_json_bytes: 1
        })
        .is_ok()
    );
}

#[test]
fn reference_ids_direction_and_big_endian_port_with_one_frame_consumption()
-> Result<(), SessionError> {
    assert_eq!(handshake(777, b"a", 65535, 1)?, HANDSHAKE);
    let mut session = candidate()?;
    let mut combined = HANDSHAKE.to_vec();
    combined.extend_from_slice(REQUEST);
    let step = session
        .receive(&combined, info())?
        .ok_or(SessionError::UnexpectedPacket)?;
    assert_eq!(step.consumed, HANDSHAKE.len());
    assert_eq!(
        step.event,
        SessionEvent::Handshake {
            address: "a",
            port: 65535
        }
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    let step = session
        .receive(&combined[step.consumed..], info())?
        .ok_or(SessionError::UnexpectedPacket)?;
    let SessionEvent::StatusResponse(bytes) = step.event else {
        return Err(SessionError::UnexpectedPacket);
    };
    let packet = decode_uncompressed(&bytes, FRAME)?.ok_or(SessionError::UnexpectedPacket)?;
    assert_eq!(packet.id, 0);
    assert_eq!(packet.consumed, bytes.len());
    let mut reader = Reader::new(packet.payload);
    assert_eq!(
        reader.string_utf8(StringLimits {
            maximum_bytes: 98_301,
            maximum_utf16_units: 32_767
        })?,
        "{\"version\":{\"name\":\"candidate\",\"protocol\":777},\"players\":{\"max\":1,\"online\":0,\"sample\":[]},\"description\":{\"text\":\"original candidate\"},\"enforcesSecureChat\":false}"
    );
    assert!(reader.remaining().is_empty());
    let mut zero = candidate()?;
    assert_eq!(
        zero.receive(&handshake(777, b"a", 0, 1)?, info())?
            .ok_or(SessionError::UnexpectedPacket)?
            .event,
        SessionEvent::Handshake {
            address: "a",
            port: 0
        }
    );
    Ok(())
}

#[test]
fn signed_ping_echo_is_eight_big_endian_bytes_and_then_closed() -> Result<(), SessionError> {
    for time in [i64::MIN, -1, 0, i64::MAX] {
        let mut session = awaiting_ping()?;
        let mut ping = vec![9, 1];
        ping.extend_from_slice(&time.to_be_bytes());
        let step = session
            .receive(&ping, info())?
            .ok_or(SessionError::UnexpectedPacket)?;
        let SessionEvent::Pong(pong) = step.event else {
            return Err(SessionError::UnexpectedPacket);
        };
        assert_eq!(pong, ping);
        assert_eq!(step.consumed, 10);
        assert_eq!(session.phase(), Phase::Closed);
        assert_eq!(session.receive(&ping, info()), Err(SessionError::Closed));
    }
    Ok(())
}

#[test]
fn status_discovery_advertises_release_protocol_and_echoes_then_closes() -> Result<(), SessionError>
{
    // Independently encoded inputs exercise the parent's finite protocol -1 fact.
    let input = handshake(-1, b"discovery", 25565, 1)?;
    for value in [i64::MIN, -1, 0, i64::MAX] {
        let mut session = candidate()?;
        let step = session
            .receive(&input, info())?
            .ok_or(SessionError::UnexpectedPacket)?;
        assert_eq!(step.consumed, input.len());
        assert_eq!(
            step.event,
            SessionEvent::Handshake {
                address: "discovery",
                port: 25565,
            }
        );
        assert_eq!(session.phase(), Phase::AwaitRequest);
        let response = session
            .receive(REQUEST, info())?
            .ok_or(SessionError::UnexpectedPacket)?;
        let SessionEvent::StatusResponse(bytes) = response.event else {
            return Err(SessionError::UnexpectedPacket);
        };
        let packet = decode_uncompressed(&bytes, FRAME)?.ok_or(SessionError::UnexpectedPacket)?;
        assert_eq!(packet.id, 0);
        assert_eq!(packet.consumed, bytes.len());
        let mut reader = Reader::new(packet.payload);
        assert_eq!(
            reader.string_utf8(StringLimits {
                maximum_bytes: 98_301,
                maximum_utf16_units: 32_767,
            })?,
            "{\"version\":{\"name\":\"candidate\",\"protocol\":777},\"players\":{\"max\":1,\"online\":0,\"sample\":[]},\"description\":{\"text\":\"original candidate\"},\"enforcesSecureChat\":false}"
        );
        assert!(reader.remaining().is_empty());
        assert_eq!(session.phase(), Phase::AwaitPing);
        let ping = encode_uncompressed(1, &value.to_be_bytes(), FRAME)?;
        let pong = session
            .receive(&ping, info())?
            .ok_or(SessionError::UnexpectedPacket)?;
        assert_eq!(pong.event, SessionEvent::Pong(ping.clone()));
        assert_eq!(pong.consumed, ping.len());
        assert_eq!(session.phase(), Phase::Closed);
        assert_eq!(session.receive(REQUEST, info()), Err(SessionError::Closed));
    }
    Ok(())
}

#[test]
fn status_version_policy_never_accepts_mismatched_nonstatus_selectors() -> Result<(), SessionError>
{
    let mut session = candidate()?;
    for (protocol, next) in [
        (-1, -1),
        (-1, 0),
        (-1, 2),
        (-1, 3),
        (-1, 4),
        (-1, i32::MAX),
        (-2, 2),
        (i32::MIN, 2),
        (0, 2),
        (776, 2),
        (778, 2),
        (i32::MAX, 2),
    ] {
        assert_eq!(
            session.receive(&handshake(protocol, b"a", 1, next)?, info()),
            Err(SessionError::UnsupportedProtocol {
                received: protocol,
                expected: 777,
            })
        );
        assert_eq!(session.phase(), Phase::Handshake);
    }
    Ok(())
}

#[test]
fn discovery_preserves_incomplete_malformed_and_exact_payload_boundaries()
-> Result<(), SessionError> {
    let valid = handshake(-1, b"a", 1, 1)?;
    let mut session = candidate()?;
    for end in 0..valid.len() {
        assert_eq!(session.receive(&valid[..end], info())?, None);
        assert_eq!(session.phase(), Phase::Handshake);
    }
    let mut trailing = valid.clone();
    trailing[0] += 1;
    trailing.push(0);
    assert_eq!(
        session.receive(&trailing, info()),
        Err(SessionError::TrailingPayload)
    );
    assert_eq!(session.phase(), Phase::Handshake);
    assert_eq!(
        session.receive(&handshake(-1, &[0x80], 1, 1)?, info()),
        Err(SessionError::Wire(WireError::InvalidUtf8))
    );
    assert_eq!(session.phase(), Phase::Handshake);
    session.receive(&valid, info())?;
    assert_eq!(
        session.receive(&encode_uncompressed(99, &[], FRAME)?, info()),
        Err(SessionError::UnexpectedPacket)
    );
    assert_eq!(
        session.receive(&[2, 0, 0], info()),
        Err(SessionError::TrailingPayload)
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    session.receive(REQUEST, info())?;
    for payload in [&[0; 7][..], &[0; 9][..]] {
        let expected = if payload.len() == 7 {
            SessionError::Wire(WireError::Incomplete)
        } else {
            SessionError::TrailingPayload
        };
        assert_eq!(
            session.receive(&encode_uncompressed(1, payload, FRAME)?, info()),
            Err(expected)
        );
        assert_eq!(session.phase(), Phase::AwaitPing);
    }
    Ok(())
}

#[test]
fn incomplete_transport_and_complete_malformed_frames_preserve_phase() -> Result<(), SessionError> {
    let mut session = candidate()?;
    for end in 0..HANDSHAKE.len() {
        assert_eq!(session.receive(&HANDSHAKE[..end], info())?, None);
        assert_eq!(session.phase(), Phase::Handshake);
    }
    for (bytes, expected) in [
        (vec![1, 0], SessionError::Wire(WireError::Incomplete)),
        (
            vec![1, 0x80],
            SessionError::Wire(WireError::TruncatedPacketId),
        ),
        (vec![0], SessionError::Wire(WireError::EmptyFrame)),
        (
            vec![0x80, 0x80, 0x80],
            SessionError::Wire(WireError::LimitExceeded),
        ),
        (
            handshake(777, &[0x80], 1, 1)?,
            SessionError::Wire(WireError::InvalidUtf8),
        ),
    ] {
        assert_eq!(session.receive(&bytes, info()), Err(expected));
        assert_eq!(session.phase(), Phase::Handshake);
    }
    session.receive(HANDSHAKE, info())?;
    session.receive(REQUEST, info())?;
    let ping = [9, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    for end in 0..ping.len() {
        assert_eq!(session.receive(&ping[..end], info())?, None);
        assert_eq!(session.phase(), Phase::AwaitPing);
    }
    for payload in [&[0; 7][..], &[0; 9][..]] {
        let expected = if payload.len() == 7 {
            SessionError::Wire(WireError::Incomplete)
        } else {
            SessionError::TrailingPayload
        };
        assert_eq!(
            session.receive(&encode_uncompressed(1, payload, FRAME)?, info()),
            Err(expected)
        );
        assert_eq!(session.phase(), Phase::AwaitPing);
    }
    Ok(())
}

#[test]
fn protocol_login_transfer_and_order_are_explicit_original_policies() -> Result<(), SessionError> {
    let mut session = candidate()?;
    for (protocol, next, expected) in [
        (
            778,
            2,
            SessionError::UnsupportedProtocol {
                received: 778,
                expected: 777,
            },
        ),
        (
            -2,
            3,
            SessionError::UnsupportedProtocol {
                received: -2,
                expected: 777,
            },
        ),
        (777, 2, SessionError::UnsupportedLogin),
        (777, 3, SessionError::UnsupportedTransfer),
        (777, 4, SessionError::InvalidNextState),
    ] {
        assert_eq!(
            session.receive(&handshake(protocol, b"a", 1, next)?, info()),
            Err(expected)
        );
        assert_eq!(session.phase(), Phase::Handshake);
    }
    session.receive(HANDSHAKE, info())?;
    assert_eq!(
        session.receive(&encode_uncompressed(99, &[], FRAME)?, info()),
        Err(SessionError::UnexpectedPacket)
    );
    assert_eq!(
        session.receive(&[2, 0, 0], info()),
        Err(SessionError::TrailingPayload)
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    session.receive(REQUEST, info())?;
    assert_eq!(
        session.receive(REQUEST, info()),
        Err(SessionError::UnexpectedPacket)
    );
    assert_eq!(session.phase(), Phase::AwaitPing);
    Ok(())
}

#[test]
fn hostname_utf16_and_byte_limits_are_independent_and_standard_utf8() -> Result<(), SessionError> {
    for address in [
        "a".repeat(255),
        "\u{800}".repeat(255),
        format!("{}a", "\u{1f600}".repeat(127)),
    ] {
        let mut session = candidate()?;
        let bytes = handshake(777, address.as_bytes(), 1, 1)?;
        assert_eq!(
            session
                .receive(&bytes, info())?
                .ok_or(SessionError::UnexpectedPacket)?
                .event,
            SessionEvent::Handshake {
                address: &address,
                port: 1
            }
        );
    }
    let mut session = candidate()?;
    for address in [
        "a".repeat(256),
        "\u{800}".repeat(256),
        "\u{1f600}".repeat(128),
    ] {
        assert_eq!(
            session.receive(&handshake(777, address.as_bytes(), 1, 1)?, info()),
            Err(SessionError::Wire(WireError::LimitExceeded))
        );
        assert_eq!(session.phase(), Phase::Handshake);
    }
    for bytes in [&[0xc0, 0x80][..], &[0xed, 0xa0, 0x80][..]] {
        assert_eq!(
            session.receive(&handshake(777, bytes, 1, 1)?, info()),
            Err(SessionError::Wire(WireError::InvalidUtf8))
        );
    }
    assert!(
        session
            .receive(&handshake(777, b"a\0b", 1, 1)?, info())?
            .is_some()
    );
    Ok(())
}

#[test]
fn exact_handshake_payload_rejects_trailing_and_negative_string_lengths() -> Result<(), SessionError>
{
    let mut session = candidate()?;
    let mut trailing = HANDSHAKE.to_vec();
    trailing[0] += 1;
    trailing.push(0);
    assert_eq!(
        session.receive(&trailing, info()),
        Err(SessionError::TrailingPayload)
    );
    let negative = encode_uncompressed(0, &[0x89, 6, 0xff, 0xff, 0xff, 0xff, 0x0f], FRAME)?;
    assert_eq!(
        session.receive(&negative, info()),
        Err(SessionError::Wire(WireError::NegativeLength))
    );
    assert_eq!(session.phase(), Phase::Handshake);
    assert!(session.receive(HANDSHAKE, info())?.is_some());
    Ok(())
}

#[test]
fn escaped_output_byte_unit_and_frame_caps_precede_phase_commit() -> Result<(), SessionError> {
    let escaped = StatusInfo {
        description: "\0\"\\\u{1f600}",
        ..info()
    };
    let mut baseline = candidate()?;
    baseline.receive(HANDSHAKE, info())?;
    let step = baseline
        .receive(REQUEST, escaped)?
        .ok_or(SessionError::UnexpectedPacket)?;
    let SessionEvent::StatusResponse(bytes) = step.event else {
        return Err(SessionError::UnexpectedPacket);
    };
    let packet = decode_uncompressed(&bytes, FRAME)?.ok_or(SessionError::UnexpectedPacket)?;
    let mut reader = Reader::new(packet.payload);
    let json = reader.string_utf8(StringLimits {
        maximum_bytes: 98_301,
        maximum_utf16_units: 32_767,
    })?;
    assert!(json.contains("\\u0000\\\"\\\\\u{1f600}"));
    for (limits, expected_success) in [
        (
            CandidateLimits {
                maximum_status_json_bytes: json.len(),
                ..CandidateLimits::reference_maximum()
            },
            true,
        ),
        (
            CandidateLimits {
                maximum_status_json_bytes: json.len() - 1,
                ..CandidateLimits::reference_maximum()
            },
            false,
        ),
        (
            CandidateLimits {
                maximum_frame_body_bytes: packet.payload.len() + 1,
                ..CandidateLimits::reference_maximum()
            },
            true,
        ),
        (
            CandidateLimits {
                maximum_frame_body_bytes: packet.payload.len(),
                ..CandidateLimits::reference_maximum()
            },
            false,
        ),
    ] {
        let mut session =
            Java26_3StatusCandidate::new(limits).map_err(|_| SessionError::UnexpectedPacket)?;
        session.receive(HANDSHAKE, info())?;
        let result = session.receive(REQUEST, escaped);
        if expected_success {
            assert!(result?.is_some());
            assert_eq!(session.phase(), Phase::AwaitPing);
        } else {
            assert_eq!(
                result,
                Err(SessionError::Status(StatusError::Wire(
                    WireError::LimitExceeded
                )))
            );
            assert_eq!(session.phase(), Phase::AwaitRequest);
        }
    }
    // The escaped description contributes 6+2+2+2 UTF-16 units to JSON.
    let overhead = json.encode_utf16().count() - 12;
    for (units, succeeds) in [(32_767 - overhead, true), (32_768 - overhead, false)] {
        let description = "a".repeat(units);
        let mut session = candidate()?;
        session.receive(HANDSHAKE, info())?;
        let result = session.receive(
            REQUEST,
            StatusInfo {
                description: &description,
                ..info()
            },
        );
        if succeeds {
            assert!(result?.is_some());
            assert_eq!(session.phase(), Phase::AwaitPing);
        } else {
            assert_eq!(
                result,
                Err(SessionError::Status(StatusError::Wire(
                    WireError::LimitExceeded
                )))
            );
            assert_eq!(session.phase(), Phase::AwaitRequest);
        }
    }
    let huge = "a".repeat(32_767);
    let mut session = candidate()?;
    session.receive(HANDSHAKE, info())?;
    assert_eq!(
        session.receive(
            REQUEST,
            StatusInfo {
                description: &huge,
                ..info()
            }
        ),
        Err(SessionError::Status(StatusError::Wire(
            WireError::LimitExceeded
        )))
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    assert_eq!(
        session.receive(
            REQUEST,
            StatusInfo {
                online: 2,
                ..info()
            }
        ),
        Err(SessionError::Status(StatusError::InvalidCounts))
    );
    assert_eq!(session.phase(), Phase::AwaitRequest);
    Ok(())
}
