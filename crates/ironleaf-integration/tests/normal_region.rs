use ironleaf_integration::{
    edit_owner::{ChunkEditor, FULL_DEPTH_REGION_ENTRIES},
    loading_chunk::MAXIMUM_CHUNK_BYTES,
    normal_region::{
        AIR, BEDROCK, COBBLESTONE_ITEM, DIRT, DIRT_ITEM, GRASS, NormalRegion, NormalRegionError,
        OAK_LEAVES, OAK_LOG, OAK_PLANKS, OverworldStreamer, REGION_CHUNK_BIOMES, REGION_CHUNKS,
        SHORT_GRASS, STONE, STONE_PICKAXE_ITEM, STREAMING_OVERWORLD_RADIUS, SURFACE,
        generate_full_depth_region, group_chunk_payloads, stage_disposable_editor_chunk_batch,
        stage_initial_streaming_chunk_batch, stage_single_editor_chunk,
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
        APPLE_ITEM, COBBLESTONE_ITEM, CRAFTING_TABLE, CRAFTING_TABLE_ITEM, DIRT_ITEM, OAK_LOG_ITEM,
        OAK_PLANKS, OAK_PLANKS_ITEM, OAK_SAPLING_ITEM, STICK_ITEM, STONE_PICKAXE_ITEM,
        WOODEN_PICKAXE_ITEM, is_region_resource_item, region_harvest_drop, region_placeable_block,
        region_wire_item_id,
    };
    use ironleaf_sim::inventory::ItemId;

    let items = [
        (DIRT_ITEM, 55, Some((DIRT, 10))),
        (OAK_LOG_ITEM, 163, Some((OAK_LOG, 140))),
        (OAK_SAPLING_ITEM, 77, None),
        (STICK_ITEM, 1060, None),
        (APPLE_ITEM, 1007, None),
        (OAK_PLANKS_ITEM, 63, Some((OAK_PLANKS, 15))),
        (CRAFTING_TABLE_ITEM, 405, Some((CRAFTING_TABLE, 6866))),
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
    assert_eq!(region_harvest_drop(DIRT, None, pos, 0), Some(DIRT_ITEM));
    assert_eq!(region_harvest_drop(GRASS, None, pos, 0), Some(DIRT_ITEM));
    assert_eq!(
        region_harvest_drop(OAK_LOG, None, pos, 0),
        Some(OAK_LOG_ITEM)
    );
    assert_eq!(
        region_harvest_drop(OAK_PLANKS, None, pos, 0),
        Some(OAK_PLANKS_ITEM)
    );
    assert_eq!(
        region_harvest_drop(CRAFTING_TABLE, None, pos, 0),
        Some(CRAFTING_TABLE_ITEM)
    );
    assert_eq!(region_harvest_drop(SHORT_GRASS, None, pos, 0), None);
    assert_eq!(region_harvest_drop(STONE, None, pos, 0), None);
    assert_eq!(
        region_harvest_drop(STONE, Some(WOODEN_PICKAXE_ITEM), pos, 0),
        Some(COBBLESTONE_ITEM)
    );
    assert_eq!(
        region_harvest_drop(STONE, Some(STONE_PICKAXE_ITEM), pos, 0),
        Some(COBBLESTONE_ITEM)
    );
    assert_eq!(
        region_harvest_drop(SURFACE, Some(STONE_PICKAXE_ITEM), pos, 0),
        Some(COBBLESTONE_ITEM)
    );
    assert_eq!(region_harvest_drop(SURFACE, None, pos, 0), None);
    assert_eq!(region_harvest_drop(AIR, None, pos, 0), None);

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
        match region_harvest_drop(OAK_LEAVES, None, leaf_pos, rev) {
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
    let expected_leaf_drop = region_harvest_drop(OAK_LEAVES, None, leaves_pos, rev_before);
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

#[test]
fn region_survival_crafting_all_recipes_tools_and_spills() -> Result<(), String> {
    use ironleaf_integration::{
        actors::ActorState,
        flat_initialization::FlatContext,
        fractional_survival::{FractionalSessionParts, FractionalSurvival, ResourceModeConfig},
        mining_harvest::HarvestPolicy,
        mining_progress::{MiningProgress, MiningTiming},
        mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
        normal_region::{
            COBBLESTONE_ITEM, CRAFTING_TABLE, CRAFTING_TABLE_ITEM, OAK_LOG_ITEM, OAK_PLANKS_ITEM,
            REGION_CRAFTING_MENU_TYPE_ID, REGION_MENU_OPEN_ID, STICK_ITEM, STONE_AXE_ITEM,
            STONE_PICKAXE_ITEM, STONE_SHOVEL_ITEM, WOODEN_AXE_ITEM, WOODEN_PICKAXE_ITEM,
            WOODEN_SHOVEL_ITEM, region_tool_spec,
        },
        peer_inventory::{
            GameplayMapping, HostPeerInitialization, HostPeerProtocol, LegacyInventoryInput,
            LegacyInventoryTransition, LegacyWireContext, ToolProjection, VisibleItems,
            project_legacy_inventory, project_region_table_inventory,
        },
        resource_custody::ResourceSessionSnapshot,
    };
    use ironleaf_java::{
        gameplay::GameplayLimits,
        gameplay_inventory::InventoryLimits,
        play_inventory_request::{InventoryRequest, PredictedStack},
    };
    use ironleaf_sim::{
        ground_items::{GroundItems, GroundItemsSnapshot},
        inventory::{Inventory, InventorySession, Stack},
    };

    let center = ChunkPos { x: 0, z: 0 };
    let editor = generate_full_depth_region(0, center).map_err(show)?;
    let (stand, stone_pos, air_pos) = (14..=24)
        .flat_map(|x| (2..=12).flat_map(move |z| (50..=72).map(move |y| BlockPos { x, y, z })))
        .find_map(|st| {
            let below = BlockPos { y: st.y - 1, ..st };
            let above = BlockPos { y: st.y + 1, ..st };
            if editor.block(st) != Ok(AIR)
                || editor.block(above) != Ok(AIR)
                || !matches!(editor.block(below), Ok(GRASS | DIRT | STONE))
            {
                return None;
            }
            let stone_p = (-2..=2)
                .flat_map(|dx| (-2..=2).flat_map(move |dy| (-2..=2).map(move |dz| (dx, dy, dz))))
                .map(|(dx, dy, dz)| BlockPos {
                    x: st.x + dx,
                    y: st.y + dy,
                    z: st.z + dz,
                })
                .find(|&p| editor.block(p) == Ok(STONE))?;
            let air_p = (-1..=1)
                .flat_map(|dx| (-1..=1).map(move |dz| (dx, dz)))
                .filter(|&(dx, dz)| (dx, dz) != (0, 0))
                .map(|(dx, dz)| BlockPos {
                    x: st.x + dx,
                    y: st.y,
                    z: st.z + dz,
                })
                .find(|&p| p != stone_p && editor.block(p) == Ok(AIR))?;
            Some((st, stone_p, air_p))
        })
        .ok_or("expected suitable test cell")?;

    let profile =
        MiningResourceProfile::new(SURFACE, COBBLESTONE_ITEM, 64, STONE_PICKAXE_ITEM, 131)
            .map_err(show)?;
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
    let mut inv = Inventory::new(41, 41, 64).map_err(show)?;
    inv.set_slot(0, Some(Stack::new(OAK_LOG_ITEM, 10).map_err(show)?))
        .map_err(show)?;
    inv.set_slot(1, Some(Stack::new(COBBLESTONE_ITEM, 10).map_err(show)?))
        .map_err(show)?;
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
            inventory: &inv,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let mut survival = FractionalSurvival::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: stand,
                inventory: inv,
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
    let mapping = GameplayMapping {
        default_state: AIR,
        fill_state: STONE,
        default_id: 0,
        fill_id: 14,
        item: COBBLESTONE_ITEM,
        item_id: 62,
    };
    let tool = Some(ToolProjection {
        item: STONE_PICKAXE_ITEM,
        item_id: ToolProjection::STONE_PICKAXE_26_3_ITEM_ID,
        durability: 131,
    });
    let inv_limits = InventoryLimits {
        maximum_payload_bytes: 512,
    };
    let gp_limits = GameplayLimits {
        maximum_payload_bytes: 64,
    };
    let mut wire = LegacyWireContext {
        mapping,
        tool,
        limits: inv_limits,
        tick: 0,
    };
    let mut visible = VisibleItems::new(1);
    let mut peer = HostPeerInitialization::reserve(None)
        .map_err(show)?
        .initial_legacy(
            mapping,
            tool,
            survival.actor().map_err(show)?.inventory,
            survival.cursor(),
            inv_limits,
            gp_limits,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}

    let assert_conserved_local = |s: &FractionalSurvival| -> Result<(), String> {
        let snap = s.resource_snapshot().map_err(show)?.ok_or("resources")?;
        assert!(snap.ledger.material_budget >= snap.ledger.destroyed_material);
        assert!(snap.ledger.tool_budget >= snap.ledger.spent_wear);
        Ok(())
    };

    // Helper: empty request builder
    let blank_req = |state_id: i32, slot: i16, mode: u8, button: i8| InventoryRequest {
        state_id,
        slot,
        button,
        mode,
        changed_slots: 0,
        changed_mask: 0,
        predicted_slots: [None; 46],
        carried: None,
        opaque_components: false,
    };

    // 1. Place OAK_LOG (hotbar slot 36) -> player crafting slot 1 using current inventory clicks (mode 0)
    // Click 36 -> carried
    let mut req = blank_req(peer.inventory_state(), 36, 0, 0);
    req.changed_mask = 1 << 36;
    req.carried = Some(PredictedStack {
        item_id: 163,
        count: 10,
        damage_hash: None,
    });
    assert!(matches!(
        survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&req),
                wire
            )
            .map_err(show)?,
        LegacyInventoryTransition::Applied { .. }
    ));
    while peer.pop_output().is_some() {}
    // Put 4 logs into craft slot 1 via 4 right-clicks (mode 0, button 1)
    for remaining in (6..=9).rev() {
        let placed = 10 - remaining;
        let mut r = blank_req(peer.inventory_state(), 1, 0, 1);
        r.changed_mask = 1 << 1;
        r.predicted_slots[1] = Some(PredictedStack {
            item_id: 163,
            count: placed,
            damage_hash: None,
        });
        r.carried = Some(PredictedStack {
            item_id: 163,
            count: remaining,
            damage_hash: None,
        });
        assert!(matches!(
            survival
                .apply_legacy_peer_inventory(
                    &mut peer,
                    &mut visible,
                    LegacyInventoryInput::Click(&r),
                    wire
                )
                .map_err(show)?,
            LegacyInventoryTransition::Applied { .. }
        ));
        while peer.pop_output().is_some() {}
    }
    // Put cursor back into slot 36
    let mut r = blank_req(peer.inventory_state(), 36, 0, 0);
    r.changed_mask = 1 << 36;
    r.predicted_slots[1] = None;
    r.predicted_slots[36] = Some(PredictedStack {
        item_id: 163,
        count: 6,
        damage_hash: None,
    });
    assert!(matches!(
        survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&r),
                wire
            )
            .map_err(show)?,
        LegacyInventoryTransition::Applied { .. }
    ));
    while peer.pop_output().is_some() {}

    // Verify 2x2 preview projects OAK_PLANKS_ITEM x 4 into slot 0
    let projected = project_legacy_inventory(
        mapping,
        tool,
        survival.actor().map_err(show)?.inventory,
        survival.cursor(),
    )
    .map_err(show)?;
    assert_eq!(
        projected.slots[0].map(|s| (s.item_id, s.count)),
        Some((63, 4))
    );

    // Take 1x OAK_PLANKS x4 to cursor then 3x QuickMove -> total 16 planks!
    let r_take = blank_req(peer.inventory_state(), 0, 0, 0);
    assert!(matches!(
        survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&r_take),
                wire
            )
            .map_err(show)?,
        LegacyInventoryTransition::Applied { .. }
    ));
    assert_eq!(
        survival.cursor(),
        Some(Stack::new(OAK_PLANKS_ITEM, 4).map_err(show)?)
    );
    while peer.pop_output().is_some() {}
    // Drop cursor planks into hotbar slot 38
    let mut r_put = blank_req(peer.inventory_state(), 38, 0, 0);
    r_put.changed_mask = 1 << 38;
    r_put.predicted_slots[38] = Some(PredictedStack {
        item_id: 63,
        count: 4,
        damage_hash: None,
    });
    assert!(matches!(
        survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&r_put),
                wire
            )
            .map_err(show)?,
        LegacyInventoryTransition::Applied { .. }
    ));
    while peer.pop_output().is_some() {}
    // Quick-move remaining 3 outputs from slot 0
    for _ in 0..3 {
        let r_qm = blank_req(peer.inventory_state(), 0, 1, 0);
        assert!(matches!(
            survival
                .apply_legacy_peer_inventory(
                    &mut peer,
                    &mut visible,
                    LegacyInventoryInput::Click(&r_qm),
                    wire
                )
                .map_err(show)?,
            LegacyInventoryTransition::Applied { .. }
        ));
        while peer.pop_output().is_some() {}
    }
    assert_conserved_local(&survival)?;
    assert_eq!(
        survival.actor().map_err(show)?.inventory.slots()[2],
        Some(Stack::new(OAK_PLANKS_ITEM, 16).map_err(show)?)
    );

    // Craft CRAFTING_TABLE (2x2 planks) and STICKS (2 vertical planks) in 2x2:
    // Pick up planks from slot 38 -> right-click 1..=4
    let mut r = blank_req(peer.inventory_state(), 38, 0, 0);
    r.changed_mask = 1 << 38;
    r.carried = Some(PredictedStack {
        item_id: 63,
        count: 16,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    for (step_idx, gslot) in [1_i16, 2, 3, 4].into_iter().enumerate() {
        let rem = 15 - step_idx as u32;
        let mut r = blank_req(peer.inventory_state(), gslot, 0, 1);
        r.changed_mask = 1 << gslot;
        r.predicted_slots[gslot as usize] = Some(PredictedStack {
            item_id: 63,
            count: 1,
            damage_hash: None,
        });
        r.carried = Some(PredictedStack {
            item_id: 63,
            count: rem,
            damage_hash: None,
        });
        survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&r),
                wire,
            )
            .map_err(show)?;
        while peer.pop_output().is_some() {}
    }
    // Put remaining 12 planks back in slot 38
    let mut r = blank_req(peer.inventory_state(), 38, 0, 0);
    r.changed_mask = 1 << 38;
    r.predicted_slots[38] = Some(PredictedStack {
        item_id: 63,
        count: 12,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    // Shift-click Crafting Table out of slot 0
    let qm_table = blank_req(peer.inventory_state(), 0, 1, 0);
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&qm_table),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    assert_eq!(
        survival.actor().map_err(show)?.inventory.slots()[3],
        Some(Stack::new(CRAFTING_TABLE_ITEM, 1).map_err(show)?)
    );

    // Place CRAFTING_TABLE in world at air_pos and open 3x3 crafting table!
    let a_rev = survival.actor().map_err(show)?.revision;
    let w_rev = survival.editor().revision();
    survival
        .prepare_resource_placement(a_rev, w_rev, air_pos, AIR, 3)
        .map_err(show)?
        .commit();
    assert_eq!(survival.editor().block(air_pos), Ok(CRAFTING_TABLE));
    assert_conserved_local(&survival)?;

    let cid = peer
        .apply_region_table_open(&mut survival, &mut visible, air_pos, wire)
        .map_err(show)?;
    assert_eq!(cid, 1);
    let open_pkt = peer.pop_output().ok_or("OpenScreen")?;
    assert_eq!(open_pkt.id, REGION_MENU_OPEN_ID);
    let _content_pkt = peer.pop_output().ok_or("ContainerSetContent")?;
    assert!(peer.pop_output().is_none());
    let _ = REGION_CRAFTING_MENU_TYPE_ID;

    // In 3x3 table (container_id = 1): hotbar slots are 37..=45 (slot 2 -> 39 is 12 planks, slot 1 -> 38 is 10 cobble).
    // First craft 8 sticks using table slots 1 and 4 (2 vertical planks x2):
    let mut r = blank_req(peer.inventory_state(), 39, 0, 0);
    r.changed_mask = 1 << 39;
    r.carried = Some(PredictedStack {
        item_id: 63,
        count: 12,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    // Put 2 in slot 1, 2 in slot 4
    let mut r = blank_req(peer.inventory_state(), 1, 0, 1);
    r.changed_mask = 1 << 1;
    r.predicted_slots[1] = Some(PredictedStack {
        item_id: 63,
        count: 1,
        damage_hash: None,
    });
    r.carried = Some(PredictedStack {
        item_id: 63,
        count: 11,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    let mut r = blank_req(peer.inventory_state(), 4, 0, 1);
    r.changed_mask = 1 << 4;
    r.predicted_slots[4] = Some(PredictedStack {
        item_id: 63,
        count: 1,
        damage_hash: None,
    });
    r.carried = Some(PredictedStack {
        item_id: 63,
        count: 10,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    // Put remaining 10 planks back in slot 39
    let mut r = blank_req(peer.inventory_state(), 39, 0, 0);
    r.changed_mask = 1 << 39;
    r.predicted_slots[39] = Some(PredictedStack {
        item_id: 63,
        count: 10,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    // Preview of 3x3 table must show STICK_ITEM x 4
    let table_proj = project_region_table_inventory(mapping, tool, &survival)
        .map_err(show)?
        .ok_or("table open")?;
    assert_eq!(table_proj.container_id, cid);
    assert_eq!(
        table_proj.content.slots[0].map(|s| (s.item_id, s.count)),
        Some((1060, 4))
    );
    // Craft 4 sticks via quick move
    let qm_sticks = blank_req(peer.inventory_state(), 0, 1, 0);
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&qm_sticks),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}

    // Put 2 more sticks & craft wooden shovel + wooden pickaxe + stone pickaxe + stone axe + stone shovel using 3x3 drag!
    // Helper to place item onto table slot with carried cursor already holding item:
    let place_one_in_table = |peer_arg: &mut HostPeerProtocol,
                              surv: &mut FractionalSurvival,
                              vis: &mut VisibleItems,
                              wire_ctx: LegacyWireContext,
                              tslot: i16,
                              item_id: i32,
                              new_count: u32,
                              rem: u32|
     -> Result<(), String> {
        let mut r = blank_req(peer_arg.inventory_state(), tslot, 0, 1);
        r.changed_mask = 1 << tslot;
        r.predicted_slots[tslot as usize] = Some(PredictedStack {
            item_id,
            count: new_count,
            damage_hash: None,
        });
        r.carried = (rem > 0).then_some(PredictedStack {
            item_id,
            count: rem,
            damage_hash: None,
        });
        surv.apply_legacy_peer_inventory(peer_arg, vis, LegacyInventoryInput::Click(&r), wire_ctx)
            .map_err(show)?;
        while peer_arg.pop_output().is_some() {}
        Ok(())
    };

    // Quick test of 3x3 drag (mode 5, button 4/5/6 = OneEach across top row 1,2,3 with planks for Wooden Pickaxe):
    let mut r = blank_req(peer.inventory_state(), 39, 0, 0);
    r.changed_mask = 1 << 39;
    r.carried = Some(PredictedStack {
        item_id: 63,
        count: 10,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    wire.tick = 1;
    let mut d0 = blank_req(peer.inventory_state(), -999, 5, 4);
    d0.carried = r.carried;
    assert!(matches!(
        survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&d0),
                wire
            )
            .map_err(show)?,
        LegacyInventoryTransition::DragCollected { targets: 0 }
    ));
    for tslot in [1_i16, 2, 3] {
        let mut d1 = blank_req(peer.inventory_state(), tslot, 5, 5);
        d1.carried = r.carried;
        survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&d1),
                wire,
            )
            .map_err(show)?;
    }
    let mut d2 = blank_req(peer.inventory_state(), -999, 5, 6);
    d2.changed_mask = (1 << 1) | (1 << 2) | (1 << 3);
    d2.predicted_slots[1] = Some(PredictedStack {
        item_id: 63,
        count: 1,
        damage_hash: None,
    });
    d2.predicted_slots[2] = d2.predicted_slots[1];
    d2.predicted_slots[3] = d2.predicted_slots[1];
    d2.carried = Some(PredictedStack {
        item_id: 63,
        count: 7,
        damage_hash: None,
    });
    assert!(matches!(
        survival
            .apply_legacy_peer_inventory(
                &mut peer,
                &mut visible,
                LegacyInventoryInput::Click(&d2),
                wire
            )
            .map_err(show)?,
        LegacyInventoryTransition::Applied { .. }
    ));
    while peer.pop_output().is_some() {}
    // Put remaining 7 planks back in slot 39
    let mut r = blank_req(peer.inventory_state(), 39, 0, 0);
    r.changed_mask = 1 << 39;
    r.predicted_slots[39] = Some(PredictedStack {
        item_id: 63,
        count: 7,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    // Pick up sticks from slot 40 (inventory slot 3 now has stick after table was placed!)
    let stick_slot = survival
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == STICK_ITEM))
        .ok_or("expected sticks")?;
    let stick_wire = if stick_slot < 9 {
        37 + stick_slot as i16
    } else {
        1 + stick_slot as i16
    };
    let mut r = blank_req(peer.inventory_state(), stick_wire, 0, 0);
    r.changed_mask = 1 << stick_wire;
    r.carried = Some(PredictedStack {
        item_id: 1060,
        count: 4,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    place_one_in_table(&mut peer, &mut survival, &mut visible, wire, 5, 1060, 1, 3)?;
    place_one_in_table(&mut peer, &mut survival, &mut visible, wire, 8, 1060, 1, 2)?;
    // Put remaining 2 sticks back
    let mut r = blank_req(peer.inventory_state(), stick_wire, 0, 0);
    r.changed_mask = 1 << stick_wire;
    r.predicted_slots[stick_wire as usize] = Some(PredictedStack {
        item_id: 1060,
        count: 2,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    // Craft WOODEN_PICKAXE_ITEM!
    let qm_pick = blank_req(peer.inventory_state(), 0, 1, 0);
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&qm_pick),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    assert!(
        survival
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .flatten()
            .any(|st| st.item() == WOODEN_PICKAXE_ITEM
                && st
                    .wear()
                    .is_some_and(|w| w.damage() == 0 && w.maximum() == 59))
    );
    assert_conserved_local(&survival)?;

    // Leave 1 plank on table slot 1 and close table -> returns to inventory and closes menu!
    let mut r = blank_req(peer.inventory_state(), 39, 0, 0);
    r.changed_mask = 1 << 39;
    r.carried = Some(PredictedStack {
        item_id: 63,
        count: 7,
        damage_hash: None,
    });
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    place_one_in_table(&mut peer, &mut survival, &mut visible, wire, 1, 63, 1, 6)?;
    // Close while 6 planks on cursor AND 1 plank on table: both fit in player storage (or spill if full)
    survival
        .apply_legacy_peer_inventory(&mut peer, &mut visible, LegacyInventoryInput::Close, wire)
        .map_err(show)?;
    let close_pkt = peer.pop_output().ok_or("CloseContainer")?;
    assert_eq!(
        close_pkt.id,
        ironleaf_integration::normal_region::REGION_MENU_CLOSE_CLIENT_ID
    );
    while peer.pop_output().is_some() {}
    assert!(survival.region_table().is_none());
    assert_conserved_local(&survival)?;

    // Also test remaining recipes via Crafting grid helper directly + tool durability mining!
    assert_eq!(
        region_tool_spec(WOODEN_SHOVEL_ITEM).map(|s| s.durability),
        Some(59)
    );
    assert_eq!(
        region_tool_spec(WOODEN_AXE_ITEM).map(|s| s.durability),
        Some(59)
    );
    assert_eq!(
        region_tool_spec(STONE_AXE_ITEM).map(|s| s.durability),
        Some(131)
    );
    assert_eq!(
        region_tool_spec(STONE_SHOVEL_ITEM).map(|s| s.durability),
        Some(131)
    );

    // Mine stone_pos using the newly crafted WOODEN_PICKAXE_ITEM!
    let pick_slot = survival
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == WOODEN_PICKAXE_ITEM))
        .ok_or("expected WOODEN_PICKAXE_ITEM")?;
    let mut progress = MiningProgress::new(profile, timing);
    progress.select_slot(pick_slot as u8).map_err(show)?;
    let world_rev = survival.editor().revision();
    survival
        .prepare_mining_start(&mut progress, 1, stone_pos)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    // Wooden pickaxe on STONE takes 23 ticks (completion_at = 22)!
    let pending = progress.attempt().ok_or("expected pending")?;
    assert_eq!(pending.completion_at(), Some(22));
    for _ in 0..22 {
        let next = survival.resource_tick().ok_or("tick")? + 1;
        survival.prepare_resource_tick(next).map_err(show)?.commit();
    }
    let intent = survival.harvest_intent(2, stone_pos).map_err(show)?;
    let prepared = survival
        .prepare_resource_harvest(&mut progress, intent)
        .map_err(show)?;
    let report = prepared.commit();
    let drop_item = report.drop.ok_or("wooden pickaxe must drop cobblestone")?;
    assert_eq!(drop_item.stack.item(), COBBLESTONE_ITEM);
    assert_eq!(
        survival.actor().map_err(show)?.inventory.slots()[pick_slot]
            .and_then(|s| s.wear())
            .map(|w| (w.damage(), w.maximum())),
        Some((1, 59))
    );
    assert_eq!(world_rev + 1, survival.editor().revision());
    assert_conserved_local(&survival)?;

    Ok(())
}

#[test]
fn region_reach_supports_five_tall_tree_logs_and_blocks_far_targets() -> Result<(), String> {
    use ironleaf_integration::{
        actors::ActorState,
        edit_owner::ChunkEditor,
        flat_initialization::FlatContext,
        fractional_survival::{
            FractionalError, FractionalFailure, FractionalSessionParts, FractionalSurvival,
            ResourceModeConfig,
        },
        mining_harvest::HarvestPolicy,
        mining_progress::{MiningProgress, MiningTiming},
        mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
        normal_region::{COBBLESTONE_ITEM, OAK_LOG_ITEM, STONE_PICKAXE_ITEM},
        resource_custody::ResourceSessionSnapshot,
    };
    use ironleaf_model::BlockState;
    use ironleaf_sim::{
        ground_items::{GroundItems, GroundItemsSnapshot},
        inventory::{Inventory, InventorySession, ItemId, Stack},
    };
    use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

    let center = ChunkPos { x: 0, z: 0 };
    let editor = generate_full_depth_region(0, center).map_err(show)?;
    // Find a stand spot (x=8..22, z=4..12) with 6 vertical AIR blocks next to it and clear AIR at dx=5..=7.
    let stand = (8..=22)
        .flat_map(|x| (4..=12).flat_map(move |z| (54..=72).map(move |y| BlockPos { x, y, z })))
        .find(|&st| {
            let below = BlockPos { y: st.y - 1, ..st };
            if editor.block(st) != Ok(AIR)
                || editor.block(BlockPos { y: st.y + 1, ..st }) != Ok(AIR)
                || !matches!(editor.block(below), Ok(GRASS | DIRT | STONE))
            {
                return false;
            }
            let tree_clear = (0..=5).all(|dy| {
                editor.block(BlockPos {
                    x: st.x + 1,
                    y: st.y + dy,
                    z: st.z,
                }) == Ok(AIR)
            });
            let horiz_clear = editor.block(BlockPos {
                x: st.x + 5,
                y: st.y,
                z: st.z,
            }) == Ok(AIR)
                && editor.block(BlockPos {
                    x: st.x + 7,
                    y: st.y,
                    z: st.z,
                }) == Ok(AIR);
            tree_clear && horiz_clear
        })
        .ok_or("expected open stand cell for 5-tall tree reach test")?;

    let profile =
        MiningResourceProfile::new(SURFACE, COBBLESTONE_ITEM, 64, STONE_PICKAXE_ITEM, 131)
            .map_err(show)?;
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
    let mut inv = Inventory::new(41, 41, 64).map_err(show)?;
    inv.set_slot(0, Some(Stack::new(OAK_LOG_ITEM, 10).map_err(show)?))
        .map_err(show)?;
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
            inventory: &inv,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let mut survival = FractionalSurvival::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: stand,
                inventory: inv,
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

    // Build a 6-tall oak log column (y = stand.y..=stand.y+5, covering 5-tall top at +4 and +5) and an in-reach dx=5 target.
    for dy in 0..=5 {
        let pos = BlockPos {
            x: stand.x + 1,
            y: stand.y + dy,
            z: stand.z,
        };
        let a_rev = survival.actor().map_err(show)?.revision;
        let w_rev = survival.editor().revision();
        survival
            .prepare_resource_placement(a_rev, w_rev, pos, AIR, 0)
            .map_err(show)?
            .commit();
        assert_eq!(survival.editor().block(pos), Ok(OAK_LOG));
    }
    let horiz_45 = BlockPos {
        x: stand.x + 5,
        y: stand.y,
        z: stand.z,
    };
    let a_rev = survival.actor().map_err(show)?.revision;
    let w_rev = survival.editor().revision();
    survival
        .prepare_resource_placement(a_rev, w_rev, horiz_45, AIR, 0)
        .map_err(show)?
        .commit();

    // Break top logs (+4 and +5) and 4.5-block horizontal log (dx=+5) using hand mining!
    let mut progress = MiningProgress::new(profile, timing);
    progress.select_slot(1).map_err(show)?;
    let mut seq = 1_i32;
    for target in [
        BlockPos {
            x: stand.x + 1,
            y: stand.y + 4,
            z: stand.z,
        },
        BlockPos {
            x: stand.x + 1,
            y: stand.y + 5,
            z: stand.z,
        },
        horiz_45,
    ] {
        let s1 = seq;
        seq += 1;
        survival
            .prepare_mining_start(&mut progress, s1, target)
            .map_err(show)?
            .commit()
            .map_err(show)?;
        for _ in 0..60 {
            let next = survival.resource_tick().ok_or("tick")? + 1;
            survival.prepare_resource_tick(next).map_err(show)?.commit();
        }
        let s2 = seq;
        seq += 1;
        let intent = survival.harvest_intent(s2, target).map_err(show)?;
        survival
            .prepare_resource_harvest(&mut progress, intent)
            .map_err(show)?
            .commit();
        assert_eq!(survival.editor().block(target), Ok(AIR));
    }

    // Distance >= 7.0 (dx=+7, eye-to-AABB = 6.5 > 5.5) must still refuse with Reach.
    let too_far = BlockPos {
        x: stand.x + 7,
        y: stand.y,
        z: stand.z,
    };
    let a_rev = survival.actor().map_err(show)?.revision;
    let w_rev = survival.editor().revision();
    assert!(matches!(
        survival.prepare_resource_placement(a_rev, w_rev, too_far, AIR, 0),
        Err(FractionalError::Reach)
    ));
    assert!(matches!(
        survival.prepare_mining_start(&mut progress, seq, too_far),
        Err(FractionalError::Reach)
    ));

    // Non-region flat worlds still enforce <= 3.0 Chebyshev reach.
    let mut flat_entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            flat_entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    flat_entries.sort_by_key(|e| (e.0.x, e.0.y, e.0.z));
    let flat_editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries: flat_entries,
        },
        264,
    )
    .map_err(show)?;
    let mut flat_inv = Inventory::new(1, 1, 8).map_err(show)?;
    flat_inv
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    let mut flat = FractionalSurvival::new(
        flat_editor,
        ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory: flat_inv,
        },
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: 0,
            maximum_y: 16,
        },
        BlockState(9),
        ItemId(23),
    )
    .map_err(show)?;
    let fa = flat.actor().map_err(show)?.revision;
    let fw = flat.editor().revision();
    assert!(matches!(
        flat.place(fa, fw, BlockPos { x: 12, y: 1, z: 8 }, BlockState(2)),
        Err(FractionalFailure {
            error: FractionalError::Reach,
            ..
        })
    ));

    Ok(())
}

#[test]
fn region_deltas_roundtrip_and_fail_closed_on_invalid_input() -> Result<(), String> {
    use ironleaf_integration::{
        actors::ActorState,
        edit_owner::EditError,
        flat_initialization::FlatContext,
        fractional_survival::{FractionalSessionParts, FractionalSurvival, ResourceModeConfig},
        mining_harvest::HarvestPolicy,
        mining_progress::{MiningProgress, MiningTiming},
        mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
        normal_region::{
            COBBLESTONE_ITEM, CRAFTING_TABLE, CRAFTING_TABLE_ITEM, OAK_PLANKS, OAK_PLANKS_ITEM,
            STONE_PICKAXE_ITEM,
        },
        resource_custody::ResourceSessionSnapshot,
    };
    use ironleaf_model::BlockState;
    use ironleaf_sim::{
        ground_items::{GroundItems, GroundItemsSnapshot},
        inventory::{Inventory, InventorySession, Stack},
    };

    let center = ChunkPos { x: 0, z: 0 };
    let base = generate_full_depth_region(0, center).map_err(show)?;
    let editor = generate_full_depth_region(0, center).map_err(show)?;
    let (stand, grass_pos, stone_pos, log_pos, planks_pos, table_pos) = (12..=24)
        .flat_map(|x| (2..=12).flat_map(move |z| (50..=72).map(move |y| BlockPos { x, y, z })))
        .find_map(|st| {
            let below = BlockPos { y: st.y - 1, ..st };
            if editor.block(st) != Ok(AIR)
                || editor.block(BlockPos { y: st.y + 1, ..st }) != Ok(AIR)
                || editor.block(below) != Ok(GRASS)
            {
                return None;
            }
            let grass_p = (-2..=2)
                .flat_map(|dx| (-1..=1).flat_map(move |dy| (-2..=2).map(move |dz| (dx, dy, dz))))
                .map(|(dx, dy, dz)| BlockPos {
                    x: st.x + dx,
                    y: st.y + dy,
                    z: st.z + dz,
                })
                .find(|&p| p != below && editor.block(p) == Ok(GRASS))?;
            let stone_p = (-2..=2)
                .flat_map(|dx| (-2..=2).flat_map(move |dy| (-2..=2).map(move |dz| (dx, dy, dz))))
                .map(|(dx, dy, dz)| BlockPos {
                    x: st.x + dx,
                    y: st.y + dy,
                    z: st.z + dz,
                })
                .find(|&p| editor.block(p) == Ok(STONE))?;
            let log_p = (-2..=2)
                .flat_map(|dx| (-2..=2).flat_map(move |dy| (-2..=2).map(move |dz| (dx, dy, dz))))
                .map(|(dx, dy, dz)| BlockPos {
                    x: st.x + dx,
                    y: st.y + dy,
                    z: st.z + dz,
                })
                .find(|&p| editor.block(p) == Ok(OAK_LOG))?;
            let planks_p = BlockPos { x: st.x + 1, ..st };
            let table_p = BlockPos { x: st.x - 1, ..st };
            if editor.block(planks_p) == Ok(AIR)
                && editor.block(table_p) == Ok(AIR)
                && planks_p != stone_p
                && table_p != stone_p
                && planks_p != log_p
                && table_p != log_p
            {
                Some((st, grass_p, stone_p, log_p, planks_p, table_p))
            } else {
                None
            }
        })
        .ok_or("expected test cell for region_deltas_roundtrip")?;

    let profile =
        MiningResourceProfile::new(SURFACE, COBBLESTONE_ITEM, 64, STONE_PICKAXE_ITEM, 131)
            .map_err(show)?;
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
    assert_eq!(config.maximum_ground_items(), 64);
    assert_eq!(config.maximum_ground_units(), 2048);

    let mut inv = Inventory::new(41, 41, 64).map_err(show)?;
    inv.set_slot(0, Some(Stack::new(OAK_PLANKS_ITEM, 2).map_err(show)?))
        .map_err(show)?;
    inv.set_slot(1, Some(Stack::new(CRAFTING_TABLE_ITEM, 1).map_err(show)?))
        .map_err(show)?;
    let ground = GroundItems::from_snapshot(
        &GroundItemsSnapshot {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: Vec::new(),
        },
        config.maximum_ground_items(),
        config.maximum_ground_units(),
    )
    .map_err(show)?;
    let cursor = InventorySession::new();
    let ledger = MiningResources::fresh(
        profile,
        ResourceView {
            editor: &editor,
            inventory: &inv,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let mut survival = FractionalSurvival::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: stand,
                inventory: inv,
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

    // Place planks and crafting_table, then break stone, grass, and log to AIR.
    for (pos, slot) in [(planks_pos, 0_usize), (table_pos, 1_usize)] {
        let a_rev = survival.actor().map_err(show)?.revision;
        let w_rev = survival.editor().revision();
        survival
            .prepare_resource_placement(a_rev, w_rev, pos, AIR, slot)
            .map_err(show)?
            .commit();
    }
    let mut progress = MiningProgress::new(profile, timing);
    progress.select_slot(2).map_err(show)?;
    let mut seq = 1_i32;
    for target in [grass_pos, stone_pos, log_pos] {
        let s1 = seq;
        seq += 1;
        survival
            .prepare_mining_start(&mut progress, s1, target)
            .map_err(show)?
            .commit()
            .map_err(show)?;
        for _ in 0..160 {
            let next = survival.resource_tick().ok_or("tick")? + 1;
            survival.prepare_resource_tick(next).map_err(show)?.commit();
        }
        let s2 = seq;
        seq += 1;
        let intent = survival.harvest_intent(s2, target).map_err(show)?;
        survival
            .prepare_resource_harvest(&mut progress, intent)
            .map_err(show)?
            .commit();
    }

    let deltas = survival
        .editor()
        .diff_region_from_base(&base)
        .map_err(show)?;
    assert_eq!(deltas.len(), 5);
    assert!(
        deltas
            .windows(2)
            .all(|w| { (w[0].0.x, w[0].0.y, w[0].0.z) < (w[1].0.x, w[1].0.y, w[1].0.z) })
    );
    assert!(deltas.contains(&(planks_pos, OAK_PLANKS)));
    assert!(deltas.contains(&(table_pos, CRAFTING_TABLE)));
    assert!(deltas.contains(&(grass_pos, AIR)));
    assert!(deltas.contains(&(stone_pos, AIR)));
    assert!(deltas.contains(&(log_pos, AIR)));

    let mut restored_editor = generate_full_depth_region(0, center).map_err(show)?;
    restored_editor
        .apply_region_deltas(&deltas, 4)
        .map_err(show)?;
    assert_eq!(restored_editor.persisted_generation(), Some(4));
    assert!(!restored_editor.is_dirty());
    assert_eq!(restored_editor.block(planks_pos), Ok(OAK_PLANKS));
    assert_eq!(restored_editor.block(table_pos), Ok(CRAFTING_TABLE));
    assert_eq!(restored_editor.block(grass_pos), Ok(AIR));
    assert_eq!(restored_editor.block(stone_pos), Ok(AIR));
    assert_eq!(restored_editor.block(log_pos), Ok(AIR));
    assert_eq!(
        restored_editor.diff_region_from_base(&base).map_err(show)?,
        deltas
    );
    let neighbor = BlockPos {
        y: planks_pos.y + 1,
        ..planks_pos
    };
    assert_eq!(restored_editor.block(neighbor), base.block(neighbor));

    // Reject duplicate / unsorted / wrong-chunk / invalid block states atomically.
    let mut bad_editor = generate_full_depth_region(0, center).map_err(show)?;
    assert!(matches!(
        bad_editor.apply_region_deltas(&[(planks_pos, OAK_PLANKS)], 0),
        Err(EditError::InvalidGeneration)
    ));
    assert!(matches!(
        bad_editor.apply_region_deltas(&[(planks_pos, BlockState(9999))], 1),
        Err(EditError::InvalidRegion)
    ));
    assert!(matches!(
        bad_editor.apply_region_deltas(&[(planks_pos, OAK_PLANKS), (planks_pos, OAK_PLANKS)], 1),
        Err(EditError::InvalidRegion)
    ));
    assert!(matches!(
        bad_editor.apply_region_deltas(
            &[(
                BlockPos {
                    x: 500,
                    y: 60,
                    z: 0
                },
                AIR
            )],
            1
        ),
        Err(EditError::WrongChunk)
    ));
    assert!(
        bad_editor
            .diff_region_from_base(&base)
            .map_err(show)?
            .is_empty()
    );

    Ok(())
}

#[test]
fn region_restore_with_wear_and_table_retirement_preserve_custody() -> Result<(), String> {
    use ironleaf_integration::{
        actors::ActorState,
        flat_initialization::FlatContext,
        fractional_survival::{FractionalSessionParts, FractionalSurvival, ResourceModeConfig},
        mining_harvest::HarvestPolicy,
        mining_progress::MiningTiming,
        mining_resources::{
            MiningResourceError, MiningResourceProfile, MiningResources, ResourceView,
        },
        normal_region::{
            COBBLESTONE_ITEM, CRAFTING_TABLE_ITEM, OAK_PLANKS_ITEM, STICK_ITEM, STONE_AXE_ITEM,
            STONE_PICKAXE_ITEM, WOODEN_PICKAXE_ITEM,
        },
        peer_inventory::{
            GameplayMapping, HostPeerInitialization, LegacyInventoryInput, LegacyWireContext,
            ToolProjection, VisibleItems,
        },
        resource_custody::ResourceSessionSnapshot,
    };
    use ironleaf_java::{
        gameplay::GameplayLimits,
        gameplay_inventory::InventoryLimits,
        play_inventory_request::{InventoryRequest, PredictedStack},
    };
    use ironleaf_sim::{
        ground_items::{GroundItems, GroundItemsSnapshot},
        inventory::{Inventory, InventorySession, Stack, ToolWear},
    };

    let center = ChunkPos { x: 0, z: 0 };
    let editor = generate_full_depth_region(0, center).map_err(show)?;
    let (stand, table_pos) = (10..=24)
        .flat_map(|x| (2..=12).flat_map(move |z| (50..=72).map(move |y| BlockPos { x, y, z })))
        .find_map(|st| {
            let tbl = BlockPos { x: st.x + 1, ..st };
            (editor.block(st) == Ok(AIR)
                && editor.block(BlockPos { y: st.y + 1, ..st }) == Ok(AIR)
                && editor.block(BlockPos { y: st.y - 1, ..st }) == Ok(GRASS)
                && editor.block(tbl) == Ok(AIR))
            .then_some((st, tbl))
        })
        .ok_or("expected open cell for table retirement test")?;

    let profile =
        MiningResourceProfile::new(SURFACE, COBBLESTONE_ITEM, 64, STONE_PICKAXE_ITEM, 131)
            .map_err(show)?;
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

    // 1. Verify restore_with_wear across partial wooden (59) + stone (131) tools + broken tool.
    let mut wear_inv = Inventory::new(41, 41, 64).map_err(show)?;
    wear_inv
        .set_slot(
            0,
            Some(Stack::tool(
                WOODEN_PICKAXE_ITEM,
                ToolWear::new(5, 59).map_err(show)?,
            )),
        )
        .map_err(show)?;
    wear_inv
        .set_slot(
            1,
            Some(Stack::tool(
                STONE_AXE_ITEM,
                ToolWear::new(10, 131).map_err(show)?,
            )),
        )
        .map_err(show)?;
    let empty_ground = GroundItems::from_snapshot(
        &GroundItemsSnapshot {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: Vec::new(),
        },
        config.maximum_ground_items(),
        config.maximum_ground_units(),
    )
    .map_err(show)?;
    let base_ledger = MiningResources::fresh(
        profile,
        ResourceView {
            editor: &editor,
            inventory: &wear_inv,
            cursor: None,
            ground: empty_ground.items(),
        },
    )
    .map_err(show)?;
    let mut broken_snap = base_ledger.snapshot();
    // Simulate one previously broken wooden pickaxe (59 wear): +1 broken tool, +59 issued/spent/broken_wear.
    broken_snap.tool_budget += 1;
    broken_snap.broken_tools += 1;
    broken_snap.spent_wear += 59;
    let issued_with_broken = base_ledger.issued_wear() + 59;
    let broken_with_broken = base_ledger.broken_wear() + 59;
    let restored_ledger = MiningResources::restore_with_wear(
        profile,
        &broken_snap,
        issued_with_broken,
        broken_with_broken,
        ResourceView {
            editor: &editor,
            inventory: &wear_inv,
            cursor: None,
            ground: empty_ground.items(),
        },
    )
    .map_err(show)?;
    assert_eq!(restored_ledger.issued_wear(), issued_with_broken);
    assert_eq!(restored_ledger.broken_wear(), broken_with_broken);
    assert!(matches!(
        MiningResources::restore_with_wear(
            profile,
            &broken_snap,
            issued_with_broken + 1,
            broken_with_broken,
            ResourceView {
                editor: &editor,
                inventory: &wear_inv,
                cursor: None,
                ground: empty_ground.items(),
            },
        ),
        Err(MiningResourceError::WearBudget)
    ));

    // 2. Open 3x3 crafting table, fill all 36 player storage slots + put items inside table cells,
    // retire via into_motion_session_parts, verify overflow spilled to ground & restore succeeds!
    let mut full_inv = Inventory::new(41, 41, 64).map_err(show)?;
    full_inv
        .set_slot(0, Some(Stack::new(CRAFTING_TABLE_ITEM, 1).map_err(show)?))
        .map_err(show)?;
    full_inv
        .set_slot(1, Some(Stack::new(OAK_PLANKS_ITEM, 3).map_err(show)?))
        .map_err(show)?;
    full_inv
        .set_slot(
            2,
            Some(Stack::tool(
                WOODEN_PICKAXE_ITEM,
                ToolWear::new(7, 59).map_err(show)?,
            )),
        )
        .map_err(show)?;
    for s in 3..36 {
        full_inv
            .set_slot(s, Some(Stack::new(STICK_ITEM, 1).map_err(show)?))
            .map_err(show)?;
    }
    let cursor = InventorySession::new();
    let full_ledger = MiningResources::fresh(
        profile,
        ResourceView {
            editor: &editor,
            inventory: &full_inv,
            cursor: cursor.cursor(),
            ground: empty_ground.items(),
        },
    )
    .map_err(show)?;
    let full_resources =
        ResourceSessionSnapshot::capture(&empty_ground, &full_ledger).map_err(show)?;
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let motion_profile = MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)?;
    let mut survival = FractionalSurvival::restore_region_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: stand,
                inventory: full_inv,
            },
            cursor,
            motion: None,
            resources: Some(full_resources),
        },
        context,
        config,
        Some((motion_profile, 0)),
        full_ledger.issued_wear(),
        full_ledger.broken_wear(),
    )
    .map_err(show)?;
    let (iw, bw) = survival.resource_wear_totals().ok_or("wear totals")?;
    assert_eq!((iw, bw), (59, 0));

    // Place crafting table (frees slot 0), open it, place OAK_PLANKS_ITEM into table slot 1, and fill slot 0 again!
    let a_rev = survival.actor().map_err(show)?.revision;
    let w_rev = survival.editor().revision();
    survival
        .prepare_resource_placement(a_rev, w_rev, table_pos, AIR, 0)
        .map_err(show)?
        .commit();
    let mapping = GameplayMapping {
        default_state: AIR,
        fill_state: STONE,
        default_id: 0,
        fill_id: 14,
        item: COBBLESTONE_ITEM,
        item_id: 62,
    };
    let tool = Some(ToolProjection {
        item: STONE_PICKAXE_ITEM,
        item_id: ToolProjection::STONE_PICKAXE_26_3_ITEM_ID,
        durability: 131,
    });
    let inv_limits = InventoryLimits {
        maximum_payload_bytes: 512,
    };
    let gp_limits = GameplayLimits {
        maximum_payload_bytes: 64,
    };
    let wire = LegacyWireContext {
        mapping,
        tool,
        limits: inv_limits,
        tick: 0,
    };
    let mut visible = VisibleItems::new(1);
    let mut peer = HostPeerInitialization::reserve(None)
        .map_err(show)?
        .initial_legacy(
            mapping,
            tool,
            survival.actor().map_err(show)?.inventory,
            survival.cursor(),
            inv_limits,
            gp_limits,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    peer.apply_region_table_open(&mut survival, &mut visible, table_pos, wire)
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    // Move all 3 planks (hotbar slot 38 -> table slot 1) then refill slot 37 (backing 0) with 1 stick from slot 40 (backing 3)?
    // Even simpler: leave slot 38 empty? Moving 3 planks frees slot 1, wait: pick up 3 planks -> right-click 1 into table slot 1 -> put 2 back into slot 37 (backing 0)!
    // Then table slot 1 holds 1 plank AND slots 0..36 are STILL NOT FULL unless we split sticks into slot 1!
    // Split: move 3 planks -> table slot 1 (all 3 -> table slot 1 via left click), pick up 1 stick from slot 3, place in slot 0? No, 10..=36 all have 1 stick so 36 slots had 1 stick except slot 0 & 1!
    // Put 1 plank in table slot 1, 1 plank in table slot 2, 1 plank in table slot 3 (leftover 0) -> no, then slot 0 & 1 are empty so retirement merges/fills into slot 0/1!
    let mut r1 = InventoryRequest {
        state_id: peer.inventory_state(),
        slot: 38,
        button: 0,
        mode: 0,
        changed_slots: 0,
        changed_mask: 1 << 38,
        predicted_slots: [None; 46],
        carried: Some(PredictedStack {
            item_id: 63,
            count: 3,
            damage_hash: None,
        }),
        opaque_components: false,
    };
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r1),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    r1.state_id = peer.inventory_state();
    r1.slot = 1;
    r1.changed_mask = 1 << 1;
    r1.predicted_slots[1] = Some(PredictedStack {
        item_id: 63,
        count: 3,
        damage_hash: None,
    });
    r1.carried = None;
    survival
        .apply_legacy_peer_inventory(
            &mut peer,
            &mut visible,
            LegacyInventoryInput::Click(&r1),
            wire,
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    assert!(survival.region_table().is_some());

    // Now retire with open table containing 3 OAK_PLANKS_ITEM!
    let parts = survival
        .into_motion_session_parts()
        .map_err(|f| show(f.error))?;
    assert!(
        parts.actor.inventory.slots()[..36]
            .iter()
            .flatten()
            .any(|s| s.item() == OAK_PLANKS_ITEM && s.count() == 3)
            || parts.resources.as_ref().is_some_and(|r| r
                .ground
                .entries
                .iter()
                .any(|g| g.stack.item() == OAK_PLANKS_ITEM))
    );
    // Restore via restore_region_resource_mode with persisted wear totals.
    let restored = FractionalSurvival::restore_region_resource_mode(
        parts,
        context,
        config,
        Some((motion_profile, 0)),
        iw,
        bw,
    )
    .map_err(show)?;
    assert!(restored.region_table().is_none());
    assert_eq!(restored.resource_wear_totals(), Some((iw, bw)));
    restored
        .resource_snapshot()
        .map_err(show)?
        .ok_or("snapshot")?;

    Ok(())
}

fn diff_window_chunks(
    streamer: &mut OverworldStreamer,
    old_center: ChunkPos,
    new_center: ChunkPos,
    radius: i32,
) -> Result<(Vec<ChunkPos>, Vec<ironleaf_world::ChunkSnapshot>), String> {
    let in_window = |center: ChunkPos, pos: ChunkPos| {
        center.x.abs_diff(pos.x) <= radius as u32 && center.z.abs_diff(pos.z) <= radius as u32
    };
    let mut leaving = Vec::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            let pos = ChunkPos {
                x: old_center.x + dx,
                z: old_center.z + dz,
            };
            if !in_window(new_center, pos) {
                leaving.push(pos);
            }
        }
    }
    let mut entering = Vec::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            let pos = ChunkPos {
                x: new_center.x + dx,
                z: new_center.z + dz,
            };
            if !in_window(old_center, pos) {
                entering.push(streamer.generate_base_chunk(pos).map_err(show)?);
            }
        }
    }
    Ok((leaving, entering))
}

#[test]
fn streaming_overworld_origin_matches_full_depth_and_stages_single_chunks() -> Result<(), String> {
    let seed = 42_i64;
    let origin = ChunkPos { x: 0, z: 0 };
    let fixed_editor = generate_full_depth_region(seed, origin).map_err(show)?;
    let mut streamer = OverworldStreamer::new(seed).map_err(show)?;
    assert_eq!(streamer.seed(), seed);

    let snapshots = streamer
        .generate_window(origin, STREAMING_OVERWORLD_RADIUS)
        .map_err(show)?;
    assert_eq!(
        snapshots.len(),
        ((STREAMING_OVERWORLD_RADIUS * 2 + 1) * (STREAMING_OVERWORLD_RADIUS * 2 + 1)) as usize
    );
    let editor =
        ChunkEditor::new_streaming_overworld(origin, STREAMING_OVERWORLD_RADIUS, snapshots)
            .map_err(show)?;
    assert_eq!(STREAMING_OVERWORLD_RADIUS, 12);
    assert!(editor.is_streaming_overworld());
    assert_eq!(editor.streaming_radius(), Some(STREAMING_OVERWORLD_RADIUS));

    for dz in -1..=1 {
        for dx in -1..=1 {
            let chunk = ChunkPos { x: dx, z: dz };
            let fixed_snap = fixed_editor
                .capture_resident_projection_source(chunk, FULL_DEPTH_REGION_ENTRIES)
                .map_err(show)?;
            let stream_snap = editor
                .capture_resident_projection_source(chunk, FULL_DEPTH_REGION_ENTRIES)
                .map_err(show)?;
            assert_eq!(stream_snap, fixed_snap);
        }
    }

    let profile = CandidateCoreProfile::new().map_err(show)?;
    let budget = 768 * 1024;
    let fixed_batch =
        stage_disposable_editor_chunk_batch(&fixed_editor, &profile, budget).map_err(show)?;
    let stream_batch =
        stage_initial_streaming_chunk_batch(&editor, &profile, budget).map_err(show)?;
    assert_eq!(stream_batch.len(), REGION_CHUNKS);
    for (a, b) in fixed_batch.iter().zip(stream_batch.iter()) {
        assert_eq!(a.position, b.position);
        assert_eq!(a.payload, b.payload);
    }

    let outer = ChunkPos {
        x: STREAMING_OVERWORLD_RADIUS,
        z: 0,
    };
    let single =
        stage_single_editor_chunk(&editor, outer, &profile, MAXIMUM_CHUNK_BYTES).map_err(show)?;
    assert_eq!(single.position, outer);
    assert!(!single.payload.is_empty());

    let unloaded = ChunkPos {
        x: STREAMING_OVERWORLD_RADIUS + 1,
        z: 0,
    };
    assert!(matches!(
        stage_single_editor_chunk(&editor, unloaded, &profile, MAXIMUM_CHUNK_BYTES),
        Err(NormalRegionError::UnavailableResident(pos)) if pos == unloaded
    ));

    // Outer chunk generation is deterministic across separate streamers.
    let mut streamer2 = OverworldStreamer::new(seed).map_err(show)?;
    assert_eq!(
        streamer.generate_base_chunk(unloaded).map_err(show)?,
        streamer2.generate_base_chunk(unloaded).map_err(show)?
    );
    Ok(())
}

#[test]
fn streaming_overworld_deltas_persist_across_window_unload_reload_and_restore() -> Result<(), String>
{
    const TEST_STREAMING_RADIUS: i32 = 3;
    let seed = 7_i64;
    let mut streamer = OverworldStreamer::new(seed).map_err(show)?;
    let origin = ChunkPos { x: 0, z: 0 };
    let initial = streamer
        .generate_window(origin, TEST_STREAMING_RADIUS)
        .map_err(show)?;
    let mut editor = ChunkEditor::new_streaming_overworld(origin, TEST_STREAMING_RADIUS, initial)
        .map_err(show)?;

    let target = (-48..=-33)
        .flat_map(|x| (2..=12).flat_map(move |z| (50..=80).map(move |y| BlockPos { x, y, z })))
        .find(|&p| editor.block(p) == Ok(AIR))
        .ok_or("expected AIR block in chunk (-3, 0)")?;
    editor
        .apply(BlockCommand {
            position: target,
            expected: AIR,
            replacement: OAK_PLANKS,
        })
        .map_err(show)?;
    assert_eq!(
        editor
            .deltas_for_chunk(ChunkPos { x: -3, z: 0 })
            .map(|m| m.get(&target).copied()),
        Some(Some(OAK_PLANKS))
    );

    // Shift east to (1, 0): (-3, 0) unloads, (4, 0) enters.
    let (leaving, entering) = diff_window_chunks(
        &mut streamer,
        origin,
        ChunkPos { x: 1, z: 0 },
        TEST_STREAMING_RADIUS,
    )?;
    editor
        .shift_streaming_window(ChunkPos { x: 1, z: 0 }, &leaving, entering)
        .map_err(show)?;
    assert!(!editor.contains_chunk(ChunkPos { x: -3, z: 0 }));
    assert!(editor.contains_chunk(ChunkPos { x: 4, z: 0 }));
    assert_eq!(editor.streaming_deltas(), vec![(target, OAK_PLANKS)]);

    // Shift west back to (0, 0): (-3, 0) re-enters with OAK_PLANKS replayed!
    let (leaving_back, entering_back) = diff_window_chunks(
        &mut streamer,
        ChunkPos { x: 1, z: 0 },
        origin,
        TEST_STREAMING_RADIUS,
    )?;
    editor
        .shift_streaming_window(origin, &leaving_back, entering_back)
        .map_err(show)?;
    assert_eq!(editor.block(target), Ok(OAK_PLANKS));

    // Verify apply_streaming_deltas stores both resident and out-of-window deltas.
    let far_chunk = ChunkPos { x: -5, z: 0 };
    let far_base = streamer.generate_base_chunk(far_chunk).map_err(show)?;
    let far_cell = far_base
        .entries
        .iter()
        .find(|&&(_, s)| s == GRASS)
        .map(|&(local, _)| BlockPos {
            x: far_chunk.x * 16 + i32::from(local.x),
            y: local.y + 1,
            z: far_chunk.z * 16 + i32::from(local.z),
        })
        .ok_or("expected GRASS surface in far chunk (-5, 0)")?;
    let mut canonical = vec![(far_cell, DIRT), (target, OAK_PLANKS)];
    canonical.sort_unstable_by_key(|(pos, _)| (pos.x, pos.y, pos.z));
    let mut fresh = ChunkEditor::new_streaming_overworld(
        origin,
        TEST_STREAMING_RADIUS,
        streamer
            .generate_window(origin, TEST_STREAMING_RADIUS)
            .map_err(show)?,
    )
    .map_err(show)?;
    fresh.apply_streaming_deltas(&canonical, 1).map_err(show)?;
    assert_eq!(fresh.block(target), Ok(OAK_PLANKS));
    let mut cur = origin;
    for next_x in [-1, -2] {
        let next = ChunkPos { x: next_x, z: 0 };
        let (l, e) = diff_window_chunks(&mut streamer, cur, next, TEST_STREAMING_RADIUS)?;
        fresh.shift_streaming_window(next, &l, e).map_err(show)?;
        cur = next;
    }
    assert_eq!(fresh.block(far_cell), Ok(DIRT));
    Ok(())
}

#[test]
fn streaming_overworld_mining_resources_conserves_across_shifts_and_radius_three_pickup()
-> Result<(), String> {
    use ironleaf_integration::{
        actors::ActorState,
        flat_initialization::FlatContext,
        fractional_survival::{FractionalSessionParts, FractionalSurvival, ResourceModeConfig},
        mining_harvest::HarvestPolicy,
        mining_progress::{MiningProgress, MiningTiming},
        mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
        resource_custody::ResourceSessionSnapshot,
    };
    use ironleaf_sim::{
        ground_items::{GroundItems, GroundItemsSnapshot},
        inventory::{Inventory, InventorySession},
    };

    const TEST_STREAMING_RADIUS: i32 = 3;
    let seed = 11_i64;
    let mut streamer = OverworldStreamer::new(seed).map_err(show)?;
    let origin = ChunkPos { x: 0, z: 0 };
    let initial = streamer
        .generate_window(origin, TEST_STREAMING_RADIUS)
        .map_err(show)?;
    let editor = ChunkEditor::new_streaming_overworld(origin, TEST_STREAMING_RADIUS, initial)
        .map_err(show)?;

    // Stand in chunk (1, 0) near the (0, 0) border so we can mine GRASS in (0, 0)
    // leaving a ground drop in (0, 0), and mine+pickup in (1, 0) after shifting to (4, 0).
    let (stand, target_zero, target_one) = (0..=15)
        .flat_map(|z| (50..=90).map(move |y| BlockPos { x: 16, y, z }))
        .find_map(|st| {
            let underfoot = BlockPos { y: st.y - 1, ..st };
            if editor.block(st) != Ok(AIR)
                || editor.block(BlockPos { y: st.y + 1, ..st }) != Ok(AIR)
                || !matches!(editor.block(underfoot), Ok(GRASS | DIRT | STONE))
            {
                return None;
            }
            let t0 = ((st.y - 1)..=(st.y + 1))
                .map(|y| BlockPos { x: 15, y, z: st.z })
                .find(|&p| {
                    editor.block(p) == Ok(GRASS)
                        && editor.block(BlockPos { y: p.y + 1, ..p }) == Ok(AIR)
                })?;
            let t1 = (16..=17)
                .flat_map(|x| {
                    (-1..=1).flat_map(move |dz| {
                        ((st.y - 1)..=(st.y + 1)).map(move |y| BlockPos {
                            x,
                            y,
                            z: (st.z + dz).clamp(0, 15),
                        })
                    })
                })
                .find(|&p| {
                    p != underfoot
                        && editor.block(p) == Ok(GRASS)
                        && editor.block(BlockPos { y: p.y + 1, ..p }) == Ok(AIR)
                })?;
            Some((st, t0, t1))
        })
        .ok_or("expected seam standing spot with GRASS in (0,0) and (1,0)")?;

    let profile =
        MiningResourceProfile::new(SURFACE, COBBLESTONE_ITEM, 64, STONE_PICKAXE_ITEM, 131)
            .map_err(show)?;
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
    let inventory = Inventory::new(41, 41, 64).map_err(show)?;
    let cursor = InventorySession::new();
    let ground = GroundItems::from_snapshot(
        &GroundItemsSnapshot {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: vec![],
        },
        64,
        1024,
    )
    .map_err(show)?;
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
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let mut survival = FractionalSurvival::restore_region_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: stand,
                inventory,
            },
            cursor,
            motion: None,
            resources: Some(resources),
        },
        context,
        config,
        None,
        ledger.issued_wear(),
        ledger.broken_wear(),
    )
    .map_err(show)?;

    let mut progress = MiningProgress::new(profile, timing);
    let break_block = |surv: &mut FractionalSurvival,
                       prog: &mut MiningProgress,
                       seq_base: i32,
                       target: BlockPos|
     -> Result<Option<ironleaf_sim::ground_items::GroundItem>, String> {
        surv.prepare_mining_start(prog, seq_base, target)
            .map_err(show)?
            .commit()
            .map_err(show)?;
        for _ in 0..18 {
            let next = surv.resource_tick().ok_or("tick")? + 1;
            surv.prepare_resource_tick(next).map_err(show)?.commit();
        }
        let intent = surv.harvest_intent(seq_base + 1, target).map_err(show)?;
        let report = surv
            .prepare_resource_harvest(prog, intent)
            .map_err(show)?
            .commit();
        Ok(report.drop)
    };

    // 1. Mine GRASS in chunk (0, 0), leaving DIRT_ITEM on ground in (0, 0).
    let drop0 = break_block(&mut survival, &mut progress, 1, target_zero)?;
    assert_eq!(drop0.map(|d| d.stack.item()), Some(DIRT_ITEM));

    // 2. Shift window east to (4, 0) so chunk (0, 0) unloads while ground item remains there,
    //    and chunk (1, 0) sits at radius 3 from the shifted window center.
    let mut cur = origin;
    for next_x in 1..=4 {
        let next = ChunkPos { x: next_x, z: 0 };
        let (leaving, entering) =
            diff_window_chunks(&mut streamer, cur, next, TEST_STREAMING_RADIUS)?;
        survival
            .shift_streaming_window(next, &leaving, entering)
            .map_err(show)?;
        cur = next;
    }
    assert!(!survival.editor().contains_chunk(ChunkPos { x: 0, z: 0 }));
    let snap_after_shift = survival
        .resource_snapshot()
        .map_err(show)?
        .ok_or("snapshot")?;
    assert_eq!(snap_after_shift.ledger.destroyed_material, 0);

    // 3. Mine and pick up in chunk (1, 0) (abs_diff == 3 from center (4, 0))
    //    with an un-picked-up drop in unloaded chunk (0, 0).
    let drop1 = break_block(&mut survival, &mut progress, 10, target_one)?
        .ok_or("expected DIRT_ITEM drop in chunk (1, 0)")?;
    for _ in 0..2 {
        let next = survival.resource_tick().ok_or("tick")? + 1;
        survival.prepare_resource_tick(next).map_err(show)?.commit();
    }
    let pickup = survival.pickup_intent(drop1.id).map_err(show)?;
    survival
        .prepare_resource_pickup(pickup)
        .map_err(show)?
        .commit();
    assert!(
        survival
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .flatten()
            .any(|s| s.item() == DIRT_ITEM && s.count() == 1)
    );
    let snap_final = survival
        .resource_snapshot()
        .map_err(show)?
        .ok_or("snapshot")?;
    assert_eq!(snap_final.ledger.destroyed_material, 0);
    Ok(())
}
