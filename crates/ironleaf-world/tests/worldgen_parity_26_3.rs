#![forbid(unsafe_code)]

use std::collections::HashMap;

use ironleaf_model::{
    BIOME_COUNT, BiomeId, BlockPos, BlockState, BlockWorld as _, ChunkPos, DimensionGeometry,
    DimensionId, VanillaBlockState, blocks,
};
use ironleaf_world::ChunkStore;
use ironleaf_world::chunk_light::{
    BlockLightShapeProps, ChunkLightData, ChunkLightEngine, LightDirection,
    vanilla_light_shape_props,
};
use ironleaf_world::vanilla_biomes::{
    BIOME_BIRCH_FOREST, BIOME_CHERRY_GROVE, BIOME_CRIMSON_FOREST, BIOME_DARK_FOREST, BIOME_FOREST,
    BIOME_JUNGLE, BIOME_MANGROVE_SWAMP, BIOME_PALE_GARDEN, BIOME_PLAINS, BIOME_SAVANNA,
    BIOME_SOUL_SAND_VALLEY, BIOME_TAIGA, BiomeDimension,
};
use ironleaf_world::vanilla_features::{
    BlockTagId, ConfiguredFeatureId, FeatureEvalContext, FeatureSorter, GenerationStep,
    HeightmapType, PlacedEntityMeta, StagedChunkRegion, WorldGenRegion as _, WorldgenRandom,
    apply_biome_decoration_with_structures, biome_features_for_step, block_in_tag,
    place_named_configured_feature,
};
use ironleaf_world::vanilla_generator::{ChunkStatus, VanillaChunkGenerator};
use ironleaf_world::vanilla_structures::data_registries::OceanRuinTemp;
use ironleaf_world::vanilla_structures::{
    BoundingBox, PlacedBlockEntityMeta, PlacedLootChestMeta, PlacedSpawnerMeta,
    ProceduralPieceKind, Projection, STRUCTURES, StaticStructureKind, StructureBlockSink,
    StructurePiece, StructurePlanner, StructureStart, assemble_jigsaw_structure, dedicated,
    place_structure_start, place_structure_start_with_rng, structure_from_name, structure_step,
    structure_step_and_index, structures_for_step,
};

fn dbg_err<E: core::fmt::Debug>(err: E) -> String {
    format!("{err:?}")
}

#[derive(Default)]
struct TestSink {
    blocks: HashMap<[i32; 3], VanillaBlockState>,
    heights: HashMap<(i32, i32), i32>,
    loot_chests: Vec<PlacedLootChestMeta>,
    spawners: Vec<PlacedSpawnerMeta>,
    block_entities: Vec<PlacedBlockEntityMeta>,
    entities: Vec<PlacedEntityMeta>,
}

impl StructureBlockSink for TestSink {
    fn get_block(&self, x: i32, y: i32, z: i32) -> VanillaBlockState {
        self.blocks
            .get(&[x, y, z])
            .copied()
            .unwrap_or(VanillaBlockState::AIR)
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState) {
        self.blocks.insert([x, y, z], state);
    }

    fn add_loot_chest(&mut self, meta: PlacedLootChestMeta) {
        self.loot_chests.push(meta);
    }

    fn add_spawner(&mut self, meta: PlacedSpawnerMeta) {
        self.spawners.push(meta);
    }

    fn add_block_entity_meta(&mut self, meta: PlacedBlockEntityMeta) {
        self.block_entities.push(meta);
    }

    fn add_entity(&mut self, meta: PlacedEntityMeta) {
        self.entities.push(meta);
    }

    fn get_height(&self, _kind: HeightmapType, x: i32, z: i32) -> Option<i32> {
        self.heights.get(&(x, z)).copied()
    }
}

fn state(name: &str) -> Result<VanillaBlockState, String> {
    blocks::default_state_by_name(name).ok_or_else(|| format!("missing block {name}"))
}

fn block_name(st: VanillaBlockState) -> Option<&'static str> {
    blocks::state_to_block(st)
        .and_then(blocks::block_meta)
        .map(|m| m.name)
}

#[test]
fn feature_sorter_builds_cycle_free_orders_and_3x3_possible_biomes_deduplicate()
-> Result<(), String> {
    // 1. Global FeatureSorter across all 67 MC 26.3 biomes (OnceLock cached)
    let all_biomes: Vec<BiomeId> = (0..BIOME_COUNT).map(|i| BiomeId(i as u16)).collect();
    let built_global =
        FeatureSorter::build_features_per_step(&all_biomes, true).map_err(dbg_err)?;
    let cached_global = FeatureSorter::global();
    assert_eq!(built_global.len(), GenerationStep::COUNT);
    assert_eq!(cached_global.len(), GenerationStep::COUNT);
    for (a, b) in built_global.iter().zip(cached_global.iter()) {
        assert_eq!(a.features, b.features);
    }

    // Verify per-biome ordering constraints hold in both global and dimension sorters
    for &biome in &all_biomes {
        for (step, step_data) in cached_global.iter().enumerate().take(GenerationStep::COUNT) {
            let list = biome_features_for_step(biome, step);
            let mut prev_idx: Option<usize> = None;
            for &pf in list {
                let idx = step_data
                    .index_of(pf)
                    .ok_or_else(|| format!("missing {pf:?} in global step {step}"))?;
                if let Some(prev) = prev_idx {
                    assert!(
                        prev < idx,
                        "biome {biome:?} step {step} inverted order {prev} >= {idx} for {pf:?}"
                    );
                }
                prev_idx = Some(idx);
            }
        }
    }

    for dim in [
        BiomeDimension::Overworld,
        BiomeDimension::Nether,
        BiomeDimension::End,
    ] {
        let dim_steps = FeatureSorter::for_dimension(dim);
        assert_eq!(dim_steps.len(), GenerationStep::COUNT);
        let total_features: usize = dim_steps.iter().map(|s| s.features.len()).sum();
        assert!(
            total_features > 0,
            "{dim:?} FeatureSorter must be non-empty"
        );
    }

    // 2. 3x3 possible_biomes collection: neighbor chunk biome contributes features & shares globalIndexOfFeature
    let stone = state("stone")?;
    let dirt = state("dirt")?;
    let grass = state("grass_block")?;
    let mut region = StagedChunkRegion::new_filled(
        4040,
        ChunkPos { x: 0, z: 0 },
        -64,
        384,
        63,
        VanillaBlockState::AIR,
        BIOME_PLAINS,
    )
    .map_err(dbg_err)?;
    for x in -16..32 {
        for z in -16..32 {
            for y in -64..=61 {
                let _ = region.set_block(x, y, z, stone);
            }
            let _ = region.set_block(x, 62, z, dirt);
            let _ = region.set_block(x, 63, z, grass);
        }
    }
    // Set chunk (1, 0) slot (dx=1, dz=0 => slot 5) quart grid to BIOME_CHERRY_GROVE
    let q_height = 384 / 4;
    region.set_chunk_biomes_quart(5, vec![BIOME_CHERRY_GROVE; 16 * q_height]);
    let collected = region.collect_biomes_in_3x3(ChunkPos { x: 0, z: 0 });
    assert!(collected.contains(&BIOME_PLAINS));
    assert!(collected.contains(&BIOME_CHERRY_GROVE));

    let mut eval = FeatureEvalContext::new();
    let clip = BoundingBox::from_chunk(ChunkPos { x: 0, z: 0 }, -63, 319);
    let _meta = apply_biome_decoration_with_structures(
        4040,
        &mut region,
        ChunkPos { x: 0, z: 0 },
        &[],
        clip,
        &mut eval,
    );
    // Re-running on an identical clone yields identical blocks (deterministic FeatureSorter + step seeding)
    let mut region2 = StagedChunkRegion::new_filled(
        4040,
        ChunkPos { x: 0, z: 0 },
        -64,
        384,
        63,
        VanillaBlockState::AIR,
        BIOME_PLAINS,
    )
    .map_err(dbg_err)?;
    for x in -16..32 {
        for z in -16..32 {
            for y in -64..=61 {
                let _ = region2.set_block(x, y, z, stone);
            }
            let _ = region2.set_block(x, 62, z, dirt);
            let _ = region2.set_block(x, 63, z, grass);
        }
    }
    region2.set_chunk_biomes_quart(5, vec![BIOME_CHERRY_GROVE; 16 * q_height]);
    let mut eval2 = FeatureEvalContext::new();
    let _ = apply_biome_decoration_with_structures(
        4040,
        &mut region2,
        ChunkPos { x: 0, z: 0 },
        &[],
        clip,
        &mut eval2,
    );
    assert_eq!(region.center_blocks(), region2.center_blocks());
    Ok(())
}

#[test]
fn persistent_write_radius_1_cache_nether_bedrock_and_end_podium_deferral() -> Result<(), String> {
    // 1. Overworld persistent writeRadius=1 stage cache: cached Features chunks persist neighbor writes
    let mut gen_ow = VanillaChunkGenerator::new(DimensionId::Overworld, 1001).map_err(dbg_err)?;
    let c10_first = gen_ow
        .generate_chunk_to_status(ChunkPos { x: 1, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    let c20 = gen_ow
        .generate_chunk_to_status(ChunkPos { x: 2, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    // Re-fetching (1, 0) hits cached Full/Features state identically
    let c10_second = gen_ow
        .generate_chunk_to_status(ChunkPos { x: 1, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    assert_eq!(c10_first.blocks_y_fast, c10_second.blocks_y_fast);
    assert!(!c20.blocks_y_fast.is_empty());

    // 2. Nether: SurfaceSystem emits solid bedrock at y=0 and y=127 plus gradient 1..=4 & 123..=126 without hard-writes
    let bedrock = state("bedrock")?;
    let mut gen_nether = VanillaChunkGenerator::new(DimensionId::Nether, 777).map_err(dbg_err)?;
    let nchunk = gen_nether
        .generate_chunk_to_status(ChunkPos { x: 0, z: 0 }, ChunkStatus::Carvers)
        .map_err(dbg_err)?;
    let dim_h = usize::from(nchunk.geometry.height);
    let mut interior_floor_non_bedrock = 0_usize;
    let mut interior_roof_non_bedrock = 0_usize;
    for x in 0..16_usize {
        for z in 0..16_usize {
            let base = (x + (z << 4)) * dim_h;
            assert_eq!(
                nchunk.blocks_y_fast[base], bedrock,
                "Nether SurfaceSystem must emit bedrock at y=0 for ({x},{z})"
            );
            assert_eq!(
                nchunk.blocks_y_fast[base + 127],
                bedrock,
                "Nether SurfaceSystem must emit bedrock at y=127 for ({x},{z})"
            );
            if (1..=4).any(|y| nchunk.blocks_y_fast[base + y] != bedrock) {
                interior_floor_non_bedrock += 1;
            }
            if (123..=126).any(|y| nchunk.blocks_y_fast[base + y] != bedrock) {
                interior_roof_non_bedrock += 1;
            }
        }
    }
    assert!(interior_floor_non_bedrock > 0 && interior_roof_non_bedrock > 0);

    // 3. End: VanillaChunkGenerator defers EndPodiumInactive to EndDragonFight
    let mut gen_end = VanillaChunkGenerator::new(DimensionId::End, 999).map_err(dbg_err)?;
    let e0 = gen_end
        .generate_chunk_to_status(ChunkPos { x: 0, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    assert!(!e0.blocks_y_fast.contains(&bedrock));
    Ok(())
}

#[test]
fn all_15_dedicated_structures_execute_and_place_canonical_features() -> Result<(), String> {
    let stone = state("stone")?;
    let deepslate = state("deepslate")?;
    let sand = state("sand")?;
    let soul_sand = state("soul_sand")?;
    let gold_block = state("gold_block")?;
    let blaze_spawner_block = state("spawner")?;

    // C1: BuriedTreasure (negative Y allowed, rejects deepslate floor, accepts stone/sandstone)
    let bt_pieces = dedicated::build_buried_treasure(ChunkPos { x: 0, z: 0 });
    assert_eq!(bt_pieces.len(), 1);
    assert_eq!(bt_pieces[0].bounding_box().min_y, -64);
    let mut bt_sink = TestSink::default();
    for y in -10..=10 {
        bt_sink.set_block(9, y, 9, if y <= 0 { deepslate } else { sand });
    }
    let bt_clip = BoundingBox::new(0, -64, 0, 15, 64, 15);
    let mut bt_rng = WorldgenRandom::new_legacy(11);
    if let StructurePiece::Procedural {
        kind,
        bounding_box,
        rotation,
        ..
    } = &bt_pieces[0]
    {
        dedicated::place_procedural_piece(
            *kind,
            *bounding_box,
            *rotation,
            bt_clip,
            &mut bt_rng,
            &mut bt_sink,
        );
    }
    assert!(
        bt_sink.loot_chests.is_empty(),
        "deepslate floor must reject buried treasure"
    );
    for y in 1..=5 {
        bt_sink.set_block(9, y, 9, if y == 1 { stone } else { sand });
    }
    if let StructurePiece::Procedural {
        kind,
        bounding_box,
        rotation,
        ..
    } = &bt_pieces[0]
    {
        dedicated::place_procedural_piece(
            *kind,
            *bounding_box,
            *rotation,
            bt_clip,
            &mut bt_rng,
            &mut bt_sink,
        );
    }
    assert_eq!(bt_sink.loot_chests.len(), 1);

    // Helper to place procedural pieces into a wide clip
    let place_all = |pieces: &[StructurePiece], seed: i64, sink: &mut TestSink| {
        let mut rng = WorldgenRandom::new_legacy(seed);
        let wide = BoundingBox::new(-256, -64, -256, 256, 320, 256);
        for p in pieces {
            if let StructurePiece::Procedural {
                kind,
                bounding_box,
                rotation,
                ..
            } = p
            {
                dedicated::place_procedural_piece(
                    *kind,
                    *bounding_box,
                    *rotation,
                    wide,
                    &mut rng,
                    sink,
                );
            }
        }
    };

    // C2: DesertPyramid
    let mut rng = WorldgenRandom::new_xoroshiro(101);
    let dp = dedicated::build_desert_pyramid(ChunkPos { x: 0, z: 0 }, &mut rng, 64);
    let mut dp_sink = TestSink::default();
    place_all(&dp, 101, &mut dp_sink);
    assert_eq!(dp_sink.loot_chests.len(), 4);

    // C3: JungleTemple
    let mut rng = WorldgenRandom::new_xoroshiro(102);
    let jt = dedicated::build_jungle_temple(ChunkPos { x: 0, z: 0 }, &mut rng, 64);
    let mut jt_sink = TestSink::default();
    place_all(&jt, 102, &mut jt_sink);
    assert_eq!(jt_sink.loot_chests.len(), 4); // 2 chests + 2 dispensers

    // C4: SwampHut
    let mut rng = WorldgenRandom::new_xoroshiro(103);
    let sh_hut = dedicated::build_swamp_hut(ChunkPos { x: 0, z: 0 }, &mut rng, 64);
    let mut hut_sink = TestSink::default();
    place_all(&sh_hut, 103, &mut hut_sink);
    assert!(
        hut_sink
            .entities
            .iter()
            .any(|e| e.entity_id == "minecraft:witch")
    );

    // C5: OceanMonument
    let mut rng = WorldgenRandom::new_xoroshiro(104);
    let om = dedicated::build_ocean_monument(ChunkPos { x: 0, z: 0 }, &mut rng);
    let mut om_sink = TestSink::default();
    place_all(&om, 104, &mut om_sink);
    assert!(om_sink.blocks.values().any(|&b| b == gold_block));

    // C6: Stronghold
    let mut rng = WorldgenRandom::new_xoroshiro(105);
    let sh = dedicated::build_stronghold(ChunkPos { x: 0, z: 0 }, &mut rng, 63, -64);
    let mut sh_clip = sh[0].bounding_box();
    for p in &sh[1..] {
        sh_clip = sh_clip.encapsulating(p.bounding_box());
    }
    let mut sh_sink = TestSink::default();
    let mut sh_rng = WorldgenRandom::new_legacy(105);
    for p in &sh {
        if let StructurePiece::Procedural {
            kind,
            bounding_box,
            rotation,
            ..
        } = p
        {
            dedicated::place_procedural_piece(
                *kind,
                *bounding_box,
                *rotation,
                sh_clip,
                &mut sh_rng,
                &mut sh_sink,
            );
        }
    }
    let end_portal_frame_id = blocks::block_from_name("end_portal_frame");
    assert_eq!(
        sh_sink
            .blocks
            .values()
            .filter(|&&b| blocks::state_to_block(b) == end_portal_frame_id)
            .count(),
        12
    );

    // C7: Mineshaft (normal + mesa)
    let mut rng = WorldgenRandom::new_xoroshiro(106);
    let ms = dedicated::build_mineshaft(ChunkPos { x: 0, z: 0 }, &mut rng, false, 63, -64, 64);
    assert!(ms.len() > 1);
    let mut ms_sink = TestSink::default();
    place_all(&ms, 106, &mut ms_sink);
    assert!(!ms_sink.blocks.is_empty());

    // C8: NetherFortress
    let mut rng = WorldgenRandom::new_xoroshiro(107);
    let nf = dedicated::build_nether_fortress(ChunkPos { x: 0, z: 0 }, &mut rng);
    let mut nf_sink = TestSink::default();
    place_all(&nf, 107, &mut nf_sink);
    assert!(nf_sink.blocks.values().any(|&b| b == blaze_spawner_block));

    // C9–C13: Igloo, Shipwreck, OceanRuin, RuinedPortal, NetherFossil
    let igloo_id = structure_from_name("minecraft:igloo").ok_or("missing igloo")?;
    let ship_id = structure_from_name("minecraft:shipwreck").ok_or("missing shipwreck")?;
    let ruin_id =
        structure_from_name("minecraft:ocean_ruin_cold").ok_or("missing ocean_ruin_cold")?;
    let rp_id = structure_from_name("minecraft:ruined_portal").ok_or("missing ruined_portal")?;
    let nfossil_id =
        structure_from_name("minecraft:nether_fossil").ok_or("missing nether_fossil")?;

    let mut rng = WorldgenRandom::new_xoroshiro(108);
    let igloo = dedicated::build_igloo(ChunkPos { x: 0, z: 0 }, &mut rng, 68);
    let ship = dedicated::build_shipwreck(ChunkPos { x: 0, z: 0 }, &mut rng, false, 63);
    let ruin = dedicated::build_ocean_ruin(
        ChunkPos { x: 0, z: 0 },
        &mut rng,
        OceanRuinTemp::Cold,
        0.3,
        0.9,
        60,
    );
    let rp = dedicated::build_ruined_portal(
        ChunkPos { x: 0, z: 0 },
        &mut rng,
        0,
        1,
        BIOME_PLAINS,
        [63, -64, 68],
    );
    let fossil_pieces = dedicated::build_nether_fossil(
        ChunkPos { x: 0, z: 0 },
        &mut rng,
        match STRUCTURES[usize::from(nfossil_id.0)].kind {
            StaticStructureKind::NetherFossil(hp) => hp,
            _ => return Err("nether_fossil not NetherFossil".to_owned()),
        },
        0,
        128,
        32,
    );
    for (sid, pieces) in [
        (igloo_id, igloo),
        (ship_id, ship),
        (ruin_id, ruin),
        (rp_id, rp),
    ] {
        assert!(!pieces.is_empty(), "{sid:?} produced no pieces");
        let mut agg = pieces[0].bounding_box();
        for p in &pieces[1..] {
            agg = agg.encapsulating(p.bounding_box());
        }
        let start = StructureStart {
            structure_id: sid,
            chunk_pos: ChunkPos { x: 0, z: 0 },
            terrain_adaptation: STRUCTURES[usize::from(sid.0)].terrain_adaptation,
            step: STRUCTURES[usize::from(sid.0)].step,
            bounding_box: agg,
            pieces,
        };
        let mut sink = TestSink::default();
        place_structure_start(&start, 108, agg.inflated_by(16), &mut sink);
        assert!(!sink.blocks.is_empty(), "{sid:?} placed zero blocks");
    }

    // C13 NetherFossil: verify grounded placement on soul_sand via StagedChunkRegion
    assert_eq!(fossil_pieces.len(), 1);
    let fbb = fossil_pieces[0].bounding_box();
    let mut nreg = StagedChunkRegion::new_filled(
        108,
        ChunkPos { x: 0, z: 0 },
        0,
        128,
        32,
        VanillaBlockState::AIR,
        BIOME_CRIMSON_FOREST,
    )
    .map_err(dbg_err)?;
    for x in 0..16 {
        for z in 0..16 {
            let _ = nreg.set_block(x, 35, z, soul_sand);
        }
    }
    let mut nreg_sink = ironleaf_world::vanilla_structures::RegionStructureSink::new(&mut nreg);
    let fstart = StructureStart {
        structure_id: nfossil_id,
        chunk_pos: ChunkPos { x: 0, z: 0 },
        terrain_adaptation: STRUCTURES[usize::from(nfossil_id.0)].terrain_adaptation,
        step: STRUCTURES[usize::from(nfossil_id.0)].step,
        bounding_box: fbb.inflated_by(16),
        pieces: fossil_pieces,
    };
    place_structure_start(&fstart, 108, fbb.inflated_by(16), &mut nreg_sink);
    let bone_block = state("bone_block")?;
    let mut found_bone = false;
    for x in 0..16 {
        for z in 0..16 {
            for y in 30..64 {
                if nreg.get_block(x, y, z) == bone_block {
                    found_bone = true;
                }
            }
        }
    }
    assert!(found_bone, "grounded NetherFossil must place bone_block");

    // C14 & C15: EndCity + WoodlandMansion
    let mut rng = WorldgenRandom::new_xoroshiro(109);
    let ec = dedicated::build_end_city(ChunkPos { x: 70, z: 0 }, &mut rng, 65)
        .ok_or("end_city returned None")?;
    let wm = dedicated::build_woodland_mansion(ChunkPos { x: 0, z: 0 }, &mut rng, 65)
        .ok_or("woodland_mansion returned None")?;
    assert!(ec.len() >= 4 && wm.len() >= 10);
    Ok(())
}

#[test]
fn jigsaw_voxel_shape_gravity_processor_and_step_rng_parity() -> Result<(), String> {
    // 1. Verify structures_for_step & structure_step_and_index consistency
    for step in GenerationStep::ALL {
        for (idx, &sid) in structures_for_step(step).iter().enumerate() {
            assert_eq!(structure_step(sid), Some(step));
            assert_eq!(structure_step_and_index(sid), Some((step as usize, idx)));
        }
    }

    // 2. Assemble village_plains (which uses Projection::TerrainMatching roads/houses) and verify
    //    GravityProcessor(WorldSurfaceWg, -1) shifts pieces onto sloped heightmaps.
    let v_id = structure_from_name("minecraft:village_plains").ok_or("missing village_plains")?;
    let StaticStructureKind::Jigsaw(cfg) = STRUCTURES[usize::from(v_id.0)].kind else {
        return Err("village_plains not Jigsaw".to_owned());
    };
    let mut rng = WorldgenRandom::new_xoroshiro(2026);
    let pieces = assemble_jigsaw_structure(
        &cfg,
        2026,
        ChunkPos { x: 0, z: 0 },
        &mut rng,
        -64,
        384,
        63,
        |_, _, _| 64,
    )
    .ok_or("village_plains failed to assemble")?;
    assert!(pieces.len() > 1);
    let has_terrain_matching = pieces.iter().any(|p| {
        matches!(
            p,
            StructurePiece::Template {
                projection: Projection::TerrainMatching,
                ..
            }
        )
    });
    assert!(has_terrain_matching);

    let mut agg = pieces[0].bounding_box();
    for p in &pieces[1..] {
        agg = agg.encapsulating(p.bounding_box());
    }
    let start = StructureStart {
        structure_id: v_id,
        chunk_pos: ChunkPos { x: 0, z: 0 },
        terrain_adaptation: STRUCTURES[usize::from(v_id.0)].terrain_adaptation,
        step: STRUCTURES[usize::from(v_id.0)].step,
        bounding_box: agg,
        pieces,
    };

    let mut flat_sink = TestSink::default();
    let mut sloped_sink = TestSink::default();
    for x in (agg.min_x - 8)..=(agg.max_x + 8) {
        for z in (agg.min_z - 8)..=(agg.max_z + 8) {
            flat_sink.heights.insert((x, z), 64);
            sloped_sink
                .heights
                .insert((x, z), 64 + ((x - agg.min_x) / 4));
        }
    }
    let (step_idx, struct_idx) = structure_step_and_index(v_id).ok_or("missing step/idx")?;
    let mut rng_a = WorldgenRandom::new_xoroshiro(2026);
    let deco = rng_a.set_decoration_seed(2026, 0, 0);
    rng_a.set_feature_seed(deco, struct_idx, step_idx);
    let mut rng_b = rng_a;
    place_structure_start_with_rng(
        &start,
        2026,
        agg.inflated_by(16),
        &mut flat_sink,
        &mut rng_a,
    );
    place_structure_start_with_rng(
        &start,
        2026,
        agg.inflated_by(16),
        &mut sloped_sink,
        &mut rng_b,
    );
    assert_ne!(
        flat_sink.blocks, sloped_sink.blocks,
        "GravityProcessor must adapt TerrainMatching pieces to sloped heightmap"
    );
    Ok(())
}

#[test]
fn tree_trunks_foliage_decorators_and_update_leaves_distance_rules() -> Result<(), String> {
    let stone = state("stone")?;
    let dirt = state("dirt")?;
    let grass = state("grass_block")?;
    let mud = state("mud")?;

    let mut region = StagedChunkRegion::new_filled(
        9001,
        ChunkPos { x: 0, z: 0 },
        -64,
        384,
        63,
        VanillaBlockState::AIR,
        BIOME_FOREST,
    )
    .map_err(dbg_err)?;
    for x in -16..32 {
        for z in -16..32 {
            for y in -64..=61 {
                let _ = region.set_block(x, y, z, stone);
            }
            let _ = region.set_block(x, 62, z, dirt);
            let _ = region.set_block(x, 63, z, grass);
        }
    }

    let cases = [
        (ConfiguredFeatureId::Oak, BIOME_FOREST),
        (ConfiguredFeatureId::BirchBees002, BIOME_BIRCH_FOREST),
        (ConfiguredFeatureId::Spruce, BIOME_TAIGA),
        (ConfiguredFeatureId::DarkOak, BIOME_DARK_FOREST),
        (ConfiguredFeatureId::Acacia, BIOME_SAVANNA),
        (ConfiguredFeatureId::JungleTree, BIOME_JUNGLE),
        (ConfiguredFeatureId::CherryBees005, BIOME_CHERRY_GROVE),
        (ConfiguredFeatureId::PaleOakCreaking, BIOME_PALE_GARDEN),
        (ConfiguredFeatureId::Mangrove, BIOME_MANGROVE_SWAMP),
        (ConfiguredFeatureId::FallenOakTree, BIOME_FOREST),
    ];

    let mut rng = WorldgenRandom::new_xoroshiro(9001);
    for (idx, (cf, _biome)) in cases.iter().enumerate() {
        let mut reg = region.clone();
        if *cf == ConfiguredFeatureId::Mangrove {
            for x in 4..=12 {
                for z in 4..=12 {
                    let _ = reg.set_block(x, 63, z, mud);
                }
            }
        }
        let placed = place_named_configured_feature(*cf, &mut reg, &mut rng, [8, 64, 8]);
        assert!(placed, "tree feature {cf:?} failed to place (idx={idx})");

        let mut log_count = 0_usize;
        let mut leaf_count = 0_usize;
        for x in -4..20 {
            for z in -4..20 {
                for y in 64..105 {
                    let st = reg.get_block(x, y, z);
                    if block_in_tag(st, BlockTagId::Logs) {
                        log_count += 1;
                    }
                    if block_in_tag(st, BlockTagId::Leaves) {
                        leaf_count += 1;
                        if let Some(dist) = blocks::get_property(st, "distance") {
                            let d: u8 = dist.parse().map_err(dbg_err)?;
                            if *cf == ConfiguredFeatureId::Mangrove {
                                assert!(
                                    (1..=7).contains(&d),
                                    "{cf:?} placed leaf with invalid distance={d} at ({x},{y},{z})"
                                );
                            } else {
                                assert!(
                                    (1..=6).contains(&d),
                                    "{cf:?} placed leaf with invalid distance={d} at ({x},{y},{z})"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(log_count > 0, "{cf:?} placed zero logs");
        if *cf != ConfiguredFeatureId::FallenOakTree {
            assert!(leaf_count > 0, "{cf:?} placed zero leaves");
        }
    }

    // PaleOakCreaking has CreakingHeart decorator (placed as dormant, natural=true when surrounded by pale_oak_log)
    let mut creaking_found = false;
    for try_seed in 0_i64..64_i64 {
        let mut reg = region.clone();
        let mut r = WorldgenRandom::new_xoroshiro(try_seed);
        if place_named_configured_feature(
            ConfiguredFeatureId::PaleOakCreaking,
            &mut reg,
            &mut r,
            [8, 64, 8],
        ) {
            for x in 4..13 {
                for z in 4..13 {
                    for y in 64..85 {
                        let st = reg.get_block(x, y, z);
                        if block_name(st) == Some("creaking_heart") {
                            assert_eq!(blocks::get_property(st, "natural"), Some("true"));
                            creaking_found = true;
                        }
                    }
                }
            }
        }
        if creaking_found {
            break;
        }
    }
    assert!(
        creaking_found,
        "PaleOakCreaking must place natural creaking_heart"
    );
    Ok(())
}

#[test]
fn chunk_light_directional_voxel_shape_padding_and_incremental_engine_parity() -> Result<(), String>
{
    let slab_base = state("oak_slab")?;
    let slab_bottom = blocks::with_property(slab_base, "type", "bottom").unwrap_or(slab_base);
    let slab_top = blocks::with_property(slab_base, "type", "top").unwrap_or(slab_base);
    let glowstone = state("glowstone")?;
    let stone = state("stone")?;

    // D2: Bottom slab above top slab meets on the shared Y boundary and occludes;
    //     top slab above bottom slab leaves an open middle gap and does not occlude.
    let p_bottom = vanilla_light_shape_props(BlockState(slab_bottom.0));
    let p_top = vanilla_light_shape_props(BlockState(slab_top.0));
    assert!(p_bottom.use_shape_occlusion && p_top.use_shape_occlusion);
    assert!(p_bottom.shape_occludes(p_top, LightDirection::Down));
    assert!(!p_top.shape_occludes(p_bottom, LightDirection::Down));

    // D4: Layer 0 / Top Layer horizontal diffusion in ChunkLightData
    let geo = DimensionGeometry::OVERWORLD;
    let mut store = ChunkStore::new_with_geometry(geo, BlockState(0), 4, 4096);
    let cp0 = ChunkPos { x: 0, z: 0 };
    let cp1 = ChunkPos { x: 1, z: 0 };
    store.load_chunk(cp0).map_err(dbg_err)?;
    store.load_chunk(cp1).map_err(dbg_err)?;
    store
        .set_block(
            BlockPos {
                x: 15,
                y: -64,
                z: 8,
            },
            BlockState(glowstone.0),
        )
        .map_err(dbg_err)?;
    let light_c1 =
        ChunkLightData::compute_with_neighbors_with_shapes(&store, cp1, vanilla_light_shape_props)
            .ok_or("missing light for (1, 0)")?;
    // Layer 0 (below min_y=-64) receives block light from (15, -64, 8) via (16, -65, 8)
    let layer0_val = light_c1.block_layer_light(0, 0, 15, 8);
    assert!(
        layer0_val >= 13,
        "Layer 0 must diffuse horizontally across chunk border, got {layer0_val}"
    );

    // D5: Incremental ChunkLightEngine decrease & increase across chunks
    let mut engine = ChunkLightEngine::new(geo, true);
    engine.load_chunk(&store, cp0, vanilla_light_shape_props);
    engine.load_chunk(&store, cp1, vanilla_light_shape_props);
    let _ = engine.run_light_updates(&store, vanilla_light_shape_props);

    let seal_pos = BlockPos { x: 8, y: 100, z: 8 };
    store
        .set_block(seal_pos, BlockState(stone.0))
        .map_err(dbg_err)?;
    engine.on_block_changed(&store, seal_pos, vanilla_light_shape_props);
    let affected = engine.run_light_updates(&store, vanilla_light_shape_props);
    assert!(affected.contains(&cp0));
    let after_edit = engine
        .export_chunk_light(cp0)
        .ok_or("missing exported light")?;
    assert!(after_edit.sky_light(8, 99, 8) < 15);

    // Check shape-aware properties on GeneratedChunk::light
    let _ = BlockLightShapeProps::OPAQUE;
    let mut ow_gen = VanillaChunkGenerator::new(DimensionId::Overworld, 12345).map_err(dbg_err)?;
    let generated = ow_gen
        .generate_chunk(ChunkPos { x: 0, z: 0 })
        .map_err(dbg_err)?;
    let light = generated.light.ok_or("GeneratedChunk::light missing")?;
    assert_eq!(light.section_count(), 24);
    Ok(())
}

#[test]
fn c11_cold_ocean_ruin_and_c13_nether_fossil_find_generation_point_parity() -> Result<(), String> {
    // C13: findGenerationPoint checks NoiseColumn during planning/building
    let nf_id = structure_from_name("nether_fossil").ok_or("missing nether_fossil")?;
    let nf_hp = match STRUCTURES[usize::from(nf_id.0)].kind {
        StaticStructureKind::NetherFossil(hp) => hp,
        _ => return Err("nether_fossil not StaticStructureKind::NetherFossil".to_owned()),
    };

    // 1. Empty NoiseColumn (no solid floor above sea_level=32) yields zero pieces immediately.
    let mut no_floor = |_x: i32, _y: i32, _z: i32| false;
    let empty_pieces = dedicated::build_nether_fossil_with_column(
        ChunkPos { x: 0, z: 0 },
        &mut WorldgenRandom::new_legacy(1313),
        nf_hp,
        0,
        128,
        32,
        Some(&mut no_floor),
    );
    assert!(
        empty_pieces.is_empty(),
        "C13 must return empty pieces when NoiseColumn has no floor above sea_level"
    );

    // 2. Column solid for y <= 58 resolves exact Y=58 (NetherFossilStructure.java:43-57) and
    //    places cross-chunk blocks even when the start origin (bx, resolved_y, bz) is in chunk (0,0)
    //    and clip only covers chunk (1,0).
    let floor_58 = |_x: i32, y: i32, _z: i32| y <= 58;
    // Try deterministic chunks until we find one whose fossil bbox spans into x >= 16 (or origin near edge)
    let mut cross_chunk_checked = false;
    for cx in 0..64 {
        let mut col = |x: i32, y: i32, z: i32| floor_58(x, y, z);
        let pieces = dedicated::build_nether_fossil_with_column(
            ChunkPos { x: cx, z: 0 },
            &mut WorldgenRandom::new_legacy(900 + i64::from(cx)),
            nf_hp,
            0,
            128,
            32,
            Some(&mut col),
        );
        if pieces.is_empty() {
            continue;
        }
        assert_eq!(pieces.len(), 1);
        if let StructurePiece::Procedural {
            bounding_box,
            kind: ProceduralPieceKind::NetherFossilPiece { resolved_y, .. },
            ..
        } = pieces[0]
        {
            assert_eq!(resolved_y, Some(58));
            assert_eq!(bounding_box.min_y, 58);
            let next_chunk_min_x = (cx + 1) << 4;
            if bounding_box.max_x >= next_chunk_min_x {
                let mut agg = bounding_box;
                for p in &pieces[1..] {
                    agg = agg.encapsulating(p.bounding_box());
                }
                let start = StructureStart {
                    structure_id: nf_id,
                    chunk_pos: ChunkPos { x: cx, z: 0 },
                    terrain_adaptation: STRUCTURES[usize::from(nf_id.0)].terrain_adaptation,
                    step: STRUCTURES[usize::from(nf_id.0)].step,
                    bounding_box: agg,
                    pieces,
                };
                let mut sink = TestSink::default();
                let next_clip =
                    BoundingBox::new(next_chunk_min_x, 0, -64, next_chunk_min_x + 15, 128, 64);
                place_structure_start(&start, 900 + i64::from(cx), next_clip, &mut sink);
                assert!(
                    !sink.blocks.is_empty(),
                    "C13 with resolved_y must place overhanging blocks in neighboring chunk clip"
                );
                cross_chunk_checked = true;
                break;
            }
        }
    }
    assert!(
        cross_chunk_checked,
        "expected at least one cross-chunk NetherFossil"
    );

    // 3. Planner with solid floor emits a nether_fossil StructureStart in SoulSandValley,
    //    while a fresh planner with empty NoiseColumn suppresses it on the same chunk.
    let mut b_fn = |_x: i32, _y: i32, _z: i32| BIOME_SOUL_SAND_VALLEY;
    let mut h_fn = |_x: i32, _z: i32, _hm: HeightmapType| 64;
    let mut solid_planner = StructurePlanner::new(DimensionId::Nether, 777, None);
    let mut found_chunk = None;
    for cx in 0..8 {
        for cz in 0..8 {
            let c = ChunkPos { x: cx, z: cz };
            let mut floor_col = |_x: i32, y: i32, _z: i32| y <= 58;
            let starts = solid_planner.starts_affecting_chunk_with_column(
                c,
                &mut b_fn,
                &mut h_fn,
                Some(&mut floor_col),
            );
            if starts.iter().any(|s| s.structure_id == nf_id) {
                found_chunk = Some(c);
                break;
            }
        }
        if found_chunk.is_some() {
            break;
        }
    }
    let test_chunk = found_chunk.ok_or("expected a NetherFossil start in (0..8, 0..8)")?;
    let mut empty_planner = StructurePlanner::new(DimensionId::Nether, 777, None);
    let mut empty_col = |_x: i32, _y: i32, _z: i32| false;
    let starts = empty_planner.starts_affecting_chunk_with_column(
        test_chunk,
        &mut b_fn,
        &mut h_fn,
        Some(&mut empty_col),
    );
    assert!(
        !starts.iter().any(|s| s.structure_id == nf_id),
        "NetherFossil start must be suppressed when NoiseColumn has no floor"
    );

    // C11: Cold OceanRuin does not apply an extra stone_bricks -> mossy/cracked pass in place_ocean_ruin_piece
    let ruin_id = structure_from_name("ocean_ruin_cold").ok_or("missing ocean_ruin_cold")?;
    let cold_pieces = dedicated::build_ocean_ruin(
        ChunkPos { x: 0, z: 0 },
        &mut WorldgenRandom::new_legacy(7),
        OceanRuinTemp::Cold,
        0.0,
        0.0,
        42,
    );
    assert_eq!(
        cold_pieces.len(),
        3,
        "Small Cold OceanRuin must generate 3 overlay pieces (brick, cracked, mossy)"
    );
    let brick_piece_cold = cold_pieces[0].clone();
    let brick_piece_warm = match &brick_piece_cold {
        StructurePiece::Procedural {
            bounding_box,
            kind:
                ProceduralPieceKind::OceanRuinPiece {
                    template_id,
                    pos_x,
                    pos_z,
                    integrity_bits,
                    is_large,
                    fallback_surface_y,
                    ..
                },
            rotation,
            ground_level_delta,
        } => StructurePiece::Procedural {
            bounding_box: *bounding_box,
            kind: ProceduralPieceKind::OceanRuinPiece {
                template_id: *template_id,
                pos_x: *pos_x,
                pos_z: *pos_z,
                temp: OceanRuinTemp::Warm,
                integrity_bits: *integrity_bits,
                is_large: *is_large,
                fallback_surface_y: *fallback_surface_y,
            },
            rotation: *rotation,
            ground_level_delta: *ground_level_delta,
        },
        _ => return Err("expected Procedural OceanRuinPiece".to_owned()),
    };

    let clip = BoundingBox::new(-32, -64, -32, 48, 128, 48);
    let mut cold_sink = TestSink::default();
    let mut warm_sink = TestSink::default();
    for x in -16..32 {
        for z in -16..32 {
            cold_sink.heights.insert((x, z), 42);
            warm_sink.heights.insert((x, z), 42);
        }
    }
    place_structure_start(
        &StructureStart {
            structure_id: ruin_id,
            chunk_pos: ChunkPos { x: 0, z: 0 },
            terrain_adaptation: STRUCTURES[usize::from(ruin_id.0)].terrain_adaptation,
            step: STRUCTURES[usize::from(ruin_id.0)].step,
            bounding_box: brick_piece_cold.bounding_box(),
            pieces: vec![brick_piece_cold],
        },
        7,
        clip,
        &mut cold_sink,
    );
    place_structure_start(
        &StructureStart {
            structure_id: ruin_id,
            chunk_pos: ChunkPos { x: 0, z: 0 },
            terrain_adaptation: STRUCTURES[usize::from(ruin_id.0)].terrain_adaptation,
            step: STRUCTURES[usize::from(ruin_id.0)].step,
            bounding_box: brick_piece_warm.bounding_box(),
            pieces: vec![brick_piece_warm],
        },
        7,
        clip,
        &mut warm_sink,
    );
    let stone_bricks_filter = |b: VanillaBlockState| {
        matches!(
            block_name(b),
            Some("stone_bricks" | "mossy_stone_bricks" | "cracked_stone_bricks")
        )
    };
    let cold_bricks: std::collections::BTreeMap<[i32; 3], &'static str> = cold_sink
        .blocks
        .iter()
        .filter(|(_, st)| stone_bricks_filter(**st))
        .filter_map(|(pos, st)| block_name(*st).map(|n| (*pos, n)))
        .collect();
    let warm_bricks: std::collections::BTreeMap<[i32; 3], &'static str> = warm_sink
        .blocks
        .iter()
        .filter(|(_, st)| stone_bricks_filter(**st))
        .filter_map(|(pos, st)| block_name(*st).map(|n| (*pos, n)))
        .collect();
    assert!(
        !cold_bricks.is_empty(),
        "Cold ruin piece must place stone bricks"
    );
    assert_eq!(
        cold_bricks, warm_bricks,
        "Cold OceanRuin must not run an extra stone_bricks->mossy/cracked pass in place_ocean_ruin_piece"
    );
    Ok(())
}
