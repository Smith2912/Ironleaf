//! Original finite fixtures, including independently relayed analytic witnesses.
use ironleaf_world::noise_octaves::{MAX_NOISE_LAYERS, NoiseOctaves, OctaveError, PerlinLayer};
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

fn layer(frequency: f64, amplitude: f32) -> Result<PerlinLayer, String> {
    checked(PerlinLayer::new(noise([0.0; 3])?, frequency, amplitude))
}

fn coefficient_bits(stack: &NoiseOctaves) -> Vec<(u64, u32)> {
    (0..stack.layer_count())
        .filter_map(|index| stack.layer_coefficients(index))
        .map(|(frequency, amplitude)| (frequency.to_bits(), amplitude.to_bits()))
        .collect()
}

#[test]
fn empty_stack_admits_inputs_before_returning_positive_zero() -> Result<(), String> {
    let stack = checked(NoiseOctaves::from_layers(&[]))?;
    assert_eq!(checked(stack.sample([-0.0; 3]))?.to_bits(), 0);
    assert_eq!(checked(stack.sample_xz(-0.0, -0.0))?.to_bits(), 0);
    assert_eq!(stack.layer_count(), 0);
    assert_eq!(stack.layer_coefficients(0), None);
    assert_eq!(stack.layer_coefficients(usize::MAX), None);
    assert_eq!(
        stack.sample([0.0, f64::NAN, 0.0]),
        Err(OctaveError::Input(NoiseError::NonFiniteCoordinate))
    );
    assert_eq!(
        stack.sample([MAX_NOISE_COORDINATE + 1.0, 0.0, 0.0]),
        Err(OctaveError::Input(NoiseError::CoordinateLimit))
    );
    assert_eq!(
        stack.sample_xz(0.0, f64::INFINITY),
        Err(OctaveError::Input(NoiseError::NonFiniteCoordinate))
    );
    Ok(())
}

#[test]
fn layer_validation_checks_frequency_before_amplitude() -> Result<(), String> {
    let sampler = noise([0.0; 3])?;
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            PerlinLayer::new(sampler, invalid, f32::NAN),
            Err(OctaveError::InvalidFrequency)
        ));
    }
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(
            PerlinLayer::new(sampler, 1.0, invalid),
            Err(OctaveError::InvalidAmplitude)
        ));
    }
    Ok(())
}

#[test]
fn finite_coefficient_signs_and_zero_bits_are_retained() -> Result<(), String> {
    let negative_zero64 = f64::from_bits(0x8000_0000_0000_0000);
    let negative_zero32 = f32::from_bits(0x8000_0000);
    let supplied = [layer(negative_zero64, negative_zero32)?, layer(-2.0, -3.0)?];
    assert_eq!(
        supplied[0].coefficients().0.to_bits(),
        negative_zero64.to_bits()
    );
    assert_eq!(
        supplied[0].coefficients().1.to_bits(),
        negative_zero32.to_bits()
    );
    let stack = checked(NoiseOctaves::from_layers(&supplied))?;
    assert_eq!(
        coefficient_bits(&stack),
        vec![
            (0x8000_0000_0000_0000, 0x8000_0000),
            ((-2.0_f64).to_bits(), (-3.0_f32).to_bits())
        ]
    );
    Ok(())
}

#[test]
fn exact_capacity_and_all_explicit_half_layers_are_preserved() -> Result<(), String> {
    let supplied = [layer(1.0, 1.0)?; MAX_NOISE_LAYERS];
    let stack = checked(NoiseOctaves::from_layers(&supplied))?;
    assert_eq!(stack.layer_count(), 64);
    // Independent analytic fixture: sixty-four exact halves sum to 32.
    assert_eq!(
        checked(stack.sample([0.5, 0.0, 0.0]))?.to_bits(),
        0x4200_0000
    );
    assert_eq!(stack.layer_coefficients(64), None);
    assert!(matches!(
        NoiseOctaves::from_layers(&[supplied[0]; MAX_NOISE_LAYERS + 1]),
        Err(OctaveError::LayerLimit)
    ));
    Ok(())
}

#[test]
fn single_layer_forwards_signed_coordinates_without_normalization() -> Result<(), String> {
    let stack = checked(NoiseOctaves::from_layers(&[layer(1.0, 1.0)?]))?;
    for (point, expected) in [
        ([0.5, 0.0, 0.0], 0x3f00_0000),
        ([0.25, 0.5, 0.75], 0x3ed0_7c80),
        ([-0.25, 0.5, -0.75], 0xbf19_9f20),
    ] {
        assert_eq!(checked(stack.sample(point))?.to_bits(), expected);
    }
    Ok(())
}

#[test]
fn explicit_frequency_mix_uses_scaled_coordinates() -> Result<(), String> {
    let stack = checked(NoiseOctaves::from_layers(&[
        layer(0.5, 2.0)?,
        layer(1.0, -0.5)?,
    ]))?;
    // Identity sampler at X=.25 is exactly 309/1024; at X=.5 it is 1/2.
    assert_eq!(
        checked(stack.sample([0.5, 0.0, 0.0]))?.to_bits(),
        0x3eb5_0000
    );
    Ok(())
}

#[test]
fn independent_order_and_cancellation_witnesses() -> Result<(), String> {
    for (amplitudes, expected) in [
        ([33_554_432.0, 2.0, -33_554_432.0], 0x0000_0000),
        ([33_554_432.0, -33_554_432.0, 2.0], 0x3f80_0000),
        ([-2.0, 2.0, -0.0], 0),
    ] {
        let layers = [
            layer(1.0, amplitudes[0])?,
            layer(1.0, amplitudes[1])?,
            layer(1.0, amplitudes[2])?,
        ];
        let stack = checked(NoiseOctaves::from_layers(&layers))?;
        assert_eq!(checked(stack.sample([0.5, 0.0, 0.0]))?.to_bits(), expected);
    }
    let negative = checked(NoiseOctaves::from_layers(&[layer(1.0, -2.0)?]))?;
    assert_eq!(
        checked(negative.sample([0.5, 0.0, 0.0]))?.to_bits(),
        0xbf80_0000
    );
    Ok(())
}

#[test]
fn separate_products_preserve_the_subnormal_fma_discriminator() -> Result<(), String> {
    let stack = checked(NoiseOctaves::from_layers(&[
        layer(1.0, f32::from_bits(2))?,
        layer(1.0, f32::from_bits(1))?,
    ]))?;
    // Half of the second amplitude rounds to zero before addition. Fusing that
    // second multiply-add would instead yield two minimum subnormal units.
    assert_eq!(checked(stack.sample([0.5, 0.0, 0.0]))?.to_bits(), 1);
    Ok(())
}

#[test]
fn independent_normal_magnitude_fma_discriminator() -> Result<(), String> {
    let half = checked(PerlinLayer::new(
        noise([0.5, 0.0, 0.0])?,
        1.0,
        f32::from_bits(0xbf50_7c82),
    ))?;
    let rational = checked(PerlinLayer::new(
        noise([0.25, 0.5, 0.75])?,
        1.0,
        f32::from_bits(0x3f80_0001),
    ))?;
    let stack = checked(NoiseOctaves::from_layers(&[half, rational]))?;
    let actual = checked(stack.sample([0.0; 3]))?.to_bits();
    assert_eq!(actual, 0x0000_0000);
    assert_ne!(actual, 0xb23e_0e00); // Independently derived fused second step.
    Ok(())
}

#[test]
fn independent_planar_fixture_preserves_y_offset() -> Result<(), String> {
    let sampler = noise([0.0, 0.5, 0.0])?;
    let layers = [
        checked(PerlinLayer::new(sampler, 1.0, 2.0))?,
        checked(PerlinLayer::new(sampler, 1.0, -0.5))?,
    ];
    let stack = checked(NoiseOctaves::from_layers(&layers))?;
    assert_eq!(checked(stack.sample_xz(0.25, 0.75))?.to_bits(), 0x3f1c_5d60);
    let boundary = 16_777_216.5;
    assert_eq!(
        checked(stack.sample_xz(boundary, -33_554_432.25))?.to_bits(),
        (2.0 * checked(sampler.sample_xz(boundary, -33_554_432.25))?
            + -0.5 * checked(sampler.sample_xz(boundary, -33_554_432.25))?)
        .to_bits()
    );
    Ok(())
}

#[test]
fn independent_frequency_fixture_requires_f64_scaling() -> Result<(), String> {
    let frequency = f64::from_bits(0x3ff0_0000_0800_0000);
    let stack = checked(NoiseOctaves::from_layers(&[layer(frequency, 1.0)?]))?;
    assert_eq!(
        checked(stack.sample([16_777_216.0, 0.0, 0.0]))?.to_bits(),
        0x3f00_0000
    );
    Ok(())
}

#[test]
fn original_input_validation_precedes_all_layer_work() -> Result<(), String> {
    let stack = checked(NoiseOctaves::from_layers(&[layer(f64::MAX, 0.0)?]))?;
    let too_large = MAX_NOISE_COORDINATE + 1.0;
    assert_eq!(
        stack.sample([too_large, f64::NAN, 0.0]),
        Err(OctaveError::Input(NoiseError::CoordinateLimit))
    );
    assert_eq!(
        stack.sample([0.0, f64::NAN, too_large]),
        Err(OctaveError::Input(NoiseError::NonFiniteCoordinate))
    );
    assert_eq!(
        stack.sample_xz(too_large, f64::NAN),
        Err(OctaveError::Input(NoiseError::CoordinateLimit))
    );
    Ok(())
}

#[test]
fn zero_amplitude_keeps_scaled_domain_errors_and_indices() -> Result<(), String> {
    for amplitude in [0.0, -0.0] {
        let stack = checked(NoiseOctaves::from_layers(&[
            layer(0.0, 1.0)?,
            layer(2.0, amplitude)?,
        ]))?;
        let error = Err(OctaveError::LayerNoise {
            layer: 1,
            error: NoiseError::CoordinateLimit,
        });
        assert_eq!(stack.sample([MAX_NOISE_COORDINATE, 0.0, 0.0]), error);
        assert_eq!(stack.sample_xz(MAX_NOISE_COORDINATE, 0.0), error);
    }
    let stack = checked(NoiseOctaves::from_layers(&[
        layer(0.0, 1.0)?,
        layer(f64::MAX, 0.0)?,
    ]))?;
    assert_eq!(
        stack.sample([2.0, 0.0, 0.0]),
        Err(OctaveError::LayerNoise {
            layer: 1,
            error: NoiseError::NonFiniteCoordinate
        })
    );
    Ok(())
}

#[test]
fn empty_source_still_validates_scaling_arguments_in_order() -> Result<(), String> {
    let mut receiver = checked(NoiseOctaves::from_layers(&[layer(1.0, 1.0)?]))?;
    let empty = checked(NoiseOctaves::from_layers(&[]))?;
    assert_eq!(
        receiver.append_scaled(&empty, f64::NAN, f32::NAN),
        Err(OctaveError::InvalidFrequency)
    );
    assert_eq!(
        receiver.append_scaled(&empty, 1.0, f32::NAN),
        Err(OctaveError::InvalidAmplitude)
    );
    checked(receiver.append_scaled(&empty, -0.0, -0.0))?;
    assert_eq!(receiver.layer_count(), 1);
    Ok(())
}

#[test]
fn scaling_arguments_precede_capacity_and_capacity_precedes_products() -> Result<(), String> {
    let full = [layer(1.0, 1.0)?; 64];
    let mut receiver = checked(NoiseOctaves::from_layers(&full))?;
    let source = checked(NoiseOctaves::from_layers(&[layer(f64::MAX, f32::MAX)?]))?;
    assert_eq!(
        receiver.append_scaled(&source, f64::NAN, f32::NAN),
        Err(OctaveError::InvalidFrequency)
    );
    assert_eq!(
        receiver.append_scaled(&source, 1.0, f32::NAN),
        Err(OctaveError::InvalidAmplitude)
    );
    assert_eq!(
        receiver.append_scaled(&source, 2.0, 2.0),
        Err(OctaveError::LayerLimit)
    );
    assert_eq!(receiver.layer_count(), 64);
    Ok(())
}

#[test]
fn append_failure_in_a_later_layer_rolls_back_the_entire_append() -> Result<(), String> {
    let mut receiver = checked(NoiseOctaves::from_layers(&[layer(0.5, -0.25)?]))?;
    let before = coefficient_bits(&receiver);
    let before_sample = checked(receiver.sample([0.5, 0.0, 0.0]))?.to_bits();
    let frequency_bad = checked(NoiseOctaves::from_layers(&[
        layer(1.0, 1.0)?,
        layer(f64::MAX, f32::MAX)?,
    ]))?;
    assert_eq!(
        receiver.append_scaled(&frequency_bad, 2.0, 2.0),
        Err(OctaveError::ScaledFrequency { source_layer: 1 })
    );
    assert_eq!(receiver.layer_count(), 1);
    assert_eq!(coefficient_bits(&receiver), before);
    let amplitude_bad = checked(NoiseOctaves::from_layers(&[
        layer(1.0, 1.0)?,
        layer(1.0, f32::MAX)?,
    ]))?;
    assert_eq!(
        receiver.append_scaled(&amplitude_bad, 2.0, 2.0),
        Err(OctaveError::ScaledAmplitude { source_layer: 1 })
    );
    assert_eq!(coefficient_bits(&receiver), before);
    assert_eq!(
        checked(receiver.sample([0.5, 0.0, 0.0]))?.to_bits(),
        before_sample
    );
    Ok(())
}

#[test]
fn successful_append_keeps_source_order_and_coefficient_sign_bits() -> Result<(), String> {
    let source = checked(NoiseOctaves::from_layers(&[
        layer(-0.0, -0.0)?,
        layer(-2.0, 3.0)?,
    ]))?;
    let mut receiver = checked(NoiseOctaves::from_layers(&[layer(1.0, 1.0)?]))?;
    checked(receiver.append_scaled(&source, -2.0, -0.5))?;
    assert_eq!(
        coefficient_bits(&receiver),
        vec![
            (1.0_f64.to_bits(), 1.0_f32.to_bits()),
            (0, 0),
            (4.0_f64.to_bits(), (-1.5_f32).to_bits())
        ]
    );
    assert_eq!(
        source
            .layer_coefficients(0)
            .map(|(f, a)| (f.to_bits(), a.to_bits())),
        Some((0x8000_0000_0000_0000, 0x8000_0000))
    );
    Ok(())
}

#[test]
fn repeated_rescaling_keeps_each_underflow_boundary() -> Result<(), String> {
    let source = checked(NoiseOctaves::from_layers(&[layer(
        f64::from_bits(1),
        f32::from_bits(1),
    )?]))?;
    let mut half = checked(NoiseOctaves::from_layers(&[]))?;
    checked(half.append_scaled(&source, 0.5, 0.5))?;
    let mut repeated = checked(NoiseOctaves::from_layers(&[]))?;
    checked(repeated.append_scaled(&half, 2.0, 2.0))?;
    let mut regrouped = checked(NoiseOctaves::from_layers(&[]))?;
    checked(regrouped.append_scaled(&source, 1.0, 1.0))?;
    assert_eq!(coefficient_bits(&repeated), vec![(0, 0)]);
    assert_eq!(coefficient_bits(&regrouped), vec![(1, 1)]);
    let negative = checked(NoiseOctaves::from_layers(&[layer(
        -f64::from_bits(1),
        -f32::from_bits(1),
    )?]))?;
    let mut signed = checked(NoiseOctaves::from_layers(&[]))?;
    checked(signed.append_scaled(&negative, 0.5, 0.5))?;
    assert_eq!(
        coefficient_bits(&signed),
        vec![(0x8000_0000_0000_0000, 0x8000_0000)]
    );
    Ok(())
}

#[test]
fn independent_stored_amplitude_rounding_and_repeated_scaling() -> Result<(), String> {
    let amplitude = f32::from_bits(0x3f80_0001);
    let scale = f32::from_bits(0x3f7f_ffff);
    let rational = checked(PerlinLayer::new(noise([0.25, 0.5, 0.75])?, 1.0, amplitude))?;
    let source = checked(NoiseOctaves::from_layers(&[rational]))?;
    let mut rounded = checked(NoiseOctaves::from_layers(&[]))?;
    checked(rounded.append_scaled(&source, 1.0, scale))?;
    assert_eq!(coefficient_bits(&rounded)[0].1, 0x3f80_0000);
    assert_eq!(checked(rounded.sample([0.0; 3]))?.to_bits(), 0x3ed0_7c80);
    let half = checked(PerlinLayer::new(noise([0.5, 0.0, 0.0])?, 1.0, amplitude))?;
    let half_source = checked(NoiseOctaves::from_layers(&[half]))?;
    let mut once = checked(NoiseOctaves::from_layers(&[]))?;
    checked(once.append_scaled(&half_source, 1.0, scale))?;
    let mut twice = checked(NoiseOctaves::from_layers(&[]))?;
    checked(twice.append_scaled(&once, 1.0, scale))?;
    let mut regrouped = checked(NoiseOctaves::from_layers(&[]))?;
    checked(regrouped.append_scaled(&half_source, 1.0, scale * scale))?;
    assert_eq!(coefficient_bits(&twice)[0].1, 0x3f7f_ffff);
    assert_eq!(checked(twice.sample([0.0; 3]))?.to_bits(), 0x3eff_ffff);
    assert_eq!(coefficient_bits(&regrouped)[0].1, 0x3f80_0000);
    assert_eq!(checked(regrouped.sample([0.0; 3]))?.to_bits(), 0x3f00_0000);
    Ok(())
}

#[test]
fn contribution_overflow_is_refused_before_accumulation_overflow() -> Result<(), String> {
    // Original constrained permutation; the one worksheet independently found
    // sample bits 3f813b41 (>1) at [31/64;3]. No reference output is used.
    let fixed = [
        (0, 16),
        (1, 32),
        (16, 64),
        (17, 80),
        (32, 96),
        (33, 112),
        (64, 0),
        (65, 6),
        (96, 1),
        (97, 7),
        (80, 2),
        (81, 11),
        (112, 3),
        (113, 19),
    ];
    let mut permutation = [0_u8; 256];
    let mut assigned = [false; 256];
    let mut used = [false; 256];
    for (index, value) in fixed {
        permutation[index] = value as u8;
        assigned[index] = true;
        used[value] = true;
    }
    let mut next = 0;
    for index in 0..256 {
        if !assigned[index] {
            while used[next] {
                next += 1;
            }
            permutation[index] = next as u8;
            used[next] = true;
        }
    }
    let sampler = checked(PerlinNoise::from_parts(permutation, [0.0; 3]))?;
    assert_eq!(
        checked(sampler.sample([31.0 / 64.0; 3]))?.to_bits(),
        0x3f81_3b41
    );
    let overflow = checked(NoiseOctaves::from_layers(&[checked(PerlinLayer::new(
        sampler,
        1.0,
        f32::MAX,
    ))?]))?;
    assert_eq!(
        overflow.sample([31.0 / 64.0; 3]),
        Err(OctaveError::NonFiniteContribution { layer: 0 })
    );
    let finite_terms = [layer(1.0, f32::MAX)?; 3];
    let sum = checked(NoiseOctaves::from_layers(&finite_terms))?;
    assert_eq!(
        sum.sample([0.5, 0.0, 0.0]),
        Err(OctaveError::NonFiniteAccumulation { layer: 2 })
    );
    Ok(())
}
