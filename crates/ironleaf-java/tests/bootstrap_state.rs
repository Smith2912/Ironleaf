//! Original synthetic scalar vectors plus a finite parent-relayed literal body.
//! These are not independently captured traffic or local reference-runtime proof.
use ironleaf_java::bootstrap_state::*;
fn limits() -> BootstrapStateLimits {
    BootstrapStateLimits {
        maximum_payload_bytes: 16,
    }
}
fn show(error: BootstrapStateError) -> String {
    format!("{error:?}")
}
fn vectors() -> Vec<(BootstrapState, Vec<u8>)> {
    vec![
        (
            BootstrapState::Abilities {
                flags: 15,
                fly_speed: -0.0,
                walk_speed: 1.0,
            },
            vec![15, 128, 0, 0, 0, 63, 128, 0, 0],
        ),
        (
            BootstrapState::CacheCenter { x: -1, z: 128 },
            vec![255, 255, 255, 255, 15, 128, 1],
        ),
        (BootstrapState::CacheRadius(128), vec![128, 1]),
        (
            BootstrapState::Health {
                health: 1.0,
                food: 128,
                saturation: -0.0,
            },
            vec![63, 128, 0, 0, 128, 1, 128, 0, 0, 0],
        ),
    ]
}
#[test]
fn four_roles_have_independent_exact_scalar_vectors() -> Result<(), String> {
    for (value, raw) in vectors() {
        let encoded = encode_state(&value, limits()).map_err(show)?;
        assert_eq!(encoded.as_bytes(), raw);
        let decoded = decode_state(value.id(), &raw, limits()).map_err(show)?;
        assert_eq!(
            encode_state(&decoded, limits()).map_err(show)?.as_bytes(),
            raw
        );
        assert_eq!(decoded, value);
    }
    Ok(())
}
#[test]
fn all_prefixes_trailing_unknown_roles_and_exact_caps_refuse() -> Result<(), String> {
    for (value, raw) in vectors() {
        for length in 0..raw.len() {
            assert!(decode_state(value.id(), &raw[..length], limits()).is_err());
        }
        let mut tail = raw.clone();
        tail.push(0);
        assert_eq!(
            decode_state(value.id(), &tail, limits()),
            Err(BootstrapStateError::TrailingPayload)
        );
        let exact = BootstrapStateLimits {
            maximum_payload_bytes: raw.len(),
        };
        assert_eq!(encode_state(&value, exact).map_err(show)?.as_bytes(), raw);
        assert!(decode_state(value.id(), &raw, exact).is_ok());
        let short = BootstrapStateLimits {
            maximum_payload_bytes: raw.len() - 1,
        };
        assert!(matches!(
            encode_state(&value, short),
            Err(BootstrapStateError::PayloadLimit)
        ));
        assert_eq!(
            decode_state(value.id(), &raw, short),
            Err(BootstrapStateError::PayloadLimit)
        );
        assert_eq!(
            decode_state(0x40, &raw, limits()),
            Err(BootstrapStateError::UnknownPacketId(0x40))
        );
        for cap in [0, 17, usize::MAX] {
            let bad = BootstrapStateLimits {
                maximum_payload_bytes: cap,
            };
            assert!(matches!(
                encode_state(&value, bad),
                Err(BootstrapStateError::InvalidLimits)
            ));
            assert_eq!(
                decode_state(value.id(), &raw, bad),
                Err(BootstrapStateError::InvalidLimits)
            );
        }
    }
    assert_eq!(
        decode_state(0x41, &[0; 17], limits()),
        Err(BootstrapStateError::PayloadLimit)
    );
    Ok(())
}
#[test]
fn full_signed_center_domain_and_nonnegative_integer_boundaries() -> Result<(), String> {
    for x in [i32::MIN, -128, -1, 0, 127, 128, i32::MAX] {
        for z in [i32::MIN, -1, 0, i32::MAX] {
            let value = BootstrapState::CacheCenter { x, z };
            let raw = encode_state(&value, limits()).map_err(show)?;
            assert_eq!(
                decode_state(value.id(), raw.as_bytes(), limits()).map_err(show)?,
                value
            );
        }
    }
    for n in [0, 127, 128, i32::MAX] {
        for value in [
            BootstrapState::CacheRadius(n),
            BootstrapState::Health {
                health: 0.0,
                food: n,
                saturation: 0.0,
            },
        ] {
            let raw = encode_state(&value, limits()).map_err(show)?;
            assert_eq!(
                decode_state(value.id(), raw.as_bytes(), limits()).map_err(show)?,
                value
            );
        }
    }
    for n in [-1, i32::MIN] {
        assert!(matches!(
            encode_state(&BootstrapState::CacheRadius(n), limits()),
            Err(BootstrapStateError::NegativeInteger)
        ));
        assert!(matches!(
            encode_state(
                &BootstrapState::Health {
                    health: 0.0,
                    food: n,
                    saturation: 0.0
                },
                limits()
            ),
            Err(BootstrapStateError::NegativeInteger)
        ));
        let (raw, length) = ironleaf_wire::primitive::encode_varint(n);
        assert_eq!(
            decode_state(0x61, &raw[..length], limits()),
            Err(BootstrapStateError::NegativeInteger)
        );
        let mut health = vec![0; 4];
        health.extend_from_slice(&raw[..length]);
        health.extend_from_slice(&[0; 4]);
        assert_eq!(
            decode_state(0x6a, &health, limits()),
            Err(BootstrapStateError::NegativeInteger)
        );
    }
    Ok(())
}
#[test]
fn canonical_varints_required_at_every_integer_field() {
    for raw in [
        vec![128, 0],
        vec![255, 0],
        vec![128, 128, 128, 128, 16],
        vec![128, 128, 128, 128, 128, 0],
    ] {
        assert!(decode_state(0x61, &raw, limits()).is_err());
        for first in [true, false] {
            let mut center = Vec::new();
            if !first {
                center.push(0);
            }
            center.extend_from_slice(&raw);
            if first {
                center.push(0);
            }
            assert!(decode_state(0x60, &center, limits()).is_err());
        }
        let mut health = vec![0; 4];
        health.extend_from_slice(&raw);
        health.extend_from_slice(&[0; 4]);
        assert!(decode_state(0x6a, &health, limits()).is_err());
    }
    assert_eq!(
        decode_state(0x61, &[128, 0], limits()),
        Err(BootstrapStateError::NonCanonical)
    );
}
#[test]
fn float_bits_and_all_flag_values_have_explicit_original_policy() -> Result<(), String> {
    for bits in [0, 0x80000000, 1, 0x007fffff, 0x00800000, 0x7f7fffff] {
        let v = f32::from_bits(bits);
        for value in [
            BootstrapState::Abilities {
                flags: 0,
                fly_speed: v,
                walk_speed: v,
            },
            BootstrapState::Health {
                health: v,
                food: 0,
                saturation: v,
            },
        ] {
            let raw = encode_state(&value, limits()).map_err(show)?;
            let decoded = decode_state(value.id(), raw.as_bytes(), limits()).map_err(show)?;
            assert_eq!(
                encode_state(&decoded, limits()).map_err(show)?.as_bytes(),
                raw.as_bytes()
            );
        }
    }
    for bits in [
        0xbf800000, 0x80000001, 0x7f800000, 0xff800000, 0x7fc00001, 0xffc00001,
    ] {
        let bad = f32::from_bits(bits);
        for first in [true, false] {
            for value in [
                BootstrapState::Abilities {
                    flags: 0,
                    fly_speed: if first { bad } else { 0.0 },
                    walk_speed: if first { 0.0 } else { bad },
                },
                BootstrapState::Health {
                    health: if first { bad } else { 0.0 },
                    food: 0,
                    saturation: if first { 0.0 } else { bad },
                },
            ] {
                assert!(matches!(
                    encode_state(&value, limits()),
                    Err(BootstrapStateError::Scalar)
                ));
                let (id, offset) = match value {
                    BootstrapState::Abilities { .. } => (0x41, if first { 1 } else { 5 }),
                    _ => (0x6a, if first { 0 } else { 5 }),
                };
                let mut raw = vec![0; 9];
                raw[offset..offset + 4].copy_from_slice(&bits.to_be_bytes());
                assert_eq!(
                    decode_state(id, &raw, limits()),
                    Err(BootstrapStateError::Scalar)
                );
            }
        }
    }
    for flags in 0..=u8::MAX {
        let value = BootstrapState::Abilities {
            flags,
            fly_speed: 0.0,
            walk_speed: 0.0,
        };
        let mut raw = vec![0; 9];
        raw[0] = flags;
        if flags <= 15 {
            assert_eq!(
                encode_state(&value, limits()).map_err(show)?.as_bytes(),
                raw
            );
            assert_eq!(decode_state(0x41, &raw, limits()).map_err(show)?, value);
        } else {
            assert!(matches!(
                encode_state(&value, limits()),
                Err(BootstrapStateError::Flags)
            ));
            assert_eq!(
                decode_state(0x41, &raw, limits()),
                Err(BootstrapStateError::Flags)
            );
        }
    }
    Ok(())
}

#[test]
fn parent_relayed_id_and_payload_anchors_preserve_exact_float_bits() -> Result<(), String> {
    // Parent-relayed finite source-derived literals at pin70d659..., not an
    // independently observed startup sequence or a reference execution here.
    let speed = f32::from_bits(0x3d4ccccd);
    let walk = f32::from_bits(0x3dcccccd);
    let anchors = [
        (
            0x41,
            vec![0, 0x3d, 0x4c, 0xcc, 0xcd, 0x3d, 0xcc, 0xcc, 0xcd],
            BootstrapState::Abilities {
                flags: 0,
                fly_speed: speed,
                walk_speed: walk,
            },
        ),
        (
            0x41,
            vec![0x0d, 0x3d, 0x4c, 0xcc, 0xcd, 0x3d, 0xcc, 0xcc, 0xcd],
            BootstrapState::Abilities {
                flags: 0x0d,
                fly_speed: speed,
                walk_speed: walk,
            },
        ),
        (
            0x41,
            vec![7, 0x3d, 0x4c, 0xcc, 0xcd, 0x3d, 0xcc, 0xcc, 0xcd],
            BootstrapState::Abilities {
                flags: 7,
                fly_speed: speed,
                walk_speed: walk,
            },
        ),
        (0x60, vec![0, 0], BootstrapState::CacheCenter { x: 0, z: 0 }),
        (
            0x60,
            vec![0xff, 0xff, 0xff, 0xff, 0x0f, 0x80, 1],
            BootstrapState::CacheCenter { x: -1, z: 128 },
        ),
        (0x61, vec![2], BootstrapState::CacheRadius(2)),
        (
            0x6a,
            vec![0x41, 0xa0, 0, 0, 0x14, 0x40, 0xa0, 0, 0],
            BootstrapState::Health {
                health: f32::from_bits(0x41a00000),
                food: 20,
                saturation: f32::from_bits(0x40a00000),
            },
        ),
    ];
    for (id, raw, expected) in anchors {
        assert_eq!(expected.id(), id);
        let decoded = decode_state(id, &raw, limits()).map_err(show)?;
        assert_eq!(decoded, expected);
        assert_eq!(
            encode_state(&decoded, limits()).map_err(show)?.as_bytes(),
            raw
        );
        assert_eq!(
            encode_state(&expected, limits()).map_err(show)?.as_bytes(),
            raw
        );
    }
    // Packet IDs above are separate API arguments, not payload bytes. Cache
    // radius is a change-event anchor, not evidence it is initially emitted.
    Ok(())
}

#[test]
fn forget_chunk_roundtrips_positive_zero_and_negative_coordinates() -> Result<(), String> {
    let cases = [
        ((0, 0), [0_u8; 8]),
        ((-1, -1), 0xFFFF_FFFF_FFFF_FFFF_u64.to_be_bytes()),
        (
            (-3, 5),
            (((5_i32 as u32 as u64) << 32) | (-3_i32 as u32 as u64)).to_be_bytes(),
        ),
        (
            (12, -9),
            (((-9_i32 as u32 as u64) << 32) | (12_i32 as u32 as u64)).to_be_bytes(),
        ),
    ];
    for ((x, z), expected_bytes) in cases {
        let state = BootstrapState::ForgetChunk { x, z };
        assert_eq!(state.id(), 0x26);
        let encoded = encode_state(&state, limits()).map_err(show)?;
        assert_eq!(encoded.as_bytes(), &expected_bytes);
        let decoded = decode_state(0x26, &expected_bytes, limits()).map_err(show)?;
        assert_eq!(decoded, state);
    }
    for short in 0..8 {
        assert!(decode_state(0x26, &vec![0_u8; short], limits()).is_err());
    }
    assert_eq!(
        decode_state(0x26, &[0_u8; 9], limits()),
        Err(BootstrapStateError::TrailingPayload)
    );
    Ok(())
}
