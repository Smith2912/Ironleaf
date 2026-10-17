//! Original fictional inputs, no game data or authenticated survival claim.
use ironleaf_integration::{
    flat_initialization::{FlatContext, MappedFlatError},
    section_projection::{MapLimits, StateMapping, StateRegistryMap},
    survival_slice::{
        STARTER_ITEMS, SurvivalSliceError, check_survival_boundary, initialize_survival_slice,
    },
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::inventory::ItemId;
use ironleaf_world::flat::{FlatCredits, FlatError, FlatLimits, FlatSpec};

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 3,
        biome_id: 5,
        minimum_y: -8,
        maximum_y: 20,
    }
}
fn spec() -> FlatSpec {
    FlatSpec {
        position: ChunkPos { x: -1, z: 1 },
        base_y: -8,
        height: 2,
        default_state: BlockState(101),
        fill_state: BlockState(202),
    }
}
fn limits() -> FlatLimits {
    FlatLimits {
        maximum_cells: 4096,
        maximum_entries: 4096,
    }
}
fn credits() -> FlatCredits {
    FlatCredits {
        cells: 4096,
        entries: 4096,
    }
}
fn mapping(fill: i32) -> Result<StateRegistryMap, String> {
    StateRegistryMap::new(
        &[
            StateMapping {
                state: BlockState(101),
                external_id: 17,
            },
            StateMapping {
                state: BlockState(202),
                external_id: fill,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)
}

#[test]
fn initializes_actual_editor_and_actor_with_eight_items_and_default_headroom() -> Result<(), String>
{
    let map = mapping(29)?;
    let mut budget = credits();
    let (editor, actor) =
        initialize_survival_slice(spec(), context(), &map, ItemId(303), limits(), &mut budget)
            .map_err(show)?;
    assert_eq!(
        actor.position,
        BlockPos {
            x: -8,
            y: -6,
            z: 24
        }
    );
    assert_eq!(actor.inventory.slots().len(), 1);
    let stack = actor.inventory.slots()[0].ok_or("starter stack")?;
    assert_eq!(stack.item(), ItemId(303));
    assert_eq!(stack.count(), STARTER_ITEMS);
    assert_eq!(actor.inventory.max_count(), 8);
    assert_eq!(editor.position(), spec().position);
    assert!(editor.is_dirty());
    assert_eq!(editor.persisted_generation(), None);
    let checkpoint = editor.prepare_checkpoint().map_err(show)?;
    assert_eq!(checkpoint.snapshot().entries.len(), 512);
    assert!(
        checkpoint
            .snapshot()
            .entries
            .iter()
            .all(|(position, state)| (position.y == -8 || position.y == -7)
                && *state == BlockState(202))
    );
    assert_eq!(
        editor
            .block(BlockPos {
                y: -7,
                ..actor.position
            })
            .map_err(show)?,
        BlockState(202)
    );
    for y in [-6, -5] {
        assert_eq!(
            editor
                .block(BlockPos {
                    y,
                    ..actor.position
                })
                .map_err(show)?,
            BlockState(101)
        );
    }
    assert_eq!(
        budget,
        FlatCredits {
            cells: 3584,
            entries: 3584
        }
    );
    Ok(())
}

#[test]
fn initializer_refuses_empty_alias_unmapped_and_quotas_without_credit_changes() -> Result<(), String>
{
    let map = mapping(29)?;
    let alias = mapping(17)?;
    let missing = StateRegistryMap::new(&[], MapLimits { maximum_entries: 0 }).map_err(show)?;
    for (input, selected, policy, expected) in [
        (
            FlatSpec {
                height: 0,
                ..spec()
            },
            &map,
            limits(),
            SurvivalSliceError::EmptySlab,
        ),
        (
            FlatSpec {
                fill_state: BlockState(101),
                ..spec()
            },
            &map,
            limits(),
            SurvivalSliceError::AliasedStates,
        ),
        (spec(), &alias, limits(), SurvivalSliceError::AliasedStates),
        (
            spec(),
            &missing,
            limits(),
            SurvivalSliceError::Flat(MappedFlatError::UnmappedState(BlockState(101))),
        ),
        (
            FlatSpec {
                height: 17,
                ..spec()
            },
            &map,
            limits(),
            SurvivalSliceError::Flat(MappedFlatError::Flat(FlatError::InvalidHeight)),
        ),
        (
            spec(),
            &map,
            FlatLimits {
                maximum_entries: 511,
                ..limits()
            },
            SurvivalSliceError::Flat(MappedFlatError::Flat(FlatError::EntryLimit)),
        ),
        (
            spec(),
            &map,
            FlatLimits {
                maximum_cells: 4097,
                ..limits()
            },
            SurvivalSliceError::Flat(MappedFlatError::Flat(FlatError::InvalidLimits)),
        ),
        (
            spec(),
            &map,
            FlatLimits {
                maximum_entries: 519,
                ..limits()
            },
            SurvivalSliceError::PlacementCapacity,
        ),
        (
            FlatSpec {
                height: 16,
                ..spec()
            },
            &map,
            limits(),
            SurvivalSliceError::PlacementCapacity,
        ),
    ] {
        let mut budget = credits();
        assert_eq!(
            initialize_survival_slice(input, context(), selected, ItemId(303), policy, &mut budget)
                .err(),
            Some(expected)
        );
        assert_eq!(budget, credits());
    }
    let mut budget = FlatCredits {
        cells: 511,
        entries: 4096,
    };
    let before = budget;
    assert_eq!(
        initialize_survival_slice(spec(), context(), &map, ItemId(303), limits(), &mut budget)
            .err(),
        Some(SurvivalSliceError::Flat(MappedFlatError::Flat(
            FlatError::WorkLimit
        )))
    );
    assert_eq!(budget, before);
    Ok(())
}

#[test]
fn boundary_rejects_chunk_crossing_and_exact_feet_head_vertical_edges() {
    let chunk = spec().position;
    let allowed = BlockPos {
        x: -16,
        y: 19,
        z: 31,
    };
    assert_eq!(check_survival_boundary(chunk, context(), allowed), Ok(()));
    for target in [
        BlockPos { x: -17, ..allowed },
        BlockPos { x: 0, ..allowed },
        BlockPos { z: 15, ..allowed },
        BlockPos { z: 32, ..allowed },
    ] {
        assert_eq!(
            check_survival_boundary(chunk, context(), target),
            Err(SurvivalSliceError::OutsideChunk)
        );
    }
    for y in [-9, 20] {
        assert_eq!(
            check_survival_boundary(chunk, context(), BlockPos { y, ..allowed }),
            Err(SurvivalSliceError::OutsideDimension)
        );
    }
    assert_eq!(
        check_survival_boundary(chunk, context(), BlockPos { y: -8, ..allowed }),
        Ok(())
    );
    assert_eq!(
        check_survival_boundary(
            chunk,
            context(),
            BlockPos {
                y: i32::MAX,
                ..allowed
            }
        ),
        Err(SurvivalSliceError::CoordinateOverflow)
    );
}

#[test]
fn initializer_checked_endpoints_and_headroom_refuse_before_debit() -> Result<(), String> {
    let map = mapping(29)?;
    for (input, ctx, expected) in [
        (
            spec(),
            FlatContext {
                maximum_y: -6,
                ..context()
            },
            SurvivalSliceError::OutsideDimension,
        ),
        (
            spec(),
            FlatContext {
                dimension_id: -1,
                ..context()
            },
            SurvivalSliceError::InvalidContext,
        ),
        (
            FlatSpec {
                base_y: i32::MAX,
                ..spec()
            },
            context(),
            SurvivalSliceError::CoordinateOverflow,
        ),
        (
            FlatSpec {
                position: ChunkPos { x: 134217728, z: 0 },
                ..spec()
            },
            context(),
            SurvivalSliceError::CoordinateOverflow,
        ),
    ] {
        let mut budget = credits();
        assert_eq!(
            initialize_survival_slice(input, ctx, &map, ItemId(303), limits(), &mut budget).err(),
            Some(expected)
        );
        assert_eq!(budget, credits());
    }
    let input = FlatSpec {
        position: ChunkPos {
            x: -134217728,
            z: 134217727,
        },
        height: 15,
        ..spec()
    };
    let mut budget = credits();
    let (editor, actor) = initialize_survival_slice(
        input,
        context(),
        &map,
        ItemId(u32::MAX),
        limits(),
        &mut budget,
    )
    .map_err(show)?;
    assert_eq!(
        actor.position,
        BlockPos {
            x: i32::MIN + 8,
            y: 7,
            z: i32::MAX - 7
        }
    );
    assert_eq!(
        editor
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .entries
            .len(),
        3840
    );
    assert_eq!(
        budget,
        FlatCredits {
            cells: 256,
            entries: 256
        }
    );
    Ok(())
}

#[test]
fn one_layer_reserves_exactly_eight_additional_sparse_entries() -> Result<(), String> {
    let map = mapping(29)?;
    let input = FlatSpec {
        base_y: 0,
        height: 1,
        ..spec()
    };
    let policy = FlatLimits {
        maximum_entries: 264,
        ..limits()
    };
    let (mut editor, actor) =
        initialize_survival_slice(input, context(), &map, ItemId(303), policy, &mut credits())
            .map_err(show)?;
    assert_eq!(actor.position.y, 1);
    // Exercise editor capacity only; these are trusted model edits, not item-debit
    // transactions or accepted Java placement packets.
    for local_x in 0..8 {
        let target = BlockPos {
            x: -16 + local_x,
            y: 1,
            z: 16,
        };
        check_survival_boundary(input.position, context(), target).map_err(show)?;
        let event = editor
            .apply(ironleaf_sim::BlockCommand {
                position: target,
                expected: input.default_state,
                replacement: input.fill_state,
            })
            .map_err(show)?;
        assert_eq!(
            event.outcome,
            ironleaf_sim::BlockOutcome::Applied {
                previous: input.default_state,
                current: input.fill_state
            }
        );
    }
    assert_eq!(
        editor
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .entries
            .len(),
        264
    );
    assert_eq!(editor.revision(), 8);
    let mut budget = credits();
    assert_eq!(
        initialize_survival_slice(
            input,
            context(),
            &map,
            ItemId(303),
            FlatLimits {
                maximum_entries: 263,
                ..policy
            },
            &mut budget
        )
        .err(),
        Some(SurvivalSliceError::PlacementCapacity)
    );
    assert_eq!(budget, credits());
    Ok(())
}
