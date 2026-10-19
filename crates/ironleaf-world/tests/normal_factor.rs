// Exercise the public crate owners, without separately compiled module copies.
use ironleaf_world::normal_deviation::DeviationEstimate;
use ironleaf_world::normal_factor::{FactorError, SuppliedTargetFactor};

// Selected literals from the independent exact-arithmetic receipt 74575120... .
// Expectations are never computed through the production factor formula.
fn assert_factor(
    estimate: &DeviationEstimate,
    target: f64,
    expected_bits: u64,
) -> Result<(), String> {
    let factor = SuppliedTargetFactor::from_estimate(estimate, target)
        .map_err(|error| format!("factor refused: {error:?}"))?;
    assert_eq!(
        factor.input_deviation().to_bits(),
        estimate.deviation().to_bits()
    );
    assert_eq!(factor.target_amplitude().to_bits(), target.to_bits());
    assert_eq!(factor.factor().to_bits(), expected_bits);
    Ok(())
}

fn estimate(amplitudes: &[f64]) -> Result<DeviationEstimate, String> {
    DeviationEstimate::from_amplitudes(amplitudes)
        .map_err(|error| format!("estimate refused: {error:?}"))
}

#[test]
fn zero_deviation_returns_positive_zero_and_retains_supplied_target_bits() -> Result<(), String> {
    let empty = estimate(&[])?;
    let signed_zeros = estimate(&[0.0, -0.0])?;
    for estimate in [empty, signed_zeros] {
        for target in [0.0, -0.0, 1.0, -1.0, f64::MAX, -f64::MAX] {
            assert_factor(&estimate, target, 0)?;
        }
    }
    Ok(())
}

#[test]
fn nonfinite_target_refusal_precedes_even_the_zero_deviation_branch() -> Result<(), String> {
    for amplitudes in [&[][..], &[0.0, -0.0][..], &[1.0][..]] {
        let estimate = estimate(amplitudes)?;
        for target in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                SuppliedTargetFactor::from_estimate(&estimate, target).err(),
                Some(FactorError::NonFiniteTargetAmplitude),
            );
        }
    }
    Ok(())
}

#[test]
fn unit_estimates_and_signed_targets_match_independent_factor_bits() -> Result<(), String> {
    for amplitude in [1.0, -1.0] {
        let estimate = estimate(&[amplitude])?;
        assert_factor(&estimate, 1.0, 0x3feb_e96e_b0ed_53af)?;
        assert_factor(&estimate, -1.0, 0xbfeb_e96e_b0ed_53af)?;
    }
    Ok(())
}

#[test]
fn completed_multi_amplitude_estimate_is_used_without_resummarizing() -> Result<(), String> {
    let estimate = estimate(&[1.0, 2.0, 3.0])?;
    assert_eq!(
        estimate.squared_layer_sum().to_bits(),
        0x3ff0_5b57_50de_c95d
    );
    assert_factor(&estimate, 1.0, 0x3fcd_d6c9_dd71_8874)?;
    Ok(())
}

#[test]
fn literal_numerator_product_and_denominator_grouping_are_preserved() -> Result<(), String> {
    let estimate = estimate(&[1.0])?;
    assert_factor(&estimate, 10.0, 0x4021_71e5_2e94_544d)?;
    // Either replacing target*the decimal coefficient with target/3 or the
    // receipt's regrouped denominator yields 0x4021_71e5_2e94_544e instead.
    // This witness makes no FMA-discriminator claim.
    Ok(())
}

#[test]
fn ordered_deviation_witness_remains_distinct_in_the_factor() -> Result<(), String> {
    let large = f64::from_bits(0x4130_0000_0000_0000);
    let ascending = estimate(&[1.0, 1.0, 1.0, large])?;
    let descending = estimate(&[large, 1.0, 1.0, 1.0])?;
    assert_factor(&ascending, 1.0, 0x3eab_e96e_b0ed_29d1)?;
    assert_factor(&descending, 1.0, 0x3eab_e96e_b0ed_29d0)?;
    Ok(())
}

#[test]
fn minimum_positive_variance_has_a_finite_nonzero_denominator() -> Result<(), String> {
    let estimate = estimate(&[f64::from_bits(0x1e80_0000_0000_0000)])?;
    assert_eq!(estimate.squared_layer_sum().to_bits(), 1);
    assert_eq!(estimate.deviation().to_bits(), 0x1e60_0000_0000_0000);
    assert_factor(&estimate, 1.0, 0x615e_2b7d_ddfe_fa65)?;
    Ok(())
}

#[test]
fn division_overflow_refuses_a_factor_from_finite_inputs() -> Result<(), String> {
    let estimate = estimate(&[f64::from_bits(0x1e80_0000_0000_0000)])?;
    for target in [f64::MAX, -f64::MAX] {
        assert_eq!(
            SuppliedTargetFactor::from_estimate(&estimate, target).err(),
            Some(FactorError::NonFiniteFactor),
        );
    }
    Ok(())
}

#[test]
fn maximum_finite_targets_need_not_overflow_the_factor() -> Result<(), String> {
    let estimate = estimate(&[1.0])?;
    assert_factor(&estimate, f64::MAX, 0x7feb_e96e_b0ed_53ae)?;
    assert_factor(&estimate, -f64::MAX, 0xffeb_e96e_b0ed_53ae)?;
    Ok(())
}

#[test]
fn signed_zero_and_numerator_underflow_are_admitted() -> Result<(), String> {
    let estimate = estimate(&[1.0])?;
    for target in [0.0, f64::from_bits(1)] {
        assert_factor(&estimate, target, 0)?;
    }
    for target in [-0.0, f64::from_bits(0x8000_0000_0000_0001)] {
        assert_factor(&estimate, target, 0x8000_0000_0000_0000)?;
    }
    Ok(())
}

#[test]
fn nonzero_subnormal_numerator_can_underflow_during_division() -> Result<(), String> {
    let amplitude = f64::from_bits(0x6000_0000_0000_0000);
    let estimate = estimate(&[amplitude; 3])?;
    assert_factor(&estimate, f64::MIN_POSITIVE, 0)?;
    assert_factor(&estimate, -f64::MIN_POSITIVE, 0x8000_0000_0000_0000)?;
    Ok(())
}

#[test]
fn large_completed_estimate_produces_the_independent_small_factor() -> Result<(), String> {
    let amplitude = f64::from_bits(0x6000_0000_0000_0000);
    let estimate = estimate(&[amplitude; 3])?;
    assert_factor(&estimate, 1.0, 0x1fd0_1d6a_d4f9_4982)?;
    Ok(())
}

#[test]
fn full_capacity_completed_estimate_requires_no_new_layer_plan() -> Result<(), String> {
    let estimate = estimate(&[1.0; 32])?;
    assert_eq!(estimate.amplitude_count(), 32);
    assert_factor(&estimate, 1.0, 0x3fc3_bc95_6d11_612c)?;
    Ok(())
}

#[test]
fn ordinary_negative_target_is_in_the_original_supplied_domain() -> Result<(), String> {
    let estimate = estimate(&[1.0])?;
    assert_factor(&estimate, -7.5, 0xc01a_2ad7_c5de_7e75)?;
    Ok(())
}

#[test]
fn refusal_preserves_the_estimate_and_existing_copied_factor() -> Result<(), String> {
    let estimate = estimate(&[1.0])?;
    let completed = SuppliedTargetFactor::from_estimate(&estimate, 10.0)
        .map_err(|error| format!("factor refused: {error:?}"))?;
    let copy = completed;
    let target = f64::from_bits(0x7ff8_0000_0000_0001);
    assert_eq!(
        SuppliedTargetFactor::from_estimate(&estimate, target).err(),
        Some(FactorError::NonFiniteTargetAmplitude),
    );
    assert_eq!(target.to_bits(), 0x7ff8_0000_0000_0001);
    assert_eq!(estimate.amplitude_count(), 1);
    assert_eq!(
        estimate.squared_layer_sum().to_bits(),
        0x3fb2_b188_5c6c_53d7
    );
    assert_eq!(estimate.deviation().to_bits(), 0x3fd1_4b5c_e385_aa29);
    assert_eq!(copy.input_deviation().to_bits(), 0x3fd1_4b5c_e385_aa29);
    assert_eq!(copy.target_amplitude().to_bits(), 0x4024_0000_0000_0000);
    assert_eq!(completed.factor().to_bits(), 0x4021_71e5_2e94_544d);
    Ok(())
}
