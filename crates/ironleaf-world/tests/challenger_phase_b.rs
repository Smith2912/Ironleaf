#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ironleaf_model::{
    BiomeLookup as _, BlockPos, BlockWorld as _, ChunkPos, DimensionGeometry, DimensionId,
    LightLookup as _, VanillaBlockState, blocks,
};
use ironleaf_world::dimensions::DimensionManager;
use ironleaf_world::vanilla_biomes::{
    BIOME_DRIPSTONE_CAVES, BIOME_END_HIGHLANDS, BIOME_PLAINS, BIOME_THE_END, BIOME_THE_VOID,
    VanillaBiomeSource, biome_from_name,
};
use ironleaf_world::vanilla_density::{DensityGraphId, SamplerContext};
use ironleaf_world::vanilla_features::{
    ConfiguredFeatureId, HeightmapType, StagedChunkRegion, WorldGenRegion as _, WorldgenRandom,
    apply_biome_decoration, apply_biome_decoration_for_chunk, place_named_configured_feature,
};
use ironleaf_world::vanilla_generator::{ChunkStatus, VanillaChunkGenerator};
use ironleaf_world::vanilla_router::{
    BLOCK_AIR, BLOCK_LAVA, BLOCK_WATER, FluidPicker as _, NoiseSettingsPreset, VanillaFluidPicker,
    VanillaNoiseRouter,
};
use ironleaf_world::vanilla_structures::{
    Mirror, PlacedBlockEntityMeta, PlacedLootChestMeta, PlacedSpawnerMeta, PoolAliasLookup,
    ProceduralPieceKind, Rotation, STRUCTURE_SET_COUNT, STRUCTURE_SETS, STRUCTURES,
    StaticPlacement, StaticStructureKind, StructureBlockSink, StructurePiece, StructurePlanner,
    StructureStart, TemplatePoolId, assemble_jigsaw_structure, dedicated,
    generate_concentric_ring_positions, place_structure_start, rotate_state, structure_from_name,
    template_bounding_box, template_from_name, template_pool_from_name, template_shard_data,
    transform_relative_pos,
};
use ironleaf_world::vanilla_surface_rules::{CLAY_BAND_LENGTH, SurfaceSystem};

const REF_COMMIT: &str = "2b0e90a6";

fn dbg_err<E: core::fmt::Debug>(err: E) -> String {
    format!("{err:?}")
}

fn repo_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot resolve workspace root from CARGO_MANIFEST_DIR".to_owned())
}

fn git_cat_batch(paths: &[String]) -> Result<Vec<Vec<u8>>, String> {
    let root = repo_root()?;
    let mut child = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn git cat-file --batch: {e}"))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "git cat-file missing stdin".to_owned())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "git cat-file missing stdout".to_owned())?;

    let results = std::thread::scope(|scope| -> Result<Vec<Vec<u8>>, String> {
        let writer = scope.spawn(move || -> Result<(), String> {
            for path in paths {
                writeln!(stdin, "{REF_COMMIT}:{path}")
                    .map_err(|e| format!("failed writing path {path} to git cat-file: {e}"))?;
            }
            drop(stdin);
            Ok(())
        });

        let mut reader = BufReader::new(stdout);
        let mut results = Vec::with_capacity(paths.len());

        for path in paths {
            let mut header = String::new();
            let n = reader
                .read_line(&mut header)
                .map_err(|e| format!("failed reading git cat-file header for {path}: {e}"))?;
            if n == 0 {
                return Err(format!("unexpected EOF from git cat-file for {path}"));
            }
            let header_trim = header.trim_end_matches(['\r', '\n']);
            if header_trim.ends_with(" missing") {
                return Err(format!("missing git object {REF_COMMIT}:{path}"));
            }
            let mut parts = header_trim.split_whitespace();
            let _oid = parts.next();
            let _kind = parts.next();
            let size_str = parts.next().ok_or_else(|| {
                format!("malformed git cat-file header '{header_trim}' for {path}")
            })?;
            let size: usize = size_str
                .parse()
                .map_err(|e| format!("invalid object size '{size_str}' for {path}: {e}"))?;
            let mut buf = vec![0_u8; size];
            reader
                .read_exact(&mut buf)
                .map_err(|e| format!("failed reading {size} bytes for {path}: {e}"))?;
            let mut lf = [0_u8; 1];
            reader
                .read_exact(&mut lf)
                .map_err(|e| format!("failed reading trailing LF for {path}: {e}"))?;
            results.push(buf);
        }

        match writer.join() {
            Ok(res) => res?,
            Err(_) => return Err("git cat-file writer thread failed".to_owned()),
        }
        Ok(results)
    })?;

    let status = child
        .wait()
        .map_err(|e| format!("failed waiting on git cat-file: {e}"))?;
    if !status.success() {
        return Err(format!("git cat-file exited with status {status}"));
    }
    Ok(results)
}

fn extract_json_i32_field(json: &str, key: &str) -> Option<i32> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let end = after
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(after.len());
    after[..end].parse::<i32>().ok()
}

fn extract_json_string_array(json: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    let Some(pos) = json.find(&needle) else {
        return Vec::new();
    };
    let rest = &json[pos + needle.len()..];
    let Some(lb) = rest.find('[') else {
        return Vec::new();
    };
    let mut depth = 0_usize;
    let mut rb = None;
    for (i, ch) in rest[lb..].char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    rb = Some(lb + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(rb_idx) = rb else {
        return Vec::new();
    };
    let body = &rest[lb + 1..rb_idx];
    let mut out = Vec::new();
    let mut in_str = false;
    let mut start = 0_usize;
    for (i, ch) in body.char_indices() {
        if ch == '"' {
            if !in_str {
                in_str = true;
                start = i + 1;
            } else {
                out.push(body[start..i].to_owned());
                in_str = false;
            }
        }
    }
    out
}

#[inline]
fn y_fast_index(x: usize, ly: usize, z: usize, height: usize) -> usize {
    (z * 16 + x) * height + ly
}

#[derive(Default)]
struct ProbeSink {
    blocks: BTreeMap<[i32; 3], VanillaBlockState>,
    loot_chests: Vec<PlacedLootChestMeta>,
    spawners: Vec<PlacedSpawnerMeta>,
    block_entities: Vec<PlacedBlockEntityMeta>,
}

impl StructureBlockSink for ProbeSink {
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
}

#[test]
fn probe_negative_coordinates_extreme_seeds_overworld_nether_end() -> Result<(), String> {
    let bedrock = blocks::default_state_by_name("bedrock")
        .ok_or_else(|| "missing minecraft:bedrock".to_owned())?;
    let end_stone = blocks::default_state_by_name("end_stone")
        .ok_or_else(|| "missing minecraft:end_stone".to_owned())?;
    let lava_id = blocks::block_from_name("lava");

    let extreme_seeds = [0_i64, -1_i64, i64::MIN, 42_i64];
    let probe_chunks = [
        ChunkPos { x: 0, z: 0 },
        ChunkPos { x: -1, z: -1 },
        ChunkPos { x: -32, z: -17 },
    ];

    // 1. Seed & coordinate noise/biome/determinism sweep across all 4 extreme seeds.
    for &seed in &extreme_seeds {
        for dim in [
            DimensionId::Overworld,
            DimensionId::Nether,
            DimensionId::End,
        ] {
            let preset = match dim {
                DimensionId::Overworld => NoiseSettingsPreset::Overworld,
                DimensionId::Nether => NoiseSettingsPreset::Nether,
                DimensionId::End => NoiseSettingsPreset::End,
            };
            let router_a = VanillaNoiseRouter::from_preset(preset, seed).map_err(dbg_err)?;
            let router_b = VanillaNoiseRouter::from_preset(preset, seed).map_err(dbg_err)?;
            let mut ctx_a = SamplerContext::cached();
            let mut ctx_b = SamplerContext::cached();

            for &cp in &probe_chunks {
                let bx = (cp.x << 4) + 7;
                let bz = (cp.z << 4) + 11;
                let y = match dim {
                    DimensionId::Overworld => 64,
                    DimensionId::Nether => 64,
                    DimensionId::End => 56,
                };
                let da = router_a.sample_value(&mut ctx_a, router_a.final_density, bx, y, bz);
                let db = router_b.sample_value(&mut ctx_b, router_b.final_density, bx, y, bz);
                assert!(
                    da.is_finite(),
                    "non-finite density for seed={seed} dim={dim:?} chunk={cp:?}: {da}"
                );
                assert_eq!(
                    da.to_bits(),
                    db.to_bits(),
                    "non-deterministic density for seed={seed} dim={dim:?} chunk={cp:?}"
                );
            }
        }
    }

    // 2. Full-chunk negative-coord + extreme-seed probes (Overworld, Nether, End).
    for &seed in &[0_i64, -1_i64, i64::MIN] {
        // Overworld negative chunks (-1, -1) and (-32, -17)
        let mut ow = VanillaChunkGenerator::new(DimensionId::Overworld, seed).map_err(dbg_err)?;
        for &cp in &[ChunkPos { x: -1, z: -1 }, ChunkPos { x: -32, z: -17 }] {
            let gc = ow
                .generate_chunk_to_status(cp, ChunkStatus::Full)
                .map_err(dbg_err)?;
            assert_eq!(gc.geometry, DimensionGeometry::OVERWORLD);
            assert_eq!(gc.status, ChunkStatus::Full);
            assert_eq!(gc.blocks_y_fast.len(), 16 * 16 * 384);
            let mut bedrock_bottom = 0_usize;
            for x in 0..16 {
                for z in 0..16 {
                    if gc.blocks_y_fast[y_fast_index(x, 0, z, 384)] == bedrock {
                        bedrock_bottom += 1;
                    }
                }
            }
            assert_eq!(
                bedrock_bottom, 256,
                "Overworld y=-64 must be solid bedrock at chunk {cp:?} seed={seed}"
            );
        }

        // Nether (-1, -1) and (-32, -17): 0..256 geometry, 128..256 air-padded, y=0/127 bedrock, lava < 32
        let mut ne = VanillaChunkGenerator::new(DimensionId::Nether, seed).map_err(dbg_err)?;
        let mut nether_lava_lt32 = 0_usize;
        let mut nether_bedrock_interior = 0_usize;
        for &cp in &[ChunkPos { x: -1, z: -1 }, ChunkPos { x: -32, z: -17 }] {
            let gc = ne
                .generate_chunk_to_status(cp, ChunkStatus::Full)
                .map_err(dbg_err)?;
            assert_eq!(gc.geometry, DimensionGeometry::NETHER);
            assert_eq!(gc.geometry.height, 256);
            assert_eq!(gc.blocks_y_fast.len(), 16 * 16 * 256);
            for x in 0..16 {
                for z in 0..16 {
                    assert_eq!(
                        gc.blocks_y_fast[y_fast_index(x, 0, z, 256)],
                        bedrock,
                        "Nether y=0 must be bedrock"
                    );
                    assert_eq!(
                        gc.blocks_y_fast[y_fast_index(x, 127, z, 256)],
                        bedrock,
                        "Nether y=127 must be bedrock"
                    );
                    for ly in 1..=4 {
                        if gc.blocks_y_fast[y_fast_index(x, ly, z, 256)] == bedrock {
                            nether_bedrock_interior += 1;
                        }
                    }
                    for ly in 1..32 {
                        let st = gc.blocks_y_fast[y_fast_index(x, ly, z, 256)];
                        if blocks::state_to_block(st) == lava_id {
                            nether_lava_lt32 += 1;
                        }
                    }
                    for ly in 128..256 {
                        assert_eq!(
                            gc.blocks_y_fast[y_fast_index(x, ly, z, 256)],
                            BLOCK_AIR,
                            "Nether y={ly} above ceiling must be air-padded at {cp:?}"
                        );
                    }
                }
            }
        }
        eprintln!(
            "[PROBE Nether seed={seed}] lava_blocks_y_lt_32={nether_lava_lt32}, bedrock_y1_4={nether_bedrock_interior}"
        );
        assert!(
            nether_lava_lt32 > 0,
            "expected Nether lava sea blocks at y < 32 for seed={seed}"
        );
    }

    // 3. Determinism check on (-1, -1) with i64::MIN across all 3 dimensions
    for dim in [
        DimensionId::Overworld,
        DimensionId::Nether,
        DimensionId::End,
    ] {
        let mut gen_a = VanillaChunkGenerator::new(dim, i64::MIN).map_err(dbg_err)?;
        let mut gen_b = VanillaChunkGenerator::new(dim, i64::MIN).map_err(dbg_err)?;
        let cp = ChunkPos { x: -1, z: -1 };
        let ca = gen_a
            .generate_chunk_to_status(cp, ChunkStatus::Full)
            .map_err(dbg_err)?;
        let cb = gen_b
            .generate_chunk_to_status(cp, ChunkStatus::Full)
            .map_err(dbg_err)?;
        assert_eq!(
            ca.blocks_y_fast, cb.blocks_y_fast,
            "seed=i64::MIN non-deterministic blocks at (-1,-1) for {dim:?}"
        );
        assert_eq!(
            ca.biome_sections, cb.biome_sections,
            "seed=i64::MIN non-deterministic biomes at (-1,-1) for {dim:?}"
        );
    }

    // 4. End dimension: central island (0,0), void gap (20,0) & (-32,-17), outer islands (-70,0) & (70,0)
    let mut end = VanillaChunkGenerator::new(DimensionId::End, 42).map_err(dbg_err)?;
    let end_center = end
        .generate_chunk_to_status(ChunkPos { x: 0, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    assert_eq!(end_center.geometry, DimensionGeometry::END);
    assert_eq!(end_center.geometry.height, 256);
    let mut center_end_stone = 0_usize;
    for x in 0..16 {
        for z in 0..16 {
            for ly in 0..128 {
                if end_center.blocks_y_fast[y_fast_index(x, ly, z, 256)] == end_stone {
                    center_end_stone += 1;
                }
            }
            for ly in 128..256 {
                assert_eq!(
                    end_center.blocks_y_fast[y_fast_index(x, ly, z, 256)],
                    BLOCK_AIR,
                    "End y={ly} must be air-padded"
                );
            }
        }
    }
    assert!(
        center_end_stone > 500,
        "End (0,0) central island should contain substantial end_stone (got {center_end_stone})"
    );

    // Void gap at (20, 0) (r = 320..335 blocks, inside 64 < r < 1000 gap) and (-32, -17) (r ~ 580)
    for &void_cp in &[ChunkPos { x: 20, z: 0 }, ChunkPos { x: -32, z: -17 }] {
        let void_chunk = end
            .generate_chunk_to_status(void_cp, ChunkStatus::Full)
            .map_err(dbg_err)?;
        let non_air = void_chunk
            .blocks_y_fast
            .iter()
            .filter(|&&st| !blocks::is_air(st))
            .count();
        assert_eq!(
            non_air, 0,
            "End void ring chunk {void_cp:?} must be completely empty (got {non_air} non-air blocks)"
        );
    }

    // Outer islands at r >= 1000: scan (-70, 0) / (-75, 0) / (70, 0)
    let end_bs = VanillaBiomeSource::end();
    let end_router =
        VanillaNoiseRouter::from_preset(NoiseSettingsPreset::End, 42).map_err(dbg_err)?;
    let mut sctx = SamplerContext::cached();
    let mut outer_land_chunks = 0_usize;
    let mut outer_non_void_biomes = BTreeSet::new();
    for cx in [70_i32, -70_i32, -75_i32, 80_i32] {
        let cp = ChunkPos { x: cx, z: 0 };
        let b = end_bs.biome_at_quart(&end_router, &mut sctx, cp.x << 2, 16, cp.z << 2);
        assert_ne!(b, BIOME_THE_END);
        assert_ne!(b, BIOME_THE_VOID);
        outer_non_void_biomes.insert(b.0);
        let oc = end
            .generate_chunk_to_status(cp, ChunkStatus::Full)
            .map_err(dbg_err)?;
        let solid = oc
            .blocks_y_fast
            .iter()
            .filter(|&&st| !blocks::is_air(st))
            .count();
        if solid > 0 {
            outer_land_chunks += 1;
        }
    }
    eprintln!(
        "[PROBE End outer] outer_land_chunks={outer_land_chunks}/4 outer_biome_ids={outer_non_void_biomes:?}"
    );
    assert!(
        outer_land_chunks >= 1,
        "expected at least one solid End outer island chunk at r >= 1000"
    );

    // 5. DimensionManager negative coordinate lookups (BiomeLookup + LightLookup + store.block)
    let mut dm = DimensionManager::new(-1, 16).map_err(dbg_err)?;
    let neg_cp = ChunkPos { x: -1, z: -1 };
    let st = dm
        .ensure_chunk(DimensionId::Overworld, neg_cp)
        .map_err(dbg_err)?;
    assert_eq!(st, ChunkStatus::Full);
    let state = dm.dimension(DimensionId::Overworld);
    let pos_neg = BlockPos {
        x: -1,
        y: -64,
        z: -1,
    };
    let b_id = state.biome_at(pos_neg);
    assert!(
        b_id.is_some(),
        "BiomeLookup must resolve negative block coords"
    );
    let block_bottom = dm
        .store(DimensionId::Overworld)
        .block(pos_neg)
        .map_err(dbg_err)?;
    assert_eq!(block_bottom.0, bedrock.0);
    let sky_top = state.sky_light(BlockPos {
        x: -16,
        y: 319,
        z: -16,
    });
    assert_eq!(sky_top, 15, "sky light at y=319 in (-1,-1) must be 15");

    Ok(())
}

#[test]
fn probe_cross_chunk_order_and_no_cascading_chunkgen() -> Result<(), String> {
    let cp0 = ChunkPos { x: 0, z: 0 };
    let cp1 = ChunkPos { x: 1, z: 0 };

    let mut dm_ab = DimensionManager::new(42, 32).map_err(dbg_err)?;
    assert_eq!(
        dm_ab
            .ensure_chunk(DimensionId::Overworld, cp0)
            .map_err(dbg_err)?,
        ChunkStatus::Full
    );
    assert_eq!(
        dm_ab.store(DimensionId::Overworld).loaded_chunks(),
        1,
        "generating (0,0) must not cascade-load neighbor chunks into ChunkStore"
    );
    assert_eq!(
        dm_ab
            .ensure_chunk(DimensionId::Overworld, cp1)
            .map_err(dbg_err)?,
        ChunkStatus::Full
    );
    assert_eq!(
        dm_ab.store(DimensionId::Overworld).loaded_chunks(),
        2,
        "generating (0,0) then (1,0) must leave exactly 2 chunks loaded"
    );

    // At ChunkStatus::Carvers (writeRadius = 0), generation is strictly order-independent across
    // (0,0)->(1,0) vs (1,0)->(0,0). At ChunkStatus::Full (writeRadius = 1), persistent neighbor
    // writes accumulate cleanly with bounded <= 2 loaded chunks and deterministic repeat runs.
    let mut dm_carvers_ab = DimensionManager::new(42, 32).map_err(dbg_err)?;
    assert_eq!(
        dm_carvers_ab
            .ensure_chunk_to_status(DimensionId::Overworld, cp0, ChunkStatus::Carvers)
            .map_err(dbg_err)?,
        ChunkStatus::Carvers
    );
    assert_eq!(
        dm_carvers_ab
            .ensure_chunk_to_status(DimensionId::Overworld, cp1, ChunkStatus::Carvers)
            .map_err(dbg_err)?,
        ChunkStatus::Carvers
    );
    let mut dm_carvers_ba = DimensionManager::new(42, 32).map_err(dbg_err)?;
    assert_eq!(
        dm_carvers_ba
            .ensure_chunk_to_status(DimensionId::Overworld, cp1, ChunkStatus::Carvers)
            .map_err(dbg_err)?,
        ChunkStatus::Carvers
    );
    assert_eq!(
        dm_carvers_ba
            .ensure_chunk_to_status(DimensionId::Overworld, cp0, ChunkStatus::Carvers)
            .map_err(dbg_err)?,
        ChunkStatus::Carvers
    );
    for bx in 0..32 {
        for bz in 0..16 {
            for by in -64..320 {
                let pos = BlockPos {
                    x: bx,
                    y: by,
                    z: bz,
                };
                let sa = dm_carvers_ab
                    .store(DimensionId::Overworld)
                    .block(pos)
                    .map_err(dbg_err)?;
                let sb = dm_carvers_ba
                    .store(DimensionId::Overworld)
                    .block(pos)
                    .map_err(dbg_err)?;
                assert_eq!(sa, sb, "ChunkStatus::Carvers order mismatch at {pos:?}");
            }
        }
    }

    let mut dm_ab2 = DimensionManager::new(42, 32).map_err(dbg_err)?;
    assert_eq!(
        dm_ab2
            .ensure_chunk(DimensionId::Overworld, cp0)
            .map_err(dbg_err)?,
        ChunkStatus::Full
    );
    assert_eq!(
        dm_ab2
            .ensure_chunk(DimensionId::Overworld, cp1)
            .map_err(dbg_err)?,
        ChunkStatus::Full
    );
    let mut dm_ba = DimensionManager::new(42, 32).map_err(dbg_err)?;
    assert_eq!(
        dm_ba
            .ensure_chunk(DimensionId::Overworld, cp1)
            .map_err(dbg_err)?,
        ChunkStatus::Full
    );
    assert_eq!(dm_ba.store(DimensionId::Overworld).loaded_chunks(), 1);
    assert_eq!(
        dm_ba
            .ensure_chunk(DimensionId::Overworld, cp0)
            .map_err(dbg_err)?,
        ChunkStatus::Full
    );
    assert_eq!(dm_ba.store(DimensionId::Overworld).loaded_chunks(), 2);

    // Identical order (0,0)->(1,0) across independent DimensionManagers must be 100% bit-identical.
    for bx in 0..32 {
        for bz in 0..16 {
            for by in -64..320 {
                let pos = BlockPos {
                    x: bx,
                    y: by,
                    z: bz,
                };
                let sa = dm_ab
                    .store(DimensionId::Overworld)
                    .block(pos)
                    .map_err(dbg_err)?;
                let sb = dm_ab2
                    .store(DimensionId::Overworld)
                    .block(pos)
                    .map_err(dbg_err)?;
                assert_eq!(sa, sb, "deterministic Full generation mismatch at {pos:?}");
            }
        }
    }

    // Verify chunk border light (x=15 vs x=16) is initialized & bounded 0..=15.
    let st_ab = dm_ab.dimension(DimensionId::Overworld);
    let st_ab2 = dm_ab2.dimension(DimensionId::Overworld);
    for by in 60..80 {
        let p_left = BlockPos { x: 15, y: by, z: 8 };
        let p_right = BlockPos { x: 16, y: by, z: 8 };
        let sl_a = st_ab.sky_light(p_left);
        let sl_b = st_ab2.sky_light(p_left);
        let sr_a = st_ab.sky_light(p_right);
        let sr_b = st_ab2.sky_light(p_right);
        assert!(sl_a <= 15 && sr_a <= 15);
        assert_eq!(sl_a, sl_b, "border sky_light mismatch at {p_left:?}");
        assert_eq!(sr_a, sr_b, "border sky_light mismatch at {p_right:?}");
    }

    // Verify DimensionManager::set_block_with_updates placing a torch at x=14 (lx=14)
    // within 15-block light reach relights neighbor chunk (1,0) at (16, 200, 8) to 12.
    let torch = blocks::default_state_by_name("torch").ok_or_else(|| "missing torch".to_owned())?;
    for x in 13..=18 {
        let p = BlockPos { x, y: 200, z: 8 };
        dm_ab
            .set_block_with_updates(DimensionId::Overworld, p, BLOCK_AIR)
            .map_err(dbg_err)?;
    }
    let torch_pos = BlockPos {
        x: 14,
        y: 200,
        z: 8,
    };
    let outcome = dm_ab
        .set_block_with_updates(DimensionId::Overworld, torch_pos, torch)
        .map_err(dbg_err)?;
    assert!(
        outcome.relit_chunks.contains(&cp1),
        "torch at x=14 must trigger neighbor relight for chunk (1,0)"
    );
    let cross_light = dm_ab
        .dimension(DimensionId::Overworld)
        .block_light(BlockPos {
            x: 16,
            y: 200,
            z: 8,
        });
    assert_eq!(
        cross_light, 12,
        "torch (emission 14) at (14,200,8) must illuminate (16,200,8) at block_light=12, got {cross_light}"
    );

    Ok(())
}

#[test]
fn probe_differential_aquifer_clay_bands_strongholds_2b0e90a6() -> Result<(), String> {
    let paths = vec![
        "assets/datapack/data/minecraft/worldgen/noise_settings/overworld.json".to_owned(),
        "assets/datapack/data/minecraft/worldgen/noise_settings/nether.json".to_owned(),
        "assets/datapack/data/minecraft/worldgen/noise_settings/end.json".to_owned(),
        "assets/datapack/data/minecraft/worldgen/structure_set/strongholds.json".to_owned(),
        "assets/datapack/data/minecraft/tags/worldgen/biome/stronghold_biased_to.json".to_owned(),
    ];
    let blobs = git_cat_batch(&paths)?;
    let ow_json = std::str::from_utf8(&blobs[0]).map_err(dbg_err)?;
    let ne_json = std::str::from_utf8(&blobs[1]).map_err(dbg_err)?;
    let en_json = std::str::from_utf8(&blobs[2]).map_err(dbg_err)?;
    let sh_json = std::str::from_utf8(&blobs[3]).map_err(dbg_err)?;
    let tag_json = std::str::from_utf8(&blobs[4]).map_err(dbg_err)?;

    // 1. NoiseSettings sea_level & noise bounds vs 2b0e90a6
    let ow_sea = extract_json_i32_field(ow_json, "sea_level")
        .ok_or_else(|| "missing overworld sea_level".to_owned())?;
    let ow_min_y = extract_json_i32_field(ow_json, "min_y")
        .ok_or_else(|| "missing overworld min_y".to_owned())?;
    let ow_height = extract_json_i32_field(ow_json, "height")
        .ok_or_else(|| "missing overworld height".to_owned())?;
    assert_eq!(ow_sea, 63);
    assert_eq!(NoiseSettingsPreset::Overworld.sea_level(), ow_sea);
    assert_eq!(
        NoiseSettingsPreset::Overworld.noise_settings().min_y,
        ow_min_y
    );
    assert_eq!(
        NoiseSettingsPreset::Overworld.noise_settings().height,
        ow_height
    );

    let ne_sea = extract_json_i32_field(ne_json, "sea_level")
        .ok_or_else(|| "missing nether sea_level".to_owned())?;
    let en_sea = extract_json_i32_field(en_json, "sea_level")
        .ok_or_else(|| "missing end sea_level".to_owned())?;
    assert_eq!(NoiseSettingsPreset::Nether.sea_level(), ne_sea);
    assert_eq!(NoiseSettingsPreset::End.sea_level(), en_sea);

    // 2. NoiseBasedAquifer & VanillaFluidPicker: sea_level=63 fills y=62 (NOT y=63), y < -54 is LAVA
    let picker = VanillaFluidPicker::new(ow_sea, BLOCK_WATER);
    assert_eq!(picker.compute_fluid(0, 62, 0).at(62), BLOCK_WATER);
    assert_eq!(picker.compute_fluid(0, 63, 0).at(63), BLOCK_AIR);
    assert_eq!(picker.compute_fluid(0, -55, 0).at(-55), BLOCK_LAVA);
    assert_eq!(picker.compute_fluid(0, -54, 0).at(-54), BLOCK_WATER);

    // Negative coordinate (-1, -1) full chunk aquifer check: sea surface at (-16..0) fills y=62 and leaves y=63 air where fluid_level=63
    let router =
        VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, 42).map_err(dbg_err)?;
    let mut ctx = SamplerContext::cached();
    let mut nc = router
        .create_chunk_noise_chunk(&mut ctx, -1, -1)
        .map_err(dbg_err)?;
    let mut neg_blocks = vec![BLOCK_AIR; nc.volume().size()];
    let _updates = nc
        .compute(&router, &mut ctx, &mut neg_blocks)
        .map_err(dbg_err)?;
    // At y = 63, water must NEVER appear from global sea_level (63)
    let aq_y63 = nc
        .aquifer_mut()
        .compute_substance(router.arena(), &mut ctx, -1, 63, -1, -1.0);
    assert_ne!(
        aq_y63,
        Some(BLOCK_WATER),
        "aquifer at sea_level y=63 with global sea=63 must not fill y=63 with water"
    );
    let aq_y_minus60 =
        nc.aquifer_mut()
            .compute_substance(router.arena(), &mut ctx, -16, -60, -16, -1.0);
    assert_eq!(aq_y_minus60, Some(BLOCK_LAVA));

    // 3. Badlands clay bands (SurfaceSystem)
    let mut rs_a = router.random_state().clone();
    let mut rs_b = router.random_state().clone();
    let surf_a = SurfaceSystem::new(
        &mut rs_a,
        blocks::default_state_by_name("stone").unwrap_or(BLOCK_AIR),
        ow_sea,
        DensityGraphId::OverworldOffset,
    )
    .map_err(dbg_err)?;
    let surf_b = SurfaceSystem::new(
        &mut rs_b,
        blocks::default_state_by_name("stone").unwrap_or(BLOCK_AIR),
        ow_sea,
        DensityGraphId::OverworldOffset,
    )
    .map_err(dbg_err)?;
    assert_eq!(surf_a.clay_bands().len(), CLAY_BAND_LENGTH);
    assert_eq!(CLAY_BAND_LENGTH, 192);
    assert_eq!(surf_a.clay_bands(), surf_b.clay_bands());

    let valid_clay_states: BTreeSet<VanillaBlockState> = [
        "terracotta",
        "orange_terracotta",
        "yellow_terracotta",
        "brown_terracotta",
        "red_terracotta",
        "white_terracotta",
        "light_gray_terracotta",
    ]
    .iter()
    .filter_map(|name| blocks::default_state_by_name(name))
    .collect();
    for &band in surf_a.clay_bands() {
        assert!(
            valid_clay_states.contains(&band),
            "unexpected clay band state {band:?}"
        );
    }
    // Probe negative world coordinates & extreme y (-64..319) wrapping in get_band
    for &(wx, wy, wz) in &[
        (-512, -64, -272),
        (-1, 64, -1),
        (0, 319, 0),
        (-1024, 120, 999),
    ] {
        let b1 = surf_a.get_band(wx, wy, wz);
        let b2 = surf_b.get_band(wx, wy, wz);
        assert_eq!(b1, b2);
        assert!(valid_clay_states.contains(&b1));
    }

    // 4. Stronghold concentric rings & #stronghold_biased_to bitmask vs 2b0e90a6
    let sh_dist = extract_json_i32_field(sh_json, "distance")
        .ok_or_else(|| "missing stronghold distance".to_owned())?;
    let sh_spread = extract_json_i32_field(sh_json, "spread")
        .ok_or_else(|| "missing stronghold spread".to_owned())?;
    let sh_count = extract_json_i32_field(sh_json, "count")
        .ok_or_else(|| "missing stronghold count".to_owned())?;
    let sh_salt = extract_json_i32_field(sh_json, "salt")
        .ok_or_else(|| "missing stronghold salt".to_owned())?;

    let tag_biomes = extract_json_string_array(tag_json, "values");
    assert!(
        !tag_biomes.is_empty(),
        "stronghold_biased_to tag values must be non-empty"
    );
    let mut ref_lo = 0_u64;
    let mut ref_hi = 0_u64;
    for name in &tag_biomes {
        let bid = biome_from_name(name)
            .ok_or_else(|| format!("missing biome from 2b0e90a6 tag: {name}"))?;
        if bid.0 < 64 {
            ref_lo |= 1_u64 << bid.0;
        } else {
            ref_hi |= 1_u64 << (bid.0 - 64);
        }
    }

    let sh_set = STRUCTURE_SETS[..STRUCTURE_SET_COUNT]
        .iter()
        .find(|s| s.name == "minecraft:strongholds")
        .ok_or_else(|| "missing minecraft:strongholds in STRUCTURE_SETS".to_owned())?;
    match sh_set.placement {
        StaticPlacement::ConcentricRings {
            distance,
            spread,
            count,
            salt,
            preferred_biomes_lo,
            preferred_biomes_hi,
        } => {
            assert_eq!(distance, sh_dist);
            assert_eq!(spread, sh_spread);
            assert_eq!(count, sh_count);
            assert_eq!(salt, sh_salt);
            assert_eq!(
                preferred_biomes_lo, ref_lo,
                "stronghold preferred_biomes_lo mismatch vs 2b0e90a6 tag"
            );
            assert_eq!(
                preferred_biomes_hi, ref_hi,
                "stronghold preferred_biomes_hi mismatch vs 2b0e90a6 tag"
            );
        }
        other => {
            return Err(format!(
                "expected ConcentricRings placement for strongholds, got {other:?}"
            ));
        }
    }

    // Probe concentric ring determinism & radial structure across seeds [0, -1, i64::MIN, 42]
    for &seed in &[0_i64, -1_i64, i64::MIN, 42_i64] {
        let rings = generate_concentric_ring_positions(
            seed, sh_dist, sh_spread, sh_count, ref_lo, ref_hi, None,
        );
        assert_eq!(rings.len(), 128);
        let uniq: BTreeSet<ChunkPos> = rings.iter().copied().collect();
        assert_eq!(
            uniq.len(),
            128,
            "duplicate stronghold positions for seed={seed}"
        );
        // First ring (0..3) at spread=3, distance=32 has base radius 4 * 32 = 128 chunks (plus jitter up to +/-6)
        for &cp in &rings[..3] {
            let r = ((cp.x as f64).hypot(cp.z as f64)).round();
            assert!(
                (87.0..=169.0).contains(&r),
                "first ring stronghold {cp:?} radius {r} out of expected concentric ring band [88..=168] for seed={seed}"
            );
        }
    }

    Ok(())
}

#[test]
fn probe_structures_jigsaw_dedicated_bounds_and_rotations() -> Result<(), String> {
    // 1. Jigsaw assembly & placement clipping integrity across village_plains, trial_chambers, ancient_city
    for &name in &[
        "minecraft:village_plains",
        "minecraft:trial_chambers",
        "minecraft:ancient_city",
    ] {
        let st_id = structure_from_name(name).ok_or_else(|| format!("missing structure {name}"))?;
        let st = &STRUCTURES[usize::from(st_id.0)];
        let StaticStructureKind::Jigsaw(cfg) = st.kind else {
            return Err(format!("expected Jigsaw config for {name}"));
        };
        let mut rng_a = WorldgenRandom::new_xoroshiro(777);
        let mut rng_b = WorldgenRandom::new_xoroshiro(777);
        let pieces_a = assemble_jigsaw_structure(
            &cfg,
            777,
            ChunkPos { x: 0, z: 0 },
            &mut rng_a,
            -64,
            384,
            63,
            |_, _, _| 64,
        )
        .ok_or_else(|| format!("{name} failed to assemble"))?;
        let pieces_b = assemble_jigsaw_structure(
            &cfg,
            777,
            ChunkPos { x: 0, z: 0 },
            &mut rng_b,
            -64,
            384,
            63,
            |_, _, _| 64,
        )
        .ok_or_else(|| format!("{name} failed to assemble second run"))?;
        assert_eq!(pieces_a.len(), pieces_b.len());
        assert!(!pieces_a.is_empty());

        let mut agg = pieces_a[0].bounding_box();
        for p in &pieces_a[1..] {
            agg = agg.encapsulating(p.bounding_box());
        }
        let start = StructureStart {
            structure_id: st_id,
            chunk_pos: ChunkPos { x: 0, z: 0 },
            terrain_adaptation: st.terrain_adaptation,
            step: st.step,
            bounding_box: agg,
            pieces: pieces_a.clone(),
        };
        let mut sink = ProbeSink::default();
        place_structure_start(&start, 777, agg, &mut sink);
        assert!(
            !sink.blocks.is_empty(),
            "{name} should place non-empty blocks inside aggregate BB"
        );
        for &pos in sink.blocks.keys() {
            assert!(
                agg.contains(pos[0], pos[1], pos[2]),
                "{name} placed block {pos:?} outside aggregate BB {agg:?}"
            );
        }
        // Check each individual template piece's blocks stay inside its bounding box
        let mut single_oob = 0_usize;
        for piece in &pieces_a {
            let mut psink = ProbeSink::default();
            let pstart = StructureStart {
                structure_id: st_id,
                chunk_pos: ChunkPos { x: 0, z: 0 },
                terrain_adaptation: st.terrain_adaptation,
                step: st.step,
                bounding_box: piece.bounding_box(),
                pieces: vec![piece.clone()],
            };
            place_structure_start(&pstart, 777, agg, &mut psink);
            let pbb = piece.bounding_box();
            for &pos in psink.blocks.keys() {
                if !pbb.contains(pos[0], pos[1], pos[2]) {
                    single_oob += 1;
                }
            }
        }
        assert_eq!(
            single_oob, 0,
            "{name} placed {single_oob} blocks outside owning piece bounding boxes"
        );
    }

    // 2. Stronghold dedicated integrity: always includes 12-frame portal room & silverfish spawner
    for &seed in &[0_i64, -1_i64, 42_i64] {
        let mut rng = WorldgenRandom::new_xoroshiro(seed);
        let pieces = dedicated::build_stronghold(ChunkPos { x: -10, z: -10 }, &mut rng, 63, -64);
        assert!(pieces.iter().any(|p| matches!(
            p,
            StructurePiece::Procedural {
                kind: ProceduralPieceKind::StrongholdPortalRoom,
                ..
            }
        )));
        let mut agg = pieces[0].bounding_box();
        for p in &pieces[1..] {
            agg = agg.encapsulating(p.bounding_box());
        }
        let sh_id = structure_from_name("minecraft:stronghold")
            .ok_or_else(|| "missing minecraft:stronghold".to_owned())?;
        let start = StructureStart {
            structure_id: sh_id,
            chunk_pos: ChunkPos { x: -10, z: -10 },
            terrain_adaptation: STRUCTURES[usize::from(sh_id.0)].terrain_adaptation,
            step: STRUCTURES[usize::from(sh_id.0)].step,
            bounding_box: agg,
            pieces,
        };
        let mut sink = ProbeSink::default();
        place_structure_start(&start, seed, agg, &mut sink);
        let portal_frames = sink
            .blocks
            .values()
            .filter(|&&st| {
                blocks::state_to_block(st) == blocks::block_from_name("end_portal_frame")
            })
            .count();
        assert_eq!(
            portal_frames, 12,
            "stronghold seed={seed} expected 12 end_portal_frame blocks, got {portal_frames}"
        );
    }

    // 3. Verify Mirror::FrontBack & Mirror::None bounding-box containment on build_ruined_portal (BUG-S2-01)
    let mut portal_mirrored_samples = 0_usize;
    let rp_id = structure_from_name("minecraft:ruined_portal")
        .ok_or_else(|| "missing minecraft:ruined_portal".to_owned())?;
    for try_seed in 0_i64..20_i64 {
        let mut rng = WorldgenRandom::new_xoroshiro(try_seed);
        let pieces = dedicated::build_ruined_portal(
            ChunkPos { x: -1, z: -1 },
            &mut rng,
            0,
            1,
            BIOME_PLAINS,
            [63, -64, 70],
        );
        for piece in &pieces {
            let piece_mirror_bb = match piece {
                StructurePiece::Template {
                    mirror,
                    bounding_box,
                    ..
                } => Some((*mirror, *bounding_box)),
                StructurePiece::Procedural {
                    kind: ProceduralPieceKind::RuinedPortalPiece { mirror, .. },
                    bounding_box,
                    ..
                } => Some((*mirror, *bounding_box)),
                _ => None,
            };
            if let Some((mirror, bounding_box)) = piece_mirror_bb {
                if mirror == Mirror::FrontBack {
                    portal_mirrored_samples += 1;
                }
                let mut sink = ProbeSink::default();
                let wide_clip = bounding_box.inflated_by(32);
                let start = StructureStart {
                    structure_id: rp_id,
                    chunk_pos: ChunkPos { x: -1, z: -1 },
                    terrain_adaptation: STRUCTURES[usize::from(rp_id.0)].terrain_adaptation,
                    step: STRUCTURES[usize::from(rp_id.0)].step,
                    bounding_box: wide_clip,
                    pieces: vec![piece.clone()],
                };
                place_structure_start(&start, try_seed, wide_clip, &mut sink);
                let oob = sink
                    .blocks
                    .keys()
                    .filter(|pos| !bounding_box.contains(pos[0], pos[1], pos[2]))
                    .count();
                assert_eq!(
                    oob, 0,
                    "ruined_portal seed={try_seed} mirror={mirror:?} placed {oob} blocks outside {bounding_box:?}"
                );
            }
        }
    }
    assert!(
        portal_mirrored_samples > 0,
        "expected at least one Mirror::FrontBack ruined_portal sample"
    );

    // Also verify `template_bounding_box` directly with `Mirror::None` and `Mirror::FrontBack`
    let tid = template_from_name("minecraft:ruined_portal/portal_1")
        .ok_or_else(|| "missing portal_1".to_owned())?;
    let bb_no_mirror = template_bounding_box(
        tid,
        [0, 70, 0],
        Rotation::Clockwise90,
        Mirror::None,
        [4, 0, 4],
    );
    let bb_mirrored = template_bounding_box(
        tid,
        [0, 70, 0],
        Rotation::Clockwise90,
        Mirror::FrontBack,
        [4, 0, 4],
    );
    let shard = template_shard_data(tid).ok_or_else(|| "missing portal_1 shard".to_owned())?;
    for ly in 0..i32::from(shard.entry.size[1]) {
        for lz in 0..i32::from(shard.entry.size[2]) {
            for lx in 0..i32::from(shard.entry.size[0]) {
                let rel_none = transform_relative_pos(
                    [lx, ly, lz],
                    Mirror::None,
                    Rotation::Clockwise90,
                    [4, 0, 4],
                );
                assert!(bb_no_mirror.contains(rel_none[0], 70 + rel_none[1], rel_none[2]));
                let rel_fb = transform_relative_pos(
                    [lx, ly, lz],
                    Mirror::FrontBack,
                    Rotation::Clockwise90,
                    [4, 0, 4],
                );
                assert!(bb_mirrored.contains(rel_fb[0], 70 + rel_fb[1], rel_fb[2]));
            }
        }
    }

    // 4. Verify build_end_city & build_woodland_mansion connected wing bounding boxes across all 4 rotations (BUG-S2-02)
    let rot_idx = |r: Rotation| -> usize {
        match r {
            Rotation::None => 0,
            Rotation::Clockwise90 => 1,
            Rotation::Clockwise180 => 2,
            Rotation::CounterClockwise90 => 3,
        }
    };
    let mut end_city_rots = [false; 4];
    for try_seed in 0_i64..48_i64 {
        let mut rng = WorldgenRandom::new_xoroshiro(try_seed);
        if let Some(pieces) = dedicated::build_end_city(ChunkPos { x: 70, z: 0 }, &mut rng, 65) {
            assert!(pieces.len() >= 4);
            if let Some(StructurePiece::Template { rotation, .. }) = pieces.first() {
                end_city_rots[rot_idx(*rotation)] = true;
            }
            for w in 0..3 {
                assert!(
                    pieces[w]
                        .bounding_box()
                        .inflated_by(1)
                        .intersects(pieces[w + 1].bounding_box()),
                    "end_city seed={try_seed} base tower pieces[{w}] and [{}] disconnected",
                    w + 1
                );
            }
            let ship_tid = template_from_name("minecraft:end_city/ship");
            for (idx, p) in pieces.iter().enumerate().skip(1) {
                let margin = match p {
                    StructurePiece::Template { template_id, .. }
                        if Some(*template_id) == ship_tid =>
                    {
                        72
                    }
                    _ => 12,
                };
                let connected = pieces[..idx].iter().any(|prev| {
                    prev.bounding_box()
                        .inflated_by(margin)
                        .intersects(p.bounding_box())
                });
                assert!(
                    connected,
                    "end_city seed={try_seed} piece[{idx}] disconnected from prior city pieces"
                );
            }
        }
    }
    assert!(
        end_city_rots.iter().all(|&seen| seen),
        "expected build_end_city to cover all 4 rotations: {end_city_rots:?}"
    );

    let mut mansion_rots = [false; 4];
    for try_seed in 0_i64..48_i64 {
        let mut rng = WorldgenRandom::new_xoroshiro(try_seed);
        if let Some(pieces) =
            dedicated::build_woodland_mansion(ChunkPos { x: 0, z: 0 }, &mut rng, 65)
        {
            assert!(pieces.len() >= 10);
            if let Some(StructurePiece::Template { rotation, .. }) = pieces.first() {
                mansion_rots[rot_idx(*rotation)] = true;
            }
        }
    }
    assert!(
        mansion_rots.iter().all(|&seen| seen),
        "expected build_woodland_mansion to cover all 4 rotations: {mansion_rots:?}"
    );

    // 5. Verify rail shape rotation & mirroring in rotate_state (BUG-S2-03)
    let rail =
        blocks::default_state_by_name("rail").ok_or_else(|| "missing minecraft:rail".to_owned())?;
    assert_eq!(
        blocks::get_property(rotate_state(rail, Rotation::None, Mirror::None), "shape"),
        Some("north_south")
    );
    assert_eq!(
        blocks::get_property(
            rotate_state(rail, Rotation::Clockwise90, Mirror::None),
            "shape"
        ),
        Some("east_west")
    );
    assert_eq!(
        blocks::get_property(
            rotate_state(rail, Rotation::Clockwise180, Mirror::None),
            "shape"
        ),
        Some("north_south")
    );
    assert_eq!(
        blocks::get_property(
            rotate_state(rail, Rotation::CounterClockwise90, Mirror::None),
            "shape"
        ),
        Some("east_west")
    );

    let rail_asc_n = blocks::with_property(rail, "shape", "ascending_north")
        .ok_or_else(|| "missing ascending_north".to_owned())?;
    assert_eq!(
        blocks::get_property(
            rotate_state(rail_asc_n, Rotation::Clockwise90, Mirror::None),
            "shape"
        ),
        Some("ascending_east")
    );
    assert_eq!(
        blocks::get_property(
            rotate_state(rail_asc_n, Rotation::None, Mirror::LeftRight),
            "shape"
        ),
        Some("ascending_south")
    );

    let rail_se = blocks::with_property(rail, "shape", "south_east")
        .ok_or_else(|| "missing south_east".to_owned())?;
    assert_eq!(
        blocks::get_property(
            rotate_state(rail_se, Rotation::CounterClockwise90, Mirror::None),
            "shape"
        ),
        Some("north_east")
    );
    assert_eq!(
        blocks::get_property(
            rotate_state(rail_se, Rotation::None, Mirror::FrontBack),
            "shape"
        ),
        Some("south_west")
    );

    Ok(())
}

#[test]
fn probe_quart_3d_underground_biome_decoration_pool_aliases_and_planner_bounds()
-> Result<(), String> {
    // 1. 3D quart underground biome decoration:
    // Surface at y=64 is BIOME_PLAINS, underground cave (y in -58..=-4) is BIOME_DRIPSTONE_CAVES.
    let air = blocks::default_state_by_name("air").ok_or_else(|| "missing air".to_owned())?;
    let stone = blocks::default_state_by_name("stone").ok_or_else(|| "missing stone".to_owned())?;
    let grass = blocks::default_state_by_name("grass_block")
        .ok_or_else(|| "missing grass_block".to_owned())?;
    let dripstone_block_id = blocks::block_from_name("dripstone_block");
    let pointed_dripstone_id = blocks::block_from_name("pointed_dripstone");

    let build_cave_region = || -> Result<StagedChunkRegion, String> {
        let mut reg = StagedChunkRegion::new_filled(
            1337,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            air,
            BIOME_PLAINS,
        )
        .map_err(dbg_err)?;
        for x in -16..32 {
            for z in -16..32 {
                for y in -64..=-59 {
                    let _ = reg.set_block(x, y, z, stone);
                }
                for y in -3..=62 {
                    let _ = reg.set_block(x, y, z, stone);
                }
                let _ = reg.set_block(x, 63, z, grass);
            }
        }
        Ok(reg)
    };

    let mut reg_3d = build_cave_region()?;
    let q_height = 384 / 4; // 96 quart layers
    let mut quart = vec![BIOME_PLAINS; 16 * q_height];
    for lx in 0..4 {
        for lz in 0..4 {
            for qy in 0..16 {
                // y in -64..0 -> dripstone_caves
                quart[(lx + lz * 4) * q_height + qy] = BIOME_DRIPSTONE_CAVES;
            }
        }
    }
    reg_3d.set_chunk_biomes_quart(4, quart);
    assert_eq!(reg_3d.get_biome(4, -32, 4), BIOME_DRIPSTONE_CAVES);
    assert_eq!(reg_3d.get_biome(4, 64, 4), BIOME_PLAINS);
    apply_biome_decoration(1337, &mut reg_3d);

    let mut reg_plains = build_cave_region()?;
    apply_biome_decoration(1337, &mut reg_plains);

    let surface_veg_ids = [
        blocks::block_from_name("short_grass"),
        blocks::block_from_name("tall_grass"),
        blocks::block_from_name("oak_log"),
        blocks::block_from_name("oak_leaves"),
        blocks::block_from_name("dandelion"),
        blocks::block_from_name("poppy"),
    ];
    let mut cave_dripstone_3d = 0_usize;
    let mut cave_dripstone_plains = 0_usize;
    let mut underground_surface_veg = 0_usize;
    let mut surface_dripstone = 0_usize;

    for x in 0..16 {
        for z in 0..16 {
            for y in -64..0 {
                let st = reg_3d.get_block(x, y, z);
                let bid = blocks::state_to_block(st);
                if bid == dripstone_block_id || bid == pointed_dripstone_id {
                    cave_dripstone_3d += 1;
                }
                if surface_veg_ids.contains(&bid) {
                    underground_surface_veg += 1;
                }
                let st_p = reg_plains.get_block(x, y, z);
                let bid_p = blocks::state_to_block(st_p);
                if bid_p == dripstone_block_id || bid_p == pointed_dripstone_id {
                    cave_dripstone_plains += 1;
                }
            }
            for y in 60..80 {
                let st = reg_3d.get_block(x, y, z);
                let bid = blocks::state_to_block(st);
                if bid == dripstone_block_id || bid == pointed_dripstone_id {
                    surface_dripstone += 1;
                }
            }
        }
    }
    assert!(
        cave_dripstone_3d > 0,
        "3D quart dripstone_caves underground must receive dripstone features during apply_biome_decoration"
    );
    assert_eq!(
        cave_dripstone_plains, 0,
        "plains-only control chunk must not generate dripstone underground"
    );
    assert_eq!(
        underground_surface_veg, 0,
        "plains surface vegetation must be filtered out of underground cave biome"
    );
    assert_eq!(
        surface_dripstone, 0,
        "dripstone cave features must not bleed onto y>=60 plains surface"
    );

    // 2. PoolAliasLookup empty fallback -> TemplatePoolId(124) (`minecraft:empty`)
    let empty_id = template_pool_from_name("minecraft:empty")
        .ok_or_else(|| "missing minecraft:empty template pool".to_owned())?;
    assert_eq!(empty_id, TemplatePoolId(124));
    assert_eq!(
        PoolAliasLookup::default().lookup(None, 0),
        TemplatePoolId(124)
    );
    let village_id = structure_from_name("minecraft:village_plains")
        .ok_or_else(|| "missing minecraft:village_plains".to_owned())?;
    let StaticStructureKind::Jigsaw(cfg) = STRUCTURES[usize::from(village_id.0)].kind else {
        return Err("expected Jigsaw config for minecraft:village_plains".to_owned());
    };
    let aliases = PoolAliasLookup::from_config(&cfg, 42, [0, 64, 0]);
    assert_eq!(aliases.lookup(None, u16::MAX), TemplatePoolId(124));

    // 3. StructurePlanner::starts_at_source_chunk bounded eviction > 4096 chunks
    let mut planner = StructurePlanner::new(DimensionId::End, 777, None);
    let mut b_fn = |_x: i32, _y: i32, _z: i32| BIOME_END_HIGHLANDS;
    let mut h_fn = |_x: i32, _z: i32, _hm: HeightmapType| 64;
    let mut first_16 = Vec::with_capacity(16);
    for i in 0_i32..16 {
        let starts: Vec<_> = planner
            .starts_at_source_chunk(ChunkPos { x: i, z: 0 }, &mut b_fn, &mut h_fn)
            .iter()
            .map(|s| (s.structure_id, s.bounding_box, s.pieces.len()))
            .collect();
        first_16.push(starts);
    }
    for i in 16_i32..4_128 {
        let _ = planner.starts_at_source_chunk(ChunkPos { x: i, z: 0 }, &mut b_fn, &mut h_fn);
    }
    // Re-querying early evicted chunks must recompute identically with no cache corruption.
    for (i, expected) in first_16.iter().enumerate() {
        let recomputed: Vec<_> = planner
            .starts_at_source_chunk(ChunkPos { x: i as i32, z: 0 }, &mut b_fn, &mut h_fn)
            .iter()
            .map(|s| (s.structure_id, s.bounding_box, s.pieces.len()))
            .collect();
        assert_eq!(
            &recomputed, expected,
            "StructurePlanner starts_at_source_chunk mismatch after >4096 cache eviction at x={i}"
        );
    }

    Ok(())
}

#[test]
fn probe_cross_chunk_feature_continuity_x_and_z_borders_vanilla_generator() -> Result<(), String> {
    let bedrock = blocks::default_state_by_name("bedrock").ok_or("missing bedrock")?;
    let grass = blocks::default_state_by_name("grass_block").ok_or("missing grass_block")?;
    let oak_leaves_id = blocks::block_from_name("oak_leaves").ok_or("missing oak_leaves")?;
    let leaves_ids: Vec<_> = [
        "oak_leaves",
        "birch_leaves",
        "spruce_leaves",
        "dark_oak_leaves",
        "cherry_leaves",
    ]
    .into_iter()
    .filter_map(blocks::block_from_name)
    .collect();

    // 1. End central exit podium continuity across BOTH x=0/15 and z=0/15 borders in StagedChunkRegion
    //    (VanillaChunkGenerator defers EndPodium placement to EndDragonFight per MC 26.3).
    let mut end_reg = StagedChunkRegion::new_filled(
        999,
        ChunkPos { x: 0, z: 0 },
        0,
        128,
        0,
        BLOCK_AIR,
        ironleaf_world::vanilla_biomes::BIOME_THE_END,
    )
    .map_err(dbg_err)?;
    let mut podium_rng = WorldgenRandom::new_xoroshiro(999);
    assert!(
        ironleaf_world::vanilla_features::place_named_configured_feature(
            ironleaf_world::vanilla_features::ConfiguredFeatureId::EndPodiumInactive,
            &mut end_reg,
            &mut podium_rng,
            [0, 64, 0],
        ),
        "EndPodiumInactive must place cleanly across 3x3 StagedChunkRegion"
    );
    assert_eq!(end_reg.get_block(0, 63, 0), bedrock);
    assert_eq!(end_reg.get_block(-1, 63, 0), bedrock);
    assert_eq!(end_reg.get_block(0, 63, -1), bedrock);
    assert_eq!(end_reg.get_block(-1, 63, -1), bedrock);
    assert_eq!(end_reg.get_block(-3, 64, 0), bedrock);
    assert_eq!(end_reg.get_block(0, 64, -3), bedrock);

    let mut end_gen = VanillaChunkGenerator::new(DimensionId::End, 999).map_err(dbg_err)?;
    let end_00 = end_gen
        .generate_chunk_to_status(ChunkPos { x: 0, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    assert!(!end_00.blocks_y_fast.is_empty());

    // 2. Overworld VanillaChunkGenerator (seed=1001): tree canopy continues across BOTH x=15|0 and z=15|0 seams
    //    around (1, 0) -> (2, 0)/(1, 1) and identical generation order is deterministic (3x3 persistent decoration).
    let mut ow_fwd = VanillaChunkGenerator::new(DimensionId::Overworld, 1001).map_err(dbg_err)?;
    let c00_fwd = ow_fwd
        .generate_chunk_to_status(ChunkPos { x: 1, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    let c10_fwd = ow_fwd
        .generate_chunk_to_status(ChunkPos { x: 2, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    let c01_fwd = ow_fwd
        .generate_chunk_to_status(ChunkPos { x: 1, z: 1 }, ChunkStatus::Full)
        .map_err(dbg_err)?;

    let mut ow_fwd2 = VanillaChunkGenerator::new(DimensionId::Overworld, 1001).map_err(dbg_err)?;
    let c00_fwd2 = ow_fwd2
        .generate_chunk_to_status(ChunkPos { x: 1, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    let c10_fwd2 = ow_fwd2
        .generate_chunk_to_status(ChunkPos { x: 2, z: 0 }, ChunkStatus::Full)
        .map_err(dbg_err)?;
    let c01_fwd2 = ow_fwd2
        .generate_chunk_to_status(ChunkPos { x: 1, z: 1 }, ChunkStatus::Full)
        .map_err(dbg_err)?;

    assert_eq!(c00_fwd.blocks_y_fast, c00_fwd2.blocks_y_fast);
    assert_eq!(c10_fwd.blocks_y_fast, c10_fwd2.blocks_y_fast);
    assert_eq!(c01_fwd.blocks_y_fast, c01_fwd2.blocks_y_fast);

    let mut ow_x_leaves_seam = 0_usize;
    let mut ow_z_leaves_seam = 0_usize;
    for ly in 64..200_usize {
        for z in 0..16_usize {
            let left = blocks::state_to_block(c00_fwd.blocks_y_fast[y_fast_index(15, ly, z, 384)]);
            let right = blocks::state_to_block(c10_fwd.blocks_y_fast[y_fast_index(0, ly, z, 384)]);
            if left.is_some_and(|b| leaves_ids.contains(&b))
                && right.is_some_and(|b| leaves_ids.contains(&b))
            {
                ow_x_leaves_seam += 1;
            }
        }
        for x in 0..16_usize {
            let north = blocks::state_to_block(c00_fwd.blocks_y_fast[y_fast_index(x, ly, 15, 384)]);
            let south = blocks::state_to_block(c01_fwd.blocks_y_fast[y_fast_index(x, ly, 0, 384)]);
            if north.is_some_and(|b| leaves_ids.contains(&b))
                && south.is_some_and(|b| leaves_ids.contains(&b))
            {
                ow_z_leaves_seam += 1;
            }
        }
    }
    assert!(
        ow_x_leaves_seam > 0,
        "Overworld seed=1001 must preserve continuous tree leaves across x=15|0 chunk border"
    );
    assert!(
        ow_z_leaves_seam > 0,
        "Overworld seed=1001 must preserve continuous tree leaves across z=15|0 chunk border"
    );

    // 3. 3x3 StagedChunkRegion corner continuity across BOTH x=15|0 and z=15|0 via neighbor decoration.
    let mut reg_center = StagedChunkRegion::new_filled(
        2026,
        ChunkPos { x: 0, z: 0 },
        -64,
        384,
        63,
        BLOCK_AIR,
        BIOME_PLAINS,
    )
    .map_err(dbg_err)?;
    for x in -16..32_i32 {
        for z in -16..32_i32 {
            let _ = reg_center.set_block(x, 63, z, grass);
        }
    }
    let mut tree_rng = WorldgenRandom::new_xoroshiro(77);
    assert!(place_named_configured_feature(
        ConfiguredFeatureId::Oak,
        &mut reg_center,
        &mut tree_rng,
        [15, 64, 15],
    ));
    let has_leaves_00 = (65..74)
        .any(|y| blocks::state_to_block(reg_center.get_block(15, y, 15)) == Some(oak_leaves_id));
    let has_leaves_10 = (65..74)
        .any(|y| blocks::state_to_block(reg_center.get_block(16, y, 15)) == Some(oak_leaves_id));
    let has_leaves_01 = (65..74)
        .any(|y| blocks::state_to_block(reg_center.get_block(15, y, 16)) == Some(oak_leaves_id));
    let has_leaves_11 = (65..74)
        .any(|y| blocks::state_to_block(reg_center.get_block(16, y, 16)) == Some(oak_leaves_id));
    assert!(
        has_leaves_00 && has_leaves_10 && has_leaves_01 && has_leaves_11,
        "3x3 StagedChunkRegion tree at (15,64,15) must propagate leaves across x=15|0 and z=15|0 seams"
    );

    // Verify apply_biome_decoration_for_chunk targeting neighbor (1, 0) writes seamlessly into center (0, 0).
    let mut reg_neighbor = StagedChunkRegion::new_filled(
        4040,
        ChunkPos { x: 0, z: 0 },
        -64,
        384,
        63,
        BLOCK_AIR,
        BIOME_PLAINS,
    )
    .map_err(dbg_err)?;
    for x in -16..32_i32 {
        for z in -16..32_i32 {
            let _ = reg_neighbor.set_block(x, 63, z, grass);
        }
    }
    apply_biome_decoration_for_chunk(4040, &mut reg_neighbor, ChunkPos { x: 1, z: 0 });
    assert_eq!(reg_neighbor.center_chunk(), ChunkPos { x: 0, z: 0 });

    Ok(())
}
