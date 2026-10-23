//! Authored source-equation/delegate comparisons, not a Java numeric fixture.
use ironleaf_world::{
    compensated_sum::CompensatedSum,
    density_program::{DensityError, DensityNode, DensityProgram},
    normal_deviation::DeviationEstimate,
    normal_factor::SuppliedTargetFactor,
    overworld_climate::{
        ClimateChannel, ClimateNoise, NormalOverworldClimate, normal_overworld_noise,
        normal_overworld_program,
    },
    unadjusted_normal_construction::ConstructionCredits,
    unadjusted_normalization::UnadjustedNormalizationPlan,
    world_random_state::{
        DimensionScope, NoiseDefinition, ResourceKey, StateError, WorkCredits, WorldRandomState,
    },
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn credits(hashes: usize) -> WorkCredits {
    WorkCredits {
        resource_hashes: hashes,
        construction: ConstructionCredits {
            parent_draws: 256,
            child_draws: 65536,
            named_hashes: 256,
        },
    }
}
fn parameters(kind: ClimateNoise) -> (&'static str, i32, &'static [f64], f64, i32) {
    match kind {
        ClimateNoise::Offset => ("minecraft:offset", -3, &[1.0, 1.0, 1.0, 0.0], 0.125, 2),
        ClimateNoise::Temperature => (
            "minecraft:temperature",
            -10,
            &[1.5, 0.0, 1.0, 0.0, 0.0, 0.0],
            1.0 / 1024.0,
            2,
        ),
        ClimateNoise::Vegetation => (
            "minecraft:vegetation",
            -8,
            &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            1.0 / 256.0,
            1,
        ),
    }
}
fn key(kind: ClimateNoise) -> Result<ResourceKey, String> {
    ResourceKey::new(parameters(kind).0).map_err(show)
}
fn amplitudes(initial: f64, modifiers: &[f64]) -> Vec<f64> {
    let mut amplitude = initial;
    let mut retained = Vec::new();
    for modifier in modifiers {
        if *modifier != 0.0 {
            retained.push(amplitude * modifier);
        }
        amplitude *= 0.5;
    }
    retained
}
fn factor(amplitudes: &[f64]) -> Result<f64, String> {
    let magnitudes: Vec<_> = amplitudes.iter().map(|value| value.abs()).collect();
    let target = CompensatedSum::from_values(&magnitudes)
        .map_err(show)?
        .value();
    let deviation = DeviationEstimate::from_amplitudes(amplitudes).map_err(show)?;
    Ok(SuppliedTargetFactor::from_estimate(&deviation, target)
        .map_err(show)?
        .factor())
}
fn equation_plan(kind: ClimateNoise) -> Result<UnadjustedNormalizationPlan, String> {
    let (_, base, modifiers, _, span) = parameters(kind);
    let numerator = if modifiers.len() == 4 {
        8.0_f64
    } else {
        32.0_f64
    };
    let denominator = if modifiers.len() == 4 {
        16.0_f64 - 1.0
    } else {
        64.0_f64 - 1.0
    };
    let adjustment = numerator / denominator;
    let modern = factor(&amplitudes(adjustment, modifiers))?;
    let old = 1.0_f64 * 0.5 * 0.3333333333333333 / (0.1 * (1.0 + 1.0 / f64::from(span + 1)));
    let base_amplitude = if modern == 0.0 { 1.0 } else { old / modern };
    UnadjustedNormalizationPlan::from_bounded_parameters(
        base_amplitude * adjustment,
        base,
        modifiers.len(),
        modifiers,
    )
    .map_err(show)
}
fn oracle(seed: i64) -> Result<WorldRandomState, String> {
    let mut definitions = Vec::new();
    for kind in [
        ClimateNoise::Offset,
        ClimateNoise::Temperature,
        ClimateNoise::Vegetation,
    ] {
        definitions.push(NoiseDefinition::new(key(kind)?, equation_plan(kind)?));
    }
    WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0).map_err(show)
}
fn expected_field(
    state: &mut WorldRandomState,
    channel: ClimateChannel,
    point: [i32; 3],
    work: &mut WorkCredits,
) -> Result<f32, String> {
    let offsets = state
        .noise(key(ClimateNoise::Offset)?, work)
        .map_err(show)?;
    let sx = offsets
        .sampler
        .sample([f64::from(point[0]) * 0.25, 0.0, f64::from(point[2]) * 0.25])
        .map_err(show)?
        * 4.0_f32;
    let sz = offsets
        .sampler
        .sample([f64::from(point[2]) * 0.25, f64::from(point[0]) * 0.25, 0.0])
        .map_err(show)?
        * 4.0_f32;
    let noise = match channel {
        ClimateChannel::Temperature => ClimateNoise::Temperature,
        ClimateChannel::Vegetation => ClimateNoise::Vegetation,
    };
    state
        .noise(key(noise)?, work)
        .map_err(show)?
        .sampler
        .sample([
            f64::from(point[0]) * 0.25 + f64::from(sx),
            f64::from(point[1]) * 0.0,
            f64::from(point[2]) * 0.25 + f64::from(sz),
        ])
        .map_err(show)
}

#[test]
fn normal_overworld_definitions_and_parity_metadata_preserve_source_equation_bits()
-> Result<(), String> {
    for kind in [
        ClimateNoise::Offset,
        ClimateNoise::Temperature,
        ClimateNoise::Vegetation,
    ] {
        let actual = normal_overworld_noise(kind).map_err(show)?;
        let metadata = actual.metadata();
        let (name, base, modifiers, mut frequency, span) = parameters(kind);
        assert_eq!(metadata.key.as_bytes(), name.as_bytes());
        assert_eq!(metadata.base_octave, base);
        assert_eq!(metadata.modifiers, modifiers);
        let adjustment = if modifiers.len() == 4 {
            8.0_f64 / 15.0
        } else {
            32.0_f64 / 63.0
        };
        assert_eq!(metadata.initial_adjustment.to_bits(), adjustment.to_bits());
        let modern = factor(&amplitudes(adjustment, modifiers))?;
        let old = (1.0_f64 * 0.5 * 0.3333333333333333) / (0.1 * (1.0 + 1.0 / f64::from(span + 1)));
        assert_eq!(metadata.baseline_modern_factor.to_bits(), modern.to_bits());
        assert_eq!(metadata.parity_factor.to_bits(), old.to_bits());
        assert_eq!(
            metadata.parity_base_amplitude.to_bits(),
            (old / modern).to_bits()
        );
        let initial = (old / modern) * adjustment;
        assert_eq!(
            metadata.final_initial_amplitude.to_bits(),
            initial.to_bits()
        );
        let expected_amplitudes = amplitudes(initial, modifiers);
        let expected_factor = factor(&expected_amplitudes)?;
        assert_eq!(
            actual.plan().normalization_factor().factor().to_bits(),
            expected_factor.to_bits()
        );
        assert_ne!(expected_factor.to_bits(), old.to_bits());
        let mut amplitude = initial;
        let mut retained = 0;
        for (source_index, modifier) in modifiers.iter().copied().enumerate() {
            if modifier != 0.0 {
                let record = actual
                    .plan()
                    .amplitude_plan()
                    .record(retained)
                    .ok_or("missing retained record")?;
                assert_eq!(record.source_index(), source_index);
                assert_eq!(record.coefficients().0.to_bits(), frequency.to_bits());
                assert_eq!(
                    record.coefficients().1.to_bits(),
                    (amplitude * modifier).to_bits()
                );
                retained += 1;
            }
            amplitude *= 0.5;
            frequency *= 2.0;
        }
        assert_eq!(
            actual.plan().amplitude_plan().original_count(),
            modifiers.len()
        );
        let mut state = WorldRandomState::new(
            0,
            DimensionScope::Overworld,
            false,
            vec![actual.into_definition()],
            0,
        )
        .map_err(show)?;
        let mut work = credits(1);
        let built = state.noise(metadata.key, &mut work).map_err(show)?;
        for (index, amplitude) in expected_amplitudes.iter().enumerate() {
            let weight = (expected_factor * amplitude) as f32;
            assert_eq!(
                built
                    .sampler
                    .layer_coefficients(index * 2)
                    .ok_or("missing first layer")?
                    .1
                    .to_bits(),
                weight.to_bits()
            );
            assert_eq!(
                built
                    .sampler
                    .layer_coefficients(index * 2 + 1)
                    .ok_or("missing second layer")?
                    .1
                    .to_bits(),
                weight.to_bits()
            );
        }
    }
    Ok(())
}

#[test]
fn normal_overworld_shift_axes_match_selected_constant_multiply_delegates() -> Result<(), String> {
    for seed in [0, -42, i64::MIN] {
        let mut state = oracle(seed)?;
        let mut work = credits(3);
        let offset = key(ClimateNoise::Offset)?;
        for point in [
            [-17, -64, 15],
            [-16, 319, 16],
            [0; 3],
            [16_777_217, 1, -16_777_219],
        ] {
            let noise = state.noise(offset, &mut work).map_err(show)?;
            let expected = [
                noise
                    .sampler
                    .sample([f64::from(point[0]) * 0.25, 0.0, f64::from(point[2]) * 0.25])
                    .map_err(show)?
                    * 4.0,
                noise
                    .sampler
                    .sample([f64::from(point[2]) * 0.25, f64::from(point[0]) * 0.25, 0.0])
                    .map_err(show)?
                    * 4.0,
            ];
            for (node, value) in [
                (DensityNode::ShiftA { key: offset }, expected[0]),
                (DensityNode::ShiftB { key: offset }, expected[1]),
            ] {
                let program = DensityProgram::new(&[node], 0).map_err(show)?;
                assert_eq!(
                    program
                        .bind(&mut state, &mut work)
                        .map_err(show)?
                        .sample(point, 1)
                        .map_err(show)?
                        .value
                        .to_bits(),
                    value.to_bits()
                );
            }
        }
    }
    Ok(())
}

#[test]
fn normal_overworld_named_channels_match_explicit_seeded_subgraphs_and_ignore_y()
-> Result<(), String> {
    assert_eq!(
        ClimateChannel::Temperature.name(),
        "minecraft:overworld/temperature"
    );
    assert_eq!(
        ClimateChannel::Vegetation.name(),
        "minecraft:overworld/vegetation"
    );
    for seed in [0, -42, i64::MIN] {
        let mut expected = oracle(seed)?;
        let mut actual = NormalOverworldClimate::new(seed).map_err(show)?;
        let mut expected_work = credits(3);
        let mut actual_work = credits(3);
        for point in [
            [0; 3],
            [-17, -64, 15],
            [-16, 319, 16],
            [-1, 5, -1],
            [16, -1, -16],
            [16_777_217, 1, -16_777_219],
        ] {
            for channel in [ClimateChannel::Temperature, ClimateChannel::Vegetation] {
                let bits =
                    expected_field(&mut expected, channel, point, &mut expected_work)?.to_bits();
                let sample = actual
                    .bind(channel, &mut actual_work)
                    .map_err(show)?
                    .sample(point, 3)
                    .map_err(show)?;
                assert_eq!((sample.value.to_bits(), sample.node_visits), (bits, 3));
            }
        }
        assert_eq!(actual.cached_noise_count(), 3);
        let charged = actual_work;
        for channel in [ClimateChannel::Temperature, ClimateChannel::Vegetation] {
            let low = actual
                .bind(channel, &mut actual_work)
                .map_err(show)?
                .sample([-17, -64, 16], 3)
                .map_err(show)?
                .value
                .to_bits();
            let high = actual
                .bind(channel, &mut actual_work)
                .map_err(show)?
                .sample([-17, 319, 16], 3)
                .map_err(show)?
                .value
                .to_bits();
            assert_eq!(low, high);
        }
        assert_eq!(actual_work, charged);
    }
    Ok(())
}

#[test]
fn normal_overworld_binding_limits_preserve_partial_charges_and_sampling_is_free()
-> Result<(), String> {
    let mut actual = NormalOverworldClimate::new(0).map_err(show)?;
    let mut work = credits(0);
    let original = work;
    assert!(matches!(
        actual.bind(ClimateChannel::Temperature, &mut work),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(work, original);
    assert_eq!(actual.cached_noise_count(), 0);
    work.resource_hashes = 1;
    assert!(matches!(
        actual.bind(ClimateChannel::Temperature, &mut work),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(actual.cached_noise_count(), 1);
    assert_eq!(work.resource_hashes, 0);
    assert_eq!(
        work.construction.parent_draws,
        original.construction.parent_draws - 4
    );
    work.resource_hashes = 2;
    actual
        .bind(ClimateChannel::Vegetation, &mut work)
        .map_err(show)?
        .sample([-16, 0, -1], 3)
        .map_err(show)?;
    assert_eq!(actual.cached_noise_count(), 3);
    assert_eq!(
        work.construction.parent_draws,
        original.construction.parent_draws - 12
    );
    let charged = work;
    assert_eq!(
        actual
            .bind(ClimateChannel::Temperature, &mut work)
            .map_err(show)?
            .sample([0; 3], 2),
        Err(DensityError::NodeVisitLimit)
    );
    assert_eq!(work, charged);
    let mut empty =
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let program = normal_overworld_program(ClimateChannel::Temperature).map_err(show)?;
    assert!(
        matches!(program.bind(&mut empty, &mut work), Err(DensityError::State(StateError::MissingDefinition(found))) if found == key(ClimateNoise::Offset)?)
    );
    assert_eq!(work, charged);
    Ok(())
}
