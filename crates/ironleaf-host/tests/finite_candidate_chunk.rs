//! Actual finite projection/palette/heightmap path with independent cell oracle.
use ironleaf_host::{candidate_chunk::*, survival_projection::FiniteSurvivalBindings};
use ironleaf_integration::{
    edit_owner::ChunkEditor,
    section_projection::{ProjectionCredits, StateMapping},
    survival_resources::SurvivalResourceProfile,
};
use ironleaf_java::{
    chunk_semantics::{ChunkGeometry, SemanticLimits, decode_heightmaps, decode_light},
    core_profile::CandidateCoreProfile,
    section_wire::{self, SectionLimits},
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::ItemId,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn binding() -> Result<FiniteSurvivalBindings, String> {
    let p = SurvivalResourceProfile::new(
        SurvivalItems {
            log: ItemId(101),
            planks: ItemId(102),
            stick: ItemId(103),
            table: ItemId(104),
            cobblestone: ItemId(105),
            wooden_pickaxe: ItemId(106),
            stone_pickaxe: ItemId(107),
        },
        [0, 10, 11, 12, 13, 14].map(BlockState),
        RecipeRules::new(11, 19, 23).map_err(show)?,
        64,
    )
    .and_then(|p| p.with_protected_solid(BlockState(99)))
    .map_err(show)?;
    let map: [StateMapping; 7] = core::array::from_fn(|i| StateMapping {
        state: BlockState([0, 10, 11, 12, 13, 14, 99][i]),
        external_id: [0, 701, 702, 703, 704, 705, 706][i],
    });
    FiniteSurvivalBindings::new(p, [501, 502, 503, 504, 505, 506, 507], &map).map_err(show)
}
fn context() -> Result<CandidateChunkContext, String> {
    let p = CandidateCoreProfile::new().map_err(show)?;
    Ok(CandidateChunkContext {
        minimum_y: -64,
        height: 384,
        dimension: p
            .id("minecraft:dimension_type", "minecraft:overworld")
            .map_err(show)?,
        biome: p
            .id("minecraft:worldgen/biome", "minecraft:plains")
            .map_err(show)?,
        fill_state: BlockState(11),
    })
}
fn limits() -> FiniteCandidateChunkLimits {
    FiniteCandidateChunkLimits {
        maximum_output_bytes: 131072,
        maximum_cells: 98304,
        maximum_comparisons: FINITE_CHUNK_COMPARISONS,
    }
}
fn credits() -> ProjectionCredits {
    ProjectionCredits {
        cells: 98315,
        comparisons: 688141,
    }
} // 98304*7 +13.
fn fixture(extra: Option<(LocalBlockPos, BlockState)>) -> Result<ChunkEditor, String> {
    let mut entries = vec![
        (LocalBlockPos { x: 0, y: -64, z: 0 }, BlockState(10)),
        (
            LocalBlockPos {
                x: 15,
                y: -1,
                z: 15,
            },
            BlockState(11),
        ),
        (LocalBlockPos { x: 2, y: 0, z: 3 }, BlockState(12)),
        (LocalBlockPos { x: 3, y: 16, z: 4 }, BlockState(13)),
        (LocalBlockPos { x: 4, y: 319, z: 5 }, BlockState(14)),
        (LocalBlockPos { x: 6, y: 15, z: 7 }, BlockState(99)),
    ];
    if let Some(e) = extra {
        entries.push(e);
    }
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    ChunkEditor::from_stored(
        ChunkSnapshot {
            position: ChunkPos { x: -1, z: -1 },
            default_state: BlockState(0),
            entries,
        },
        7,
        4096,
    )
    .map_err(show)
}
fn integer(bytes: &[u8], offset: &mut usize) -> Result<usize, String> {
    let mut value = 0;
    for shift in (0..35).step_by(7) {
        let b = *bytes.get(*offset).ok_or("prefix")?;
        *offset += 1;
        value |= usize::from(b & 127) << shift;
        if b & 128 == 0 {
            return Ok(value);
        }
    }
    Err("length".into())
}
fn section_end(bytes: &[u8], start: usize) -> Result<usize, String> {
    let mut offset = start + 4;
    for cells in [4096usize, 64] {
        let bits = usize::from(*bytes.get(offset).ok_or("bits")?);
        offset += 1;
        if bits == 0 {
            integer(bytes, &mut offset)?;
        } else {
            if bits > 8 {
                return Err("bits".into());
            }
            let count = integer(bytes, &mut offset)?;
            for _ in 0..count {
                integer(bytes, &mut offset)?;
            }
            offset += cells.div_ceil(64 / bits) * 8;
        }
    }
    if offset > bytes.len() {
        return Err("extent".into());
    }
    Ok(offset)
}
#[test]
fn mixed_sections_heights_signed_cells_and_resumed_mapping_share_literal_oracle()
-> Result<(), String> {
    let editor = fixture(None)?;
    let b = binding()?;
    let before = editor.capture_projection_source(4096).map_err(show)?;
    let mut c = credits();
    let output = render_candidate_chunk_with_catalogue(&editor, context()?, &b, limits(), &mut c)
        .map_err(show)?;
    assert_eq!(
        c,
        ProjectionCredits {
            cells: 11,
            comparisons: 13
        }
    );
    assert_eq!(&output.payload()[..8], &[255; 8]);
    assert_eq!(output.persisted_generation(), Some(7));
    let bytes = output.payload();
    let mut offset = 903;
    let len = integer(bytes, &mut offset)?;
    let end = offset + len;
    let sections = bytes.get(offset..end).ok_or("sections")?;
    let expected = [
        (0, -64, 0, 701),
        (15, -1, 15, 702),
        (2, 0, 3, 703),
        (3, 16, 4, 704),
        (4, 319, 5, 705),
        (6, 15, 7, 706),
    ];
    let mut cursor = 0;
    for section in 0..24 {
        let next = section_end(sections, cursor)?;
        let decoded = section_wire::decode_section_with_catalogue(
            &sections[cursor..next],
            b.section_catalogue(),
            SectionLimits {
                maximum_bytes: 2198,
                maximum_cells: 4160,
                maximum_comparisons: 1049088,
            },
        )
        .map_err(show)?;
        let mut cells = [0; 4096];
        let mut count = 0;
        for (x, y, z, id) in expected {
            if (y + 64) / 16 == section {
                cells[((y + 64) % 16 * 256 + z * 16 + x) as usize] = id;
                count += 1;
            }
        }
        assert_eq!(decoded.blocks, cells);
        assert_eq!(decoded.nonair_count, count);
        assert_eq!(decoded.fluid_count, 0);
        cursor = next;
    }
    assert_eq!(cursor, sections.len());
    assert_eq!(bytes[end], 0);
    let geometry = ChunkGeometry::new(-64, 384).map_err(show)?;
    let mut heights = [0; 256];
    for (x, y, z, _) in expected {
        heights[(z * 16 + x) as usize] = (y + 65) as u16;
    }
    for map in decode_heightmaps(
        &bytes[8..903],
        geometry,
        SemanticLimits { maximum_bytes: 895 },
    )
    .map_err(show)?
    .maps()
    {
        assert_eq!(map.values(geometry).map_err(show)?, heights);
    }
    decode_light(
        &bytes[end + 1..],
        geometry,
        SemanticLimits {
            maximum_bytes: 131072,
        },
    )
    .map_err(show)?;
    let resumed = ChunkEditor::from_stored(before.clone(), 7, 4096).map_err(show)?;
    let again =
        render_candidate_chunk_with_catalogue(&resumed, context()?, &b, limits(), &mut credits())
            .map_err(show)?;
    assert_eq!(again.payload(), bytes);
    assert_eq!(
        editor.capture_projection_source(4096).map_err(show)?,
        before
    );
    assert_eq!(editor.revision(), 0);
    assert!(!editor.is_dirty());
    Ok(())
}
#[test]
fn finite_output_work_and_unknown_source_refusals_preserve_credits_and_world() -> Result<(), String>
{
    let editor = fixture(None)?;
    let b = binding()?;
    let before = editor.capture_projection_source(4096).map_err(show)?;
    let output =
        render_candidate_chunk_with_catalogue(&editor, context()?, &b, limits(), &mut credits())
            .map_err(show)?;
    for l in [
        FiniteCandidateChunkLimits {
            maximum_output_bytes: output.payload().len() - 1,
            ..limits()
        },
        FiniteCandidateChunkLimits {
            maximum_cells: 98303,
            ..limits()
        },
        FiniteCandidateChunkLimits {
            maximum_comparisons: 196608,
            ..limits()
        },
    ] {
        let original = credits();
        let mut c = original;
        assert!(render_candidate_chunk_with_catalogue(&editor, context()?, &b, l, &mut c).is_err());
        assert_eq!(c, original);
        assert_eq!(
            editor.capture_projection_source(4096).map_err(show)?,
            before
        );
    }
    let exact = render_candidate_chunk_with_catalogue(
        &editor,
        context()?,
        &b,
        FiniteCandidateChunkLimits {
            maximum_output_bytes: output.payload().len(),
            ..limits()
        },
        &mut credits(),
    )
    .map_err(show)?;
    assert_eq!(exact.payload(), output.payload());
    for (position, state) in [
        (LocalBlockPos { x: 7, y: 0, z: 7 }, BlockState(777)),
        (LocalBlockPos { x: 7, y: 320, z: 7 }, BlockState(10)),
    ] {
        let bad = fixture(Some((position, state)))?;
        let mut c = credits();
        assert!(
            render_candidate_chunk_with_catalogue(&bad, context()?, &b, limits(), &mut c).is_err()
        );
        assert_eq!(c, credits());
    }
    let mut old = ProjectionCredits {
        cells: 98304,
        comparisons: 196608,
    };
    assert!(
        render_candidate_chunk(
            &editor,
            context()?,
            CandidateChunkLimits {
                maximum_output_bytes: 131072,
                maximum_cells: 98304,
                maximum_comparisons: 196608
            },
            &mut old
        )
        .is_err()
    );
    assert_eq!(
        old,
        ProjectionCredits {
            cells: 98304,
            comparisons: 196608
        }
    );
    Ok(())
}
