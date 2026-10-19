//! Original supplied-state fixtures; no game/reference execution is used.
use ironleaf_world::noise_octaves::OctaveError;
use ironleaf_world::normal_noise::{
    MAX_NORMAL_OCTAVES, NormalNoiseError, NormalOctave, SuppliedNormalNoise,
};
use ironleaf_world::perlin_noise::{MAX_NOISE_COORDINATE, NoiseError, PerlinNoise};

fn checked<T, E: std::fmt::Debug>(value: Result<T, E>) -> Result<T, String> {
    value.map_err(|error| format!("{error:?}"))
}

fn noise(offsets: [f64; 3]) -> Result<PerlinNoise, String> {
    checked(PerlinNoise::from_parts(
        std::array::from_fn(|index| index as u8),
        offsets,
    ))
}

fn octave(frequency: f64, amplitude: f64) -> Result<NormalOctave, String> {
    let half = noise([0.5, 0.0, 0.0])?;
    checked(NormalOctave::new(half, half, frequency, amplitude))
}

fn coefficient_bits(stack: &SuppliedNormalNoise) -> Vec<(u64, u32)> {
    (0..stack.layer_count())
        .filter_map(|index| stack.layer_coefficients(index))
        .map(|(frequency, amplitude)| (frequency.to_bits(), amplitude.to_bits()))
        .collect()
}

#[test]
fn record_validation_admits_doubles_and_checks_frequency_first() -> Result<(), String> {
    let sampler = noise([0.0; 3])?;
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            NormalOctave::new(sampler, sampler, invalid, f64::NAN),
            Err(NormalNoiseError::InvalidFrequency)
        ));
        assert!(matches!(
            NormalOctave::new(sampler, sampler, 1.0, invalid),
            Err(NormalNoiseError::InvalidAmplitude)
        ));
    }
    let record = octave(-2.0, f64::MAX)?;
    assert_eq!(record.coefficients(), (-2.0, f64::MAX));
    assert_eq!(
        octave(-0.0, -0.0)?.coefficients().0.to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(
        octave(-0.0, -0.0)?.coefficients().1.to_bits(),
        (-0.0_f64).to_bits()
    );
    Ok(())
}

#[test]
fn factor_and_count_precede_all_record_arithmetic() -> Result<(), String> {
    let problematic = octave(f64::MAX, f64::MAX)?;
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for records in [&[][..], &[problematic][..], &[problematic; 33][..]] {
            assert!(matches!(
                SuppliedNormalNoise::from_octaves(invalid, records),
                Err(NormalNoiseError::InvalidNormalizationFactor)
            ));
        }
    }
    assert!(matches!(
        SuppliedNormalNoise::from_octaves(f64::MAX, &[problematic; 33]),
        Err(NormalNoiseError::OctaveLimit)
    ));
    Ok(())
}

#[test]
fn per_record_weight_product_cast_then_frequency_precedence() -> Result<(), String> {
    assert!(matches!(
        SuppliedNormalNoise::from_octaves(2.0, &[octave(f64::MAX, f64::MAX)?]),
        Err(NormalNoiseError::NonFiniteWeightProduct { octave: 0 })
    ));
    assert!(matches!(
        SuppliedNormalNoise::from_octaves(1.0, &[octave(f64::MAX, f64::MAX)?]),
        Err(NormalNoiseError::NonFiniteWeightCast { octave: 0 })
    ));
    assert!(matches!(
        SuppliedNormalNoise::from_octaves(0.0, &[octave(f64::MAX, f64::MAX)?]),
        Err(NormalNoiseError::NonFiniteSecondFrequency { octave: 0 })
    ));
    Ok(())
}

#[test]
fn earlier_record_failure_precedes_later_record_failure() -> Result<(), String> {
    let records = [
        octave(0.0, 1.0)?,
        octave(f64::MAX, 1.0)?,
        octave(0.0, f64::MAX)?,
    ];
    assert!(matches!(
        SuppliedNormalNoise::from_octaves(2.0, &records),
        Err(NormalNoiseError::NonFiniteSecondFrequency { octave: 1 })
    ));
    for (factor, record, expected) in [
        (
            2.0,
            octave(0.0, f64::MAX)?,
            NormalNoiseError::NonFiniteWeightProduct { octave: 1 },
        ),
        (
            1.0,
            octave(0.0, f64::MAX)?,
            NormalNoiseError::NonFiniteWeightCast { octave: 1 },
        ),
    ] {
        assert!(matches!(
            SuppliedNormalNoise::from_octaves(factor, &[records[0], record]),
            Err(error) if error == expected
        ));
    }
    assert_eq!(records[1].coefficients(), (f64::MAX, 1.0));
    assert_eq!(records[2].coefficients(), (0.0, f64::MAX));
    Ok(())
}

#[test]
fn empty_stack_still_admits_original_coordinates() -> Result<(), String> {
    let stack = checked(SuppliedNormalNoise::from_octaves(-0.0, &[]))?;
    assert_eq!(stack.octave_count(), 0);
    assert_eq!(stack.layer_count(), 0);
    assert_eq!(stack.layer_coefficients(0), None);
    assert_eq!(stack.layer_coefficients(usize::MAX), None);
    assert_eq!(checked(stack.sample([-0.0; 3]))?.to_bits(), 0);
    assert_eq!(checked(stack.sample_xz(-0.0, -0.0))?.to_bits(), 0);
    for (point, expected) in [
        ([0.0, f64::NAN, 0.0], NoiseError::NonFiniteCoordinate),
        (
            [MAX_NOISE_COORDINATE + 1.0, f64::NAN, 0.0],
            NoiseError::CoordinateLimit,
        ),
    ] {
        assert_eq!(
            stack.sample(point),
            Err(NormalNoiseError::Stack(OctaveError::Input(expected)))
        );
    }
    assert_eq!(
        stack.sample_xz(0.0, f64::INFINITY),
        Err(NormalNoiseError::Stack(OctaveError::Input(
            NoiseError::NonFiniteCoordinate
        )))
    );
    Ok(())
}

#[test]
fn full_capacity_keeps_every_pair_and_half_contribution() -> Result<(), String> {
    let stack = checked(SuppliedNormalNoise::from_octaves(
        1.0,
        &[octave(0.0, 1.0)?; MAX_NORMAL_OCTAVES],
    ))?;
    assert_eq!(stack.octave_count(), 32);
    assert_eq!(stack.layer_count(), 64);
    assert_eq!(checked(stack.sample([0.0; 3]))?.to_bits(), 0x4200_0000);
    assert_eq!(checked(stack.sample_xz(0.0, 0.0))?.to_bits(), 0x4200_0000);
    assert_eq!(stack.layer_coefficients(62), Some((0.0, 1.0)));
    assert_eq!(stack.layer_coefficients(63), Some((0.0, 1.0)));
    assert_eq!(stack.layer_coefficients(64), None);
    Ok(())
}

#[test]
fn signed_zero_coefficients_survive_both_stored_layers() -> Result<(), String> {
    for (factor, amplitude, expected_weight) in [
        (0.0, 1.0, 0x0000_0000),
        (-0.0, 1.0, 0x8000_0000),
        (0.0, -1.0, 0x8000_0000),
        (-0.0, -1.0, 0x0000_0000),
    ] {
        let stack = checked(SuppliedNormalNoise::from_octaves(
            factor,
            &[octave(-0.0, amplitude)?],
        ))?;
        assert_eq!(
            coefficient_bits(&stack),
            vec![(0x8000_0000_0000_0000, expected_weight); 2]
        );
        assert_eq!(checked(stack.sample([0.0; 3]))?.to_bits(), 0);
    }
    Ok(())
}

#[test]
fn signed_underflow_and_large_supplied_amplitude_are_admitted() -> Result<(), String> {
    for (factor, amplitude, expected_weight) in [
        (f64::from_bits(1), 0.5, 0),
        (-f64::from_bits(1), 0.5, 0x8000_0000),
        (1.0, f64::from_bits(1), 0),
        (1.0, -f64::from_bits(1), 0x8000_0000),
        (0.0, f64::MAX, 0),
    ] {
        let stack = checked(SuppliedNormalNoise::from_octaves(
            factor,
            &[octave(0.0, amplitude)?],
        ))?;
        assert_eq!(coefficient_bits(&stack), vec![(0, expected_weight); 2]);
    }
    Ok(())
}

#[test]
fn weight_cast_occurs_after_the_double_product() -> Result<(), String> {
    // Exactly halfway above 1 rounds to even; one double ULP above it rounds up.
    for (amplitude, expected) in [
        (f64::from_bits(0x3ff0_0000_1000_0000), 0x3f80_0000),
        (f64::from_bits(0x3ff0_0000_1000_0001), 0x3f80_0001),
    ] {
        let stack = checked(SuppliedNormalNoise::from_octaves(
            1.0,
            &[octave(0.0, amplitude)?],
        ))?;
        assert_eq!(coefficient_bits(&stack), vec![(0, expected); 2]);
        // Two exact half contributions give back the stored float weight.
        assert_eq!(checked(stack.sample([0.0; 3]))?.to_bits(), expected);
    }
    Ok(())
}

#[test]
fn first_second_interleaving_keeps_distinct_sampler_states() -> Result<(), String> {
    let half = noise([0.5, 0.0, 0.0])?;
    let zero = noise([0.0; 3])?;
    let records = [
        checked(NormalOctave::new(half, zero, 0.0, 67_108_864.0))?,
        checked(NormalOctave::new(half, half, 0.0, 1.0))?,
        checked(NormalOctave::new(half, zero, 0.0, -67_108_864.0))?,
    ];
    let stack = checked(SuppliedNormalNoise::from_octaves(1.0, &records))?;
    // Sequential [2^25, 0, .5, .5, -2^25, 0] loses both halves.
    assert_eq!(checked(stack.sample([0.0; 3]))?.to_bits(), 0);
    assert_eq!(checked(stack.sample_xz(0.0, 0.0))?.to_bits(), 0);
    assert_eq!(stack.octave_count(), 3);
    assert_eq!(stack.layer_count(), 6);
    assert_eq!(
        coefficient_bits(&stack),
        vec![
            (0, 0x4c80_0000),
            (0, 0x4c80_0000),
            (0, 0x3f80_0000),
            (0, 0x3f80_0000),
            (0, 0xcc80_0000),
            (0, 0xcc80_0000)
        ]
    );
    Ok(())
}

#[test]
fn zero_weights_still_sample_both_members_with_flat_errors() -> Result<(), String> {
    for (frequency, expected_layer) in [(1.0, 3), (2.0, 2)] {
        let stack = checked(SuppliedNormalNoise::from_octaves(
            0.0,
            &[octave(0.0, 1.0)?, octave(frequency, 1.0)?],
        ))?;
        let expected = Err(NormalNoiseError::Stack(OctaveError::LayerNoise {
            layer: expected_layer,
            error: NoiseError::CoordinateLimit,
        }));
        assert_eq!(stack.sample([MAX_NOISE_COORDINATE, 0.0, 0.0]), expected);
        assert_eq!(stack.sample_xz(MAX_NOISE_COORDINATE, 0.0), expected);
        assert_eq!(stack.layer_count(), 4);
    }
    Ok(())
}

#[test]
fn nonfinite_accumulation_keeps_predecessor_layer_index() -> Result<(), String> {
    let stack = checked(SuppliedNormalNoise::from_octaves(
        1.0,
        &[octave(0.0, f64::from(f32::MAX))?; 2],
    ))?;
    assert_eq!(
        stack.sample([0.0; 3]),
        Err(NormalNoiseError::Stack(
            OctaveError::NonFiniteAccumulation { layer: 2 }
        ))
    );
    Ok(())
}

#[test]
fn independent_interleaving_discriminator() -> Result<(), String> {
    let half = noise([0.5, 0.0, 0.0])?;
    let minus_half = noise([1.5, 0.0, 0.0])?;
    let records = [
        checked(NormalOctave::new(half, minus_half, 1.0, 33_554_432.0))?,
        checked(NormalOctave::new(half, half, 1.0, 2.0))?,
    ];
    let stack = checked(SuppliedNormalNoise::from_octaves(1.0, &records))?;
    // Independent receipt: regrouping into two whole stacks would give 3f800000.
    assert_eq!(checked(stack.sample([0.0; 3]))?.to_bits(), 0x4000_0000);
    assert_eq!(
        coefficient_bits(&stack),
        vec![
            (0x3ff0_0000_0000_0000, 0x4c00_0000),
            (0x3ff0_4a3f_6b81_28fe, 0x4c00_0000),
            (0x3ff0_0000_0000_0000, 0x4000_0000),
            (0x3ff0_4a3f_6b81_28fe, 0x4000_0000),
        ]
    );
    Ok(())
}

#[test]
fn independent_early_shared_weight_cast_discriminator() -> Result<(), String> {
    let record = checked(NormalOctave::new(
        noise([0.25, 0.5, 0.75])?,
        noise([0.0; 3])?,
        1.0,
        f64::from_bits(0x3fef_ffff_e000_0000),
    ))?;
    let stack = checked(SuppliedNormalNoise::from_octaves(
        f64::from_bits(0x3ff0_0000_2000_0000),
        &[record],
    ))?;
    assert_eq!(
        coefficient_bits(&stack),
        vec![
            (0x3ff0_0000_0000_0000, 0x3f80_0000),
            (0x3ff0_4a3f_6b81_28fe, 0x3f80_0000),
        ]
    );
    // Independent receipt: applying the factor after sampling gives 3ed07c81.
    assert_eq!(checked(stack.sample([0.0; 3]))?.to_bits(), 0x3ed0_7c80);
    Ok(())
}

#[test]
fn independent_stored_second_frequency_grouping_discriminator() -> Result<(), String> {
    let sampler = noise([0.0, 0.25, 0.75])?;
    let record = checked(NormalOctave::new(
        sampler,
        sampler,
        f64::from_bits(0x3fb9_9999_9999_999a),
        1.0,
    ))?;
    let stack = checked(SuppliedNormalNoise::from_octaves(1.0, &[record]))?;
    assert_eq!(
        coefficient_bits(&stack),
        vec![
            (0x3fb9_9999_9999_999a, 0x3f80_0000),
            (0x3fba_1065_78ce_a7fd, 0x3f80_0000),
        ]
    );
    // Independent full public-pair witness: (x*frequency)*multiplier gives 3f0923e4.
    assert_eq!(
        checked(stack.sample([f64::from_bits(0x41f0_0000_0001_fab9), 0.0, 0.0]))?.to_bits(),
        0x3f09_23e0
    );
    Ok(())
}

#[test]
fn independent_scalar_and_planar_literals() -> Result<(), String> {
    let record = checked(NormalOctave::new(
        noise([0.0, 0.5, 0.0])?,
        noise([0.0, 0.25, 0.0])?,
        1.0,
        1.5,
    ))?;
    let stack = checked(SuppliedNormalNoise::from_octaves(
        f64::from_bits(0x3fe5_5555_5555_5555),
        &[record],
    ))?;
    assert_eq!(
        checked(stack.sample([0.25, 0.125, 0.75]))?.to_bits(),
        0x3f38_beda
    );
    assert_eq!(checked(stack.sample_xz(0.25, 0.75))?.to_bits(), 0x3ee7_77df);
    Ok(())
}

#[test]
fn independent_subnormal_weight_keeps_separate_contribution_rounding() -> Result<(), String> {
    let stack = checked(SuppliedNormalNoise::from_octaves(
        f64::from_bits(0x36a0_0000_0000_0000),
        &[octave(1.0, 1.0)?],
    ))?;
    assert_eq!(
        coefficient_bits(&stack),
        vec![(0x3ff0_0000_0000_0000, 1), (0x3ff0_4a3f_6b81_28fe, 1),]
    );
    // Each half of the minimum subnormal rounds to zero before addition.
    assert_eq!(checked(stack.sample([0.0; 3]))?.to_bits(), 0);
    Ok(())
}
