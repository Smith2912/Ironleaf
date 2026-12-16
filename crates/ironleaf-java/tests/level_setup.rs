//! Original synthetic fixtures and finite parent-relayed source-derived literals.
//! No independent reference capture, client execution or startup transcript.
use ironleaf_java::level_setup::*;
fn limits() -> LevelLimits {
    LevelLimits {
        maximum_payload_bytes: 256,
    }
}
fn show(error: LevelError) -> String {
    format!("{error:?}")
}
fn hex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err("fixture hex width".into());
    }
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let s = core::str::from_utf8(pair).map_err(|_| "fixture utf8")?;
            u8::from_str_radix(s, 16).map_err(|_| "fixture hex".into())
        })
        .collect()
}
fn anchors() -> Result<Vec<(i32, Vec<u8>)>, String> {
    Ok(vec![
        (0x0a, hex("0200")?),
        (
            0x2c,
            hex("3ff0000000000000c000000000000000403000000000000040400000000000001440050f")?,
        ),
        (0x73, hex("00000000000000010100ac023f0000003f800000")?),
        (
            0x63,
            hex("136d696e6563726166743a6f766572776f726c640000007ffffff04042b40000c1f00000")?,
        ),
        (0x82, hex("41a0000000")?),
        (0x83, hex("00")?),
    ])
}
fn clocks(values: &[WorldClock]) -> Result<ClockList, String> {
    ClockList::new(values).map_err(show)
}
#[test]
fn parent_literals_have_exact_independent_fields_and_byte_roundtrips() -> Result<(), String> {
    for (id, raw) in anchors()? {
        let value = decode_level(id, &raw, limits()).map_err(show)?;
        assert_eq!(value.id(), id);
        assert_eq!(
            encode_level(&value, limits()).map_err(show)?.as_bytes(),
            raw
        );
        match value {
            LevelSetup::Difficulty { difficulty, locked } => {
                assert_eq!(difficulty, 2);
                assert!(!locked);
            }
            LevelSetup::Border(b) => assert_eq!(
                b,
                Border {
                    center_x: 1.0,
                    center_z: -2.0,
                    current_size: 16.0,
                    target_size: 32.0,
                    remaining_ticks: 20,
                    absolute_maximum: 64,
                    warning_blocks: 5,
                    warning_ticks: 15
                }
            ),
            LevelSetup::Clocks { game_time, clocks } => {
                assert_eq!(game_time, 1);
                assert_eq!(
                    clocks.entries(),
                    &[WorldClock {
                        id: 0,
                        total_ticks: 300,
                        partial_ticks: 0.5,
                        rate: 1.0
                    }]
                );
            }
            LevelSetup::DefaultSpawn {
                dimension,
                packed_position,
                yaw,
                pitch,
            } => {
                assert_eq!(dimension, "minecraft:overworld");
                assert_eq!(packed_position, 0x0000007ffffff040);
                assert_eq!(yaw.to_bits(), 90.0_f32.to_bits());
                assert_eq!(pitch.to_bits(), (-30.0_f32).to_bits());
            }
            LevelSetup::TickRate { rate, frozen } => {
                assert_eq!(rate.to_bits(), 20.0_f32.to_bits());
                assert!(!frozen);
            }
            LevelSetup::TickSteps(n) => assert_eq!(n, 0),
        }
    }
    Ok(())
}
#[test]
fn every_prefix_trailing_id_and_current_quota_are_closed() -> Result<(), String> {
    for (id, raw) in anchors()? {
        for n in 0..raw.len() {
            assert!(decode_level(id, &raw[..n], limits()).is_err());
        }
        let mut tail = raw.clone();
        tail.push(0);
        assert_eq!(
            decode_level(id, &tail, limits()),
            Err(LevelError::TrailingPayload)
        );
        let value = decode_level(id, &raw, limits()).map_err(show)?;
        let exact = LevelLimits {
            maximum_payload_bytes: raw.len(),
        };
        assert_eq!(encode_level(&value, exact).map_err(show)?.as_bytes(), raw);
        if raw.len() > 1 {
            let low = LevelLimits {
                maximum_payload_bytes: raw.len() - 1,
            };
            assert!(matches!(
                encode_level(&value, low),
                Err(LevelError::PayloadLimit)
            ));
            assert_eq!(decode_level(id, &raw, low), Err(LevelError::PayloadLimit));
        }
        assert_eq!(
            decode_level(-1, &raw, limits()),
            Err(LevelError::UnknownPacketId(-1))
        );
        for maximum_payload_bytes in [0, 257, usize::MAX] {
            let invalid = LevelLimits {
                maximum_payload_bytes,
            };
            assert_eq!(
                decode_level(id, &raw, invalid),
                Err(LevelError::InvalidLimits)
            );
            assert!(matches!(
                encode_level(&value, invalid),
                Err(LevelError::InvalidLimits)
            ));
        }
    }
    assert_eq!(
        decode_level(0x0a, &[0; 257], limits()),
        Err(LevelError::PayloadLimit)
    );
    Ok(())
}
#[test]
fn signed_varlong_and_gametime_full_domains_preserve_nonzigzag_bits() -> Result<(), String> {
    for (ticks, expected) in [
        (0, "00"),
        (127, "7f"),
        (128, "8001"),
        (i64::MAX, "ffffffffffffffff7f"),
        (-1, "ffffffffffffffffff01"),
        (i64::MIN, "80808080808080808001"),
    ] {
        for game_time in [i64::MIN, -1, 0, i64::MAX] {
            let value = LevelSetup::Clocks {
                game_time,
                clocks: clocks(&[WorldClock {
                    id: 0,
                    total_ticks: ticks,
                    partial_ticks: -0.0,
                    rate: 0.0,
                }])?,
            };
            let raw = encode_level(&value, limits()).map_err(show)?;
            assert_eq!(&raw.as_bytes()[..8], &game_time.to_be_bytes());
            let expected = hex(expected)?;
            assert_eq!(&raw.as_bytes()[10..10 + expected.len()], expected);
            let decoded = decode_level(0x73, raw.as_bytes(), limits()).map_err(show)?;
            assert_eq!(
                encode_level(&decoded, limits()).map_err(show)?.as_bytes(),
                raw.as_bytes()
            );
        }
    }
    Ok(())
}
#[test]
fn clock_count_direct_ids_all_entries_and_unordered_input_are_retained() -> Result<(), String> {
    let entries = [
        WorldClock {
            id: i32::MAX,
            total_ticks: -1,
            partial_ticks: 2.0,
            rate: 0.0,
        },
        WorldClock {
            id: 2,
            total_ticks: 1,
            partial_ticks: -1.0,
            rate: 2.0,
        },
        WorldClock {
            id: 1,
            total_ticks: i64::MIN,
            partial_ticks: -0.0,
            rate: f32::MAX,
        },
        WorldClock {
            id: 0,
            total_ticks: i64::MAX,
            partial_ticks: f32::MAX,
            rate: f32::from_bits(1),
        },
    ];
    for n in 0..=4 {
        let value = LevelSetup::Clocks {
            game_time: 0,
            clocks: clocks(&entries[..n])?,
        };
        let raw = encode_level(&value, limits()).map_err(show)?;
        match decode_level(0x73, raw.as_bytes(), limits()).map_err(show)? {
            LevelSetup::Clocks { clocks, .. } => assert_eq!(clocks.entries(), &entries[..n]),
            _ => return Err("clock role".into()),
        }
    }
    assert!(matches!(
        ClockList::new(&[entries[0]; 5]),
        Err(LevelError::ClockCount)
    ));
    for count in [-1, 5, i32::MAX] {
        let mut raw = vec![0; 8];
        let (b, n) = ironleaf_wire::primitive::encode_varint(count);
        raw.extend_from_slice(&b[..n]);
        assert_eq!(
            decode_level(0x73, &raw, limits()),
            Err(LevelError::ClockCount)
        );
    }
    let value = LevelSetup::Clocks {
        game_time: 0,
        clocks: clocks(&[WorldClock {
            id: -1,
            ..entries[0]
        }])?,
    };
    assert!(matches!(
        encode_level(&value, limits()),
        Err(LevelError::NegativeInteger)
    ));
    Ok(())
}
#[test]
fn canonical_varints_varlong_overflow_and_semantic_negatives_refuse() -> Result<(), String> {
    for raw in [
        vec![0x80, 0],
        vec![0xff, 0],
        vec![0x80; 10],
        vec![0xff; 9].into_iter().chain([2]).collect(),
    ] {
        let mut clocks = vec![0; 10];
        clocks[8] = 1;
        clocks.extend_from_slice(&raw);
        clocks.extend_from_slice(&[0; 8]);
        assert!(decode_level(0x73, &clocks, limits()).is_err());
        let mut border = vec![0; 32];
        border.extend_from_slice(&raw);
        border.extend_from_slice(&[0; 3]);
        assert!(decode_level(0x2c, &border, limits()).is_err());
    }
    for (id, raw) in [
        (0x0a, vec![0x80, 0, 0]),
        (0x83, vec![0x80, 0]),
        (0x73, vec![0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0]),
        (0x63, vec![0x80, 0]),
    ] {
        assert!(decode_level(id, &raw, limits()).is_err());
    }
    for difficulty in [4, 255] {
        assert!(matches!(
            encode_level(
                &LevelSetup::Difficulty {
                    difficulty,
                    locked: false
                },
                limits()
            ),
            Err(LevelError::Difficulty)
        ));
        let (encoded, length) = ironleaf_wire::primitive::encode_varint(i32::from(difficulty));
        let mut raw = encoded[..length].to_vec();
        raw.push(0);
        assert_eq!(
            decode_level(0x0a, &raw, limits()),
            Err(LevelError::Difficulty)
        );
    }
    for id in [0x0a, 0x82] {
        let raw = if id == 0x0a {
            vec![0, 2]
        } else {
            vec![0, 0, 0, 0, 2]
        };
        assert_eq!(decode_level(id, &raw, limits()), Err(LevelError::Boolean));
    }
    assert!(matches!(
        encode_level(&LevelSetup::TickSteps(-1), limits()),
        Err(LevelError::NegativeInteger)
    ));
    let border = Border {
        center_x: 0.0,
        center_z: 0.0,
        current_size: 0.0,
        target_size: 0.0,
        remaining_ticks: 0,
        absolute_maximum: 0,
        warning_blocks: 0,
        warning_ticks: 0,
    };
    for field in 0..4 {
        let mut b = border;
        match field {
            0 => b.remaining_ticks = -1,
            1 => b.absolute_maximum = -1,
            2 => b.warning_blocks = -1,
            _ => b.warning_ticks = -1,
        };
        assert!(matches!(
            encode_level(&LevelSetup::Border(b), limits()),
            Err(LevelError::NegativeInteger)
        ));
    }
    Ok(())
}
#[test]
fn identifier_limits_and_raw_packedposition_and_angles_are_independent() -> Result<(), String> {
    for packed_position in [i64::MIN, -1, 0, i64::MAX] {
        let value = LevelSetup::DefaultSpawn {
            dimension: "a:b",
            packed_position,
            yaw: f32::MAX,
            pitch: -100.0,
        };
        let raw = encode_level(&value, limits()).map_err(show)?;
        assert_eq!(
            decode_level(0x63, raw.as_bytes(), limits()).map_err(show)?,
            value
        );
    }
    let exact = format!("a:{}", "b".repeat(126));
    assert_eq!(exact.len(), 128);
    let value = LevelSetup::DefaultSpawn {
        dimension: &exact,
        packed_position: 0,
        yaw: -0.0,
        pitch: 0.0,
    };
    let raw = encode_level(&value, limits()).map_err(show)?;
    assert!(decode_level(0x63, raw.as_bytes(), limits()).is_ok());
    for name in ["a:", ":b", "a:b:c", "A:b", "a:é", "missing", "a:b b"] {
        let value = LevelSetup::DefaultSpawn {
            dimension: name,
            packed_position: 0,
            yaw: 0.0,
            pitch: 0.0,
        };
        assert!(matches!(
            encode_level(&value, limits()),
            Err(LevelError::Identifier)
        ));
        let mut raw = vec![name.len() as u8];
        raw.extend_from_slice(name.as_bytes());
        raw.extend_from_slice(&[0; 16]);
        assert!(decode_level(0x63, &raw, limits()).is_err());
    }
    let long = format!("a:{}", "b".repeat(127));
    assert!(matches!(
        encode_level(
            &LevelSetup::DefaultSpawn {
                dimension: &long,
                packed_position: 0,
                yaw: 0.0,
                pitch: 0.0
            },
            limits()
        ),
        Err(LevelError::Identifier)
    ));
    assert!(decode_level(0x63, &[1, 0xff], limits()).is_err());
    Ok(())
}
#[test]
fn each_float_field_rejects_nonfinite_and_preserves_valid_zero_bits() -> Result<(), String> {
    let base = Border {
        center_x: 0.0,
        center_z: 0.0,
        current_size: 0.0,
        target_size: 0.0,
        remaining_ticks: 0,
        absolute_maximum: 0,
        warning_blocks: 0,
        warning_ticks: 0,
    };
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for field in 0..4 {
            let mut b = base;
            match field {
                0 => b.center_x = bad,
                1 => b.center_z = bad,
                2 => b.current_size = bad,
                _ => b.target_size = bad,
            };
            assert!(matches!(
                encode_level(&LevelSetup::Border(b), limits()),
                Err(LevelError::Scalar)
            ));
            let mut raw = encode_level(&LevelSetup::Border(base), limits())
                .map_err(show)?
                .as_bytes()
                .to_vec();
            raw[field * 8..field * 8 + 8].copy_from_slice(&bad.to_be_bytes());
            assert_eq!(decode_level(0x2c, &raw, limits()), Err(LevelError::Scalar));
        }
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for (id, mut raw, offset) in [
            (0x82, vec![0; 5], 0),
            (0x73, vec![0; 19], 11),
            (0x73, vec![0; 19], 15),
            (
                0x63,
                vec![
                    3, b'a', b':', b'b', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                ],
                12,
            ),
            (
                0x63,
                vec![
                    3, b'a', b':', b'b', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                ],
                16,
            ),
        ] {
            if id == 0x73 {
                raw[8] = 1;
            }
            raw[offset..offset + 4].copy_from_slice(&bad.to_be_bytes());
            assert_eq!(decode_level(id, &raw, limits()), Err(LevelError::Scalar));
        }
    }
    for value in [
        LevelSetup::TickRate {
            rate: -0.0,
            frozen: true,
        },
        LevelSetup::Border(Border {
            center_x: -0.0,
            center_z: -f64::MAX,
            current_size: -0.0,
            target_size: f64::from_bits(1),
            ..base
        }),
        LevelSetup::Clocks {
            game_time: -1,
            clocks: clocks(&[WorldClock {
                id: 0,
                total_ticks: -1,
                partial_ticks: -0.0,
                rate: -0.0,
            }])?,
        },
    ] {
        let raw = encode_level(&value, limits()).map_err(show)?;
        let decoded = decode_level(value.id(), raw.as_bytes(), limits()).map_err(show)?;
        assert_eq!(
            encode_level(&decoded, limits()).map_err(show)?.as_bytes(),
            raw.as_bytes()
        );
    }
    assert!(matches!(
        encode_level(
            &LevelSetup::TickRate {
                rate: -1.0,
                frozen: false
            },
            limits()
        ),
        Err(LevelError::Scalar)
    ));
    for b in [
        Border {
            current_size: -1.0,
            ..base
        },
        Border {
            target_size: -1.0,
            ..base
        },
    ] {
        assert!(matches!(
            encode_level(&LevelSetup::Border(b), limits()),
            Err(LevelError::Scalar)
        ));
    }
    Ok(())
}

#[test]
fn duplicate_direct_clock_ids_refuse_without_imposing_an_order() -> Result<(), String> {
    let first = WorldClock {
        id: 0,
        total_ticks: 1,
        partial_ticks: 0.0,
        rate: 1.0,
    };
    let duplicate = WorldClock {
        id: 0,
        total_ticks: 2,
        partial_ticks: 0.5,
        rate: 0.0,
    };
    assert!(matches!(
        ClockList::new(&[first, duplicate]),
        Err(LevelError::DuplicateClock)
    ));
    let mut raw = vec![0; 8];
    raw.push(2);
    // Both holders are direct ID0, with different otherwise valid tick fields.
    raw.extend_from_slice(&[0, 1]);
    raw.extend_from_slice(&0.0_f32.to_be_bytes());
    raw.extend_from_slice(&1.0_f32.to_be_bytes());
    raw.extend_from_slice(&[0, 2]);
    raw.extend_from_slice(&0.5_f32.to_be_bytes());
    raw.extend_from_slice(&0.0_f32.to_be_bytes());
    assert_eq!(
        decode_level(0x73, &raw, limits()),
        Err(LevelError::DuplicateClock)
    );
    for ids in [[3, 0], [0, 3]] {
        let value = LevelSetup::Clocks {
            game_time: 0,
            clocks: clocks(&[
                WorldClock {
                    id: ids[0],
                    ..first
                },
                WorldClock {
                    id: ids[1],
                    ..duplicate
                },
            ])?,
        };
        let output = encode_level(&value, limits()).map_err(show)?;
        assert_eq!(
            decode_level(0x73, output.as_bytes(), limits()).map_err(show)?,
            value
        );
    }
    Ok(())
}
