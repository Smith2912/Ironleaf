#[path = "../src/compensated_sum.rs"]
mod compensated_sum;

use compensated_sum::{CompensatedSum, CompensatedSumError, MAX_VALUES};

#[derive(Debug, Clone, Copy)]
enum Expected {
    Bits(u64),
    Nan,
}

use Expected::{Bits, Nan};

fn completed(values: &[f64]) -> Result<CompensatedSum, String> {
    CompensatedSum::from_values(values).map_err(|error| format!("{error:?}"))
}

// Selected literal inputs and metadata from independent receipt b3d70649... .
// This helper reads getters; it does not recompute the summation algorithm.
fn assert_metadata(input_bits: &[u64], expected: [Expected; 4]) -> Result<(), String> {
    let inputs: Vec<_> = input_bits.iter().copied().map(f64::from_bits).collect();
    let result = completed(&inputs)?;
    assert_eq!(result.count(), input_bits.len());
    let actual = [
        result.primary(),
        result.correction(),
        result.simple_sum(),
        result.value(),
    ];
    for (index, (value, expected)) in actual.into_iter().zip(expected).enumerate() {
        match expected {
            Bits(bits) => assert_eq!(value.to_bits(), bits, "metadata field {index}"),
            Nan => assert!(value.is_nan(), "metadata field {index} must be NaN"),
        }
    }
    Ok(())
}

#[test]
fn empty_input_publishes_positive_zero_metadata() -> Result<(), String> {
    let sum = completed(&[])?;
    assert_eq!(sum.count(), 0);
    assert_eq!(sum.primary().to_bits(), 0);
    assert_eq!(sum.correction().to_bits(), 0);
    assert_eq!(sum.simple_sum().to_bits(), 0);
    assert_eq!(sum.value().to_bits(), 0);
    Ok(())
}

#[test]
fn capacity_precedes_input_inspection_and_local_overflow() {
    assert_eq!(MAX_VALUES, 32);
    for first in [f64::NAN, f64::INFINITY, f64::MAX, 0.0] {
        let mut inputs = [0.0; 33];
        inputs[0] = first;
        assert_eq!(
            CompensatedSum::from_values(&inputs).err(),
            Some(CompensatedSumError::Capacity),
        );
    }
}

#[test]
fn first_nonfinite_input_reports_its_original_index() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            CompensatedSum::from_values(&[invalid, f64::NAN]).err(),
            Some(CompensatedSumError::NonFiniteValue { index: 0 }),
        );
        assert_eq!(
            CompensatedSum::from_values(&[0.0, -0.0, invalid, f64::NAN]).err(),
            Some(CompensatedSumError::NonFiniteValue { index: 2 }),
        );
    }
}

#[test]
fn local_overflow_does_not_mask_a_later_nonfinite_input() {
    assert_eq!(
        CompensatedSum::from_values(&[f64::MAX, f64::MAX, f64::NAN]).err(),
        Some(CompensatedSumError::NonFiniteValue { index: 2 }),
    );
}

#[test]
fn full_capacity_counts_every_zero_slot() -> Result<(), String> {
    let inputs = std::array::from_fn::<_, 32, _>(|index| if index % 2 == 0 { 0.0 } else { -0.0 });
    let sum = completed(&inputs)?;
    assert_eq!(sum.count(), 32);
    assert_eq!(inputs[1].to_bits(), 0x8000_0000_0000_0000);
    Ok(())
}

#[test]
fn refusal_preserves_caller_bits_and_an_earlier_record() -> Result<(), String> {
    let previous = completed(&[1.0, f64::from_bits(0x3ca0_0000_0000_0000)])?;
    let copied = previous;
    let inputs = [
        -0.0,
        f64::from_bits(1),
        f64::from_bits(0x7ff8_0000_0000_0001),
    ];
    let before = inputs.map(f64::to_bits);
    assert_eq!(
        CompensatedSum::from_values(&inputs).err(),
        Some(CompensatedSumError::NonFiniteValue { index: 2 }),
    );
    assert_eq!(inputs.map(f64::to_bits), before);
    assert_eq!(copied.count(), 2);
    assert_eq!(copied.primary().to_bits(), 0x3ff0_0000_0000_0000);
    assert_eq!(copied.correction().to_bits(), 0xbca0_0000_0000_0000);
    assert_eq!(copied.simple_sum().to_bits(), 0x3ff0_0000_0000_0000);
    assert_eq!(previous.value().to_bits(), 0x3ff0_0000_0000_0000);
    Ok(())
}

#[test]
fn signed_zero_inputs_count_without_changing_positive_zero_metadata() -> Result<(), String> {
    assert_metadata(&[0x8000_0000_0000_0000], [Bits(0); 4])?;
    assert_metadata(&[0x8000_0000_0000_0000; 32], [Bits(0); 4])?;
    Ok(())
}

#[test]
fn correction_is_subtractive_and_finalization_keeps_its_sign() -> Result<(), String> {
    assert_metadata(
        &[0x3ff0_0000_0000_0000, 0x3ca0_0000_0000_0000],
        [
            Bits(0x3ff0_0000_0000_0000),
            Bits(0xbca0_0000_0000_0000),
            Bits(0x3ff0_0000_0000_0000),
            Bits(0x3ff0_0000_0000_0000),
        ],
    )?;
    // Receipt's wrong-final-sign variant gives 0x3fefffffffffffff instead.
    assert_metadata(
        &[0x3ff0_0000_0000_0000, 0xbca0_0000_0000_0000],
        [
            Bits(0x3fef_ffff_ffff_ffff),
            Bits(0),
            Bits(0x3fef_ffff_ffff_ffff),
            Bits(0x3fef_ffff_ffff_ffff),
        ],
    )?;
    Ok(())
}

#[test]
fn separate_residual_grouping_recovers_repeated_small_contributions() -> Result<(), String> {
    let expected = [
        Bits(0x3ff0_0000_0000_0001),
        Bits(0),
        Bits(0x3ff0_0000_0000_0000),
        Bits(0x3ff0_0000_0000_0001),
    ];
    assert_metadata(
        &[
            0x3ff0_0000_0000_0000,
            0x3ca0_0000_0000_0000,
            0x3ca0_0000_0000_0000,
        ],
        expected,
    )?;
    assert_metadata(
        &[
            0x3ff0_0000_0000_0000,
            0x3c90_0000_0000_0000,
            0x3c90_0000_0000_0000,
            0x3c90_0000_0000_0000,
            0x3c90_0000_0000_0000,
        ],
        expected,
    )?;
    // The independent naive and wrong-parentheses variants both lose the ulp.
    Ok(())
}

#[test]
fn cancellation_is_compensated_but_not_an_exact_real_sum() -> Result<(), String> {
    assert_metadata(
        &[
            0x4340_0000_0000_0000,
            0x3ff0_0000_0000_0000,
            0xc340_0000_0000_0000,
        ],
        [
            Bits(0x3ff0_0000_0000_0000),
            Bits(0),
            Bits(0),
            Bits(0x3ff0_0000_0000_0000),
        ],
    )?;
    assert_metadata(
        &[
            0x4350_0000_0000_0000,
            0x3ff0_0000_0000_0000,
            0xc350_0000_0000_0000,
        ],
        [Bits(0); 4],
    )?;
    Ok(())
}

#[test]
fn caller_order_is_not_sorted_or_replaced_by_an_exact_sum() -> Result<(), String> {
    assert_metadata(
        &[
            0x7fef_ffff_ffff_ffff,
            0x3ff0_0000_0000_0000,
            0xffef_ffff_ffff_ffff,
        ],
        [Bits(0); 4],
    )?;
    assert_metadata(
        &[
            0x7fef_ffff_ffff_ffff,
            0xffef_ffff_ffff_ffff,
            0x3ff0_0000_0000_0000,
        ],
        [
            Bits(0x3ff0_0000_0000_0000),
            Bits(0),
            Bits(0x3ff0_0000_0000_0000),
            Bits(0x3ff0_0000_0000_0000),
        ],
    )?;
    Ok(())
}

#[test]
fn subnormal_slots_and_normal_boundary_preserve_literal_bits() -> Result<(), String> {
    assert_metadata(&[1; 32], [Bits(0x20), Bits(0), Bits(0x20), Bits(0x20)])?;
    assert_metadata(
        &[0x8000_0000_0000_0001; 32],
        [
            Bits(0x8000_0000_0000_0020),
            Bits(0),
            Bits(0x8000_0000_0000_0020),
            Bits(0x8000_0000_0000_0020),
        ],
    )?;
    assert_metadata(
        &[0x0010_0000_0000_0000, 0x800f_ffff_ffff_ffff],
        [Bits(1), Bits(0), Bits(1), Bits(1)],
    )?;
    Ok(())
}

#[test]
fn full_capacity_keeps_nonzero_residual_and_every_ordered_slot() -> Result<(), String> {
    let bits = std::array::from_fn::<_, 32, _>(|index| {
        if index % 2 == 0 {
            0x3ff0_0000_0000_0000
        } else {
            0x3ca0_0000_0000_0000
        }
    });
    assert_metadata(
        &bits,
        [
            Bits(0x4030_0000_0000_0000),
            Bits(0xbca0_0000_0000_0000),
            Bits(0x4030_0000_0000_0000),
            Bits(0x4030_0000_0000_0000),
        ],
    )?;
    Ok(())
}

#[test]
fn overflow_fallback_preserves_the_simple_infinity_sign() -> Result<(), String> {
    assert_metadata(
        &[0x7fef_ffff_ffff_ffff; 2],
        [Bits(0x7ff0_0000_0000_0000); 4],
    )?;
    assert_metadata(
        &[0xffef_ffff_ffff_ffff; 2],
        [Bits(0xfff0_0000_0000_0000); 4],
    )?;
    assert_metadata(
        &[
            0x7fef_ffff_ffff_ffff,
            0x7c80_0000_0000_0000,
            0x7c80_0000_0000_0000,
            0x7fef_ffff_ffff_ffff,
        ],
        [
            Nan,
            Nan,
            Bits(0x7ff0_0000_0000_0000),
            Bits(0x7ff0_0000_0000_0000),
        ],
    )?;
    Ok(())
}

#[test]
fn compensated_overflow_with_finite_simple_sum_does_not_fall_back() -> Result<(), String> {
    assert_metadata(
        &[
            0x7fef_ffff_ffff_ffff,
            0x7c80_0000_0000_0000,
            0x7c80_0000_0000_0000,
        ],
        [
            Bits(0x7ff0_0000_0000_0000),
            Bits(0x7ff0_0000_0000_0000),
            Bits(0x7fef_ffff_ffff_ffff),
            Nan,
        ],
    )?;
    assert_metadata(
        &[
            0xffef_ffff_ffff_ffff,
            0xfc80_0000_0000_0000,
            0xfc80_0000_0000_0000,
        ],
        [
            Bits(0xfff0_0000_0000_0000),
            Bits(0xfff0_0000_0000_0000),
            Bits(0xffef_ffff_ffff_ffff),
            Nan,
        ],
    )?;
    Ok(())
}

#[test]
fn later_finite_cancellation_retains_nan_diagnostics_without_payload_claim() -> Result<(), String> {
    assert_metadata(
        &[
            0x7fef_ffff_ffff_ffff,
            0x7c80_0000_0000_0000,
            0x7c80_0000_0000_0000,
            0xffef_ffff_ffff_ffff,
        ],
        [Nan, Nan, Bits(0), Nan],
    )?;
    Ok(())
}
