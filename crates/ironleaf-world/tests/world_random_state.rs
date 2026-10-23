//! Original composition/cache regressions. Delegate equality is not a Java oracle.
//! Existing numeric goldens and MD5 vectors are preserved in their original suites.

use ironleaf_world::{
    positional_random::PositionalXoroshiro,
    unadjusted_normal_construction::{ConstructionCredits, from_plan_xoroshiro},
    unadjusted_normalization::UnadjustedNormalizationPlan,
    world_random_state::{
        DimensionScope, KeyError, NoiseDefinition, ResourceKey, StateError, WorkCredits,
        WorldRandomState,
    },
    xoroshiro::Xoroshiro128PlusPlus,
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

fn key(name: &str) -> Result<ResourceKey, String> {
    ResourceKey::new(name).map_err(show)
}

fn definition(name: &str) -> Result<NoiseDefinition, String> {
    let plan = UnadjustedNormalizationPlan::from_bounded_parameters(1.0, -3, 3, &[1.0, 0.0, 0.5])
        .map_err(show)?;
    Ok(NoiseDefinition::new(key(name)?, plan))
}

fn state(seed: i64) -> Result<WorldRandomState, String> {
    WorldRandomState::new(
        seed,
        DimensionScope::Overworld,
        false,
        vec![
            definition("minecraft:temperature")?,
            definition("minecraft:offset")?,
        ],
        2,
    )
    .map_err(show)
}

fn credits() -> WorkCredits {
    WorkCredits {
        resource_hashes: 20,
        construction: ConstructionCredits {
            parent_draws: 100,
            child_draws: 32768,
            named_hashes: 100,
        },
    }
}

fn zero() -> WorkCredits {
    WorkCredits {
        resource_hashes: 0,
        construction: ConstructionCredits {
            parent_draws: 0,
            child_draws: 0,
            named_hashes: 0,
        },
    }
}

fn sample(
    state: &mut WorldRandomState,
    key: ResourceKey,
    credits: &mut WorkCredits,
) -> Result<[u32; 3], String> {
    let built = state.noise(key, credits).map_err(show)?;
    let mut result = [0; 3];
    for (slot, point) in [
        [0.0, 0.0, 0.0],
        [-16.25, 63.5, 15.75],
        [16.0, -64.0, -0.125],
    ]
    .into_iter()
    .enumerate()
    {
        result[slot] = built.sampler.sample(point).map_err(show)?.to_bits();
    }
    Ok(result)
}

#[test]
fn literal_keys_reject_defaults_unicode_aliases_and_oversized_inputs() -> Result<(), String> {
    for name in ["minecraft:temperature", "a:b", "other:some/path-_.012"] {
        assert_eq!(key(name)?.as_bytes(), name.as_bytes());
    }
    assert_eq!(
        ResourceKey::new("temperature"),
        Err(KeyError::MissingNamespace)
    );
    assert_eq!(ResourceKey::new(":a"), Err(KeyError::EmptyPart));
    assert_eq!(ResourceKey::new("a:"), Err(KeyError::EmptyPart));
    assert!(matches!(
        ResourceKey::new("a:é"),
        Err(KeyError::NonAscii { .. })
    ));
    for name in ["Minecraft:a", "a:B", "a:b:c", "a/:b", "a:has space"] {
        assert!(matches!(
            ResourceKey::new(name),
            Err(KeyError::Character { .. })
        ));
    }
    let maximum = format!("a:{}", "b".repeat(53));
    assert_eq!(key(&maximum)?.as_bytes().len(), 55);
    assert_ne!(
        key(&maximum)?.seed_words(),
        key(&maximum[..54])?.seed_words()
    );
    assert_eq!(
        ResourceKey::new(&(maximum + "b")),
        Err(KeyError::Length { bytes: 56 })
    );
    assert_ne!(
        key("minecraft:a")?.seed_words(),
        key("other:a")?.seed_words()
    );
    Ok(())
}

#[test]
fn signed_world_seeds_use_existing_seed_goldens_then_two_ordered_words() -> Result<(), String> {
    for (seed, first) in [
        (0, 3_038_984_756_725_240_190_u64),
        (1, 17_413_076_366_490_032_638),
        (-1, 9_770_238_195_294_209_491),
        (i64::MIN, 5_559_461_712_809_880_615),
        (i64::MAX, 14_108_851_428_931_029_453),
    ] {
        let state = state(seed)?;
        let mut reference = Xoroshiro128PlusPlus::from_seed(seed);
        let expected = [reference.next_u64(), reference.next_u64()];
        assert_eq!(expected[0], first);
        assert_eq!(state.world_factory().state(), expected);
        assert_eq!(state.seed(), seed);
        assert_eq!(state.cached_noise_count(), 0);
        assert_eq!(state.cached_factory_count(), 0);
    }
    Ok(())
}

#[test]
fn unsupported_dimensions_legacy_and_exception_definitions_refuse() -> Result<(), String> {
    for dimension in [DimensionScope::Nether, DimensionScope::End] {
        assert!(
            matches!(WorldRandomState::new(0, dimension, false, vec![], 0),
            Err(StateError::UnsupportedDimension(actual)) if actual == dimension)
        );
    }
    assert!(matches!(
        WorldRandomState::new(0, DimensionScope::Overworld, true, vec![], 0),
        Err(StateError::UnsupportedLegacyRandom)
    ));
    for name in [
        "minecraft:nether/temperature",
        "minecraft:nether/vegetation",
    ] {
        assert!(
            matches!(WorldRandomState::new(0, DimensionScope::Overworld, false,
            vec![definition(name)?], 0), Err(StateError::LegacyNoiseException(actual)) if actual == key(name)?)
        );
    }
    Ok(())
}

#[test]
fn duplicate_and_oversized_definitions_and_factory_capacity_refuse() -> Result<(), String> {
    assert!(matches!(
        WorldRandomState::new(
            0,
            DimensionScope::Overworld,
            false,
            vec![definition("a:b")?, definition("a:b")?],
            0
        ),
        Err(StateError::DuplicateDefinition(_))
    ));
    let mut definitions = Vec::new();
    for index in 0..33 {
        definitions.push(definition(&format!("a:n{index}"))?);
    }
    assert!(matches!(
        WorldRandomState::new(0, DimensionScope::Overworld, false, definitions, 0),
        Err(StateError::DefinitionLimit)
    ));
    assert!(matches!(
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 33),
        Err(StateError::FactoryLimit)
    ));
    Ok(())
}

#[test]
fn resource_child_feeds_normal_constructor_without_an_extra_positional_fork() -> Result<(), String>
{
    let mut state = state(0)?;
    let key = key("minecraft:temperature")?;
    let [low, high] = state.world_factory().state();
    let [name_low, name_high] = key.seed_words();
    let mut child = Xoroshiro128PlusPlus::from_state(low ^ name_low, high ^ name_high);
    let plan = UnadjustedNormalizationPlan::from_bounded_parameters(1.0, -3, 3, &[1.0, 0.0, 0.5])
        .map_err(show)?;
    let mut work = credits();
    let mut reference_credits = work.construction;
    let reference = from_plan_xoroshiro(&plan, &mut child, &mut reference_credits).map_err(show)?;
    let factory_before = state.world_factory();
    let built = state.noise(key, &mut work).map_err(show)?;
    assert_eq!(built.consumed, reference.consumed);
    for point in [[0.0, 0.0, 0.0], [-16.25, -64.0, 15.75]] {
        assert_eq!(
            built.sampler.sample(point).map_err(show)?.to_bits(),
            reference.sampler.sample(point).map_err(show)?.to_bits()
        );
    }
    assert_eq!(work.construction, reference_credits);
    assert_eq!(work.resource_hashes, 19);
    assert_eq!(state.world_factory(), factory_before);
    Ok(())
}

#[test]
fn cached_noise_returns_same_owner_with_zero_credits() -> Result<(), String> {
    let mut state = state(1)?;
    let name = key("minecraft:temperature")?;
    let mut work = credits();
    let first = state.noise(name, &mut work).map_err(show)? as *const _;
    let mut empty = zero();
    let second = state.noise(name, &mut empty).map_err(show)? as *const _;
    assert_eq!(first, second);
    assert_eq!(empty, zero());
    assert_eq!(state.cached_noise_count(), 1);
    Ok(())
}

#[test]
fn noise_insertion_order_does_not_advance_shared_world_random_state() -> Result<(), String> {
    let mut forward = state(-1)?;
    let mut reverse = state(-1)?;
    let mut left = credits();
    let mut right = credits();
    let a = key("minecraft:temperature")?;
    let b = key("minecraft:offset")?;
    let a_forward = sample(&mut forward, a, &mut left)?;
    let b_forward = sample(&mut forward, b, &mut left)?;
    let b_reverse = sample(&mut reverse, b, &mut right)?;
    let a_reverse = sample(&mut reverse, a, &mut right)?;
    assert_eq!(a_forward, a_reverse);
    assert_eq!(b_forward, b_reverse);
    assert_eq!(left, right);
    assert_eq!(forward.world_factory(), reverse.world_factory());
    Ok(())
}

#[test]
fn named_factory_forks_named_child_and_cache_hits_cost_nothing() -> Result<(), String> {
    let mut state = state(i64::MIN)?;
    let name = key("minecraft:surface")?;
    let [low, high] = state.world_factory().state();
    let [name_low, name_high] = name.seed_words();
    let mut child = Xoroshiro128PlusPlus::from_state(low ^ name_low, high ^ name_high);
    let expected = PositionalXoroshiro::from_state(child.next_u64(), child.next_u64());
    let mut work = credits();
    assert_eq!(
        state.named_factory(name, &mut work).map_err(show)?,
        expected
    );
    assert_eq!(work.resource_hashes, 19);
    assert_eq!(work.construction.parent_draws, 98);
    assert_eq!(work.construction.child_draws, 32768);
    assert_eq!(work.construction.named_hashes, 100);
    let mut empty = zero();
    assert_eq!(
        state.named_factory(name, &mut empty).map_err(show)?,
        expected
    );
    assert_eq!(empty, zero());
    Ok(())
}

#[test]
fn same_identifier_has_distinct_noise_and_positional_cache_owners() -> Result<(), String> {
    let mut state = state(0)?;
    let name = key("minecraft:temperature")?;
    let mut work = credits();
    state.noise(name, &mut work).map_err(show)?;
    state.named_factory(name, &mut work).map_err(show)?;
    assert_eq!(work.resource_hashes, 18);
    assert_eq!(work.construction.parent_draws, 94);
    assert_eq!(state.cached_noise_count(), 1);
    assert_eq!(state.cached_factory_count(), 1);
    Ok(())
}

#[test]
fn late_normal_failure_preserves_credits_caches_and_world_factory() -> Result<(), String> {
    let mut state = state(1)?;
    let name = key("minecraft:temperature")?;
    let world = state.world_factory();
    let mut work = credits();
    work.construction.child_draws = 0;
    let before = work;
    assert!(matches!(
        state.noise(name, &mut work),
        Err(StateError::Construction(_))
    ));
    assert_eq!(work, before);
    assert_eq!(state.cached_noise_count(), 0);
    assert_eq!(state.world_factory(), world);
    let mut retry = credits();
    let retried = sample(&mut state, name, &mut retry)?;
    let mut fresh = super_state(1)?;
    assert_eq!(retried, sample(&mut fresh, name, &mut credits())?);
    Ok(())
}

// Separate name avoids shadowing the constructor helper in the failure test.
fn super_state(seed: i64) -> Result<WorldRandomState, String> {
    state(seed)
}

#[test]
fn missing_definition_and_resource_budget_fail_before_cache_publication() -> Result<(), String> {
    let mut state = state(0)?;
    let mut work = zero();
    assert!(matches!(
        state.noise(key("other:missing")?, &mut work),
        Err(StateError::MissingDefinition(_))
    ));
    assert!(matches!(
        state.noise(key("minecraft:temperature")?, &mut work),
        Err(StateError::ResourceHashLimit)
    ));
    assert_eq!(work, zero());
    assert_eq!(state.cached_noise_count(), 0);
    Ok(())
}

#[test]
fn factory_budgets_and_full_capacity_leave_existing_entries_intact() -> Result<(), String> {
    let mut state = state(0)?;
    let a = key("a:first")?;
    let mut work = zero();
    assert_eq!(
        state.named_factory(a, &mut work),
        Err(StateError::ResourceHashLimit)
    );
    work.resource_hashes = 1;
    work.construction.parent_draws = 1;
    let before = work;
    assert_eq!(
        state.named_factory(a, &mut work),
        Err(StateError::FactoryDrawLimit)
    );
    assert_eq!(work, before);
    assert_eq!(state.cached_factory_count(), 0);
    let mut full = credits();
    let first = state.named_factory(a, &mut full).map_err(show)?;
    state
        .named_factory(key("a:second")?, &mut full)
        .map_err(show)?;
    let before_full = full;
    assert_eq!(
        state.named_factory(key("a:third")?, &mut full),
        Err(StateError::FactoryLimit)
    );
    assert_eq!(full, before_full);
    assert_eq!(state.named_factory(a, &mut zero()).map_err(show)?, first);
    assert_eq!(state.cached_factory_count(), 2);
    Ok(())
}
