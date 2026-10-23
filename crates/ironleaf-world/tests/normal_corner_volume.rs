//! AUTHORED arithmetic/state fixtures and metamorphic continuity, not Java data.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    normal_corner_volume::{
        NormalCornerError as E, NormalCornerLayout, NormalCornerLimits, NormalCornerWork,
    },
    normal_noise::{NormalOctave, SuppliedNormalNoise},
    perlin_noise::{NoiseError, PerlinNoise},
};
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn limits() -> NormalCornerLimits {
    NormalCornerLimits {
        maximum_output_values: 1225,
        maximum_layer_samples: 78400,
        maximum_parameter_sets: 64,
        maximum_coordinate_admissions: 235584,
        maximum_weighted_additions: 78400,
        maximum_output_payload_bytes: 4900,
    }
}
fn perlin(multiplier: u16, increment: u16, offsets: [f64; 3]) -> Result<PerlinNoise, String> {
    let permutation = core::array::from_fn(|i| ((i as u16 * multiplier + increment) & 255) as u8);
    PerlinNoise::from_parts(permutation, offsets).map_err(show)
}
fn pair(a: [f64; 3], b: [f64; 3], frequency: f64, weight: f64) -> Result<NormalOctave, String> {
    NormalOctave::new(perlin(1, 0, a)?, perlin(1, 0, b)?, frequency, weight).map_err(show)
}
fn owner(octaves: &[NormalOctave]) -> Result<SuppliedNormalNoise, String> {
    SuppliedNormalNoise::from_octaves(1.0, octaves).map_err(show)
}

#[test]
fn normal_corners_native_scale_interleaving_and_neighbor_faces() -> Result<(), String> {
    // ROOT's independent AUTHORED input/math witness: P(i)=i+3 gives lower
    // hash33/gradient1 at X24; identity second has zeroX gradients24/25.
    // Native24*(.1*10)=24 ->0; scalar(24*.1)*10=24+2^-48 ->-2^-48.
    let octave = NormalOctave::new(perlin(1, 3, [0.0; 3])?, perlin(1, 0, [0.0; 3])?, 10.0, 1.0)
        .map_err(show)?;
    let noise = owner(&[octave])?;
    let main = noise
        .sample_normal_corners(ChunkPos { x: 1, z: 0 }, 0.1, 0.0, limits())
        .map_err(show)?;
    assert_eq!(main.coordinate(2, 8, 0), Some([24, 0, 0]));
    assert_eq!(
        main.value(2, 8, 0).ok_or("native witness")?.to_bits(),
        0x00000000
    );
    assert_eq!(
        noise
            .sample([24.0 * 0.1, 0.0, 0.0])
            .map_err(show)?
            .to_bits(),
        0xa7800000
    );
    assert_eq!(main.layout(), NormalCornerLayout::MainCorners);
    assert_eq!(main.sizes(), [5, 49, 5]);
    assert_eq!(main.origin(), [16, -64, 0]);
    assert_eq!(main.steps(), [4, 8, 4]);
    assert_eq!(main.inclusive_max(), [35, 327, 19]);
    assert_eq!(main.coordinate(4, 48, 4), Some([32, 320, 16]));
    assert_eq!(main.coordinate(5, 0, 0), None);
    // Frequency0 identity states at offsetsX.5/1.5 give EXACT +.5/-.5.
    // First pair cancels1e20, then +.5+.5 ->1. Two-stack grouping would0.
    let interleaved = owner(&[
        pair([0.5, 0.0, 0.0], [1.5, 0.0, 0.0], 0.0, 1e20)?,
        pair([0.5, 0.0, 0.0], [0.5, 0.0, 0.0], 0.0, 1.0)?,
    ])?;
    let values = interleaved
        .sample_normal_corners(ChunkPos { x: 0, z: 0 }, 1.0, 0.0, limits())
        .map_err(show)?;
    assert!(values.values().iter().all(|v| v.to_bits() == 0x3f800000));
    // Original-side metamorphic continuity ONLY; no independent oracle claim.
    for left_x in [-1, 2] {
        let left = noise
            .sample_normal_corners(ChunkPos { x: left_x, z: -2 }, 0.1, 0.3, limits())
            .map_err(show)?;
        let right = noise
            .sample_normal_corners(
                ChunkPos {
                    x: left_x + 1,
                    z: -2,
                },
                0.1,
                0.3,
                limits(),
            )
            .map_err(show)?;
        for z in 0_u8..5 {
            for y in 0_u8..49 {
                assert_eq!(left.coordinate(4, y, z), right.coordinate(0, y, z));
                assert_eq!(
                    left.value(4, y, z).ok_or("left face")?.to_bits(),
                    right.value(0, y, z).ok_or("right face")?.to_bits()
                );
            }
        }
    }
    // Nonconstant MAIN field anchors raw storage to literal Yfast indices and
    // coordinates, independent of the new getter's indexing implementation.
    // Negative NONZERO power-of-two scales preserve the scalar delegate's
    // coordinate bits here; this is original component consistency, not Java.
    let layout_noise = owner(&[pair([0.5, 0.25, 0.125], [1.5, 0.25, 0.125], 0.125, 0.5)?])?;
    let layout = layout_noise
        .sample_normal_corners(ChunkPos { x: -2, z: 1 }, -0.25, -0.5, limits())
        .map_err(show)?;
    let first_bits = layout.values()[0].to_bits();
    assert!(layout.values().iter().any(|v| v.to_bits() != first_bits));
    for z in 0_u8..5 {
        for x in 0_u8..5 {
            for y in 0_u8..49 {
                let coordinate = [
                    -32 + i32::from(x) * 4,
                    -64 + i32::from(y) * 8,
                    16 + i32::from(z) * 4,
                ];
                let index = usize::from(y) + (usize::from(x) + usize::from(z) * 5) * 49;
                assert_eq!(layout.coordinate(x, y, z), Some(coordinate));
                assert_eq!(
                    layout.values()[index].to_bits(),
                    layout.value(x, y, z).ok_or("literal raw layout")?.to_bits()
                );
                let expected = layout_noise
                    .sample([
                        f64::from(coordinate[0]) * -0.25,
                        f64::from(coordinate[1]) * -0.5,
                        f64::from(coordinate[2]) * -0.25,
                    ])
                    .map_err(show)?;
                assert_eq!(layout.values()[index].to_bits(), expected.to_bits());
            }
        }
    }
    assert_eq!(layout.coordinate(4, 48, 4), Some([-16, 320, 32]));
    Ok(())
}

#[test]
fn normal_corners_shift_b_authored_axes_and_preaccumulation_amplitude() -> Result<(), String> {
    let octave = NormalOctave::new(
        perlin(3, 0, [0.5, 0.25, 0.125])?,
        perlin(5, 0, [1.5, 0.25, 0.125])?,
        1.0,
        0.25,
    )
    .map_err(show)?;
    let noise = owner(&[octave])?;
    let plane = noise
        .sample_shift_b_input(ChunkPos { x: -1, z: 2 }, limits())
        .map_err(show)?;
    assert_eq!(plane.position(), ChunkPos { x: -1, z: 2 });
    assert_eq!(plane.layout(), NormalCornerLayout::ShiftBInput);
    assert_eq!(plane.origin(), [32, -16, 0]);
    assert_eq!(plane.sizes(), [5, 5, 1]);
    assert_eq!(plane.steps(), [4, 4, 1]);
    assert_eq!(plane.inclusive_max(), [51, 3, 0]);
    assert_eq!(plane.coordinate(4, 4, 0), Some([48, 0, 0]));
    assert_eq!(plane.coordinate(0, 0, 1), None);
    assert_eq!(plane.value(0, 5, 0), None);
    // Frozen25-bit AUTHORED strict-f32 source arithmetic, Python independently
    // evaluated from retained facts, not obtained by running this Rust code.
    let expected: [u32; 25] = [
        0x3ecc805a, 0x3e842367, 0x3e59eb20, 0x3d6d0a60, 0xbea88f0f, 0xbed91379, 0xbe034106,
        0xbe150438, 0x3d3942b8, 0xbe54983b, 0x3ef389a8, 0x3f06e5fa, 0x3f0d716a, 0xbe58fa36,
        0xbe89bc3e, 0x3d86f340, 0x3e003eb1, 0xbefd8783, 0x3d614cc0, 0xbc95524c, 0xbe67f918,
        0xbee19202, 0xbe191926, 0xbec09bbc, 0xbdf9f1c0,
    ];
    assert_eq!(
        plane
            .values()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        expected
    );
    for x in 0_u8..5 {
        for y in 0_u8..5 {
            assert_eq!(
                plane.value(x, y, 0).ok_or("plane index")?.to_bits(),
                expected[usize::from(y) + usize::from(x) * 5]
            );
        }
    }
    assert_eq!(
        plane.work(),
        NormalCornerWork {
            output_values: 25,
            layer_samples: 50,
            parameter_sets: 2,
            coordinate_admissions: 162,
            weighted_additions: 50
        }
    );
    // Min-subnormal weight. 4*weight BEFORE each*.5 givesbits2+bits2=bits4.
    // Plain weight*.5 ties-to-even0, so post-sum*4 wouldbits0 instead.
    let tiny = owner(&[pair(
        [0.5, 0.0, 0.0],
        [0.5, 0.0, 0.0],
        0.0,
        f64::from(f32::from_bits(1)),
    )?])?;
    let shifted = tiny
        .sample_shift_b_input(ChunkPos { x: -1, z: 2 }, limits())
        .map_err(show)?;
    assert!(shifted.values().iter().all(|v| v.to_bits() == 4));
    let plain = tiny
        .sample_normal_corners(ChunkPos { x: -1, z: 2 }, 1.0, 1.0, limits())
        .map_err(show)?;
    assert!(plain.values().iter().all(|v| v.to_bits() == 0));
    Ok(())
}

#[test]
fn normal_corners_all_limits_maximum_zero_weight_work_and_coordinate_boundary() -> Result<(), String>
{
    let zero = pair([0.5, 0.0, 0.0], [0.5, 0.0, 0.0], 0.0, 0.0)?;
    let noise = owner(&[zero; 32])?;
    let position = ChunkPos { x: -1, z: -1 };
    let full = noise
        .sample_normal_corners(position, 1.0, 0.0, limits())
        .map_err(show)?;
    assert_eq!(
        full.work(),
        NormalCornerWork {
            output_values: 1225,
            layer_samples: 78400,
            parameter_sets: 64,
            coordinate_admissions: 235584,
            weighted_additions: 78400
        }
    );
    assert!(full.values().iter().all(|v| v.to_bits() == 0));
    assert_eq!(full.values().len() * core::mem::size_of::<f32>(), 4900);
    for (limited, error) in [
        (
            NormalCornerLimits {
                maximum_output_values: 1224,
                ..limits()
            },
            E::OutputLimit,
        ),
        (
            NormalCornerLimits {
                maximum_layer_samples: 78399,
                ..limits()
            },
            E::LayerSampleLimit,
        ),
        (
            NormalCornerLimits {
                maximum_parameter_sets: 63,
                ..limits()
            },
            E::ParameterLimit,
        ),
        (
            NormalCornerLimits {
                maximum_coordinate_admissions: 235583,
                ..limits()
            },
            E::CoordinateAdmissionLimit,
        ),
        (
            NormalCornerLimits {
                maximum_weighted_additions: 78399,
                ..limits()
            },
            E::WeightedAdditionLimit,
        ),
        (
            NormalCornerLimits {
                maximum_output_payload_bytes: 4899,
                ..limits()
            },
            E::StorageLimit,
        ),
    ] {
        assert_eq!(
            noise
                .sample_normal_corners(position, 1.0, 0.0, limited)
                .err(),
            Some(error)
        );
    }
    let plane_limits = NormalCornerLimits {
        maximum_output_values: 25,
        maximum_layer_samples: 1600,
        maximum_parameter_sets: 64,
        maximum_coordinate_admissions: 5184,
        maximum_weighted_additions: 1600,
        maximum_output_payload_bytes: 100,
    };
    let plane = noise
        .sample_shift_b_input(position, plane_limits)
        .map_err(show)?;
    assert_eq!(
        plane.work(),
        NormalCornerWork {
            output_values: 25,
            layer_samples: 1600,
            parameter_sets: 64,
            coordinate_admissions: 5184,
            weighted_additions: 1600
        }
    );
    assert_eq!(plane.values().len() * core::mem::size_of::<f32>(), 100);
    assert!(plane.values().iter().all(|v| v.to_bits() == 0));
    for (limited, error) in [
        (
            NormalCornerLimits {
                maximum_output_values: 24,
                ..plane_limits
            },
            E::OutputLimit,
        ),
        (
            NormalCornerLimits {
                maximum_layer_samples: 1599,
                ..plane_limits
            },
            E::LayerSampleLimit,
        ),
        (
            NormalCornerLimits {
                maximum_parameter_sets: 63,
                ..plane_limits
            },
            E::ParameterLimit,
        ),
        (
            NormalCornerLimits {
                maximum_coordinate_admissions: 5183,
                ..plane_limits
            },
            E::CoordinateAdmissionLimit,
        ),
        (
            NormalCornerLimits {
                maximum_weighted_additions: 1599,
                ..plane_limits
            },
            E::WeightedAdditionLimit,
        ),
        (
            NormalCornerLimits {
                maximum_output_payload_bytes: 99,
                ..plane_limits
            },
            E::StorageLimit,
        ),
    ] {
        assert_eq!(
            noise.sample_shift_b_input(position, limited).err(),
            Some(error)
        );
    }
    // Huge finite external scales must NOT be admitted as a fictitious scalar
    // intermediate. Actual native layer scales are MAX*0 and remain finite0.
    let zero_frequency = owner(&[pair([0.5, 0.0, 0.0], [0.5, 0.0, 0.0], 0.0, 1.0)?])?;
    let huge_scale = zero_frequency
        .sample_normal_corners(ChunkPos { x: 1, z: -1 }, f64::MAX, -f64::MAX, limits())
        .map_err(show)?;
    assert!(
        huge_scale
            .values()
            .iter()
            .all(|v| v.to_bits() == 0x3f800000)
    );
    assert_eq!(huge_scale.work().layer_samples, 2450);
    let empty = owner(&[])?;
    let no_layers = empty
        .sample_normal_corners(
            position,
            1.0,
            1.0,
            NormalCornerLimits {
                maximum_layer_samples: 0,
                maximum_parameter_sets: 0,
                maximum_coordinate_admissions: 0,
                maximum_weighted_additions: 0,
                ..limits()
            },
        )
        .map_err(show)?;
    assert_eq!(
        no_layers.work(),
        NormalCornerWork {
            output_values: 1225,
            ..NormalCornerWork::default()
        }
    );
    assert!(no_layers.values().iter().all(|v| v.to_bits() == 0));
    // AUTHORED double input: secondlayer atY320 EXACTLY2^40; nextscaleULP
    // exceeds it. Zero weight must not waive either preflight or sample work.
    let bounded = owner(&[pair([0.5, 0.0, 0.0], [0.5, 0.0, 0.0], 1.0, 0.0)?])?;
    let at = bounded
        .sample_normal_corners(
            ChunkPos { x: 0, z: 0 },
            0.0,
            f64::from_bits(0x41e924eb2f8dbfe3),
            limits(),
        )
        .map_err(show)?;
    assert_eq!(at.work().layer_samples, 2450);
    assert_eq!(
        bounded
            .sample_normal_corners(
                ChunkPos { x: 0, z: 0 },
                0.0,
                f64::from_bits(0x41e924eb2f8dbfe4),
                limits()
            )
            .err(),
        Some(E::LayerNoise {
            layer: 1,
            source: NoiseError::CoordinateLimit
        })
    );
    Ok(())
}

#[test]
fn normal_corners_finite_failures_signed_weights_and_immutable_custody() -> Result<(), String> {
    // NonFiniteSample/NonFiniteContribution defensive guards are unexercised:
    // no valid supplied-state witness is claimed or replaced with a fake leaf.
    let position = ChunkPos { x: 0, z: 0 };
    let huge = pair([0.5, 0.0, 0.0], [0.5, 0.0, 0.0], 0.0, f64::from(f32::MAX))?;
    let noise = owner(&[huge, huge])?;
    let before = (0..noise.layer_count())
        .map(|i| {
            noise
                .layer_coefficients(i)
                .map(|(f, a)| (f.to_bits(), a.to_bits()))
        })
        .collect::<Vec<_>>();
    // Two+.5*MAX contributions reachMAX; the THIRD overflows atlayer2/index0.
    assert_eq!(
        noise
            .sample_normal_corners(position, 1.0, 1.0, limits())
            .err(),
        Some(E::NonFiniteAccumulation { layer: 2, index: 0 })
    );
    assert_eq!(
        noise.sample_shift_b_input(position, limits()).err(),
        Some(E::ScaledAmplitude { layer: 0 })
    );
    let after = (0..noise.layer_count())
        .map(|i| {
            noise
                .layer_coefficients(i)
                .map(|(f, a)| (f.to_bits(), a.to_bits()))
        })
        .collect::<Vec<_>>();
    assert_eq!(before, after);
    let negative = owner(&[pair([0.5, 0.0, 0.0], [0.5, 0.0, 0.0], 0.0, -1.0)?])?;
    assert!(
        negative
            .sample_normal_corners(position, -0.0, 0.0, limits())
            .map_err(show)?
            .values()
            .iter()
            .all(|v| v.to_bits() == 0xbf800000)
    );
    assert_eq!(
        negative
            .sample_normal_corners(position, f64::NAN, 0.0, limits())
            .err(),
        Some(E::InvalidScale)
    );
    let high_frequency = owner(&[pair([0.5, 0.0, 0.0], [0.5, 0.0, 0.0], 1e300, 0.0)?])?;
    assert_eq!(
        high_frequency
            .sample_normal_corners(position, 1e30, 0.0, limits())
            .err(),
        Some(E::ScaledFrequency { layer: 0 })
    );
    for pos in [
        ChunkPos { x: i32::MAX, z: 0 },
        ChunkPos { x: 0, z: i32::MIN },
        ChunkPos {
            x: i32::MAX / 16,
            z: 0,
        },
    ] {
        assert_eq!(
            negative
                .sample_normal_corners(pos, 1.0, 1.0, limits())
                .err(),
            Some(E::CoordinateOverflow)
        );
        assert_eq!(
            negative.sample_shift_b_input(pos, limits()).err(),
            Some(E::CoordinateOverflow)
        );
    }
    let empty = owner(&[])?;
    let edge = empty
        .sample_shift_b_input(
            ChunkPos {
                x: i32::MIN / 16,
                z: 0,
            },
            NormalCornerLimits {
                maximum_output_payload_bytes: 100,
                ..limits()
            },
        )
        .map_err(show)?;
    assert_eq!(edge.coordinate(0, 0, 0), Some([0, i32::MIN, 0]));
    assert_eq!(edge.values().len(), 25);
    Ok(())
}
