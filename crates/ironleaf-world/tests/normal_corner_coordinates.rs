//! Original component delegation expectations; not genuine Java fixtures.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    blended_noise::Base3dCredits,
    normal_corner_coordinates::{
        CoordinateLimit, CoordinateWorkProvenance, CornerCoordinateError, CornerCoordinateLimits,
        NormalCornerCoordinate as F,
    },
    normal_corner_volume::{NormalCornerError, NormalCornerLimits},
    normal_noise::{NormalOctave, SuppliedNormalNoise},
    overworld_caves::NormalOverworldSlidCaves,
    overworld_router::{NormalRouterNoise, normal_router_noise},
    perlin_noise::PerlinNoise,
    unadjusted_normal_construction::ConstructionCredits,
    unadjusted_normal_sampler::{SuppliedPerlinPair, UnadjustedNormalSampler},
    unadjusted_normalization::UnadjustedNormalizationPlan,
    world_random_state::{DimensionScope, ResourceKey, WorkCredits, WorldRandomState},
};
const N: usize = 1225;
const FIELDS: [F; 5] = [
    F::FoldedRidges,
    F::RawRidges,
    F::Erosion,
    F::Continents,
    F::FoldedRidges,
];
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn base_work() -> Base3dCredits {
    Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100000,
    }
}
fn work(hashes: usize) -> WorkCredits {
    WorkCredits {
        resource_hashes: hashes,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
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
fn leaf_limits(layers: usize, raw_b: bool) -> NormalCornerLimits {
    let count = if raw_b { 25 } else { N };
    NormalCornerLimits {
        maximum_output_values: count,
        maximum_layer_samples: count * layers,
        maximum_parameter_sets: layers,
        maximum_coordinate_admissions: 6 * layers + count * layers * 3,
        maximum_weighted_additions: count * layers,
        maximum_output_payload_bytes: count * 4,
    }
}
fn key(name: &str) -> Result<ResourceKey, String> {
    ResourceKey::new(name).map_err(show)
}
fn folded(value: f32) -> f32 {
    let magnitude = value.abs();
    let shifted = magnitude + (-0.6666667_f32);
    let fold = shifted.abs();
    let centered = fold + (-0.33333334_f32);
    centered * (-3.0_f32)
}
fn expected_state(seed: i64) -> Result<WorldRandomState, String> {
    let mut definitions = Vec::new();
    for kind in [
        NormalRouterNoise::Offset,
        NormalRouterNoise::Continentalness,
        NormalRouterNoise::Erosion,
        NormalRouterNoise::Ridge,
    ] {
        definitions.push(normal_router_noise(kind).map_err(show)?.into_definition());
    }
    WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0).map_err(show)
}

#[test]
fn normal_corner_coordinates_canonical_three_seed_values() -> Result<(), String> {
    for seed in [0, -42, i64::MIN] {
        let mut owner = NormalOverworldSlidCaves::new(seed, &mut base_work()).map_err(show)?;
        let mut actual_credits = work(23);
        let mut reference = expected_state(seed)?;
        let mut reference_credits = work(4);
        let mut diagonal = None;
        for pos in [
            ChunkPos { x: -1, z: -1 },
            ChunkPos { x: 0, z: 0 },
            ChunkPos { x: 1, z: -2 },
        ] {
            // Accepted native leaves supply independent connection expectations;
            // these helpers never invoke the new coordinate-context producer.
            let raw_x = reference
                .noise(key("minecraft:offset")?, &mut reference_credits)
                .map_err(show)?
                .sampler
                .sample_normal_corners(pos, 0.25, 0.0, leaf_limits(6, false))
                .map_err(show)?;
            let raw_b = reference
                .noise(key("minecraft:offset")?, &mut reference_credits)
                .map_err(show)?
                .sampler
                .sample_shift_b_input(pos, leaf_limits(6, true))
                .map_err(show)?;
            // Literal accepted six-layer work, not a second helper formula.
            assert_eq!(raw_x.work().coordinate_admissions, 22086);
            assert_eq!(raw_b.work().coordinate_admissions, 486);
            let point = |index: usize| {
                let y = index % 49;
                let x = (index / 49) % 5;
                let z = index / 245;
                [
                    f64::from(pos.x * 16 + x as i32 * 4) * 0.25
                        + f64::from(raw_x.values()[index] * 4.0_f32),
                    f64::from(-64 + y as i32 * 8) * 0.0,
                    f64::from(pos.z * 16 + z as i32 * 4) * 0.25
                        + f64::from(raw_b.values()[x + z * 5]),
                ]
            };
            let mut ridge = vec![0.0_f32; N];
            {
                let sampler = &reference
                    .noise(key("minecraft:ridge")?, &mut reference_credits)
                    .map_err(show)?
                    .sampler;
                for (index, out) in ridge.iter_mut().enumerate() {
                    *out = sampler.sample(point(index)).map_err(show)?;
                }
            }
            let mut context = owner
                .bind_corner_coordinates(
                    pos,
                    &mut actual_credits,
                    CornerCoordinateLimits::maximum(),
                )
                .map_err(show)?;
            assert_eq!(context.binding_work().source_bound_noise_lookups, 88);
            assert_eq!(context.binding_work().source_bound_declarations, 322);
            assert_eq!(context.binding_work().cache_entries_after, 23);
            for field in FIELDS {
                let value = context.fill_coordinate(field).map_err(show)?;
                assert_eq!(value.seed(), seed);
                assert_eq!(value.field(), field);
                assert_eq!(value.position(), pos);
                assert_eq!(
                    value.coordinate(4, 48, 4),
                    Some([pos.x * 16 + 16, 320, pos.z * 16 + 16])
                );
                if matches!(field, F::RawRidges | F::FoldedRidges) {
                    for (actual, expected) in value.values().iter().zip(&ridge) {
                        let expected = if field == F::FoldedRidges {
                            folded(*expected)
                        } else {
                            *expected
                        };
                        assert_eq!(actual.to_bits(), expected.to_bits());
                    }
                } else {
                    let name = if field == F::Erosion {
                        "minecraft:erosion"
                    } else {
                        "minecraft:continentalness"
                    };
                    let sampler = &reference
                        .noise(key(name)?, &mut reference_credits)
                        .map_err(show)?
                        .sampler;
                    for (index, actual) in value.values().iter().enumerate() {
                        assert_eq!(
                            actual.to_bits(),
                            sampler.sample(point(index)).map_err(show)?.to_bits()
                        );
                    }
                }
                if field == F::RawRidges {
                    if pos.x == -1 && pos.z == -1 {
                        diagonal = Some(
                            (0..49)
                                .map(|y| value.value(4, y, 4).map(f32::to_bits))
                                .collect::<Vec<_>>(),
                        );
                    }
                    if pos.x == 0 && pos.z == 0 {
                        assert_eq!(
                            diagonal.as_ref().ok_or("diagonal")?,
                            &(0..49)
                                .map(|y| value.value(0, y, 0).map(f32::to_bits))
                                .collect::<Vec<_>>()
                        );
                    }
                }
            }
            let w = context.work();
            assert_eq!(
                w.provenance,
                CoordinateWorkProvenance::CanonicalNativeAndDerivedScalar
            );
            assert_eq!((w.metadata_owner_hits, w.sampling_owner_hits), (4, 5));
            assert_eq!(
                (w.volume_lookups, w.volume_hits, w.volume_fills),
                (11, 6, 5)
            );
            assert_eq!(
                (
                    w.native_layer_samples,
                    w.derived_scalar_layer_points,
                    w.scalar_target_calls
                ),
                (7500, 39200, 3675)
            );
            assert_eq!(
                (w.folded_values, w.returned_values, w.completed_requests),
                (2450, 6125, 5)
            );
            assert_eq!(w.peak_f32_payload_bytes, 29400);
        }
        assert_eq!(owner.cached_noise_count(), 23);
        assert_eq!(actual_credits.resource_hashes, 0);
        assert_eq!(reference_credits.resource_hashes, 0);
    }
    Ok(())
}

#[test]
fn normal_corner_coordinates_delegates_and_shared_owner_custody() -> Result<(), String> {
    let mut base = base_work();
    let mut owner = NormalOverworldSlidCaves::new(-42, &mut base).map_err(show)?;
    let saved_base = base;
    let mut credits = work(23);
    {
        let _bound = owner.bind(&mut credits).map_err(show)?;
    }
    assert_eq!(owner.cached_noise_count(), 23);
    let saved_credits = credits;
    let pos = ChunkPos { x: 0, z: 0 };
    {
        let mut empty = zero();
        let mut context = owner
            .bind_corner_coordinates(pos, &mut empty, CornerCoordinateLimits::maximum())
            .map_err(show)?;
        assert_eq!(context.binding_work().resource_hashes_consumed, 0);
        for field in FIELDS {
            let value = context.fill_coordinate(field).map_err(show)?;
            assert_eq!(value.origin(), [0, -64, 0]);
            assert_eq!(value.sizes(), [5, 49, 5]);
            assert_eq!(value.steps(), [4, 8, 4]);
            assert_eq!(value.inclusive_max(), [19, 327, 19]);
            for (index, local, world) in [
                (0, [0, 0, 0], [0, -64, 0]),
                (48, [0, 48, 0], [0, 320, 0]),
                (49, [1, 0, 0], [4, -64, 0]),
                (245, [0, 0, 1], [0, -64, 4]),
                (1224, [4, 48, 4], [16, 320, 16]),
            ] {
                assert_eq!(value.coordinate(local[0], local[1], local[2]), Some(world));
                assert_eq!(
                    value.values()[index].to_bits(),
                    value
                        .value(local[0], local[1], local[2])
                        .ok_or("index")?
                        .to_bits()
                );
            }
            for local in [[5, 0, 0], [0, 49, 0], [0, 0, 5], [255, 255, 255]] {
                assert_eq!(value.coordinate(local[0], local[1], local[2]), None);
                assert_eq!(value.value(local[0], local[1], local[2]), None);
            }
        }
        assert_eq!(context.work().layer_point_work(), 46700);
        drop(context);
        assert_eq!(empty, zero());
    }
    {
        let mut empty = zero();
        let mut context = owner
            .bind_corner_coordinates(pos, &mut empty, CornerCoordinateLimits::maximum())
            .map_err(show)?;
        for _ in 0..12 {
            context.fill_coordinate(F::RawRidges).map_err(show)?;
        }
        assert_eq!(context.work().layer_point_work(), 14850);
        assert_eq!(
            context.fill_coordinate(F::RawRidges).err(),
            Some(CornerCoordinateError::Budget(CoordinateLimit::Requests))
        );
        assert!(context.failed());
        let saved = context.work();
        assert_eq!(
            context.fill_coordinate(F::Continents).err(),
            Some(CornerCoordinateError::FailedContext)
        );
        assert_eq!(context.work(), saved);
        drop(context);
        assert_eq!(empty, zero());
    }
    for (chunk, accepted) in [
        (134217726, true),
        (-134217728, true),
        (134217727, false),
        (-134217729, false),
    ] {
        for pos in [ChunkPos { x: chunk, z: 0 }, ChunkPos { x: 0, z: chunk }] {
            let mut empty = zero();
            let result =
                owner.bind_corner_coordinates(pos, &mut empty, CornerCoordinateLimits::maximum());
            if accepted {
                let context = result.map_err(show)?;
                assert_eq!(context.work().scalar_target_calls, 0);
                assert_eq!(context.work().metadata_owner_hits, 4);
                drop(context);
            } else {
                assert!(matches!(
                    result,
                    Err(CornerCoordinateError::Frame(
                        NormalCornerError::CoordinateOverflow
                    ))
                ));
            }
            assert_eq!(empty, zero());
        }
    }
    assert_eq!(credits, saved_credits);
    assert_eq!(base, saved_base);
    assert_eq!(owner.cached_noise_count(), 23);
    // Original explicit pair: compare wrapper delegates with the accepted
    // supplied-state producer, not with a new-context-generated golden file.
    let plan =
        UnadjustedNormalizationPlan::from_bounded_parameters(1.0, 0, 1, &[1.0]).map_err(show)?;
    let first = PerlinNoise::from_parts(core::array::from_fn(|i| i as u8), [0.5, 0.0, 0.0])
        .map_err(show)?;
    let second = PerlinNoise::from_parts(
        core::array::from_fn(|i| (i as u8).wrapping_add(3)),
        [0.0, 0.5, 0.0],
    )
    .map_err(show)?;
    let (frequency, amplitude) = plan
        .amplitude_plan()
        .record(0)
        .ok_or("record")?
        .coefficients();
    let supplied = SuppliedNormalNoise::from_octaves(
        plan.normalization_factor().factor(),
        &[NormalOctave::new(first, second, frequency, amplitude).map_err(show)?],
    )
    .map_err(show)?;
    let wrapper = UnadjustedNormalSampler::from_plan(
        &plan,
        &[SuppliedPerlinPair {
            source_index: 0,
            first,
            second,
        }],
    )
    .map_err(show)?;
    let pos = ChunkPos { x: -1, z: -1 };
    let a = wrapper
        .sample_normal_corners(pos, 0.25, 0.0, leaf_limits(2, false))
        .map_err(show)?;
    let b = supplied
        .sample_normal_corners(pos, 0.25, 0.0, leaf_limits(2, false))
        .map_err(show)?;
    assert_eq!(a.work().coordinate_admissions, 7362);
    assert_eq!(b.work().coordinate_admissions, 7362);
    assert_eq!(
        a.values().iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
        b.values().iter().map(|x| x.to_bits()).collect::<Vec<_>>()
    );
    drop(a);
    drop(b);
    let a = wrapper
        .sample_shift_b_input(pos, leaf_limits(2, true))
        .map_err(show)?;
    let b = supplied
        .sample_shift_b_input(pos, leaf_limits(2, true))
        .map_err(show)?;
    assert_eq!(a.work().coordinate_admissions, 162);
    assert_eq!(b.work().coordinate_admissions, 162);
    assert_eq!(
        a.values().iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
        b.values().iter().map(|x| x.to_bits()).collect::<Vec<_>>()
    );
    Ok(())
}
