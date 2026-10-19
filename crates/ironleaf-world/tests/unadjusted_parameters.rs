use ironleaf_world::amplitude_plan::{AmplitudePlan, AmplitudePlanError, AmplitudeRecord};
use ironleaf_world::unadjusted_parameters::{ParameterPlanError, from_bounded_base_octave};

// Independently derived exact-rational literals from receipt 945126ea... .
// The expected values do not use the implementation's exponent-field formula.
const FREQUENCY_CASES: [(i32, u64); 33] = [
    (-32, 0x3df0_0000_0000_0000),
    (-31, 0x3e00_0000_0000_0000),
    (-30, 0x3e10_0000_0000_0000),
    (-29, 0x3e20_0000_0000_0000),
    (-28, 0x3e30_0000_0000_0000),
    (-27, 0x3e40_0000_0000_0000),
    (-26, 0x3e50_0000_0000_0000),
    (-25, 0x3e60_0000_0000_0000),
    (-24, 0x3e70_0000_0000_0000),
    (-23, 0x3e80_0000_0000_0000),
    (-22, 0x3e90_0000_0000_0000),
    (-21, 0x3ea0_0000_0000_0000),
    (-20, 0x3eb0_0000_0000_0000),
    (-19, 0x3ec0_0000_0000_0000),
    (-18, 0x3ed0_0000_0000_0000),
    (-17, 0x3ee0_0000_0000_0000),
    (-16, 0x3ef0_0000_0000_0000),
    (-15, 0x3f00_0000_0000_0000),
    (-14, 0x3f10_0000_0000_0000),
    (-13, 0x3f20_0000_0000_0000),
    (-12, 0x3f30_0000_0000_0000),
    (-11, 0x3f40_0000_0000_0000),
    (-10, 0x3f50_0000_0000_0000),
    (-9, 0x3f60_0000_0000_0000),
    (-8, 0x3f70_0000_0000_0000),
    (-7, 0x3f80_0000_0000_0000),
    (-6, 0x3f90_0000_0000_0000),
    (-5, 0x3fa0_0000_0000_0000),
    (-4, 0x3fb0_0000_0000_0000),
    (-3, 0x3fc0_0000_0000_0000),
    (-2, 0x3fd0_0000_0000_0000),
    (-1, 0x3fe0_0000_0000_0000),
    (0, 0x3ff0_0000_0000_0000),
];

fn plan(
    amplitude: f64,
    base: i32,
    count: usize,
    modifiers: &[f64],
) -> Result<AmplitudePlan, String> {
    from_bounded_base_octave(amplitude, base, count, modifiers)
        .map_err(|error| format!("parameter plan refused: {error:?}"))
}

fn record(plan: &AmplitudePlan, index: usize) -> Result<AmplitudeRecord, String> {
    plan.record(index)
        .ok_or_else(|| format!("missing record {index}"))
}

#[test]
fn every_admitted_base_matches_its_independent_literal_frequency() -> Result<(), String> {
    for (base, expected_frequency) in FREQUENCY_CASES {
        let plan = plan(1.0, base, 1, &[])?;
        let first = record(&plan, 0)?;
        assert_eq!(plan.original_count(), 1);
        assert_eq!(plan.record_count(), 1);
        assert_eq!(first.source_index(), 0);
        assert_eq!(first.octave_index(), base);
        assert_eq!(first.coefficients().0.to_bits(), expected_frequency);
    }
    Ok(())
}

#[test]
fn base_domain_refusal_precedes_empty_and_other_invalid_inputs() {
    for base in [-33, 1, i32::MIN, i32::MAX] {
        assert_eq!(
            from_bounded_base_octave(1.0, base, 0, &[]).err(),
            Some(ParameterPlanError::BaseOctaveRange),
        );
        assert_eq!(
            from_bounded_base_octave(f64::NAN, base, 33, &[f64::NAN]).err(),
            Some(ParameterPlanError::BaseOctaveRange),
        );
    }
}

#[test]
fn admitted_empty_plans_still_delegate_input_admission() -> Result<(), String> {
    for base in [-32, 0] {
        let empty = plan(-0.0, base, 0, &[])?;
        assert_eq!(empty.original_count(), 0);
        assert_eq!(empty.record_count(), 0);
        assert!(empty.record(0).is_none());
        assert_eq!(
            from_bounded_base_octave(f64::INFINITY, base, 0, &[]).err(),
            Some(ParameterPlanError::Plan(
                AmplitudePlanError::InvalidInitialAmplitude
            )),
        );
    }
    Ok(())
}

#[test]
fn amplitude_refusal_precedes_delegated_count_and_modifier_checks() {
    for amplitude in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            from_bounded_base_octave(amplitude, 0, 33, &[f64::NAN]).err(),
            Some(ParameterPlanError::Plan(
                AmplitudePlanError::InvalidInitialAmplitude
            )),
        );
    }
}

#[test]
fn delegated_count_limit_precedes_modifier_length() {
    assert_eq!(
        from_bounded_base_octave(1.0, -32, 33, &[f64::NAN]).err(),
        Some(ParameterPlanError::Plan(
            AmplitudePlanError::OriginalCountLimit
        )),
    );
}

#[test]
fn modifier_length_refusal_precedes_a_nonfinite_modifier() {
    assert_eq!(
        from_bounded_base_octave(1.0, -1, 2, &[f64::NAN]).err(),
        Some(ParameterPlanError::Plan(AmplitudePlanError::ModifierLength)),
    );
}

#[test]
fn sparse_records_keep_original_positions_and_progression() -> Result<(), String> {
    let plan = plan(8.0, -2, 4, &[0.0, 1.0, -0.0, -2.0])?;
    assert_eq!(plan.original_count(), 4);
    assert_eq!(plan.record_count(), 2);
    let first = record(&plan, 0)?;
    let second = record(&plan, 1)?;
    assert_eq!((first.source_index(), first.octave_index()), (1, -1));
    assert_eq!(first.coefficients(), (0.5, 4.0));
    assert_eq!((second.source_index(), second.octave_index()), (3, 1));
    assert_eq!(second.coefficients(), (2.0, -2.0));
    Ok(())
}

#[test]
fn default_modifiers_preserve_the_unadjusted_amplitude() -> Result<(), String> {
    for modifiers in [&[][..], &[1.0, 1.0, 1.0][..]] {
        let plan = plan(-8.0, -3, 3, modifiers)?;
        for (i, expected) in [(0, (0.125, -8.0)), (1, (0.25, -4.0)), (2, (0.5, -2.0))] {
            assert_eq!(record(&plan, i)?.coefficients(), expected);
        }
    }
    Ok(())
}

#[test]
fn signed_zero_amplitude_records_are_retained_with_their_product_signs() -> Result<(), String> {
    let plan = plan(-0.0, 0, 2, &[1.0, -1.0])?;
    assert_eq!(plan.record_count(), 2);
    assert_eq!(
        record(&plan, 0)?.coefficients().1.to_bits(),
        0x8000_0000_0000_0000
    );
    assert_eq!(record(&plan, 1)?.coefficients().1.to_bits(), 0);
    Ok(())
}

#[test]
fn amplitude_underflow_retains_records_in_the_existing_plan() -> Result<(), String> {
    for (initial_bits, final_bits) in [(1, 0), (0x8000_0000_0000_0001, 0x8000_0000_0000_0000)] {
        let plan = plan(f64::from_bits(initial_bits), -32, 2, &[])?;
        assert_eq!(plan.record_count(), 2);
        assert_eq!(record(&plan, 0)?.coefficients().1.to_bits(), initial_bits);
        assert_eq!(record(&plan, 1)?.coefficients().1.to_bits(), final_bits);
    }
    Ok(())
}

#[test]
fn full_capacity_visits_both_omitted_and_retained_original_slots() -> Result<(), String> {
    let omitted = plan(1.0, 0, 32, &[0.0; 32])?;
    assert_eq!(omitted.original_count(), 32);
    assert_eq!(omitted.record_count(), 0);
    let retained = plan(1.0, 0, 32, &[])?;
    assert_eq!(retained.record_count(), 32);
    let last = record(&retained, 31)?;
    assert_eq!((last.source_index(), last.octave_index()), (31, 31));
    assert_eq!(last.coefficients().0, 2147483648.0);
    assert_eq!(last.coefficients().1.to_bits(), 0x3e00_0000_0000_0000);
    Ok(())
}

#[test]
fn invalid_modifier_error_keeps_the_original_sparse_index() {
    assert_eq!(
        from_bounded_base_octave(1.0, -2, 3, &[0.0, 1.0, f64::NAN]).err(),
        Some(ParameterPlanError::Plan(
            AmplitudePlanError::InvalidModifier { source_index: 2 }
        )),
    );
}

#[test]
fn earlier_modified_amplitude_overflow_precedes_later_modifier_validation() {
    assert_eq!(
        from_bounded_base_octave(f64::MAX, 0, 2, &[2.0, f64::NAN]).err(),
        Some(ParameterPlanError::Plan(
            AmplitudePlanError::NonFiniteModifiedAmplitude { source_index: 0 }
        )),
    );
}

#[test]
fn finite_maximum_amplitude_can_complete_without_adjustment() -> Result<(), String> {
    let plan = plan(f64::MAX, 0, 1, &[])?;
    assert_eq!(
        record(&plan, 0)?.coefficients().1.to_bits(),
        f64::MAX.to_bits()
    );
    Ok(())
}

#[test]
fn refusal_preserves_modifier_bits_and_existing_plan() -> Result<(), String> {
    let completed = plan(8.0, -2, 1, &[])?;
    let modifiers = [2.0, f64::from_bits(0x7ff8_0000_0000_0001)];
    let before = modifiers.map(f64::to_bits);
    assert_eq!(
        from_bounded_base_octave(f64::MAX, 0, 2, &modifiers).err(),
        Some(ParameterPlanError::Plan(
            AmplitudePlanError::NonFiniteModifiedAmplitude { source_index: 0 }
        )),
    );
    assert_eq!(modifiers.map(f64::to_bits), before);
    assert_eq!(completed.original_count(), 1);
    assert_eq!(record(&completed, 0)?.coefficients(), (0.25, 8.0));
    Ok(())
}
