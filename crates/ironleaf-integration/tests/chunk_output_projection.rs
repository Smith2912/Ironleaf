//! Original logical fixtures only; IDs below have no qualified registry meaning.
use ironleaf_integration::chunk_output_projection::{
    BiomeMapError, BiomeMapping, BiomeRegistryMap, ChunkOutputProjectionError as Error,
    MAXIMUM_BIOME_MAPPINGS, TOTAL_SECTION_CELLS, project_chunk_output_section as project,
};
use ironleaf_integration::section_projection::{
    MAXIMUM_PROJECTION_COMPARISONS, MapLimits, ProjectionCredits, ProjectionError,
    ProjectionLimits, StateMapping, StateRegistryMap,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_world::chunk_output::{
    Cell, ChunkOutputDraft, Domain, DraftError, DraftLimits, OpaqueBiomeId, OpaqueBlockId,
    QuartPos, STORAGE_BYTES, TOTAL_CELLS,
};

fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn block(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn quart(x: i32, y: i32, z: i32) -> QuartPos {
    QuartPos { x, y, z }
}
fn limits() -> ProjectionLimits {
    ProjectionLimits {
        maximum_cells: 4160,
        maximum_comparisons: MAXIMUM_PROJECTION_COMPARISONS,
    }
}
fn credits() -> ProjectionCredits {
    ProjectionCredits {
        cells: 4160,
        comparisons: 4160,
    }
}
fn state_map(entries: &[StateMapping]) -> Result<StateRegistryMap, String> {
    StateRegistryMap::new(
        entries,
        MapLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)
}
fn blocks() -> Result<StateRegistryMap, String> {
    state_map(&[StateMapping {
        state: BlockState(7),
        external_id: 17,
    }])
}
fn biomes() -> Result<BiomeRegistryMap, String> {
    BiomeRegistryMap::new(
        &[BiomeMapping {
            biome: OpaqueBiomeId(9),
            external_id: 23,
        }],
        MapLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)
}
fn ready(chunk: ChunkPos, base_y: i32) -> Result<ChunkOutputDraft, String> {
    let mut d = ChunkOutputDraft::new(
        chunk,
        DraftLimits {
            maximum_cells: TOTAL_CELLS,
            maximum_storage_bytes: STORAGE_BYTES,
        },
    )
    .map_err(show)?;
    for y in base_y..base_y + 16 {
        for z in chunk.z * 16..chunk.z * 16 + 16 {
            for x in chunk.x * 16..chunk.x * 16 + 16 {
                d.set_block(block(x, y, z), Cell::Id(OpaqueBlockId(7)))
                    .map_err(show)?;
            }
        }
    }
    for y in base_y / 4..base_y / 4 + 4 {
        for z in chunk.z * 4..chunk.z * 4 + 4 {
            for x in chunk.x * 4..chunk.x * 4 + 4 {
                d.set_biome(quart(x, y, z), Cell::Id(OpaqueBiomeId(9)))
                    .map_err(show)?;
            }
        }
    }
    Ok(d)
}
const CHUNK: ChunkPos = ChunkPos { x: -1, z: -2 };

#[test]
fn literal_negative_section_layout_and_exact_combined_debit() -> Result<(), String> {
    let mut d = ready(CHUNK, -64)?;
    for p in [
        block(-15, -64, -32),
        block(-16, -64, -31),
        block(-16, -63, -32),
        block(-1, -49, -17),
    ] {
        d.set_block(p, Cell::Id(OpaqueBlockId(8))).map_err(show)?;
    }
    for p in [
        quart(-3, -16, -8),
        quart(-4, -16, -7),
        quart(-4, -15, -8),
        quart(-1, -13, -5),
    ] {
        d.set_biome(p, Cell::Id(OpaqueBiomeId(10))).map_err(show)?;
    }
    let bm = state_map(&[
        StateMapping {
            state: BlockState(7),
            external_id: 17,
        },
        StateMapping {
            state: BlockState(8),
            external_id: 37,
        },
    ])?;
    let qm = BiomeRegistryMap::new(
        &[
            BiomeMapping {
                biome: OpaqueBiomeId(9),
                external_id: 23,
            },
            BiomeMapping {
                biome: OpaqueBiomeId(10),
                external_id: 41,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)?;
    let before = (d.block_cells().to_vec(), d.biome_cells().to_vec());
    let mut work = ProjectionCredits {
        cells: 4201,
        comparisons: 8403,
    };
    let view = project(&d, &bm, &qm, -64, limits(), &mut work).map_err(show)?;
    assert_eq!((view.blocks().len(), view.biomes().len()), (4096, 64));
    for (i, v) in view.blocks().iter().enumerate() {
        assert_eq!(
            v.value(),
            if [1, 16, 256, 4095].contains(&i) {
                37
            } else {
                17
            }
        );
    }
    for (i, v) in view.biomes().iter().enumerate() {
        assert_eq!(v.value(), if [1, 4, 16, 63].contains(&i) { 41 } else { 23 });
    }
    assert_eq!(view.chunk(), CHUNK);
    assert_eq!(view.base_y(), -64);
    assert_eq!(
        (view.charged_work().cells, view.charged_work().comparisons),
        (4160, 8320)
    );
    assert_eq!((work.cells, work.comparisons), (41, 83));
    assert_eq!(d.block_cells(), before.0);
    assert_eq!(d.biome_cells(), before.1);
    Ok(())
}

#[test]
fn selected_section_does_not_require_unselected_domains_to_be_complete() -> Result<(), String> {
    let mut d = ready(CHUNK, 0)?;
    d.set_block(block(-16, -64, -32), Cell::Unknown)
        .map_err(show)?;
    assert!(d.require_complete().is_err());
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    let v = project(&d, &bm, &qm, 0, limits(), &mut w).map_err(show)?;
    assert_eq!(v.blocks()[0].value(), 17);
    assert_eq!(v.biomes()[0].value(), 23);
    assert_eq!((w.cells, w.comparisons), (0, 0));
    Ok(())
}

#[test]
fn top_aligned_section_keeps_native_quart_boundary() -> Result<(), String> {
    let d = ready(CHUNK, 304)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    let v = project(&d, &bm, &qm, 304, limits(), &mut w).map_err(show)?;
    assert_eq!(v.blocks()[4095].value(), 17);
    assert_eq!(v.biomes()[63].value(), 23);
    assert_eq!(v.base_y(), 304);
    Ok(())
}

#[test]
fn geometry_refusals_do_not_consume_work() -> Result<(), String> {
    let d = ready(CHUNK, -64)?;
    let bm = blocks()?;
    let qm = biomes()?;
    for y in [-80, -65, -63, -1, 305, 320, i32::MIN, i32::MAX] {
        let mut w = credits();
        assert_eq!(
            project(&d, &bm, &qm, y, limits(), &mut w).err(),
            Some(Error::Geometry)
        );
        assert_eq!((w.cells, w.comparisons), (4160, 4160));
    }
    Ok(())
}

#[test]
fn invalid_limit_ceiling_precedes_geometry() -> Result<(), String> {
    let d = ready(CHUNK, -64)?;
    let bm = blocks()?;
    let qm = biomes()?;
    for l in [
        ProjectionLimits {
            maximum_cells: 4161,
            maximum_comparisons: 4160,
        },
        ProjectionLimits {
            maximum_cells: 4160,
            maximum_comparisons: MAXIMUM_PROJECTION_COMPARISONS + 1,
        },
    ] {
        let mut w = credits();
        assert_eq!(
            project(&d, &bm, &qm, 3, l, &mut w).err(),
            Some(Error::Projection(ProjectionError::InvalidLimits))
        );
        assert_eq!(w.cells, 4160);
    }
    Ok(())
}

#[test]
fn combined_cell_policy_requires_biome_cells_too() -> Result<(), String> {
    let d = ready(CHUNK, -64)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(
            &d,
            &bm,
            &qm,
            -64,
            ProjectionLimits {
                maximum_cells: 4096,
                maximum_comparisons: 4160
            },
            &mut w
        )
        .err(),
        Some(Error::Projection(ProjectionError::CellLimit))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    Ok(())
}

#[test]
fn combined_comparison_policy_includes_biome_mapping() -> Result<(), String> {
    let d = ready(CHUNK, -64)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(
            &d,
            &bm,
            &qm,
            -64,
            ProjectionLimits {
                maximum_cells: 4160,
                maximum_comparisons: 4159
            },
            &mut w
        )
        .err(),
        Some(Error::Projection(ProjectionError::ComparisonLimit))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    Ok(())
}

#[test]
fn exhausted_cell_or_comparison_credits_are_preserved() -> Result<(), String> {
    let d = ready(CHUNK, -64)?;
    let bm = blocks()?;
    let qm = biomes()?;
    for (cells, comparisons) in [(4159, 4160), (4160, 4159), (0, 0)] {
        let mut w = ProjectionCredits { cells, comparisons };
        assert_eq!(
            project(&d, &bm, &qm, -64, limits(), &mut w).err(),
            Some(Error::Projection(ProjectionError::WorkLimit))
        );
        assert_eq!((w.cells, w.comparisons), (cells, comparisons));
    }
    Ok(())
}

#[test]
fn missing_block_refuses_with_draft_global_index() -> Result<(), String> {
    let mut d = ready(CHUNK, -64)?;
    d.set_block(block(-1, -49, -17), Cell::Missing)
        .map_err(show)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, -64, limits(), &mut w).err(),
        Some(Error::Draft(DraftError::MissingCell {
            domain: Domain::Blocks,
            index: 4095
        }))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    Ok(())
}

#[test]
fn unknown_block_does_not_become_air_or_an_opaque_zero() -> Result<(), String> {
    let mut d = ready(CHUNK, -64)?;
    d.set_block(block(-16, -64, -32), Cell::Unknown)
        .map_err(show)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, -64, limits(), &mut w).err(),
        Some(Error::Draft(DraftError::UnknownCell {
            domain: Domain::Blocks,
            index: 0
        }))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    Ok(())
}

#[test]
fn unmapped_block_refuses_without_charging_an_attempt() -> Result<(), String> {
    let mut d = ready(CHUNK, -64)?;
    d.set_block(block(-1, -49, -17), Cell::Id(OpaqueBlockId(99)))
        .map_err(show)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, -64, limits(), &mut w).err(),
        Some(Error::Projection(ProjectionError::UnmappedState(
            BlockState(99)
        )))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    Ok(())
}

#[test]
fn late_missing_biome_preserves_both_source_domains_and_all_credits() -> Result<(), String> {
    let mut d = ready(CHUNK, -64)?;
    d.set_biome(quart(-1, -13, -5), Cell::Missing)
        .map_err(show)?;
    let before = (d.block_cells().to_vec(), d.biome_cells().to_vec());
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, -64, limits(), &mut w).err(),
        Some(Error::Draft(DraftError::MissingCell {
            domain: Domain::Biomes,
            index: 63
        }))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    assert_eq!(d.block_cells(), before.0);
    assert_eq!(d.biome_cells(), before.1);
    Ok(())
}

#[test]
fn unknown_biome_is_not_replaced_by_fixed_biome_zero() -> Result<(), String> {
    let mut d = ready(CHUNK, 304)?;
    d.set_biome(quart(-1, 79, -5), Cell::Unknown)
        .map_err(show)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, 304, limits(), &mut w).err(),
        Some(Error::Draft(DraftError::UnknownCell {
            domain: Domain::Biomes,
            index: 1535
        }))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    Ok(())
}

#[test]
fn unmapped_biome_after_all_blocks_is_still_transactional() -> Result<(), String> {
    let mut d = ready(CHUNK, -64)?;
    d.set_biome(quart(-1, -13, -5), Cell::Id(OpaqueBiomeId(77)))
        .map_err(show)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, -64, limits(), &mut w).err(),
        Some(Error::UnmappedBiome(OpaqueBiomeId(77)))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    Ok(())
}

#[test]
fn biome_map_limits_precede_entry_validation() {
    let entries = [BiomeMapping {
        biome: OpaqueBiomeId(1),
        external_id: -1,
    }];
    assert_eq!(
        BiomeRegistryMap::new(
            &entries,
            MapLimits {
                maximum_entries: 4097
            }
        )
        .err(),
        Some(BiomeMapError::InvalidLimits)
    );
    assert_eq!(
        BiomeRegistryMap::new(&entries, MapLimits { maximum_entries: 0 }).err(),
        Some(BiomeMapError::MappingLimit)
    );
}

#[test]
fn biome_map_negative_and_duplicate_sources_are_explicit() {
    let entries = [
        BiomeMapping {
            biome: OpaqueBiomeId(1),
            external_id: 2,
        },
        BiomeMapping {
            biome: OpaqueBiomeId(1),
            external_id: -1,
        },
    ];
    assert_eq!(
        BiomeRegistryMap::new(&entries, MapLimits { maximum_entries: 2 }).err(),
        Some(BiomeMapError::NegativeId(-1))
    );
    let entries = [BiomeMapping {
        biome: OpaqueBiomeId(1),
        external_id: 2,
    }; 2];
    assert_eq!(
        BiomeRegistryMap::new(&entries, MapLimits { maximum_entries: 2 }).err(),
        Some(BiomeMapError::DuplicateBiome(OpaqueBiomeId(1)))
    );
}

#[test]
fn logical_biome_destination_aliases_are_allowed_but_not_semantic_identity() -> Result<(), String> {
    let mut d = ready(CHUNK, -64)?;
    d.set_biome(quart(-4, -16, -8), Cell::Id(OpaqueBiomeId(10)))
        .map_err(show)?;
    let qm = BiomeRegistryMap::new(
        &[
            BiomeMapping {
                biome: OpaqueBiomeId(9),
                external_id: 0,
            },
            BiomeMapping {
                biome: OpaqueBiomeId(10),
                external_id: 0,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)?;
    let bm = blocks()?;
    let mut w = ProjectionCredits {
        cells: 4160,
        comparisons: 4224,
    };
    let view = project(&d, &bm, &qm, -64, limits(), &mut w).map_err(show)?;
    assert!(view.biomes().iter().all(|v| v.value() == 0));
    assert_eq!((w.cells, w.comparisons), (0, 0));
    Ok(())
}

#[test]
fn empty_maps_are_not_implicit_defaults() -> Result<(), String> {
    let d = ready(CHUNK, -64)?;
    let bm = state_map(&[])?;
    let qm = biomes()?;
    let mut w = credits();
    assert_eq!(
        project(&d, &bm, &qm, -64, limits(), &mut w).err(),
        Some(Error::Projection(ProjectionError::UnmappedState(
            BlockState(7)
        )))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    let bm = blocks()?;
    let qm = BiomeRegistryMap::new(&[], MapLimits { maximum_entries: 0 }).map_err(show)?;
    assert!(qm.is_empty());
    assert_eq!(
        project(&d, &bm, &qm, -64, limits(), &mut w).err(),
        Some(Error::UnmappedBiome(OpaqueBiomeId(9)))
    );
    assert_eq!((w.cells, w.comparisons), (4160, 4160));
    Ok(())
}

#[test]
fn same_projection_retry_charges_only_the_successful_attempt() -> Result<(), String> {
    let d = ready(CHUNK, -64)?;
    let bm = blocks()?;
    let empty = BiomeRegistryMap::new(&[], MapLimits { maximum_entries: 0 }).map_err(show)?;
    let qm = biomes()?;
    let mut w = credits();
    assert!(project(&d, &bm, &empty, -64, limits(), &mut w).is_err());
    let v = project(&d, &bm, &qm, -64, limits(), &mut w).map_err(show)?;
    assert_eq!(v.blocks().len(), 4096);
    assert_eq!((w.cells, w.comparisons), (0, 0));
    Ok(())
}

#[test]
fn aggregate_comparison_ceiling_does_not_expand_for_maximal_block_maps() -> Result<(), String> {
    assert_eq!(MAXIMUM_BIOME_MAPPINGS, 4096);
    assert_eq!(TOTAL_SECTION_CELLS, 4160);
    let entries: Vec<_> = (0..4096)
        .map(|id| StateMapping {
            state: BlockState(id),
            external_id: 0,
        })
        .collect();
    let bm = state_map(&entries)?;
    let qm = biomes()?;
    let d = ready(CHUNK, -64)?;
    let mut w = ProjectionCredits {
        cells: 4160,
        comparisons: MAXIMUM_PROJECTION_COMPARISONS,
    };
    assert_eq!(
        project(&d, &bm, &qm, -64, limits(), &mut w).err(),
        Some(Error::Projection(ProjectionError::ComparisonLimit))
    );
    assert_eq!(
        (w.cells, w.comparisons),
        (4160, MAXIMUM_PROJECTION_COMPARISONS)
    );
    Ok(())
}

#[test]
fn repeated_successes_have_independent_owned_cells_and_exact_work() -> Result<(), String> {
    let d = ready(CHUNK, -64)?;
    let bm = blocks()?;
    let qm = biomes()?;
    let mut w = ProjectionCredits {
        cells: 8320,
        comparisons: 8320,
    };
    let a = project(&d, &bm, &qm, -64, limits(), &mut w).map_err(show)?;
    let b = project(&d, &bm, &qm, -64, limits(), &mut w).map_err(show)?;
    assert_eq!(a.blocks(), b.blocks());
    assert_eq!(a.biomes(), b.biomes());
    assert_eq!((w.cells, w.comparisons), (0, 0));
    Ok(())
}

#[test]
fn exact_biome_map_cap_is_bounded_and_charged_with_the_block_map() -> Result<(), String> {
    let entries: Vec<_> = (0..4096)
        .map(|id| BiomeMapping {
            biome: OpaqueBiomeId(id),
            external_id: 0,
        })
        .collect();
    let qm = BiomeRegistryMap::new(
        &entries,
        MapLimits {
            maximum_entries: 4096,
        },
    )
    .map_err(show)?;
    assert_eq!(qm.len(), 4096);
    assert!(!qm.is_empty());
    let d = ready(CHUNK, -64)?;
    let bm = blocks()?;
    let mut w = ProjectionCredits {
        cells: 4160,
        comparisons: 266240,
    };
    let view = project(&d, &bm, &qm, -64, limits(), &mut w).map_err(show)?;
    assert_eq!(view.charged_work().comparisons, 266240);
    assert_eq!((w.cells, w.comparisons), (0, 0));
    assert!(view.biomes().iter().all(|id| id.value() == 0));
    Ok(())
}

#[test]
fn maximal_nonnegative_output_words_are_retained_without_semantic_conversion() -> Result<(), String>
{
    let d = ready(CHUNK, -64)?;
    let bm = state_map(&[StateMapping {
        state: BlockState(7),
        external_id: i32::MAX,
    }])?;
    let qm = BiomeRegistryMap::new(
        &[BiomeMapping {
            biome: OpaqueBiomeId(9),
            external_id: i32::MAX,
        }],
        MapLimits { maximum_entries: 1 },
    )
    .map_err(show)?;
    let mut w = credits();
    let view = project(&d, &bm, &qm, -64, limits(), &mut w).map_err(show)?;
    assert_eq!(view.blocks()[0].value(), i32::MAX);
    assert_eq!(view.biomes()[63].value(), i32::MAX);
    Ok(())
}
