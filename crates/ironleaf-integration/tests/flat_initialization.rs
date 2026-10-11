//! Fictional caller context/mappings exercise the original pure staging wrapper.
use ironleaf_integration::{
    flat_initialization::{FlatContext, MappedFlatError, initialize_mapped_flat_chunk},
    section_projection::{MapLimits, StateMapping, StateRegistryMap},
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::flat::{FlatCredits, FlatError, FlatLimits, FlatSpec};

const CONTEXT: FlatContext = FlatContext {
    dimension_id: 4,
    biome_id: 9,
    minimum_y: -8,
    maximum_y: 7,
};
const LIMITS: FlatLimits = FlatLimits {
    maximum_cells: 4096,
    maximum_entries: 4096,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn spec(height: u8) -> FlatSpec {
    FlatSpec {
        position: ChunkPos { x: -1, z: 0 },
        base_y: -8,
        height,
        default_state: BlockState(20),
        fill_state: BlockState(30),
    }
}
fn credits() -> FlatCredits {
    FlatCredits {
        cells: 4096,
        entries: 4096,
    }
}
fn map(entries: &[(u32, i32)]) -> Result<StateRegistryMap, String> {
    let entries: Vec<_> = entries
        .iter()
        .map(|(state, external_id)| StateMapping {
            state: BlockState(*state),
            external_id: *external_id,
        })
        .collect();
    StateRegistryMap::new(
        &entries,
        MapLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)
}

#[test]
fn full_slab_retains_context_and_mapping_custody() -> Result<(), String> {
    let mapping = map(&[(20, 2), (30, 5)])?;
    let mut budget = credits();
    let staged = initialize_mapped_flat_chunk(spec(16), CONTEXT, &mapping, LIMITS, &mut budget)
        .map_err(show)?;
    assert_eq!(staged.context(), CONTEXT);
    assert_eq!(staged.cells(), 4096);
    assert_eq!(staged.default_id().value(), 2);
    assert_eq!(staged.fill_id().value(), 5);
    assert_eq!(staged.snapshot().entries.len(), 4096);
    assert_eq!(
        budget,
        FlatCredits {
            cells: 0,
            entries: 0
        }
    );
    let (output, context, retained_map) = staged.into_parts();
    assert_eq!(context, CONTEXT);
    assert_eq!(output.snapshot.position, spec(16).position);
    assert!(std::ptr::eq(retained_map, &mapping));
    Ok(())
}

#[test]
fn aliases_and_empty_slabs_still_require_explicit_mappings() -> Result<(), String> {
    let mapping = map(&[(20, 5), (30, 5)])?;
    let mut budget = credits();
    let distinct = initialize_mapped_flat_chunk(spec(1), CONTEXT, &mapping, LIMITS, &mut budget)
        .map_err(show)?;
    // Destination aliases do not collapse distinct internal state entries.
    assert_eq!(distinct.snapshot().entries.len(), 256);
    assert_eq!(distinct.default_id(), distinct.fill_id());
    let alias = FlatSpec {
        fill_state: BlockState(20),
        ..spec(16)
    };
    let staged = initialize_mapped_flat_chunk(alias, CONTEXT, &mapping, LIMITS, &mut credits())
        .map_err(show)?;
    assert!(staged.snapshot().entries.is_empty());
    assert_eq!(staged.cells(), 4096);
    let empty = initialize_mapped_flat_chunk(spec(0), CONTEXT, &mapping, LIMITS, &mut credits())
        .map_err(show)?;
    assert!(empty.snapshot().entries.is_empty());
    let incomplete = map(&[(20, 2)])?;
    let mut unchanged = credits();
    assert!(matches!(
        initialize_mapped_flat_chunk(spec(0), CONTEXT, &incomplete, LIMITS, &mut unchanged),
        Err(MappedFlatError::UnmappedState(BlockState(30)))
    ));
    assert_eq!(unchanged, credits());
    let missing_default = map(&[(30, 5)])?;
    assert!(matches!(
        initialize_mapped_flat_chunk(spec(1), CONTEXT, &missing_default, LIMITS, &mut unchanged),
        Err(MappedFlatError::UnmappedState(BlockState(20)))
    ));
    assert_eq!(unchanged, credits());
    Ok(())
}

#[test]
fn invalid_context_dimension_and_primitive_errors_preserve_credits() -> Result<(), String> {
    let mapping = map(&[(20, 2), (30, 5)])?;
    for context in [
        FlatContext {
            dimension_id: -1,
            ..CONTEXT
        },
        FlatContext {
            biome_id: -1,
            ..CONTEXT
        },
        FlatContext {
            minimum_y: 8,
            ..CONTEXT
        },
    ] {
        let mut budget = credits();
        assert!(matches!(
            initialize_mapped_flat_chunk(spec(1), context, &mapping, LIMITS, &mut budget),
            Err(MappedFlatError::InvalidContext)
        ));
        assert_eq!(budget, credits());
    }
    for invalid in [
        FlatSpec {
            base_y: -9,
            ..spec(1)
        },
        FlatSpec {
            base_y: 7,
            ..spec(2)
        },
        FlatSpec {
            base_y: 8,
            ..spec(0)
        },
    ] {
        let mut budget = credits();
        assert!(matches!(
            initialize_mapped_flat_chunk(invalid, CONTEXT, &mapping, LIMITS, &mut budget),
            Err(MappedFlatError::OutsideDimension)
        ));
        assert_eq!(budget, credits());
    }
    for (input, limits, expected) in [
        (spec(17), LIMITS, FlatError::InvalidHeight),
        (
            FlatSpec {
                position: ChunkPos { x: i32::MAX, z: 0 },
                ..spec(1)
            },
            LIMITS,
            FlatError::CoordinateOverflow,
        ),
        (
            spec(1),
            FlatLimits {
                maximum_entries: 255,
                ..LIMITS
            },
            FlatError::EntryLimit,
        ),
    ] {
        let mut budget = credits();
        assert!(
            matches!(initialize_mapped_flat_chunk(input, CONTEXT, &mapping, limits, &mut budget), Err(MappedFlatError::Flat(actual)) if actual == expected)
        );
        assert_eq!(budget, credits());
    }
    let mut depleted = FlatCredits {
        cells: 255,
        entries: 4096,
    };
    assert!(matches!(
        initialize_mapped_flat_chunk(spec(1), CONTEXT, &mapping, LIMITS, &mut depleted),
        Err(MappedFlatError::Flat(FlatError::WorkLimit))
    ));
    assert_eq!(
        depleted,
        FlatCredits {
            cells: 255,
            entries: 4096
        }
    );
    assert!(map(&[(20, -1)]).is_err());
    Ok(())
}

#[test]
fn checked_y_endpoint_and_single_cell_height_boundary() -> Result<(), String> {
    let mapping = map(&[(20, 2), (30, 5)])?;
    let context = FlatContext {
        minimum_y: i32::MIN,
        maximum_y: i32::MAX,
        ..CONTEXT
    };
    let mut budget = credits();
    let overflow = FlatSpec {
        base_y: i32::MAX,
        ..spec(2)
    };
    assert!(matches!(
        initialize_mapped_flat_chunk(overflow, context, &mapping, LIMITS, &mut budget),
        Err(MappedFlatError::Flat(FlatError::CoordinateOverflow))
    ));
    assert_eq!(budget, credits());
    let endpoint = FlatSpec {
        base_y: i32::MAX,
        ..spec(1)
    };
    let staged = initialize_mapped_flat_chunk(endpoint, context, &mapping, LIMITS, &mut budget)
        .map_err(show)?;
    assert_eq!(staged.cells(), 256);
    assert!(
        staged
            .snapshot()
            .entries
            .iter()
            .all(|(position, _)| position.y == i32::MAX)
    );
    Ok(())
}
