//! Authored injected-state vectors, never genuine vanilla observations.
use ironleaf_world::perlin_noise::{MAX_NOISE_COORDINATE, NoiseError, PerlinNoise};

fn affine(multiplier: u16, shift: u16) -> [u8; 256] {
    std::array::from_fn(|i| ((i as u16 * multiplier + shift) & 255) as u8)
}

struct Vector {
    name: &'static str,
    multiplier: u16,
    shift: u16,
    offset_bits: [u64; 3],
    point_bits: [u64; 3],
    planar: bool,
    expected_bits: u32,
}

// Literal bits from the separately retained original f32 worksheet. The first
// four values additionally have hand-derived dyadic expectations below.
const VECTORS: &[Vector] = &[
    Vector {
        name: "origin",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        planar: false,
        expected_bits: 0x00000000,
    },
    Vector {
        name: "half_x",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x3fe0000000000000, 0x0000000000000000, 0x0000000000000000],
        planar: false,
        expected_bits: 0x3f000000,
    },
    Vector {
        name: "half_xy",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x3fe0000000000000, 0x3fe0000000000000, 0x0000000000000000],
        planar: false,
        expected_bits: 0x3e800000,
    },
    Vector {
        name: "half_xyz",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x3fe0000000000000, 0x3fe0000000000000, 0x3fe0000000000000],
        planar: false,
        expected_bits: 0x3e800000,
    },
    Vector {
        name: "negative_half",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0xbfe0000000000000, 0x3fe0000000000000, 0x0000000000000000],
        planar: false,
        expected_bits: 0xbe000000,
    },
    Vector {
        name: "signed_cells",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x406ff80000000000, 0xc070040000000000, 0x3ff2000000000000],
        planar: false,
        expected_bits: 0x3da8a36d,
    },
    Vector {
        name: "negative_cells",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0xc070120000000000, 0x40701e0000000000, 0xbff8000000000000],
        planar: false,
        expected_bits: 0xbe99eb1c,
    },
    Vector {
        name: "f32_fraction_rounding",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x3e45798ee2308c3a, 0xbe45798ee2308c3a, 0x3feffffffaa19c47],
        planar: false,
        expected_bits: 0x00000000,
    },
    Vector {
        name: "positive_fast_limit",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x416fffffffffffff, 0x3fd0000000000000, 0xbfe8000000000000],
        planar: false,
        expected_bits: 0xbee99d60,
    },
    Vector {
        name: "negative_fast_limit",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0xc16fffffffffffff, 0x3fd0000000000000, 0xbfe8000000000000],
        planar: false,
        expected_bits: 0xbee99d60,
    },
    Vector {
        name: "positive_half_period",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x4170000000000000, 0x3fd0000000000000, 0xbfe8000000000000],
        planar: false,
        expected_bits: 0xbee99d60,
    },
    Vector {
        name: "negative_half_period",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0xc170000000000000, 0x3fd0000000000000, 0xbfe8000000000000],
        planar: false,
        expected_bits: 0xbee99d60,
    },
    Vector {
        name: "positive_period",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x4180000001000000, 0x3fd0000000000000, 0xbfe8000000000000],
        planar: false,
        expected_bits: 0xbede09a6,
    },
    Vector {
        name: "negative_period",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0xc180000001000000, 0x3fd0000000000000, 0xbfe8000000000000],
        planar: false,
        expected_bits: 0xbef43b75,
    },
    Vector {
        name: "maximum_admitted",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x4270000000000000, 0x3fc0000000000000, 0xbfe0000000000000],
        planar: false,
        expected_bits: 0xbe852300,
    },
    Vector {
        name: "minimum_admitted",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0xc270000000000000, 0x3fc0000000000000, 0xbfe0000000000000],
        planar: false,
        expected_bits: 0xbe852300,
    },
    Vector {
        name: "negative_zero_coordinate",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x8000000000000000, 0x0000000000000000, 0x0000000000000000],
        planar: false,
        expected_bits: 0x00000000,
    },
    Vector {
        name: "adjacent_integers",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x3fefffffffffffff, 0xbfefffffffffffff, 0x3fd0000000000000],
        planar: false,
        expected_bits: 0x00000000,
    },
    Vector {
        name: "negative_subnormal",
        multiplier: 1,
        shift: 0,
        offset_bits: [0x0000000000000000, 0x0000000000000000, 0x0000000000000000],
        point_bits: [0x8000000000000001, 0x3fd0000000000000, 0x3fe0000000000000],
        planar: false,
        expected_bits: 0x3e658000,
    },
    Vector {
        name: "affine0_asymmetric",
        multiplier: 73,
        shift: 19,
        offset_bits: [0x3fd0000000000000, 0x406ff00000000000, 0x4031c00000000000],
        point_bits: [0x3fbf9add3739635f, 0xbfef9add3c0e56b8, 0x40394ccccccccccd],
        planar: false,
        expected_bits: 0xbe7257db,
    },
    Vector {
        name: "affine0_dyadic",
        multiplier: 73,
        shift: 19,
        offset_bits: [0x3fd0000000000000, 0x406ff00000000000, 0x4031c00000000000],
        point_bits: [0x402a200000000000, 0xc0700e0000000000, 0x407ff01000000000],
        planar: false,
        expected_bits: 0xbeccf356,
    },
    Vector {
        name: "affine0_planar",
        multiplier: 73,
        shift: 19,
        offset_bits: [0x3fd0000000000000, 0x406ff00000000000, 0x4031c00000000000],
        point_bits: [0xc180000001000000, 0x0000000000000000, 0x417000000c000000],
        planar: true,
        expected_bits: 0xbdd8a800,
    },
    Vector {
        name: "affine1_asymmetric",
        multiplier: 5,
        shift: 43,
        offset_bits: [0x406ffff7ced91687, 0x3fc0000000000000, 0x0000000000000000],
        point_bits: [0x3fbf9add3739635f, 0xbfef9add3c0e56b8, 0x40394ccccccccccd],
        planar: false,
        expected_bits: 0x3e0ea257,
    },
    Vector {
        name: "affine1_dyadic",
        multiplier: 5,
        shift: 43,
        offset_bits: [0x406ffff7ced91687, 0x3fc0000000000000, 0x0000000000000000],
        point_bits: [0x402a200000000000, 0xc0700e0000000000, 0x407ff01000000000],
        planar: false,
        expected_bits: 0x3eb633fb,
    },
    Vector {
        name: "affine1_planar",
        multiplier: 5,
        shift: 43,
        offset_bits: [0x406ffff7ced91687, 0x3fc0000000000000, 0x0000000000000000],
        point_bits: [0xc180000001000000, 0x0000000000000000, 0x417000000c000000],
        planar: true,
        expected_bits: 0x3ed83919,
    },
    Vector {
        name: "affine2_asymmetric",
        multiplier: 255,
        shift: 255,
        offset_bits: [0x406fffffffffffff, 0x3feccccccccccccd, 0x4051d33333333333],
        point_bits: [0x3fbf9add3739635f, 0xbfef9add3c0e56b8, 0x40394ccccccccccd],
        planar: false,
        expected_bits: 0xbe9b539e,
    },
    Vector {
        name: "affine2_dyadic",
        multiplier: 255,
        shift: 255,
        offset_bits: [0x406fffffffffffff, 0x3feccccccccccccd, 0x4051d33333333333],
        point_bits: [0x402a200000000000, 0xc0700e0000000000, 0x407ff01000000000],
        planar: false,
        expected_bits: 0x3e3d82e3,
    },
    Vector {
        name: "affine2_planar",
        multiplier: 255,
        shift: 255,
        offset_bits: [0x406fffffffffffff, 0x3feccccccccccccd, 0x4051d33333333333],
        point_bits: [0xc180000001000000, 0x0000000000000000, 0x417000000c000000],
        planar: true,
        expected_bits: 0xbd35be11,
    },
];

#[test]
fn independent_f32_worksheet_vectors() -> Result<(), NoiseError> {
    assert_eq!(VECTORS.len(), 28);
    for vector in VECTORS {
        let noise = PerlinNoise::from_parts(
            affine(vector.multiplier, vector.shift),
            vector.offset_bits.map(f64::from_bits),
        )?;
        let point = vector.point_bits.map(f64::from_bits);
        let value = if vector.planar {
            noise.sample_xz(point[0], point[2])?
        } else {
            noise.sample(point)?
        };
        assert_eq!(value.to_bits(), vector.expected_bits, "{}", vector.name);
    }
    Ok(())
}

#[test]
fn independently_derived_dyadic_values() -> Result<(), NoiseError> {
    let noise = PerlinNoise::from_parts(affine(1, 0), [0.0; 3])?;
    // Exact gradient/interpolation arithmetic at halves: no decimal oracle.
    assert_eq!(noise.sample([0.0; 3])?.to_bits(), 0);
    assert_eq!(noise.sample([0.5, 0.0, 0.0])?, 1.0 / 2.0);
    assert_eq!(noise.sample([0.5, 0.5, 0.0])?, 1.0 / 4.0);
    assert_eq!(noise.sample([0.5, 0.5, 0.5])?, 1.0 / 4.0);
    Ok(())
}

#[test]
fn separate_reviewers_exact_rational_fixtures() -> Result<(), NoiseError> {
    // Derived independently without reading this implementation or its tests.
    let identity = PerlinNoise::from_parts(affine(1, 0), [0.0; 3])?;
    assert_eq!(identity.sample([0.25, 0.5, 0.75])?.to_bits(), 0x3ed0_7c80);
    assert_eq!(identity.sample([-0.25, 0.5, -0.75])?.to_bits(), 0xbf19_9f20);
    let reverse = PerlinNoise::from_parts(affine(255, 255), [0.0; 3])?;
    assert_eq!(reverse.sample([0.25, 0.5, 0.75])?.to_bits(), 0x3ea0_f900);
    let mut swapped = affine(1, 0);
    swapped.swap(0, 15);
    let special_gradients = PerlinNoise::from_parts(swapped, [0.0; 3])?;
    assert_eq!(
        special_gradients.sample([0.5, 0.0, 0.5])?.to_bits(),
        0xbe80_0000
    );
    Ok(())
}

#[test]
fn separate_reviewers_staged_f32_rounding_fixtures() -> Result<(), NoiseError> {
    let noise = PerlinNoise::from_parts(affine(1, 0), [0.0; 3])?;
    for (point_bits, expected, incorrect_round_once) in [
        (
            [
                0x3fbf_9a6b_50b0_f27c,
                0x3fe1_61f9_f01b_866e,
                0x3fef_9ad4_2c3c_9eed,
            ],
            0x3f01_fba4,
            0x3f01_fba8,
        ),
        (
            [
                0xbfb9_9999_9999_999a,
                0xbfc9_9999_9999_999a,
                0xbfd3_3333_3333_3333,
            ],
            0xbea6_16a6,
            0xbea6_16ac,
        ),
    ] {
        let result = noise.sample(point_bits.map(f64::from_bits))?.to_bits();
        assert_eq!(result, expected);
        assert_ne!(result, incorrect_round_once);
    }
    // These two cases discriminate round-once polynomial evaluation. They do
    // not discriminate fused lerps; the implementation still forbids FMA.
    Ok(())
}

#[test]
fn duplicate_permutation_is_refused() {
    let mut permutation = affine(1, 0);
    permutation[255] = permutation[0];
    assert!(matches!(
        PerlinNoise::from_parts(permutation, [0.0; 3]),
        Err(NoiseError::DuplicatePermutationEntry)
    ));
}

#[test]
fn invalid_offsets_are_refused_before_sampling() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.125, 256.0] {
        for axis in 0..3 {
            let mut offsets = [0.0; 3];
            offsets[axis] = value;
            assert!(matches!(
                PerlinNoise::from_parts(affine(1, 0), offsets),
                Err(NoiseError::InvalidOffset)
            ));
        }
    }
}

#[test]
fn negative_zero_offset_policy_preserves_coordinate_admission() -> Result<(), NoiseError> {
    let negative_zero = f64::from_bits(0x8000_0000_0000_0000);
    assert_eq!(negative_zero.to_bits(), 0x8000_0000_0000_0000);
    for axis in 0..3 {
        let mut offsets = [0.0; 3];
        offsets[axis] = negative_zero;
        assert!(matches!(
            PerlinNoise::from_parts(affine(1, 0), offsets),
            Err(NoiseError::NegativeZeroOffset)
        ));
    }
    let noise = PerlinNoise::from_parts(affine(1, 0), [0.0; 3])?;
    assert_eq!(noise.sample([negative_zero; 3])?.to_bits(), 0x0000_0000);
    assert_eq!(noise.sample_xz(negative_zero, negative_zero)?.to_bits(), 0);
    Ok(())
}

#[test]
fn finite_inputs_are_checked_before_wrapping() -> Result<(), NoiseError> {
    let noise = PerlinNoise::from_parts(affine(73, 19), [0.25, 255.5, 17.75])?;
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for axis in 0..3 {
            let mut point = [0.0; 3];
            point[axis] = invalid;
            assert_eq!(noise.sample(point), Err(NoiseError::NonFiniteCoordinate));
        }
        assert_eq!(
            noise.sample_xz(invalid, 0.0),
            Err(NoiseError::NonFiniteCoordinate)
        );
        assert_eq!(
            noise.sample_xz(0.0, invalid),
            Err(NoiseError::NonFiniteCoordinate)
        );
    }
    // These would wrap to a small value, but original input policy refuses them.
    for invalid in [
        MAX_NOISE_COORDINATE + 33_554_432.0,
        -MAX_NOISE_COORDINATE - 1.0,
    ] {
        for axis in 0..3 {
            let mut point = [0.0; 3];
            point[axis] = invalid;
            assert_eq!(noise.sample(point), Err(NoiseError::CoordinateLimit));
        }
        assert_eq!(
            noise.sample_xz(invalid, 0.0),
            Err(NoiseError::CoordinateLimit)
        );
        assert_eq!(
            noise.sample_xz(0.0, invalid),
            Err(NoiseError::CoordinateLimit)
        );
    }
    Ok(())
}

#[test]
fn admitted_coordinate_and_offset_endpoints() -> Result<(), NoiseError> {
    let below_256 = f64::from_bits(256.0_f64.to_bits() - 1);
    let noise = PerlinNoise::from_parts(affine(255, 255), [below_256, 0.0, 0.125])?;
    for coordinate in [-MAX_NOISE_COORDINATE, MAX_NOISE_COORDINATE] {
        assert!(noise.sample([coordinate; 3])?.is_finite());
        assert!(noise.sample_xz(coordinate, coordinate)?.is_finite());
    }
    Ok(())
}

#[test]
fn planar_mapping_keeps_y_offset_and_scalar_axis_order() -> Result<(), NoiseError> {
    let offsets = [0.25, 0.5, 17.75];
    let noise = PerlinNoise::from_parts(affine(73, 19), offsets)?;
    assert_eq!(
        noise.sample_xz(5.25, -7.5)?.to_bits(),
        noise.sample([5.25, 0.0, -7.5])?.to_bits()
    );
    let no_y = PerlinNoise::from_parts(affine(73, 19), [offsets[0], 0.0, offsets[2]])?;
    assert_ne!(
        noise.sample_xz(5.25, -7.5)?.to_bits(),
        no_y.sample_xz(5.25, -7.5)?.to_bits()
    );
    Ok(())
}

#[test]
fn global_signed_coordinates_are_stateless_across_cell_boundaries() -> Result<(), NoiseError> {
    let noise = PerlinNoise::from_parts(affine(5, 43), [0.25, 0.125, 17.75])?;
    for x in [-16.125, -16.0, -15.875, 15.875, 16.0, 16.125] {
        let point = [x, -32.5, 17.125];
        let first = noise.sample(point)?.to_bits();
        assert_eq!(
            first,
            noise.sample([x + 256.0, point[1], point[2]])?.to_bits()
        );
        assert_eq!(first, noise.sample(point)?.to_bits());
    }
    Ok(())
}
