//! Original literal metadata fixtures through the public crate export.
use ironleaf_world::amplitude_plan::{AmplitudePlan, AmplitudePlanError, MAX_AMPLITUDE_SLOTS};

fn checked<T, E: std::fmt::Debug>(value: Result<T, E>) -> Result<T, String> {
    value.map_err(|error| format!("{error:?}"))
}

fn records(plan: &AmplitudePlan) -> Vec<(usize, i32, u64, u64)> {
    (0..plan.record_count())
        .filter_map(|index| plan.record(index))
        .map(|record| {
            let (frequency, amplitude) = record.coefficients();
            (
                record.source_index(),
                record.octave_index(),
                frequency.to_bits(),
                amplitude.to_bits(),
            )
        })
        .collect()
}

#[test]
fn sparse_literal_preserves_original_slots_and_unmodified_progression() -> Result<(), String> {
    let plan = checked(AmplitudePlan::from_unadjusted(
        1.0,
        8.0,
        -2,
        4,
        &[1.0, 0.0, -2.0, 1.0],
    ))?;
    assert_eq!(plan.original_count(), 4);
    assert_eq!(plan.record_count(), 3);
    assert_eq!(
        records(&plan),
        vec![
            (0, -2, 0x3ff0_0000_0000_0000, 0x4020_0000_0000_0000),
            (2, 0, 0x4010_0000_0000_0000, 0xc010_0000_0000_0000),
            (3, 1, 0x4020_0000_0000_0000, 0x3ff0_0000_0000_0000),
        ]
    );
    assert!(plan.record(3).is_none());
    assert!(plan.record(usize::MAX).is_none());
    Ok(())
}

#[test]
fn empty_modifiers_equal_explicit_ones() -> Result<(), String> {
    let implicit = checked(AmplitudePlan::from_unadjusted(-2.0, -8.0, 9, 4, &[]))?;
    let explicit = checked(AmplitudePlan::from_unadjusted(-2.0, -8.0, 9, 4, &[1.0; 4]))?;
    assert_eq!(records(&implicit), records(&explicit));
    assert_eq!(
        records(&implicit),
        vec![
            (0, 9, (-2.0_f64).to_bits(), (-8.0_f64).to_bits()),
            (1, 10, (-4.0_f64).to_bits(), (-4.0_f64).to_bits()),
            (2, 11, (-8.0_f64).to_bits(), (-2.0_f64).to_bits()),
            (3, 12, (-16.0_f64).to_bits(), (-1.0_f64).to_bits()),
        ]
    );
    Ok(())
}

#[test]
fn empty_plan_validates_frequency_then_amplitude_before_count_and_length() -> Result<(), String> {
    let plan = checked(AmplitudePlan::from_unadjusted(
        f64::MAX,
        -0.0,
        i32::MAX,
        0,
        &[],
    ))?;
    assert_eq!(plan.original_count(), 0);
    assert_eq!(plan.record_count(), 0);
    assert!(plan.record(0).is_none());
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            AmplitudePlan::from_unadjusted(invalid, f64::NAN, 0, usize::MAX, &[0.0]).err(),
            Some(AmplitudePlanError::InvalidInitialFrequency)
        );
        assert_eq!(
            AmplitudePlan::from_unadjusted(1.0, invalid, 0, usize::MAX, &[0.0]).err(),
            Some(AmplitudePlanError::InvalidInitialAmplitude)
        );
        assert_eq!(
            AmplitudePlan::from_unadjusted(invalid, 1.0, 0, 0, &[]).err(),
            Some(AmplitudePlanError::InvalidInitialFrequency)
        );
        assert_eq!(
            AmplitudePlan::from_unadjusted(1.0, invalid, 0, 0, &[]).err(),
            Some(AmplitudePlanError::InvalidInitialAmplitude)
        );
    }
    assert_eq!(
        AmplitudePlan::from_unadjusted(1.0, 1.0, 0, 0, &[0.0]).err(),
        Some(AmplitudePlanError::ModifierLength)
    );
    Ok(())
}

#[test]
fn capacity_precedes_modifier_length_and_index_checks() -> Result<(), String> {
    assert_eq!(
        AmplitudePlan::from_unadjusted(1.0, 1.0, i32::MAX, 33, &[f64::NAN]).err(),
        Some(AmplitudePlanError::OriginalCountLimit)
    );
    assert_eq!(
        AmplitudePlan::from_unadjusted(1.0, 1.0, 0, usize::MAX, &[]).err(),
        Some(AmplitudePlanError::OriginalCountLimit)
    );
    let plan = checked(AmplitudePlan::from_unadjusted(
        1.0,
        1.0,
        i32::MAX - 31,
        MAX_AMPLITUDE_SLOTS,
        &[],
    ))?;
    assert_eq!(plan.original_count(), 32);
    assert_eq!(plan.record_count(), 32);
    let last = plan.record(31).ok_or("Missing final bounded record")?;
    assert_eq!(last.source_index(), 31);
    assert_eq!(last.octave_index(), i32::MAX);
    assert_eq!(
        last.coefficients(),
        (2_147_483_648.0, 1.0 / 2_147_483_648.0)
    );
    assert!(plan.record(32).is_none());
    Ok(())
}

#[test]
fn modifier_length_precedes_checked_index_and_never_defaults_a_short_list() {
    for modifiers in [&[1.0][..], &[1.0, 1.0, 1.0][..]] {
        assert_eq!(
            AmplitudePlan::from_unadjusted(1.0, 1.0, i32::MAX, 2, modifiers).err(),
            Some(AmplitudePlanError::ModifierLength)
        );
    }
}

#[test]
fn checked_indices_precede_loop_even_for_omitted_slots() -> Result<(), String> {
    for modifiers in [&[f64::NAN, 0.0][..], &[0.0, -0.0][..]] {
        assert_eq!(
            AmplitudePlan::from_unadjusted(f64::MAX, 1.0, i32::MAX, 2, modifiers).err(),
            Some(AmplitudePlanError::OctaveIndexOverflow)
        );
    }
    let plan = checked(AmplitudePlan::from_unadjusted(1.0, 1.0, i32::MIN, 1, &[]))?;
    assert_eq!(
        plan.record(0)
            .ok_or("Missing minimum index")?
            .octave_index(),
        i32::MIN
    );
    Ok(())
}

#[test]
fn signed_zero_modifiers_omit_but_zero_amplitudes_remain_records() -> Result<(), String> {
    let plan = checked(AmplitudePlan::from_unadjusted(
        -0.0,
        -0.0,
        -7,
        4,
        &[0.0, -0.0, 1.0, -1.0],
    ))?;
    assert_eq!(
        records(&plan),
        vec![
            (2, -5, 0x8000_0000_0000_0000, 0x8000_0000_0000_0000),
            (3, -4, 0x8000_0000_0000_0000, 0x0000_0000_0000_0000),
        ]
    );
    Ok(())
}

#[test]
fn underflowed_amplitudes_are_retained_with_signed_bits() -> Result<(), String> {
    for sign in [0, 0x8000_0000_0000_0000] {
        let min = f64::from_bits(sign | 1);
        let plan = checked(AmplitudePlan::from_unadjusted(0.0, min, 0, 2, &[]))?;
        assert_eq!(records(&plan), vec![(0, 0, 0, sign | 1), (1, 1, 0, sign)]);
        let product_underflow = checked(AmplitudePlan::from_unadjusted(0.0, min, 0, 1, &[0.5]))?;
        assert_eq!(records(&product_underflow), vec![(0, 0, 0, sign)]);
    }
    Ok(())
}

#[test]
fn final_unused_frequency_overflow_is_accepted() -> Result<(), String> {
    for frequency in [f64::MAX, -f64::MAX] {
        let plan = checked(AmplitudePlan::from_unadjusted(
            frequency,
            f64::MAX,
            0,
            1,
            &[1.0],
        ))?;
        assert_eq!(
            records(&plan),
            vec![(0, 0, frequency.to_bits(), f64::MAX.to_bits())]
        );
        let omitted = checked(AmplitudePlan::from_unadjusted(
            frequency,
            f64::MAX,
            0,
            1,
            &[0.0],
        ))?;
        assert_eq!(omitted.original_count(), 1);
        assert_eq!(omitted.record_count(), 0);
    }
    Ok(())
}

#[test]
fn a_subsequent_original_slot_requires_finite_frequency_even_if_omitted() {
    for modifiers in [&[1.0, 1.0][..], &[0.0, 0.0][..], &[0.0, f64::NAN][..]] {
        assert_eq!(
            AmplitudePlan::from_unadjusted(f64::MAX, 1.0, 0, 2, modifiers).err(),
            Some(AmplitudePlanError::NonFiniteFrequencyAdvance { source_index: 0 })
        );
    }
}

#[test]
fn overflow_at_the_second_advance_depends_on_original_count() -> Result<(), String> {
    let initial = f64::MAX * 0.5;
    let plan = checked(AmplitudePlan::from_unadjusted(initial, 1.0, 0, 2, &[]))?;
    assert_eq!(
        records(&plan),
        vec![
            (0, 0, initial.to_bits(), 1.0_f64.to_bits()),
            (1, 1, f64::MAX.to_bits(), 0.5_f64.to_bits())
        ]
    );
    assert_eq!(
        AmplitudePlan::from_unadjusted(initial, 1.0, 0, 3, &[]).err(),
        Some(AmplitudePlanError::NonFiniteFrequencyAdvance { source_index: 1 })
    );
    Ok(())
}

#[test]
fn modifier_refusal_precedes_its_product_and_frequency_advance() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            AmplitudePlan::from_unadjusted(f64::MAX, f64::MAX, 0, 2, &[invalid, 0.0]).err(),
            Some(AmplitudePlanError::InvalidModifier { source_index: 0 })
        );
        assert_eq!(
            AmplitudePlan::from_unadjusted(1.0, 1.0, 0, 2, &[0.0, invalid]).err(),
            Some(AmplitudePlanError::InvalidModifier { source_index: 1 })
        );
    }
}

#[test]
fn modified_product_refusal_precedes_frequency_advance() {
    assert_eq!(
        AmplitudePlan::from_unadjusted(f64::MAX, f64::MAX, 0, 2, &[2.0, 0.0]).err(),
        Some(AmplitudePlanError::NonFiniteModifiedAmplitude { source_index: 0 })
    );
    assert_eq!(
        AmplitudePlan::from_unadjusted(1.0, f64::MAX, 0, 2, &[0.0, 4.0]).err(),
        Some(AmplitudePlanError::NonFiniteModifiedAmplitude { source_index: 1 })
    );
}

#[test]
fn stored_coefficients_keep_double_precision() -> Result<(), String> {
    let value = f64::from_bits(0x3ff0_0000_0000_0001);
    let plan = checked(AmplitudePlan::from_unadjusted(value, value, 0, 2, &[]))?;
    assert_eq!(
        records(&plan),
        vec![
            (0, 0, 0x3ff0_0000_0000_0001, 0x3ff0_0000_0000_0001),
            (1, 1, 0x4000_0000_0000_0001, 0x3fe0_0000_0000_0001),
        ]
    );
    Ok(())
}

#[test]
fn later_failure_preserves_caller_modifiers_and_existing_plan() -> Result<(), String> {
    let good = checked(AmplitudePlan::from_unadjusted(
        1.0,
        8.0,
        0,
        3,
        &[1.0, 0.0, -2.0],
    ))?;
    let before = records(&good);
    let modifiers = [1.0, -0.0, f64::MAX];
    let bits = modifiers.map(f64::to_bits);
    assert_eq!(
        AmplitudePlan::from_unadjusted(1.0, f64::MAX, 0, 3, &modifiers).err(),
        Some(AmplitudePlanError::NonFiniteModifiedAmplitude { source_index: 2 })
    );
    assert_eq!(modifiers.map(f64::to_bits), bits);
    assert_eq!(records(&good), before);
    Ok(())
}
