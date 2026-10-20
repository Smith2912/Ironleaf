//! Original logical batch fixtures, not generated worlds or semantic mappings.
use ironleaf_integration::chunk_output_batch_projection::{
    BATCH_CELLS, BATCH_STORAGE_BYTES, BatchError, BatchLimits, SECTION_COUNT,
    project_chunk_output_batch as project,
};
use ironleaf_integration::chunk_output_projection::{
    BiomeMapping, BiomeRegistryMap, ChunkOutputProjectionError as SectionError,
};
use ironleaf_integration::section_projection::{
    MAXIMUM_PROJECTION_COMPARISONS, MapLimits, ProjectionCredits, StateMapping, StateRegistryMap,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_world::chunk_output::{
    BIOME_CELLS, BLOCK_CELLS, Cell, ChunkOutputDraft, Domain, DraftError, DraftLimits,
    OpaqueBiomeId, OpaqueBlockId, QuartPos, STORAGE_BYTES, TOTAL_CELLS,
};

fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
const CHUNK: ChunkPos = ChunkPos { x: -1, z: -2 };
fn limits() -> BatchLimits {
    BatchLimits {
        maximum_cells: 99840,
        maximum_comparisons: MAXIMUM_PROJECTION_COMPARISONS,
        maximum_storage_bytes: BATCH_STORAGE_BYTES,
    }
}
fn credits() -> ProjectionCredits {
    ProjectionCredits {
        cells: 99840,
        comparisons: 99840,
    }
}
fn blank() -> Result<ChunkOutputDraft, String> {
    ChunkOutputDraft::new(
        CHUNK,
        DraftLimits {
            maximum_cells: TOTAL_CELLS,
            maximum_storage_bytes: STORAGE_BYTES,
        },
    )
    .map_err(show)
}
fn ready() -> Result<ChunkOutputDraft, String> {
    let mut d = blank()?;
    d.replace_complete(
        &vec![Cell::Id(OpaqueBlockId(7)); BLOCK_CELLS],
        &vec![Cell::Id(OpaqueBiomeId(9)); BIOME_CELLS],
    )
    .map_err(show)?;
    Ok(d)
}
fn block_map(entries: &[StateMapping]) -> Result<StateRegistryMap, String> {
    StateRegistryMap::new(
        entries,
        MapLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)
}
fn blocks() -> Result<StateRegistryMap, String> {
    block_map(&[StateMapping {
        state: BlockState(7),
        external_id: 17,
    }])
}
fn biome_map(entries: &[BiomeMapping]) -> Result<BiomeRegistryMap, String> {
    BiomeRegistryMap::new(
        entries,
        MapLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)
}
fn biomes() -> Result<BiomeRegistryMap, String> {
    biome_map(&[BiomeMapping {
        biome: OpaqueBiomeId(9),
        external_id: 23,
    }])
}
fn last_block() -> BlockPos {
    BlockPos {
        x: -1,
        y: 319,
        z: -17,
    }
}
fn last_biome() -> QuartPos {
    QuartPos {
        x: -1,
        y: 79,
        z: -5,
    }
}

#[test]
fn full_batch_has24_ordered_sections_and_exact_total_charge() -> Result<(), String> {
    assert_eq!((SECTION_COUNT, BATCH_CELLS), (24, 99840));
    let d = ready()?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = ProjectionCredits {
        cells: 99851,
        comparisons: 99863,
    };
    let batch = project(&d, &bm, &qm, limits(), &mut w).map_err(show)?;
    assert_eq!(batch.sections().len(), 24);
    assert_eq!(batch.chunk(), CHUNK);
    for (i, s) in batch.sections().iter().enumerate() {
        assert_eq!(s.base_y(), -64 + 16 * i as i32);
        assert_eq!(s.chunk(), CHUNK);
        assert_eq!((s.blocks().len(), s.biomes().len()), (4096, 64));
        assert!(s.blocks().iter().all(|id| id.value() == 17));
        assert!(s.biomes().iter().all(|id| id.value() == 23));
    }
    assert_eq!(
        (batch.sections()[0].base_y(), batch.sections()[23].base_y()),
        (-64, 304)
    );
    assert_eq!(
        (batch.charged_work().cells, batch.charged_work().comparisons),
        (99840, 99840)
    );
    assert_eq!((w.cells, w.comparisons), (11, 23));
    Ok(())
}

#[test]
fn distinct_per_section_block_and_biome_markers_preserve_order() -> Result<(), String> {
    let mut d = ready()?;
    let mut bs = vec![StateMapping {
        state: BlockState(7),
        external_id: 17,
    }];
    let mut qs = vec![BiomeMapping {
        biome: OpaqueBiomeId(9),
        external_id: 23,
    }];
    for i in 0..24 {
        let y = -64 + 16 * i;
        d.set_block(
            BlockPos { x: -16, y, z: -32 },
            Cell::Id(OpaqueBlockId((100 + i) as u32)),
        )
        .map_err(show)?;
        d.set_biome(
            QuartPos {
                x: -4,
                y: y / 4,
                z: -8,
            },
            Cell::Id(OpaqueBiomeId((200 + i) as u32)),
        )
        .map_err(show)?;
        bs.push(StateMapping {
            state: BlockState((100 + i) as u32),
            external_id: 1000 + i,
        });
        qs.push(BiomeMapping {
            biome: OpaqueBiomeId((200 + i) as u32),
            external_id: 2000 + i,
        });
    }
    let bm = block_map(&bs)?;
    let qm = biome_map(&qs)?;
    let mut w = ProjectionCredits {
        cells: 99840,
        comparisons: 2496000,
    };
    let batch = project(&d, &bm, &qm, limits(), &mut w).map_err(show)?;
    for (i, s) in batch.sections().iter().enumerate() {
        assert_eq!(s.blocks()[0].value(), 1000 + i as i32);
        assert_eq!(s.biomes()[0].value(), 2000 + i as i32);
        assert_eq!(s.blocks()[4095].value(), 17);
        assert_eq!(s.biomes()[63].value(), 23);
    }
    assert_eq!((w.cells, w.comparisons), (0, 0));
    Ok(())
}

#[test]
fn policy_ceilings_refuse_before_missing_source_cells() -> Result<(), String> {
    let d = blank()?;
    let bm = blocks()?;
    let qm = biomes()?;
    for l in [
        BatchLimits {
            maximum_cells: 99841,
            ..limits()
        },
        BatchLimits {
            maximum_comparisons: MAXIMUM_PROJECTION_COMPARISONS + 1,
            ..limits()
        },
    ] {
        let mut w = credits();
        assert_eq!(
            project(&d, &bm, &qm, l, &mut w).err(),
            Some(BatchError::InvalidLimits)
        );
        assert_eq!((w.cells, w.comparisons), (99840, 99840));
    }
    Ok(())
}

#[test]
fn aggregate_cell_limit_is_not_a_single_section_allowance() -> Result<(), String> {
    let d = blank()?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(
            &d,
            &bm,
            &qm,
            BatchLimits {
                maximum_cells: 99839,
                ..limits()
            },
            &mut w
        )
        .err(),
        Some(BatchError::CellLimit)
    );
    assert_eq!((w.cells, w.comparisons), (99840, 99840));
    Ok(())
}

#[test]
fn logical_allocation_budget_is_admitted_before_staging() -> Result<(), String> {
    let d = blank()?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(
            &d,
            &bm,
            &qm,
            BatchLimits {
                maximum_storage_bytes: BATCH_STORAGE_BYTES - 1,
                ..limits()
            },
            &mut w
        )
        .err(),
        Some(BatchError::StorageLimit)
    );
    assert_eq!((w.cells, w.comparisons), (99840, 99840));
    Ok(())
}

#[test]
fn larger_storage_budget_never_expands_section_count() -> Result<(), String> {
    let d = ready()?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    let v = project(
        &d,
        &bm,
        &qm,
        BatchLimits {
            maximum_storage_bytes: usize::MAX,
            ..limits()
        },
        &mut w,
    )
    .map_err(show)?;
    assert_eq!(v.sections().len(), 24);
    assert_eq!(v.charged_work().cells, 99840);
    Ok(())
}

#[test]
fn combined_comparison_limit_is_checked_for_all24_sections() -> Result<(), String> {
    let d = blank()?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(
            &d,
            &bm,
            &qm,
            BatchLimits {
                maximum_comparisons: 99839,
                ..limits()
            },
            &mut w
        )
        .err(),
        Some(BatchError::ComparisonLimit)
    );
    assert_eq!((w.cells, w.comparisons), (99840, 99840));
    Ok(())
}

#[test]
fn caller_cells_and_comparisons_are_each_preflighted() -> Result<(), String> {
    let d = blank()?;
    let bm = blocks()?;
    let qm = biomes()?;
    for (cells, comparisons) in [(99839, 99840), (99840, 99839), (4160, 4160), (0, 0)] {
        let mut w = ProjectionCredits { cells, comparisons };
        assert_eq!(
            project(&d, &bm, &qm, limits(), &mut w).err(),
            Some(BatchError::WorkLimit)
        );
        assert_eq!((w.cells, w.comparisons), (cells, comparisons));
    }
    Ok(())
}

#[test]
fn aggregate_ceiling_is_not_multiplied_by_section_count() -> Result<(), String> {
    let d = blank()?;
    let entries: Vec<_> = (0..171)
        .map(|id| StateMapping {
            state: BlockState(id),
            external_id: 0,
        })
        .collect();
    let bm = block_map(&entries)?;
    let qm = biomes()?;
    let mut w = ProjectionCredits {
        cells: 99840,
        comparisons: MAXIMUM_PROJECTION_COMPARISONS,
    };
    assert_eq!(
        project(&d, &bm, &qm, limits(), &mut w).err(),
        Some(BatchError::ComparisonLimit)
    );
    assert_eq!(
        (w.cells, w.comparisons),
        (99840, MAXIMUM_PROJECTION_COMPARISONS)
    );
    Ok(())
}

#[test]
fn near_ceiling_valid_map_charges_full_declared_lookup_work() -> Result<(), String> {
    let d = ready()?;
    let entries: Vec<_> = (0..170)
        .map(|id| StateMapping {
            state: BlockState(id),
            external_id: 0,
        })
        .collect();
    let bm = block_map(&entries)?;
    let qm = biomes()?;
    let mut w = ProjectionCredits {
        cells: 99840,
        comparisons: 16713216,
    };
    let v = project(&d, &bm, &qm, limits(), &mut w).map_err(show)?;
    assert_eq!(v.charged_work().comparisons, 16713216);
    assert_eq!((w.cells, w.comparisons), (0, 0));
    Ok(())
}

#[test]
fn missing_first_block_reports_section0_and_preserves_credits() -> Result<(), String> {
    let d = blank()?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, limits(), &mut w).err(),
        Some(BatchError::Section {
            index: 0,
            error: SectionError::Draft(DraftError::MissingCell {
                domain: Domain::Blocks,
                index: 0
            })
        })
    );
    assert_eq!((w.cells, w.comparisons), (99840, 99840));
    Ok(())
}

#[test]
fn missing_last_block_rolls_back_private_work_from23_prior_sections() -> Result<(), String> {
    let mut d = ready()?;
    d.set_block(last_block(), Cell::Missing).map_err(show)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let before = (d.block_cells().to_vec(), d.biome_cells().to_vec());
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, limits(), &mut w).err(),
        Some(BatchError::Section {
            index: 23,
            error: SectionError::Draft(DraftError::MissingCell {
                domain: Domain::Blocks,
                index: 98303
            })
        })
    );
    assert_eq!((w.cells, w.comparisons), (99840, 99840));
    assert_eq!(d.block_cells(), before.0);
    assert_eq!(d.biome_cells(), before.1);
    Ok(())
}

#[test]
fn unknown_last_biome_is_not_completed_by_the_other_sections() -> Result<(), String> {
    let mut d = ready()?;
    d.set_biome(last_biome(), Cell::Unknown).map_err(show)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, limits(), &mut w).err(),
        Some(BatchError::Section {
            index: 23,
            error: SectionError::Draft(DraftError::UnknownCell {
                domain: Domain::Biomes,
                index: 1535
            })
        })
    );
    assert_eq!((w.cells, w.comparisons), (99840, 99840));
    Ok(())
}

#[test]
fn unmapped_last_block_refuses_after_earlier_private_staging() -> Result<(), String> {
    let mut d = ready()?;
    d.set_block(last_block(), Cell::Id(OpaqueBlockId(77)))
        .map_err(show)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, limits(), &mut w).err(),
        Some(BatchError::Section {
            index: 23,
            error: SectionError::Projection(
                ironleaf_integration::section_projection::ProjectionError::UnmappedState(
                    BlockState(77)
                )
            )
        })
    );
    assert_eq!((w.cells, w.comparisons), (99840, 99840));
    Ok(())
}

#[test]
fn late_unmapped_biome_preserves_prior_successful_output_and_new_credits() -> Result<(), String> {
    let mut d = ready()?;
    d.set_biome(last_biome(), Cell::Id(OpaqueBiomeId(77)))
        .map_err(show)?;
    let bm = blocks()?;
    let good = biome_map(&[
        BiomeMapping {
            biome: OpaqueBiomeId(9),
            external_id: 23,
        },
        BiomeMapping {
            biome: OpaqueBiomeId(77),
            external_id: 70,
        },
    ])?;
    let bad = biomes()?;
    let mut old_work = ProjectionCredits {
        cells: 99840,
        comparisons: 101376,
    };
    let prior = project(&d, &bm, &good, limits(), &mut old_work).map_err(show)?;
    assert_eq!((old_work.cells, old_work.comparisons), (0, 0));
    let mut next_work = credits();
    assert_eq!(
        project(&d, &bm, &bad, limits(), &mut next_work).err(),
        Some(BatchError::Section {
            index: 23,
            error: SectionError::UnmappedBiome(OpaqueBiomeId(77))
        })
    );
    assert_eq!((next_work.cells, next_work.comparisons), (99840, 99840));
    assert_eq!(prior.sections().len(), 24);
    assert_eq!(prior.sections()[0].blocks()[0].value(), 17);
    assert_eq!(prior.sections()[23].biomes()[63].value(), 70);
    Ok(())
}

#[test]
fn retry_after_late_source_repair_debits_only_the_complete_batch() -> Result<(), String> {
    let mut d = ready()?;
    d.set_biome(last_biome(), Cell::Missing).map_err(show)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert!(project(&d, &bm, &qm, limits(), &mut w).is_err());
    assert_eq!((w.cells, w.comparisons), (99840, 99840));
    d.set_biome(last_biome(), Cell::Id(OpaqueBiomeId(9)))
        .map_err(show)?;
    let complete = project(&d, &bm, &qm, limits(), &mut w).map_err(show)?;
    assert_eq!(complete.sections()[23].biomes()[63].value(), 23);
    assert_eq!((w.cells, w.comparisons), (0, 0));
    Ok(())
}

#[test]
fn repeated_successes_preserve_earlier_batches_and_charge_exactly_once_each() -> Result<(), String>
{
    let d = ready()?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = ProjectionCredits {
        cells: 199680,
        comparisons: 199680,
    };
    let a = project(&d, &bm, &qm, limits(), &mut w).map_err(show)?;
    let b = project(&d, &bm, &qm, limits(), &mut w).map_err(show)?;
    assert_eq!(a.sections()[0].blocks(), b.sections()[0].blocks());
    assert_eq!(a.sections()[23].biomes(), b.sections()[23].biomes());
    assert_eq!((w.cells, w.comparisons), (0, 0));
    Ok(())
}

#[test]
fn empty_maps_do_not_create_zero_cost_default_output() -> Result<(), String> {
    let d = ready()?;
    let bm = block_map(&[])?;
    let qm = biome_map(&[])?;
    let mut work = ProjectionCredits {
        cells: 99840,
        comparisons: 0,
    };
    assert_eq!(
        project(&d, &bm, &qm, limits(), &mut work).err(),
        Some(BatchError::Section {
            index: 0,
            error: SectionError::Projection(
                ironleaf_integration::section_projection::ProjectionError::UnmappedState(
                    BlockState(7)
                )
            )
        })
    );
    assert_eq!((work.cells, work.comparisons), (99840, 0));
    Ok(())
}
