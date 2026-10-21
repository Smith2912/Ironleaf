//! Original synthetic constructor checks. Independent hashlib label words bind
//! the existing component wiring; delegate equality is not a Java numeric oracle.

use ironleaf_world::{
    java_numeric::RandomError,
    named_octave_seed::OctaveIndex,
    normal_noise::NormalNoiseError,
    perlin_construction::{self, PerlinConstructionError},
    unadjusted_normal_construction::{
        ConstructionCredits, ConstructionError, ConstructionUsage, PerlinSide, from_plan_xoroshiro,
    },
    unadjusted_normal_sampler::{SamplerError, SuppliedPerlinPair, UnadjustedNormalSampler},
    unadjusted_normalization::UnadjustedNormalizationPlan,
    xoroshiro::Xoroshiro128PlusPlus,
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

fn plan(
    amplitude: f64,
    base: i32,
    count: usize,
    modifiers: &[f64],
) -> Result<UnadjustedNormalizationPlan, String> {
    UnadjustedNormalizationPlan::from_bounded_parameters(amplitude, base, count, modifiers)
        .map_err(show)
}

fn generous() -> ConstructionCredits {
    ConstructionCredits {
        parent_draws: 19,
        child_draws: 32768,
        named_hashes: 91,
    }
}

fn parent() -> Xoroshiro128PlusPlus {
    Xoroshiro128PlusPlus::from_state(1, 2)
}

// Selected independently generated hashlib expectations from the retained64-row
// oracle. They do not call the production name derivation in the reference path.
fn independent_words(index: i32) -> Result<[u64; 2], String> {
    match index {
        -3 => Ok([0x53d3_9c67_52da_c858, 0xbcd1_c5a8_0ab6_5b3e]),
        -1 => Ok([0xdffa_22b5_34c5_f608, 0xb9b6_7517_d366_5ca9]),
        0 => Ok([0xd507_0808_6cef_4d7c, 0x6e16_51ec_c7f4_3309]),
        _ => Err(format!("no independent words for {index}")),
    }
}

struct BoundReference {
    sampler: UnadjustedNormalSampler,
    parent_after: Xoroshiro128PlusPlus,
    per_child_draws: Vec<usize>,
}

fn bound_reference(
    plan: &UnadjustedNormalizationPlan,
    mut supplied_parent: Xoroshiro128PlusPlus,
    labels: &[(usize, i32)],
    swap_factories: bool,
) -> Result<BoundReference, String> {
    // Four direct core draws independently spell the expected factory schedule.
    let first = [supplied_parent.next_u64(), supplied_parent.next_u64()];
    let second = [supplied_parent.next_u64(), supplied_parent.next_u64()];
    let factories = if swap_factories {
        [second, first]
    } else {
        [first, second]
    };
    let mut pairs = Vec::new();
    let mut per_child_draws = Vec::new();
    for &(source_index, octave_index) in labels {
        let words = independent_words(octave_index)?;
        let mut left = Xoroshiro128PlusPlus::from_state(
            factories[0][0] ^ words[0],
            factories[0][1] ^ words[1],
        );
        let first = perlin_construction::from_xoroshiro(&mut left, 1024).map_err(show)?;
        let mut right = Xoroshiro128PlusPlus::from_state(
            factories[1][0] ^ words[0],
            factories[1][1] ^ words[1],
        );
        let second = perlin_construction::from_xoroshiro(&mut right, 1024).map_err(show)?;
        per_child_draws.extend([first.draws, second.draws]);
        pairs.push(SuppliedPerlinPair {
            source_index,
            first: first.noise,
            second: second.noise,
        });
    }
    Ok(BoundReference {
        sampler: UnadjustedNormalSampler::from_plan(plan, &pairs).map_err(show)?,
        parent_after: supplied_parent,
        per_child_draws,
    })
}

const POINTS: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [1.25, -3.5, 9.0],
    [-16.0, 64.0, -0.125],
    [33.5, -17.25, 8.75],
];

fn samples(sampler: &UnadjustedNormalSampler) -> Result<Vec<u32>, String> {
    POINTS
        .iter()
        .map(|&point| sampler.sample(point).map(f32::to_bits).map_err(show))
        .collect()
}

fn refused(
    plan: &UnadjustedNormalizationPlan,
    initial_credits: ConstructionCredits,
) -> Result<ConstructionError, String> {
    let mut owner = parent();
    let before = owner;
    let mut credits = initial_credits;
    let error = from_plan_xoroshiro(plan, &mut owner, &mut credits)
        .err()
        .ok_or_else(|| "unexpected constructor acceptance".to_owned())?;
    assert_eq!(owner, before);
    assert_eq!(credits, initial_credits);
    // Compare the next word as well as the complete two-word state.
    let mut expected = before;
    assert_eq!(owner.next_u64(), expected.next_u64());
    Ok(error)
}

#[test]
fn empty_plan_consumes_four_parent_words_and_no_other_credit() -> Result<(), String> {
    let plan = plan(1.0, 0, 0, &[])?;
    assert_eq!(
        refused(
            &plan,
            ConstructionCredits {
                parent_draws: 3,
                child_draws: 0,
                named_hashes: 0,
            }
        )?,
        ConstructionError::ParentDrawLimit {
            required: 4,
            available: 3
        }
    );
    let mut owner = parent();
    let mut expected = owner;
    for _ in 0..4 {
        expected.next_u64();
    }
    let mut credits = ConstructionCredits {
        parent_draws: 4,
        child_draws: 0,
        named_hashes: 0,
    };
    let built = from_plan_xoroshiro(&plan, &mut owner, &mut credits).map_err(show)?;
    assert_eq!(owner, expected);
    assert_eq!(
        credits,
        ConstructionCredits {
            parent_draws: 0,
            child_draws: 0,
            named_hashes: 0
        }
    );
    assert_eq!(
        built.consumed,
        ConstructionUsage {
            parent_draws: 4,
            child_draws: 0,
            named_hashes: 0
        }
    );
    assert_eq!(built.sampler.layer_count(), 0);
    assert_eq!(
        built
            .sampler
            .sample([1.0, 2.0, 3.0])
            .map_err(show)?
            .to_bits(),
        0
    );
    Ok(())
}

#[test]
fn all_omitted_original_slots_still_take_the_two_factories() -> Result<(), String> {
    let plan = plan(1.0, -3, 3, &[0.0, -0.0, 0.0])?;
    let mut owner = parent();
    let mut expected = owner;
    for _ in 0..4 {
        expected.next_u64();
    }
    let mut credits = generous();
    let initial = credits;
    let built = from_plan_xoroshiro(&plan, &mut owner, &mut credits).map_err(show)?;
    assert_eq!(owner, expected);
    assert_eq!(built.sampler.plan().amplitude_plan().original_count(), 3);
    assert_eq!(built.sampler.octave_count(), 0);
    assert_eq!(credits.parent_draws, initial.parent_draws - 4);
    assert_eq!(credits.child_draws, initial.child_draws);
    assert_eq!(credits.named_hashes, initial.named_hashes);
    Ok(())
}

#[test]
fn sparse_records_bind_original_slot_tags_and_octave_labels_independently() -> Result<(), String> {
    let plan = plan(1.0, -3, 4, &[1.0, 0.0, -1.0, 0.5])?;
    let reference = bound_reference(&plan, parent(), &[(0, -3), (2, -1), (3, 0)], false)?;
    let expected_samples = samples(&reference.sampler)?;
    assert!(expected_samples.iter().any(|&bits| bits & 0x7fff_ffff != 0));
    let child_words: usize = reference.per_child_draws.iter().sum();
    let mut owner = parent();
    let mut credits = generous();
    let initial = credits;
    let built = from_plan_xoroshiro(&plan, &mut owner, &mut credits).map_err(show)?;
    assert_eq!(owner, reference.parent_after);
    assert_eq!(samples(&built.sampler)?, expected_samples);
    assert_eq!(
        built.consumed,
        ConstructionUsage {
            parent_draws: 4,
            child_draws: child_words,
            named_hashes: 6
        }
    );
    assert_eq!(credits.parent_draws, initial.parent_draws - 4);
    assert_eq!(credits.child_draws, initial.child_draws - child_words);
    assert_eq!(credits.named_hashes, initial.named_hashes - 6);
    assert_eq!(built.sampler.layer_count(), 6);
    for layer in 0..6 {
        assert_eq!(
            built.sampler.layer_coefficients(layer),
            reference.sampler.layer_coefficients(layer)
        );
    }
    Ok(())
}

#[test]
fn whole_name_budget_precedes_parent_budget_and_child_construction() -> Result<(), String> {
    let plan = plan(1.0, 0, 1, &[])?;
    assert_eq!(
        refused(
            &plan,
            ConstructionCredits {
                parent_draws: 0,
                child_draws: 0,
                named_hashes: 1
            }
        )?,
        ConstructionError::NamedHashLimit {
            required: 2,
            available: 1
        }
    );
    assert_eq!(
        refused(
            &plan,
            ConstructionCredits {
                parent_draws: 3,
                child_draws: 0,
                named_hashes: 2
            }
        )?,
        ConstructionError::ParentDrawLimit {
            required: 4,
            available: 3
        }
    );
    assert_eq!(
        refused(
            &plan,
            ConstructionCredits {
                parent_draws: 4,
                child_draws: 0,
                named_hashes: 2
            }
        )?,
        ConstructionError::Perlin {
            retained_index: 0,
            side: PerlinSide::First,
            source: PerlinConstructionError::Random(RandomError::DrawLimit)
        }
    );
    Ok(())
}

#[test]
fn exact_child_and_name_credits_succeed_without_borrowing_other_budgets() -> Result<(), String> {
    let plan = plan(1.0, 0, 1, &[])?;
    let reference = bound_reference(&plan, parent(), &[(0, 0)], false)?;
    let child_words = reference.per_child_draws.iter().sum();
    let mut credits = ConstructionCredits {
        parent_draws: 4,
        child_draws: child_words,
        named_hashes: 2,
    };
    let mut owner = parent();
    let built = from_plan_xoroshiro(&plan, &mut owner, &mut credits).map_err(show)?;
    assert_eq!(
        credits,
        ConstructionCredits {
            parent_draws: 0,
            child_draws: 0,
            named_hashes: 0
        }
    );
    assert_eq!(
        built.consumed,
        ConstructionUsage {
            parent_draws: 4,
            child_draws: child_words,
            named_hashes: 2
        }
    );
    assert_eq!(samples(&built.sampler)?, samples(&reference.sampler)?);
    assert_eq!(owner, reference.parent_after);
    Ok(())
}

#[test]
fn maximum_surplus_counters_are_debited_independently_without_overflow() -> Result<(), String> {
    let plan = plan(1.0, 0, 1, &[])?;
    let mut owner = parent();
    let mut credits = ConstructionCredits {
        parent_draws: usize::MAX,
        child_draws: usize::MAX,
        named_hashes: usize::MAX,
    };
    let built = from_plan_xoroshiro(&plan, &mut owner, &mut credits).map_err(show)?;
    assert_eq!(credits.parent_draws, usize::MAX - 4);
    assert_eq!(credits.child_draws, usize::MAX - built.consumed.child_draws);
    assert_eq!(credits.named_hashes, usize::MAX - 2);
    assert_eq!(built.consumed.parent_draws, 4);
    assert_eq!(built.consumed.named_hashes, 2);
    Ok(())
}

#[test]
fn partial_and_last_child_failures_roll_back_every_caller_field() -> Result<(), String> {
    let plan = plan(1.0, 0, 1, &[])?;
    let reference = bound_reference(&plan, parent(), &[(0, 0)], false)?;
    let first = reference.per_child_draws[0];
    let total: usize = reference.per_child_draws.iter().sum();
    for available in [0, 1, 2, 3, 258, first - 1, first, total - 1] {
        let expected_side = if available < first {
            PerlinSide::First
        } else {
            PerlinSide::Second
        };
        let error = refused(
            &plan,
            ConstructionCredits {
                parent_draws: usize::MAX,
                child_draws: available,
                named_hashes: usize::MAX,
            },
        )?;
        assert_eq!(
            error,
            ConstructionError::Perlin {
                retained_index: 0,
                side: expected_side,
                source: PerlinConstructionError::Random(RandomError::DrawLimit)
            }
        );
    }
    Ok(())
}

#[test]
fn retained_zero_negative_zero_and_underflow_amplitudes_still_construct_pairs() -> Result<(), String>
{
    for amplitude in [0.0, -0.0, f64::from_bits(1)] {
        let plan = plan(amplitude, -1, 2, &[])?;
        let mut owner = parent();
        let mut credits = generous();
        let built = from_plan_xoroshiro(&plan, &mut owner, &mut credits).map_err(show)?;
        assert_eq!(built.sampler.octave_count(), 2);
        assert_eq!(built.sampler.layer_count(), 4);
        assert_eq!(built.consumed.named_hashes, 4);
        assert!(built.consumed.child_draws >= 4 * 259);
        assert_eq!(built.consumed.parent_draws, 4);
    }
    Ok(())
}

#[test]
fn late_sampler_failure_preserves_parent_credits_and_prior_sampler() -> Result<(), String> {
    let ordinary = plan(1.0, 0, 1, &[])?;
    let mut owner = parent();
    let mut credits = generous();
    let previous = from_plan_xoroshiro(&ordinary, &mut owner, &mut credits).map_err(show)?;
    let before_samples = samples(&previous.sampler)?;
    let before_owner = owner;
    let before_credits = credits;
    let oversized_weight = plan(1.0e40, 0, 1, &[])?;
    let error = from_plan_xoroshiro(&oversized_weight, &mut owner, &mut credits)
        .err()
        .ok_or_else(|| "late nonfinite float weight accepted".to_owned())?;
    assert_eq!(
        error,
        ConstructionError::Sampler(SamplerError::Noise(NormalNoiseError::NonFiniteWeightCast {
            octave: 0
        }))
    );
    assert_eq!(owner, before_owner);
    assert_eq!(credits, before_credits);
    assert_eq!(samples(&previous.sampler)?, before_samples);
    Ok(())
}

#[test]
fn first_and_second_factories_and_wrong_shared_parent_are_distinguishable() -> Result<(), String> {
    let plan = plan(1.0, 0, 1, &[])?;
    let correct = bound_reference(&plan, parent(), &[(0, 0)], false)?;
    let swapped = bound_reference(&plan, parent(), &[(0, 0)], true)?;
    let mut shared = correct.parent_after;
    let first = perlin_construction::from_xoroshiro(&mut shared, 1024).map_err(show)?;
    let second = perlin_construction::from_xoroshiro(&mut shared, 1024).map_err(show)?;
    let wrong = UnadjustedNormalSampler::from_plan(
        &plan,
        &[SuppliedPerlinPair {
            source_index: 0,
            first: first.noise,
            second: second.noise,
        }],
    )
    .map_err(show)?;
    let mut owner = parent();
    let mut credits = generous();
    let built = from_plan_xoroshiro(&plan, &mut owner, &mut credits).map_err(show)?;
    let actual = samples(&built.sampler)?;
    assert_eq!(actual, samples(&correct.sampler)?);
    assert_ne!(actual, samples(&swapped.sampler)?);
    assert_ne!(actual, samples(&wrong)?);
    assert_ne!(owner, shared);
    Ok(())
}

#[test]
fn maximum_records_use_sixty_four_named_requests_and_only_four_parent_words() -> Result<(), String>
{
    let plan = plan(1.0, 0, 32, &[])?;
    let mut owner = parent();
    let mut expected = owner;
    for _ in 0..4 {
        expected.next_u64();
    }
    let mut credits = ConstructionCredits {
        parent_draws: 4,
        child_draws: 32768,
        named_hashes: 64,
    };
    let built = from_plan_xoroshiro(&plan, &mut owner, &mut credits).map_err(show)?;
    assert_eq!(built.sampler.octave_count(), 32);
    assert_eq!(built.sampler.layer_count(), 64);
    assert_eq!(built.consumed.named_hashes, 64);
    assert!(built.consumed.child_draws >= 64 * 259);
    assert_eq!(credits.named_hashes, 0);
    assert_eq!(credits.parent_draws, 0);
    assert_eq!(owner, expected);
    Ok(())
}

#[test]
fn every_publicly_constructible_plan_index_is_in_the_frozen_label_domain() -> Result<(), String> {
    for base in -32..=0 {
        for count in 0..=32 {
            let plan = plan(1.0, base, count, &[])?;
            for retained in 0..count {
                let record = plan
                    .amplitude_plan()
                    .record(retained)
                    .ok_or_else(|| "missing valid record".to_owned())?;
                assert_eq!(record.source_index(), retained);
                assert_eq!(
                    OctaveIndex::new(record.octave_index())
                        .map_err(show)?
                        .value(),
                    base + retained as i32
                );
            }
        }
    }
    Ok(())
}
