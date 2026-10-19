// Exercise the exported crate implementation rather than a second test module.
use ironleaf_world::normal_deviation::{
    DeviationError, DeviationEstimate, MAX_DEVIATION_AMPLITUDES,
};

// Nonzero numeric literals below are selected from the independent exact-rational
// synthetic receipt eed755e9...; no implementation formula computes expectations.
fn completed_estimate(amplitudes: &[f64]) -> Result<DeviationEstimate, String> {
    DeviationEstimate::from_amplitudes(amplitudes).map_err(|error| format!("{error:?}"))
}

fn assert_bits(amplitudes: &[f64], squared_sum: u64, deviation: u64) -> Result<(), String> {
    let estimate = completed_estimate(amplitudes)?;
    assert_eq!(estimate.amplitude_count(), amplitudes.len());
    assert_eq!(estimate.squared_layer_sum().to_bits(), squared_sum);
    assert_eq!(estimate.deviation().to_bits(), deviation);
    Ok(())
}

#[test]
fn empty_estimate_has_positive_zero_metadata() -> Result<(), String> {
    assert_bits(&[], 0, 0)?;
    Ok(())
}

#[test]
fn signed_zero_slots_are_counted_and_produce_positive_zero() -> Result<(), String> {
    let amplitudes = std::array::from_fn::<_, 32, _>(|i| if i % 2 == 0 { 0.0 } else { -0.0 });
    assert_bits(&amplitudes, 0, 0)?;
    assert_eq!(amplitudes[1].to_bits(), 0x8000_0000_0000_0000);
    Ok(())
}

#[test]
fn unit_magnitudes_preserve_the_independent_coefficient_bits() -> Result<(), String> {
    for amplitude in [1.0, -1.0] {
        assert_bits(&[amplitude], 0x3fb2_b188_5c6c_53d7, 0x3fd1_4b5c_e385_aa29)?;
    }
    Ok(())
}

#[test]
fn three_distinct_magnitudes_match_independent_square_and_sqrt() -> Result<(), String> {
    assert_bits(
        &[1.0, 2.0, 3.0],
        0x3ff0_5b57_50de_c95d,
        0x3ff0_2d6b_318c_f493,
    )?;
    Ok(())
}

#[test]
fn source_order_changes_both_accumulated_and_sqrt_bits() -> Result<(), String> {
    let large = f64::from_bits(0x4130_0000_0000_0000);
    assert_bits(
        &[1.0, 1.0, 1.0, large],
        0x4232_b188_5c6c_8bec,
        0x4111_4b5c_e385_c41a,
    )?;
    assert_bits(
        &[large, 1.0, 1.0, 1.0],
        0x4232_b188_5c6c_8bed,
        0x4111_4b5c_e385_c41b,
    )?;
    Ok(())
}

#[test]
fn rounded_coefficient_product_is_squared_before_accumulation() -> Result<(), String> {
    let estimate = completed_estimate(&[f64::from_bits(0x3ff0_0000_0000_0003)])?;
    assert_eq!(
        estimate.squared_layer_sum().to_bits(),
        0x3fb2_b188_5c6c_53dd
    );
    // Reassociating as rounded coefficient-square times amplitude-square gives
    // 0x3fb2_b188_5c6c_53de in the independent receipt. No FMA claim is made.
    Ok(())
}

#[test]
fn subnormal_variance_and_sqrt_use_literal_independent_bits() -> Result<(), String> {
    assert_bits(&[f64::from_bits(0x1e70_0000_0000_0000)], 0, 0)?;
    assert_bits(
        &[f64::from_bits(0x1e80_0000_0000_0000)],
        1,
        0x1e60_0000_0000_0000,
    )?;
    assert_bits(
        &[
            f64::from_bits(0x1e70_0000_0000_0000),
            f64::from_bits(0x1e80_0000_0000_0000),
            f64::from_bits(0x1e90_0000_0000_0000),
            f64::from_bits(0x9e80_0000_0000_0000),
        ],
        7,
        0x1e75_2a7f_a9d2_f8ea,
    )?;
    Ok(())
}

#[test]
fn underflow_at_product_or_square_is_admitted() -> Result<(), String> {
    assert_bits(
        &[f64::from_bits(1), f64::from_bits(0x8000_0000_0000_0001)],
        0,
        0,
    )?;
    assert_bits(&[f64::MIN_POSITIVE, -f64::MIN_POSITIVE], 0, 0)?;
    Ok(())
}

#[test]
fn full_capacity_still_accumulates_every_unit_slot() -> Result<(), String> {
    assert_eq!(MAX_DEVIATION_AMPLITUDES, 32);
    assert_bits(&[1.0; 32], 0x4002_b188_5c6c_53d5, 0x3ff8_753c_90ba_4063)?;
    Ok(())
}

#[test]
fn capacity_refusal_precedes_input_validation_and_arithmetic() {
    for first in [f64::NAN, f64::MAX, 0.0] {
        let mut amplitudes = [0.0; 33];
        amplitudes[0] = first;
        assert_eq!(
            DeviationEstimate::from_amplitudes(&amplitudes).err(),
            Some(DeviationError::AmplitudeLimit),
        );
    }
}

#[test]
fn nonfinite_amplitudes_report_the_original_index() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            DeviationEstimate::from_amplitudes(&[0.0, -0.0, invalid]).err(),
            Some(DeviationError::NonFiniteAmplitude { source_index: 2 }),
        );
    }
}

#[test]
fn finite_magnitude_can_overflow_only_at_the_square_before_later_input() {
    for amplitude in [f64::from_bits(0x6010_0000_0000_0000), f64::MAX, -f64::MAX] {
        assert_eq!(
            DeviationEstimate::from_amplitudes(&[0.0, amplitude, f64::NAN]).err(),
            Some(DeviationError::NonFiniteSquare { source_index: 1 }),
        );
    }
}

#[test]
fn finite_squares_can_overflow_at_the_fourth_accumulation() -> Result<(), String> {
    let amplitude = f64::from_bits(0x6000_0000_0000_0000);
    let completed = completed_estimate(&[amplitude; 3])?;
    assert_eq!(
        completed.squared_layer_sum().to_bits(),
        0x7fec_0a4c_8aa2_7dc2
    );
    assert!(completed.deviation().is_finite());
    assert_eq!(
        DeviationEstimate::from_amplitudes(&[amplitude, amplitude, amplitude, amplitude, f64::NAN])
            .err(),
        Some(DeviationError::NonFiniteAccumulation { source_index: 3 }),
    );
    Ok(())
}

#[test]
fn current_input_refusal_precedes_later_arithmetic() {
    assert_eq!(
        DeviationEstimate::from_amplitudes(&[1.0, f64::NAN, f64::MAX]).err(),
        Some(DeviationError::NonFiniteAmplitude { source_index: 1 }),
    );
    let amplitude = f64::from_bits(0x6000_0000_0000_0000);
    assert_eq!(
        DeviationEstimate::from_amplitudes(&[amplitude, f64::NAN]).err(),
        Some(DeviationError::NonFiniteAmplitude { source_index: 1 }),
    );
}

#[test]
fn refusal_preserves_caller_bits_and_an_existing_completed_estimate() -> Result<(), String> {
    let completed = completed_estimate(&[1.0, 2.0, 3.0])?;
    let copy = completed;
    let amplitudes = [
        -0.0,
        f64::from_bits(1),
        f64::MAX,
        f64::from_bits(0x7ff8_0000_0000_0001),
    ];
    let before = amplitudes.map(f64::to_bits);
    assert_eq!(
        DeviationEstimate::from_amplitudes(&amplitudes).err(),
        Some(DeviationError::NonFiniteSquare { source_index: 2 }),
    );
    assert_eq!(amplitudes.map(f64::to_bits), before);
    assert_eq!(copy.amplitude_count(), 3);
    assert_eq!(copy.squared_layer_sum().to_bits(), 0x3ff0_5b57_50de_c95d);
    assert_eq!(completed.deviation().to_bits(), 0x3ff0_2d6b_318c_f493);
    Ok(())
}
