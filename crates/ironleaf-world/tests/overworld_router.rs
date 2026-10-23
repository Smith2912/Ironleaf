//! Authored finite source-equation/delegate cases, not genuine Java fixtures.
use ironleaf_world::{
    compensated_sum::CompensatedSum,
    density_program::{DensityError, DensityNode, DensityProgram},
    normal_deviation::DeviationEstimate,
    normal_factor::SuppliedTargetFactor,
    overworld_router::{
        NormalOverworldInput as F, NormalOverworldRouterInputs, NormalRouterNoise as K,
        normal_router_noise, normal_router_program,
    },
    unadjusted_normal_construction::ConstructionCredits,
    unadjusted_normalization::UnadjustedNormalizationPlan,
    world_random_state::{
        DimensionScope, NoiseDefinition, ResourceKey, StateError, WorkCredits, WorldRandomState,
    },
};

const KINDS: [K; 6] = [
    K::Offset,
    K::Temperature,
    K::Vegetation,
    K::Continentalness,
    K::Erosion,
    K::Ridge,
];
const FIELDS: [F; 6] = [
    F::Temperature,
    F::Vegetation,
    F::Continents,
    F::Erosion,
    F::Ridges,
    F::RidgesFolded,
];
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn credits(hashes: usize) -> WorkCredits {
    WorkCredits {
        resource_hashes: hashes,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131072,
            named_hashes: 1024,
        },
    }
}
fn parameters(kind: K) -> (&'static str, i32, &'static [f64], f64, f64, i32) {
    match kind {
        K::Offset => (
            "minecraft:offset",
            -3,
            &[1.0, 1.0, 1.0, 0.0],
            8.0 / 15.0,
            0.125,
            2,
        ),
        K::Temperature => (
            "minecraft:temperature",
            -10,
            &[1.5, 0.0, 1.0, 0.0, 0.0, 0.0],
            32.0 / 63.0,
            1.0 / 1024.0,
            2,
        ),
        K::Vegetation => (
            "minecraft:vegetation",
            -8,
            &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            32.0 / 63.0,
            1.0 / 256.0,
            1,
        ),
        K::Continentalness => (
            "minecraft:continentalness",
            -9,
            &[1.0, 1.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0],
            256.0 / 511.0,
            1.0 / 512.0,
            8,
        ),
        K::Erosion => (
            "minecraft:erosion",
            -9,
            &[1.0, 1.0, 0.0, 1.0, 1.0],
            16.0 / 31.0,
            1.0 / 512.0,
            4,
        ),
        K::Ridge => (
            "minecraft:ridge",
            -7,
            &[1.0, 2.0, 1.0, 0.0, 0.0, 0.0],
            32.0 / 63.0,
            1.0 / 128.0,
            2,
        ),
    }
}
fn key(kind: K) -> Result<ResourceKey, String> {
    ResourceKey::new(parameters(kind).0).map_err(show)
}
fn amplitudes(initial: f64, modifiers: &[f64]) -> Vec<f64> {
    let mut next = initial;
    let mut result = Vec::new();
    for modifier in modifiers {
        if *modifier != 0.0 {
            result.push(next * modifier);
        }
        next *= 0.5;
    }
    result
}
fn factor(values: &[f64]) -> Result<f64, String> {
    let magnitudes: Vec<_> = values.iter().map(|value| value.abs()).collect();
    Ok(SuppliedTargetFactor::from_estimate(
        &DeviationEstimate::from_amplitudes(values).map_err(show)?,
        CompensatedSum::from_values(&magnitudes)
            .map_err(show)?
            .value(),
    )
    .map_err(show)?
    .factor())
}
fn source_plan(kind: K) -> Result<UnadjustedNormalizationPlan, String> {
    let (_, base, modifiers, adjustment, _, span) = parameters(kind);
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
    for kind in KINDS {
        definitions.push(NoiseDefinition::new(key(kind)?, source_plan(kind)?));
    }
    WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0).map_err(show)
}
fn fold(value: f32) -> f32 {
    let a = value.abs() + (-0.6666667_f32);
    let b = a.abs() + (-0.33333334_f32);
    b * (-3.0_f32)
}
fn expected(
    state: &mut WorldRandomState,
    field: F,
    point: [i32; 3],
    work: &mut WorkCredits,
) -> Result<f32, String> {
    let offset = state.noise(key(K::Offset)?, work).map_err(show)?;
    let sx = offset
        .sampler
        .sample([f64::from(point[0]) * 0.25, 0.0, f64::from(point[2]) * 0.25])
        .map_err(show)?
        * 4.0_f32;
    let sz = offset
        .sampler
        .sample([f64::from(point[2]) * 0.25, f64::from(point[0]) * 0.25, 0.0])
        .map_err(show)?
        * 4.0_f32;
    let kind = match field {
        F::Temperature => K::Temperature,
        F::Vegetation => K::Vegetation,
        F::Continents => K::Continentalness,
        F::Erosion => K::Erosion,
        F::Ridges | F::RidgesFolded => K::Ridge,
    };
    let value = state
        .noise(key(kind)?, work)
        .map_err(show)?
        .sampler
        .sample([
            f64::from(point[0]) * 0.25 + f64::from(sx),
            f64::from(point[1]) * 0.0,
            f64::from(point[2]) * 0.25 + f64::from(sz),
        ])
        .map_err(show)?;
    Ok(if field == F::RidgesFolded {
        fold(value)
    } else {
        value
    })
}

#[test]
fn normal_router_all_six_definitions_preserve_shared_parity_and_weight_bits() -> Result<(), String>
{
    for kind in KINDS {
        let actual = normal_router_noise(kind).map_err(show)?;
        let m = actual.metadata();
        let (name, base, modifiers, adjustment, mut frequency, span) = parameters(kind);
        assert_eq!(
            (m.key.as_bytes(), m.base_octave, m.modifiers),
            (name.as_bytes(), base, modifiers)
        );
        assert_eq!(m.initial_adjustment.to_bits(), adjustment.to_bits());
        let modern = factor(&amplitudes(adjustment, modifiers))?;
        let old = (1.0_f64 * 0.5 * 0.3333333333333333) / (0.1 * (1.0 + 1.0 / f64::from(span + 1)));
        assert_eq!(m.baseline_modern_factor.to_bits(), modern.to_bits());
        assert_eq!(m.parity_factor.to_bits(), old.to_bits());
        assert_eq!(m.parity_base_amplitude.to_bits(), (old / modern).to_bits());
        let initial = (old / modern) * adjustment;
        assert_eq!(m.final_initial_amplitude.to_bits(), initial.to_bits());
        let retained = amplitudes(initial, modifiers);
        let final_factor = factor(&retained)?;
        assert_eq!(
            actual.plan().normalization_factor().factor().to_bits(),
            final_factor.to_bits()
        );
        assert_eq!(
            actual.plan().amplitude_plan().original_count(),
            modifiers.len()
        );
        let mut amplitude = initial;
        let mut index = 0;
        for (source_index, modifier) in modifiers.iter().copied().enumerate() {
            if modifier != 0.0 {
                let row = actual
                    .plan()
                    .amplitude_plan()
                    .record(index)
                    .ok_or("missing record")?;
                assert_eq!(row.source_index(), source_index);
                assert_eq!(row.coefficients().0.to_bits(), frequency.to_bits());
                assert_eq!(
                    row.coefficients().1.to_bits(),
                    (amplitude * modifier).to_bits()
                );
                index += 1;
            }
            amplitude *= 0.5;
            frequency *= 2.0;
        }
        let mut state = WorldRandomState::new(
            0,
            DimensionScope::Overworld,
            false,
            vec![actual.into_definition()],
            0,
        )
        .map_err(show)?;
        let mut work = credits(1);
        let built = state.noise(m.key, &mut work).map_err(show)?;
        for (i, amplitude) in retained.iter().enumerate() {
            let bits = ((final_factor * amplitude) as f32).to_bits();
            for layer in [i * 2, i * 2 + 1] {
                assert_eq!(
                    built
                        .sampler
                        .layer_coefficients(layer)
                        .ok_or("missing layer")?
                        .1
                        .to_bits(),
                    bits
                );
            }
        }
    }
    Ok(())
}

#[test]
fn normal_router_named_inputs_match_seeded_delegate_bundle_and_ignore_y() -> Result<(), String> {
    let names = [
        "minecraft:overworld/temperature",
        "minecraft:overworld/vegetation",
        "minecraft:overworld/continents",
        "minecraft:overworld/erosion",
        "minecraft:overworld/ridges",
        "minecraft:overworld/ridges_folded",
    ];
    for (field, name) in FIELDS.into_iter().zip(names) {
        assert_eq!(field.name(), name);
    }
    for seed in [0, -42, i64::MIN] {
        let mut reference = oracle(seed)?;
        let mut owner = NormalOverworldRouterInputs::new(seed).map_err(show)?;
        let mut reference_work = credits(6);
        let mut work = credits(6);
        for point in [
            [0; 3],
            [-17, -64, 15],
            [-16, 319, 16],
            [-1, 1, -1],
            [16, -1, -16],
            [16_777_217, 1, -16_777_219],
        ] {
            for field in FIELDS {
                let bits = expected(&mut reference, field, point, &mut reference_work)?.to_bits();
                let visits = if field == F::RidgesFolded { 4 } else { 3 };
                let sample = owner
                    .bind(field, &mut work)
                    .map_err(show)?
                    .sample(point, visits)
                    .map_err(show)?;
                assert_eq!((sample.value.to_bits(), sample.node_visits), (bits, visits));
            }
        }
        assert_eq!(owner.cached_noise_count(), 6);
        let charged = work;
        for field in FIELDS {
            let a = owner
                .bind(field, &mut work)
                .map_err(show)?
                .sample([-17, -64, 16], 4)
                .map_err(show)?
                .value
                .to_bits();
            let b = owner
                .bind(field, &mut work)
                .map_err(show)?
                .sample([-17, 319, 16], 4)
                .map_err(show)?
                .value
                .to_bits();
            assert_eq!(a, b);
        }
        assert_eq!(work, charged);
    }
    Ok(())
}

#[test]
fn normal_router_fold_bits_threshold_neighbors_signed_zero_and_child_bounds() -> Result<(), String>
{
    let mut state =
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut work = credits(0);
    let before = work;
    let mut values = vec![
        0.0_f32,
        -0.0,
        1.0,
        -1.0,
        0.33333334,
        -0.33333334,
        0.6666667,
        -0.6666667,
    ];
    for center in [0.33333334_f32, 0.6666667_f32] {
        for bits in [center.to_bits() - 1, center.to_bits() + 1] {
            values.extend([f32::from_bits(bits), -f32::from_bits(bits)]);
        }
    }
    for value in values {
        let program = DensityProgram::new(
            &[
                DensityNode::Constant(value),
                DensityNode::RidgesFolded { input: 0 },
            ],
            1,
        )
        .map_err(show)?;
        let actual = program
            .bind(&mut state, &mut work)
            .map_err(show)?
            .sample([0; 3], 2)
            .map_err(show)?
            .value;
        assert_eq!(actual.to_bits(), fold(value).to_bits());
        assert_eq!(actual.to_bits(), fold(-value).to_bits());
        if value.abs() == 0.33333334_f32 {
            assert_eq!(actual.to_bits(), 0x8000_0000);
        }
        if value.abs() == 1.0 {
            assert_eq!(actual.to_bits(), 0x33c0_0000);
        }
    }
    assert!(matches!(
        DensityProgram::new(&[DensityNode::RidgesFolded { input: 0 }], 0),
        Err(DensityError::ForwardReference { .. })
    ));
    let program = DensityProgram::new(
        &[
            DensityNode::Constant(0.0),
            DensityNode::RidgesFolded { input: 0 },
        ],
        1,
    )
    .map_err(show)?;
    assert_eq!(
        program
            .bind(&mut state, &mut work)
            .map_err(show)?
            .sample([0; 3], 1),
        Err(DensityError::NodeVisitLimit)
    );
    assert_eq!(work, before);
    Ok(())
}

#[test]
fn normal_router_binding_budgets_partial_cache_and_missing_routes_are_explicit()
-> Result<(), String> {
    let mut owner = NormalOverworldRouterInputs::new(0).map_err(show)?;
    let mut work = credits(0);
    let original = work;
    assert!(matches!(
        owner.bind(F::Continents, &mut work),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!(work, original);
    assert_eq!(owner.cached_noise_count(), 0);
    work.resource_hashes = 4;
    assert!(matches!(
        owner.bind(F::RidgesFolded, &mut work),
        Err(DensityError::State(StateError::ResourceHashLimit))
    ));
    assert_eq!((owner.cached_noise_count(), work.resource_hashes), (4, 0));
    assert_eq!(
        work.construction.parent_draws,
        original.construction.parent_draws - 16
    );
    work.resource_hashes = 2;
    owner
        .bind(F::RidgesFolded, &mut work)
        .map_err(show)?
        .sample([0; 3], 4)
        .map_err(show)?;
    assert_eq!(owner.cached_noise_count(), 6);
    assert_eq!(
        work.construction.parent_draws,
        original.construction.parent_draws - 24
    );
    let charged = work;
    assert_eq!(
        owner
            .bind(F::RidgesFolded, &mut work)
            .map_err(show)?
            .sample([0; 3], 3),
        Err(DensityError::NodeVisitLimit)
    );
    assert_eq!(work, charged);
    let definitions = vec![
        normal_router_noise(K::Offset)
            .map_err(show)?
            .into_definition(),
        normal_router_noise(K::Temperature)
            .map_err(show)?
            .into_definition(),
        normal_router_noise(K::Vegetation)
            .map_err(show)?
            .into_definition(),
    ];
    let mut partial =
        WorldRandomState::new(0, DimensionScope::Overworld, false, definitions, 0).map_err(show)?;
    let mut partial_work = credits(3);
    let program = normal_router_program(F::Continents).map_err(show)?;
    assert!(
        matches!(program.bind(&mut partial, &mut partial_work), Err(DensityError::State(StateError::MissingDefinition(found))) if found == key(K::Continentalness)?)
    );
    assert_eq!(
        (partial.cached_noise_count(), partial_work.resource_hashes),
        (3, 0)
    );
    Ok(())
}
