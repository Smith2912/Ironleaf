//! Original fictional editor fixtures exercising a pure candidate artifact.
//! No socket, authentication, reference or client acceptance execution.
use ironleaf_host::candidate_chunk::*;
use ironleaf_integration::{edit_owner::ChunkEditor, section_projection::ProjectionCredits};
use ironleaf_java::{
    chunk_semantics::{ChunkGeometry, SemanticLimits, decode_heightmaps, decode_light},
    core_profile::CandidateCoreProfile,
    section_wire::{SectionLimits, decode_section},
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, SnapshotCaptureError};
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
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
        fill_state: BlockState(9),
    })
}
fn limits() -> CandidateChunkLimits {
    CandidateChunkLimits {
        maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
        maximum_cells: CHUNK_CELLS,
        maximum_comparisons: CHUNK_COMPARISONS,
    }
}
fn credits() -> ProjectionCredits {
    ProjectionCredits {
        cells: CHUNK_CELLS,
        comparisons: CHUNK_COMPARISONS,
    }
}
fn editor(entries: Vec<(LocalBlockPos, BlockState)>) -> Result<ChunkEditor, String> {
    let capacity = entries.len().max(4096);
    ChunkEditor::from_stored(
        ChunkSnapshot {
            position: ChunkPos { x: -1, z: 2 },
            default_state: BlockState(2),
            entries,
        },
        7,
        capacity,
    )
    .map_err(show)
}
fn read_length(input: &[u8], offset: &mut usize) -> Result<usize, String> {
    let mut value = 0;
    for shift in (0..35).step_by(7) {
        let byte = *input.get(*offset).ok_or("missing original length")?;
        *offset += 1;
        value |= usize::from(byte & 127) << shift;
        if byte & 128 == 0 {
            return Ok(value);
        }
    }
    Err("oversized original length".into())
}
type ChunkParts<'a> = (&'a [u8], &'a [u8], &'a [u8]);
fn parts(payload: &[u8]) -> Result<ChunkParts<'_>, String> {
    let maps = payload.get(8..903).ok_or("missing fixed heightmaps")?;
    let mut offset = 903;
    let length = read_length(payload, &mut offset)?;
    let end = offset.checked_add(length).ok_or("length overflow")?;
    let sections = payload.get(offset..end).ok_or("missing sections")?;
    if payload.get(end) != Some(&0) {
        return Err("expected empty block entities".into());
    }
    Ok((maps, sections, &payload[end + 1..]))
}
fn unchanged(
    editor: &ChunkEditor,
    before: &ChunkSnapshot,
    original: ProjectionCredits,
    after: ProjectionCredits,
) -> Result<(), String> {
    assert_eq!(original, after);
    assert_eq!(
        editor.capture_projection_source(4096).map_err(show)?,
        *before
    );
    assert_eq!(editor.revision(), 0);
    assert_eq!(editor.persisted_generation(), Some(7));
    assert!(!editor.is_dirty());
    Ok(())
}

#[test]
fn explicit_material_wire_identity_preserves_heightmaps_and_legacy_default() -> Result<(), String> {
    // Negative and positive section boundaries exercise normalized heights.
    let owner = editor(vec![
        (LocalBlockPos { x: 1, y: -17, z: 2 }, BlockState(9)),
        (LocalBlockPos { x: 3, y: 16, z: 4 }, BlockState(9)),
    ])?;
    let before = owner.capture_projection_source(4096).map_err(show)?;
    let stone =
        render_candidate_chunk(&owner, context()?, limits(), &mut credits()).map_err(show)?;
    let cobble =
        render_candidate_chunk_with_fill_id(&owner, context()?, 14, limits(), &mut credits())
            .map_err(show)?;
    let (stone_maps, _, _) = parts(stone.payload())?;
    let (cobble_maps, sections, _) = parts(cobble.payload())?;
    assert_eq!(stone_maps, cobble_maps);
    let geometry = ChunkGeometry::new(-64, 384).map_err(show)?;
    for map in decode_heightmaps(cobble_maps, geometry, SemanticLimits { maximum_bytes: 895 })
        .map_err(show)?
        .maps()
    {
        let mut expected = [0; 256];
        expected[2 * 16 + 1] = 48;
        expected[4 * 16 + 3] = 81;
        assert_eq!(map.values(geometry).map_err(show)?, expected);
    }
    let mut offset = 0;
    for section in 0..24 {
        let length = if matches!(section, 2 | 5) { 2058 } else { 8 };
        let decoded = ironleaf_java::section_wire::decode_section_with_fill_id(
            sections.get(offset..offset + length).ok_or("section")?,
            14,
            SectionLimits {
                maximum_bytes: 2058,
                maximum_cells: 4160,
                maximum_comparisons: 1_049_088,
            },
        )
        .map_err(show)?;
        assert_eq!(decoded.nonair_count, u16::from(matches!(section, 2 | 5)));
        if section == 2 {
            assert_eq!(decoded.blocks[15 * 256 + 2 * 16 + 1], 14);
        }
        if section == 5 {
            assert_eq!(decoded.blocks[4 * 16 + 3], 14);
        }
        offset += length;
    }
    assert_eq!(offset, sections.len());
    assert_eq!(owner.capture_projection_source(4096).map_err(show)?, before);
    for fill in [-1, 0, 2, 15, i32::MAX] {
        let mut budget = credits();
        let original = budget;
        assert_eq!(
            render_candidate_chunk_with_fill_id(&owner, context()?, fill, limits(), &mut budget)
                .err(),
            Some(CandidateChunkError::Mapping)
        );
        unchanged(&owner, &before, original, budget)?;
    }
    Ok(())
}

#[test]
fn all_twenty_four_sections_heightmaps_and_boundary_lights_retain_coherent_editor()
-> Result<(), String> {
    let mut entries = Vec::new();
    // An original one-layer stone slab at Y0, not a stock world-generation claim.
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    let owner = editor(entries)?;
    let before = owner.capture_projection_source(4096).map_err(show)?;
    let mut budget = credits();
    let result = render_candidate_chunk(&owner, context()?, limits(), &mut budget).map_err(show)?;
    assert_eq!(
        budget,
        ProjectionCredits {
            cells: 0,
            comparisons: 0
        }
    );
    assert_eq!(result.sections(), 24);
    assert_eq!(result.chunk(), ChunkPos { x: -1, z: 2 });
    assert_eq!(result.revision(), 0);
    assert_eq!(result.persisted_generation(), Some(7));
    assert_eq!(result.context().minimum_y, -64);
    assert_eq!(
        &result.payload()[..8],
        &[0xff, 0xff, 0xff, 0xff, 0, 0, 0, 2]
    );
    let (maps, sections, light) = parts(result.payload())?;
    let geometry = ChunkGeometry::new(-64, 384).map_err(show)?;
    let decoded =
        decode_heightmaps(maps, geometry, SemanticLimits { maximum_bytes: 895 }).map_err(show)?;
    assert_eq!(
        decoded
            .maps()
            .iter()
            .map(|map| map.kind())
            .collect::<Vec<_>>(),
        [1, 4, 5]
    );
    for map in decoded.maps() {
        assert_eq!(map.words().len(), 37);
        assert_eq!(map.values(geometry).map_err(show)?, [65; 256]);
    }
    let mut offset = 0;
    for index in 0..24 {
        let length = if index == 4 { 2058 } else { 8 };
        let raw = sections
            .get(offset..offset + length)
            .ok_or("section bound")?;
        let section = decode_section(
            raw,
            SectionLimits {
                maximum_bytes: 2058,
                maximum_cells: 4160,
                maximum_comparisons: 1_049_088,
            },
        )
        .map_err(show)?;
        assert_eq!(section.nonair_count, if index == 4 { 256 } else { 0 });
        assert_eq!(section.fluid_count, 0);
        for (cell, state) in section.blocks.iter().enumerate() {
            assert_eq!(*state, if index == 4 && cell < 256 { 1 } else { 0 });
        }
        assert_eq!(section.biomes, [0; 64]);
        if index != 4 {
            assert_eq!(raw, &[0; 8]);
        }
        offset += length;
    }
    assert_eq!(offset, sections.len());
    let lighting = decode_light(
        light,
        geometry,
        SemanticLimits {
            maximum_bytes: 53_314,
        },
    )
    .map_err(show)?;
    assert_eq!(lighting.masks(), [0x03ff_ffff, 0, 0, 0x03ff_ffff]);
    assert_eq!(lighting.sky_count(), 26);
    assert_eq!(lighting.block_count(), 0);
    for array in lighting.sky_arrays() {
        assert_eq!(array, &[0xff; 2048]);
    }
    assert_eq!(owner.capture_projection_source(4096).map_err(show)?, before);
    assert!(!owner.is_dirty());
    Ok(())
}

#[test]
fn exact_output_and_fixed_work_quotas_preserve_caller_on_refusal() -> Result<(), String> {
    let owner = editor(Vec::new())?;
    let before = owner.capture_projection_source(4096).map_err(show)?;
    let mut generous = credits();
    let artifact =
        render_candidate_chunk(&owner, context()?, limits(), &mut generous).map_err(show)?;
    assert_eq!(artifact.payload().len(), 54_412);
    let mut exact = limits();
    exact.maximum_output_bytes = artifact.payload().len();
    let mut budget = credits();
    assert_eq!(
        render_candidate_chunk(&owner, context()?, exact, &mut budget)
            .map_err(show)?
            .payload(),
        artifact.payload()
    );
    for reduced in [
        CandidateChunkLimits {
            maximum_output_bytes: 54_411,
            ..limits()
        },
        CandidateChunkLimits {
            maximum_cells: CHUNK_CELLS - 1,
            ..limits()
        },
        CandidateChunkLimits {
            maximum_comparisons: CHUNK_COMPARISONS - 1,
            ..limits()
        },
    ] {
        let mut b = credits();
        let original = b;
        assert!(render_candidate_chunk(&owner, context()?, reduced, &mut b).is_err());
        unchanged(&owner, &before, original, b)?;
    }
    for excessive in [
        CandidateChunkLimits {
            maximum_output_bytes: MAXIMUM_CHUNK_BYTES + 1,
            ..limits()
        },
        CandidateChunkLimits {
            maximum_cells: CHUNK_CELLS + 1,
            ..limits()
        },
        CandidateChunkLimits {
            maximum_comparisons: CHUNK_COMPARISONS + 1,
            ..limits()
        },
    ] {
        let mut b = credits();
        assert_eq!(
            render_candidate_chunk(&owner, context()?, excessive, &mut b).err(),
            Some(CandidateChunkError::InvalidLimits)
        );
        unchanged(&owner, &before, credits(), b)?;
    }
    let mut depleted = ProjectionCredits {
        cells: CHUNK_CELLS,
        comparisons: CHUNK_COMPARISONS - 1,
    };
    let original = depleted;
    assert_eq!(
        render_candidate_chunk(&owner, context()?, limits(), &mut depleted).err(),
        Some(CandidateChunkError::WorkLimit)
    );
    unchanged(&owner, &before, original, depleted)?;
    // A larger actual mixed section can pass the minimum preflight then fail its
    // final exact aggregate quota, without charging completed local projections.
    let mixed = editor(vec![(LocalBlockPos { x: 0, y: 319, z: 0 }, BlockState(9))])?;
    let before = mixed.capture_projection_source(4096).map_err(show)?;
    let mut b = credits();
    assert_eq!(
        render_candidate_chunk(&mixed, context()?, exact, &mut b).err(),
        Some(CandidateChunkError::OutputLimit)
    );
    unchanged(&mixed, &before, credits(), b)?;
    Ok(())
}

#[test]
fn fixed_profile_family_geometry_and_distinct_mapping_are_required() -> Result<(), String> {
    let owner = editor(Vec::new())?;
    let before = owner.capture_projection_source(4096).map_err(show)?;
    let c = context()?;
    for bad in [
        CandidateChunkContext { minimum_y: 0, ..c },
        CandidateChunkContext { height: 16, ..c },
        CandidateChunkContext {
            dimension: c.biome,
            ..c
        },
        CandidateChunkContext {
            biome: c.dimension,
            ..c
        },
        CandidateChunkContext {
            fill_state: BlockState(2),
            ..c
        },
    ] {
        let mut b = credits();
        assert!(render_candidate_chunk(&owner, bad, limits(), &mut b).is_err());
        unchanged(&owner, &before, credits(), b)?;
    }
    Ok(())
}

#[test]
fn bounded_source_preflight_rejects_outside_and_unmapped_late_cells() -> Result<(), String> {
    for (y, state, error) in [
        (
            -65,
            BlockState(9),
            CandidateChunkError::SourceOutsideDimension,
        ),
        (
            320,
            BlockState(9),
            CandidateChunkError::SourceOutsideDimension,
        ),
        (
            319,
            BlockState(99),
            CandidateChunkError::UnmappedState(BlockState(99)),
        ),
    ] {
        let owner = editor(vec![(LocalBlockPos { x: 15, y, z: 15 }, state)])?;
        let before = owner.capture_projection_source(4096).map_err(show)?;
        let mut b = credits();
        assert_eq!(
            render_candidate_chunk(&owner, context()?, limits(), &mut b).err(),
            Some(error)
        );
        unchanged(&owner, &before, credits(), b)?;
    }
    let mut entries = Vec::new();
    for y in -64..=-48 {
        for x in 0..16 {
            for z in 0..16 {
                if entries.len() < 4097 {
                    entries.push((LocalBlockPos { x, y, z }, BlockState(9)));
                }
            }
        }
    }
    assert_eq!(entries.len(), 4097);
    let owner = editor(entries)?;
    let before = owner.prepare_checkpoint().map_err(show)?.snapshot().clone();
    let mut b = credits();
    assert_eq!(
        owner.capture_projection_source(4097).err(),
        Some(SnapshotCaptureError::Capacity)
    );
    assert_eq!(
        render_candidate_chunk(&owner, context()?, limits(), &mut b).err(),
        Some(CandidateChunkError::Source(SnapshotCaptureError::Capacity))
    );
    assert_eq!(b, credits());
    assert_eq!(
        owner.prepare_checkpoint().map_err(show)?.snapshot(),
        &before
    );
    assert!(!owner.is_dirty());
    Ok(())
}

#[test]
fn signed_chunk_extents_and_dirty_source_metadata_remain_explicit() -> Result<(), String> {
    for position in [
        ChunkPos {
            x: -134_217_728,
            z: 134_217_727,
        },
        ChunkPos {
            x: 134_217_727,
            z: -134_217_728,
        },
    ] {
        let owner = ChunkEditor::new(
            ChunkSnapshot {
                position,
                default_state: BlockState(2),
                entries: Vec::new(),
            },
            1,
        )
        .map_err(show)?;
        let mut b = credits();
        let output = render_candidate_chunk(&owner, context()?, limits(), &mut b).map_err(show)?;
        assert_eq!(output.chunk(), position);
        assert_eq!(output.persisted_generation(), None);
        assert!(owner.is_dirty());
        assert_eq!(&output.payload()[..4], &position.x.to_be_bytes());
        assert_eq!(&output.payload()[4..8], &position.z.to_be_bytes());
    }
    for position in [
        ChunkPos {
            x: -134_217_729,
            z: 0,
        },
        ChunkPos {
            x: 0,
            z: 134_217_728,
        },
    ] {
        let owner = ChunkEditor::new(
            ChunkSnapshot {
                position,
                default_state: BlockState(2),
                entries: Vec::new(),
            },
            1,
        )
        .map_err(show)?;
        let mut b = credits();
        assert_eq!(
            render_candidate_chunk(&owner, context()?, limits(), &mut b).err(),
            Some(CandidateChunkError::CoordinateOverflow)
        );
        assert_eq!(b, credits());
    }
    let mut owner = editor(vec![(LocalBlockPos { x: 0, y: -64, z: 0 }, BlockState(9))])?;
    owner
        .apply(ironleaf_sim::BlockCommand {
            position: ironleaf_model::BlockPos {
                x: -1,
                y: 319,
                z: 47,
            },
            expected: BlockState(2),
            replacement: BlockState(9),
        })
        .map_err(show)?;
    assert_eq!(owner.revision(), 1);
    assert!(owner.is_dirty());
    let before = owner.capture_projection_source(4096).map_err(show)?;
    let mut b = credits();
    let output = render_candidate_chunk(&owner, context()?, limits(), &mut b).map_err(show)?;
    assert_eq!(output.revision(), 1);
    assert_eq!(output.persisted_generation(), Some(7));
    let (maps, _, _) = parts(output.payload())?;
    let geometry = ChunkGeometry::new(-64, 384).map_err(show)?;
    let decoded =
        decode_heightmaps(maps, geometry, SemanticLimits { maximum_bytes: 895 }).map_err(show)?;
    for map in decoded.maps() {
        let values = map.values(geometry).map_err(show)?;
        assert_eq!(values[0], 1);
        assert_eq!(values[255], 384);
        assert!(values[1..255].iter().all(|value| *value == 0));
    }
    assert_eq!(owner.capture_projection_source(4096).map_err(show)?, before);
    assert_eq!(owner.revision(), 1);
    assert!(owner.is_dirty());
    Ok(())
}
