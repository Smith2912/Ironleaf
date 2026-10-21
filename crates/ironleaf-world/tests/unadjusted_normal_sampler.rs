//! Original explicit-state fixtures; equality to the existing delegated sampler
//! tests wiring only, not an independent numeric oracle or native equivalence.
use ironleaf_world::noise_octaves::OctaveError;
use ironleaf_world::normal_noise::{NormalNoiseError, NormalOctave, SuppliedNormalNoise};
use ironleaf_world::perlin_noise::{MAX_NOISE_COORDINATE, NoiseError, PerlinNoise};
use ironleaf_world::unadjusted_normal_sampler::{
    SamplerError, SuppliedPerlinPair, UnadjustedNormalSampler as Sampler,
};
use ironleaf_world::unadjusted_normalization::UnadjustedNormalizationPlan as Plan;
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn noise(offsets: [f64; 3]) -> Result<PerlinNoise, String> {
    PerlinNoise::from_parts(std::array::from_fn(|i| i as u8), offsets).map_err(show)
}
fn pair(index: usize) -> Result<SuppliedPerlinPair, String> {
    Ok(SuppliedPerlinPair {
        source_index: index,
        first: noise([0.5, 0.0, 0.0])?,
        second: noise([0.0, 0.25, 0.75])?,
    })
}
fn plan(a: f64, base: i32, n: usize, mods: &[f64]) -> Result<Plan, String> {
    Plan::from_bounded_parameters(a, base, n, mods).map_err(show)
}
fn build(p: &Plan, s: &[SuppliedPerlinPair]) -> Result<Sampler, String> {
    Sampler::from_plan(p, s).map_err(show)
}

#[test]
fn empty_plan_has_no_states_and_still_admits_original_coordinates() -> Result<(), String> {
    let p = plan(1.0, 0, 0, &[])?;
    let s = build(&p, &[])?;
    assert_eq!((s.octave_count(), s.layer_count()), (0, 0));
    assert_eq!(s.layer_coefficients(0), None);
    assert_eq!(s.sample([0.0; 3]).map_err(show)?.to_bits(), 0);
    assert_eq!(s.sample_xz(0.0, 0.0).map_err(show)?.to_bits(), 0);
    assert_eq!(
        s.sample([f64::NAN, 0.0, 0.0]),
        Err(NormalNoiseError::Stack(OctaveError::Input(
            NoiseError::NonFiniteCoordinate
        )))
    );
    Ok(())
}

#[test]
fn state_cap_precedes_count_mismatch() -> Result<(), String> {
    let p = plan(1.0, 0, 0, &[])?;
    assert_eq!(
        Sampler::from_plan(&p, &[pair(usize::MAX)?; 33]).err(),
        Some(SamplerError::StateLimit)
    );
    Ok(())
}

#[test]
fn retained_count_refuses_missing_and_extra_pairs() -> Result<(), String> {
    let p = plan(1.0, 0, 2, &[])?;
    for states in [vec![], vec![pair(99)?], vec![pair(99)?; 3]] {
        assert_eq!(
            Sampler::from_plan(&p, &states).err(),
            Some(SamplerError::StateCount {
                expected: 2,
                actual: states.len()
            })
        );
    }
    Ok(())
}

#[test]
fn omitted_original_slots_require_only_the_retained_source_tags() -> Result<(), String> {
    let p = plan(1.0, -3, 4, &[1.0, 0.0, 8.0, 24.0])?;
    let s = build(&p, &[pair(0)?, pair(2)?, pair(3)?])?;
    assert_eq!((s.octave_count(), s.layer_count()), (3, 6));
    assert_eq!(s.plan().amplitude_plan().original_count(), 4);
    assert_eq!(s.plan().target_sum().value(), 6.0);
    Ok(())
}

#[test]
fn original_source_tag_is_not_retained_position_or_octave_index() -> Result<(), String> {
    let p = plan(1.0, -3, 3, &[0.0, 0.0, 1.0])?;
    assert_eq!(
        Sampler::from_plan(&p, &[pair(0)?]).err(),
        Some(SamplerError::StateOrder {
            retained_index: 0,
            expected_source_index: 2,
            actual_source_index: 0
        })
    );
    assert!(Sampler::from_plan(&p, &[pair(2)?]).is_ok());
    Ok(())
}

#[test]
fn reordered_duplicate_and_foreign_tags_are_refused() -> Result<(), String> {
    let p = plan(1.0, -2, 3, &[1.0, 0.0, 1.0])?;
    for tags in [[2, 0], [0, 0], [0, usize::MAX]] {
        let states = [pair(tags[0])?, pair(tags[1])?];
        let (i, expected) = if tags[0] != 0 { (0, 0) } else { (1, 2) };
        assert_eq!(
            Sampler::from_plan(&p, &states).err(),
            Some(SamplerError::StateOrder {
                retained_index: i,
                expected_source_index: expected,
                actual_source_index: tags[i]
            })
        );
    }
    Ok(())
}

#[test]
fn full_order_admission_precedes_delegated_weight_cast_failure() -> Result<(), String> {
    let p = plan(1.0e100, 0, 2, &[])?;
    assert_eq!(
        Sampler::from_plan(&p, &[pair(0)?, pair(99)?]).err(),
        Some(SamplerError::StateOrder {
            retained_index: 1,
            expected_source_index: 1,
            actual_source_index: 99
        })
    );
    Ok(())
}

#[test]
fn delegated_weight_cast_error_keeps_its_original_octave_index() -> Result<(), String> {
    let p = plan(1.0e100, 0, 1, &[])?;
    assert_eq!(
        Sampler::from_plan(&p, &[pair(0)?]).err(),
        Some(SamplerError::Noise(NormalNoiseError::NonFiniteWeightCast {
            octave: 0
        }))
    );
    Ok(())
}

#[test]
fn original_unit_factor_and_literal_origin_fixture_are_preserved() -> Result<(), String> {
    let p = plan(-1.0, 0, 1, &[])?;
    let zero = noise([0.0; 3])?;
    let s = build(
        &p,
        &[SuppliedPerlinPair {
            source_index: 0,
            first: zero,
            second: zero,
        }],
    )?;
    assert_eq!(
        s.plan().normalization_factor().factor().to_bits(),
        0x3feb_e96e_b0ed_53af
    );
    assert_eq!(s.sample([0.0; 3]).map_err(show)?.to_bits(), 0);
    assert_eq!(s.sample_xz(0.0, 0.0).map_err(show)?.to_bits(), 0);
    Ok(())
}

#[test]
fn explicit_sparse_pair_fixture_matches_unchanged_delegate() -> Result<(), String> {
    let p = plan(1.0, -3, 3, &[1.0, 0.0, 8.0])?;
    let states = [
        pair(0)?,
        SuppliedPerlinPair {
            source_index: 2,
            first: noise([0.25, 0.5, 0.75])?,
            second: noise([1.5, 0.0, 0.0])?,
        },
    ];
    let s = build(&p, &states)?;
    let expected = SuppliedNormalNoise::from_octaves(
        p.normalization_factor().factor(),
        &[
            NormalOctave::new(states[0].first, states[0].second, 0.125, 1.0).map_err(show)?,
            NormalOctave::new(states[1].first, states[1].second, 0.5, 2.0).map_err(show)?,
        ],
    )
    .map_err(show)?;
    for point in [[0.0, 0.0, 0.0], [0.25, -0.5, 0.75], [-17.25, 3.5, 8.75]] {
        assert_eq!(
            s.sample(point).map_err(show)?.to_bits(),
            expected.sample(point).map_err(show)?.to_bits()
        );
        assert_eq!(
            s.sample_xz(point[0], point[2]).map_err(show)?.to_bits(),
            expected
                .sample_xz(point[0], point[2])
                .map_err(show)?
                .to_bits()
        );
    }
    for i in 0..4 {
        let a = s.layer_coefficients(i).ok_or("missing actual layer")?;
        let b = expected
            .layer_coefficients(i)
            .ok_or("missing delegate layer")?;
        assert_eq!(
            (a.0.to_bits(), a.1.to_bits()),
            (b.0.to_bits(), b.1.to_bits())
        );
    }
    Ok(())
}

#[test]
fn first_and_second_fields_are_used_in_written_order() -> Result<(), String> {
    let p = plan(1.0, 0, 1, &[])?;
    let a = pair(0)?;
    let b = SuppliedPerlinPair {
        first: a.second,
        second: a.first,
        ..a
    };
    let first = build(&p, &[a])?;
    let swapped = build(&p, &[b])?;
    let point = [0.25, 0.5, 0.75];
    let expected = SuppliedNormalNoise::from_octaves(
        p.normalization_factor().factor(),
        &[NormalOctave::new(a.first, a.second, 1.0, 1.0).map_err(show)?],
    )
    .map_err(show)?;
    assert_eq!(
        first.sample(point).map_err(show)?.to_bits(),
        expected.sample(point).map_err(show)?.to_bits()
    );
    assert_ne!(
        first.sample(point).map_err(show)?.to_bits(),
        swapped.sample(point).map_err(show)?.to_bits()
    );
    Ok(())
}

#[test]
fn all32_pairs_produce64_layers_with_bounded_getters() -> Result<(), String> {
    let p = plan(1.0, 0, 32, &[])?;
    let states: Vec<_> = (0..32).map(pair).collect::<Result<_, _>>()?;
    let s = build(&p, &states)?;
    assert_eq!((s.octave_count(), s.layer_count()), (32, 64));
    assert_eq!(
        s.layer_coefficients(62).ok_or("missing final first")?.0,
        2147483648.0
    );
    assert_eq!(s.layer_coefficients(64), None);
    assert_eq!(s.layer_coefficients(usize::MAX), None);
    Ok(())
}

#[test]
fn signed_zero_and_underflow_records_are_not_dropped() -> Result<(), String> {
    for amplitude in [-0.0, f64::from_bits(0x8000_0000_0000_0001)] {
        let p = plan(amplitude, -32, 2, &[])?;
        let s = build(&p, &[pair(0)?, pair(1)?])?;
        assert_eq!((s.octave_count(), s.layer_count()), (2, 4));
        assert_eq!(s.plan().amplitude_plan().record_count(), 2);
        assert_eq!(s.sample([0.0; 3]).map_err(show)?.to_bits(), 0);
    }
    Ok(())
}

#[test]
fn zero_weight_layers_still_report_scaled_coordinate_errors() -> Result<(), String> {
    let p = plan(0.0, 0, 1, &[])?;
    let s = build(&p, &[pair(0)?])?;
    let expected = Err(NormalNoiseError::Stack(OctaveError::LayerNoise {
        layer: 1,
        error: NoiseError::CoordinateLimit,
    }));
    assert_eq!(s.sample([MAX_NOISE_COORDINATE, 0.0, 0.0]), expected);
    assert_eq!(s.sample_xz(MAX_NOISE_COORDINATE, 0.0), expected);
    Ok(())
}

#[test]
fn construction_success_and_refusal_preserve_input_parts_and_prior_sampler() -> Result<(), String> {
    let p = plan(1.0, 0, 1, &[])?;
    let mut supplied = pair(0)?;
    let first_before = supplied.first.parts();
    let second_before = supplied.second.parts();
    let original_factor = p.normalization_factor().factor().to_bits();
    let s = build(&p, &[supplied])?;
    let before = s.sample([0.25, 0.5, 0.75]).map_err(show)?.to_bits();
    supplied.source_index = 99;
    assert!(Sampler::from_plan(&p, &[supplied]).is_err());
    assert_eq!(supplied.first.parts(), first_before);
    assert_eq!(supplied.second.parts(), second_before);
    assert_eq!(p.normalization_factor().factor().to_bits(), original_factor);
    assert_eq!(s.sample([0.25, 0.5, 0.75]).map_err(show)?.to_bits(), before);
    assert_eq!(
        s.plan().normalization_factor().factor().to_bits(),
        original_factor
    );
    Ok(())
}

#[test]
fn all_omitted_modifiers_need_no_pairs_but_preserve_original_count() -> Result<(), String> {
    let p = plan(1.0, 0, 32, &[0.0; 32])?;
    let s = build(&p, &[])?;
    assert_eq!(s.plan().amplitude_plan().original_count(), 32);
    assert_eq!(s.layer_count(), 0);
    assert_eq!(s.sample([0.0; 3]).map_err(show)?.to_bits(), 0);
    assert_eq!(
        Sampler::from_plan(&p, &[pair(0)?]).err(),
        Some(SamplerError::StateCount {
            expected: 0,
            actual: 1
        })
    );
    Ok(())
}
