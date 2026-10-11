//! Parent-relayed synthetic scalar literals, not executed reference captures.
use ironleaf_java::packed_position::*;
fn show(error: PackedPositionError) -> String {
    format!("{error:?}")
}

#[test]
fn published_literals_pin_axes_signs_extrema_and_mixed_coordinates() -> Result<(), String> {
    for (position, raw) in [
        ((1, 0, 0), 0x0000_0040_0000_0000_u64),
        ((0, 1, 0), 0x0000_0000_0000_0001),
        ((0, 0, 1), 0x0000_0000_0000_1000),
        ((-1, 0, 0), 0xffff_ffc0_0000_0000),
        ((0, -1, 0), 0x0000_0000_0000_0fff),
        ((0, 0, -1), 0x0000_003f_ffff_f000),
        ((-1, -1, -1), 0xffff_ffff_ffff_ffff),
        (
            (MINIMUM_HORIZONTAL, MINIMUM_VERTICAL, MINIMUM_HORIZONTAL),
            0x8000_0020_0000_0800,
        ),
        (
            (MAXIMUM_HORIZONTAL, MAXIMUM_VERTICAL, MAXIMUM_HORIZONTAL),
            0x7fff_ffdf_ffff_f7ff,
        ),
        ((12345, -64, -23456), 0x000c_0e7f_fa46_0fc0),
        ((1, 64, 2), 0x0000_0040_0000_2040),
    ] {
        let (x, y, z) = position;
        assert_eq!(pack(x, y, z).map_err(show)?, raw as i64);
        assert_eq!(unpack(raw as i64), PackedPosition { x, y, z });
        assert_eq!(
            pack(x, y, z).map_err(show)?.to_be_bytes(),
            raw.to_be_bytes()
        );
    }
    Ok(())
}

#[test]
fn independent_sign_bits_do_not_spill_into_neighbor_fields() -> Result<(), String> {
    for (raw, position) in [
        (
            0x8000_0000_0000_0000_u64,
            PackedPosition {
                x: MINIMUM_HORIZONTAL,
                y: 0,
                z: 0,
            },
        ),
        (
            0x0000_0020_0000_0000,
            PackedPosition {
                x: 0,
                y: 0,
                z: MINIMUM_HORIZONTAL,
            },
        ),
        (
            0x0000_0000_0000_0800,
            PackedPosition {
                x: 0,
                y: MINIMUM_VERTICAL,
                z: 0,
            },
        ),
        (
            0x7fff_ffc0_0000_0000,
            PackedPosition {
                x: MAXIMUM_HORIZONTAL,
                y: 0,
                z: 0,
            },
        ),
        (
            0x0000_001f_ffff_f000,
            PackedPosition {
                x: 0,
                y: 0,
                z: MAXIMUM_HORIZONTAL,
            },
        ),
        (
            0x0000_0000_0000_07ff,
            PackedPosition {
                x: 0,
                y: MAXIMUM_VERTICAL,
                z: 0,
            },
        ),
    ] {
        assert_eq!(unpack(raw as i64), position);
        assert_eq!(
            pack(position.x, position.y, position.z).map_err(show)?,
            raw as i64
        );
    }
    Ok(())
}

#[test]
fn all_bounded_extreme_combinations_and_arbitrary_raw_bits_roundtrip() -> Result<(), String> {
    for x in [MINIMUM_HORIZONTAL, -1, 0, 1, MAXIMUM_HORIZONTAL] {
        for y in [MINIMUM_VERTICAL, -1, 0, 1, MAXIMUM_VERTICAL] {
            for z in [MINIMUM_HORIZONTAL, -1, 0, 1, MAXIMUM_HORIZONTAL] {
                assert_eq!(
                    unpack(pack(x, y, z).map_err(show)?),
                    PackedPosition { x, y, z }
                );
            }
        }
    }
    for raw in [
        i64::MIN,
        i64::MAX,
        0,
        -1,
        0x0123_4567_89ab_cdef,
        0xfedc_ba98_7654_3210_u64 as i64,
    ] {
        let position = unpack(raw);
        assert_eq!(pack(position.x, position.y, position.z).map_err(show)?, raw);
    }
    Ok(())
}

#[test]
fn overflow_is_rejected_in_each_axis_instead_of_masking() {
    for value in [
        i32::MIN,
        MINIMUM_HORIZONTAL - 1,
        MAXIMUM_HORIZONTAL + 1,
        i32::MAX,
    ] {
        assert_eq!(pack(value, 0, 0), Err(PackedPositionError::XRange));
        assert_eq!(pack(0, 0, value), Err(PackedPositionError::ZRange));
    }
    for value in [
        i32::MIN,
        MINIMUM_VERTICAL - 1,
        MAXIMUM_VERTICAL + 1,
        i32::MAX,
    ] {
        assert_eq!(pack(0, value, 0), Err(PackedPositionError::YRange));
    }
}
