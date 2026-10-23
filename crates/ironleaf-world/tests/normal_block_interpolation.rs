//! Controlled IEEE754 expectations, not Java execution or genuine fixtures.
use ironleaf_model::ChunkPos;
use ironleaf_world::normal_block_interpolation::{
    InterpolationError as E, InterpolationLimits, InterpolationWork, NORMAL_BLOCK_COUNT,
    NORMAL_CORNER_COUNT, SuppliedNormal4x8Corners,
};
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn limits() -> InterpolationLimits {
    InterpolationLimits {
        maximum_output_samples: 98304,
        maximum_horizontal_lerps: 36864,
        maximum_y_segments: 12288,
        maximum_y_additions: 98304,
        maximum_live_payload_bytes: 398116,
    }
}
fn input(position: ChunkPos, values: &[f32]) -> Result<SuppliedNormal4x8Corners, String> {
    SuppliedNormal4x8Corners::new(position, values, 4900).map_err(show)
}
fn witness() -> Vec<f32> {
    let mut values = vec![0.0; NORMAL_CORNER_COUNT];
    for z in 0..5 {
        for x in 0..5 {
            for y in 0..49 {
                values[y + (x + z * 5) * 49] =
                    f32::from_bits(0x3f80_0000 + if y % 2 == 0 { 0 } else { 13 });
            }
        }
    }
    values
}
#[test]
fn normal_interpolation_native_y_rounding_and_asymmetric_z_x_order() -> Result<(), String> {
    let lattice = input(ChunkPos { x: 0, z: 0 }, &witness())?;
    let result = lattice.interpolate(-64, 320, limits()).map_err(show)?;
    assert_eq!(result.values().len(), NORMAL_BLOCK_COUNT);
    assert_eq!(
        result.work(),
        InterpolationWork {
            output_samples: 98304,
            horizontal_lerps: 36864,
            y_segments: 12288,
            y_additions: 98304
        }
    );
    // Existing ROOT authored 13-ULP witness: source repeated additions rather
    // than independent fractions. These are not observed Java samples.
    let native = [
        0x3f800000, 0x3f800002, 0x3f800004, 0x3f800006, 0x3f800008, 0x3f80000a, 0x3f80000c,
        0x3f80000e,
    ];
    for (i, bits) in native.into_iter().enumerate() {
        assert_eq!(
            result
                .value(0, -64 + i as i32, 0)
                .ok_or("sample")?
                .to_bits(),
            bits
        );
    }
    let mut values = vec![1.0; NORMAL_CORNER_COUNT];
    // Authored corner ULP offsets: (x0y0z0,x0y0z1,x0y1z0,x0y1z1,
    // x1y0z0,x1y0z1,x1y1z0,x1y1z1). Z->X lower/upper offsets at
    // x=1,z=2 are7/17, step=1.25ULPs; third repeated add yields10.
    for (x, y, z, offset) in [
        (0, 0, 0, 0),
        (0, 0, 1, 3),
        (0, 1, 0, 5),
        (0, 1, 1, 13),
        (1, 0, 0, 19),
        (1, 0, 1, 27),
        (1, 1, 0, 36),
        (1, 1, 1, 49),
    ] {
        values[y + (x + z * 5) * 49] = f32::from_bits(0x3f800000 + offset);
    }
    let result = input(ChunkPos { x: 0, z: 0 }, &values)?
        .interpolate(-64, -56, limits())
        .map_err(show)?;
    assert_eq!(
        result
            .value(1, -61, 2)
            .ok_or("asymmetric sample")?
            .to_bits(),
        0x3f80000a
    );
    // Scalar X->Y->Z/directfraction for this same point is11ULPs, a different
    // result. No scalar interpolation implementation is substituted here.
    assert_ne!(
        result.value(1, -61, 2).ok_or("sample")?.to_bits(),
        0x3f80000b
    );
    Ok(())
}
#[test]
fn normal_interpolation_negative_frame_yfast_and_clipped_initialization() -> Result<(), String> {
    let lattice = input(ChunkPos { x: -1, z: -1 }, &witness())?;
    assert_eq!(lattice.position(), ChunkPos { x: -1, z: -1 });
    assert_eq!(lattice.corner_coordinate(0, 0, 0), Some([-16, -64, -16]));
    assert_eq!(lattice.corner_coordinate(4, 48, 4), Some([0, 320, 0]));
    assert_eq!(lattice.inclusive_max(), [3, 327, 3]);
    assert_eq!(lattice.corner_coordinate(5, 0, 0), None);
    let neighbor = input(ChunkPos { x: 0, z: -1 }, &witness())?;
    assert_eq!(
        lattice.corner_coordinate(4, 7, 1),
        neighbor.corner_coordinate(0, 7, 1)
    );
    let full = lattice.interpolate(-64, 320, limits()).map_err(show)?;
    let clipped = lattice.interpolate(-57, -56, limits()).map_err(show)?;
    assert_eq!(
        clipped.value(0, -57, 0).ok_or("clip")?.to_bits(),
        0x3f80000b
    );
    assert_eq!(full.value(0, -57, 0).ok_or("full")?.to_bits(), 0x3f80000e);
    assert_eq!(
        clipped.work(),
        InterpolationWork {
            output_samples: 256,
            horizontal_lerps: 768,
            y_segments: 256,
            y_additions: 256
        }
    );
    let crossing = lattice.interpolate(-1, 1, limits()).map_err(show)?;
    assert_eq!(
        crossing.work(),
        InterpolationWork {
            output_samples: 512,
            horizontal_lerps: 1536,
            y_segments: 512,
            y_additions: 512
        }
    );
    assert_eq!((crossing.minimum_y(), crossing.maximum_y()), (-1, 1));
    assert_eq!(crossing.position(), lattice.position());
    assert_eq!(crossing.value(16, 0, 0), None);
    assert_eq!(crossing.value(0, 1, 0), None);
    for z in 0_u8..16 {
        for x in 0_u8..16 {
            for y in -1..1 {
                let index = (y + 1) as usize + (usize::from(x) + usize::from(z) * 16) * 2;
                assert_eq!(
                    crossing.value(x, y, z).ok_or("layout")?.to_bits(),
                    crossing.values()[index].to_bits()
                );
            }
        }
    }
    Ok(())
}
#[test]
fn normal_interpolation_geometry_finite_all_limits_and_failure_custody() -> Result<(), String> {
    let position = ChunkPos { x: 0, z: 0 };
    let values = vec![1.0; NORMAL_CORNER_COUNT];
    assert!(matches!(
        SuppliedNormal4x8Corners::new(position, &values[..1224], 4900),
        Err(E::CornerCount)
    ));
    assert!(matches!(
        SuppliedNormal4x8Corners::new(position, &values, 4899),
        Err(E::StorageLimit)
    ));
    assert!(matches!(
        SuppliedNormal4x8Corners::new(ChunkPos { x: i32::MAX, z: 0 }, &values, 4900),
        Err(E::CoordinateOverflow)
    ));
    assert!(matches!(
        SuppliedNormal4x8Corners::new(ChunkPos { x: 0, z: i32::MIN }, &values, 4900),
        Err(E::CoordinateOverflow)
    ));
    // Origin itself fits, but the inclusive +19 input extent does not.
    assert!(matches!(
        SuppliedNormal4x8Corners::new(
            ChunkPos {
                x: i32::MAX / 16,
                z: 0
            },
            &values,
            4900
        ),
        Err(E::CoordinateOverflow)
    ));
    let mut bad = values.clone();
    bad[17] = f32::NAN;
    assert!(matches!(
        SuppliedNormal4x8Corners::new(position, &bad, 4900),
        Err(E::NonFiniteInput { index: 17 })
    ));
    let lattice = input(position, &values)?;
    let before: Vec<_> = lattice.values().iter().map(|v| v.to_bits()).collect();
    for (min, max) in [(-65, 320), (-64, 321), (0, 0), (1, 0), (i32::MIN, i32::MAX)] {
        assert!(matches!(
            lattice.interpolate(min, max, limits()),
            Err(E::InvalidYRange)
        ));
    }
    for (limited, error) in [
        (
            InterpolationLimits {
                maximum_output_samples: 98303,
                ..limits()
            },
            E::SampleLimit,
        ),
        (
            InterpolationLimits {
                maximum_horizontal_lerps: 36863,
                ..limits()
            },
            E::HorizontalLerpLimit,
        ),
        (
            InterpolationLimits {
                maximum_y_segments: 12287,
                ..limits()
            },
            E::YSegmentLimit,
        ),
        (
            InterpolationLimits {
                maximum_y_additions: 98303,
                ..limits()
            },
            E::YAdditionLimit,
        ),
        (
            InterpolationLimits {
                maximum_live_payload_bytes: 398115,
                ..limits()
            },
            E::StorageLimit,
        ),
    ] {
        assert!(matches!(lattice.interpolate(-64,320,limited),Err(e) if e==error));
    }
    assert_eq!(
        lattice
            .values()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        before
    );
    // Unlike ConstFirstLerp, native Mth.lerp at alpha0 still evaluates the
    // overflowing difference. Finite supplied corners can produce NaN output.
    let mut huge = vec![f32::MAX; NORMAL_CORNER_COUNT];
    for z in 0..5 {
        for x in 1..5 {
            for y in 0..49 {
                huge[y + (x + z * 5) * 49] = -f32::MAX;
            }
        }
    }
    let lattice = input(position, &huge)?;
    let before: Vec<_> = lattice.values().iter().map(|v| v.to_bits()).collect();
    assert!(matches!(
        lattice.interpolate(-64, 320, limits()),
        Err(E::NonFiniteOutput { index: 0 })
    ));
    assert_eq!(
        lattice
            .values()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        before
    );
    Ok(())
}
#[test]
fn normal_interpolation_full_constant_affine_zero_and_unused_last_overflow() -> Result<(), String> {
    let pos = ChunkPos { x: -2, z: 3 };
    let volume = input(pos, &vec![1234.5; NORMAL_CORNER_COUNT])?
        .interpolate(-64, 320, limits())
        .map_err(show)?;
    assert!(
        volume
            .values()
            .iter()
            .all(|v| v.to_bits() == 1234.5_f32.to_bits())
    );
    let volume = input(pos, &vec![-0.0; NORMAL_CORNER_COUNT])?
        .interpolate(-64, 320, limits())
        .map_err(show)?;
    assert!(volume.values().iter().all(|v| v.to_bits() == 0));
    let mut affine = vec![0.0; NORMAL_CORNER_COUNT];
    for z in 0..5 {
        for x in 0..5 {
            for y in 0..49 {
                affine[y + (x + z * 5) * 49] = (x + y + z) as f32;
            }
        }
    }
    let volume = input(pos, &affine)?
        .interpolate(-64, 320, limits())
        .map_err(show)?;
    for z in 0_u8..16 {
        for x in 0_u8..16 {
            for y in -64..320 {
                let expected =
                    f32::from(x) * 0.25_f32 + (y + 64) as f32 * 0.125_f32 + f32::from(z) * 0.25_f32;
                assert_eq!(
                    volume.value(x, y, z).ok_or("affine")?.to_bits(),
                    expected.to_bits()
                );
            }
        }
    }
    // ROOT's separate authored high-magnitude witness. The eight published
    // values are finite; the addition AFTER the eighth alone becomes infinity.
    let mut edge = vec![f32::MAX; NORMAL_CORNER_COUNT];
    for z in 0..5 {
        for x in 0..5 {
            edge[(x + z * 5) * 49] = f32::from_bits(0x7f7ffff1);
        }
    }
    let volume = input(pos, &edge)?
        .interpolate(-64, 320, limits())
        .map_err(show)?;
    for (i, bits) in [
        0x7f7ffff1, 0x7f7ffff3, 0x7f7ffff5, 0x7f7ffff7, 0x7f7ffff9, 0x7f7ffffb, 0x7f7ffffd,
        0x7f7fffff,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            volume.value(0, -64 + i as i32, 0).ok_or("edge")?.to_bits(),
            bits
        );
    }
    assert!(volume.values().iter().all(|v| v.is_finite()));
    assert_eq!(volume.work().y_additions, 98304);
    Ok(())
}
