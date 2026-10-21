//! Original literal storage/index tests. No generator, registry or native oracle.
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_world::chunk_output::{
    BIOME_CELLS, BLOCK_CELLS, BiomeCell, BlockCell, Cell, ChunkOutputDraft, Coverage, Domain,
    DraftError, DraftLimits, MAXIMUM_QUART_Y, MAXIMUM_Y, MINIMUM_QUART_Y, MINIMUM_Y, OpaqueBiomeId,
    OpaqueBlockId, QuartPos, STORAGE_BYTES, TOTAL_CELLS,
};

fn limits() -> DraftLimits {
    DraftLimits {
        maximum_cells: TOTAL_CELLS,
        maximum_storage_bytes: STORAGE_BYTES,
    }
}

fn draft(x: i32, z: i32) -> Result<ChunkOutputDraft, String> {
    ChunkOutputDraft::new(ChunkPos { x, z }, limits()).map_err(|e| format!("{e:?}"))
}

fn block(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}

fn quart(x: i32, y: i32, z: i32) -> QuartPos {
    QuartPos { x, y, z }
}

fn full(block_id: u32, biome_id: u32) -> (Vec<BlockCell>, Vec<BiomeCell>) {
    (
        vec![Cell::Id(OpaqueBlockId(block_id)); BLOCK_CELLS],
        vec![Cell::Id(OpaqueBiomeId(biome_id)); BIOME_CELLS],
    )
}

#[test]
fn literal_geometry_has_distinct_block_and_native_quart_domains() -> Result<(), String> {
    assert_eq!((MINIMUM_Y, MAXIMUM_Y), (-64, 320));
    assert_eq!((MINIMUM_QUART_Y, MAXIMUM_QUART_Y), (-16, 80));
    assert_eq!(
        (BLOCK_CELLS, BIOME_CELLS, TOTAL_CELLS),
        (98304, 1536, 99840)
    );
    let d = draft(0, 0)?;
    assert_eq!(d.block_cells().len(), 98304);
    assert_eq!(d.biome_cells().len(), 1536);
    Ok(())
}

#[test]
fn initial_coverage_tracks_all_cells_as_missing_without_a_default() -> Result<(), String> {
    let d = draft(0, 0)?;
    assert_eq!(
        d.block_coverage(),
        Coverage {
            known: 0,
            missing: 98304,
            unknown: 0
        }
    );
    assert_eq!(
        d.biome_coverage(),
        Coverage {
            known: 0,
            missing: 1536,
            unknown: 0
        }
    );
    assert_eq!(d.block_cell(block(0, -64, 0)), Ok(Cell::Missing));
    assert_eq!(d.biome_cell(quart(0, -16, 0)), Ok(Cell::Missing));
    Ok(())
}

#[test]
fn negative_block_coordinates_match_literal_x_z_y_strides() -> Result<(), String> {
    let d = draft(-1, -2)?;
    for (p, expected) in [
        (block(-16, -64, -32), 0),
        (block(-1, -64, -32), 15),
        (block(-16, -64, -31), 16),
        (block(-16, -63, -32), 256),
        (block(-1, 319, -17), 98303),
    ] {
        assert_eq!(d.block_index(p), Ok(expected));
    }
    Ok(())
}

#[test]
fn negative_quart_coordinates_match_literal_native_strides() -> Result<(), String> {
    let d = draft(-1, -2)?;
    for (p, expected) in [
        (quart(-4, -16, -8), 0),
        (quart(-1, -16, -8), 3),
        (quart(-4, -16, -7), 4),
        (quart(-4, -15, -8), 16),
        (quart(-1, 79, -5), 1535),
    ] {
        assert_eq!(d.biome_index(p), Ok(expected));
    }
    Ok(())
}

#[test]
fn block_vertical_interval_is_half_open() -> Result<(), String> {
    let d = draft(0, 0)?;
    for y in [-65, 320, i32::MIN, i32::MAX] {
        assert_eq!(
            d.block_index(block(0, y, 0)),
            Err(DraftError::OutsideVertical {
                domain: Domain::Blocks
            })
        );
    }
    assert_eq!(d.block_index(block(15, 319, 15)), Ok(98303));
    Ok(())
}

#[test]
fn biome_vertical_interval_is_half_open_in_quart_units() -> Result<(), String> {
    let d = draft(0, 0)?;
    for y in [-17, 80, i32::MIN, i32::MAX] {
        assert_eq!(
            d.biome_index(quart(0, y, 0)),
            Err(DraftError::OutsideVertical {
                domain: Domain::Biomes
            })
        );
    }
    assert_eq!(d.biome_index(quart(3, 79, 3)), Ok(1535));
    Ok(())
}

#[test]
fn neighboring_negative_chunks_do_not_alias_local_cells() -> Result<(), String> {
    let d = draft(-1, -2)?;
    for p in [
        block(-17, -64, -32),
        block(0, -64, -32),
        block(-16, -64, -33),
        block(-16, -64, -16),
    ] {
        assert_eq!(
            d.block_index(p),
            Err(DraftError::WrongChunk {
                domain: Domain::Blocks
            })
        );
    }
    for p in [
        quart(-5, -16, -8),
        quart(0, -16, -8),
        quart(-4, -16, -9),
        quart(-4, -16, -4),
    ] {
        assert_eq!(
            d.biome_index(p),
            Err(DraftError::WrongChunk {
                domain: Domain::Biomes
            })
        );
    }
    Ok(())
}

#[test]
fn complete_signed_world_coordinate_extremes_are_admitted() -> Result<(), String> {
    let lo = draft(-134217728, -134217728)?;
    assert_eq!(
        lo.position(),
        ChunkPos {
            x: -134217728,
            z: -134217728
        }
    );
    assert_eq!(lo.block_index(block(i32::MIN, -64, i32::MIN)), Ok(0));
    assert_eq!(lo.biome_index(quart(-536870912, -16, -536870912)), Ok(0));
    let hi = draft(134217727, 134217727)?;
    assert_eq!(hi.block_index(block(i32::MAX, 319, i32::MAX)), Ok(98303));
    assert_eq!(hi.biome_index(quart(536870911, 79, 536870911)), Ok(1535));
    Ok(())
}

#[test]
fn coordinate_overflow_precedes_budget_checks() {
    for p in [
        ChunkPos { x: 134217728, z: 0 },
        ChunkPos {
            x: -134217729,
            z: 0,
        },
        ChunkPos { x: 0, z: i32::MAX },
        ChunkPos { x: 0, z: i32::MIN },
    ] {
        assert_eq!(
            ChunkOutputDraft::new(
                p,
                DraftLimits {
                    maximum_cells: 0,
                    maximum_storage_bytes: 0
                }
            )
            .err(),
            Some(DraftError::CoordinateOverflow)
        );
    }
}

#[test]
fn cell_budget_precedes_storage_budget_and_neither_is_truncated() {
    assert_eq!(
        ChunkOutputDraft::new(
            ChunkPos { x: 0, z: 0 },
            DraftLimits {
                maximum_cells: 99839,
                maximum_storage_bytes: 0
            }
        )
        .err(),
        Some(DraftError::CellLimit)
    );
    assert_eq!(
        ChunkOutputDraft::new(
            ChunkPos { x: 0, z: 0 },
            DraftLimits {
                maximum_cells: 99840,
                maximum_storage_bytes: STORAGE_BYTES - 1
            }
        )
        .err(),
        Some(DraftError::StorageLimit)
    );
}

#[test]
fn larger_caller_budgets_do_not_expand_geometry() -> Result<(), String> {
    let d = ChunkOutputDraft::new(
        ChunkPos { x: 0, z: 0 },
        DraftLimits {
            maximum_cells: usize::MAX,
            maximum_storage_bytes: usize::MAX,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        (d.block_cells().len(), d.biome_cells().len()),
        (98304, 1536)
    );
    Ok(())
}

#[test]
fn missing_and_unknown_block_reads_refuse_instead_of_returning_zero() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    let p = block(0, -64, 0);
    assert_eq!(
        d.block_id(p),
        Err(DraftError::MissingCell {
            domain: Domain::Blocks,
            index: 0
        })
    );
    assert_eq!(d.set_block(p, Cell::Unknown), Ok(Cell::Missing));
    assert_eq!(
        d.block_id(p),
        Err(DraftError::UnknownCell {
            domain: Domain::Blocks,
            index: 0
        })
    );
    assert_eq!(
        d.set_block(p, Cell::Id(OpaqueBlockId(0))),
        Ok(Cell::Unknown)
    );
    assert_eq!(d.block_id(p), Ok(OpaqueBlockId(0)));
    Ok(())
}

#[test]
fn missing_and_unknown_biome_reads_are_a_separate_domain() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    let p = quart(3, 79, 3);
    assert_eq!(
        d.biome_id(p),
        Err(DraftError::MissingCell {
            domain: Domain::Biomes,
            index: 1535
        })
    );
    assert_eq!(d.set_biome(p, Cell::Unknown), Ok(Cell::Missing));
    assert_eq!(
        d.biome_id(p),
        Err(DraftError::UnknownCell {
            domain: Domain::Biomes,
            index: 1535
        })
    );
    d.set_biome(p, Cell::Id(OpaqueBiomeId(u32::MAX)))
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(d.biome_id(p), Ok(OpaqueBiomeId(u32::MAX)));
    Ok(())
}

#[test]
fn coverage_counts_repeated_and_reversed_draft_transitions() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    let p = block(0, -64, 0);
    for value in [
        Cell::Unknown,
        Cell::Id(OpaqueBlockId(8)),
        Cell::Id(OpaqueBlockId(9)),
        Cell::Missing,
    ] {
        d.set_block(p, value).map_err(|e| format!("{e:?}"))?;
        let expected = match value {
            Cell::Unknown => Coverage {
                known: 0,
                missing: 98303,
                unknown: 1,
            },
            Cell::Id(_) => Coverage {
                known: 1,
                missing: 98303,
                unknown: 0,
            },
            Cell::Missing => Coverage {
                known: 0,
                missing: 98304,
                unknown: 0,
            },
        };
        assert_eq!(d.block_coverage(), expected);
    }
    assert_eq!(d.biome_coverage().missing, 1536);
    Ok(())
}

#[test]
fn failed_coordinate_writes_preserve_prior_cells_and_coverage() -> Result<(), String> {
    let mut d = draft(-1, -2)?;
    let b = block(-16, -64, -32);
    let q = quart(-4, -16, -8);
    d.set_block(b, Cell::Id(OpaqueBlockId(71)))
        .map_err(|e| format!("{e:?}"))?;
    d.set_biome(q, Cell::Unknown)
        .map_err(|e| format!("{e:?}"))?;
    let before = (d.block_cells().to_vec(), d.biome_cells().to_vec());
    assert!(d.set_block(block(-17, -64, -32), Cell::Missing).is_err());
    assert!(
        d.set_biome(quart(-4, 80, -8), Cell::Id(OpaqueBiomeId(1)))
            .is_err()
    );
    assert_eq!(d.block_cells(), before.0);
    assert_eq!(d.biome_cells(), before.1);
    assert_eq!(
        d.block_coverage(),
        Coverage {
            known: 1,
            missing: 98303,
            unknown: 0
        }
    );
    assert_eq!(
        d.biome_coverage(),
        Coverage {
            known: 0,
            missing: 1535,
            unknown: 1
        }
    );
    Ok(())
}

#[test]
fn exact_complete_replacement_accepts_opaque_words_without_semantic_claims() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    let (blocks, biomes) = full(u32::MAX, 0);
    d.replace_complete(&blocks, &biomes)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(d.require_complete(), Ok(()));
    assert_eq!(d.block_id(block(15, 319, 15)), Ok(OpaqueBlockId(u32::MAX)));
    assert_eq!(d.biome_id(quart(3, 79, 3)), Ok(OpaqueBiomeId(0)));
    assert_eq!(
        d.block_coverage(),
        Coverage {
            known: 98304,
            missing: 0,
            unknown: 0
        }
    );
    assert_eq!(
        d.biome_coverage(),
        Coverage {
            known: 1536,
            missing: 0,
            unknown: 0
        }
    );
    Ok(())
}

#[test]
fn both_lengths_are_checked_before_cell_values() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    let blocks = vec![Cell::Unknown; BLOCK_CELLS];
    assert_eq!(
        d.replace_complete(&blocks, &[]),
        Err(DraftError::DomainLength {
            domain: Domain::Biomes,
            expected: 1536,
            actual: 0
        })
    );
    assert_eq!(
        d.replace_complete(&[], &[]),
        Err(DraftError::DomainLength {
            domain: Domain::Blocks,
            expected: 98304,
            actual: 0
        })
    );
    assert_eq!(d.block_coverage().missing, 98304);
    Ok(())
}

#[test]
fn excess_domain_length_is_refused_without_slicing_it_away() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    let (mut blocks, biomes) = full(1, 2);
    blocks.push(Cell::Id(OpaqueBlockId(3)));
    assert_eq!(
        d.replace_complete(&blocks, &biomes),
        Err(DraftError::DomainLength {
            domain: Domain::Blocks,
            expected: 98304,
            actual: 98305
        })
    );
    assert_eq!(d.block_coverage().missing, 98304);
    Ok(())
}

#[test]
fn unknown_blocks_refuse_at_first_stored_nonknown_index() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    let (mut blocks, biomes) = full(1, 2);
    blocks[7] = Cell::Unknown;
    blocks[8] = Cell::Missing;
    assert_eq!(
        d.replace_complete(&blocks, &biomes),
        Err(DraftError::UnknownCell {
            domain: Domain::Blocks,
            index: 7
        })
    );
    assert_eq!(
        d.require_complete(),
        Err(DraftError::MissingCell {
            domain: Domain::Blocks,
            index: 0
        })
    );
    Ok(())
}

#[test]
fn missing_biome_domain_is_not_replaced_by_block_values() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    let (blocks, _) = full(1, 2);
    let biomes = vec![Cell::Missing; BIOME_CELLS];
    assert_eq!(
        d.replace_complete(&blocks, &biomes),
        Err(DraftError::MissingCell {
            domain: Domain::Biomes,
            index: 0
        })
    );
    assert_eq!(d.block_coverage().known, 0);
    Ok(())
}

#[test]
fn late_biome_refusal_preserves_both_previously_complete_domains() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    let (old_blocks, old_biomes) = full(17, 29);
    d.replace_complete(&old_blocks, &old_biomes)
        .map_err(|e| format!("{e:?}"))?;
    let (next_blocks, mut next_biomes) = full(31, 43);
    next_biomes[1535] = Cell::Unknown;
    assert_eq!(
        d.replace_complete(&next_blocks, &next_biomes),
        Err(DraftError::UnknownCell {
            domain: Domain::Biomes,
            index: 1535
        })
    );
    assert_eq!(d.block_cells(), old_blocks);
    assert_eq!(d.biome_cells(), old_biomes);
    assert_eq!(d.require_complete(), Ok(()));
    Ok(())
}

#[test]
fn draft_inputs_are_copied_and_prior_independent_owners_stay_unchanged() -> Result<(), String> {
    let mut prior = draft(0, 0)?;
    let mut next = draft(0, 0)?;
    let (mut blocks, mut biomes) = full(5, 7);
    prior
        .replace_complete(&blocks, &biomes)
        .map_err(|e| format!("{e:?}"))?;
    blocks[0] = Cell::Id(OpaqueBlockId(11));
    biomes[0] = Cell::Id(OpaqueBiomeId(13));
    next.replace_complete(&blocks, &biomes)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(prior.block_id(block(0, -64, 0)), Ok(OpaqueBlockId(5)));
    assert_eq!(prior.biome_id(quart(0, -16, 0)), Ok(OpaqueBiomeId(7)));
    assert_eq!(next.block_id(block(0, -64, 0)), Ok(OpaqueBlockId(11)));
    assert_eq!(next.biome_id(quart(0, -16, 0)), Ok(OpaqueBiomeId(13)));
    Ok(())
}

#[test]
fn incremental_coverage_requires_every_block_and_every_quart_biome() -> Result<(), String> {
    let mut d = draft(-1, 0)?;
    for y in -64..320 {
        for z in 0..16 {
            for x in -16..0 {
                d.set_block(block(x, y, z), Cell::Id(OpaqueBlockId(21)))
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
    }
    assert_eq!(d.block_coverage().known, 98304);
    assert_eq!(
        d.require_complete(),
        Err(DraftError::MissingCell {
            domain: Domain::Biomes,
            index: 0
        })
    );
    for y in -16..80 {
        for z in 0..4 {
            for x in -4..0 {
                d.set_biome(quart(x, y, z), Cell::Id(OpaqueBiomeId(34)))
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
    }
    assert_eq!(d.biome_coverage().known, 1536);
    assert_eq!(d.require_complete(), Ok(()));
    Ok(())
}

#[test]
fn completeness_refusal_never_changes_a_partially_known_draft() -> Result<(), String> {
    let mut d = draft(0, 0)?;
    d.set_block(block(0, -64, 0), Cell::Unknown)
        .map_err(|e| format!("{e:?}"))?;
    let (before_blocks, before_biomes) = (d.block_cells().to_vec(), d.biome_cells().to_vec());
    assert_eq!(
        d.require_complete(),
        Err(DraftError::UnknownCell {
            domain: Domain::Blocks,
            index: 0
        })
    );
    assert_eq!(d.block_cells(), before_blocks);
    assert_eq!(d.biome_cells(), before_biomes);
    Ok(())
}
