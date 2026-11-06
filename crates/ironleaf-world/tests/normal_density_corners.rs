//! Authored scalar-program checks; not a vanilla reference comparison.
use ironleaf_model::ChunkPos;
use ironleaf_world::{
    density_program::{DensityNode, DensityProgram},
    normal_density_corners::{CornerError, CornerLimits, sample_normal_corners},
    unadjusted_normal_construction::ConstructionCredits,
    unadjusted_normalization::UnadjustedNormalizationPlan,
    world_random_state::{
        DimensionScope, NoiseDefinition, ResourceKey, WorkCredits, WorldRandomState,
    },
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn limits() -> CornerLimits {
    CornerLimits {
        maximum_samples: 1225,
        maximum_node_visits: 1225,
        maximum_live_payload_bytes: 9800,
    }
}
fn credits() -> WorkCredits {
    WorkCredits {
        resource_hashes: 0,
        construction: ConstructionCredits {
            parent_draws: 0,
            child_draws: 0,
            named_hashes: 0,
        },
    }
}
fn state() -> Result<WorldRandomState, String> {
    WorldRandomState::new(0, DimensionScope::Overworld, false, vec![], 0).map_err(show)
}

#[test]
fn actual_program_samples_every_reference_layout_corner_including_top() -> Result<(), String> {
    let program = DensityProgram::new(
        &[DensityNode::YGradient {
            from_y: -64,
            to_y: 320,
            from_value: -64.0,
            to_value: 320.0,
        }],
        0,
    )
    .map_err(show)?;
    let mut random = state()?;
    let mut work = credits();
    let mut bound = program.bind(&mut random, &mut work).map_err(show)?;
    let field =
        sample_normal_corners(&mut bound, ChunkPos { x: -1, z: 2 }, limits()).map_err(show)?;
    assert_eq!((field.samples, field.node_visits), (1225, 1225));
    assert_eq!(field.corners.values().len(), 1225);
    for z in 0..5usize {
        for x in 0..5usize {
            for y in 0..49usize {
                let index = y + (x + z * 5) * 49;
                let point = field
                    .corners
                    .corner_coordinate(x as u8, y as u8, z as u8)
                    .ok_or("coordinate")?;
                assert_eq!(
                    point,
                    [-16 + x as i32 * 4, -64 + y as i32 * 8, 32 + z as i32 * 4]
                );
                assert_eq!(
                    field.corners.values()[index].to_bits(),
                    bound.sample(point, 1).map_err(show)?.value.to_bits()
                );
            }
        }
    }
    assert_eq!(
        field.corners.corner_coordinate(4, 48, 4),
        Some([0, 320, 48])
    );
    Ok(())
}

#[test]
fn scalar_noise_field_matches_direct_samples_and_neighbor_edges() -> Result<(), String> {
    let key = ResourceKey::new("ironleaf:terrain").map_err(show)?;
    let definition = NoiseDefinition::new(
        key,
        UnadjustedNormalizationPlan::from_bounded_parameters(1.0, -3, 3, &[1.0, 0.0, 0.5])
            .map_err(show)?,
    );
    let mut random =
        WorldRandomState::new(-7, DimensionScope::Overworld, false, vec![definition], 0)
            .map_err(show)?;
    let mut work = WorkCredits {
        resource_hashes: 16,
        construction: ConstructionCredits {
            parent_draws: 128,
            child_draws: 32768,
            named_hashes: 128,
        },
    };
    let program = DensityProgram::new(
        &[DensityNode::Noise {
            key,
            xz_scale: 1.0,
            y_scale: 1.0,
        }],
        0,
    )
    .map_err(show)?;
    let mut bound = program.bind(&mut random, &mut work).map_err(show)?;
    let west =
        sample_normal_corners(&mut bound, ChunkPos { x: -1, z: 0 }, limits()).map_err(show)?;
    let east =
        sample_normal_corners(&mut bound, ChunkPos { x: 0, z: 0 }, limits()).map_err(show)?;
    let mut distinct = false;
    for z in 0..5usize {
        for x in 0..5usize {
            for y in 0..49usize {
                let point = west
                    .corners
                    .corner_coordinate(x as u8, y as u8, z as u8)
                    .ok_or("coordinate")?;
                let index = y + (x + z * 5) * 49;
                let actual = west.corners.values()[index];
                assert_eq!(
                    actual.to_bits(),
                    bound.sample(point, 1).map_err(show)?.value.to_bits()
                );
                distinct |= actual.to_bits() != west.corners.values()[0].to_bits();
                if x == 4 {
                    assert_eq!(
                        actual.to_bits(),
                        east.corners.values()[y + z * 5 * 49].to_bits()
                    );
                }
            }
        }
    }
    assert!(distinct);
    Ok(())
}

#[test]
fn budgets_and_coordinate_overflow_refuse_without_returning_partial_field() -> Result<(), String> {
    let program = DensityProgram::new(&[DensityNode::Constant(1.0)], 0).map_err(show)?;
    let mut random = state()?;
    let mut work = credits();
    let mut bound = program.bind(&mut random, &mut work).map_err(show)?;
    assert!(matches!(
        sample_normal_corners(
            &mut bound,
            ChunkPos { x: 0, z: 0 },
            CornerLimits {
                maximum_samples: 1224,
                ..limits()
            }
        ),
        Err(CornerError::SampleLimit)
    ));
    assert!(matches!(
        sample_normal_corners(
            &mut bound,
            ChunkPos { x: 0, z: 0 },
            CornerLimits {
                maximum_live_payload_bytes: 9799,
                ..limits()
            }
        ),
        Err(CornerError::StorageLimit)
    ));
    assert!(matches!(
        sample_normal_corners(&mut bound, ChunkPos { x: i32::MAX, z: 0 }, limits()),
        Err(CornerError::CoordinateOverflow)
    ));
    assert!(matches!(
        sample_normal_corners(
            &mut bound,
            ChunkPos { x: 0, z: 0 },
            CornerLimits {
                maximum_node_visits: 1224,
                ..limits()
            }
        ),
        Err(CornerError::Density(_))
    ));
    Ok(())
}
