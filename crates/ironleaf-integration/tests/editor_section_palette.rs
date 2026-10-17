//! Original logical editor projection/palette fixtures; no game wire or file claims.
use ironleaf_integration::{
    edit_owner::ChunkEditor, editor_section_projection::project_editor_section, section_palette::*,
    section_projection::*,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{BlockCommand, BlockOutcome};
use ironleaf_world::ChunkSnapshot;

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn editor() -> Result<ChunkEditor, String> {
    // This is caller-supplied original stored input, not host durability evidence.
    ChunkEditor::from_stored(
        ChunkSnapshot {
            position: ChunkPos { x: -1, z: 1 },
            default_state: BlockState(0),
            entries: vec![],
        },
        7,
        4096,
    )
    .map_err(show)
}
fn position(index: usize) -> BlockPos {
    BlockPos {
        x: -16 + (index % 16) as i32,
        y: -8 + (index / 256) as i32,
        z: 16 + ((index / 16) % 16) as i32,
    }
}
fn change(editor: &mut ChunkEditor, index: usize, state: u32) -> Result<(), String> {
    let event = editor
        .apply(BlockCommand {
            position: position(index),
            expected: BlockState(0),
            replacement: BlockState(state),
        })
        .map_err(show)?;
    assert!(
        matches!(event.outcome, BlockOutcome::Applied { previous: BlockState(0), current } if current == BlockState(state))
    );
    Ok(())
}
fn map(entries: &[(u32, i32)]) -> Result<StateRegistryMap, String> {
    let entries: Vec<_> = entries
        .iter()
        .map(|&(state, external_id)| StateMapping {
            state: BlockState(state),
            external_id,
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
fn projection_limits() -> ProjectionLimits {
    ProjectionLimits {
        maximum_cells: 4096,
        maximum_comparisons: 16_777_216,
    }
}
fn projection_credits() -> ProjectionCredits {
    ProjectionCredits {
        cells: 4096,
        comparisons: 16_777_216,
    }
}
fn limits() -> PaletteLimits {
    PaletteLimits {
        maximum_cells: 4096,
        maximum_palette_entries: 4096,
        maximum_words: 820,
        maximum_comparisons: 16_777_216,
    }
}
fn credits() -> PaletteCredits {
    PaletteCredits {
        cells: 4096,
        comparisons: 16_777_216,
        words: 820,
    }
}

#[test]
fn uniform_editor_projection_retains_original_minimum_one_bit_and_custody() -> Result<(), String> {
    let editor = editor()?;
    let mapping = map(&[(0, i32::MAX)])?;
    let before = editor.prepare_checkpoint().map_err(show)?;
    let projection = project_editor_section(
        &editor,
        &mapping,
        -8,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    assert_eq!(
        (
            projection.chunk_revision(),
            projection.persisted_generation()
        ),
        (0, Some(7))
    );
    let mut work = credits();
    let packed = build_editor_section_palette(&projection, limits(), &mut work).map_err(show)?;
    assert_eq!(
        (
            packed.bits(),
            packed.entries_per_word(),
            packed.cell_count()
        ),
        (1, 64, 4096)
    );
    assert_eq!(packed.palette().len(), 1);
    assert_eq!(packed.palette()[0].value(), i32::MAX);
    assert_eq!(packed.words(), &[0_u64; 64]);
    assert_eq!(
        packed.cell(4095).map(ProjectedStateId::value),
        Some(i32::MAX)
    );
    assert_eq!(packed.cell(4096), None);
    assert_eq!(packed.cell(usize::MAX), None);
    assert_eq!(
        work,
        PaletteCredits {
            cells: 0,
            comparisons: 0,
            words: 0
        }
    );
    assert_eq!(editor.prepare_checkpoint().map_err(show)?, before);
    assert!(!editor.is_dirty());
    Ok(())
}

#[test]
fn editor_axis_cells_and_first_occurrence_order_are_logical_not_wire_order() -> Result<(), String> {
    let mut editor = editor()?;
    // Change y, z, x in reverse projection order; map order is also unrelated.
    change(&mut editor, 256, 3)?;
    change(&mut editor, 16, 2)?;
    change(&mut editor, 1, 1)?;
    let mapping = map(&[(3, 3), (2, 5), (0, 90), (1, 70)])?;
    let before = editor.prepare_checkpoint().map_err(show)?;
    let projection = project_editor_section(
        &editor,
        &mapping,
        -8,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    assert_eq!(projection.chunk_revision(), 3);
    let packed =
        build_editor_section_palette(&projection, limits(), &mut credits()).map_err(show)?;
    assert_eq!(
        packed
            .palette()
            .iter()
            .map(|id| id.value())
            .collect::<Vec<_>>(),
        [90, 70, 5, 3]
    );
    assert_eq!(
        (
            packed.bits(),
            packed.entries_per_word(),
            packed.words().len()
        ),
        (2, 32, 128)
    );
    assert_eq!(packed.words()[0], 4 | (2_u64 << 32));
    assert_eq!(packed.words()[8], 3);
    for (index, id) in [(0, 90), (1, 70), (16, 5), (256, 3), (4095, 90)] {
        assert_eq!(packed.cell(index).map(ProjectedStateId::value), Some(id));
    }
    for index in 0..4096 {
        assert_eq!(packed.cell(index), Some(projection.cells()[index]));
    }
    assert_eq!(editor.prepare_checkpoint().map_err(show)?, before);
    assert_eq!(editor.persisted_generation(), Some(7));
    assert!(editor.is_dirty());
    Ok(())
}

#[test]
fn editor_three_bit_lanes_do_not_cross_words_and_padding_stays_zero() -> Result<(), String> {
    let mut editor = editor()?;
    for (index, state) in [
        (1, 1),
        (2, 2),
        (3, 3),
        (4, 4),
        (20, 1),
        (21, 2),
        (22, 4),
        (4095, 3),
    ] {
        change(&mut editor, index, state)?;
    }
    let mapping = map(&[(0, 100), (1, 101), (2, 102), (3, 103), (4, 104)])?;
    let projection = project_editor_section(
        &editor,
        &mapping,
        -8,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    let packed =
        build_editor_section_palette(&projection, limits(), &mut credits()).map_err(show)?;
    assert_eq!(
        (
            packed.bits(),
            packed.entries_per_word(),
            packed.words().len()
        ),
        (3, 21, 196)
    );
    assert_eq!(packed.words()[0], 18056 | (1_u64 << 60));
    assert_eq!(packed.words()[1], 34);
    assert_eq!(packed.words()[195], 3); // Cell4095 starts the final word at lane0.
    assert!(packed.words().iter().all(|&word| word >> 63 == 0));
    for index in 0..4096 {
        assert_eq!(packed.cell(index), Some(projection.cells()[index]));
    }
    Ok(())
}

#[test]
fn editor_palette_caps_and_shared_credits_preserve_projection_and_editor() -> Result<(), String> {
    let editor = editor()?;
    let mapping = map(&[(0, 1)])?;
    let before = editor.prepare_checkpoint().map_err(show)?;
    let projection = project_editor_section(
        &editor,
        &mapping,
        -8,
        projection_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    for (policy, error) in [
        (
            PaletteLimits {
                maximum_cells: 4097,
                ..limits()
            },
            PaletteError::InvalidLimits,
        ),
        (
            PaletteLimits {
                maximum_palette_entries: 4097,
                ..limits()
            },
            PaletteError::InvalidLimits,
        ),
        (
            PaletteLimits {
                maximum_words: 821,
                ..limits()
            },
            PaletteError::InvalidLimits,
        ),
        (
            PaletteLimits {
                maximum_comparisons: 16_777_217,
                ..limits()
            },
            PaletteError::InvalidLimits,
        ),
        (
            PaletteLimits {
                maximum_cells: 4095,
                ..limits()
            },
            PaletteError::CellLimit,
        ),
        (
            PaletteLimits {
                maximum_palette_entries: 4095,
                ..limits()
            },
            PaletteError::PaletteLimit,
        ),
        (
            PaletteLimits {
                maximum_words: 819,
                ..limits()
            },
            PaletteError::WordLimit,
        ),
        (
            PaletteLimits {
                maximum_comparisons: 16_777_215,
                ..limits()
            },
            PaletteError::ComparisonLimit,
        ),
    ] {
        let mut work = credits();
        assert_eq!(
            build_editor_section_palette(&projection, policy, &mut work).err(),
            Some(error)
        );
        assert_eq!(work, credits());
    }
    for mut work in [
        PaletteCredits {
            cells: 4095,
            ..credits()
        },
        PaletteCredits {
            comparisons: 16_777_215,
            ..credits()
        },
        PaletteCredits {
            words: 819,
            ..credits()
        },
    ] {
        let unchanged = work;
        assert_eq!(
            build_editor_section_palette(&projection, limits(), &mut work).err(),
            Some(PaletteError::WorkLimit)
        );
        assert_eq!(work, unchanged);
    }
    let mut work = PaletteCredits {
        cells: 8192,
        comparisons: 33_554_432,
        words: 1640,
    };
    let first = build_editor_section_palette(&projection, limits(), &mut work).map_err(show)?;
    assert_eq!(work, credits());
    let second = build_editor_section_palette(&projection, limits(), &mut work).map_err(show)?;
    assert_eq!(first.words(), second.words());
    assert_eq!(
        work,
        PaletteCredits {
            cells: 0,
            comparisons: 0,
            words: 0
        }
    );
    assert_eq!(
        build_editor_section_palette(&projection, limits(), &mut work).err(),
        Some(PaletteError::WorkLimit)
    );
    assert_eq!(editor.prepare_checkpoint().map_err(show)?, before);
    assert_eq!(
        (
            projection.chunk_revision(),
            projection.persisted_generation()
        ),
        (0, Some(7))
    );
    Ok(())
}
