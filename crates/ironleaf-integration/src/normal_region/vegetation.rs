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
    AIR, BIRCH_LEAVES, BIRCH_LOG, DANDELION, DIRT, GRASS, NormalRegionError, OAK_LEAVES, OAK_LOG,
    PODZOL, POPPY, SHORT_GRASS, SPRUCE_LEAVES, SPRUCE_LOG,
};

const MAXIMUM_TREES: usize = 8;
const TREE_SPACING: u32 = 6;

#[derive(Clone, Copy)]
enum TreeKind {
    Oak,
    Birch,
    Spruce,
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
            && cover.at(base.x, base.y, base.z).next_u64() % 10 == 0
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
    for &(cell, state) in &snapshot.entries {
        if state == AIR {
            continue;
        }
        let idx = usize::from(cell.z) * 16 + usize::from(cell.x);
        if column_top[idx].is_none_or(|(prev_y, _)| cell.y > prev_y) {
            column_top[idx] = Some((cell.y, state));
        }
    }

    let mut random = Xoroshiro128PlusPlus::from_seed(seed);
    let tree_rng = PositionalXoroshiro::fork_from(&mut random);
    let cover_rng = PositionalXoroshiro::fork_from(&mut random);

    let mut tree_candidates = Vec::new();
    let mut ground_candidates = Vec::new();
    tree_candidates
        .try_reserve_exact(256)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    ground_candidates
        .try_reserve_exact(256)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;

    for z in 0..16_u8 {
        for x in 0..16_u8 {
            let idx = usize::from(z) * 16 + usize::from(x);
            let Some((top_y, top_state)) = column_top[idx] else {
                continue;
            };
            if !(62..280).contains(&top_y) {
                continue;
            }
            if top_state != GRASS && top_state != PODZOL && top_state != DIRT {
                continue;
            }
            let biome = biomes.surface_at(x, z);
            if !w1_allows_vegetation(biome) {
                continue;
            }
            let cell = ironleaf_world::LocalBlockPos { x, y: top_y + 1, z };
            let base = BlockPos {
                x: snapshot.position.x * 16 + i32::from(x),
                y: top_y + 1,
                z: snapshot.position.z * 16 + i32::from(z),
            };
            let rank = tree_rng.at(base.x, base.y, base.z).next_u64();
            if top_state == GRASS || top_state == PODZOL {
                ground_candidates.push((biome, cell, base));
            }
            if (2..=13).contains(&x) && (2..=13).contains(&z) {
                tree_candidates.push((rank, biome, base));
            }
        }
    }

    tree_candidates.sort_unstable_by_key(|&(rank, _, base)| (rank, base.x, base.y, base.z));
    let mut edits = BTreeMap::new();
    let mut trunks = Vec::<BlockPos>::new();
    let chunk_max_trees = w1_chunk_max_trees(biomes.surface_at(8, 8));
    let min_spacing = w1_chunk_tree_spacing(biomes.surface_at(8, 8));

    for (rank, biome, base) in tree_candidates {
        if trunks.len() >= chunk_max_trees {
            break;
        }
        let max_for_col = w1_chunk_max_trees(biome);
        if max_for_col == 0 {
            continue;
        }
        if trunks
            .iter()
            .any(|trunk| trunk.x.abs_diff(base.x).max(trunk.z.abs_diff(base.z)) < min_spacing)
        {
            continue;
        }
        let kind = w1_tree_kind(biome, rank);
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

    for (biome, _cell, base) in ground_candidates {
        if terrain(core::slice::from_ref(snapshot), base) != Some(AIR) || edits.contains_key(&base)
        {
            continue;
        }
        let (grass_div, dandelion_mod, poppy_mod) = w1_ground_cover_odds(biome);
        let roll = cover_rng.at(base.x, base.y, base.z).next_u64();
        if grass_div > 0 && roll % grass_div == 0 {
            edits.insert(base, SHORT_GRASS);
        } else if dandelion_mod > 0 && roll % dandelion_mod == 1 {
            edits.insert(base, DANDELION);
        } else if poppy_mod > 0 && roll % poppy_mod == 2 {
            edits.insert(base, POPPY);
        }
    }

    apply_chunk_edits(snapshot, &edits)
}

fn w1_allows_vegetation(biome: FullOverworldBiome) -> bool {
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
            | FullOverworldBiome::MushroomFields
    )
}

fn w1_chunk_max_trees(biome: FullOverworldBiome) -> usize {
    match biome {
        FullOverworldBiome::Forest
        | FullOverworldBiome::BirchForest
        | FullOverworldBiome::DarkForest
        | FullOverworldBiome::PaleGarden
        | FullOverworldBiome::OldGrowthBirchForest
        | FullOverworldBiome::Jungle
        | FullOverworldBiome::BambooJungle => 6,
        FullOverworldBiome::FlowerForest
        | FullOverworldBiome::DappledForest
        | FullOverworldBiome::Taiga
        | FullOverworldBiome::SnowyTaiga
        | FullOverworldBiome::OldGrowthPineTaiga
        | FullOverworldBiome::OldGrowthSpruceTaiga
        | FullOverworldBiome::Grove => 5,
        FullOverworldBiome::SparseJungle
        | FullOverworldBiome::WindsweptForest
        | FullOverworldBiome::Swamp
        | FullOverworldBiome::MangroveSwamp => 3,
        FullOverworldBiome::Plains
        | FullOverworldBiome::SunflowerPlains
        | FullOverworldBiome::Meadow
        | FullOverworldBiome::CherryGrove
        | FullOverworldBiome::Savanna
        | FullOverworldBiome::SavannaPlateau
        | FullOverworldBiome::WindsweptSavanna
        | FullOverworldBiome::WindsweptHills
        | FullOverworldBiome::WindsweptGravellyHills
        | FullOverworldBiome::WoodedBadlands
        | FullOverworldBiome::SnowyPlains => 1,
        _ => 0,
    }
}

fn w1_chunk_tree_spacing(biome: FullOverworldBiome) -> u32 {
    match w1_chunk_max_trees(biome) {
        5.. => 4,
        2..=4 => 5,
        _ => 6,
    }
}

fn w1_tree_kind(biome: FullOverworldBiome, rank: u64) -> TreeKind {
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
        FullOverworldBiome::Forest
        | FullOverworldBiome::FlowerForest
        | FullOverworldBiome::DappledForest
        | FullOverworldBiome::WindsweptForest => match rank % 20 {
            0..=9 => TreeKind::Oak,
            10..=17 => TreeKind::Birch,
            _ => TreeKind::Spruce,
        },
        FullOverworldBiome::Meadow | FullOverworldBiome::CherryGrove => {
            if rank % 5 < 3 {
                TreeKind::Birch
            } else {
                TreeKind::Oak
            }
        }
        _ => TreeKind::Oak,
    }
}

fn w1_ground_cover_odds(biome: FullOverworldBiome) -> (u64, u64, u64) {
    match biome {
        FullOverworldBiome::SnowyPlains
        | FullOverworldBiome::SnowyTaiga
        | FullOverworldBiome::Grove => (0, 0, 0),
        FullOverworldBiome::FlowerForest => (6, 4, 5),
        FullOverworldBiome::SunflowerPlains => (5, 4, 24),
        FullOverworldBiome::Meadow | FullOverworldBiome::CherryGrove => (5, 8, 10),
        FullOverworldBiome::Plains
        | FullOverworldBiome::Savanna
        | FullOverworldBiome::SavannaPlateau => (6, 28, 36),
        FullOverworldBiome::Forest
        | FullOverworldBiome::BirchForest
        | FullOverworldBiome::DappledForest
        | FullOverworldBiome::OldGrowthBirchForest => (8, 22, 24),
        FullOverworldBiome::Taiga
        | FullOverworldBiome::OldGrowthPineTaiga
        | FullOverworldBiome::OldGrowthSpruceTaiga => (8, 32, 36),
        _ if w1_allows_vegetation(biome) => (10, 32, 40),
        _ => (0, 0, 0),
    }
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
        if roll % grass_divisor == 0 {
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
            if rank % 4 == 0 {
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
