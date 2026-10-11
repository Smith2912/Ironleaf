//! Parent-qualified synthetic Join literals plus original policy fixtures.
//! x:a and numeric holder0 are fictional; no registry/client/auth proof follows.
use ironleaf_java::join::*;
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed, encode_uncompressed},
    primitive::encode_varint,
};
fn limits() -> JoinLimits {
    JoinLimits {
        maximum_payload_bytes: 1024,
        maximum_dimensions: 4,
        maximum_identifier_bytes: 128,
    }
}
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn fields() -> JoinFields<'static> {
    JoinFields {
        player_id: 1,
        hardcore: false,
        maximum_players: 20,
        chunk_radius: 8,
        simulation_distance: 6,
        reduced_debug_info: false,
        show_death_screen: true,
        limited_crafting: false,
        spawn: CommonSpawnInfo {
            dimension_type: 0,
            dimension_key: "x:a",
            seed: 0,
            current_mode: 1,
            previous_mode: Some(3),
            debug: false,
            flat: true,
            last_death: None,
            portal_cooldown: 0,
            sea_level: 63,
        },
        online_mode: true,
        secure_chat: false,
    }
}
fn literal_a() -> Vec<u8> {
    vec![
        0, 0, 0, 1, 0, 1, 3, b'x', b':', b'a', 20, 8, 6, 0, 1, 0, 0, 3, b'x', b':', b'a', 0, 0, 0,
        0, 0, 0, 0, 0, 1, 4, 0, 1, 0, 0, 63, 1, 0,
    ]
}
fn varint(value: i32) -> Vec<u8> {
    let (bytes, len) = encode_varint(value);
    bytes[..len].to_vec()
}

#[test]
fn qualified_absent_and_present_globalpos_literals_pin_entire_payload_and_frame()
-> Result<(), String> {
    let dims = ["x:a"];
    let a = literal_a();
    assert_eq!(a.len(), 38);
    let mut b = a.clone();
    b.splice(
        33..34,
        [
            1, 3, b'x', b':', b'a', 0xff, 0xff, 0xff, 0xc0, 0, 0, 0x2f, 0xc0,
        ],
    );
    assert_eq!(b.len(), 50);
    let mut death = fields();
    death.spawn.last_death = Some(DeathGlobalPos {
        dimension_key: "x:a",
        packed_position: 0xffff_ffc0_0000_2fc0_u64 as i64,
    });
    for (raw, value, body) in [(a, fields(), 39), (b, death, 51)] {
        let decoded = decode_join(&raw, limits()).map_err(show)?;
        assert_eq!(decoded.dimensions(), &dims);
        assert_eq!(decoded.fields(), value);
        assert_eq!(
            encode_join(
                JoinInput {
                    dimensions: &dims,
                    fields: value
                },
                limits()
            )
            .map_err(show)?,
            raw
        );
        assert_eq!(
            encode_join(decoded.as_input(), limits()).map_err(show)?,
            raw
        );
        let frame_limits = FrameLimits {
            maximum_body_bytes: 1025,
            maximum_length_prefix_bytes: 5,
        };
        let frame = encode_uncompressed(0x32, &raw, frame_limits).map_err(show)?;
        assert_eq!(&frame[..2], &[body, 0x32]);
        assert_eq!(&frame[2..], raw);
        let packet = decode_uncompressed(&frame, frame_limits)
            .map_err(show)?
            .ok_or("frame")?;
        assert_eq!(packet.id, 0x32);
        assert_eq!(packet.payload, raw);
        assert_eq!(packet.consumed, frame.len());
    }
    Ok(())
}

#[test]
fn modes_signed_scalar_extrema_and_opaque_death_positions_roundtrip() -> Result<(), String> {
    let dims = ["x:a"];
    assert_eq!(
        DeathGlobalPos::from_coordinates("x:a", -1, -64, 2).map_err(show)?,
        DeathGlobalPos {
            dimension_key: "x:a",
            packed_position: 0xffff_ffc0_0000_2fc0_u64 as i64
        }
    );
    use ironleaf_java::packed_position::{
        MAXIMUM_HORIZONTAL, MAXIMUM_VERTICAL, MINIMUM_HORIZONTAL, MINIMUM_VERTICAL,
        PackedPositionError,
    };
    for x in [MINIMUM_HORIZONTAL - 1, MAXIMUM_HORIZONTAL + 1] {
        assert_eq!(
            DeathGlobalPos::from_coordinates("x:a", x, 0, 0),
            Err(PackedPositionError::XRange)
        );
    }
    for y in [MINIMUM_VERTICAL - 1, MAXIMUM_VERTICAL + 1] {
        assert_eq!(
            DeathGlobalPos::from_coordinates("x:a", 0, y, 0),
            Err(PackedPositionError::YRange)
        );
    }
    for z in [MINIMUM_HORIZONTAL - 1, MAXIMUM_HORIZONTAL + 1] {
        assert_eq!(
            DeathGlobalPos::from_coordinates("x:a", 0, 0, z),
            Err(PackedPositionError::ZRange)
        );
    }
    for current in 0..=3 {
        for previous in [None, Some(0), Some(1), Some(2), Some(3)] {
            let mut f = fields();
            f.spawn.current_mode = current;
            f.spawn.previous_mode = previous;
            let raw = encode_join(
                JoinInput {
                    dimensions: &dims,
                    fields: f,
                },
                limits(),
            )
            .map_err(show)?;
            assert_eq!(raw[29], current);
            assert_eq!(raw[30], previous.map_or(0, |m| m + 1));
            assert_eq!(decode_join(&raw, limits()).map_err(show)?.fields(), f);
        }
    }
    for sea_level in [i32::MIN, -1, 0, i32::MAX] {
        for packed_position in [i64::MIN, -1, 0, i64::MAX] {
            let mut f = fields();
            f.player_id = i32::MAX;
            f.maximum_players = 64;
            f.chunk_radius = 32;
            f.simulation_distance = 32;
            f.spawn.seed = i64::MIN;
            f.spawn.dimension_type = i32::MAX;
            f.spawn.portal_cooldown = i32::MAX;
            f.spawn.sea_level = sea_level;
            f.spawn.last_death = Some(DeathGlobalPos {
                dimension_key: "other:path/nested",
                packed_position,
            });
            let raw = encode_join(
                JoinInput {
                    dimensions: &dims,
                    fields: f,
                },
                limits(),
            )
            .map_err(show)?;
            assert_eq!(decode_join(&raw, limits()).map_err(show)?.fields(), f);
        }
    }
    Ok(())
}

#[test]
fn every_prefix_boolean_and_varint_field_is_strict_and_trailing_payload_refused() {
    let raw = literal_a();
    for end in 0..raw.len() {
        assert_eq!(
            decode_join(&raw[..end], limits()).err(),
            Some(JoinError::Wire(WireError::Incomplete))
        );
    }
    let mut extra = raw.clone();
    extra.push(0);
    assert_eq!(
        decode_join(&extra, limits()).err(),
        Some(JoinError::TrailingPayload)
    );
    for offset in [4, 13, 14, 15, 31, 32, 33, 36, 37] {
        let mut bytes = raw.clone();
        bytes[offset] = 2;
        assert_eq!(
            decode_join(&bytes, limits()).err(),
            Some(JoinError::Boolean)
        );
    }
    for offset in [5, 6, 10, 11, 12, 16, 17, 29, 30, 34, 35] {
        let mut bytes = raw.clone();
        bytes[offset] |= 0x80;
        bytes.insert(offset + 1, 0);
        assert_eq!(
            decode_join(&bytes, limits()).err(),
            Some(JoinError::NonCanonical)
        );
    }
    for (offset, value, error) in [
        (5, 0, JoinError::DimensionCount),
        (5, 5, JoinError::DimensionCount),
        (10, 0, JoinError::Players),
        (10, 65, JoinError::Players),
        (11, -1, JoinError::Radius),
        (12, 33, JoinError::Radius),
        (16, -1, JoinError::Holder),
        (29, 4, JoinError::Mode),
        (30, 5, JoinError::Mode),
        (34, -1, JoinError::Cooldown),
    ] {
        let mut bytes = raw.clone();
        bytes.splice(offset..offset + 1, varint(value));
        assert_eq!(decode_join(&bytes, limits()).err(), Some(error));
    }
    let mut negative = raw;
    negative[..4].copy_from_slice(&(-1_i32).to_be_bytes());
    assert_eq!(
        decode_join(&negative, limits()).err(),
        Some(JoinError::PlayerId)
    );
}

#[test]
fn identifier_grammar_duplicate_dimensions_and_fixed_shape_caps_are_independent()
-> Result<(), String> {
    let mut f = fields();
    f.spawn.dimension_key = "a_0.-:p/a_th.-0";
    let exact = format!("x:{}", "a".repeat(126));
    let dims = [exact.as_str(), "x:b", "x:c", "x:d"];
    let raw = encode_join(
        JoinInput {
            dimensions: &dims,
            fields: f,
        },
        limits(),
    )
    .map_err(show)?;
    assert_eq!(
        decode_join(&raw, limits()).map_err(show)?.dimensions(),
        &dims
    );
    for key in [
        "a",
        ":path",
        "name:",
        "Name:path",
        "name:Path",
        "name:a:b",
        "name:a b",
        "name:é",
        "name:a?b",
        "name\\x:path",
    ] {
        let dims = [key];
        assert_eq!(
            encode_join(
                JoinInput {
                    dimensions: &dims,
                    fields: fields()
                },
                limits()
            )
            .err(),
            Some(JoinError::Identifier)
        );
    }
    let long = format!("x:{}", "a".repeat(127));
    let dims = [long.as_str()];
    assert_eq!(
        encode_join(
            JoinInput {
                dimensions: &dims,
                fields: fields()
            },
            limits()
        )
        .err(),
        Some(JoinError::IdentifierLimit)
    );
    for dims in [&[][..], &["x:a"; 5][..]] {
        assert_eq!(
            encode_join(
                JoinInput {
                    dimensions: dims,
                    fields: fields()
                },
                limits()
            )
            .err(),
            Some(JoinError::DimensionCount)
        );
    }
    let dims = ["x:a", "x:a"];
    assert_eq!(
        encode_join(
            JoinInput {
                dimensions: &dims,
                fields: fields()
            },
            limits()
        )
        .err(),
        Some(JoinError::DuplicateDimension)
    );
    assert_eq!(
        decode_join(
            &[0, 0, 0, 1, 0, 2, 3, b'x', b':', b'a', 3, b'x', b':', b'a'],
            limits()
        )
        .err(),
        Some(JoinError::DuplicateDimension)
    );
    let dims = ["x:a"];
    let mut death = fields();
    death.spawn.last_death = Some(DeathGlobalPos {
        dimension_key: "bad",
        packed_position: 0,
    });
    assert_eq!(
        encode_join(
            JoinInput {
                dimensions: &dims,
                fields: death
            },
            limits()
        )
        .err(),
        Some(JoinError::Identifier)
    );
    Ok(())
}

#[test]
fn exact_payload_limits_and_scalar_encoding_policies_preflight_complete_output()
-> Result<(), String> {
    let dims = ["x:a"];
    let raw = literal_a();
    let exact = JoinLimits {
        maximum_payload_bytes: 38,
        ..limits()
    };
    assert_eq!(
        encode_join(
            JoinInput {
                dimensions: &dims,
                fields: fields()
            },
            exact
        )
        .map_err(show)?,
        raw
    );
    assert!(decode_join(&raw, exact).is_ok());
    for (policy, error) in [
        (
            JoinLimits {
                maximum_payload_bytes: 37,
                ..limits()
            },
            JoinError::PayloadLimit,
        ),
        (
            JoinLimits {
                maximum_dimensions: 0,
                ..limits()
            },
            JoinError::DimensionCount,
        ),
        (
            JoinLimits {
                maximum_identifier_bytes: 2,
                ..limits()
            },
            JoinError::IdentifierLimit,
        ),
        (
            JoinLimits {
                maximum_payload_bytes: 1025,
                ..limits()
            },
            JoinError::InvalidLimits,
        ),
        (
            JoinLimits {
                maximum_dimensions: 5,
                ..limits()
            },
            JoinError::InvalidLimits,
        ),
        (
            JoinLimits {
                maximum_identifier_bytes: 129,
                ..limits()
            },
            JoinError::InvalidLimits,
        ),
    ] {
        assert_eq!(
            encode_join(
                JoinInput {
                    dimensions: &dims,
                    fields: fields()
                },
                policy
            )
            .err(),
            Some(error)
        );
        assert_eq!(decode_join(&raw, policy).err(), Some(error));
    }
    let mut cases = Vec::new();
    let f = fields();
    cases.push((JoinFields { player_id: -1, ..f }, JoinError::PlayerId));
    for maximum_players in [0, 65] {
        cases.push((
            JoinFields {
                maximum_players,
                ..f
            },
            JoinError::Players,
        ));
    }
    for chunk_radius in [-1, 33] {
        cases.push((JoinFields { chunk_radius, ..f }, JoinError::Radius));
    }
    for spawn in [
        CommonSpawnInfo {
            current_mode: 4,
            ..f.spawn
        },
        CommonSpawnInfo {
            previous_mode: Some(4),
            ..f.spawn
        },
    ] {
        cases.push((JoinFields { spawn, ..f }, JoinError::Mode));
    }
    cases.push((
        JoinFields {
            spawn: CommonSpawnInfo {
                dimension_type: -1,
                ..f.spawn
            },
            ..f
        },
        JoinError::Holder,
    ));
    cases.push((
        JoinFields {
            spawn: CommonSpawnInfo {
                portal_cooldown: -1,
                ..f.spawn
            },
            ..f
        },
        JoinError::Cooldown,
    ));
    for (f, error) in cases {
        assert_eq!(
            encode_join(
                JoinInput {
                    dimensions: &dims,
                    fields: f
                },
                limits()
            )
            .err(),
            Some(error)
        );
    }
    Ok(())
}
