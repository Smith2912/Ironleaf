use ironleaf_integration::{
    loading_chunk::MAXIMUM_CHUNK_BYTES,
    normal_region::{
        AIR, BEDROCK, DIRT, GRASS, NormalRegion, NormalRegionError, OAK_LEAVES, OAK_LOG,
        REGION_CHUNK_BIOMES, REGION_CHUNKS, SHORT_GRASS, STONE, SURFACE,
        generate_full_depth_region, group_chunk_payloads, stage_disposable_editor_chunk_batch,
    },
    session::SessionError,
};
use ironleaf_java::{
    chunk_semantics::{ChunkGeometry, SemanticLimits, decode_heightmaps},
    core_profile::CandidateCoreProfile,
    section_wire::{
        FiniteBlockCatalogue, MAXIMUM_BYTES, MAXIMUM_CELLS, MAXIMUM_COMPARISONS, SectionLimits,
        decode_section_with_catalogue,
    },
};
use ironleaf_model::{BlockPos, ChunkPos, WorldError};
use ironleaf_sim::{
    BlockCommand,
    player_motion::{MotionProfile, PlayerMotionState},
};
use ironleaf_wire::primitive::decode_varint;

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

fn integer(bytes: &[u8], offset: &mut usize) -> Result<usize, String> {
    let (value, consumed) =
        decode_varint(bytes.get(*offset..).ok_or("varint offset")?).map_err(show)?;
    *offset += consumed;
    usize::try_from(value).map_err(show)
}

fn skip_palette(bytes: &[u8], offset: &mut usize, cells: usize) -> Result<(), String> {
    let bits = usize::from(*bytes.get(*offset).ok_or("palette bits")?);
    *offset += 1;
    if bits == 0 {
        integer(bytes, offset)?;
    } else {
        if bits > 8 {
            return Err("unexpected palette width".into());
        }
        let entries = integer(bytes, offset)?;
        for _ in 0..entries {
            integer(bytes, offset)?;
        }
        *offset += cells.div_ceil(64 / bits) * 8;
    }
    Ok(())
}

#[test]
fn full_depth_residents_and_wire_sections_agree_on_every_cell() -> Result<(), String> {
    let center = ChunkPos { x: 0, z: 0 };
    let editor = generate_full_depth_region(0, center).map_err(show)?;
    assert!(editor.prepare_checkpoint().is_err());
    let profile = CandidateCoreProfile::new().map_err(show)?;
    let budget = 768 * 1024;
    let chunks = stage_disposable_editor_chunk_batch(&editor, &profile, budget).map_err(show)?;
    let catalogue =
        FiniteBlockCatalogue::new(0, &[0, 1, 9, 10, 14, 88, 140, 294, 2363]).map_err(show)?;
    assert_eq!(chunks.len(), REGION_CHUNKS);
    let mut cave_cells = 0;
    let mut cover = 0;
    let mut east_seam_tree = false;
    let geometry = ChunkGeometry::new(-64, 384).map_err(show)?;
    for chunk in chunks {
        let mut found = [0_usize; 8];
        let mut expected_heights = [[0_u16; 256]; 3];
        let mut offset = 8 + 895;
        let maps = decode_heightmaps(
            &chunk.payload[8..offset],
            geometry,
            SemanticLimits { maximum_bytes: 895 },
        )
        .map_err(show)?;
        let section_bytes = integer(&chunk.payload, &mut offset)?;
        let end = offset + section_bytes;
        for section in 0..24 {
            let start = offset;
            offset += 4;
            skip_palette(&chunk.payload, &mut offset, 4096)?;
            skip_palette(&chunk.payload, &mut offset, 64)?;
            let decoded = decode_section_with_catalogue(
                chunk.payload.get(start..offset).ok_or("section bounds")?,
                &catalogue,
                SectionLimits {
                    maximum_bytes: MAXIMUM_BYTES,
                    maximum_cells: MAXIMUM_CELLS,
                    maximum_comparisons: MAXIMUM_COMPARISONS,
                },
            )
            .map_err(show)?;
            assert_eq!(decoded.biomes, [0; 64]); // Qualified scoped Plains.
            for (index, actual) in decoded.blocks.into_iter().enumerate() {
                let pos = BlockPos {
                    x: chunk.position.x * 16 + (index % 16) as i32,
                    y: -64 + section * 16 + (index / 256) as i32,
                    z: chunk.position.z * 16 + (index / 16 % 16) as i32,
                };
                let (kind, expected) = match editor.block(pos).map_err(show)? {
                    AIR => (0, 0),
                    STONE => (1, 1),
                    GRASS => (2, 9),
                    DIRT => (3, 10),
                    BEDROCK => (4, 88),
                    OAK_LOG => (5, 140),
                    OAK_LEAVES => (6, 294),
                    SHORT_GRASS => (7, 2363),
                    state => return Err(format!("unexpected generated state {state:?}")),
                };
                let below = BlockPos {
                    y: pos.y - 1,
                    ..pos
                };
                if actual == 2363 {
                    assert_eq!(editor.block(below).map_err(show)?, GRASS);
                    cover += 1;
                }
                if actual == 140
                    && matches!(pos.x, 15 | 16)
                    && editor.block(below).map_err(show)? == GRASS
                {
                    east_seam_tree |= (2..=6).any(|above| {
                        [15, 16].into_iter().all(|x| {
                            editor.block(BlockPos {
                                x,
                                y: pos.y + above,
                                ..pos
                            }) == Ok(OAK_LEAVES)
                        })
                    });
                }
                let column = index % 256;
                let height = u16::try_from(pos.y + 65).map_err(show)?;
                if actual != 0 {
                    expected_heights[0][column] = height;
                }
                if !matches!(actual, 0 | 2363) {
                    expected_heights[1][column] = height;
                }
                if !matches!(actual, 0 | 294 | 2363) {
                    expected_heights[2][column] = height;
                }
                if pos.y == -64 {
                    assert_eq!(actual, 88);
                }
                if pos.y < 40
                    && actual == 0
                    && editor.block(BlockPos { y: 40, ..pos }).map_err(show)? == STONE
                {
                    cave_cells += 1;
                }
                found[kind] += 1;
                assert_eq!(actual, expected, "{pos:?}");
            }
        }
        assert_eq!(offset, end);
        assert!(found[0] > 0);
        assert!(found[1] > 4096, "depth reverted to the surface shell");
        assert_eq!(found[2], 256);
        assert!(found[3] > 0 && found[3] <= 3 * 256);
        assert_eq!(found[4], 256);
        assert_eq!(maps.maps().len(), 3);
        for (index, kind) in [1, 4, 5].into_iter().enumerate() {
            let map = &maps.maps()[index];
            assert_eq!(map.kind(), kind);
            assert_eq!(map.values(geometry).map_err(show)?, expected_heights[index]);
        }
    }
    assert!(cover > 0, "seed 0 must produce short grass");
    assert!(east_seam_tree, "one tree crown must span X=15 and X=16");
    assert!(
        cave_cells > 0,
        "depth filled instead of preserving cave air"
    );
    Ok(())
}

#[test]
fn generated_residents_supply_the_same_mixed_materials_to_motion_and_packets() -> Result<(), String>
{
    let center = ChunkPos { x: 0, z: 0 };
    let mut region = NormalRegion::generate(0, center).map_err(show)?;
    assert_eq!(region.world().resident_count(), 9);
    assert!(matches!(
        region.world().prepare_checkpoint(center),
        Err(SessionError::PersistenceDisabled)
    ));
    let profile = CandidateCoreProfile::new().map_err(show)?;
    let biome = profile
        .id("minecraft:worldgen/biome", "minecraft:plains")
        .map_err(show)?;
    let budget = REGION_CHUNKS * MAXIMUM_CHUNK_BYTES;
    assert!(region.stage_chunk_batch(&profile, 1).is_err());
    assert!(matches!(
        region.stage_chunk_batch_with_biomes(&profile, budget, |_| None),
        Err(NormalRegionError::MissingBiomes(position)) if position == center
    ));
    let mut unqualified = ["minecraft:plains"; REGION_CHUNK_BIOMES];
    unqualified[1535] = "minecraft:forest";
    assert!(matches!(
        region.stage_chunk_batch_with_biomes(&profile, budget, |_| Some(&unqualified)),
        Err(NormalRegionError::Profile(_))
    ));
    let batch = region.stage_chunk_batch(&profile, budget).map_err(show)?;
    assert_eq!(batch[0].position, center);
    let groups = group_chunk_payloads(&batch, 200_000).map_err(show)?;
    assert!(groups.len() > 1);
    assert!(
        groups
            .iter()
            .flat_map(|group| group.iter())
            .map(|chunk| chunk.position)
            .eq(batch.iter().map(|chunk| chunk.position))
    );
    assert!(
        groups
            .iter()
            .all(|group| group.iter().map(|chunk| chunk.payload.len()).sum::<usize>() <= 200_000)
    );
    assert!(group_chunk_payloads(&batch, 1).is_err());
    let catalogue = FiniteBlockCatalogue::new(0, &[0, 1, 14]).map_err(show)?;
    let mut received = std::collections::BTreeSet::new();
    for chunk in &batch {
        assert!(received.insert(chunk.position));
        assert_eq!(chunk.revision, 0);
        assert_eq!(&chunk.payload[..4], &chunk.position.x.to_be_bytes());
        assert_eq!(&chunk.payload[4..8], &chunk.position.z.to_be_bytes());
        let mut offset = 8 + 895; // Current three fixed heightmaps.
        let length = integer(&chunk.payload, &mut offset)?;
        let sections_end = offset + length;
        let mut found = [false; 2];
        for section in 0..24 {
            let start = offset;
            offset += 4;
            skip_palette(&chunk.payload, &mut offset, 4096)?;
            skip_palette(&chunk.payload, &mut offset, 64)?;
            let decoded = decode_section_with_catalogue(
                chunk.payload.get(start..offset).ok_or("section bounds")?,
                &catalogue,
                SectionLimits {
                    maximum_bytes: MAXIMUM_BYTES,
                    maximum_cells: MAXIMUM_CELLS,
                    maximum_comparisons: MAXIMUM_COMPARISONS,
                },
            )
            .map_err(show)?;
            assert_eq!(decoded.biomes, [biome.wire_id(); 64]);
            for (index, actual) in decoded.blocks.into_iter().enumerate() {
                let position = BlockPos {
                    x: chunk.position.x * 16 + (index % 16) as i32,
                    y: -64 + section * 16 + (index / 256) as i32,
                    z: chunk.position.z * 16 + (index / 16 % 16) as i32,
                };
                let wanted = match region.world().block(position).map_err(show)? {
                    AIR => 0,
                    STONE => {
                        found[0] = true;
                        1
                    }
                    SURFACE => {
                        found[1] = true;
                        14
                    }
                    _ => return Err("unexpected resident material".into()),
                };
                assert_eq!(actual, wanted, "{position:?}");
            }
        }
        assert_eq!(offset, sections_end);
        assert_eq!(found, [true, true]);
    }
    assert_eq!(
        received.into_iter().collect::<Vec<_>>(),
        region.world().resident_positions().collect::<Vec<_>>()
    );
    assert_eq!(region.occupied(BlockPos { x: 32, y: 60, z: 0 }), None);
    let past_ceiling = BlockPos { x: 0, y: 320, z: 0 };
    assert_eq!(region.occupied(past_ceiling), None);
    assert!(matches!(
        region.apply_step(&[BlockCommand {
            position: past_ceiling,
            expected: AIR,
            replacement: STONE,
        }]),
        Err(NormalRegionError::InvalidEdit)
    ));
    assert_eq!(region.world().step(), 0);

    // Find a real supported pair of generated columns on the east seam.
    let motion =
        MotionProfile::new(0.41999998688697815, 0.08, 0.9800000190734863, 4.0).map_err(show)?;
    let scan = (1..15).flat_map(|z| (40..90).map(move |y| (y, z)));
    let (mut actor, y, z) = scan
        .filter_map(|(y, z)| {
            let across = [15, 16].into_iter().all(|x| {
                region.occupied(BlockPos { x, y: y - 1, z }) == Some(true)
                    && region.occupied(BlockPos { x, y, z }) == Some(false)
                    && region.occupied(BlockPos { x, y: y + 1, z }) == Some(false)
            });
            if !across {
                return None;
            }
            let actor = PlayerMotionState::new(
                motion,
                [15.6, f64::from(y), f64::from(z) + 0.5],
                0,
                |cell| region.occupied(cell),
            )
            .ok()?;
            actor.snapshot().grounded.then_some((actor, y, z))
        })
        .next()
        .ok_or("generated seam needs a supported lane")?;
    for tick in 1..=2 {
        actor
            .prepare_step(tick, [0.3, 0.0], 256, |cell| region.occupied(cell))
            .map_err(show)?
            .commit();
        assert!(actor.snapshot().grounded);
    }
    assert!(actor.snapshot().position[0] > 16.0);
    let cell = BlockPos { x: 16, y: y - 1, z };
    let material = region.world().block(cell).map_err(show)?;
    let command = BlockCommand {
        position: cell,
        expected: material,
        replacement: AIR,
    };
    {
        let prepared = region.prepare_edit(command).map_err(show)?;
        assert_eq!(prepared.occupied_after(cell), Some(false));
        assert_eq!(
            prepared.occupied_after(BlockPos { x: 15, ..cell }),
            Some(true)
        );
        assert_eq!(prepared.occupied_after(BlockPos { x: 32, ..cell }), None);
        // Simulate a refused output admission by dropping the staged edit.
    }
    assert_eq!(region.occupied(cell), Some(true));
    assert_eq!(region.world().step(), 0);
    let committed = region.prepare_edit(command).map_err(show)?.commit();
    assert_eq!(committed.step, 1);
    assert!(committed.result.is_ok());
    assert_eq!(region.occupied(cell), Some(false));
    let revised = region.stage_chunk_batch(&profile, budget).map_err(show)?;
    let east = |chunks: &[ironleaf_integration::normal_region::StagedRegionChunk]| {
        chunks
            .iter()
            .position(|entry| entry.position == ChunkPos { x: 1, z: 0 })
            .ok_or("east resident")
    };
    assert_eq!(revised[east(&revised)?].revision, 1);
    assert_ne!(
        revised[east(&revised)?].payload,
        batch[east(&batch)?].payload
    );
    region.unload(ChunkPos { x: 1, z: 0 }).map_err(show)?;
    assert_eq!(region.world().block(cell), Err(WorldError::Unavailable));
    assert!(matches!(
        region.stage_chunk_batch(&profile, budget),
        Err(NormalRegionError::UnavailableResident(_))
    ));
    let snapshot = actor.snapshot();
    assert!(
        actor
            .prepare_step(3, [0.1, 0.0], 256, |cell| region.occupied(cell))
            .is_err()
    );
    assert_eq!(actor.snapshot(), snapshot);
    assert_eq!(actor.tick(), 2);
    Ok(())
}

#[test]
fn region_breakable_and_replaceable_predicates_match_plains_scope() {
    use ironleaf_integration::normal_region::{is_region_breakable, is_region_replaceable};
    for breakable in [
        SURFACE,
        STONE,
        GRASS,
        DIRT,
        OAK_LOG,
        OAK_LEAVES,
        SHORT_GRASS,
    ] {
        assert!(
            is_region_breakable(breakable),
            "{breakable:?} should be breakable"
        );
        assert_eq!(
            is_region_replaceable(breakable),
            breakable == SHORT_GRASS,
            "{breakable:?} replaceability mismatch"
        );
    }
    assert!(!is_region_breakable(AIR));
    assert!(!is_region_breakable(BEDROCK));
    assert!(!is_region_replaceable(AIR));
    assert!(!is_region_replaceable(BEDROCK));
}
