//! Authored controlled/source-fact and delegate cases, never Java oracle data.
use ironleaf_world::{
    density_program::{DensityError, DensityNode as N, DensityProgram},
    overworld_router::{NormalOverworldInput as Input, NormalOverworldRouterInputs},
    overworld_terrain::{NormalOverworldTerrain, NormalTerrainField as Field},
    terrain_offset::{
        MAX_TERRAIN_KNOTS, MAX_TERRAIN_VISITS, NormalTerrainOffsetSpline,
        TerrainCoordinate as Axis, TerrainSampleError, TerrainSplineSample, unblended_offset,
    },
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, WorkCredits, WorldRandomState},
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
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
fn controlled(
    spline: &NormalTerrainOffsetSpline,
    point: [f32; 3],
    budget: usize,
) -> Result<TerrainSplineSample, String> {
    spline
        .sample(
            |axis| {
                Ok::<f32, ()>(
                    point[match axis {
                        Axis::Continents => 0,
                        Axis::Erosion => 1,
                        Axis::RidgesFolded => 2,
                    }],
                )
            },
            budget,
        )
        .map_err(show)
}

#[test]
fn terrain_offset_fixed_normal_knots_extrapolation_and_float_seam() -> Result<(), String> {
    let spline = NormalTerrainOffsetSpline::new().map_err(show)?;
    assert_eq!(spline.curve_count(), 41);
    assert!(spline.knot_count() <= MAX_TERRAIN_KNOTS);
    assert_eq!(spline.maximum_depth(), 5);
    for (continent, expected) in [
        (-2.0, 0.044_f32),
        (-1.1, 0.044),
        (-1.02, -0.2222),
        (-0.8, -0.2222),
        (-0.51, -0.2222),
        (-0.44, -0.12),
        (-0.3, -0.12),
        (-0.18, -0.12),
    ] {
        assert_eq!(
            controlled(&spline, [continent, 0.0, 0.0], MAX_TERRAIN_VISITS)?
                .value
                .to_bits(),
            expected.to_bits()
        );
    }
    // Independent authored binary32 calculations for two ocean-root intervals,
    // using the selected ordered Hermite operations; not observed Java outputs.
    for (continent, bits) in [(-1.06, 0xbdb6_7a37), (-0.48, 0xbe3a_57c9)] {
        assert_eq!(
            controlled(&spline, [continent, 0.0, 0.0], MAX_TERRAIN_VISITS)?
                .value
                .to_bits(),
            bits
        );
    }
    // Outer and erosion upper extrapolation select the high-band swamp ridge.
    for (ridge, expected) in [
        (-1.0, -0.02_f32),
        (-0.4, 0.01),
        (0.0, 0.01),
        (0.4, 0.03),
        (1.0, 0.1),
    ] {
        assert_eq!(
            controlled(&spline, [1.0, 1.0, ridge], MAX_TERRAIN_VISITS)?
                .value
                .to_bits(),
            expected.to_bits()
        );
    }
    let below = -0.02_f32 + (0.5_f32 * (0.01_f32 - (-0.02_f32))) * (-2.0_f32 - (-1.0_f32));
    let above = 0.1_f32 + (0.7_f32 * (0.1_f32 - 0.03_f32)) * (2.0_f32 - 1.0_f32);
    assert_eq!(
        controlled(&spline, [1.0, 1.0, -2.0], MAX_TERRAIN_VISITS)?
            .value
            .to_bits(),
        below.to_bits()
    );
    assert_eq!(
        controlled(&spline, [1.0, 1.0, 2.0], MAX_TERRAIN_VISITS)?
            .value
            .to_bits(),
        above.to_bits()
    );
    // A controlled seam value, not a claim that a sampled terrain point is .5.
    assert_eq!(unblended_offset(0.5).to_bits(), 0xbb75_c300);
    assert_eq!((0.5_f64 - 0.50375_f64) as f32, f32::from_bits(0xbb75_c28f));
    assert_ne!(
        unblended_offset(0.5).to_bits(),
        ((0.5_f64 - 0.50375_f64) as f32).to_bits()
    );
    Ok(())
}

#[test]
fn terrain_offset_lazy_coordinate_cache_and_selected_work_guards() -> Result<(), String> {
    let spline = NormalTerrainOffsetSpline::new().map_err(show)?;
    let mut calls = Vec::new();
    let ocean = spline
        .sample(
            |axis| {
                calls.push(axis);
                if axis == Axis::Continents {
                    Ok(-2.0)
                } else {
                    Err("inactive coordinate evaluated")
                }
            },
            MAX_TERRAIN_VISITS,
        )
        .map_err(show)?;
    assert_eq!(calls, [Axis::Continents]);
    assert_eq!((ocean.visits, ocean.coordinate_samples), (2, 1));
    calls.clear();
    let inland = spline
        .sample(
            |axis| {
                calls.push(axis);
                Ok::<f32, ()>(match axis {
                    Axis::Continents => 1.0,
                    Axis::Erosion => 1.0,
                    Axis::RidgesFolded => 0.0,
                })
            },
            MAX_TERRAIN_VISITS,
        )
        .map_err(show)?;
    assert_eq!(calls, [Axis::Continents, Axis::Erosion, Axis::RidgesFolded]);
    assert_eq!(inland.coordinate_samples, 3);
    assert!(inland.visits <= MAX_TERRAIN_VISITS);
    assert!(matches!(
        spline.sample(|_| Ok::<f32, ()>(1.0), 0),
        Err(TerrainSampleError::VisitLimit)
    ));
    assert!(matches!(
        spline.sample(
            |axis| Ok::<f32, ()>(match axis {
                Axis::Continents => 1.0,
                Axis::Erosion => 1.0,
                Axis::RidgesFolded => 0.0,
            }),
            inland.visits - 1
        ),
        Err(TerrainSampleError::VisitLimit)
    ));
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(
            spline.sample(|_| Ok::<f32, ()>(value), MAX_TERRAIN_VISITS),
            Err(TerrainSampleError::NonFinite)
        ));
    }
    assert!(matches!(
        spline.sample(|_| Err::<f32, _>("original failure"), MAX_TERRAIN_VISITS),
        Err(TerrainSampleError::Coordinate("original failure"))
    ));
    Ok(())
}

#[test]
fn terrain_offset_seeded_fields_compose_existing_inputs_depth_and_credits() -> Result<(), String> {
    let spline = NormalTerrainOffsetSpline::new().map_err(show)?;
    for seed in [0, -42, i64::MIN] {
        let mut terrain = NormalOverworldTerrain::new(seed).map_err(show)?;
        let mut inputs = NormalOverworldRouterInputs::new(seed).map_err(show)?;
        let mut actual_work = work(6);
        let mut input_work = work(6);
        let mut charged = None;
        for point in [
            [0, -65, 0],
            [0, -64, 0],
            [-17, 0, 1],
            [16, 319, -16],
            [16777217, 320, -16777217],
            [-30000000, 321, 30000000],
        ] {
            let mut coordinates = [0.0_f32; 3];
            for (index, field) in [Input::Continents, Input::Erosion, Input::RidgesFolded]
                .into_iter()
                .enumerate()
            {
                coordinates[index] = inputs
                    .bind(field, &mut input_work)
                    .map_err(show)?
                    .sample(point, 8)
                    .map_err(show)?
                    .value;
            }
            let expected_offset =
                unblended_offset(controlled(&spline, coordinates, MAX_TERRAIN_VISITS)?.value);
            let relative = point[1].clamp(-64, 320) - (-64);
            let gradient =
                1.5_f32 + relative as f32 * ((-1.5_f32 - 1.5_f32) / (320_i32 - (-64_i32)) as f32);
            let expected_depth = gradient + expected_offset;
            let offset = terrain
                .bind(Field::UnblendedOffset, &mut actual_work)
                .map_err(show)?
                .sample(point, 11)
                .map_err(show)?;
            let depth = terrain
                .bind(Field::UnblendedDepth, &mut actual_work)
                .map_err(show)?
                .sample(point, 11)
                .map_err(show)?;
            assert_eq!(offset.value.to_bits(), expected_offset.to_bits());
            assert_eq!(depth.value.to_bits(), expected_depth.to_bits());
            assert!(offset.node_visits <= 11 && depth.node_visits <= 11);
            if let Some(before) = charged {
                assert_eq!(actual_work, before);
            } else {
                charged = Some(actual_work);
            }
        }
        assert_eq!(
            (terrain.cached_noise_count(), inputs.cached_noise_count()),
            (6, 6)
        );
        assert_eq!(
            (actual_work.resource_hashes, input_work.resource_hashes),
            (0, 0)
        );
    }
    let mut terrain = NormalOverworldTerrain::new(0).map_err(show)?;
    let mut missing = work(0);
    let before = missing;
    assert!(matches!(
        terrain.bind(Field::UnblendedDepth, &mut missing),
        Err(DensityError::State(_))
    ));
    assert_eq!(terrain.cached_noise_count(), 0);
    assert_eq!(missing, before);
    let mut partial = work(5);
    assert!(terrain.bind(Field::UnblendedDepth, &mut partial).is_err());
    assert_eq!(
        (terrain.cached_noise_count(), partial.resource_hashes),
        (5, 0)
    );
    partial.resource_hashes = 1;
    {
        let _bound = terrain
            .bind(Field::UnblendedDepth, &mut partial)
            .map_err(show)?;
    }
    assert_eq!(partial.resource_hashes, 0);
    assert_eq!(terrain.cached_noise_count(), 6);
    Ok(())
}

#[test]
fn terrain_offset_density_topology_lazy_inactive_failure_and_node_limits() -> Result<(), String> {
    for coordinates in [(3, 0, 1), (0, 3, 1), (0, 1, 3)] {
        assert!(matches!(
            DensityProgram::new(
                &[
                    N::Constant(0.0),
                    N::Constant(0.0),
                    N::NormalTerrainOffset {
                        continents: coordinates.0,
                        erosion: coordinates.1,
                        ridges_folded: coordinates.2
                    }
                ],
                2
            ),
            Err(DensityError::ForwardReference { node: 2, child: 3 })
        ));
    }
    let mut state =
        WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)?;
    let mut credits = work(0);
    let before = credits;
    for continent in [-2.0_f32, 1.0_f32] {
        let program = DensityProgram::new(
            &[
                N::Constant(continent),
                N::Constant(f32::MAX),
                N::Add { left: 1, right: 1 },
                N::Constant(0.0),
                N::NormalTerrainOffset {
                    continents: 0,
                    erosion: 2,
                    ridges_folded: 3,
                },
            ],
            4,
        )
        .map_err(show)?;
        let mut bound = program.bind(&mut state, &mut credits).map_err(show)?;
        if continent < 0.0 {
            let sampled = bound.sample([0; 3], 2).map_err(show)?;
            assert_eq!(sampled.value.to_bits(), unblended_offset(0.044).to_bits());
            assert_eq!(sampled.node_visits, 2);
            assert!(matches!(
                bound.sample([0; 3], 1),
                Err(DensityError::NodeVisitLimit)
            ));
        } else {
            assert!(matches!(
                bound.sample([0; 3], 5),
                Err(DensityError::NonFinite { node: 2 })
            ));
        }
    }
    assert_eq!(credits, before);
    Ok(())
}
