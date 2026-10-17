//! Original pure editor/mapping fixtures; no wire, filesystem or authentication.
use ironleaf_integration::{
    edit_owner::ChunkEditor,
    editor_section_projection::project_editor_section,
    section_projection::{
        MapLimits, ProjectionCredits, ProjectionError, ProjectionLimits, StateMapping,
        StateRegistryMap,
    },
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::BlockCommand;
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

const CHUNK: ChunkPos = ChunkPos { x: -1, z: -1 };
const DEFAULT: BlockState = BlockState(u32::MAX);
const OTHER: BlockState = BlockState(701);
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn snapshot(chunk: ChunkPos) -> ChunkSnapshot {
    ChunkSnapshot {
        position: chunk,
        default_state: DEFAULT,
        entries: vec![],
    }
}
fn editor(chunk: ChunkPos) -> Result<ChunkEditor, String> {
    ChunkEditor::new(snapshot(chunk), 16).map_err(show)
}
fn map(entries: &[StateMapping]) -> Result<StateRegistryMap, String> {
    StateRegistryMap::new(
        entries,
        MapLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)
}
fn default_map() -> Result<StateRegistryMap, String> {
    map(&[StateMapping {
        state: DEFAULT,
        external_id: i32::MAX,
    }])
}
fn limits() -> ProjectionLimits {
    ProjectionLimits {
        maximum_cells: 4096,
        maximum_comparisons: 16_777_216,
    }
}
fn credits() -> ProjectionCredits {
    ProjectionCredits {
        cells: 4096,
        comparisons: 16_777_216,
    }
}
fn change(editor: &mut ChunkEditor, position: BlockPos) -> Result<(), String> {
    editor
        .apply(BlockCommand {
            position,
            expected: DEFAULT,
            replacement: OTHER,
        })
        .map_err(show)?;
    Ok(())
}

#[test]
fn dirty_editor_literal_axis_layout_preserves_source_and_exact_credit_debit() -> Result<(), String>
{
    let mut owner = editor(CHUNK)?;
    for position in [
        BlockPos {
            x: -15,
            y: -7,
            z: -16,
        },
        BlockPos {
            x: -16,
            y: -7,
            z: -15,
        },
        BlockPos {
            x: -16,
            y: -6,
            z: -16,
        },
        BlockPos { x: -1, y: 8, z: -1 },
    ] {
        change(&mut owner, position)?;
    }
    let before = owner.prepare_checkpoint().map_err(show)?;
    let mapping = map(&[
        StateMapping {
            state: DEFAULT,
            external_id: i32::MAX,
        },
        StateMapping {
            state: OTHER,
            external_id: 37,
        },
    ])?;
    let mut work = ProjectionCredits {
        cells: 4096,
        comparisons: 8192,
    };
    let result = project_editor_section(&owner, &mapping, -7, limits(), &mut work).map_err(show)?;
    assert_eq!(result.cells().len(), 4096);
    for (index, cell) in result.cells().iter().enumerate() {
        assert_eq!(
            cell.value(),
            if [1, 16, 256, 4095].contains(&index) {
                37
            } else {
                i32::MAX
            }
        );
    }
    assert_eq!(
        (
            result.chunk(),
            result.base_y(),
            result.chunk_revision(),
            result.persisted_generation()
        ),
        (CHUNK, -7, 4, None)
    );
    assert_eq!(
        work,
        ProjectionCredits {
            cells: 0,
            comparisons: 0
        }
    );
    assert!(owner.is_dirty());
    assert_eq!(owner.prepare_checkpoint().map_err(show)?, before);
    assert_eq!(
        project_editor_section(&owner, &mapping, -7, limits(), &mut work).err(),
        Some(ProjectionError::WorkLimit)
    );
    assert_eq!(
        work,
        ProjectionCredits {
            cells: 0,
            comparisons: 0
        }
    );
    Ok(())
}

#[test]
fn missing_default_empty_map_and_last_cell_leave_all_credits_and_editor_unchanged()
-> Result<(), String> {
    let mut owner = editor(CHUNK)?;
    change(
        &mut owner,
        BlockPos {
            x: -1,
            y: 15,
            z: -1,
        },
    )?;
    let before = owner.prepare_checkpoint().map_err(show)?;
    let missing_default = map(&[StateMapping {
        state: OTHER,
        external_id: 1,
    }])?;
    let missing_last = default_map()?;
    let empty = map(&[])?;
    for (mapping, expected) in [
        (&missing_default, DEFAULT),
        (&missing_last, OTHER),
        (&empty, DEFAULT),
    ] {
        let mut work = credits();
        assert_eq!(
            project_editor_section(&owner, mapping, 0, limits(), &mut work).err(),
            Some(ProjectionError::UnmappedState(expected))
        );
        assert_eq!(work, credits());
        assert_eq!(owner.prepare_checkpoint().map_err(show)?, before);
    }
    Ok(())
}

#[test]
fn policy_and_independent_credit_limits_fail_without_debit() -> Result<(), String> {
    let owner = editor(CHUNK)?;
    let mapping = default_map()?;
    for (policy, expected) in [
        (
            ProjectionLimits {
                maximum_cells: 4097,
                ..limits()
            },
            ProjectionError::InvalidLimits,
        ),
        (
            ProjectionLimits {
                maximum_comparisons: 16_777_217,
                ..limits()
            },
            ProjectionError::InvalidLimits,
        ),
        (
            ProjectionLimits {
                maximum_cells: 4095,
                ..limits()
            },
            ProjectionError::CellLimit,
        ),
        (
            ProjectionLimits {
                maximum_comparisons: 4095,
                ..limits()
            },
            ProjectionError::ComparisonLimit,
        ),
    ] {
        let mut work = credits();
        assert_eq!(
            project_editor_section(&owner, &mapping, 0, policy, &mut work).err(),
            Some(expected)
        );
        assert_eq!(work, credits());
    }
    for mut work in [
        ProjectionCredits {
            cells: 4095,
            comparisons: 4096,
        },
        ProjectionCredits {
            cells: 4096,
            comparisons: 4095,
        },
    ] {
        let before = work;
        assert_eq!(
            project_editor_section(&owner, &mapping, 0, limits(), &mut work).err(),
            Some(ProjectionError::WorkLimit)
        );
        assert_eq!(work, before);
    }
    let mut exact = ProjectionCredits {
        cells: 4096,
        comparisons: 4096,
    };
    let result = project_editor_section(
        &owner,
        &mapping,
        0,
        ProjectionLimits {
            maximum_cells: 4096,
            maximum_comparisons: 4096,
        },
        &mut exact,
    )
    .map_err(show)?;
    assert!(result.cells().iter().all(|cell| cell.value() == i32::MAX));
    assert_eq!(
        exact,
        ProjectionCredits {
            cells: 0,
            comparisons: 0
        }
    );
    Ok(())
}

#[test]
fn signed_global_endpoints_and_adjacent_overflows_are_exact() -> Result<(), String> {
    let mapping = default_map()?;
    let extreme = ChunkPos {
        x: i32::MIN / 16,
        z: i32::MAX / 16,
    };
    let owner = editor(extreme)?;
    for base_y in [i32::MIN, i32::MAX - 15] {
        let result = project_editor_section(&owner, &mapping, base_y, limits(), &mut credits())
            .map_err(show)?;
        assert_eq!(result.chunk(), extreme);
        assert_eq!(result.base_y(), base_y);
        assert_eq!(result.cells().len(), 4096);
        assert!(result.cells().iter().all(|cell| cell.value() == i32::MAX));
    }
    for (chunk, base_y) in [
        (
            ChunkPos {
                x: i32::MIN / 16 - 1,
                z: 0,
            },
            0,
        ),
        (
            ChunkPos {
                x: i32::MAX / 16 + 1,
                z: 0,
            },
            0,
        ),
        (
            ChunkPos {
                x: 0,
                z: i32::MIN / 16 - 1,
            },
            0,
        ),
        (
            ChunkPos {
                x: 0,
                z: i32::MAX / 16 + 1,
            },
            0,
        ),
        (CHUNK, i32::MAX - 14),
    ] {
        let owner = editor(chunk)?;
        let mut work = credits();
        assert_eq!(
            project_editor_section(&owner, &mapping, base_y, limits(), &mut work).err(),
            Some(ProjectionError::CoordinateOverflow)
        );
        assert_eq!(work, credits());
        assert_eq!(owner.revision(), 0);
    }
    Ok(())
}

#[test]
fn copied_mapping_aliases_and_outside_band_states_remain_explicit() -> Result<(), String> {
    let mut source = [
        StateMapping {
            state: DEFAULT,
            external_id: 5,
        },
        StateMapping {
            state: OTHER,
            external_id: 5,
        },
    ];
    let mapping = map(&source)?;
    source[0].external_id = 99;
    assert_eq!(source[0].external_id, 99);
    let mut owner = editor(CHUNK)?;
    change(
        &mut owner,
        BlockPos {
            x: -16,
            y: 0,
            z: -16,
        },
    )?;
    let result =
        project_editor_section(&owner, &mapping, 0, limits(), &mut credits()).map_err(show)?;
    assert!(result.cells().iter().all(|cell| cell.value() == 5));
    let mut outside = snapshot(CHUNK);
    outside
        .entries
        .push((LocalBlockPos { x: 0, y: 16, z: 0 }, OTHER));
    let owner = ChunkEditor::new(outside, 1).map_err(show)?;
    let mapping = default_map()?;
    let result =
        project_editor_section(&owner, &mapping, 0, limits(), &mut credits()).map_err(show)?;
    assert!(result.cells().iter().all(|cell| cell.value() == i32::MAX));
    Ok(())
}

#[test]
fn stored_generation_is_metadata_even_after_dirty_edits_and_reload_resets_revision()
-> Result<(), String> {
    let mut owner = ChunkEditor::from_stored(snapshot(CHUNK), 9, 1).map_err(show)?;
    let mapping = map(&[
        StateMapping {
            state: DEFAULT,
            external_id: 1,
        },
        StateMapping {
            state: OTHER,
            external_id: 2,
        },
    ])?;
    let result =
        project_editor_section(&owner, &mapping, 0, limits(), &mut credits()).map_err(show)?;
    assert_eq!(
        (result.chunk_revision(), result.persisted_generation()),
        (0, Some(9))
    );
    assert!(!owner.is_dirty());
    drop(result);
    change(
        &mut owner,
        BlockPos {
            x: -16,
            y: 0,
            z: -16,
        },
    )?;
    let before = owner.prepare_checkpoint().map_err(show)?;
    let result =
        project_editor_section(&owner, &mapping, 0, limits(), &mut credits()).map_err(show)?;
    assert_eq!(
        (result.chunk_revision(), result.persisted_generation()),
        (1, Some(9))
    );
    assert_eq!(result.cells()[0].value(), 2);
    assert!(owner.is_dirty());
    assert_eq!(owner.prepare_checkpoint().map_err(show)?, before);
    let reloaded = ChunkEditor::from_stored(before.snapshot().clone(), 10, 1).map_err(show)?;
    let result =
        project_editor_section(&reloaded, &mapping, 0, limits(), &mut credits()).map_err(show)?;
    assert_eq!(
        (result.chunk_revision(), result.persisted_generation()),
        (0, Some(10))
    );
    assert_eq!(result.cells()[0].value(), 2);
    assert!(!reloaded.is_dirty());
    Ok(())
}
