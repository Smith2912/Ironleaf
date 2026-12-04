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

#[test]
fn region_harvest_drops_placeables_and_wire_ids_match_plains_scope() -> Result<(), String> {
    use ironleaf_integration::normal_region::{
        APPLE_ITEM, DIRT_ITEM, OAK_LOG_ITEM, OAK_SAPLING_ITEM, STICK_ITEM, is_region_resource_item,
        region_harvest_drop, region_placeable_block, region_wire_item_id,
    };
    use ironleaf_sim::inventory::ItemId;

    let items = [
        (DIRT_ITEM, 55, Some((DIRT, 10))),
        (OAK_LOG_ITEM, 163, Some((OAK_LOG, 140))),
        (OAK_SAPLING_ITEM, 77, None),
        (STICK_ITEM, 1060, None),
        (APPLE_ITEM, 1007, None),
    ];
    for (item, wire_id, placeable) in items {
        assert!(is_region_resource_item(item), "{item:?}");
        assert_eq!(region_wire_item_id(item), Some(wire_id), "{item:?}");
        assert_eq!(region_placeable_block(item), placeable, "{item:?}");
    }
    for non_region in [ItemId(23), ItemId(24), ItemId(999)] {
        assert!(!is_region_resource_item(non_region));
        assert_eq!(region_wire_item_id(non_region), None);
        assert_eq!(region_placeable_block(non_region), None);
    }

    let pos = BlockPos { x: 16, y: 61, z: 7 };
    assert_eq!(region_harvest_drop(DIRT, pos, 0), Some(DIRT_ITEM));
    assert_eq!(region_harvest_drop(GRASS, pos, 0), Some(DIRT_ITEM));
    assert_eq!(region_harvest_drop(OAK_LOG, pos, 0), Some(OAK_LOG_ITEM));
    assert_eq!(region_harvest_drop(SHORT_GRASS, pos, 0), None);
    assert_eq!(region_harvest_drop(STONE, pos, 0), None);
    assert_eq!(region_harvest_drop(SURFACE, pos, 0), None);
    assert_eq!(region_harvest_drop(AIR, pos, 0), None);

    let mut saw_sapling = false;
    let mut saw_stick = false;
    let mut saw_apple = false;
    let mut saw_none = false;
    for rev in 0_u64..2000 {
        let leaf_pos = BlockPos {
            x: 16 + (rev as i32 % 5),
            y: 61 + ((rev / 5) as i32 % 3),
            z: 7,
        };
        match region_harvest_drop(OAK_LEAVES, leaf_pos, rev) {
            Some(item) if item == OAK_SAPLING_ITEM => saw_sapling = true,
            Some(item) if item == STICK_ITEM => saw_stick = true,
            Some(item) if item == APPLE_ITEM => saw_apple = true,
            None => saw_none = true,
            other => return Err(format!("unexpected OAK_LEAVES drop: {other:?}")),
        }
        if saw_sapling && saw_stick && saw_apple && saw_none {
            break;
        }
    }
    assert!(
        saw_sapling && saw_stick && saw_apple && saw_none,
        "OAK_LEAVES deterministic drops missing outcome: sapling={saw_sapling} stick={saw_stick} apple={saw_apple} none={saw_none}"
    );
    Ok(())
}

#[test]
fn region_survival_breaks_drops_picks_up_places_and_voluntary_drops_with_conservation()
-> Result<(), String> {
    use ironleaf_integration::{
        actors::ActorState,
        flat_initialization::FlatContext,
        fractional_survival::{
            FractionalError, FractionalSessionParts, FractionalSurvival, ResourceModeConfig,
        },
        mining_harvest::HarvestPolicy,
        mining_progress::{MiningProgress, MiningTiming},
        mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
        normal_region::{
            APPLE_ITEM, DIRT_ITEM, OAK_LOG_ITEM, OAK_SAPLING_ITEM, STICK_ITEM, region_harvest_drop,
        },
        peer_inventory::{GameplayMapping, ToolProjection, project_legacy_inventory},
        resource_custody::ResourceSessionSnapshot,
    };
    use ironleaf_sim::{
        ground_items::{GroundItems, GroundItemsSnapshot},
        inventory::{Inventory, InventorySession, InventorySource, ItemId, Stack, ToolWear},
    };

    let center = ChunkPos { x: 0, z: 0 };
    let editor = generate_full_depth_region(0, center).map_err(show)?;
    let spawn = (1..15)
        .flat_map(|z| (-63..318).rev().map(move |y| (y, z)))
        .find_map(|(y, z)| {
            ([15, 16].into_iter().all(|x| {
                editor.block(BlockPos { x, y: y - 1, z }) == Ok(GRASS)
                    && editor.block(BlockPos { x, y, z }) == Ok(AIR)
                    && editor.block(BlockPos { x, y: y + 1, z }) == Ok(AIR)
            }))
            .then_some(BlockPos { x: 15, y, z })
        })
        .ok_or("missing seam spawn")?;

    let profile =
        MiningResourceProfile::new(SURFACE, ItemId(23), 64, ItemId(24), 10).map_err(show)?;
    let timing = MiningTiming::new(30, 15)
        .map_err(show)?
        .with_delayed_completion(30, 15)
        .map_err(show)?;
    let config = ResourceModeConfig::new(
        profile,
        timing,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 2,
            maximum_staged_slots: 41,
            maximum_staged_entries: 512,
        },
        64,
        1024,
        2.0,
    )
    .map_err(show)?
    .for_full_depth_region(&editor);

    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    inventory
        .set_slot(
            1,
            Some(Stack::tool(ItemId(24), ToolWear::new(0, 10).map_err(show)?)),
        )
        .map_err(show)?;

    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let ground = GroundItems::from_snapshot(
        &GroundItemsSnapshot {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: Vec::new(),
        },
        64,
        1024,
    )
    .map_err(show)?;
    let cursor = InventorySession::new();
    let ledger = MiningResources::fresh(
        profile,
        ResourceView {
            editor: &editor,
            inventory: &inventory,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
    let mut survival = FractionalSurvival::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: spawn,
                inventory,
            },
            cursor,
            motion: None,
            resources: Some(resources),
        },
        context,
        config,
        None,
    )
    .map_err(show)?;

    let mut progress = MiningProgress::new(profile, timing);
    let mut next_seq = 1_i32;

    let assert_conserved =
        |survival: &FractionalSurvival, expected_destroyed: u64| -> Result<(), String> {
            let snap = survival
                .resource_snapshot()
                .map_err(show)?
                .ok_or("resources")?;
            assert_eq!(snap.ledger.destroyed_material, expected_destroyed);
            assert_eq!(snap.ledger.spent_wear, 0);
            Ok(())
        };
    assert_conserved(&survival, 0)?;

    let mut break_and_pickup = |survival: &mut FractionalSurvival,
                                progress: &mut MiningProgress,
                                target: BlockPos,
                                ticks: u64,
                                expect_drop: Option<ItemId>,
                                expected_destroyed: u64|
     -> Result<(), String> {
        let seq1 = next_seq;
        next_seq += 1;
        survival
            .prepare_mining_start(progress, seq1, target)
            .map_err(show)?
            .commit()
            .map_err(show)?;
        for _ in 0..ticks {
            let next = survival.resource_tick().ok_or("tick")? + 1;
            survival.prepare_resource_tick(next).map_err(show)?.commit();
        }
        let seq2 = next_seq;
        next_seq += 1;
        let intent = survival.harvest_intent(seq2, target).map_err(show)?;
        let report = survival
            .prepare_resource_harvest(progress, intent)
            .map_err(show)?
            .commit();
        assert_eq!(report.drop.map(|g| g.stack.item()), expect_drop);
        assert_conserved(survival, expected_destroyed)?;
        if let Some(dropped) = report.drop {
            for _ in 0..2 {
                let next = survival.resource_tick().ok_or("tick")? + 1;
                survival.prepare_resource_tick(next).map_err(show)?.commit();
            }
            let pickup = survival.pickup_intent(dropped.id).map_err(show)?;
            survival
                .prepare_resource_pickup(pickup)
                .map_err(show)?
                .commit();
            assert_conserved(survival, expected_destroyed)?;
        }
        Ok(())
    };

    // 1. Break GRASS at (spawn.x + 1, spawn.y - 1, spawn.z) and pick up DIRT_ITEM, then
    // place DIRT_ITEM at (spawn.x + 1, spawn.y, spawn.z) and break DIRT while holding DIRT_ITEM.
    let grass_pos = BlockPos {
        x: spawn.x + 1,
        y: spawn.y - 1,
        z: spawn.z,
    };
    let dirt_pos = BlockPos {
        y: spawn.y - 2,
        ..grass_pos
    };
    let placed_dirt_pos = BlockPos {
        y: spawn.y,
        ..grass_pos
    };
    assert_eq!(survival.editor().block(grass_pos), Ok(GRASS));
    assert_eq!(survival.editor().block(dirt_pos), Ok(DIRT));
    assert_eq!(survival.editor().block(placed_dirt_pos), Ok(AIR));
    break_and_pickup(
        &mut survival,
        &mut progress,
        grass_pos,
        18,
        Some(DIRT_ITEM),
        0,
    )?;

    let dirt_slot = survival
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == DIRT_ITEM && st.count() == 1))
        .ok_or("expected picked up DIRT_ITEM x1")?;

    // Place DIRT_ITEM into AIR at placed_dirt_pos, then select DIRT_ITEM after mining a second GRASS
    // or verify holding DIRT_ITEM while mining DIRT.
    let grass_two = (-1..=1)
        .flat_map(|dx| {
            (-1..=1).map(move |dz| BlockPos {
                x: spawn.x + dx,
                y: spawn.y - 1,
                z: spawn.z + dz,
            })
        })
        .find(|&p| {
            p != grass_pos
                && !(p.x == spawn.x && p.z == spawn.z)
                && survival.editor().block(p) == Ok(GRASS)
        })
        .ok_or("expected adjacent GRASS block near spawn")?;
    break_and_pickup(
        &mut survival,
        &mut progress,
        grass_two,
        18,
        Some(DIRT_ITEM),
        0,
    )?;

    // Place 1 DIRT_ITEM -> DIRT at placed_dirt_pos, leaving 1 DIRT_ITEM in dirt_slot.
    let place_actor_rev = survival.actor().map_err(show)?.revision;
    let place_world_rev = survival.editor().revision();
    survival
        .prepare_resource_placement(
            place_actor_rev,
            place_world_rev,
            placed_dirt_pos,
            AIR,
            dirt_slot,
        )
        .map_err(show)?
        .commit();
    assert_eq!(survival.editor().block(placed_dirt_pos), Ok(DIRT));
    assert_conserved(&survival, 0)?;

    // Hold DIRT_ITEM while mining DIRT at placed_dirt_pos -> drops & picks up DIRT_ITEM!
    progress.select_slot(dirt_slot as u8).map_err(show)?;
    break_and_pickup(
        &mut survival,
        &mut progress,
        placed_dirt_pos,
        15,
        Some(DIRT_ITEM),
        0,
    )?;

    // 2. Verify peer_inventory projects DIRT_ITEM x2 -> wire 55 when mapping is Cobblestone(14, 62).
    let mapping = GameplayMapping {
        default_state: AIR,
        fill_state: SURFACE,
        default_id: 0,
        fill_id: 14,
        item: ItemId(23),
        item_id: 62,
    };
    let tool = Some(ToolProjection {
        item: ItemId(24),
        item_id: ToolProjection::STONE_PICKAXE_26_3_ITEM_ID,
        durability: 10,
    });
    let projected = project_legacy_inventory(
        mapping,
        tool,
        survival.actor().map_err(show)?.inventory,
        survival.cursor(),
    )
    .map_err(show)?;
    assert!(
        projected
            .slots
            .iter()
            .flatten()
            .any(|s| s.item_id == 55 && s.count == 2),
        "expected projected DIRT_ITEM x2 (wire 55)"
    );

    // 3. Voluntary Q-drop of DIRT_ITEM preserves conservation.
    let drop_intent = survival
        .drop_intent(InventorySource::Slot(dirt_slot), 1)
        .map_err(show)?;
    let dropped_dirt = survival
        .prepare_resource_drop(drop_intent)
        .map_err(show)?
        .commit();
    assert_eq!(dropped_dirt.item.stack.item(), DIRT_ITEM);
    assert_conserved(&survival, 0)?;

    // 4. Standing beside the generated east-seam tree: break OAK_LOG -> OAK_LOG_ITEM,
    // pick up, place back, and break OAK_LEAVES with exact conservation.
    let tree_editor = generate_full_depth_region(0, center).map_err(show)?;
    let (stand, tree_log, leaves_pos) = (-16..=31)
        .flat_map(|x| (-16..=31).flat_map(move |z| (50..=80).map(move |y| BlockPos { x, y, z })))
        .find_map(|stand| {
            let feet_ok = tree_editor.block(stand) == Ok(AIR)
                && tree_editor.block(BlockPos {
                    y: stand.y + 1,
                    ..stand
                }) == Ok(AIR)
                && !matches!(
                    tree_editor.block(BlockPos {
                        y: stand.y - 1,
                        ..stand
                    }),
                    Ok(AIR | SHORT_GRASS)
                );
            if !feet_ok {
                return None;
            }
            let pos = [
                f64::from(stand.x) + 0.5,
                f64::from(stand.y),
                f64::from(stand.z) + 0.5,
            ];
            let within = |p: BlockPos| {
                (f64::from(p.x) - pos[0]).powi(2)
                    + (f64::from(p.y) - pos[1]).powi(2)
                    + (f64::from(p.z) - pos[2]).powi(2)
                    <= 4.0
            };
            let not_underfoot =
                |p: BlockPos| !(p.x == stand.x && p.z == stand.z && p.y == stand.y - 1);
            let log = ((stand.x - 2)..=(stand.x + 2))
                .flat_map(|x| {
                    ((stand.z - 2)..=(stand.z + 2)).flat_map(move |z| {
                        ((stand.y - 1)..=(stand.y + 2)).map(move |y| BlockPos { x, y, z })
                    })
                })
                .find(|&p| tree_editor.block(p) == Ok(OAK_LOG) && within(p) && not_underfoot(p))?;
            let leaves = ((stand.x - 2)..=(stand.x + 2))
                .flat_map(|x| {
                    ((stand.z - 2)..=(stand.z + 2)).flat_map(move |z| {
                        ((stand.y - 1)..=(stand.y + 2)).map(move |y| BlockPos { x, y, z })
                    })
                })
                .find(|&p| {
                    tree_editor.block(p) == Ok(OAK_LEAVES) && within(p) && not_underfoot(p)
                })?;
            Some((stand, log, leaves))
        })
        .ok_or("expected tree standing spot within 2.0 pickup radius of OAK_LOG and OAK_LEAVES")?;

    let mut tree_inv = Inventory::new(41, 41, 64).map_err(show)?;
    tree_inv
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    let tree_ground = GroundItems::from_snapshot(
        &GroundItemsSnapshot {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: Vec::new(),
        },
        64,
        1024,
    )
    .map_err(show)?;
    let tree_cursor = InventorySession::new();
    let tree_ledger = MiningResources::fresh(
        profile,
        ResourceView {
            editor: &tree_editor,
            inventory: &tree_inv,
            cursor: tree_cursor.cursor(),
            ground: tree_ground.items(),
        },
    )
    .map_err(show)?;
    let tree_resources =
        ResourceSessionSnapshot::capture(&tree_ground, &tree_ledger).map_err(show)?;
    let mut tree_survival = FractionalSurvival::restore_resource_mode(
        FractionalSessionParts {
            editor: tree_editor,
            actor: ActorState {
                position: stand,
                inventory: tree_inv,
            },
            cursor: tree_cursor,
            motion: None,
            resources: Some(tree_resources),
        },
        context,
        config,
        None,
    )
    .map_err(show)?;
    let mut tree_progress = MiningProgress::new(profile, timing);

    break_and_pickup(
        &mut tree_survival,
        &mut tree_progress,
        tree_log,
        60,
        Some(OAK_LOG_ITEM),
        0,
    )?;
    let log_slot = tree_survival
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == OAK_LOG_ITEM && st.count() == 1))
        .ok_or("expected picked up OAK_LOG_ITEM")?;
    let place_actor_rev = tree_survival.actor().map_err(show)?.revision;
    let place_world_rev = tree_survival.editor().revision();
    tree_survival
        .prepare_resource_placement(place_actor_rev, place_world_rev, tree_log, AIR, log_slot)
        .map_err(show)?
        .commit();
    assert_eq!(tree_survival.editor().block(tree_log), Ok(OAK_LOG));
    assert_conserved(&tree_survival, 0)?;

    let rev_before = tree_survival
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?
        .ledger
        .revision;
    let expected_leaf_drop = region_harvest_drop(OAK_LEAVES, leaves_pos, rev_before);
    let expected_destroyed = u64::from(expected_leaf_drop.is_none());
    break_and_pickup(
        &mut tree_survival,
        &mut tree_progress,
        leaves_pos,
        6,
        expected_leaf_drop,
        expected_destroyed,
    )?;

    // Verify wire projection & placement refusal for all three non-placeable region items.
    let mut inv_test = Inventory::new(41, 41, 64).map_err(show)?;
    inv_test
        .set_slot(0, Some(Stack::new(OAK_SAPLING_ITEM, 1).map_err(show)?))
        .map_err(show)?;
    inv_test
        .set_slot(1, Some(Stack::new(STICK_ITEM, 2).map_err(show)?))
        .map_err(show)?;
    inv_test
        .set_slot(2, Some(Stack::new(APPLE_ITEM, 3).map_err(show)?))
        .map_err(show)?;
    let projected_non_placeable =
        project_legacy_inventory(mapping, tool, &inv_test, None).map_err(show)?;
    let wire_ids: Vec<(i32, u8)> = projected_non_placeable
        .slots
        .iter()
        .flatten()
        .map(|s| (s.item_id, s.count))
        .collect();
    assert_eq!(wire_ids, vec![(77, 1), (1060, 2), (1007, 3)]);

    for non_placeable in [OAK_SAPLING_ITEM, STICK_ITEM, APPLE_ITEM] {
        if let Some(slot) = tree_survival
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .position(|s| s.is_some_and(|st| st.item() == non_placeable))
        {
            let rev = tree_survival.actor().map_err(show)?.revision;
            let wrev = tree_survival.editor().revision();
            assert!(matches!(
                tree_survival.prepare_resource_placement(rev, wrev, tree_log, AIR, slot),
                Err(FractionalError::InvalidStarter)
            ));
        }
    }

    // 5. Standing beside SHORT_GRASS: replace SHORT_GRASS with DIRT_ITEM via HandBreak conservation.
    let grass_editor = generate_full_depth_region(0, center).map_err(show)?;
    let (sg_stand, short_grass_pos) = (12..=26)
        .flat_map(|x| (1..=15).flat_map(move |z| (54..=72).map(move |y| BlockPos { x, y, z })))
        .find_map(|p| {
            if grass_editor.block(p) != Ok(SHORT_GRASS) {
                return None;
            }
            let st = BlockPos {
                x: p.x - 1,
                y: p.y,
                z: p.z,
            };
            (grass_editor.block(st) == Ok(AIR)
                && grass_editor.block(BlockPos { y: st.y + 1, ..st }) == Ok(AIR)
                && grass_editor.block(BlockPos { y: st.y - 1, ..st }) == Ok(GRASS))
            .then_some((st, p))
        })
        .ok_or("expected generated SHORT_GRASS with adjacent stand spot")?;
    let mut sg_inv = Inventory::new(41, 41, 64).map_err(show)?;
    sg_inv
        .set_slot(0, Some(Stack::new(DIRT_ITEM, 1).map_err(show)?))
        .map_err(show)?;
    let sg_ground = GroundItems::from_snapshot(
        &GroundItemsSnapshot {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: Vec::new(),
        },
        64,
        1024,
    )
    .map_err(show)?;
    let sg_cursor = InventorySession::new();
    let sg_ledger = MiningResources::fresh(
        profile,
        ResourceView {
            editor: &grass_editor,
            inventory: &sg_inv,
            cursor: sg_cursor.cursor(),
            ground: sg_ground.items(),
        },
    )
    .map_err(show)?;
    let sg_resources = ResourceSessionSnapshot::capture(&sg_ground, &sg_ledger).map_err(show)?;
    let mut sg_survival = FractionalSurvival::restore_resource_mode(
        FractionalSessionParts {
            editor: grass_editor,
            actor: ActorState {
                position: sg_stand,
                inventory: sg_inv,
            },
            cursor: sg_cursor,
            motion: None,
            resources: Some(sg_resources),
        },
        context,
        config,
        None,
    )
    .map_err(show)?;
    let rev = sg_survival.actor().map_err(show)?.revision;
    let wrev = sg_survival.editor().revision();
    sg_survival
        .prepare_resource_placement(rev, wrev, short_grass_pos, SHORT_GRASS, 0)
        .map_err(show)?
        .commit();
    assert_eq!(sg_survival.editor().block(short_grass_pos), Ok(DIRT));
    assert_conserved(&sg_survival, 1)?;

    Ok(())
}
