//! Seeded vegetation for the bounded disposable Plains preview.
use std::collections::BTreeMap;

use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_world::{
    ChunkSnapshot, chunk_position, local_position,
    normal_surface_preview::OverworldBiome,
    overworld_biomes::{ChunkBiomeGrid, FullOverworldBiome},
    positional_random::PositionalXoroshiro,
    xoroshiro::Xoroshiro128PlusPlus,
};

use super::{
    ACACIA_LEAVES, ACACIA_LOG, AIR, ALLIUM, AZALEA_LEAVES, AZURE_BLUET, BAMBOO, BIRCH_LEAVES,
    BIRCH_LOG, BLUE_ORCHID, BROWN_MUSHROOM, BROWN_MUSHROOM_BLOCK, CACTUS, CHERRY_LEAVES,
    CHERRY_LOG, CLAY, COARSE_DIRT, CORNFLOWER, DANDELION, DARK_OAK_LEAVES, DARK_OAK_LOG, DEAD_BUSH,
    DIRT, FERN, FLOWERING_AZALEA_LEAVES, GRASS, GRAVEL, JUNGLE_LEAVES, JUNGLE_LOG, KELP,
    KELP_PLANT, LILY_PAD, MANGROVE_LEAVES, MANGROVE_LOG, MANGROVE_ROOTS, MUD, MUSHROOM_STEM,
    NormalRegionError, OAK_LEAVES, OAK_LOG, OXEYE_DAISY, PALE_OAK_LEAVES, PALE_OAK_LOG,
    PINK_PETALS, PODZOL, POPPY, RED_MUSHROOM, RED_MUSHROOM_BLOCK, RED_SAND, RED_TULIP, ROOTED_DIRT,
    SAND, SEAGRASS, SHORT_GRASS, SNOW_BLOCK, SNOW_LAYER, SPRUCE_LEAVES, SPRUCE_LOG, STONE,
    SUGAR_CANE, SUNFLOWER_LOWER, SUNFLOWER_UPPER, TALL_GRASS_LOWER, TALL_GRASS_UPPER, VINE_EAST,
    VINE_NORTH, VINE_SOUTH, VINE_WEST, WATER,
};

const MAXIMUM_TREES: usize = 8;
const TREE_SPACING: u32 = 6;

#[derive(Clone, Copy)]
enum TreeKind {
    Oak,
    Birch,
    Spruce,
    Jungle,
    Acacia,
    DarkOak,
    PaleOak,
    Cherry,
    Mangrove,
    SwampOak,
    Azalea,
    GiantRedMushroom,
    GiantBrownMushroom,
}

pub(super) fn decorate(
    seed: i64,
    center: ChunkPos,
    snapshots: &mut [ChunkSnapshot],
) -> Result<(), NormalRegionError> {
    let mut random = Xoroshiro128PlusPlus::from_seed(seed);
    let oak = PositionalXoroshiro::fork_from(&mut random);
    let cover = PositionalXoroshiro::fork_from(&mut random);
    let mut candidates = Vec::new();
    candidates
        .try_reserve_exact(snapshots.len() * 256)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    for chunk in snapshots.iter() {
        for &(cell, state) in &chunk.entries {
            if state == GRASS {
                let base = BlockPos {
                    x: chunk.position.x * 16 + i32::from(cell.x),
                    y: cell.y + 1,
                    z: chunk.position.z * 16 + i32::from(cell.z),
                };
                let rank = oak.at(base.x, base.y, base.z).next_u64();
                candidates.push((rank, base));
            }
        }
    }
    candidates.sort_unstable();

    let east = center.x * 16 + 16;
    let north = center.z * 16;
    let mut edits = BTreeMap::new();
    let mut trunks = Vec::<BlockPos>::with_capacity(MAXIMUM_TREES);
    // Prefer an east-seam tree for this preview so both resident packets
    // carry the same generated crown. The candidate ordering is seeded.
    let on_east_seam = |base: BlockPos| {
        (east - 1..=east).contains(&base.x) && (north + 6..=north + 13).contains(&base.z)
    };
    let clear_runway =
        |base: BlockPos| base.x.abs_diff(east) <= 3 && (north - 2..north + 6).contains(&base.z);
    for &(rank, base) in candidates.iter().filter(|&&(_, base)| on_east_seam(base)) {
        if stage_tree(snapshots, &mut edits, base, 4 + (rank % 2) as i32) {
            trunks.push(base);
            break;
        }
    }
    for &(rank, base) in &candidates {
        if trunks.len() == MAXIMUM_TREES {
            break;
        }
        if clear_runway(base)
            || trunks
                .iter()
                .any(|trunk| trunk.x.abs_diff(base.x).max(trunk.z.abs_diff(base.z)) < TREE_SPACING)
        {
            continue;
        }
        if stage_tree(snapshots, &mut edits, base, 4 + (rank % 2) as i32) {
            trunks.push(base);
        }
    }
    for &(_, base) in &candidates {
        if !clear_runway(base)
            && cover
                .at(base.x, base.y, base.z)
                .next_u64()
                .is_multiple_of(10)
            && terrain(snapshots, base) == Some(AIR)
            && !edits.contains_key(&base)
        {
            edits.insert(base, SHORT_GRASS);
        }
    }
    for snapshot in snapshots {
        apply_chunk_edits(snapshot, &edits)?;
    }
    Ok(())
}

pub(super) fn decorate_streaming_chunk(
    seed: i64,
    biome: OverworldBiome,
    snapshot: &mut ChunkSnapshot,
) -> Result<(), NormalRegionError> {
    decorate_streaming_chunk_with_mode(seed, biome, false, snapshot)
}

pub(super) fn decorate_environment_streaming_chunk(
    seed: i64,
    biome: OverworldBiome,
    snapshot: &mut ChunkSnapshot,
) -> Result<(), NormalRegionError> {
    decorate_streaming_chunk_with_mode(seed, biome, true, snapshot)
}

pub(super) fn decorate_full_overworld_w1_chunk(
    seed: i64,
    biomes: &ChunkBiomeGrid,
    snapshot: &mut ChunkSnapshot,
) -> Result<(), NormalRegionError> {
    let mut column_top: [Option<(i32, BlockState)>; 256] = [None; 256];
    let mut column_surface: [Option<(i32, BlockState)>; 256] = [None; 256];
    let mut column_solid_floor: [Option<(i32, BlockState)>; 256] = [None; 256];
    let mut column_water_top: [Option<i32>; 256] = [None; 256];
    for &(cell, state) in &snapshot.entries {
        if state == AIR {
            continue;
        }
        let idx = usize::from(cell.z) * 16 + usize::from(cell.x);
        if column_top[idx].is_none_or(|(prev_y, _)| cell.y > prev_y) {
            column_top[idx] = Some((cell.y, state));
        }
        if state == WATER {
            if column_water_top[idx].is_none_or(|prev_y| cell.y > prev_y) {
                column_water_top[idx] = Some(cell.y);
            }
        } else {
            if column_solid_floor[idx].is_none_or(|(prev_y, _)| cell.y > prev_y) {
                column_solid_floor[idx] = Some((cell.y, state));
            }
            if state != SNOW_LAYER && column_surface[idx].is_none_or(|(prev_y, _)| cell.y > prev_y)
            {
                column_surface[idx] = Some((cell.y, state));
            }
        }
    }

    let mut random = Xoroshiro128PlusPlus::from_seed(seed);
    let tree_rng = PositionalXoroshiro::fork_from(&mut random);
    let cover_rng = PositionalXoroshiro::fork_from(&mut random);
    let water_rng = PositionalXoroshiro::fork_from(&mut random);

    let mut tree_candidates = Vec::new();
    let mut ground_candidates = Vec::new();
    let mut bamboo_candidates = Vec::new();
    let mut arid_candidates = Vec::new();
    let mut shoreline_candidates = Vec::new();
    let mut lilypad_candidates = Vec::new();
    let mut underwater_candidates = Vec::new();
    tree_candidates
        .try_reserve_exact(256)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    ground_candidates
        .try_reserve_exact(256)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;

    let chunk_x = snapshot.position.x * 16;
    let chunk_z = snapshot.position.z * 16;

    for z in 0..16_u8 {
        for x in 0..16_u8 {
            let idx = usize::from(z) * 16 + usize::from(x);
            let biome = biomes.surface_at(x, z);
            let wx = chunk_x + i32::from(x);
            let wz = chunk_z + i32::from(z);

            if let Some(water_y) = column_water_top[idx]
                && water_y == 62
            {
                let top_is_water = column_top[idx] == Some((62, WATER));
                if top_is_water
                    && matches!(biome, FullOverworldBiome::MangroveSwamp)
                    && column_solid_floor[idx].is_some_and(|(sy, _)| (58..=61).contains(&sy))
                    && (3..=12).contains(&x)
                    && (3..=12).contains(&z)
                {
                    let base = BlockPos {
                        x: wx,
                        y: 63,
                        z: wz,
                    };
                    let rank = tree_rng.at(base.x, base.y, base.z).next_u64();
                    tree_candidates.push((rank, biome, base, x, z));
                }
                if top_is_water
                    && matches!(
                        biome,
                        FullOverworldBiome::Swamp | FullOverworldBiome::MangroveSwamp
                    )
                {
                    lilypad_candidates.push((
                        biome,
                        BlockPos {
                            x: wx,
                            y: 63,
                            z: wz,
                        },
                    ));
                }
                if let Some((floor_y, floor_state)) = column_solid_floor[idx]
                    && (20..=60).contains(&floor_y)
                    && (floor_state == SAND
                        || floor_state == GRAVEL
                        || floor_state == DIRT
                        || floor_state == CLAY
                        || floor_state == STONE)
                    && matches!(
                        biome,
                        FullOverworldBiome::River
                            | FullOverworldBiome::WarmOcean
                            | FullOverworldBiome::LukewarmOcean
                            | FullOverworldBiome::DeepLukewarmOcean
                            | FullOverworldBiome::Ocean
                            | FullOverworldBiome::DeepOcean
                            | FullOverworldBiome::ColdOcean
                            | FullOverworldBiome::DeepColdOcean
                    )
                {
                    underwater_candidates.push((biome, x, z, wx, floor_y, wz));
                }
            }

            let Some((surf_y, surf_state)) = column_surface[idx] else {
                continue;
            };
            if !(62..280).contains(&surf_y) {
                continue;
            }
            let base = BlockPos {
                x: wx,
                y: surf_y + 1,
                z: wz,
            };

            if surf_y == 62
                && !biome.is_frozen()
                && (surf_state == GRASS
                    || surf_state == DIRT
                    || surf_state == SAND
                    || surf_state == RED_SAND
                    || surf_state == MUD)
            {
                let has_water_neighbor = [
                    (x.wrapping_sub(1), z),
                    (x + 1, z),
                    (x, z.wrapping_sub(1)),
                    (x, z + 1),
                ]
                .into_iter()
                .any(|(nx, nz)| {
                    nx < 16
                        && nz < 16
                        && column_water_top[usize::from(nz) * 16 + usize::from(nx)] == Some(62)
                });
                if has_water_neighbor {
                    shoreline_candidates.push(base);
                }
            }

            if matches!(
                biome,
                FullOverworldBiome::Desert
                    | FullOverworldBiome::Badlands
                    | FullOverworldBiome::ErodedBadlands
                    | FullOverworldBiome::WoodedBadlands
            ) && (surf_state == SAND || surf_state == RED_SAND || surf_state == COARSE_DIRT)
            {
                arid_candidates.push((biome, x, z, surf_state, base));
            }

            if !w3_allows_vegetation(biome) {
                continue;
            }
            let valid_tree_floor = surf_state == GRASS
                || surf_state == PODZOL
                || surf_state == DIRT
                || surf_state == COARSE_DIRT
                || surf_state == MUD
                || surf_state == ROOTED_DIRT
                || (biome == FullOverworldBiome::Grove && surf_state == SNOW_BLOCK);
            if !valid_tree_floor {
                continue;
            }
            let rank = tree_rng.at(base.x, base.y, base.z).next_u64();
            if surf_state == GRASS
                || surf_state == PODZOL
                || surf_state == MUD
                || surf_state == COARSE_DIRT
            {
                ground_candidates.push((biome, surf_state, base));
            }
            if matches!(
                biome,
                FullOverworldBiome::BambooJungle | FullOverworldBiome::Jungle
            ) && (surf_state == GRASS || surf_state == PODZOL || surf_state == DIRT)
            {
                bamboo_candidates.push((biome, base));
            }
            if (2..=13).contains(&x) && (2..=13).contains(&z) {
                tree_candidates.push((rank, biome, base, x, z));
            }
        }
    }

    tree_candidates.sort_unstable_by_key(|&(rank, _, base, _, _)| (rank, base.x, base.y, base.z));
    let mut edits = BTreeMap::new();
    let mut trunks = Vec::<BlockPos>::new();
    let center_biome = biomes.surface_at(8, 8);
    let chunk_max_trees = w3_chunk_max_trees(center_biome);
    let min_spacing = w3_chunk_tree_spacing(center_biome);

    for (rank, biome, base, lx, lz) in tree_candidates {
        if trunks.len() >= chunk_max_trees {
            break;
        }
        let max_for_col = w3_chunk_max_trees(biome);
        if max_for_col == 0 {
            continue;
        }
        if trunks
            .iter()
            .any(|trunk| trunk.x.abs_diff(base.x).max(trunk.z.abs_diff(base.z)) < min_spacing)
        {
            continue;
        }
        let lush_here = if matches!(
            biome,
            FullOverworldBiome::Forest
                | FullOverworldBiome::BirchForest
                | FullOverworldBiome::Plains
                | FullOverworldBiome::Meadow
        ) && rank % 4 == 0
        {
            biomes.biome_wire_id_at(lx, 0, lz) == FullOverworldBiome::LushCaves.wire_id()
        } else {
            false
        };
        let kind = w3_tree_kind(biome, lush_here, rank);
        let needs_wide_margin = matches!(
            kind,
            TreeKind::Jungle
                | TreeKind::Acacia
                | TreeKind::DarkOak
                | TreeKind::PaleOak
                | TreeKind::Cherry
                | TreeKind::Mangrove
        );
        if needs_wide_margin && (!(3..=12).contains(&lx) || !(3..=12).contains(&lz)) {
            continue;
        }
        if stage_w3_biome_tree(
            snapshot,
            &column_top,
            &column_solid_floor,
            &mut edits,
            base,
            rank,
            kind,
        ) {
            trunks.push(base);
        }
    }

    // 1. Bamboo stalks in Bamboo Jungle & Jungle.
    for (biome, base) in bamboo_candidates {
        let roll = uniform_roll(cover_rng, base.x, base.y, base.z);
        let divisor = if biome == FullOverworldBiome::BambooJungle {
            5
        } else {
            28
        };
        if !roll.is_multiple_of(divisor) {
            continue;
        }
        let height = 4 + ((roll >> 8) % 6) as i32;
        let can_grow = (0..height).all(|dy| {
            fast_is_air(
                snapshot,
                &column_top,
                &edits,
                BlockPos {
                    y: base.y + dy,
                    ..base
                },
            )
        });
        if can_grow {
            for dy in 0..height {
                edits.insert(
                    BlockPos {
                        y: base.y + dy,
                        ..base
                    },
                    BAMBOO,
                );
            }
        }
    }

    // 2. Cactus & Dead Bush in arid biomes (checking vanilla cardinal clearance for cactus).
    for (biome, lx, lz, surf_state, base) in arid_candidates {
        let roll = uniform_roll(cover_rng, base.x, base.y, base.z);
        if !fast_is_air(snapshot, &column_top, &edits, base) {
            continue;
        }
        if (surf_state == SAND || surf_state == RED_SAND)
            && (1..=14).contains(&lx)
            && (1..=14).contains(&lz)
            && base.y >= 64
            && roll.is_multiple_of(48)
        {
            let height = 1 + ((roll >> 8) % 3) as i32;
            let clear = (0..height).all(|dy| {
                let y = base.y + dy;
                [
                    (base.x, z_off(base.z, 0)),
                    (base.x - 1, base.z),
                    (base.x + 1, base.z),
                    (base.x, base.z - 1),
                    (base.x, base.z + 1),
                ]
                .into_iter()
                .all(|(cx, cz)| {
                    fast_is_air(snapshot, &column_top, &edits, BlockPos { x: cx, y, z: cz })
                })
            });
            if clear {
                for dy in 0..height {
                    edits.insert(
                        BlockPos {
                            y: base.y + dy,
                            ..base
                        },
                        CACTUS,
                    );
                }
                continue;
            }
        }
        let dead_bush_mod = if biome == FullOverworldBiome::Desert {
            28
        } else {
            24
        };
        if roll % dead_bush_mod == 1 {
            edits.insert(base, DEAD_BUSH);
        }
    }

    // 3. Shoreline Sugar Cane adjacent to y=62 water.
    for base in shoreline_candidates {
        let roll = uniform_roll(cover_rng, base.x, base.y, base.z);
        if !roll.is_multiple_of(9) {
            continue;
        }
        let height = 1 + ((roll >> 8) % 3) as i32;
        if (0..height).all(|dy| {
            fast_is_air(
                snapshot,
                &column_top,
                &edits,
                BlockPos {
                    y: base.y + dy,
                    ..base
                },
            )
        }) {
            for dy in 0..height {
                edits.insert(
                    BlockPos {
                        y: base.y + dy,
                        ..base
                    },
                    SUGAR_CANE,
                );
            }
        }
    }

    // 4. Swamp Lily Pads floating on y=62 water.
    for (_biome, base) in lilypad_candidates {
        let roll = uniform_roll(cover_rng, base.x, base.y, base.z);
        if roll.is_multiple_of(14) && fast_is_air(snapshot, &column_top, &edits, base) {
            edits.insert(base, LILY_PAD);
        }
    }

    // 5. Biome-specific ground cover (ferns, tall grass, sunflowers, pink petals, mushrooms, flowers).
    for (biome, surf_state, base) in ground_candidates {
        if w3_is_snowy_ground_skip(biome) || !fast_is_air(snapshot, &column_top, &edits, base) {
            continue;
        }
        if (surf_state == MUD || surf_state == COARSE_DIRT)
            && !matches!(
                biome,
                FullOverworldBiome::OldGrowthPineTaiga
                    | FullOverworldBiome::OldGrowthSpruceTaiga
                    | FullOverworldBiome::MangroveSwamp
            )
        {
            continue;
        }
        let roll = uniform_roll(cover_rng, base.x, base.y, base.z);
        match w3_pick_ground_flora(biome, surf_state, roll) {
            GroundFlora::None => {}
            GroundFlora::Single(state) => {
                edits.insert(base, state);
            }
            GroundFlora::Double(lower, upper) => {
                let above = BlockPos {
                    y: base.y + 1,
                    ..base
                };
                if fast_is_air(snapshot, &column_top, &edits, above) {
                    edits.insert(base, lower);
                    edits.insert(above, upper);
                }
            }
        }
    }

    // 6. Underwater Seagrass & Kelp in Rivers and unfrozen Oceans.
    for (biome, _lx, _lz, wx, floor_y, wz) in underwater_candidates {
        let roll = uniform_roll(water_rng, wx, floor_y + 1, wz);
        let kelp_ocean = matches!(
            biome,
            FullOverworldBiome::LukewarmOcean
                | FullOverworldBiome::DeepLukewarmOcean
                | FullOverworldBiome::Ocean
                | FullOverworldBiome::DeepOcean
                | FullOverworldBiome::ColdOcean
                | FullOverworldBiome::DeepColdOcean
        );
        let want_kelp = kelp_ocean && floor_y <= 58 && roll.is_multiple_of(18);
        let want_seagrass = !want_kelp && roll.is_multiple_of(7);
        if !want_kelp && !want_seagrass {
            continue;
        }
        let start = BlockPos {
            x: wx,
            y: floor_y + 1,
            z: wz,
        };
        if edits.contains_key(&start) || fast_block_at(snapshot, &column_top, start) != Some(WATER)
        {
            continue;
        }
        if want_kelp {
            let max_top = (floor_y + 2 + ((roll >> 8) % 6) as i32).min(61);
            let mut top_y = floor_y + 1;
            for yy in (floor_y + 2)..=max_top {
                let pos = BlockPos {
                    x: wx,
                    y: yy,
                    z: wz,
                };
                if edits.contains_key(&pos)
                    || fast_block_at(snapshot, &column_top, pos) != Some(WATER)
                {
                    break;
                }
                top_y = yy;
            }
            for yy in (floor_y + 1)..top_y {
                edits.insert(
                    BlockPos {
                        x: wx,
                        y: yy,
                        z: wz,
                    },
                    KELP_PLANT,
                );
            }
            edits.insert(
                BlockPos {
                    x: wx,
                    y: top_y,
                    z: wz,
                },
                KELP,
            );
        } else {
            edits.insert(start, SEAGRASS);
        }
    }

    apply_w3_chunk_edits(snapshot, &edits)
}

#[inline]
fn uniform_roll(rng: PositionalXoroshiro, x: i32, y: i32, z: i32) -> u64 {
    let mut stream = rng.at(x, y, z);
    let _ = stream.next_u64();
    stream.next_u64()
}

#[inline]
const fn z_off(z: i32, delta: i32) -> i32 {
    z + delta
}

#[derive(Clone, Copy)]
enum GroundFlora {
    None,
    Single(BlockState),
    Double(BlockState, BlockState),
}

fn w3_is_snowy_ground_skip(biome: FullOverworldBiome) -> bool {
    matches!(
        biome,
        FullOverworldBiome::SnowyPlains
            | FullOverworldBiome::SnowyTaiga
            | FullOverworldBiome::Grove
            | FullOverworldBiome::SnowySlopes
            | FullOverworldBiome::FrozenPeaks
            | FullOverworldBiome::IceSpikes
    )
}

fn w3_pick_ground_flora(
    biome: FullOverworldBiome,
    surf_state: BlockState,
    roll: u64,
) -> GroundFlora {
    match biome {
        FullOverworldBiome::SunflowerPlains => match roll % 24 {
            0..=2 => GroundFlora::Double(SUNFLOWER_LOWER, SUNFLOWER_UPPER),
            3..=4 => GroundFlora::Double(TALL_GRASS_LOWER, TALL_GRASS_UPPER),
            5..=9 => GroundFlora::Single(SHORT_GRASS),
            10 => GroundFlora::Single(DANDELION),
            _ => GroundFlora::None,
        },
        FullOverworldBiome::FlowerForest => match roll % 20 {
            0..=2 => GroundFlora::Single(SHORT_GRASS),
            3 => GroundFlora::Double(TALL_GRASS_LOWER, TALL_GRASS_UPPER),
            4 => GroundFlora::Single(DANDELION),
            5 => GroundFlora::Single(POPPY),
            6 => GroundFlora::Single(ALLIUM),
            7 => GroundFlora::Single(AZURE_BLUET),
            8 => GroundFlora::Single(RED_TULIP),
            9 => GroundFlora::Single(OXEYE_DAISY),
            10 => GroundFlora::Single(CORNFLOWER),
            _ => GroundFlora::None,
        },
        FullOverworldBiome::CherryGrove => match roll % 12 {
            0..=3 => GroundFlora::Single(PINK_PETALS),
            4..=5 => GroundFlora::Single(SHORT_GRASS),
            _ => GroundFlora::None,
        },
        FullOverworldBiome::Swamp | FullOverworldBiome::MangroveSwamp => match roll % 20 {
            0 => GroundFlora::Single(BLUE_ORCHID),
            1 => GroundFlora::Single(BROWN_MUSHROOM),
            2 => GroundFlora::Single(RED_MUSHROOM),
            3 if biome == FullOverworldBiome::Swamp => GroundFlora::Single(DEAD_BUSH),
            4..=6 if surf_state == GRASS => GroundFlora::Single(SHORT_GRASS),
            _ => GroundFlora::None,
        },
        FullOverworldBiome::Meadow => match roll % 20 {
            0..=3 => GroundFlora::Single(SHORT_GRASS),
            4 => GroundFlora::Double(TALL_GRASS_LOWER, TALL_GRASS_UPPER),
            5 => GroundFlora::Single(DANDELION),
            6 => GroundFlora::Single(ALLIUM),
            7 => GroundFlora::Single(AZURE_BLUET),
            8 => GroundFlora::Single(OXEYE_DAISY),
            9 => GroundFlora::Single(CORNFLOWER),
            _ => GroundFlora::None,
        },
        FullOverworldBiome::Taiga
        | FullOverworldBiome::OldGrowthPineTaiga
        | FullOverworldBiome::OldGrowthSpruceTaiga => match roll % 24 {
            0..=2 => GroundFlora::Single(FERN),
            3..=4 if surf_state != COARSE_DIRT => GroundFlora::Single(SHORT_GRASS),
            5 => GroundFlora::Single(BROWN_MUSHROOM),
            6 => GroundFlora::Single(RED_MUSHROOM),
            7 if biome == FullOverworldBiome::OldGrowthPineTaiga => GroundFlora::Single(DEAD_BUSH),
            _ => GroundFlora::None,
        },
        FullOverworldBiome::Jungle
        | FullOverworldBiome::SparseJungle
        | FullOverworldBiome::BambooJungle => match roll % 16 {
            0..=1 => GroundFlora::Single(FERN),
            2 => GroundFlora::Double(TALL_GRASS_LOWER, TALL_GRASS_UPPER),
            3..=5 => GroundFlora::Single(SHORT_GRASS),
            _ => GroundFlora::None,
        },
        FullOverworldBiome::DarkForest | FullOverworldBiome::PaleGarden => match roll % 20 {
            0 => GroundFlora::Single(BROWN_MUSHROOM),
            1 => GroundFlora::Single(RED_MUSHROOM),
            2..=4 => GroundFlora::Single(SHORT_GRASS),
            _ => GroundFlora::None,
        },
        FullOverworldBiome::MushroomFields => match roll % 24 {
            0..=1 => GroundFlora::Single(BROWN_MUSHROOM),
            2..=3 => GroundFlora::Single(RED_MUSHROOM),
            _ => GroundFlora::None,
        },
        FullOverworldBiome::Plains
        | FullOverworldBiome::Savanna
        | FullOverworldBiome::SavannaPlateau
        | FullOverworldBiome::WindsweptSavanna => match roll % 24 {
            0..=3 => GroundFlora::Single(SHORT_GRASS),
            4 => GroundFlora::Double(TALL_GRASS_LOWER, TALL_GRASS_UPPER),
            5 if biome == FullOverworldBiome::Plains => GroundFlora::Single(CORNFLOWER),
            6 if biome == FullOverworldBiome::Plains => GroundFlora::Single(AZURE_BLUET),
            7 => GroundFlora::Single(DANDELION),
            8 if biome == FullOverworldBiome::Plains => GroundFlora::Single(POPPY),
            _ => GroundFlora::None,
        },
        _ if w3_allows_vegetation(biome) => match roll % 24 {
            0..=2 => GroundFlora::Single(SHORT_GRASS),
            3 => GroundFlora::Single(DANDELION),
            4 => GroundFlora::Single(POPPY),
            _ => GroundFlora::None,
        },
        _ => GroundFlora::None,
    }
}

fn w3_allows_vegetation(biome: FullOverworldBiome) -> bool {
    !matches!(
        biome,
        FullOverworldBiome::Desert
            | FullOverworldBiome::Badlands
            | FullOverworldBiome::ErodedBadlands
            | FullOverworldBiome::Beach
            | FullOverworldBiome::SnowyBeach
            | FullOverworldBiome::StonyShore
            | FullOverworldBiome::River
            | FullOverworldBiome::FrozenRiver
            | FullOverworldBiome::WarmOcean
            | FullOverworldBiome::LukewarmOcean
            | FullOverworldBiome::DeepLukewarmOcean
            | FullOverworldBiome::Ocean
            | FullOverworldBiome::DeepOcean
            | FullOverworldBiome::ColdOcean
            | FullOverworldBiome::DeepColdOcean
            | FullOverworldBiome::FrozenOcean
            | FullOverworldBiome::DeepFrozenOcean
            | FullOverworldBiome::IceSpikes
            | FullOverworldBiome::JaggedPeaks
            | FullOverworldBiome::StonyPeaks
            | FullOverworldBiome::FrozenPeaks
            | FullOverworldBiome::SnowySlopes
    )
}

fn w3_chunk_max_trees(biome: FullOverworldBiome) -> usize {
    match biome {
        FullOverworldBiome::Forest
        | FullOverworldBiome::BirchForest
        | FullOverworldBiome::OldGrowthBirchForest
        | FullOverworldBiome::Taiga
        | FullOverworldBiome::SnowyTaiga
        | FullOverworldBiome::OldGrowthPineTaiga
        | FullOverworldBiome::OldGrowthSpruceTaiga
        | FullOverworldBiome::Grove => 5,
        FullOverworldBiome::Jungle
        | FullOverworldBiome::BambooJungle
        | FullOverworldBiome::DarkForest
        | FullOverworldBiome::PaleGarden => 5,
        FullOverworldBiome::FlowerForest | FullOverworldBiome::DappledForest => 4,
        FullOverworldBiome::MangroveSwamp => 4,
        FullOverworldBiome::Swamp
        | FullOverworldBiome::CherryGrove
        | FullOverworldBiome::WindsweptForest
        | FullOverworldBiome::MushroomFields => 3,
        FullOverworldBiome::Savanna
        | FullOverworldBiome::SavannaPlateau
        | FullOverworldBiome::WindsweptSavanna
        | FullOverworldBiome::SparseJungle => 2,
        FullOverworldBiome::Plains
        | FullOverworldBiome::SunflowerPlains
        | FullOverworldBiome::Meadow
        | FullOverworldBiome::WindsweptHills
        | FullOverworldBiome::WindsweptGravellyHills
        | FullOverworldBiome::WoodedBadlands
        | FullOverworldBiome::SnowyPlains => 1,
        _ => 0,
    }
}

fn w3_chunk_tree_spacing(biome: FullOverworldBiome) -> u32 {
    match w3_chunk_max_trees(biome) {
        5.. => 4,
        2..=4 => 5,
        _ => 6,
    }
}

fn w3_tree_kind(biome: FullOverworldBiome, lush_here: bool, rank: u64) -> TreeKind {
    if lush_here {
        return TreeKind::Azalea;
    }
    match biome {
        FullOverworldBiome::BirchForest | FullOverworldBiome::OldGrowthBirchForest => {
            TreeKind::Birch
        }
        FullOverworldBiome::Taiga
        | FullOverworldBiome::SnowyTaiga
        | FullOverworldBiome::OldGrowthPineTaiga
        | FullOverworldBiome::OldGrowthSpruceTaiga
        | FullOverworldBiome::Grove
        | FullOverworldBiome::SnowyPlains
        | FullOverworldBiome::WindsweptHills
        | FullOverworldBiome::WindsweptGravellyHills => TreeKind::Spruce,
        FullOverworldBiome::Savanna
        | FullOverworldBiome::SavannaPlateau
        | FullOverworldBiome::WindsweptSavanna => TreeKind::Acacia,
        FullOverworldBiome::Jungle
        | FullOverworldBiome::SparseJungle
        | FullOverworldBiome::BambooJungle => TreeKind::Jungle,
        FullOverworldBiome::DarkForest => match rank % 10 {
            0..=7 => TreeKind::DarkOak,
            8 => TreeKind::GiantRedMushroom,
            _ => TreeKind::GiantBrownMushroom,
        },
        FullOverworldBiome::PaleGarden => TreeKind::PaleOak,
        FullOverworldBiome::CherryGrove => TreeKind::Cherry,
        FullOverworldBiome::MangroveSwamp => TreeKind::Mangrove,
        FullOverworldBiome::Swamp => TreeKind::SwampOak,
        FullOverworldBiome::MushroomFields => {
            if rank.is_multiple_of(2) {
                TreeKind::GiantRedMushroom
            } else {
                TreeKind::GiantBrownMushroom
            }
        }
        FullOverworldBiome::Forest
        | FullOverworldBiome::FlowerForest
        | FullOverworldBiome::DappledForest
        | FullOverworldBiome::WindsweptForest => match rank % 20 {
            0..=9 => TreeKind::Oak,
            10..=17 => TreeKind::Birch,
            _ => TreeKind::Spruce,
        },
        FullOverworldBiome::Meadow => {
            if rank % 5 < 3 {
                TreeKind::Birch
            } else {
                TreeKind::Oak
            }
        }
        _ => TreeKind::Oak,
    }
}

fn fast_block_at(
    snapshot: &ChunkSnapshot,
    column_top: &[Option<(i32, BlockState)>; 256],
    pos: BlockPos,
) -> Option<BlockState> {
    if !(-64..320).contains(&pos.y) || chunk_position(pos) != snapshot.position {
        return None;
    }
    let cell = local_position(pos);
    let idx = usize::from(cell.z) * 16 + usize::from(cell.x);
    if column_top[idx].is_none_or(|(ty, _)| pos.y > ty) {
        return Some(AIR);
    }
    Some(
        snapshot
            .entries
            .binary_search_by_key(&cell, |&(p, _)| p)
            .map_or(snapshot.default_state, |i| snapshot.entries[i].1),
    )
}

fn fast_is_air(
    snapshot: &ChunkSnapshot,
    column_top: &[Option<(i32, BlockState)>; 256],
    edits: &BTreeMap<BlockPos, BlockState>,
    pos: BlockPos,
) -> bool {
    if edits.contains_key(&pos) {
        return false;
    }
    matches!(fast_block_at(snapshot, column_top, pos), Some(s) if s == AIR)
}

fn fast_is_tree_clear(
    snapshot: &ChunkSnapshot,
    column_top: &[Option<(i32, BlockState)>; 256],
    edits: &BTreeMap<BlockPos, BlockState>,
    pos: BlockPos,
) -> bool {
    if edits.contains_key(&pos) {
        return false;
    }
    matches!(
        fast_block_at(snapshot, column_top, pos),
        Some(s) if s == AIR || s == SNOW_LAYER
    )
}

fn apply_w3_chunk_edits(
    snapshot: &mut ChunkSnapshot,
    edits: &BTreeMap<BlockPos, BlockState>,
) -> Result<(), NormalRegionError> {
    let chunk = snapshot.position;
    if !snapshot.entries.windows(2).all(|w| w[0].0 < w[1].0) {
        snapshot.entries.sort_unstable_by_key(|&(pos, _)| pos);
    }
    let mut insertions = Vec::new();
    for (&pos, &state) in edits {
        if chunk_position(pos) != chunk {
            continue;
        }
        let local = local_position(pos);
        if let Ok(idx) = snapshot.entries.binary_search_by_key(&local, |&(p, _)| p) {
            snapshot.entries[idx].1 = state;
        } else {
            insertions.push((local, state));
        }
    }
    if !insertions.is_empty() {
        snapshot
            .entries
            .try_reserve_exact(insertions.len())
            .map_err(|_| NormalRegionError::AllocationCapacity)?;
        snapshot.entries.extend(insertions);
        snapshot.entries.sort_unstable_by_key(|&(pos, _)| pos);
    }
    Ok(())
}

fn decorate_streaming_chunk_with_mode(
    seed: i64,
    biome: OverworldBiome,
    environment_pack: bool,
    snapshot: &mut ChunkSnapshot,
) -> Result<(), NormalRegionError> {
    let (maximum_trees, spacing, grass_divisor) = match biome {
        OverworldBiome::Forest => (5, 4, 8),
        OverworldBiome::Plains => (2, 5, 10),
        OverworldBiome::Meadow => (1, 6, 5),
        OverworldBiome::RockyPeaks => {
            if environment_pack {
                (2, 6, 16)
            } else {
                (0, 1, 16)
            }
        }
    };
    let mut random = Xoroshiro128PlusPlus::from_seed(seed);
    let oak = PositionalXoroshiro::fork_from(&mut random);
    let cover = PositionalXoroshiro::fork_from(&mut random);
    let mut candidates = Vec::new();
    candidates
        .try_reserve_exact(256)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    for &(cell, state) in &snapshot.entries {
        if state == GRASS {
            let base = BlockPos {
                x: snapshot.position.x * 16 + i32::from(cell.x),
                y: cell.y + 1,
                z: snapshot.position.z * 16 + i32::from(cell.z),
            };
            let rank = oak.at(base.x, base.y, base.z).next_u64();
            candidates.push((rank, base, cell));
        }
    }
    candidates.sort_unstable();

    let mut edits = BTreeMap::new();
    if maximum_trees > 0 {
        let mut trunks = Vec::<BlockPos>::with_capacity(maximum_trees);
        for &(rank, base, cell) in &candidates {
            if trunks.len() == maximum_trees {
                break;
            }
            if !(2..=13).contains(&cell.x)
                || !(2..=13).contains(&cell.z)
                || trunks
                    .iter()
                    .any(|trunk| trunk.x.abs_diff(base.x).max(trunk.z.abs_diff(base.z)) < spacing)
            {
                continue;
            }
            let kind = if environment_pack {
                select_biome_tree(biome, rank)
            } else {
                TreeKind::Oak
            };
            if stage_biome_tree(
                core::slice::from_ref(snapshot),
                &mut edits,
                base,
                rank,
                kind,
            ) {
                trunks.push(base);
            }
        }
    }
    for &(_, base, _) in &candidates {
        if terrain(core::slice::from_ref(snapshot), base) != Some(AIR) || edits.contains_key(&base)
        {
            continue;
        }
        let roll = cover.at(base.x, base.y, base.z).next_u64();
        if roll.is_multiple_of(grass_divisor) {
            edits.insert(base, SHORT_GRASS);
        } else if environment_pack {
            let (dandelion_mod, poppy_mod) = match biome {
                OverworldBiome::Meadow => (10_u64, 12_u64),
                OverworldBiome::Forest => (24_u64, 24_u64),
                OverworldBiome::Plains => (28_u64, 36_u64),
                OverworldBiome::RockyPeaks => (32_u64, 40_u64),
            };
            if roll % dandelion_mod == 1 {
                edits.insert(base, DANDELION);
            } else if roll % poppy_mod == 2 {
                edits.insert(base, POPPY);
            }
        }
    }
    apply_chunk_edits(snapshot, &edits)
}

fn select_biome_tree(biome: OverworldBiome, rank: u64) -> TreeKind {
    match biome {
        OverworldBiome::Plains => {
            if rank.is_multiple_of(4) {
                TreeKind::Birch
            } else {
                TreeKind::Oak
            }
        }
        OverworldBiome::Forest => match rank % 20 {
            0..=8 => TreeKind::Oak,
            9..=16 => TreeKind::Birch,
            _ => TreeKind::Spruce,
        },
        OverworldBiome::Meadow => {
            if rank % 5 < 3 {
                TreeKind::Birch
            } else {
                TreeKind::Oak
            }
        }
        OverworldBiome::RockyPeaks => TreeKind::Spruce,
    }
}

fn apply_chunk_edits(
    snapshot: &mut ChunkSnapshot,
    edits: &BTreeMap<BlockPos, BlockState>,
) -> Result<(), NormalRegionError> {
    let chunk = snapshot.position;
    let local_edits = || {
        edits
            .iter()
            .filter(|(pos, _)| chunk_position(**pos) == chunk)
    };
    snapshot
        .entries
        .try_reserve_exact(local_edits().count())
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    snapshot
        .entries
        .extend(local_edits().map(|(&pos, &state)| (local_position(pos), state)));
    snapshot.entries.sort_unstable_by_key(|&(pos, _)| pos);
    Ok(())
}

fn stage_tree(
    snapshots: &[ChunkSnapshot],
    edits: &mut BTreeMap<BlockPos, BlockState>,
    base: BlockPos,
    height: i32,
) -> bool {
    stage_rounded_tree(snapshots, edits, base, height, OAK_LOG, OAK_LEAVES)
}

fn stage_biome_tree(
    snapshots: &[ChunkSnapshot],
    edits: &mut BTreeMap<BlockPos, BlockState>,
    base: BlockPos,
    rank: u64,
    kind: TreeKind,
) -> bool {
    match kind {
        TreeKind::Oak => stage_rounded_tree(
            snapshots,
            edits,
            base,
            4 + (rank % 2) as i32,
            OAK_LOG,
            OAK_LEAVES,
        ),
        TreeKind::Birch => stage_rounded_tree(
            snapshots,
            edits,
            base,
            5 + (rank % 3) as i32,
            BIRCH_LOG,
            BIRCH_LEAVES,
        ),
        TreeKind::Spruce => stage_spruce_tree(snapshots, edits, base, 6 + (rank % 3) as i32),
        _ => false,
    }
}

fn commit_w3_tree(
    snapshot: &ChunkSnapshot,
    column_top: &[Option<(i32, BlockState)>; 256],
    edits: &mut BTreeMap<BlockPos, BlockState>,
    tree: &[(BlockPos, BlockState)],
) -> bool {
    if tree
        .iter()
        .any(|&(pos, _)| !fast_is_tree_clear(snapshot, column_top, edits, pos))
    {
        return false;
    }
    edits.extend(tree.iter().copied());
    true
}

fn append_hanging_vines(
    snapshot: &ChunkSnapshot,
    column_top: &[Option<(i32, BlockState)>; 256],
    edits: &mut BTreeMap<BlockPos, BlockState>,
    anchors: &[(BlockPos, BlockState, i32)],
) {
    for &(start, vine, len) in anchors {
        for dy in 0..len {
            let pos = BlockPos {
                y: start.y - dy,
                ..start
            };
            if !fast_is_tree_clear(snapshot, column_top, edits, pos) {
                break;
            }
            edits.insert(pos, vine);
        }
    }
}

fn stage_w3_biome_tree(
    snapshot: &ChunkSnapshot,
    column_top: &[Option<(i32, BlockState)>; 256],
    column_solid_floor: &[Option<(i32, BlockState)>; 256],
    edits: &mut BTreeMap<BlockPos, BlockState>,
    base: BlockPos,
    rank: u64,
    kind: TreeKind,
) -> bool {
    match kind {
        TreeKind::Oak => {
            let height = 4 + (rank % 2) as i32;
            let mut tree = Vec::with_capacity(96);
            push_rounded_tree_cells(base, height, OAK_LOG, OAK_LEAVES, &mut tree);
            commit_w3_tree(snapshot, column_top, edits, &tree)
        }
        TreeKind::Birch => {
            let height = 5 + (rank % 3) as i32;
            let mut tree = Vec::with_capacity(96);
            push_rounded_tree_cells(base, height, BIRCH_LOG, BIRCH_LEAVES, &mut tree);
            commit_w3_tree(snapshot, column_top, edits, &tree)
        }
        TreeKind::Spruce => {
            let height = 6 + (rank % 3) as i32;
            let mut tree = Vec::with_capacity(96);
            for dy in 0..height {
                tree.push((
                    BlockPos {
                        y: base.y + dy,
                        ..base
                    },
                    SPRUCE_LOG,
                ));
            }
            tree.push((
                BlockPos {
                    y: base.y + height + 1,
                    ..base
                },
                SPRUCE_LEAVES,
            ));
            for dy in 2..=height {
                let from_top = height - dy;
                let radius: i32 = match from_top {
                    0 | 2 => 1,
                    _ => 2,
                };
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        if dx.abs() + dz.abs() > radius + 1 || (dx == 0 && dz == 0 && dy < height) {
                            continue;
                        }
                        tree.push((
                            BlockPos {
                                x: base.x + dx,
                                y: base.y + dy,
                                z: base.z + dz,
                            },
                            SPRUCE_LEAVES,
                        ));
                    }
                }
            }
            commit_w3_tree(snapshot, column_top, edits, &tree)
        }
        TreeKind::Jungle => {
            let height = 6 + (rank % 5) as i32;
            let mut tree = Vec::with_capacity(140);
            for dy in 0..height {
                tree.push((
                    BlockPos {
                        y: base.y + dy,
                        ..base
                    },
                    JUNGLE_LOG,
                ));
            }
            for dy in height - 2..=height + 1 {
                let radius: i32 = if dy < height {
                    3
                } else if dy == height {
                    2
                } else {
                    1
                };
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        if dx.abs() + dz.abs() > radius + 1 || (dx == 0 && dz == 0 && dy < height) {
                            continue;
                        }
                        tree.push((
                            BlockPos {
                                x: base.x + dx,
                                y: base.y + dy,
                                z: base.z + dz,
                            },
                            JUNGLE_LEAVES,
                        ));
                    }
                }
            }
            if !commit_w3_tree(snapshot, column_top, edits, &tree) {
                return false;
            }
            let vy = base.y + height - 2;
            let vlen = 2 + ((rank >> 8) % 3) as i32;
            append_hanging_vines(
                snapshot,
                column_top,
                edits,
                &[
                    (
                        BlockPos {
                            x: base.x + 3,
                            y: vy,
                            z: base.z + 2,
                        },
                        VINE_WEST,
                        vlen,
                    ),
                    (
                        BlockPos {
                            x: base.x - 3,
                            y: vy,
                            z: base.z - 2,
                        },
                        VINE_EAST,
                        vlen,
                    ),
                    (
                        BlockPos {
                            x: base.x - 2,
                            y: vy,
                            z: base.z + 3,
                        },
                        VINE_NORTH,
                        vlen,
                    ),
                    (
                        BlockPos {
                            x: base.x + 2,
                            y: vy,
                            z: base.z - 3,
                        },
                        VINE_SOUTH,
                        vlen,
                    ),
                ],
            );
            true
        }
        TreeKind::Acacia => {
            let mut tree = Vec::with_capacity(120);
            let dirs = [(1_i32, 0_i32), (-1, 0), (0, 1), (0, -1)];
            let (ldx, ldz) = dirs[((rank >> 4) % 4) as usize];
            for dy in 0..3 {
                tree.push((
                    BlockPos {
                        y: base.y + dy,
                        ..base
                    },
                    ACACIA_LOG,
                ));
            }
            for step in 1..=2 {
                tree.push((
                    BlockPos {
                        x: base.x + ldx * step,
                        y: base.y + 2 + step,
                        z: base.z + ldz * step,
                    },
                    ACACIA_LOG,
                ));
            }
            let tip = BlockPos {
                x: base.x + ldx * 2,
                y: base.y + 5,
                z: base.z + ldz * 2,
            };
            tree.push((tip, ACACIA_LOG));
            for dx in -3..=3 {
                for dz in -3..=3 {
                    if dx * dx + dz * dz <= 10 && !(dx == 0 && dz == 0) {
                        tree.push((
                            BlockPos {
                                x: tip.x + dx,
                                y: tip.y,
                                z: tip.z + dz,
                            },
                            ACACIA_LEAVES,
                        ));
                    }
                    if dx.abs() <= 2 && dz.abs() <= 2 && dx.abs() + dz.abs() <= 2 {
                        tree.push((
                            BlockPos {
                                x: tip.x + dx,
                                y: tip.y + 1,
                                z: tip.z + dz,
                            },
                            ACACIA_LEAVES,
                        ));
                    }
                }
            }
            commit_w3_tree(snapshot, column_top, edits, &tree)
        }
        TreeKind::DarkOak | TreeKind::PaleOak => {
            let (log, leaves) = if matches!(kind, TreeKind::DarkOak) {
                (DARK_OAK_LOG, DARK_OAK_LEAVES)
            } else {
                (PALE_OAK_LOG, PALE_OAK_LEAVES)
            };
            let height = 5 + (rank % 3) as i32;
            let mut tree = Vec::with_capacity(160);
            for ox in 0..=1_i32 {
                for oz in 0..=1_i32 {
                    let cx = base.x + ox;
                    let cz = base.z + oz;
                    let lx = local_position(BlockPos { x: cx, y: 0, z: cz }).x;
                    let lz = local_position(BlockPos { x: cx, y: 0, z: cz }).z;
                    let Some((sy, _)) = column_solid_floor[usize::from(lz) * 16 + usize::from(lx)]
                    else {
                        return false;
                    };
                    if sy.abs_diff(base.y - 1) > 2 {
                        return false;
                    }
                    for y in (sy + 1)..(base.y + height) {
                        tree.push((BlockPos { x: cx, y, z: cz }, log));
                    }
                }
            }
            for dy in height - 2..=height + 1 {
                let (min_d, max_d) = if dy < height { (-2, 3) } else { (-1, 2) };
                for dx in min_d..=max_d {
                    for dz in min_d..=max_d {
                        let is_trunk =
                            (0..=1).contains(&dx) && (0..=1).contains(&dz) && dy < height;
                        let is_corner =
                            (dx == min_d || dx == max_d) && (dz == min_d || dz == max_d);
                        if is_trunk || is_corner {
                            continue;
                        }
                        tree.push((
                            BlockPos {
                                x: base.x + dx,
                                y: base.y + dy,
                                z: base.z + dz,
                            },
                            leaves,
                        ));
                    }
                }
            }
            commit_w3_tree(snapshot, column_top, edits, &tree)
        }
        TreeKind::Cherry => {
            let dirs = [(1_i32, 0_i32), (-1, 0), (0, 1), (0, -1)];
            let (ldx, ldz) = dirs[((rank >> 4) % 4) as usize];
            let mut tree = Vec::with_capacity(160);
            for dy in 0..3 {
                tree.push((
                    BlockPos {
                        y: base.y + dy,
                        ..base
                    },
                    CHERRY_LOG,
                ));
            }
            let branch = BlockPos {
                x: base.x + ldx,
                y: base.y + 3,
                z: base.z + ldz,
            };
            tree.push((branch, CHERRY_LOG));
            tree.push((
                BlockPos {
                    y: branch.y + 1,
                    ..branch
                },
                CHERRY_LOG,
            ));
            let crown_y = branch.y + 1;
            for dy in -1..=2_i32 {
                let radius: i32 = if dy <= 0 {
                    3
                } else if dy == 1 {
                    2
                } else {
                    1
                };
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        if dx.abs() + dz.abs() > radius + 1 || (dx == 0 && dz == 0 && dy <= 0) {
                            continue;
                        }
                        tree.push((
                            BlockPos {
                                x: branch.x + dx,
                                y: crown_y + dy,
                                z: branch.z + dz,
                            },
                            CHERRY_LEAVES,
                        ));
                    }
                }
            }
            commit_w3_tree(snapshot, column_top, edits, &tree)
        }
        TreeKind::Mangrove => {
            let trunk_h = 3 + (rank % 3) as i32;
            let root_top_y = base.y + 2;
            let mut tree = Vec::with_capacity(140);
            let mut roots = Vec::with_capacity(24);
            for (rdx, rdz) in [(-1_i32, 0_i32), (1, 0), (0, -1), (0, 1)] {
                let foot_x = base.x + rdx * 2;
                let foot_z = base.z + rdz * 2;
                let lx = local_position(BlockPos {
                    x: foot_x,
                    y: 0,
                    z: foot_z,
                })
                .x;
                let lz = local_position(BlockPos {
                    x: foot_x,
                    y: 0,
                    z: foot_z,
                })
                .z;
                let Some((sy, _)) = column_solid_floor[usize::from(lz) * 16 + usize::from(lx)]
                else {
                    return false;
                };
                if sy < base.y - 5 || sy >= root_top_y {
                    return false;
                }
                roots.push((
                    BlockPos {
                        x: base.x + rdx,
                        y: root_top_y,
                        z: base.z + rdz,
                    },
                    MANGROVE_ROOTS,
                ));
                for y in (sy + 1)..=root_top_y {
                    let pos = BlockPos {
                        x: foot_x,
                        y,
                        z: foot_z,
                    };
                    if edits.contains_key(&pos)
                        || !matches!(
                            fast_block_at(snapshot, column_top, pos),
                            Some(s) if s == AIR || s == WATER
                        )
                    {
                        return false;
                    }
                    roots.push((pos, MANGROVE_ROOTS));
                }
            }
            for dy in 0..trunk_h {
                tree.push((
                    BlockPos {
                        y: root_top_y + dy,
                        ..base
                    },
                    MANGROVE_LOG,
                ));
            }
            let top_y = root_top_y + trunk_h;
            for dy in -1..=2_i32 {
                let radius: i32 = if dy <= 0 {
                    3
                } else if dy == 1 {
                    2
                } else {
                    1
                };
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        if dx.abs() + dz.abs() > radius + 1 || (dx == 0 && dz == 0 && dy < 0) {
                            continue;
                        }
                        tree.push((
                            BlockPos {
                                x: base.x + dx,
                                y: top_y + dy,
                                z: base.z + dz,
                            },
                            MANGROVE_LEAVES,
                        ));
                    }
                }
            }
            if !commit_w3_tree(snapshot, column_top, edits, &tree) {
                return false;
            }
            edits.extend(roots);
            append_hanging_vines(
                snapshot,
                column_top,
                edits,
                &[
                    (
                        BlockPos {
                            x: base.x + 3,
                            y: top_y - 1,
                            z: base.z + 2,
                        },
                        VINE_WEST,
                        2,
                    ),
                    (
                        BlockPos {
                            x: base.x - 3,
                            y: top_y - 1,
                            z: base.z - 2,
                        },
                        VINE_EAST,
                        2,
                    ),
                    (
                        BlockPos {
                            x: base.x - 2,
                            y: top_y - 1,
                            z: base.z + 3,
                        },
                        VINE_NORTH,
                        2,
                    ),
                    (
                        BlockPos {
                            x: base.x + 2,
                            y: top_y - 1,
                            z: base.z - 3,
                        },
                        VINE_SOUTH,
                        2,
                    ),
                ],
            );
            true
        }
        TreeKind::SwampOak => {
            let height = 4 + (rank % 2) as i32;
            let mut tree = Vec::with_capacity(96);
            push_rounded_tree_cells(base, height, OAK_LOG, OAK_LEAVES, &mut tree);
            if !commit_w3_tree(snapshot, column_top, edits, &tree) {
                return false;
            }
            let vy = base.y + height - 2;
            let vlen = 2 + ((rank >> 8) % 2) as i32;
            append_hanging_vines(
                snapshot,
                column_top,
                edits,
                &[
                    (
                        BlockPos {
                            x: base.x + 2,
                            y: vy,
                            z: base.z + 2,
                        },
                        VINE_WEST,
                        vlen,
                    ),
                    (
                        BlockPos {
                            x: base.x - 2,
                            y: vy,
                            z: base.z - 2,
                        },
                        VINE_EAST,
                        vlen,
                    ),
                    (
                        BlockPos {
                            x: base.x - 2,
                            y: vy,
                            z: base.z + 2,
                        },
                        VINE_NORTH,
                        vlen,
                    ),
                    (
                        BlockPos {
                            x: base.x + 2,
                            y: vy,
                            z: base.z - 2,
                        },
                        VINE_SOUTH,
                        vlen,
                    ),
                ],
            );
            true
        }
        TreeKind::Azalea => {
            let mut tree = Vec::with_capacity(96);
            for dy in 0..3 {
                tree.push((
                    BlockPos {
                        y: base.y + dy,
                        ..base
                    },
                    OAK_LOG,
                ));
            }
            let tip = BlockPos {
                x: base.x + if rank.is_multiple_of(2) { 1 } else { -1 },
                y: base.y + 3,
                z: base.z,
            };
            tree.push((tip, OAK_LOG));
            for dy in 0..=2_i32 {
                let radius: i32 = if dy < 2 { 2 } else { 1 };
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        if dx.abs() + dz.abs() > radius + 1 || (dx == 0 && dz == 0 && dy == 0) {
                            continue;
                        }
                        let leaf = if (dx.abs() + dz.abs() + dy + (rank as i32 & 3)) % 4 == 0 {
                            FLOWERING_AZALEA_LEAVES
                        } else {
                            AZALEA_LEAVES
                        };
                        tree.push((
                            BlockPos {
                                x: tip.x + dx,
                                y: tip.y + dy,
                                z: tip.z + dz,
                            },
                            leaf,
                        ));
                    }
                }
            }
            commit_w3_tree(snapshot, column_top, edits, &tree)
        }
        TreeKind::GiantRedMushroom => {
            let height = 4 + (rank % 3) as i32;
            let mut tree = Vec::with_capacity(72);
            for dy in 0..=height {
                tree.push((
                    BlockPos {
                        y: base.y + dy,
                        ..base
                    },
                    MUSHROOM_STEM,
                ));
            }
            for dx in -1..=1 {
                for dz in -1..=1 {
                    tree.push((
                        BlockPos {
                            x: base.x + dx,
                            y: base.y + height + 1,
                            z: base.z + dz,
                        },
                        RED_MUSHROOM_BLOCK,
                    ));
                }
            }
            for dy in (height - 2)..=height {
                for dx in -2..=2_i32 {
                    for dz in -2..=2_i32 {
                        if dx.abs().max(dz.abs()) == 2 && dx.abs() + dz.abs() < 4 {
                            tree.push((
                                BlockPos {
                                    x: base.x + dx,
                                    y: base.y + dy,
                                    z: base.z + dz,
                                },
                                RED_MUSHROOM_BLOCK,
                            ));
                        }
                    }
                }
            }
            commit_w3_tree(snapshot, column_top, edits, &tree)
        }
        TreeKind::GiantBrownMushroom => {
            let height = 4 + (rank % 3) as i32;
            let mut tree = Vec::with_capacity(40);
            for dy in 0..height {
                tree.push((
                    BlockPos {
                        y: base.y + dy,
                        ..base
                    },
                    MUSHROOM_STEM,
                ));
            }
            for dx in -2..=2_i32 {
                for dz in -2..=2_i32 {
                    if dx.abs() == 2 && dz.abs() == 2 {
                        continue;
                    }
                    tree.push((
                        BlockPos {
                            x: base.x + dx,
                            y: base.y + height,
                            z: base.z + dz,
                        },
                        BROWN_MUSHROOM_BLOCK,
                    ));
                }
            }
            commit_w3_tree(snapshot, column_top, edits, &tree)
        }
    }
}

fn push_rounded_tree_cells(
    base: BlockPos,
    height: i32,
    log: BlockState,
    leaves: BlockState,
    tree: &mut Vec<(BlockPos, BlockState)>,
) {
    for dy in 0..height {
        tree.push((
            BlockPos {
                y: base.y + dy,
                ..base
            },
            log,
        ));
    }
    for dy in height - 2..=height + 1 {
        let radius: i32 = if dy < height { 2 } else { 1 };
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dx.abs() + dz.abs() > radius + 1 || (dx == 0 && dz == 0 && dy < height) {
                    continue;
                }
                tree.push((
                    BlockPos {
                        x: base.x + dx,
                        y: base.y + dy,
                        z: base.z + dz,
                    },
                    leaves,
                ));
            }
        }
    }
}

fn stage_rounded_tree(
    snapshots: &[ChunkSnapshot],
    edits: &mut BTreeMap<BlockPos, BlockState>,
    base: BlockPos,
    height: i32,
    log: BlockState,
    leaves: BlockState,
) -> bool {
    let mut tree = Vec::with_capacity(96);
    for dy in 0..height {
        tree.push((
            BlockPos {
                y: base.y + dy,
                ..base
            },
            log,
        ));
    }
    for dy in height - 2..=height + 1 {
        let radius: i32 = if dy < height { 2 } else { 1 };
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dx.abs() + dz.abs() > radius + 1 || (dx == 0 && dz == 0 && dy < height) {
                    continue;
                }
                let (Some(x), Some(z)) = (base.x.checked_add(dx), base.z.checked_add(dz)) else {
                    return false;
                };
                tree.push((
                    BlockPos {
                        x,
                        y: base.y + dy,
                        z,
                    },
                    leaves,
                ));
            }
        }
    }
    commit_staged_tree(snapshots, edits, &tree)
}

fn stage_spruce_tree(
    snapshots: &[ChunkSnapshot],
    edits: &mut BTreeMap<BlockPos, BlockState>,
    base: BlockPos,
    height: i32,
) -> bool {
    let mut tree = Vec::with_capacity(96);
    for dy in 0..height {
        tree.push((
            BlockPos {
                y: base.y + dy,
                ..base
            },
            SPRUCE_LOG,
        ));
    }
    // Conical needle cap and tiered foliage rings descending from height + 1 down to 2.
    tree.push((
        BlockPos {
            y: base.y + height + 1,
            ..base
        },
        SPRUCE_LEAVES,
    ));
    for dy in 2..=height {
        let from_top = height - dy;
        let radius: i32 = match from_top {
            0 => 1,
            1 => 2,
            2 => 1,
            _ => 2,
        };
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dx.abs() + dz.abs() > radius + 1 || (dx == 0 && dz == 0 && dy < height) {
                    continue;
                }
                let (Some(x), Some(z)) = (base.x.checked_add(dx), base.z.checked_add(dz)) else {
                    return false;
                };
                tree.push((
                    BlockPos {
                        x,
                        y: base.y + dy,
                        z,
                    },
                    SPRUCE_LEAVES,
                ));
            }
        }
    }
    commit_staged_tree(snapshots, edits, &tree)
}

fn commit_staged_tree(
    snapshots: &[ChunkSnapshot],
    edits: &mut BTreeMap<BlockPos, BlockState>,
    tree: &[(BlockPos, BlockState)],
) -> bool {
    if tree
        .iter()
        .any(|&(pos, _)| terrain(snapshots, pos) != Some(AIR) || edits.contains_key(&pos))
    {
        return false;
    }
    edits.extend(tree.iter().copied());
    true
}

fn terrain(snapshots: &[ChunkSnapshot], pos: BlockPos) -> Option<BlockState> {
    if !(-64..320).contains(&pos.y) {
        return None;
    }
    let snapshot = snapshots
        .iter()
        .find(|chunk| chunk.position == chunk_position(pos))?;
    let cell = local_position(pos);
    Some(
        snapshot
            .entries
            .binary_search_by_key(&cell, |&(position, _)| position)
            .map_or(snapshot.default_state, |index| snapshot.entries[index].1),
    )
}

#[cfg(test)]
#[test]
fn vegetation_tree_refuses_missing_neighbor_and_is_seed_and_order_stable()
-> Result<(), NormalRegionError> {
    use ironleaf_world::LocalBlockPos;
    let center = ChunkPos { x: 0, z: 0 };
    let original: Vec<_> = super::positions(center)?
        .into_iter()
        .map(|position| ChunkSnapshot {
            position,
            default_state: AIR,
            entries: (0..16)
                .flat_map(|x| (0..16).map(move |z| (LocalBlockPos { x, y: 62, z }, GRASS)))
                .collect(),
        })
        .collect();
    let mut incomplete = original.clone();
    incomplete.retain(|snapshot| snapshot.position != (ChunkPos { x: 1, z: 0 }));
    let mut tree = BTreeMap::new();
    assert!(!stage_tree(
        &incomplete,
        &mut tree,
        BlockPos { x: 15, y: 63, z: 8 },
        4
    ));
    assert!(tree.is_empty());

    let mut first = original.clone();
    let mut reverse = original.clone();
    let mut other_seed = original;
    reverse.reverse();
    decorate(0, center, &mut first)?;
    decorate(0, center, &mut reverse)?;
    decorate(1, center, &mut other_seed)?;
    for chunks in [&mut first, &mut reverse, &mut other_seed] {
        chunks.sort_unstable_by_key(|snapshot| snapshot.position);
    }
    assert_eq!(first, reverse);
    assert_ne!(first, other_seed);

    let mut forest = ChunkSnapshot {
        position: ChunkPos { x: 4, z: 4 },
        default_state: AIR,
        entries: (0..16)
            .flat_map(|x| (0..16).map(move |z| (LocalBlockPos { x, y: 62, z }, GRASS)))
            .collect(),
    };
    let mut rocky = ChunkSnapshot {
        position: ChunkPos { x: 4, z: 4 },
        default_state: AIR,
        entries: (0..16)
            .flat_map(|x| {
                (0..16).map(move |z| {
                    let state = if x < 8 { super::STONE } else { GRASS };
                    (LocalBlockPos { x, y: 80, z }, state)
                })
            })
            .collect(),
    };
    decorate_streaming_chunk(0, OverworldBiome::Forest, &mut forest)?;
    assert!(forest.entries.iter().any(|&(_, s)| s == OAK_LOG));
    assert!(
        forest
            .entries
            .iter()
            .filter(|&&(_, s)| s == OAK_LOG)
            .all(|&(p, _)| (2..=13).contains(&p.x) && (2..=13).contains(&p.z))
    );
    decorate_streaming_chunk(0, OverworldBiome::RockyPeaks, &mut rocky)?;
    assert!(!rocky.entries.iter().any(|&(_, s)| s == OAK_LOG));
    assert!(
        rocky
            .entries
            .iter()
            .filter(|&&(_, s)| s == SHORT_GRASS)
            .all(|&(p, _)| p.x >= 8)
    );
    Ok(())
}

#[cfg(test)]
#[test]
fn w3_biomes_generate_distinct_trees_flora_underwater_kelp_and_no_duplicate_entries()
-> Result<(), NormalRegionError> {
    use ironleaf_world::LocalBlockPos;
    let make_chunk = |cx: i32, cz: i32, top_y: i32, floor: BlockState, water_to: Option<i32>| {
        let mut entries = Vec::new();
        for x in 0..16_u8 {
            for z in 0..16_u8 {
                entries.push((LocalBlockPos { x, y: top_y, z }, floor));
                if let Some(wy) = water_to {
                    for y in (top_y + 1)..=wy {
                        entries.push((LocalBlockPos { x, y, z }, WATER));
                    }
                }
            }
        }
        entries.sort_unstable_by_key(|&(p, _)| p);
        ChunkSnapshot {
            position: ChunkPos { x: cx, z: cz },
            default_state: AIR,
            entries,
        }
    };
    let make_grid = |surface: FullOverworldBiome, cave: FullOverworldBiome| ChunkBiomeGrid {
        surface: [surface; 16],
        has_deep_dark: cave == FullOverworldBiome::DeepDark,
        wire_sections: [[cave.wire_id(); 64]; 24],
    };

    type BiomeFloraCase = (
        FullOverworldBiome,
        i32,
        BlockState,
        Option<i32>,
        &'static [BlockState],
    );
    let cases: &[BiomeFloraCase] = &[
        (
            FullOverworldBiome::Savanna,
            66,
            GRASS,
            None,
            &[ACACIA_LOG, ACACIA_LEAVES],
        ),
        (
            FullOverworldBiome::BambooJungle,
            66,
            GRASS,
            None,
            &[JUNGLE_LOG, JUNGLE_LEAVES, BAMBOO],
        ),
        (
            FullOverworldBiome::DarkForest,
            66,
            GRASS,
            None,
            &[DARK_OAK_LOG, DARK_OAK_LEAVES],
        ),
        (
            FullOverworldBiome::PaleGarden,
            66,
            GRASS,
            None,
            &[PALE_OAK_LOG, PALE_OAK_LEAVES],
        ),
        (
            FullOverworldBiome::CherryGrove,
            72,
            GRASS,
            None,
            &[CHERRY_LOG, CHERRY_LEAVES, PINK_PETALS],
        ),
        (
            FullOverworldBiome::MangroveSwamp,
            63,
            MUD,
            None,
            &[MANGROVE_LOG, MANGROVE_LEAVES, MANGROVE_ROOTS],
        ),
        (
            FullOverworldBiome::Swamp,
            64,
            GRASS,
            None,
            &[OAK_LOG, OAK_LEAVES, VINE_NORTH],
        ),
        (
            FullOverworldBiome::SunflowerPlains,
            66,
            GRASS,
            None,
            &[SUNFLOWER_LOWER, SUNFLOWER_UPPER],
        ),
        (
            FullOverworldBiome::FlowerForest,
            66,
            GRASS,
            None,
            &[ALLIUM, AZURE_BLUET, RED_TULIP, OXEYE_DAISY, CORNFLOWER],
        ),
        (
            FullOverworldBiome::Taiga,
            66,
            GRASS,
            None,
            &[SPRUCE_LOG, FERN],
        ),
        (
            FullOverworldBiome::MushroomFields,
            66,
            GRASS,
            None,
            &[MUSHROOM_STEM],
        ),
        (
            FullOverworldBiome::Ocean,
            45,
            SAND,
            Some(62),
            &[SEAGRASS, KELP, KELP_PLANT],
        ),
    ];

    for (idx, &(biome, top_y, floor, water_to, expected)) in cases.iter().enumerate() {
        let mut snap = make_chunk(idx as i32 + 10, 20, top_y, floor, water_to);
        let grid = make_grid(biome, biome);
        decorate_full_overworld_w1_chunk(42, &grid, &mut snap)?;
        assert!(
            snap.entries.windows(2).all(|w| w[0].0 < w[1].0),
            "duplicate or unsorted entries in {biome:?}"
        );
        for &exp in expected {
            assert!(
                snap.entries.iter().any(|&(_, s)| s == exp),
                "missing expected block {exp:?} in {biome:?}"
            );
        }
    }

    // Verify desert cactus & dead bush across multiple seeded chunks.
    let mut desert_saw_cactus = false;
    let mut desert_saw_dead_bush = false;
    let desert_grid = make_grid(FullOverworldBiome::Desert, FullOverworldBiome::Desert);
    for c in 0..8 {
        let mut snap = make_chunk(30 + c, 40, 66, SAND, None);
        decorate_full_overworld_w1_chunk(77, &desert_grid, &mut snap)?;
        assert!(snap.entries.windows(2).all(|w| w[0].0 < w[1].0));
        desert_saw_cactus |= snap.entries.iter().any(|&(_, s)| s == CACTUS);
        desert_saw_dead_bush |= snap.entries.iter().any(|&(_, s)| s == DEAD_BUSH);
    }
    assert!(
        desert_saw_cactus,
        "missing cactus across 8 desert chunks (dead_bush={desert_saw_dead_bush})"
    );
    assert!(
        desert_saw_dead_bush,
        "missing dead bush across 8 desert chunks (cactus={desert_saw_cactus})"
    );
    Ok(())
}
