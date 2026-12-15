//! Original vectors from the finite parent relay, not client/runtime captures.
use ironleaf_java::teleport::*;
use ironleaf_wire::{WireError, primitive::encode_varint};
fn show(error: TeleportError) -> String {
    format!("{error:?}")
}
fn limits() -> TeleportLimits {
    TeleportLimits {
        maximum_payload_bytes: 80,
    }
}
fn correction() -> TeleportCorrection {
    TeleportCorrection {
        id: 300,
        state: TeleportState {
            position: [1.25, 2.5, -3.75],
            delta: [0.5, -0.25, 1.0],
            yaw: 15.0,
            pitch: -20.0,
        },
        flags: 0x65,
    }
}
fn hex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err("odd original vector".into());
    }
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let digit = |b: u8| -> Result<u8, String> {
                match b {
                    b'0'..=b'9' => Ok(b - b'0'),
                    b'a'..=b'f' => Ok(b - b'a' + 10),
                    _ => Err("bad original vector".into()),
                }
            };
            Ok(digit(pair[0])? * 16 + digit(pair[1])?)
        })
        .collect()
}
fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-12,
        "{actual} versus {expected}"
    );
}

#[test]
fn relayed_mixed_correction_and_absolute_acceptance_literals_pin_complete_fields()
-> Result<(), String> {
    let literal = hex(concat!(
        "ac02",
        "3ff40000000000004004000000000000c00e000000000000",
        "3fe0000000000000bfd00000000000003ff0000000000000",
        "41700000c1a0000000000065"
    ))?;
    assert_eq!(literal.len(), 62);
    assert_eq!(
        encode_correction(correction(), limits())
            .map_err(show)?
            .as_bytes(),
        literal
    );
    assert_eq!(
        decode_correction(&literal, limits()).map_err(show)?,
        correction()
    );
    let source = TeleportState {
        position: [100.0, 64.0, -300.0],
        delta: [2.0, 3.0, 4.0],
        yaw: 0.0,
        pitch: 0.0,
    };
    let result = apply_relative(source, correction()).map_err(show)?;
    assert_eq!(
        result,
        TeleportState {
            position: [101.25, 2.5, -303.75],
            delta: [2.5, 2.75, 1.0],
            yaw: 15.0,
            pitch: -20.0
        }
    );
    let accepted = TeleportAccept {
        id: 300,
        position: result.position,
        yaw: result.yaw,
        pitch: result.pitch,
    };
    let literal = hex(concat!(
        "ac02",
        "40595000000000004004000000000000c072fc0000000000",
        "41700000c1a00000"
    ))?;
    assert_eq!(literal.len(), 34);
    assert_eq!(
        encode_accept(accepted, limits()).map_err(show)?.as_bytes(),
        literal
    );
    assert_eq!(decode_accept(&literal, limits()).map_err(show)?, accepted);
    Ok(())
}

#[test]
fn finite_scalar_bits_signed_zero_subnormal_extrema_and_id_boundaries_roundtrip()
-> Result<(), String> {
    for id in [0, 127, 128, 300, i32::MAX] {
        let value = TeleportCorrection {
            id,
            state: TeleportState {
                position: [-0.0, f64::from_bits(1), f64::MAX],
                delta: [0.0, -f64::MAX, -f64::from_bits(1)],
                yaw: -0.0,
                pitch: f32::from_bits(1),
            },
            flags: 0x1ff,
        };
        let encoded = encode_correction(value, limits()).map_err(show)?;
        assert_eq!(encoded.as_bytes().len(), encode_varint(id).1 + 60);
        let decoded = decode_correction(encoded.as_bytes(), limits()).map_err(show)?;
        for index in 0..3 {
            assert_eq!(
                decoded.state.position[index].to_bits(),
                value.state.position[index].to_bits()
            );
            assert_eq!(
                decoded.state.delta[index].to_bits(),
                value.state.delta[index].to_bits()
            );
        }
        assert_eq!(decoded.state.yaw.to_bits(), value.state.yaw.to_bits());
        assert_eq!(decoded.state.pitch.to_bits(), value.state.pitch.to_bits());
        assert_eq!(encode_correction(decoded, limits()).map_err(show)?, encoded);
        let accept = TeleportAccept {
            id,
            position: value.state.position,
            yaw: value.state.yaw,
            pitch: value.state.pitch,
        };
        let bytes = encode_accept(accept, limits()).map_err(show)?;
        let decoded = decode_accept(bytes.as_bytes(), limits()).map_err(show)?;
        for index in 0..3 {
            assert_eq!(
                decoded.position[index].to_bits(),
                accept.position[index].to_bits()
            );
        }
        assert_eq!(decoded.yaw.to_bits(), accept.yaw.to_bits());
        assert_eq!(decoded.pitch.to_bits(), accept.pitch.to_bits());
        assert_eq!(encode_accept(decoded, limits()).map_err(show)?, bytes);
    }
    assert_eq!(
        encode_correction(
            TeleportCorrection {
                id: i32::MAX,
                ..correction()
            },
            limits()
        )
        .map_err(show)?
        .as_bytes()
        .len(),
        65
    );
    assert_eq!(
        encode_accept(
            TeleportAccept {
                id: i32::MAX,
                position: [0.0; 3],
                yaw: 0.0,
                pitch: 0.0
            },
            limits()
        )
        .map_err(show)?
        .as_bytes()
        .len(),
        37
    );
    Ok(())
}

#[test]
fn truncations_trailing_canonical_ids_unknown_flags_and_exact_caps_are_strict() -> Result<(), String>
{
    let cb = encode_correction(correction(), limits()).map_err(show)?;
    let sb = encode_accept(
        TeleportAccept {
            id: 300,
            position: [1.0; 3],
            yaw: 0.0,
            pitch: 0.0,
        },
        limits(),
    )
    .map_err(show)?;
    for end in 0..cb.as_bytes().len() {
        assert_eq!(
            decode_correction(&cb.as_bytes()[..end], limits()),
            Err(TeleportError::Wire(WireError::Incomplete))
        );
    }
    for end in 0..sb.as_bytes().len() {
        assert_eq!(
            decode_accept(&sb.as_bytes()[..end], limits()),
            Err(TeleportError::Wire(WireError::Incomplete))
        );
    }
    let mut trailing = cb.as_bytes().to_vec();
    trailing.push(0);
    assert_eq!(
        decode_correction(&trailing, limits()),
        Err(TeleportError::TrailingPayload)
    );
    let mut trailing = sb.as_bytes().to_vec();
    trailing.push(0);
    assert_eq!(
        decode_accept(&trailing, limits()),
        Err(TeleportError::TrailingPayload)
    );
    assert_eq!(
        decode_accept(cb.as_bytes(), limits()),
        Err(TeleportError::TrailingPayload)
    );
    assert_eq!(
        decode_correction(sb.as_bytes(), limits()),
        Err(TeleportError::Wire(WireError::Incomplete))
    );
    let mut nonminimal = cb.as_bytes().to_vec();
    nonminimal[1] |= 0x80;
    nonminimal.insert(2, 0);
    assert_eq!(
        decode_correction(&nonminimal, limits()),
        Err(TeleportError::NonCanonical)
    );
    let mut nonminimal = sb.as_bytes().to_vec();
    nonminimal[1] |= 0x80;
    nonminimal.insert(2, 0);
    assert_eq!(
        decode_accept(&nonminimal, limits()),
        Err(TeleportError::NonCanonical)
    );
    let (negative, length) = encode_varint(-1);
    let mut raw = negative[..length].to_vec();
    raw.extend_from_slice(&cb.as_bytes()[2..]);
    assert_eq!(
        decode_correction(&raw, limits()),
        Err(TeleportError::NegativeId)
    );
    let mut raw = negative[..length].to_vec();
    raw.extend_from_slice(&sb.as_bytes()[2..]);
    assert_eq!(
        decode_accept(&raw, limits()),
        Err(TeleportError::NegativeId)
    );
    for invalid in [-1, 0x200, i32::MIN, i32::MAX] {
        assert_eq!(
            encode_correction(
                TeleportCorrection {
                    flags: invalid,
                    ..correction()
                },
                limits()
            ),
            Err(TeleportError::Flags)
        );
        let mut raw = cb.as_bytes().to_vec();
        raw[58..62].copy_from_slice(&invalid.to_be_bytes());
        assert_eq!(decode_correction(&raw, limits()), Err(TeleportError::Flags));
    }
    assert_eq!(
        encode_correction(
            correction(),
            TeleportLimits {
                maximum_payload_bytes: 62
            }
        )
        .map_err(show)?,
        cb
    );
    assert_eq!(
        encode_correction(
            correction(),
            TeleportLimits {
                maximum_payload_bytes: 61
            }
        ),
        Err(TeleportError::PayloadLimit)
    );
    assert_eq!(
        decode_correction(
            cb.as_bytes(),
            TeleportLimits {
                maximum_payload_bytes: 61
            }
        ),
        Err(TeleportError::PayloadLimit)
    );
    assert!(
        decode_accept(
            sb.as_bytes(),
            TeleportLimits {
                maximum_payload_bytes: 34
            }
        )
        .is_ok()
    );
    assert_eq!(
        decode_accept(
            sb.as_bytes(),
            TeleportLimits {
                maximum_payload_bytes: 33
            }
        ),
        Err(TeleportError::PayloadLimit)
    );
    for maximum_payload_bytes in [0, 81, usize::MAX] {
        assert_eq!(
            decode_accept(
                sb.as_bytes(),
                TeleportLimits {
                    maximum_payload_bytes
                }
            ),
            Err(TeleportError::InvalidLimits)
        );
    }
    Ok(())
}

#[test]
fn nonfinite_packet_scalars_in_every_axis_and_angle_are_refused() -> Result<(), String> {
    let valid = encode_correction(correction(), limits()).map_err(show)?;
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for axis in 0..6 {
            let mut value = correction();
            if axis < 3 {
                value.state.position[axis] = bad;
            } else {
                value.state.delta[axis - 3] = bad;
            }
            assert_eq!(
                encode_correction(value, limits()),
                Err(TeleportError::NonFinite)
            );
            let mut raw = valid.as_bytes().to_vec();
            raw[2 + axis * 8..10 + axis * 8].copy_from_slice(&bad.to_be_bytes());
            assert_eq!(
                decode_correction(&raw, limits()),
                Err(TeleportError::NonFinite)
            );
        }
        for axis in 0..3 {
            let mut value = TeleportAccept {
                id: 300,
                position: [0.0; 3],
                yaw: 0.0,
                pitch: 0.0,
            };
            value.position[axis] = bad;
            assert_eq!(
                encode_accept(value, limits()),
                Err(TeleportError::NonFinite)
            );
            let mut raw = encode_accept(
                TeleportAccept {
                    position: [0.0; 3],
                    ..value
                },
                limits(),
            )
            .map_err(show)?
            .as_bytes()
            .to_vec();
            raw[2 + axis * 8..10 + axis * 8].copy_from_slice(&bad.to_be_bytes());
            assert_eq!(decode_accept(&raw, limits()), Err(TeleportError::NonFinite));
        }
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for offset in [50, 54] {
            let mut value = correction();
            if offset == 50 {
                value.state.yaw = bad;
            } else {
                value.state.pitch = bad;
            }
            assert_eq!(
                encode_correction(value, limits()),
                Err(TeleportError::NonFinite)
            );
            let mut raw = valid.as_bytes().to_vec();
            raw[offset..offset + 4].copy_from_slice(&bad.to_be_bytes());
            assert_eq!(
                decode_correction(&raw, limits()),
                Err(TeleportError::NonFinite)
            );
            let base = TeleportAccept {
                id: 300,
                position: [0.0; 3],
                yaw: 0.0,
                pitch: 0.0,
            };
            let mut value = base;
            if offset == 50 {
                value.yaw = bad;
            } else {
                value.pitch = bad;
            }
            assert_eq!(
                encode_accept(value, limits()),
                Err(TeleportError::NonFinite)
            );
            let mut raw = encode_accept(base, limits())
                .map_err(show)?
                .as_bytes()
                .to_vec();
            let offset = if offset == 50 { 26 } else { 30 };
            raw[offset..offset + 4].copy_from_slice(&bad.to_be_bytes());
            assert_eq!(decode_accept(&raw, limits()), Err(TeleportError::NonFinite));
        }
    }
    Ok(())
}

#[test]
fn relayed_rotation_order_pitch_clamp_yaw_nonwrap_and_rotate_alone_are_pinned() -> Result<(), String>
{
    let source = TeleportState {
        position: [0.0; 3],
        delta: [0.0, 1.0, 0.0],
        yaw: 0.0,
        pitch: 0.0,
    };
    let base = TeleportCorrection {
        id: 1,
        state: TeleportState {
            position: [0.0; 3],
            delta: [0.0; 3],
            yaw: 90.0,
            pitch: 90.0,
        },
        flags: 0x1e0,
    };
    let rotated = apply_relative(source, base).map_err(show)?;
    close(rotated.delta[0], -1.0);
    close(rotated.delta[1], 0.0);
    close(rotated.delta[2], 0.0);
    let packet = TeleportCorrection {
        state: TeleportState {
            delta: [4.0, 5.0, 6.0],
            ..base.state
        },
        flags: 0x100,
        ..base
    };
    assert_eq!(
        apply_relative(source, packet).map_err(show)?.delta,
        [4.0, 5.0, 6.0]
    );
    let source = TeleportState {
        yaw: 350.0,
        pitch: 80.0,
        ..source
    };
    let packet = TeleportCorrection {
        state: TeleportState {
            yaw: 30.0,
            pitch: 20.0,
            ..packet.state
        },
        flags: 24,
        ..packet
    };
    let result = apply_relative(source, packet).map_err(show)?;
    assert_eq!(result.yaw, 380.0);
    assert_eq!(result.pitch, 90.0);
    let result = apply_relative(
        TeleportState {
            pitch: -80.0,
            ..source
        },
        TeleportCorrection {
            state: TeleportState {
                pitch: -20.0,
                ..packet.state
            },
            ..packet
        },
    )
    .map_err(show)?;
    assert_eq!(result.pitch, -90.0);
    for flags in 0..=0x1ff {
        let source = TeleportState {
            position: [10.0, 20.0, 30.0],
            delta: [1.0, 2.0, 3.0],
            yaw: 15.0,
            pitch: 20.0,
        };
        let packet = TeleportCorrection {
            state: TeleportState {
                position: [1.0, 2.0, 3.0],
                delta: [4.0, 5.0, 6.0],
                yaw: 30.0,
                pitch: 40.0,
            },
            flags,
            ..base
        };
        let bytes = encode_correction(packet, limits()).map_err(show)?;
        assert_eq!(
            decode_correction(bytes.as_bytes(), limits()).map_err(show)?,
            packet
        );
        let result = apply_relative(source, packet).map_err(show)?;
        for axis in 0..3 {
            assert_eq!(
                result.position[axis],
                if flags & (1 << axis) != 0 {
                    packet.state.position[axis] + source.position[axis]
                } else {
                    packet.state.position[axis]
                }
            );
            if flags & (32 << axis) == 0 {
                assert_eq!(result.delta[axis], packet.state.delta[axis]);
            }
        }
        assert_eq!(result.yaw, if flags & 8 != 0 { 45.0 } else { 30.0 });
        assert_eq!(result.pitch, if flags & 16 != 0 { 60.0 } else { 40.0 });
    }
    Ok(())
}

#[test]
fn overflow_and_nonfinite_sources_cannot_be_hidden_by_clamping_or_ignored_fields()
-> Result<(), String> {
    let source = TeleportState {
        position: [f64::MAX, 0.0, 0.0],
        delta: [f64::MAX, 0.0, 0.0],
        yaw: f32::MAX,
        pitch: f32::MAX,
    };
    let base = TeleportCorrection {
        id: 1,
        state: TeleportState {
            position: [0.0; 3],
            delta: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
        },
        flags: 0,
    };
    for packet in [
        TeleportCorrection {
            state: TeleportState {
                position: [f64::MAX, 0.0, 0.0],
                ..base.state
            },
            flags: 1,
            ..base
        },
        TeleportCorrection {
            state: TeleportState {
                delta: [f64::MAX, 0.0, 0.0],
                ..base.state
            },
            flags: 32,
            ..base
        },
        TeleportCorrection {
            state: TeleportState {
                yaw: f32::MAX,
                ..base.state
            },
            flags: 8,
            ..base
        },
        TeleportCorrection {
            state: TeleportState {
                pitch: f32::MAX,
                ..base.state
            },
            flags: 16,
            ..base
        },
        TeleportCorrection {
            state: TeleportState {
                yaw: -f32::MAX,
                ..base.state
            },
            flags: 0x120,
            ..base
        },
    ] {
        assert_eq!(
            apply_relative(source, packet),
            Err(TeleportError::NonFinite)
        );
    }
    assert!(apply_relative(source, base).is_ok()); // Finite unselected large source is not authority.
    let result = apply_relative(
        source,
        TeleportCorrection {
            state: TeleportState {
                delta: [4.0, 5.0, 6.0],
                ..base.state
            },
            flags: 0x100,
            ..base
        },
    )
    .map_err(show)?;
    assert_eq!(result.delta, [4.0, 5.0, 6.0]);
    for source in [
        TeleportState {
            position: [f64::NAN, 0.0, 0.0],
            ..source
        },
        TeleportState {
            delta: [0.0, f64::INFINITY, 0.0],
            ..source
        },
        TeleportState {
            yaw: f32::INFINITY,
            ..source
        },
        TeleportState {
            pitch: f32::NAN,
            ..source
        },
    ] {
        assert_eq!(apply_relative(source, base), Err(TeleportError::NonFinite));
    }
    assert_eq!(
        apply_relative(source, TeleportCorrection { id: -1, ..base }),
        Err(TeleportError::NegativeId)
    );
    assert_eq!(
        apply_relative(source, TeleportCorrection { flags: 512, ..base }),
        Err(TeleportError::Flags)
    );
    Ok(())
}
