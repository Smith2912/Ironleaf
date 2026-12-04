//! Offline draft-to-section contract with explicitly synthetic biome identities.
use ironleaf_integration::{
    chunk_output_projection::{
        BiomeMapping, BiomeRegistryMap, ChunkOutputProjectionError, project_chunk_output_section,
    },
    section_projection::{
        MapLimits, ProjectionCredits, ProjectionLimits, StateMapping, StateRegistryMap,
    },
};
use ironleaf_java::section_wire::{
    BIOME_CELLS, BLOCK_CELLS, MAXIMUM_BYTES, MAXIMUM_CELLS, MAXIMUM_COMPARISONS, SectionInput,
    SectionLimits, decode_section_with_fill_id, encode_section_with_fill_id,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_world::chunk_output::{
    Cell, ChunkOutputDraft, Domain, DraftError, DraftLimits, OpaqueBiomeId, OpaqueBlockId,
    QuartPos, STORAGE_BYTES, TOTAL_CELLS,
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

#[test]
fn mixed_biome_draft_round_trips_through_the_section_codec() -> Result<(), String> {
    let mut draft = ChunkOutputDraft::new(
        ChunkPos { x: -2, z: 3 },
        DraftLimits {
            maximum_cells: TOTAL_CELLS,
            maximum_storage_bytes: STORAGE_BYTES,
        },
    )
    .map_err(show)?;
    let mut expected_blocks = [0; BLOCK_CELLS];
    for dy in 0..16 {
        for dz in 0..16 {
            for dx in 0..16 {
                let is_floor = dy == 0;
                let position = BlockPos {
                    x: -32 + dx,
                    y: -32 + dy,
                    z: 48 + dz,
                };
                draft
                    .set_block(
                        position,
                        Cell::Id(OpaqueBlockId(if is_floor { 52 } else { 51 })),
                    )
                    .map_err(show)?;
                let index = (dy * 256 + dz * 16 + dx) as usize;
                expected_blocks[index] = if is_floor { 14 } else { 0 };
            }
        }
    }

    let mut expected_biomes = [173; BIOME_CELLS];
    for dy in 0..4 {
        for dz in 0..4 {
            for dx in 0..4 {
                draft
                    .set_biome(
                        QuartPos {
                            x: -8 + dx,
                            y: -8 + dy,
                            z: 12 + dz,
                        },
                        Cell::Id(OpaqueBiomeId(5)),
                    )
                    .map_err(show)?;
            }
        }
    }
    // Distinct global quart X/Z/Y catches axis swaps even in a negative section.
    let marker = QuartPos {
        x: -7,
        y: -5,
        z: 14,
    };
    expected_biomes[57] = 287;
    let map_limit = MapLimits { maximum_entries: 2 };
    let blocks_map = StateRegistryMap::new(
        &[
            StateMapping {
                state: BlockState(51),
                external_id: 0,
            },
            StateMapping {
                state: BlockState(52),
                external_id: 14,
            },
        ],
        map_limit,
    )
    .map_err(show)?;
    let biomes_map = BiomeRegistryMap::new(
        &[
            BiomeMapping {
                biome: OpaqueBiomeId(5),
                external_id: 173,
            },
            BiomeMapping {
                biome: OpaqueBiomeId(8),
                external_id: 287,
            },
        ],
        map_limit,
    )
    .map_err(show)?;
    let projection_limits = ProjectionLimits {
        maximum_cells: MAXIMUM_CELLS,
        maximum_comparisons: MAXIMUM_CELLS * 2,
    };
    let credit = ProjectionCredits {
        cells: MAXIMUM_CELLS,
        comparisons: MAXIMUM_CELLS * 2,
    };
    let mut remaining = credit;
    for cell in [Cell::Missing, Cell::Unknown, Cell::Id(OpaqueBiomeId(99))] {
        draft.set_biome(marker, cell).map_err(show)?;
        let result = project_chunk_output_section(
            &draft,
            &blocks_map,
            &biomes_map,
            -32,
            projection_limits,
            &mut remaining,
        )
        .err()
        .ok_or("expected biome section projection error")?;
        match cell {
            Cell::Missing => assert!(matches!(
                result,
                ChunkOutputProjectionError::Draft(DraftError::MissingCell {
                    domain: Domain::Biomes,
                    ..
                })
            )),
            Cell::Unknown => assert!(matches!(
                result,
                ChunkOutputProjectionError::Draft(DraftError::UnknownCell {
                    domain: Domain::Biomes,
                    ..
                })
            )),
            Cell::Id(id) => assert_eq!(result, ChunkOutputProjectionError::UnmappedBiome(id)),
        }
        assert_eq!(remaining, credit);
    }

    draft
        .set_biome(marker, Cell::Id(OpaqueBiomeId(8)))
        .map_err(show)?;
    let section = project_chunk_output_section(
        &draft,
        &blocks_map,
        &biomes_map,
        -32,
        projection_limits,
        &mut remaining,
    )
    .map_err(show)?;
    let blocks = std::array::from_fn(|i| section.blocks()[i].value());
    let biomes = std::array::from_fn(|i| section.biomes()[i].value());
    let limits = SectionLimits {
        maximum_bytes: MAXIMUM_BYTES,
        maximum_cells: MAXIMUM_CELLS,
        maximum_comparisons: MAXIMUM_COMPARISONS,
    };
    let payload = encode_section_with_fill_id(
        SectionInput {
            blocks: &blocks,
            biomes: &biomes,
        },
        14,
        limits,
    )
    .map_err(show)?;
    let decoded = decode_section_with_fill_id(&payload, 14, limits).map_err(show)?;
    assert_eq!(decoded.blocks, expected_blocks);
    assert_eq!(decoded.biomes, expected_biomes);
    assert_eq!(decoded.nonair_count, 256);
    assert_eq!(decoded.fluid_count, 0);
    assert_eq!(
        remaining,
        ProjectionCredits {
            cells: 0,
            comparisons: 0
        }
    );
    Ok(())
}
