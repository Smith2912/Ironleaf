//! Public boundary between the supplied record plan and scalar deviation.
use ironleaf_world::compensated_sum::CompensatedSum;
use ironleaf_world::normal_factor::{FactorError, SuppliedTargetFactor};
use ironleaf_world::unadjusted_parameters::from_bounded_base_octave;
use ironleaf_world::{amplitude_plan::AmplitudePlan, normal_deviation::DeviationEstimate};

#[test]
fn sparse_supplied_plan_feeds_ordered_deviation_without_losing_source_slots() -> Result<(), String>
{
    let modifiers = [1.0, 0.0, 8.0, 24.0];
    let plan = AmplitudePlan::from_unadjusted(1.0, 1.0, -3, 4, &modifiers)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(plan.original_count(), 4);
    assert_eq!(plan.record_count(), 3);
    let records = [
        plan.record(0).ok_or("missing first retained record")?,
        plan.record(1).ok_or("missing second retained record")?,
        plan.record(2).ok_or("missing third retained record")?,
    ];
    assert_eq!(records.map(|record| record.source_index()), [0, 2, 3]);
    assert_eq!(records.map(|record| record.octave_index()), [-3, -1, 0]);
    assert_eq!(
        records.map(|record| record.coefficients().0),
        [1.0, 4.0, 8.0]
    );
    let amplitudes = records.map(|record| record.coefficients().1);
    assert_eq!(amplitudes, [1.0, 2.0, 3.0]);
    let estimate =
        DeviationEstimate::from_amplitudes(&amplitudes).map_err(|error| format!("{error:?}"))?;
    assert_eq!(estimate.amplitude_count(), 3);
    // Independent exact-rational synthetic receipt eed755e9, vector[1,2,3].
    // These expected bits are not recomputed with the implementation formula.
    assert_eq!(
        estimate.squared_layer_sum().to_bits(),
        0x3ff0_5b57_50de_c95d
    );
    assert_eq!(estimate.deviation().to_bits(), 0x3ff0_2d6b_318c_f493);
    assert_eq!(modifiers, [1.0, 0.0, 8.0, 24.0]);
    Ok(())
}

#[test]
fn supplied_plan_deviation_and_factor_keep_independent_literal_rounding() -> Result<(), String> {
    let plan = AmplitudePlan::from_unadjusted(1.0, 1.0, 0, 1, &[])
        .map_err(|error| format!("{error:?}"))?;
    let record = plan.record(0).ok_or("missing supplied record")?;
    let estimate = DeviationEstimate::from_amplitudes(&[record.coefficients().1])
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(estimate.deviation().to_bits(), 0x3fd1_4b5c_e385_aa29);
    let factor = SuppliedTargetFactor::from_estimate(&estimate, 10.0)
        .map_err(|error| format!("{error:?}"))?;
    // Independent exact-rational factor receipt74575120: [1], supplied target10.
    // A division-by3 or regrouped denominator gives ...544e instead of ...544d.
    assert_eq!(factor.factor().to_bits(), 0x4021_71e5_2e94_544d);
    assert_eq!(factor.input_deviation().to_bits(), 0x3fd1_4b5c_e385_aa29);
    assert_eq!(factor.target_amplitude().to_bits(), 0x4024_0000_0000_0000);
    Ok(())
}

#[test]
fn caller_supplied_ordered_sum_reaches_the_existing_factor_boundary() -> Result<(), String> {
    // Explicit synthetic caller values; this selects no vanilla target recipe.
    let values = [
        1.0,
        f64::from_bits(0x3ca0_0000_0000_0000),
        f64::from_bits(0x3ca0_0000_0000_0000),
    ];
    let total = CompensatedSum::from_values(&values).map_err(|error| format!("{error:?}"))?;
    // Independent original receipt b3d70649, unit-two-half-ulps.
    assert_eq!(total.count(), 3);
    assert_eq!(total.value().to_bits(), 0x3ff0_0000_0000_0001);
    assert_eq!(total.simple_sum().to_bits(), 0x3ff0_0000_0000_0000);
    let estimate =
        DeviationEstimate::from_amplitudes(&[1.0]).map_err(|error| format!("{error:?}"))?;
    let factor = SuppliedTargetFactor::from_estimate(&estimate, total.value())
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(factor.target_amplitude().to_bits(), 0x3ff0_0000_0000_0001);
    assert_eq!(factor.input_deviation().to_bits(), 0x3fd1_4b5c_e385_aa29);
    assert!(factor.factor().is_finite());
    Ok(())
}

#[test]
fn sum_overflow_still_hits_factor_finiteness_before_zero_deviation() -> Result<(), String> {
    let estimate = DeviationEstimate::from_amplitudes(&[]).map_err(|error| format!("{error:?}"))?;
    // Sealed synthetic cases: signed infinity fallback and finite-plain NaN.
    let cases: [&[f64]; 3] = [
        &[f64::MAX, f64::MAX],
        &[-f64::MAX, -f64::MAX],
        &[
            f64::MAX,
            f64::from_bits(0x7c80_0000_0000_0000),
            f64::from_bits(0x7c80_0000_0000_0000),
        ],
    ];
    for values in cases {
        let total = CompensatedSum::from_values(values).map_err(|error| format!("{error:?}"))?;
        assert!(!total.value().is_finite());
        assert_eq!(
            SuppliedTargetFactor::from_estimate(&estimate, total.value()).err(),
            Some(FactorError::NonFiniteTargetAmplitude),
        );
    }
    assert_eq!(estimate.amplitude_count(), 0);
    assert_eq!(estimate.deviation().to_bits(), 0);
    Ok(())
}

#[test]
fn bounded_parameters_feed_the_supplied_numeric_pipeline() -> Result<(), String> {
    let modifiers = [1.0, 0.0, 8.0, 24.0];
    let plan =
        from_bounded_base_octave(1.0, -3, 4, &modifiers).map_err(|error| format!("{error:?}"))?;
    let records = [
        plan.record(0).ok_or("missing first supplied record")?,
        plan.record(1).ok_or("missing second supplied record")?,
        plan.record(2).ok_or("missing third supplied record")?,
    ];
    assert_eq!(plan.original_count(), 4);
    assert_eq!(records.map(|record| record.source_index()), [0, 2, 3]);
    // Independent frequency receipt945126ea, source base-3.
    assert_eq!(records[0].coefficients().0.to_bits(), 0x3fc0_0000_0000_0000);
    let amplitudes = records.map(|record| record.coefficients().1);
    assert_eq!(amplitudes, [1.0, 2.0, 3.0]);
    let estimate =
        DeviationEstimate::from_amplitudes(&amplitudes).map_err(|error| format!("{error:?}"))?;
    assert_eq!(estimate.deviation().to_bits(), 0x3ff0_2d6b_318c_f493);
    // Caller-supplied synthetic values, independent sum receiptb3d70649.
    // This selects no vanilla target transform or encounter-order recipe.
    let total = CompensatedSum::from_values(&[
        1.0,
        f64::from_bits(0x3ca0_0000_0000_0000),
        f64::from_bits(0x3ca0_0000_0000_0000),
    ])
    .map_err(|error| format!("{error:?}"))?;
    let factor = SuppliedTargetFactor::from_estimate(&estimate, total.value())
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(factor.target_amplitude().to_bits(), 0x3ff0_0000_0000_0001);
    assert_eq!(factor.input_deviation().to_bits(), 0x3ff0_2d6b_318c_f493);
    assert!(factor.factor().is_finite());
    assert_eq!(modifiers, [1.0, 0.0, 8.0, 24.0]);
    Ok(())
}
