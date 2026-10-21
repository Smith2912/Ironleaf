// Public API cases from the original 34fc1d5a G2 contract and its 26-row matrix.
// G2-23/24 are module compile-fail examples, G2-25 is a source-review invariant,
// and G2-26 references the existing signed-reducer test rather than a target case.
// Null/unproved compound bits are deliberately not computed through this API.
use ironleaf_world::amplitude_plan::{AmplitudePlanError, AmplitudeRecord};
use ironleaf_world::normal_deviation::DeviationError;
use ironleaf_world::unadjusted_normalization::{
    UnadjustedNormalizationError as Error, UnadjustedNormalizationPlan as Plan,
};
use ironleaf_world::unadjusted_parameters::ParameterPlanError;

fn build(amplitude: f64, base: i32, count: usize, modifiers: &[f64]) -> Result<Plan, String> {
    Plan::from_bounded_parameters(amplitude, base, count, modifiers)
        .map_err(|error| format!("constructor refused: {error:?}"))
}

fn record(plan: &Plan, index: usize) -> Result<AmplitudeRecord, String> {
    plan.amplitude_plan()
        .record(index)
        .ok_or_else(|| format!("missing retained record {index}"))
}

fn assert_bindings(plan: &Plan) {
    let count = plan.amplitude_plan().record_count();
    assert_eq!(plan.target_sum().count(), count);
    assert_eq!(plan.deviation_estimate().amplitude_count(), count);
    assert_eq!(
        plan.normalization_factor().target_amplitude().to_bits(),
        plan.target_sum().value().to_bits()
    );
    assert_eq!(
        plan.normalization_factor().input_deviation().to_bits(),
        plan.deviation_estimate().deviation().to_bits()
    );
}

fn assert_zero_scalars(plan: &Plan) {
    assert_bindings(plan);
    assert_eq!(plan.target_sum().value().to_bits(), 0);
    assert_eq!(plan.deviation_estimate().deviation().to_bits(), 0);
    assert_eq!(plan.normalization_factor().factor().to_bits(), 0);
}

// Getter snapshots for immutability/metamorphic obligations, not a numeric oracle.
fn scalar_bits(plan: &Plan) -> [u64; 9] {
    [
        plan.target_sum().primary().to_bits(),
        plan.target_sum().correction().to_bits(),
        plan.target_sum().simple_sum().to_bits(),
        plan.target_sum().value().to_bits(),
        plan.deviation_estimate().squared_layer_sum().to_bits(),
        plan.deviation_estimate().deviation().to_bits(),
        plan.normalization_factor().input_deviation().to_bits(),
        plan.normalization_factor().target_amplitude().to_bits(),
        plan.normalization_factor().factor().to_bits(),
    ]
}

#[test]
fn g2_01_empty_unadjusted_plan_has_positive_zero_outputs() -> Result<(), String> {
    let plan = build(-0.0, -32, 0, &[])?;
    assert_eq!(plan.amplitude_plan().original_count(), 0);
    assert_eq!(plan.amplitude_plan().record_count(), 0);
    assert_zero_scalars(&plan);
    Ok(())
}

#[test]
fn g2_02_sparse_records_derive_target_from_modified_amplitudes() -> Result<(), String> {
    let plan = build(8.0, -2, 4, &[0.0, 1.0, -0.0, -2.0])?;
    let first = record(&plan, 0)?;
    let second = record(&plan, 1)?;
    assert_eq!(plan.amplitude_plan().original_count(), 4);
    assert_eq!(plan.amplitude_plan().record_count(), 2);
    assert_eq!((first.source_index(), first.octave_index()), (1, -1));
    assert_eq!((second.source_index(), second.octave_index()), (3, 1));
    assert_eq!(first.coefficients(), (0.5, 4.0));
    assert_eq!(second.coefficients(), (2.0, -2.0));
    assert_eq!(plan.target_sum().value(), 6.0);
    assert_bindings(&plan);
    // Compound deviation/factor bits remain unproved in this contract revision.
    Ok(())
}

#[test]
fn g2_03_zero_products_are_retained_and_magnitudes_are_positive_zero() -> Result<(), String> {
    let plan = build(-0.0, 0, 2, &[1.0, -1.0])?;
    assert_eq!(plan.amplitude_plan().record_count(), 2);
    assert_eq!(record(&plan, 0)?.source_index(), 0);
    assert_eq!(record(&plan, 1)?.source_index(), 1);
    assert_eq!(
        record(&plan, 0)?.coefficients().1.to_bits(),
        0x8000_0000_0000_0000
    );
    assert_eq!(record(&plan, 1)?.coefficients().1.to_bits(), 0);
    assert_zero_scalars(&plan);
    Ok(())
}

#[test]
fn g2_04_negative_default_amplitudes_are_not_rewritten_as_magnitudes() -> Result<(), String> {
    let plan = build(-8.0, -3, 3, &[])?;
    for (index, amplitude) in [(0, -8.0), (1, -4.0), (2, -2.0)] {
        assert_eq!(record(&plan, index)?.source_index(), index);
        assert_eq!(record(&plan, index)?.coefficients().1, amplitude);
    }
    assert_eq!(plan.target_sum().value(), 14.0);
    assert_bindings(&plan);
    // No compound deviation/factor literal is supplied for this row.
    Ok(())
}

#[test]
fn g2_05_explicit_units_and_defaults_have_identical_completed_metadata() -> Result<(), String> {
    let default = build(-8.0, -3, 3, &[])?;
    let explicit = build(-8.0, -3, 3, &[1.0, 1.0, 1.0])?;
    assert_eq!(scalar_bits(&default), scalar_bits(&explicit));
    assert_eq!(
        default.amplitude_plan().original_count(),
        explicit.amplitude_plan().original_count()
    );
    assert_eq!(
        default.amplitude_plan().record_count(),
        explicit.amplitude_plan().record_count()
    );
    for index in 0..default.amplitude_plan().record_count() {
        let a = record(&default, index)?;
        let b = record(&explicit, index)?;
        assert_eq!(a.source_index(), b.source_index());
        assert_eq!(a.octave_index(), b.octave_index());
        assert_eq!(a.coefficients().0.to_bits(), b.coefficients().0.to_bits());
        assert_eq!(a.coefficients().1.to_bits(), b.coefficients().1.to_bits());
    }
    Ok(())
}

#[test]
fn g2_06_retained_modifier_adjustments_reuse_established_deviation_bits() -> Result<(), String> {
    let plan = build(1.0, -3, 4, &[1.0, 0.0, 8.0, 24.0])?;
    for (retained, source, amplitude) in [(0, 0, 1.0), (1, 2, 2.0), (2, 3, 3.0)] {
        assert_eq!(record(&plan, retained)?.source_index(), source);
        assert_eq!(record(&plan, retained)?.coefficients().1, amplitude);
    }
    assert_eq!(plan.target_sum().value(), 6.0);
    assert_eq!(
        plan.deviation_estimate().squared_layer_sum().to_bits(),
        0x3ff0_5b57_50de_c95d
    );
    assert_eq!(
        plan.deviation_estimate().deviation().to_bits(),
        0x3ff0_2d6b_318c_f493
    );
    assert_bindings(&plan);
    // Target6 factor bits are unproved; supplied-target1/10 are not substitutes.
    Ok(())
}

#[test]
fn g2_07_small_positive_magnitudes_preserve_compensated_target() -> Result<(), String> {
    let plan = build(
        1.0,
        0,
        3,
        &[
            1.0,
            f64::from_bits(0x3cb0_0000_0000_0000),
            f64::from_bits(0x3cc0_0000_0000_0000),
        ],
    )?;
    assert_eq!(
        record(&plan, 1)?.coefficients().1.to_bits(),
        0x3ca0_0000_0000_0000
    );
    assert_eq!(
        record(&plan, 2)?.coefficients().1.to_bits(),
        0x3ca0_0000_0000_0000
    );
    assert_eq!(plan.target_sum().value().to_bits(), 0x3ff0_0000_0000_0001);
    assert_eq!(
        plan.target_sum().simple_sum().to_bits(),
        0x3ff0_0000_0000_0000
    );
    assert_bindings(&plan);
    // Compound deviation/factor bits are not inferred from the constructor.
    Ok(())
}

#[test]
fn g2_08_magnitude_mapping_precedes_reduction_without_changing_signed_records() -> Result<(), String>
{
    let small = f64::from_bits(0x3cb0_0000_0000_0000);
    let next = f64::from_bits(0x3cc0_0000_0000_0000);
    let positive = build(1.0, 0, 3, &[1.0, small, next])?;
    let signed = build(1.0, 0, 3, &[1.0, -small, -next])?;
    assert_eq!(scalar_bits(&signed), scalar_bits(&positive));
    assert_eq!(
        record(&signed, 1)?.coefficients().1.to_bits(),
        0xbca0_0000_0000_0000
    );
    assert_eq!(
        record(&signed, 2)?.coefficients().1.to_bits(),
        0xbca0_0000_0000_0000
    );
    assert_eq!(signed.target_sum().value().to_bits(), 0x3ff0_0000_0000_0001);
    Ok(())
}

#[test]
fn g2_09_unit_pipeline_uses_the_independent_target_deviation_and_factor_literals()
-> Result<(), String> {
    let plan = build(-1.0, 0, 1, &[])?;
    assert_eq!(record(&plan, 0)?.coefficients().1, -1.0);
    assert_eq!(plan.target_sum().value().to_bits(), 0x3ff0_0000_0000_0000);
    assert_eq!(
        plan.deviation_estimate().deviation().to_bits(),
        0x3fd1_4b5c_e385_aa29
    );
    assert_eq!(
        plan.normalization_factor().factor().to_bits(),
        0x3feb_e96e_b0ed_53af
    );
    assert_bindings(&plan);
    Ok(())
}

#[test]
fn g2_10_all_zero_modifiers_omit_all_original_slots() -> Result<(), String> {
    let modifiers = std::array::from_fn::<_, 32, _>(|i| if i % 2 == 0 { 0.0 } else { -0.0 });
    let plan = build(1.0, 0, 32, &modifiers)?;
    assert_eq!(plan.amplitude_plan().original_count(), 32);
    assert_eq!(plan.amplitude_plan().record_count(), 0);
    assert_zero_scalars(&plan);
    Ok(())
}

#[test]
fn g2_11_full_capacity_keeps_the_original_upper_slot_metadata() -> Result<(), String> {
    let plan = build(1.0, 0, 32, &[])?;
    assert_eq!(plan.amplitude_plan().original_count(), 32);
    assert_eq!(plan.amplitude_plan().record_count(), 32);
    let last = record(&plan, 31)?;
    assert_eq!((last.source_index(), last.octave_index()), (31, 31));
    assert_eq!(last.coefficients().0, 2147483648.0);
    assert_eq!(last.coefficients().1.to_bits(), 0x3e00_0000_0000_0000);
    assert_bindings(&plan);
    // Target/deviation/factor exact literals remain unproved for this row.
    Ok(())
}

#[test]
fn g2_12_base_range_precedes_all_delegated_errors() {
    assert_eq!(
        Plan::from_bounded_parameters(f64::NAN, 1, 33, &[f64::NAN]).err(),
        Some(Error::Parameters(ParameterPlanError::BaseOctaveRange)),
    );
}

#[test]
fn g2_13_initial_amplitude_admission_precedes_count_and_modifiers() {
    assert_eq!(
        Plan::from_bounded_parameters(f64::INFINITY, 0, 33, &[f64::NAN]).err(),
        Some(Error::Parameters(ParameterPlanError::Plan(
            AmplitudePlanError::InvalidInitialAmplitude
        ))),
    );
}

#[test]
fn g2_14_count_cap_precedes_modifier_length() {
    assert_eq!(
        Plan::from_bounded_parameters(1.0, -32, 33, &[f64::NAN]).err(),
        Some(Error::Parameters(ParameterPlanError::Plan(
            AmplitudePlanError::OriginalCountLimit
        ))),
    );
}

#[test]
fn g2_15_modifier_length_precedes_modifier_value() {
    assert_eq!(
        Plan::from_bounded_parameters(1.0, -1, 2, &[f64::NAN]).err(),
        Some(Error::Parameters(ParameterPlanError::Plan(
            AmplitudePlanError::ModifierLength
        ))),
    );
}

#[test]
fn g2_16_invalid_modifier_keeps_its_original_sparse_source_index() {
    assert_eq!(
        Plan::from_bounded_parameters(1.0, -2, 3, &[0.0, 1.0, f64::NAN]).err(),
        Some(Error::Parameters(ParameterPlanError::Plan(
            AmplitudePlanError::InvalidModifier { source_index: 2 }
        ))),
    );
}

#[test]
fn g2_17_modified_amplitude_overflow_precedes_later_nan() {
    assert_eq!(
        Plan::from_bounded_parameters(f64::MAX, 0, 2, &[2.0, f64::NAN]).err(),
        Some(Error::Parameters(ParameterPlanError::Plan(
            AmplitudePlanError::NonFiniteModifiedAmplitude { source_index: 0 }
        ))),
    );
}

#[test]
fn g2_18_complete_parameter_admission_precedes_deviation_arithmetic() {
    assert_eq!(
        Plan::from_bounded_parameters(f64::MAX, 0, 2, &[1.0, f64::NAN]).err(),
        Some(Error::Parameters(ParameterPlanError::Plan(
            AmplitudePlanError::InvalidModifier { source_index: 1 }
        ))),
    );
}

#[test]
fn g2_19_nested_deviation_index_is_retained_position_not_original_slot() {
    // Retained0 is original source1. Preserve the helper's retained0 verbatim.
    assert_eq!(
        Plan::from_bounded_parameters(f64::MAX, 0, 2, &[0.0, 1.0]).err(),
        Some(Error::Deviation(DeviationError::NonFiniteSquare {
            source_index: 0
        })),
    );
}

#[test]
fn g2_20_nonfinite_target_diagnostics_do_not_hoist_factor_admission() {
    // Target computation finishes before this deviation refusal. The existing
    // helper overflow witness covers its infinity; no partial object is exposed.
    assert_eq!(
        Plan::from_bounded_parameters(f64::MAX, 0, 2, &[1.0, 2.0]).err(),
        Some(Error::Deviation(DeviationError::NonFiniteSquare {
            source_index: 0
        })),
    );
}

#[test]
fn g2_21_subnormal_underflow_keeps_both_signed_records() -> Result<(), String> {
    let plan = build(f64::from_bits(0x8000_0000_0000_0001), -32, 2, &[])?;
    assert_eq!(plan.amplitude_plan().record_count(), 2);
    assert_eq!(
        record(&plan, 0)?.coefficients().1.to_bits(),
        0x8000_0000_0000_0001
    );
    assert_eq!(
        record(&plan, 1)?.coefficients().1.to_bits(),
        0x8000_0000_0000_0000
    );
    assert_eq!(plan.deviation_estimate().deviation().to_bits(), 0);
    assert_eq!(plan.normalization_factor().factor().to_bits(), 0);
    assert_bindings(&plan);
    // The matrix's target_bits is NULL: no unaccepted minsub target assertion.
    Ok(())
}

#[test]
fn g2_22_refusal_preserves_caller_bits_and_every_previous_getter() -> Result<(), String> {
    let prior = build(-1.0, 0, 1, &[])?;
    let before_scalars = scalar_bits(&prior);
    let before_record = record(&prior, 0)?;
    let modifiers = [2.0, f64::from_bits(0x7ff8_0000_0000_0001)];
    let before_modifiers = modifiers.map(f64::to_bits);
    assert_eq!(
        Plan::from_bounded_parameters(f64::MAX, 0, 2, &modifiers).err(),
        Some(Error::Parameters(ParameterPlanError::Plan(
            AmplitudePlanError::NonFiniteModifiedAmplitude { source_index: 0 }
        ))),
    );
    assert_eq!(modifiers.map(f64::to_bits), before_modifiers);
    assert_eq!(scalar_bits(&prior), before_scalars);
    assert_eq!(prior.amplitude_plan().original_count(), 1);
    assert_eq!(prior.amplitude_plan().record_count(), 1);
    let after_record = record(&prior, 0)?;
    assert_eq!(after_record.source_index(), before_record.source_index());
    assert_eq!(after_record.octave_index(), before_record.octave_index());
    assert_eq!(
        after_record.coefficients().0.to_bits(),
        before_record.coefficients().0.to_bits()
    );
    assert_eq!(
        after_record.coefficients().1.to_bits(),
        before_record.coefficients().1.to_bits()
    );
    Ok(())
}
