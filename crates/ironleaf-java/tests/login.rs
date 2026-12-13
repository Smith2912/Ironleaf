//! Independently authored literal login field vectors; source only, never run.
//! No authentication, encryption or external implementation/capture is used.
use ironleaf_java::login::{
    ClientboundLogin as Cb, LoginError, LoginLimits, Properties, Property, ServerboundLogin as Sb,
    decode_clientbound, decode_serverbound, encode_clientbound, encode_serverbound,
};
use ironleaf_wire::{WireError, primitive::encode_varint};

const LIMITS: LoginLimits = LoginLimits {
    maximum_payload_bytes: 16_384,
    maximum_array_bytes: 16_384,
    maximum_rest_bytes: 16_384,
};
const PROFILE: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
const SESSION: [u8; 16] = [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0];
fn varint(bytes: &mut Vec<u8>, value: i32) {
    let (encoded, used) = encode_varint(value);
    bytes.extend_from_slice(&encoded[..used]);
}
fn string(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    varint(&mut bytes, text.len() as i32);
    bytes.extend_from_slice(text.as_bytes());
    bytes
}
fn hello(text: &str) -> Vec<u8> {
    let mut bytes = string(text);
    bytes.extend_from_slice(&PROFILE);
    bytes
}
fn finished_literal() -> Vec<u8> {
    let mut bytes = PROFILE.to_vec();
    bytes.extend_from_slice(&[1, b'A', 1, 1, b'n', 1, b'v', 1, 1, b's']);
    bytes.extend_from_slice(&SESSION);
    bytes
}

#[test]
fn five_serverbound_literal_roles_preserve_field_order_and_payload_only_encoding()
-> Result<(), LoginError> {
    let hello_bytes = [
        1, b'A', 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ];
    for (id, bytes, value) in [
        (
            0,
            &hello_bytes[..],
            Sb::Hello {
                name: "A",
                profile_id: PROFILE,
            },
        ),
        (
            1,
            &[2, 0xaa, 0xbb, 1, 0xcc][..],
            Sb::Key {
                key_bytes: &[0xaa, 0xbb],
                encrypted_challenge: &[0xcc],
            },
        ),
        (
            2,
            &[0xff, 0xff, 0xff, 0xff, 0x0f, 1, 0xaa, 0xbb][..],
            Sb::QueryAnswer {
                transaction_id: -1,
                payload: Some(&[0xaa, 0xbb]),
            },
        ),
        (3, &[][..], Sb::Acknowledged),
        (
            4,
            &[3, b'n', b':', b'k', 1, 2, 0xaa, 0xbb][..],
            Sb::CookieResponse {
                key: "n:k",
                payload: Some(&[0xaa, 0xbb]),
            },
        ),
    ] {
        assert_eq!(value.id(), id);
        assert_eq!(decode_serverbound(id, bytes, LIMITS)?, value);
        assert_eq!(encode_serverbound(&value, LIMITS)?, bytes);
    }
    Ok(())
}

#[test]
fn six_clientbound_literal_roles_include_mandatory_session_uuid() -> Result<(), LoginError> {
    let properties = Properties::from_slice(&[Property {
        name: "n",
        value: "v",
        signature: Some("s"),
    }])?;
    let finished = finished_literal();
    for (id, bytes, value) in [
        (0, &[2, b'{', b'}'][..], Cb::Disconnect { reason: "{}" }),
        (
            1,
            &[0, 2, 0xaa, 0xbb, 1, 0xcc, 1][..],
            Cb::Hello {
                server_id: "",
                public_key: &[0xaa, 0xbb],
                challenge: &[0xcc],
                should_authenticate: true,
            },
        ),
        (
            2,
            finished.as_slice(),
            Cb::Finished {
                profile_id: PROFILE,
                name: "A",
                properties,
                session_id: SESSION,
            },
        ),
        (
            3,
            &[0xff, 0xff, 0xff, 0xff, 0x0f][..],
            Cb::Compression { threshold: -1 },
        ),
        (
            4,
            &[0xac, 2, 3, b'n', b':', b'k', 0xaa, 0xbb][..],
            Cb::Query {
                transaction_id: 300,
                identifier: "n:k",
                payload: &[0xaa, 0xbb],
            },
        ),
        (
            5,
            &[3, b'n', b':', b'k'][..],
            Cb::CookieRequest { key: "n:k" },
        ),
    ] {
        assert_eq!(value.id(), id);
        assert_eq!(decode_clientbound(id, bytes, LIMITS)?, value);
        assert_eq!(encode_clientbound(&value, LIMITS)?, bytes);
    }
    assert_eq!(
        decode_clientbound(2, &finished[..finished.len() - 16], LIMITS),
        Err(LoginError::Wire(WireError::Incomplete))
    );
    Ok(())
}

#[test]
fn nonzero_boolean_groups_decode_true_and_encode_canonical_one() -> Result<(), LoginError> {
    for flag in [1, 2, 0x80, 0xff] {
        let answer_bytes = [0, flag, 0xaa];
        let answer = decode_serverbound(2, &answer_bytes, LIMITS)?;
        assert_eq!(
            answer,
            Sb::QueryAnswer {
                transaction_id: 0,
                payload: Some(&[0xaa])
            }
        );
        assert_eq!(encode_serverbound(&answer, LIMITS)?, [0, 1, 0xaa]);
        let cookie = [1, b'k', flag, 0];
        assert_eq!(
            encode_serverbound(&decode_serverbound(4, &cookie, LIMITS)?, LIMITS)?,
            [1, b'k', 1, 0]
        );
        let hello = [0, 0, 0, flag];
        assert_eq!(
            encode_clientbound(&decode_clientbound(1, &hello, LIMITS)?, LIMITS)?,
            [0, 0, 0, 1]
        );
        let mut finished = finished_literal();
        finished[23] = flag;
        assert_eq!(
            encode_clientbound(&decode_clientbound(2, &finished, LIMITS)?, LIMITS)?,
            finished_literal()
        );
    }
    assert_eq!(
        decode_serverbound(2, &[0, 0], LIMITS)?,
        Sb::QueryAnswer {
            transaction_id: 0,
            payload: None
        }
    );
    assert_eq!(
        encode_serverbound(
            &Sb::QueryAnswer {
                transaction_id: 0,
                payload: Some(&[])
            },
            LIMITS
        )?,
        [0, 1]
    );
    assert_eq!(
        decode_serverbound(2, &[0, 0, 9], LIMITS),
        Err(LoginError::TrailingPayload)
    );
    assert_eq!(
        decode_serverbound(4, &[1, b'k', 0, 9], LIMITS),
        Err(LoginError::TrailingPayload)
    );
    Ok(())
}

#[test]
fn fixed_payloads_reject_every_truncated_prefix_and_trailing_bytes() -> Result<(), LoginError> {
    for (id, bytes) in [
        (0, hello("A")),
        (1, vec![2, 0xaa, 0xbb, 1, 0xcc]),
        (4, vec![1, b'k', 1, 1, 0xaa]),
    ] {
        for end in 0..bytes.len() {
            assert_eq!(
                decode_serverbound(id, &bytes[..end], LIMITS),
                Err(LoginError::Wire(WireError::Incomplete))
            );
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert_eq!(
            decode_serverbound(id, &trailing, LIMITS),
            Err(LoginError::TrailingPayload)
        );
    }
    for (id, bytes) in [
        (0, vec![2, b'{', b'}']),
        (1, vec![0, 2, 0xaa, 0xbb, 1, 0xcc, 1]),
        (2, finished_literal()),
        (3, vec![0xac, 2]),
        (5, vec![1, b'k']),
    ] {
        for end in 0..bytes.len() {
            assert_eq!(
                decode_clientbound(id, &bytes[..end], LIMITS),
                Err(LoginError::Wire(WireError::Incomplete))
            );
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert_eq!(
            decode_clientbound(id, &trailing, LIMITS),
            Err(LoginError::TrailingPayload)
        );
    }
    assert_eq!(
        decode_serverbound(3, &[0], LIMITS),
        Err(LoginError::TrailingPayload)
    );
    for id in [-1, 5, i32::MAX] {
        assert_eq!(
            decode_serverbound(id, &[], LIMITS),
            Err(LoginError::UnknownPacketId(id))
        );
    }
    for id in [-1, 6, i32::MAX] {
        assert_eq!(
            decode_clientbound(id, &[], LIMITS),
            Err(LoginError::UnknownPacketId(id))
        );
    }
    Ok(())
}

#[test]
fn arrays_are_operator_bounded_with_no_invented_key_512_cap_and_cookie_5120_cap()
-> Result<(), LoginError> {
    let key = vec![0xaa; 600];
    let mut key_bytes = Vec::new();
    varint(&mut key_bytes, 600);
    key_bytes.extend_from_slice(&key);
    key_bytes.push(0);
    assert_eq!(
        decode_serverbound(1, &key_bytes, LIMITS)?,
        Sb::Key {
            key_bytes: &key,
            encrypted_challenge: &[]
        }
    );
    assert_eq!(
        encode_serverbound(
            &Sb::Key {
                key_bytes: &key,
                encrypted_challenge: &[]
            },
            LIMITS
        )?,
        key_bytes
    );
    let narrow = LoginLimits {
        maximum_array_bytes: 599,
        ..LIMITS
    };
    assert_eq!(
        decode_serverbound(1, &key_bytes, narrow),
        Err(LoginError::ArrayLimit)
    );
    assert_eq!(
        encode_serverbound(
            &Sb::Key {
                key_bytes: &key,
                encrypted_challenge: &[]
            },
            narrow
        ),
        Err(LoginError::ArrayLimit)
    );
    let mut client = vec![0];
    client.extend_from_slice(&key_bytes);
    client.push(1);
    assert_eq!(
        decode_clientbound(1, &client, LIMITS)?,
        Cb::Hello {
            server_id: "",
            public_key: &key,
            challenge: &[],
            should_authenticate: true
        }
    );
    for (length, succeeds) in [(5120, true), (5121, false)] {
        let data = vec![0xbb; length];
        let mut bytes = vec![1, b'k', 1];
        varint(&mut bytes, length as i32);
        bytes.extend_from_slice(&data);
        let value = Sb::CookieResponse {
            key: "k",
            payload: Some(&data),
        };
        if succeeds {
            assert_eq!(decode_serverbound(4, &bytes, LIMITS)?, value);
            assert_eq!(encode_serverbound(&value, LIMITS)?, bytes);
        } else {
            assert_eq!(
                decode_serverbound(4, &bytes, LIMITS),
                Err(LoginError::ArrayLimit)
            );
            assert_eq!(
                encode_serverbound(&value, LIMITS),
                Err(LoginError::ArrayLimit)
            );
        }
    }
    assert_eq!(
        decode_serverbound(1, &[0xff, 0xff, 0xff, 0xff, 0x0f], LIMITS),
        Err(LoginError::Wire(WireError::NegativeLength))
    );
    assert_eq!(
        decode_serverbound(1, &[0xff, 0xff, 0xff, 0xff, 7], LIMITS),
        Err(LoginError::ArrayLimit)
    );
    Ok(())
}

#[test]
fn string_units_bytes_and_utf8_are_checked_without_identifier_or_json_syntax_claims()
-> Result<(), LoginError> {
    for text in ["a".repeat(16), "\u{800}".repeat(16), "\u{1f600}".repeat(8)] {
        assert_eq!(
            decode_serverbound(0, &hello(&text), LIMITS)?,
            Sb::Hello {
                name: &text,
                profile_id: PROFILE
            }
        );
        assert_eq!(
            encode_serverbound(
                &Sb::Hello {
                    name: &text,
                    profile_id: PROFILE
                },
                LIMITS
            )?,
            hello(&text)
        );
    }
    for text in ["a".repeat(17), "\u{800}".repeat(17), "\u{1f600}".repeat(9)] {
        assert_eq!(
            decode_serverbound(0, &hello(&text), LIMITS),
            Err(LoginError::StringLimit)
        );
        assert_eq!(
            encode_serverbound(
                &Sb::Hello {
                    name: &text,
                    profile_id: PROFILE
                },
                LIMITS
            ),
            Err(LoginError::StringLimit)
        );
    }
    for bytes in [
        &[1, 0x80][..],
        &[2, 0xc0, 0x80][..],
        &[3, 0xed, 0xa0, 0x80][..],
    ] {
        assert_eq!(
            decode_serverbound(0, bytes, LIMITS),
            Err(LoginError::Wire(WireError::InvalidUtf8))
        );
    }
    assert_eq!(
        decode_clientbound(0, &[1, b'x'], LIMITS)?,
        Cb::Disconnect { reason: "x" }
    );
    assert_eq!(
        decode_clientbound(5, &[1, b' '], LIMITS)?,
        Cb::CookieRequest { key: " " }
    );
    let text = "a".repeat(20);
    let mut bytes = string(&text);
    bytes.extend_from_slice(&[0, 0, 0]);
    assert!(decode_clientbound(1, &bytes, LIMITS).is_ok());
    bytes = string(&"a".repeat(21));
    bytes.extend_from_slice(&[0, 0, 0]);
    assert_eq!(
        decode_clientbound(1, &bytes, LIMITS),
        Err(LoginError::StringLimit)
    );
    Ok(())
}

#[test]
fn property_count_and_individual_string_caps_are_bounded_and_preserve_order()
-> Result<(), LoginError> {
    let property = Property {
        name: "n",
        value: "v",
        signature: None,
    };
    let sixteen = [property; 16];
    let properties = Properties::from_slice(&sixteen)?;
    assert_eq!(properties.len(), 16);
    assert!(!properties.is_empty());
    assert_eq!(properties.iter().collect::<Vec<_>>(), sixteen);
    assert_eq!(properties.get(15), Some(property));
    assert_eq!(properties.get(16), None);
    let encoded = encode_clientbound(
        &Cb::Finished {
            profile_id: PROFILE,
            name: "A",
            properties,
            session_id: SESSION,
        },
        LIMITS,
    )?;
    assert_eq!(
        decode_clientbound(2, &encoded, LIMITS)?,
        Cb::Finished {
            profile_id: PROFILE,
            name: "A",
            properties,
            session_id: SESSION
        }
    );
    assert_eq!(
        Properties::from_slice(&[property; 17]),
        Err(LoginError::PropertyLimit)
    );
    let mut hostile = PROFILE.to_vec();
    hostile.extend_from_slice(&[1, b'A', 17]);
    assert_eq!(
        decode_clientbound(2, &hostile, LIMITS),
        Err(LoginError::PropertyLimit)
    );
    let mut negative = PROFILE.to_vec();
    negative.extend_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert_eq!(
        decode_clientbound(2, &negative, LIMITS),
        Err(LoginError::Wire(WireError::NegativeLength))
    );
    let long_name = "n".repeat(65);
    let long_signature = "s".repeat(1025);
    for property in [
        Property {
            name: &long_name,
            value: "v",
            signature: None,
        },
        Property {
            name: "n",
            value: "v",
            signature: Some(&long_signature),
        },
    ] {
        assert_eq!(
            encode_clientbound(
                &Cb::Finished {
                    profile_id: PROFILE,
                    name: "A",
                    properties: Properties::from_slice(&[property])?,
                    session_id: SESSION
                },
                LIMITS
            ),
            Err(LoginError::StringLimit)
        );
    }
    Ok(())
}

#[test]
fn optional_rest_and_query_rest_are_exact_and_share_operator_rest_cap() -> Result<(), LoginError> {
    let zero = LoginLimits {
        maximum_rest_bytes: 0,
        ..LIMITS
    };
    assert_eq!(
        decode_serverbound(2, &[0, 1], zero)?,
        Sb::QueryAnswer {
            transaction_id: 0,
            payload: Some(&[])
        }
    );
    assert_eq!(
        decode_serverbound(2, &[0, 1, 0xaa], zero),
        Err(LoginError::RestLimit)
    );
    assert_eq!(
        encode_serverbound(
            &Sb::QueryAnswer {
                transaction_id: 0,
                payload: Some(&[0xaa])
            },
            zero
        ),
        Err(LoginError::RestLimit)
    );
    assert_eq!(
        decode_clientbound(4, &[0, 1, b'k'], zero)?,
        Cb::Query {
            transaction_id: 0,
            identifier: "k",
            payload: &[]
        }
    );
    assert_eq!(
        decode_clientbound(4, &[0, 1, b'k', 0xaa], zero),
        Err(LoginError::RestLimit)
    );
    assert_eq!(
        encode_clientbound(
            &Cb::Query {
                transaction_id: 0,
                identifier: "k",
                payload: &[0xaa]
            },
            zero
        ),
        Err(LoginError::RestLimit)
    );
    assert_eq!(
        decode_serverbound(2, &[0], LIMITS),
        Err(LoginError::Wire(WireError::Incomplete))
    );
    Ok(())
}

#[test]
fn payload_and_invalid_policy_limits_preflight_decoders_and_encoders() -> Result<(), LoginError> {
    for limits in [
        LoginLimits {
            maximum_payload_bytes: 0,
            maximum_array_bytes: 0,
            maximum_rest_bytes: 0,
        },
        LoginLimits {
            maximum_payload_bytes: i32::MAX as usize + 1,
            maximum_array_bytes: 0,
            maximum_rest_bytes: 0,
        },
        LoginLimits {
            maximum_payload_bytes: 1,
            maximum_array_bytes: 2,
            maximum_rest_bytes: 0,
        },
        LoginLimits {
            maximum_payload_bytes: 1,
            maximum_array_bytes: 0,
            maximum_rest_bytes: 2,
        },
    ] {
        assert_eq!(limits.validate(), Err(LoginError::InvalidLimits));
        assert_eq!(
            decode_serverbound(3, &[], limits),
            Err(LoginError::InvalidLimits)
        );
        assert_eq!(
            encode_serverbound(&Sb::Acknowledged, limits),
            Err(LoginError::InvalidLimits)
        );
    }
    let exact = LoginLimits {
        maximum_payload_bytes: 18,
        maximum_array_bytes: 0,
        maximum_rest_bytes: 0,
    };
    let short = LoginLimits {
        maximum_payload_bytes: 17,
        ..exact
    };
    let bytes = hello("A");
    assert!(decode_serverbound(0, &bytes, exact).is_ok());
    assert_eq!(
        encode_serverbound(
            &Sb::Hello {
                name: "A",
                profile_id: PROFILE
            },
            exact
        )?,
        bytes
    );
    assert_eq!(
        decode_serverbound(0, &bytes, short),
        Err(LoginError::PayloadLimit)
    );
    assert_eq!(
        encode_serverbound(
            &Sb::Hello {
                name: "A",
                profile_id: PROFILE
            },
            short
        ),
        Err(LoginError::PayloadLimit)
    );
    assert_eq!(
        PROFILE,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
    );
    Ok(())
}

#[test]
fn disconnect_large_reference_cap_is_distinct_from_small_operator_payload_cap()
-> Result<(), LoginError> {
    let wide = LoginLimits {
        maximum_payload_bytes: 800_000,
        maximum_array_bytes: 0,
        maximum_rest_bytes: 0,
    };
    let exact = "\u{800}".repeat(262_144);
    let bytes = string(&exact);
    assert_eq!(
        decode_clientbound(0, &bytes, wide)?,
        Cb::Disconnect { reason: &exact }
    );
    assert_eq!(
        encode_clientbound(&Cb::Disconnect { reason: &exact }, wide)?,
        bytes
    );
    let excessive = "a".repeat(262_145);
    let bytes = string(&excessive);
    assert_eq!(
        decode_clientbound(0, &bytes, wide),
        Err(LoginError::StringLimit)
    );
    assert_eq!(
        encode_clientbound(&Cb::Disconnect { reason: &excessive }, wide),
        Err(LoginError::StringLimit)
    );
    assert_eq!(
        decode_clientbound(0, &string(&exact), LIMITS),
        Err(LoginError::PayloadLimit)
    );
    Ok(())
}

#[test]
fn wide_name_identifier_value_and_property_field_limits_use_independent_payloads()
-> Result<(), LoginError> {
    let wide = LoginLimits {
        maximum_payload_bytes: 1_000_000,
        maximum_array_bytes: 0,
        maximum_rest_bytes: 0,
    };
    for (units, succeeds) in [(16, true), (17, false)] {
        let player_name = "a".repeat(units);
        let mut finished = PROFILE.to_vec();
        finished.extend_from_slice(&string(&player_name));
        finished.push(0);
        finished.extend_from_slice(&SESSION);
        if succeeds {
            assert_eq!(
                decode_clientbound(2, &finished, wide)?,
                Cb::Finished {
                    profile_id: PROFILE,
                    name: &player_name,
                    properties: Properties::from_slice(&[])?,
                    session_id: SESSION
                }
            );
        } else {
            assert_eq!(
                decode_clientbound(2, &finished, wide),
                Err(LoginError::StringLimit)
            );
        }
    }
    for (units, succeeds) in [(32767, true), (32768, false)] {
        let text = "a".repeat(units);
        let identifier = string(&text);
        let mut query = vec![0];
        query.extend_from_slice(&identifier);
        if succeeds {
            assert_eq!(
                decode_clientbound(5, &identifier, wide)?,
                Cb::CookieRequest { key: &text }
            );
            assert_eq!(
                decode_clientbound(4, &query, wide)?,
                Cb::Query {
                    transaction_id: 0,
                    identifier: &text,
                    payload: &[]
                }
            );
        } else {
            assert_eq!(
                decode_clientbound(5, &identifier, wide),
                Err(LoginError::StringLimit)
            );
            assert_eq!(
                decode_clientbound(4, &query, wide),
                Err(LoginError::StringLimit)
            );
        }
    }
    let name = "p".repeat(64);
    let value = "v".repeat(32767);
    let signature = "\u{1f600}".repeat(512);
    let property_payload = |name: &str, value: &str, signature: &str| {
        let mut bytes = PROFILE.to_vec();
        bytes.extend_from_slice(&[1, b'A', 1]);
        bytes.extend_from_slice(&string(name));
        bytes.extend_from_slice(&string(value));
        bytes.push(1);
        bytes.extend_from_slice(&string(signature));
        bytes.extend_from_slice(&SESSION);
        bytes
    };
    let bytes = property_payload(&name, &value, &signature);
    let expected = Cb::Finished {
        profile_id: PROFILE,
        name: "A",
        properties: Properties::from_slice(&[Property {
            name: &name,
            value: &value,
            signature: Some(&signature),
        }])?,
        session_id: SESSION,
    };
    assert_eq!(decode_clientbound(2, &bytes, wide)?, expected);
    assert_eq!(encode_clientbound(&expected, wide)?, bytes);
    for bytes in [
        property_payload(&"p".repeat(65), &value, &signature),
        property_payload(&name, &"v".repeat(32768), &signature),
        property_payload(&name, &value, &"s".repeat(1025)),
    ] {
        assert_eq!(
            decode_clientbound(2, &bytes, wide),
            Err(LoginError::StringLimit)
        );
    }
    Ok(())
}

#[test]
fn finished_rejects_one_extra_utf16_unit_in_each_outbound_field() -> Result<(), LoginError> {
    let limits = LoginLimits {
        maximum_payload_bytes: 131072,
        ..LIMITS
    };
    let exact = [
        "😀".repeat(8),
        "😀".repeat(32),
        format!("{}x", "😀".repeat(16383)),
        "😀".repeat(512),
    ];
    for field in 0..=exact.len() {
        let mut values = exact.clone();
        if let Some(value) = values.get_mut(field) {
            value.push('x');
        }
        let [name, key, value, signature] = &values;
        let finished = Cb::Finished {
            profile_id: PROFILE,
            name,
            properties: Properties::from_slice(&[Property {
                name: key,
                value,
                signature: Some(signature),
            }])?,
            session_id: SESSION,
        };
        let result = encode_clientbound(&finished, limits);
        if field == exact.len() {
            assert_eq!(decode_clientbound(2, &result?, limits)?, finished);
        } else {
            assert_eq!(result, Err(LoginError::StringLimit));
        }
    }
    Ok(())
}
