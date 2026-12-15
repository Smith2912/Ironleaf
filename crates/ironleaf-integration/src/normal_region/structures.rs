//! Deterministic Overworld structures (Wave 4) and matching chest loot tables.
//!
//! Uses O(1) region-grid hashing so untouched chunks pay two scalar hash checks,
//! while structure chunks stay wholly inside 16x16 chunk bounds and expose pure
//! deterministic chest loot resolved by `(seed, pos, surface_biome)`.

use std::collections::BTreeMap;

use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::inventory::ItemId;
use ironleaf_world::{
    ChunkSnapshot, LocalBlockPos, chunk_position, local_position,
    overworld_biomes::{ChunkBiomeGrid, FullOverworldBiome},
};

use super::{
    ACACIA_LEAVES, ACACIA_LOG, ACACIA_PLANKS, AIR, ALLIUM, APPLE_ITEM, AZALEA_LEAVES, BAMBOO,
    BIRCH_LEAVES, BIRCH_LOG, BLUE_ORCHID, BLUE_TERRACOTTA, BONE_ITEM, BOOK_ITEM, BOOKSHELF,
    BREAD_ITEM, BROWN_MUSHROOM, BROWN_MUSHROOM_BLOCK, BUCKET_ITEM, CACTUS, CARROT_ITEM,
    CARVED_PUMPKIN, CAULDRON, CHEST, CHISELED_SANDSTONE, CHISELED_STONE_BRICKS, COAL_ITEM,
    COBBLESTONE_ITEM, COBWEB, COMPASS_ITEM, COOKED_COD_ITEM, CORNFLOWER, CRACKED_STONE_BRICKS,
    CRAFTING_TABLE, CRYING_OBSIDIAN, CUT_SANDSTONE, DANDELION, DARK_OAK_LEAVES, DARK_OAK_LOG,
    DARK_OAK_PLANKS, DEAD_BUSH, DIAMOND_ITEM, EMERALD_ITEM, FERN, FIRE_CHARGE_ITEM,
    FLINT_AND_STEEL_ITEM, FLOWERING_AZALEA_LEAVES, FURNACE, GLASS, GLOWSTONE_DUST_ITEM, GOLD_BLOCK,
    GOLD_INGOT_ITEM, GOLD_NUGGET_ITEM, GOLDEN_APPLE_ITEM, GOLDEN_PICKAXE_ITEM, GOLDEN_SWORD_ITEM,
    GUNPOWDER_ITEM, HAY_BLOCK, IRON_AXE_ITEM, IRON_BARS, IRON_INGOT_ITEM, IRON_NUGGET_ITEM,
    IRON_PICKAXE_ITEM, IRON_SHOVEL_ITEM, IRON_SWORD_ITEM, JUNGLE_LEAVES, JUNGLE_LOG, KELP,
    KELP_PLANT, LAPIS_LAZULI_ITEM, LAVA, LILY_PAD, MAGMA_BLOCK, MANGROVE_LEAVES, MANGROVE_LOG,
    MOSSY_COBBLESTONE, MOSSY_STONE_BRICKS, MUSHROOM_STEM, NAME_TAG_ITEM, NETHERRACK,
    NormalRegionError, OAK_FENCE, OAK_LEAVES, OAK_LOG, OAK_PLANKS, OBSIDIAN, OBSIDIAN_ITEM,
    ORANGE_TERRACOTTA, OXEYE_DAISY, PALE_OAK_LEAVES, PALE_OAK_LOG, PAPER_ITEM, PINK_PETALS, POPPY,
    POTATO_ITEM, RAIL, RAIL_ITEM, RED_MUSHROOM, RED_MUSHROOM_BLOCK, RED_MUSHROOM_ITEM, RED_TULIP,
    REDSTONE_ITEM, ROTTEN_FLESH_ITEM, SADDLE_ITEM, SANDSTONE, SEAGRASS, SHORT_GRASS, SNOW_LAYER,
    SPAWNER, SPIDER_EYE_ITEM, SPRUCE_LEAVES, SPRUCE_LOG, SPRUCE_PLANKS, STICK_ITEM, STONE_BRICKS,
    STRING_ITEM, SUGAR_CANE, SUGAR_ITEM, SUNFLOWER_LOWER, SUNFLOWER_UPPER, SURFACE,
    TALL_GRASS_LOWER, TALL_GRASS_UPPER, TNT, TORCH, TORCH_ITEM, VINE_EAST, VINE_NORTH, VINE_SOUTH,
    VINE_WEST, WATER, WHEAT_ITEM,
};

const VILLAGE_SPACING: i32 = 20;
const DESERT_PYRAMID_SPACING: i32 = 22;
const JUNGLE_TEMPLE_SPACING: i32 = 22;
const WITCH_HUT_SPACING: i32 = 20;
const SHIPWRECK_SPACING: i32 = 18;
const RUINED_PORTAL_SPACING: i32 = 18;
const UNDERGROUND_SPACING: i32 = 10;

const VILLAGE_SALT: u64 = 0x5649_4c4c_4147_4534;
const DESERT_PYRAMID_SALT: u64 = 0x4445_5345_5254_5034;
const JUNGLE_TEMPLE_SALT: u64 = 0x4a55_4e47_4c45_5434;
const WITCH_HUT_SALT: u64 = 0x5749_5443_4848_5534;
const SHIPWRECK_SALT: u64 = 0x5348_4950_5752_4534;
const RUINED_PORTAL_SALT: u64 = 0x5255_494e_504f_5234;
const UNDERGROUND_SALT: u64 = 0x554e_4445_5247_5234;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructureKind {
    VillageWell,
    VillageBlacksmith,
    VillageHouse,
    VillageFarm,
    VillageWatchtower,
    DesertPyramid,
    JungleTemple,
    WitchHut,
    Shipwreck,
    RuinedPortal,
    SimpleDungeon,
    Mineshaft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructureLootTable {
    VillageBlacksmith,
    VillageHouse,
    DesertPyramid,
    JungleTemple,
    WitchHut,
    ShipwreckSupply,
    ShipwreckTreasure,
    RuinedPortal,
    SimpleDungeon,
    Mineshaft,
}

#[derive(Clone, Copy)]
struct LootEntry {
    item: ItemId,
    min_count: u8,
    max_count: u8,
}

impl LootEntry {
    const fn one(item: ItemId) -> Self {
        Self {
            item,
            min_count: 1,
            max_count: 1,
        }
    }

    const fn range(item: ItemId, min_count: u8, max_count: u8) -> Self {
        Self {
            item,
            min_count,
            max_count,
        }
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn region_anchor_offset(seed: i64, salt: u64, rx: i32, rz: i32, min: i32, span: i32) -> (i32, i32) {
    let mut h = splitmix64((seed as u64) ^ salt);
    h = splitmix64(h ^ (i64::from(rx) as u64));
    h = splitmix64(h ^ (i64::from(rz) as u64));
    let ox = min + (h % (span as u64)) as i32;
    let h2 = splitmix64(h ^ 0xa076_1d64_78bd_642f);
    let oz = min + (h2 % (span as u64)) as i32;
    (ox, oz)
}

fn grid_cell_offset(chunk: ChunkPos, spacing: i32) -> (i32, i32, i32, i32) {
    let rx = chunk.x.div_euclid(spacing);
    let rz = chunk.z.div_euclid(spacing);
    let lx = chunk.x.rem_euclid(spacing);
    let lz = chunk.z.rem_euclid(spacing);
    (rx, rz, lx, lz)
}

const fn is_village_biome(biome: FullOverworldBiome) -> bool {
    matches!(
        biome,
        FullOverworldBiome::Plains
            | FullOverworldBiome::SunflowerPlains
            | FullOverworldBiome::Meadow
            | FullOverworldBiome::Desert
            | FullOverworldBiome::Savanna
            | FullOverworldBiome::SavannaPlateau
            | FullOverworldBiome::Taiga
            | FullOverworldBiome::SnowyTaiga
            | FullOverworldBiome::SnowyPlains
            | FullOverworldBiome::OldGrowthPineTaiga
            | FullOverworldBiome::OldGrowthSpruceTaiga
    )
}

const fn is_jungle_biome(biome: FullOverworldBiome) -> bool {
    matches!(
        biome,
        FullOverworldBiome::Jungle
            | FullOverworldBiome::SparseJungle
            | FullOverworldBiome::BambooJungle
    )
}

const fn is_swamp_biome(biome: FullOverworldBiome) -> bool {
    matches!(
        biome,
        FullOverworldBiome::Swamp | FullOverworldBiome::MangroveSwamp
    )
}

const fn is_ocean_or_beach_biome(biome: FullOverworldBiome) -> bool {
    matches!(
        biome,
        FullOverworldBiome::WarmOcean
            | FullOverworldBiome::LukewarmOcean
            | FullOverworldBiome::DeepLukewarmOcean
            | FullOverworldBiome::Ocean
            | FullOverworldBiome::DeepOcean
            | FullOverworldBiome::ColdOcean
            | FullOverworldBiome::DeepColdOcean
            | FullOverworldBiome::FrozenOcean
            | FullOverworldBiome::DeepFrozenOcean
            | FullOverworldBiome::Beach
            | FullOverworldBiome::SnowyBeach
    )
}

const fn is_land_biome(biome: FullOverworldBiome) -> bool {
    !is_ocean_or_beach_biome(biome)
        && !matches!(
            biome,
            FullOverworldBiome::River | FullOverworldBiome::FrozenRiver
        )
}

pub(crate) fn surface_structure_for_chunk(
    seed: i64,
    chunk: ChunkPos,
    surface_biome: FullOverworldBiome,
) -> Option<StructureKind> {
    if chunk.x == 0 && chunk.z == 0 {
        return None;
    }
    // Precedence: Village > DesertPyramid > JungleTemple > WitchHut > Shipwreck > RuinedPortal.
    if is_village_biome(surface_biome) {
        let (rx, rz, lx, lz) = grid_cell_offset(chunk, VILLAGE_SPACING);
        let (ax, az) = region_anchor_offset(seed, VILLAGE_SALT, rx, rz, 1, VILLAGE_SPACING - 2);
        let dx = lx - ax;
        let dz = lz - az;
        match (dx, dz) {
            (0, 0) => return Some(StructureKind::VillageWell),
            (1, 0) => return Some(StructureKind::VillageBlacksmith),
            (-1, 0) => return Some(StructureKind::VillageHouse),
            (0, 1) => return Some(StructureKind::VillageFarm),
            (0, -1) => return Some(StructureKind::VillageWatchtower),
            _ => {}
        }
    }
    if matches!(surface_biome, FullOverworldBiome::Desert) {
        let (rx, rz, lx, lz) = grid_cell_offset(chunk, DESERT_PYRAMID_SPACING);
        let (ax, az) =
            region_anchor_offset(seed, DESERT_PYRAMID_SALT, rx, rz, 0, DESERT_PYRAMID_SPACING);
        if lx == ax && lz == az {
            return Some(StructureKind::DesertPyramid);
        }
    }
    if is_jungle_biome(surface_biome) {
        let (rx, rz, lx, lz) = grid_cell_offset(chunk, JUNGLE_TEMPLE_SPACING);
        let (ax, az) =
            region_anchor_offset(seed, JUNGLE_TEMPLE_SALT, rx, rz, 0, JUNGLE_TEMPLE_SPACING);
        if lx == ax && lz == az {
            return Some(StructureKind::JungleTemple);
        }
    }
    if is_swamp_biome(surface_biome) {
        let (rx, rz, lx, lz) = grid_cell_offset(chunk, WITCH_HUT_SPACING);
        let (ax, az) = region_anchor_offset(seed, WITCH_HUT_SALT, rx, rz, 0, WITCH_HUT_SPACING);
        if lx == ax && lz == az {
            return Some(StructureKind::WitchHut);
        }
    }
    if is_ocean_or_beach_biome(surface_biome) {
        let (rx, rz, lx, lz) = grid_cell_offset(chunk, SHIPWRECK_SPACING);
        let (ax, az) = region_anchor_offset(seed, SHIPWRECK_SALT, rx, rz, 0, SHIPWRECK_SPACING);
        if lx == ax && lz == az {
            return Some(StructureKind::Shipwreck);
        }
    }
    if is_land_biome(surface_biome) {
        let (rx, rz, lx, lz) = grid_cell_offset(chunk, RUINED_PORTAL_SPACING);
        let (ax, az) =
            region_anchor_offset(seed, RUINED_PORTAL_SALT, rx, rz, 0, RUINED_PORTAL_SPACING);
        if lx == ax && lz == az {
            return Some(StructureKind::RuinedPortal);
        }
    }
    None
}

pub(crate) fn underground_structure_for_chunk(seed: i64, chunk: ChunkPos) -> Option<StructureKind> {
    let (rx, rz, lx, lz) = grid_cell_offset(chunk, UNDERGROUND_SPACING);
    let (ax, az) = region_anchor_offset(seed, UNDERGROUND_SALT, rx, rz, 0, UNDERGROUND_SPACING);
    if lx == ax && lz == az {
        let h = splitmix64(
            (seed as u64)
                ^ UNDERGROUND_SALT
                ^ (i64::from(chunk.x) as u64).wrapping_mul(0x9e37_79b9)
                ^ (i64::from(chunk.z) as u64),
        );
        Some(if h.is_multiple_of(2) {
            StructureKind::SimpleDungeon
        } else {
            StructureKind::Mineshaft
        })
    } else {
        None
    }
}

fn chest_specs_for_structure(kind: StructureKind) -> &'static [(u8, u8, StructureLootTable)] {
    match kind {
        StructureKind::VillageWell => &[],
        StructureKind::VillageBlacksmith => &[(10, 6, StructureLootTable::VillageBlacksmith)],
        StructureKind::VillageHouse => &[(6, 6, StructureLootTable::VillageHouse)],
        StructureKind::VillageFarm => &[(11, 4, StructureLootTable::VillageHouse)],
        StructureKind::VillageWatchtower => &[(6, 9, StructureLootTable::VillageHouse)],
        StructureKind::DesertPyramid => &[
            (6, 7, StructureLootTable::DesertPyramid),
            (10, 7, StructureLootTable::DesertPyramid),
            (8, 5, StructureLootTable::DesertPyramid),
            (8, 9, StructureLootTable::DesertPyramid),
        ],
        StructureKind::JungleTemple => &[
            (5, 8, StructureLootTable::JungleTemple),
            (11, 8, StructureLootTable::JungleTemple),
        ],
        StructureKind::WitchHut => &[(8, 9, StructureLootTable::WitchHut)],
        StructureKind::Shipwreck => &[
            (5, 7, StructureLootTable::ShipwreckSupply),
            (11, 7, StructureLootTable::ShipwreckTreasure),
        ],
        StructureKind::RuinedPortal => &[(10, 8, StructureLootTable::RuinedPortal)],
        StructureKind::SimpleDungeon => &[
            (6, 6, StructureLootTable::SimpleDungeon),
            (10, 10, StructureLootTable::SimpleDungeon),
        ],
        StructureKind::Mineshaft => &[(9, 7, StructureLootTable::Mineshaft)],
    }
}

const fn loot_pool_for_table(table: StructureLootTable) -> &'static [LootEntry] {
    const VILLAGE_BLACKSMITH_LOOT: &[LootEntry] = &[
        LootEntry::range(IRON_INGOT_ITEM, 1, 5),
        LootEntry::range(GOLD_INGOT_ITEM, 1, 3),
        LootEntry::range(DIAMOND_ITEM, 1, 2),
        LootEntry::one(IRON_PICKAXE_ITEM),
        LootEntry::one(IRON_SWORD_ITEM),
        LootEntry::range(BREAD_ITEM, 1, 3),
        LootEntry::range(APPLE_ITEM, 1, 3),
        LootEntry::range(OBSIDIAN_ITEM, 1, 4),
        LootEntry::one(SADDLE_ITEM),
        LootEntry::range(COAL_ITEM, 3, 8),
    ];
    const VILLAGE_HOUSE_LOOT: &[LootEntry] = &[
        LootEntry::range(BREAD_ITEM, 2, 5),
        LootEntry::range(WHEAT_ITEM, 2, 6),
        LootEntry::range(CARROT_ITEM, 2, 5),
        LootEntry::range(POTATO_ITEM, 2, 5),
        LootEntry::range(APPLE_ITEM, 1, 4),
        LootEntry::range(EMERALD_ITEM, 1, 2),
        LootEntry::range(BOOK_ITEM, 1, 3),
        LootEntry::range(TORCH_ITEM, 2, 6),
    ];
    const DESERT_PYRAMID_LOOT: &[LootEntry] = &[
        LootEntry::range(DIAMOND_ITEM, 1, 3),
        LootEntry::range(EMERALD_ITEM, 1, 3),
        LootEntry::range(GOLD_INGOT_ITEM, 2, 7),
        LootEntry::range(IRON_INGOT_ITEM, 2, 5),
        LootEntry::one(GOLDEN_APPLE_ITEM),
        LootEntry::range(GUNPOWDER_ITEM, 2, 6),
        LootEntry::range(BONE_ITEM, 2, 6),
        LootEntry::range(STRING_ITEM, 2, 6),
        LootEntry::one(SADDLE_ITEM),
    ];
    const JUNGLE_TEMPLE_LOOT: &[LootEntry] = &[
        LootEntry::range(DIAMOND_ITEM, 1, 2),
        LootEntry::range(EMERALD_ITEM, 1, 3),
        LootEntry::range(GOLD_INGOT_ITEM, 2, 6),
        LootEntry::range(IRON_INGOT_ITEM, 2, 5),
        LootEntry::range(BONE_ITEM, 3, 7),
        LootEntry::range(ROTTEN_FLESH_ITEM, 3, 7),
        LootEntry::one(SADDLE_ITEM),
    ];
    const WITCH_HUT_LOOT: &[LootEntry] = &[
        LootEntry::range(REDSTONE_ITEM, 2, 6),
        LootEntry::range(GLOWSTONE_DUST_ITEM, 2, 6),
        LootEntry::range(SPIDER_EYE_ITEM, 1, 4),
        LootEntry::range(SUGAR_ITEM, 2, 5),
        LootEntry::range(GUNPOWDER_ITEM, 2, 5),
        LootEntry::range(STICK_ITEM, 2, 6),
        LootEntry::range(RED_MUSHROOM_ITEM, 1, 3),
    ];
    const SHIPWRECK_SUPPLY_LOOT: &[LootEntry] = &[
        LootEntry::range(BREAD_ITEM, 2, 5),
        LootEntry::range(WHEAT_ITEM, 3, 8),
        LootEntry::range(POTATO_ITEM, 2, 6),
        LootEntry::range(CARROT_ITEM, 2, 6),
        LootEntry::range(COOKED_COD_ITEM, 2, 4),
        LootEntry::range(COAL_ITEM, 3, 8),
        LootEntry::range(PAPER_ITEM, 2, 6),
    ];
    const SHIPWRECK_TREASURE_LOOT: &[LootEntry] = &[
        LootEntry::range(DIAMOND_ITEM, 1, 2),
        LootEntry::range(EMERALD_ITEM, 1, 4),
        LootEntry::range(GOLD_INGOT_ITEM, 2, 6),
        LootEntry::range(IRON_INGOT_ITEM, 2, 6),
        LootEntry::range(GOLD_NUGGET_ITEM, 4, 10),
        LootEntry::range(IRON_NUGGET_ITEM, 4, 10),
        LootEntry::range(LAPIS_LAZULI_ITEM, 2, 6),
        LootEntry::one(COMPASS_ITEM),
    ];
    const RUINED_PORTAL_LOOT: &[LootEntry] = &[
        LootEntry::range(OBSIDIAN_ITEM, 1, 3),
        LootEntry::range(GOLD_NUGGET_ITEM, 4, 12),
        LootEntry::range(GOLD_INGOT_ITEM, 1, 4),
        LootEntry::one(GOLDEN_APPLE_ITEM),
        LootEntry::one(FLINT_AND_STEEL_ITEM),
        LootEntry::range(FIRE_CHARGE_ITEM, 1, 2),
        LootEntry::one(GOLDEN_SWORD_ITEM),
        LootEntry::one(GOLDEN_PICKAXE_ITEM),
        LootEntry::range(IRON_NUGGET_ITEM, 4, 10),
    ];
    const SIMPLE_DUNGEON_LOOT: &[LootEntry] = &[
        LootEntry::range(IRON_INGOT_ITEM, 1, 4),
        LootEntry::range(GOLD_INGOT_ITEM, 1, 3),
        LootEntry::range(REDSTONE_ITEM, 2, 6),
        LootEntry::range(BREAD_ITEM, 1, 3),
        LootEntry::range(WHEAT_ITEM, 2, 6),
        LootEntry::one(BUCKET_ITEM),
        LootEntry::one(SADDLE_ITEM),
        LootEntry::one(NAME_TAG_ITEM),
        LootEntry::range(GUNPOWDER_ITEM, 2, 6),
        LootEntry::range(BONE_ITEM, 2, 6),
        LootEntry::range(STRING_ITEM, 2, 6),
    ];
    const MINESHAFT_LOOT: &[LootEntry] = &[
        LootEntry::range(IRON_INGOT_ITEM, 1, 4),
        LootEntry::range(GOLD_INGOT_ITEM, 1, 3),
        LootEntry::range(LAPIS_LAZULI_ITEM, 2, 6),
        LootEntry::one(DIAMOND_ITEM),
        LootEntry::range(COAL_ITEM, 3, 8),
        LootEntry::range(RAIL_ITEM, 4, 8),
        LootEntry::range(TORCH_ITEM, 4, 10),
        LootEntry::range(BREAD_ITEM, 1, 3),
        LootEntry::one(NAME_TAG_ITEM),
        LootEntry::range(STRING_ITEM, 2, 5),
    ];
    match table {
        StructureLootTable::VillageBlacksmith => VILLAGE_BLACKSMITH_LOOT,
        StructureLootTable::VillageHouse => VILLAGE_HOUSE_LOOT,
        StructureLootTable::DesertPyramid => DESERT_PYRAMID_LOOT,
        StructureLootTable::JungleTemple => JUNGLE_TEMPLE_LOOT,
        StructureLootTable::WitchHut => WITCH_HUT_LOOT,
        StructureLootTable::ShipwreckSupply => SHIPWRECK_SUPPLY_LOOT,
        StructureLootTable::ShipwreckTreasure => SHIPWRECK_TREASURE_LOOT,
        StructureLootTable::RuinedPortal => RUINED_PORTAL_LOOT,
        StructureLootTable::SimpleDungeon => SIMPLE_DUNGEON_LOOT,
        StructureLootTable::Mineshaft => MINESHAFT_LOOT,
    }
}

const fn is_unstackable_loot_item(item: ItemId) -> bool {
    item.0 == FLINT_AND_STEEL_ITEM.0
        || item.0 == GOLDEN_SWORD_ITEM.0
        || item.0 == GOLDEN_PICKAXE_ITEM.0
        || item.0 == IRON_SWORD_ITEM.0
        || item.0 == IRON_PICKAXE_ITEM.0
        || item.0 == IRON_AXE_ITEM.0
        || item.0 == IRON_SHOVEL_ITEM.0
        || item.0 == SADDLE_ITEM.0
        || item.0 == BUCKET_ITEM.0
}

pub fn roll_loot_table_slots(
    seed: i64,
    pos: BlockPos,
    table: StructureLootTable,
) -> [Option<(ItemId, u8)>; 27] {
    let mut slots = [None; 27];
    let pool = loot_pool_for_table(table);
    if pool.is_empty() {
        return slots;
    }
    let mut state = splitmix64(
        (seed as u64)
            ^ (i64::from(pos.x) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (i64::from(pos.y) as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)
            ^ (i64::from(pos.z) as u64).wrapping_mul(0x94d0_49bb_1331_11eb),
    );
    state = splitmix64(state);
    let roll_count = 4 + (state % 6) as usize; // 4..=9 stacks
    let mut slot_order: [usize; 27] = core::array::from_fn(|i| i);
    for i in (1..27).rev() {
        state = splitmix64(state);
        let j = (state % ((i + 1) as u64)) as usize;
        slot_order.swap(i, j);
    }
    for &slot_idx in slot_order.iter().take(roll_count) {
        state = splitmix64(state);
        let entry = pool[(state % (pool.len() as u64)) as usize];
        let count = if is_unstackable_loot_item(entry.item) || entry.min_count >= entry.max_count {
            entry.min_count
        } else {
            state = splitmix64(state);
            let span = u64::from(entry.max_count - entry.min_count) + 1;
            entry.min_count + (state % span) as u8
        };
        slots[slot_idx] = Some((entry.item, count));
    }
    slots
}

/// Resolve deterministic chest contents for any structure chest generated by Wave 4.
/// Returns `None` if `(pos, surface_biome)` does not correspond to a structure chest slot.
pub fn resolve_structure_chest_loot(
    seed: i64,
    pos: BlockPos,
    surface_biome: FullOverworldBiome,
) -> Option<[Option<(ItemId, u8)>; 27]> {
    let chunk = chunk_position(pos);
    let local = local_position(pos);
    let kind = if pos.y <= 26 {
        underground_structure_for_chunk(seed, chunk)?
    } else if pos.y >= 30 {
        surface_structure_for_chunk(seed, chunk, surface_biome)?
    } else {
        return None;
    };
    let table = chest_specs_for_structure(kind)
        .iter()
        .find(|&&(cx, cz, _)| cx == local.x && cz == local.z)
        .map(|&(_, _, table)| table)?;
    Some(roll_loot_table_slots(seed, pos, table))
}

#[derive(Clone, Copy)]
struct ColumnBounds {
    ground_y: i32,
    seafloor_y: i32,
    water_top_y: i32,
}

impl Default for ColumnBounds {
    fn default() -> Self {
        Self {
            ground_y: i32::MIN,
            seafloor_y: i32::MIN,
            water_top_y: i32::MIN,
        }
    }
}

const fn is_natural_foliage_or_fluid(state: BlockState) -> bool {
    state.0 == AIR.0
        || state.0 == WATER.0
        || state.0 == LAVA.0
        || state.0 == SNOW_LAYER.0
        || state.0 == SHORT_GRASS.0
        || state.0 == FERN.0
        || state.0 == DEAD_BUSH.0
        || state.0 == TALL_GRASS_LOWER.0
        || state.0 == TALL_GRASS_UPPER.0
        || state.0 == SUGAR_CANE.0
        || state.0 == LILY_PAD.0
        || state.0 == BAMBOO.0
        || state.0 == CACTUS.0
        || state.0 == SEAGRASS.0
        || state.0 == KELP.0
        || state.0 == KELP_PLANT.0
        || state.0 == VINE_EAST.0
        || state.0 == VINE_NORTH.0
        || state.0 == VINE_SOUTH.0
        || state.0 == VINE_WEST.0
        || state.0 == DANDELION.0
        || state.0 == POPPY.0
        || state.0 == BLUE_ORCHID.0
        || state.0 == ALLIUM.0
        || state.0 == RED_TULIP.0
        || state.0 == OXEYE_DAISY.0
        || state.0 == CORNFLOWER.0
        || state.0 == PINK_PETALS.0
        || state.0 == SUNFLOWER_LOWER.0
        || state.0 == SUNFLOWER_UPPER.0
        || state.0 == BROWN_MUSHROOM.0
        || state.0 == RED_MUSHROOM.0
        || state.0 == OAK_LOG.0
        || state.0 == BIRCH_LOG.0
        || state.0 == SPRUCE_LOG.0
        || state.0 == JUNGLE_LOG.0
        || state.0 == ACACIA_LOG.0
        || state.0 == DARK_OAK_LOG.0
        || state.0 == PALE_OAK_LOG.0
        || state.0 == MANGROVE_LOG.0
        || state.0 == OAK_LEAVES.0
        || state.0 == BIRCH_LEAVES.0
        || state.0 == SPRUCE_LEAVES.0
        || state.0 == JUNGLE_LEAVES.0
        || state.0 == ACACIA_LEAVES.0
        || state.0 == DARK_OAK_LEAVES.0
        || state.0 == PALE_OAK_LEAVES.0
        || state.0 == MANGROVE_LEAVES.0
        || state.0 == AZALEA_LEAVES.0
        || state.0 == FLOWERING_AZALEA_LEAVES.0
        || state.0 == BROWN_MUSHROOM_BLOCK.0
        || state.0 == RED_MUSHROOM_BLOCK.0
        || state.0 == MUSHROOM_STEM.0
}

fn scan_column_bounds(snapshot: &ChunkSnapshot) -> [ColumnBounds; 256] {
    let mut cols = [ColumnBounds::default(); 256];
    for &(local, state) in &snapshot.entries {
        let col = &mut cols[usize::from(local.z) * 16 + usize::from(local.x)];
        if state == WATER {
            col.water_top_y = col.water_top_y.max(local.y);
            continue;
        }
        if !is_natural_foliage_or_fluid(state) {
            col.ground_y = col.ground_y.max(local.y);
            col.seafloor_y = col.seafloor_y.max(local.y);
        }
    }
    cols
}

fn fast_block_at(snapshot: &ChunkSnapshot, x: u8, y: i32, z: u8) -> BlockState {
    let target = LocalBlockPos { x, y, z };
    match snapshot.entries.binary_search_by_key(&target, |&(p, _)| p) {
        Ok(idx) => snapshot.entries[idx].1,
        Err(_) => snapshot.default_state,
    }
}

struct ChunkPainter<'a> {
    snapshot: &'a ChunkSnapshot,
    edits: BTreeMap<LocalBlockPos, BlockState>,
}

impl<'a> ChunkPainter<'a> {
    fn new(snapshot: &'a ChunkSnapshot) -> Self {
        Self {
            snapshot,
            edits: BTreeMap::new(),
        }
    }

    fn set(&mut self, x: i32, y: i32, z: i32, state: BlockState) {
        if !(0..16).contains(&x) || !(0..16).contains(&z) || !(-63..=310).contains(&y) {
            return;
        }
        self.edits.insert(
            LocalBlockPos {
                x: x as u8,
                y,
                z: z as u8,
            },
            state,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_box(
        &mut self,
        x0: i32,
        y0: i32,
        z0: i32,
        x1: i32,
        y1: i32,
        z1: i32,
        state: BlockState,
    ) {
        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    self.set(x, y, z, state);
                }
            }
        }
    }

    fn build_pillar(&mut self, x: i32, start_y: i32, z: i32, mat: BlockState) {
        if !(0..16).contains(&x) || !(0..16).contains(&z) {
            return;
        }
        let ux = x as u8;
        let uz = z as u8;
        for step in 0..12 {
            let y = start_y - step;
            if y < -63 {
                break;
            }
            let existing = fast_block_at(self.snapshot, ux, y, uz);
            if !is_natural_foliage_or_fluid(existing) && existing != AIR {
                break;
            }
            self.set(x, y, z, mat);
        }
    }
}

fn apply_w4_chunk_edits(
    snapshot: &mut ChunkSnapshot,
    edits: &BTreeMap<LocalBlockPos, BlockState>,
) -> Result<(), NormalRegionError> {
    if edits.is_empty() {
        return Ok(());
    }
    if !snapshot.entries.windows(2).all(|w| w[0].0 < w[1].0) {
        snapshot.entries.sort_unstable_by_key(|&(pos, _)| pos);
    }
    let default_state = snapshot.default_state;
    let mut insertions = Vec::new();
    let mut remove_air = false;
    for (&local, &state) in edits {
        match snapshot.entries.binary_search_by_key(&local, |&(p, _)| p) {
            Ok(idx) => {
                if state == default_state {
                    snapshot.entries[idx].1 = default_state;
                    remove_air = true;
                } else {
                    snapshot.entries[idx].1 = state;
                }
            }
            Err(_) if state != default_state => {
                insertions.push((local, state));
            }
            Err(_) => {}
        }
    }
    if remove_air {
        snapshot
            .entries
            .retain(|&(_, state)| state != default_state);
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

fn village_palette(biome: FullOverworldBiome) -> (BlockState, BlockState, BlockState, BlockState) {
    match biome {
        FullOverworldBiome::Desert => (CUT_SANDSTONE, SANDSTONE, SANDSTONE, COBBLESTONE_ITEM_STATE),
        FullOverworldBiome::Taiga
        | FullOverworldBiome::SnowyTaiga
        | FullOverworldBiome::SnowyPlains
        | FullOverworldBiome::OldGrowthPineTaiga
        | FullOverworldBiome::OldGrowthSpruceTaiga => {
            (SPRUCE_PLANKS, SPRUCE_LOG, SPRUCE_PLANKS, SURFACE)
        }
        FullOverworldBiome::Savanna | FullOverworldBiome::SavannaPlateau => {
            (ACACIA_PLANKS, ACACIA_LOG, ACACIA_PLANKS, SURFACE)
        }
        _ => (OAK_PLANKS, OAK_LOG, DARK_OAK_PLANKS, SURFACE),
    }
}

const COBBLESTONE_ITEM_STATE: BlockState = SURFACE;
const _UNUSED_SANITY: Option<ItemId> = Some(COBBLESTONE_ITEM);

fn footprint_base_y(cols: &[ColumnBounds; 256], x0: i32, z0: i32, x1: i32, z1: i32) -> Option<i32> {
    let mut sum = 0_i32;
    let mut count = 0_i32;
    for z in z0.max(0)..=z1.min(15) {
        for x in x0.max(0)..=x1.min(15) {
            let gy = cols[z as usize * 16 + x as usize].ground_y;
            if gy > i32::MIN {
                sum += gy;
                count += 1;
            }
        }
    }
    if count == 0 { None } else { Some(sum / count) }
}

fn paint_village_well(painter: &mut ChunkPainter<'_>, base_y: i32, biome: FullOverworldBiome) {
    let (_, log, roof, cobble) = village_palette(biome);
    painter.fill_box(5, base_y + 1, 5, 10, base_y + 6, 10, AIR);
    for z in 5..=10 {
        for x in 5..=10 {
            painter.build_pillar(x, base_y, z, cobble);
            painter.set(x, base_y, z, cobble);
        }
    }
    // 4x4 rim + 2x2 deep water shaft.
    painter.fill_box(6, base_y + 1, 6, 9, base_y + 1, 9, cobble);
    for z in 7..=8 {
        for x in 7..=8 {
            painter.fill_box(x, base_y - 3, z, x, base_y + 1, z, WATER);
        }
    }
    for (cx, cz) in [(6, 6), (9, 6), (6, 9), (9, 9)] {
        painter.fill_box(cx, base_y + 2, cz, cx, base_y + 4, cz, log);
    }
    painter.fill_box(6, base_y + 5, 6, 9, base_y + 5, 9, roof);
    painter.set(5, base_y + 2, 6, TORCH);
    painter.set(10, base_y + 2, 9, TORCH);
}

fn paint_village_blacksmith(
    painter: &mut ChunkPainter<'_>,
    base_y: i32,
    biome: FullOverworldBiome,
) {
    let (planks, log, _, cobble) = village_palette(biome);
    painter.fill_box(3, base_y + 1, 3, 12, base_y + 6, 11, AIR);
    for z in 3..=11 {
        for x in 3..=12 {
            painter.build_pillar(x, base_y, z, cobble);
            painter.set(x, base_y, z, cobble);
        }
    }
    // Enclosed room on x=7..=12, z=3..=9 + open porch x=3..=6, z=3..=9.
    painter.fill_box(7, base_y + 1, 3, 12, base_y + 3, 9, planks);
    painter.fill_box(8, base_y + 1, 4, 11, base_y + 3, 8, AIR);
    // Corner logs + doorway facing porch.
    for (lx, lz) in [(3, 3), (3, 9), (7, 3), (7, 9), (12, 3), (12, 9)] {
        painter.fill_box(lx, base_y + 1, lz, lx, base_y + 4, lz, log);
    }
    painter.set(7, base_y + 1, 6, AIR);
    painter.set(7, base_y + 2, 6, AIR);
    painter.set(9, base_y + 2, 3, GLASS);
    painter.set(10, base_y + 2, 3, GLASS);
    painter.set(12, base_y + 2, 6, GLASS);
    // Roof slab in stone/cobble.
    painter.fill_box(3, base_y + 4, 3, 12, base_y + 4, 9, cobble);
    // Forge lava basin & iron bars on porch.
    painter.fill_box(4, base_y + 1, 4, 5, base_y + 2, 5, cobble);
    painter.set(4, base_y + 1, 5, LAVA);
    painter.set(4, base_y + 2, 5, IRON_BARS);
    painter.set(5, base_y + 1, 4, FURNACE);
    painter.set(5, base_y + 2, 4, FURNACE);
    painter.set(8, base_y + 1, 8, CRAFTING_TABLE);
    painter.set(9, base_y + 3, 6, TORCH);
    // Fixed Blacksmith chest at local (10, 6) -> VillageBlacksmith loot table!
    painter.set(10, base_y + 1, 6, CHEST);
}

fn paint_village_house(
    painter: &mut ChunkPainter<'_>,
    base_y: i32,
    biome: FullOverworldBiome,
    chest_pos: (i32, i32),
) {
    let (planks, log, roof, cobble) = village_palette(biome);
    painter.fill_box(3, base_y + 1, 3, 10, base_y + 6, 10, AIR);
    for z in 3..=10 {
        for x in 3..=10 {
            painter.build_pillar(x, base_y, z, cobble);
            painter.set(x, base_y, z, planks);
        }
    }
    painter.fill_box(3, base_y + 1, 3, 10, base_y + 3, 10, planks);
    painter.fill_box(4, base_y + 1, 4, 9, base_y + 3, 9, AIR);
    for (lx, lz) in [(3, 3), (10, 3), (3, 10), (10, 10)] {
        painter.fill_box(lx, base_y + 1, lz, lx, base_y + 3, lz, log);
    }
    // Doorway + windows + pitched roof.
    painter.set(6, base_y + 1, 3, AIR);
    painter.set(6, base_y + 2, 3, AIR);
    painter.set(3, base_y + 2, 6, GLASS);
    painter.set(10, base_y + 2, 6, GLASS);
    painter.set(6, base_y + 2, 10, GLASS);
    painter.fill_box(3, base_y + 4, 3, 10, base_y + 4, 10, roof);
    painter.fill_box(4, base_y + 5, 4, 9, base_y + 5, 9, roof);
    painter.set(5, base_y + 2, 8, TORCH);
    painter.set(4, base_y + 1, 8, CRAFTING_TABLE);
    painter.set(chest_pos.0, base_y + 1, chest_pos.1, CHEST);
}

fn paint_village_farm(painter: &mut ChunkPainter<'_>, base_y: i32, biome: FullOverworldBiome) {
    let (planks, log, _, cobble) = village_palette(biome);
    painter.fill_box(2, base_y + 1, 2, 13, base_y + 5, 11, AIR);
    for z in 2..=11 {
        for x in 2..=13 {
            painter.build_pillar(x, base_y, z, cobble);
            painter.set(x, base_y, z, SURFACE);
        }
    }
    // Border frame + irrigated trough + hay bales + pumpkin + supply chest at (11, 4).
    for x in 2..=9 {
        painter.set(x, base_y + 1, 2, log);
        painter.set(x, base_y + 1, 9, log);
    }
    for z in 2..=9 {
        painter.set(2, base_y + 1, z, log);
        painter.set(9, base_y + 1, z, log);
    }
    painter.fill_box(5, base_y, 3, 6, base_y, 8, WATER);
    painter.fill_box(10, base_y, 2, 13, base_y, 6, planks);
    painter.fill_box(11, base_y + 1, 2, 12, base_y + 2, 3, HAY_BLOCK);
    painter.set(12, base_y + 1, 5, CARVED_PUMPKIN);
    painter.set(10, base_y + 2, 4, TORCH);
    painter.set(11, base_y + 1, 4, CHEST);
}

fn paint_village_watchtower(
    painter: &mut ChunkPainter<'_>,
    base_y: i32,
    biome: FullOverworldBiome,
) {
    let (planks, log, _, cobble) = village_palette(biome);
    painter.fill_box(4, base_y + 1, 4, 11, base_y + 11, 11, AIR);
    for z in 4..=11 {
        for x in 4..=11 {
            painter.build_pillar(x, base_y, z, cobble);
            painter.set(x, base_y, z, cobble);
        }
    }
    painter.fill_box(4, base_y + 1, 4, 11, base_y + 8, 11, cobble);
    painter.fill_box(5, base_y + 1, 5, 10, base_y + 8, 10, AIR);
    for (lx, lz) in [(4, 4), (11, 4), (4, 11), (11, 11)] {
        painter.fill_box(lx, base_y + 1, lz, lx, base_y + 9, lz, log);
    }
    painter.fill_box(5, base_y + 4, 5, 10, base_y + 4, 10, planks);
    painter.set(7, base_y + 1, 4, AIR);
    painter.set(7, base_y + 2, 4, AIR);
    painter.set(4, base_y + 6, 7, GLASS);
    painter.set(11, base_y + 6, 7, GLASS);
    painter.fill_box(4, base_y + 9, 4, 11, base_y + 9, 11, planks);
    painter.fill_box(5, base_y + 9, 5, 10, base_y + 9, 10, AIR);
    painter.set(9, base_y + 1, 9, BOOKSHELF);
    painter.set(9, base_y + 2, 9, BOOKSHELF);
    painter.set(5, base_y + 2, 5, TORCH);
    painter.set(4, base_y + 10, 4, TORCH);
    painter.set(11, base_y + 10, 11, TORCH);
    painter.set(6, base_y + 1, 9, CHEST);
}

fn paint_desert_pyramid(painter: &mut ChunkPainter<'_>, base_y: i32) {
    // Stepped sandstone exterior 15x15 centered at x=1..=15, z=1..=15 (shifted inside 1..=14 for 100% margin).
    painter.fill_box(1, base_y + 1, 1, 14, base_y + 9, 14, AIR);
    for z in 1..=14 {
        for x in 1..=14 {
            painter.build_pillar(x, base_y, z, SANDSTONE);
            painter.set(x, base_y, z, SANDSTONE);
        }
    }
    for layer in 1..=6 {
        let lo = 1 + layer;
        let hi = 14 - layer;
        if lo <= hi {
            painter.fill_box(lo, base_y + layer, lo, hi, base_y + layer, hi, SANDSTONE);
        }
    }
    // Hollow inner chamber + chiseled front doorway + terracotta emblem.
    painter.fill_box(4, base_y + 1, 4, 11, base_y + 5, 11, AIR);
    painter.fill_box(7, base_y + 1, 1, 8, base_y + 2, 3, AIR);
    painter.set(6, base_y + 2, 1, CHISELED_SANDSTONE);
    painter.set(9, base_y + 2, 1, CHISELED_SANDSTONE);
    painter.set(7, base_y + 1, 7, ORANGE_TERRACOTTA);
    painter.set(8, base_y + 1, 8, ORANGE_TERRACOTTA);
    painter.set(7, base_y + 1, 8, CUT_SANDSTONE);
    painter.set(8, base_y + 1, 7, BLUE_TERRACOTTA);
    // Underground vault (10 blocks below chamber center) with TNT pit & 4 DesertPyramid chests!
    let vault_y = (base_y - 10).max(-55);
    painter.fill_box(7, vault_y + 1, 7, 8, base_y, 8, AIR);
    painter.fill_box(5, vault_y - 1, 4, 11, vault_y + 3, 10, AIR);
    painter.fill_box(5, vault_y - 1, 4, 11, vault_y - 1, 10, CUT_SANDSTONE);
    // Surrounding sandstone casing + TNT center + 4 chests at exact fixed (lx, lz) specs.
    painter.fill_box(7, vault_y - 2, 6, 9, vault_y - 2, 8, TNT);
    painter.set(6, vault_y, 7, CHEST);
    painter.set(10, vault_y, 7, CHEST);
    painter.set(8, vault_y, 5, CHEST);
    painter.set(8, vault_y, 9, CHEST);
}

fn paint_jungle_temple(painter: &mut ChunkPainter<'_>, base_y: i32) {
    painter.fill_box(2, base_y + 1, 2, 13, base_y + 8, 13, AIR);
    for z in 2..=13 {
        for x in 2..=13 {
            painter.build_pillar(x, base_y, z, COBBLESTONE_ITEM_STATE);
            painter.set(x, base_y, z, MOSSY_COBBLESTONE);
        }
    }
    painter.fill_box(2, base_y + 1, 2, 13, base_y + 4, 13, MOSSY_COBBLESTONE);
    painter.fill_box(4, base_y + 5, 4, 11, base_y + 6, 11, CHISELED_STONE_BRICKS);
    painter.fill_box(3, base_y + 1, 3, 12, base_y + 3, 12, AIR);
    painter.set(7, base_y + 1, 2, AIR);
    painter.set(7, base_y + 2, 2, AIR);
    painter.set(2, base_y + 2, 6, VINE_WEST);
    painter.set(13, base_y + 2, 9, VINE_EAST);
    // Cellar vault 4 blocks down with 2 JungleTemple chests at (5, 8) and (11, 8).
    let cellar_y = (base_y - 4).max(-55);
    painter.fill_box(4, cellar_y, 6, 12, base_y, 10, MOSSY_COBBLESTONE);
    painter.fill_box(5, cellar_y + 1, 7, 11, cellar_y + 3, 9, AIR);
    painter.set(7, base_y, 5, AIR);
    painter.set(8, cellar_y + 2, 7, TORCH);
    painter.set(5, cellar_y + 1, 8, CHEST);
    painter.set(11, cellar_y + 1, 8, CHEST);
}

fn paint_witch_hut(painter: &mut ChunkPainter<'_>, base_y: i32) {
    let deck_y = base_y + 3;
    painter.fill_box(4, base_y + 1, 4, 11, deck_y + 5, 11, AIR);
    for (lx, lz) in [(5, 5), (10, 5), (5, 10), (10, 10)] {
        painter.build_pillar(lx, deck_y - 1, lz, OAK_LOG);
        painter.fill_box(lx, base_y, lz, lx, deck_y, lz, OAK_LOG);
    }
    painter.fill_box(5, deck_y, 5, 10, deck_y, 10, SPRUCE_PLANKS);
    painter.fill_box(5, deck_y + 1, 5, 10, deck_y + 3, 10, SPRUCE_PLANKS);
    painter.fill_box(6, deck_y + 1, 6, 9, deck_y + 3, 9, AIR);
    painter.fill_box(5, deck_y + 4, 5, 10, deck_y + 4, 10, SPRUCE_PLANKS);
    painter.set(7, deck_y + 1, 5, AIR);
    painter.set(7, deck_y + 2, 5, AIR);
    painter.set(6, deck_y + 1, 9, CAULDRON);
    painter.set(7, deck_y + 1, 9, CRAFTING_TABLE);
    painter.set(9, deck_y + 1, 6, RED_MUSHROOM);
    painter.set(9, deck_y + 2, 8, TORCH);
    painter.set(8, deck_y + 1, 9, CHEST);
}

fn paint_shipwreck(painter: &mut ChunkPainter<'_>, floor_y: i32, water_top_y: i32) {
    let is_submerged = water_top_y >= floor_y + 2;
    let fill_inside = if is_submerged { WATER } else { AIR };
    // Hull at x=1..=14, z=5..=9, sitting at floor_y + 1..=floor_y + 5.
    for z in 5..=9 {
        for x in 1..=14 {
            painter.build_pillar(x, floor_y, z, DARK_OAK_PLANKS);
            painter.set(x, floor_y + 1, z, OAK_PLANKS);
        }
    }
    painter.fill_box(1, floor_y + 2, 5, 14, floor_y + 4, 9, SPRUCE_PLANKS);
    painter.fill_box(2, floor_y + 2, 6, 13, floor_y + 4, 8, fill_inside);
    // Deck & mast.
    painter.fill_box(2, floor_y + 4, 6, 13, floor_y + 4, 8, OAK_PLANKS);
    painter.fill_box(8, floor_y + 2, 7, 8, floor_y + 10, 7, OAK_LOG);
    // Two chests inside hull: (5, 7) Supply + (11, 7) Treasure!
    painter.set(5, floor_y + 2, 7, CHEST);
    painter.set(11, floor_y + 2, 7, CHEST);
}

fn paint_ruined_portal(painter: &mut ChunkPainter<'_>, base_y: i32) {
    painter.fill_box(4, base_y + 1, 5, 11, base_y + 7, 10, AIR);
    // Netherrack/magma pad.
    for z in 5..=10 {
        for x in 4..=11 {
            let mat = if (x + z) % 4 == 0 {
                MAGMA_BLOCK
            } else {
                NETHERRACK
            };
            painter.build_pillar(x, base_y, z, NETHERRACK);
            painter.set(x, base_y, z, mat);
        }
    }
    // Stone brick plinth + incomplete obsidian/crying_obsidian arch + gold block.
    painter.fill_box(5, base_y + 1, 7, 9, base_y + 1, 8, STONE_BRICKS);
    painter.set(6, base_y + 1, 7, CRACKED_STONE_BRICKS);
    painter.set(9, base_y + 1, 7, MOSSY_STONE_BRICKS);
    painter.fill_box(6, base_y + 2, 7, 8, base_y + 2, 7, OBSIDIAN);
    painter.set(6, base_y + 3, 7, OBSIDIAN);
    painter.set(6, base_y + 4, 7, CRYING_OBSIDIAN);
    painter.set(6, base_y + 5, 7, OBSIDIAN);
    painter.set(7, base_y + 5, 7, CRYING_OBSIDIAN);
    painter.set(8, base_y + 3, 7, OBSIDIAN);
    painter.set(8, base_y + 2, 8, GOLD_BLOCK);
    painter.set(10, base_y + 1, 8, CHEST);
}

fn paint_simple_dungeon(painter: &mut ChunkPainter<'_>, floor_y: i32) {
    // 7x7x5 dungeon room at x=5..=11, z=5..=11, y=floor_y..=floor_y+4.
    painter.fill_box(5, floor_y, 5, 11, floor_y + 4, 11, MOSSY_COBBLESTONE);
    for z in 5..=11 {
        for x in 5..=11 {
            if (x ^ z) & 1 == 0 {
                painter.set(x, floor_y, z, COBBLESTONE_ITEM_STATE);
            }
        }
    }
    painter.fill_box(6, floor_y + 1, 6, 10, floor_y + 3, 10, AIR);
    painter.set(8, floor_y + 1, 8, SPAWNER);
    painter.set(6, floor_y + 1, 6, CHEST);
    painter.set(10, floor_y + 1, 10, CHEST);
}

fn paint_mineshaft(painter: &mut ChunkPainter<'_>, floor_y: i32) {
    // 14x5x5 corridor at x=1..=14, z=5..=9, y=floor_y..=floor_y+4.
    painter.fill_box(1, floor_y, 5, 14, floor_y, 9, OAK_PLANKS);
    painter.fill_box(1, floor_y + 1, 5, 14, floor_y + 3, 9, AIR);
    for px in [3, 8, 12] {
        painter.fill_box(px, floor_y + 1, 5, px, floor_y + 3, 5, OAK_FENCE);
        painter.fill_box(px, floor_y + 1, 9, px, floor_y + 3, 9, OAK_FENCE);
        painter.fill_box(px, floor_y + 3, 5, px, floor_y + 3, 9, OAK_PLANKS);
        painter.set(px, floor_y + 2, 6, TORCH);
    }
    for rx in 2..=13 {
        painter.set(rx, floor_y + 1, 7, RAIL);
    }
    painter.set(4, floor_y + 2, 8, COBWEB);
    painter.set(11, floor_y + 2, 6, COBWEB);
    painter.set(9, floor_y + 1, 7, CHEST);
}

/// Apply Wave 4 Overworld structures and loot chests directly into a generated `ChunkSnapshot`.
pub(super) fn decorate_full_overworld_w4_structures(
    seed: i64,
    biomes: &ChunkBiomeGrid,
    snapshot: &mut ChunkSnapshot,
) -> Result<(), NormalRegionError> {
    let chunk = snapshot.position;
    let surface_biome = biomes.surface[10];
    let surf_kind = surface_structure_for_chunk(seed, chunk, surface_biome);
    let under_kind = underground_structure_for_chunk(seed, chunk);
    if surf_kind.is_none() && under_kind.is_none() {
        return Ok(());
    }

    let cols = scan_column_bounds(snapshot);
    let mut painter = ChunkPainter::new(snapshot);

    if let Some(kind) = surf_kind {
        match kind {
            StructureKind::VillageWell => {
                if let Some(base_y) = footprint_base_y(&cols, 5, 5, 10, 10)
                    && base_y >= 63
                {
                    paint_village_well(&mut painter, base_y, surface_biome);
                }
            }
            StructureKind::VillageBlacksmith => {
                if let Some(base_y) = footprint_base_y(&cols, 3, 3, 12, 11)
                    && base_y >= 63
                {
                    paint_village_blacksmith(&mut painter, base_y, surface_biome);
                }
            }
            StructureKind::VillageHouse => {
                if let Some(base_y) = footprint_base_y(&cols, 3, 3, 10, 10)
                    && base_y >= 63
                {
                    paint_village_house(&mut painter, base_y, surface_biome, (6, 6));
                }
            }
            StructureKind::VillageFarm => {
                if let Some(base_y) = footprint_base_y(&cols, 2, 2, 13, 11)
                    && base_y >= 63
                {
                    paint_village_farm(&mut painter, base_y, surface_biome);
                }
            }
            StructureKind::VillageWatchtower => {
                if let Some(base_y) = footprint_base_y(&cols, 4, 4, 11, 11)
                    && base_y >= 63
                {
                    paint_village_watchtower(&mut painter, base_y, surface_biome);
                }
            }
            StructureKind::DesertPyramid => {
                if let Some(base_y) = footprint_base_y(&cols, 1, 1, 14, 14)
                    && base_y >= 63
                {
                    paint_desert_pyramid(&mut painter, base_y);
                }
            }
            StructureKind::JungleTemple => {
                if let Some(base_y) = footprint_base_y(&cols, 2, 2, 13, 13)
                    && base_y >= 63
                {
                    paint_jungle_temple(&mut painter, base_y);
                }
            }
            StructureKind::WitchHut => {
                if let Some(base_y) = footprint_base_y(&cols, 4, 4, 11, 11)
                    && base_y >= 61
                {
                    paint_witch_hut(&mut painter, base_y);
                }
            }
            StructureKind::Shipwreck => {
                if let Some(floor_y) = footprint_base_y(&cols, 2, 5, 13, 9) {
                    let water_top = cols.iter().map(|c| c.water_top_y).max().unwrap_or(i32::MIN);
                    let placed_y = floor_y.max(30);
                    paint_shipwreck(&mut painter, placed_y, water_top);
                }
            }
            StructureKind::RuinedPortal => {
                if let Some(base_y) = footprint_base_y(&cols, 4, 5, 11, 10)
                    && base_y >= 63
                {
                    paint_ruined_portal(&mut painter, base_y);
                }
            }
            StructureKind::SimpleDungeon | StructureKind::Mineshaft => {}
        }
    }

    if let Some(kind) = under_kind {
        let min_surface = cols
            .iter()
            .filter(|c| c.ground_y > i32::MIN)
            .map(|c| c.ground_y)
            .min()
            .unwrap_or(64);
        if min_surface >= 38 {
            let h = splitmix64(
                (seed as u64)
                    ^ UNDERGROUND_SALT
                    ^ (i64::from(chunk.x) as u64)
                    ^ (i64::from(chunk.z) as u64),
            );
            let max_floor = (min_surface - 14).min(24);
            let floor_y = (-28 + (h % 48) as i32).min(max_floor);
            if (-48..=24).contains(&floor_y) {
                match kind {
                    StructureKind::SimpleDungeon => paint_simple_dungeon(&mut painter, floor_y),
                    StructureKind::Mineshaft => paint_mineshaft(&mut painter, floor_y),
                    _ => {}
                }
            }
        }
    }

    let edits = painter.edits;
    apply_w4_chunk_edits(snapshot, &edits)
}

#[cfg(test)]
mod tests {
    use super::super::{GRASS, STONE};
    use super::*;

    fn make_flat_chunk(pos: ChunkPos, surface_y: i32) -> ChunkSnapshot {
        let mut entries = Vec::new();
        for x in 0..16_u8 {
            for z in 0..16_u8 {
                for y in -64..surface_y {
                    entries.push((LocalBlockPos { x, y, z }, STONE));
                }
                entries.push((LocalBlockPos { x, y: surface_y, z }, GRASS));
            }
        }
        entries.sort_by_key(|&(p, _)| p);
        ChunkSnapshot {
            position: pos,
            default_state: AIR,
            entries,
        }
    }

    fn biome_grid(biome: FullOverworldBiome) -> ChunkBiomeGrid {
        ChunkBiomeGrid {
            surface: [biome; 16],
            has_deep_dark: false,
            wire_sections: [[biome.wire_id(); 64]; 24],
        }
    }

    #[test]
    fn w4_all_structure_kinds_generate_valid_chunks_and_consistent_loot()
    -> Result<(), NormalRegionError> {
        let cases: &[(&str, FullOverworldBiome, StructureKind, usize)] = &[
            (
                "village_blacksmith",
                FullOverworldBiome::Plains,
                StructureKind::VillageBlacksmith,
                1,
            ),
            (
                "village_house",
                FullOverworldBiome::Taiga,
                StructureKind::VillageHouse,
                1,
            ),
            (
                "village_farm",
                FullOverworldBiome::Savanna,
                StructureKind::VillageFarm,
                1,
            ),
            (
                "village_watchtower",
                FullOverworldBiome::Plains,
                StructureKind::VillageWatchtower,
                1,
            ),
            (
                "desert_pyramid",
                FullOverworldBiome::Desert,
                StructureKind::DesertPyramid,
                4,
            ),
            (
                "jungle_temple",
                FullOverworldBiome::Jungle,
                StructureKind::JungleTemple,
                2,
            ),
            (
                "witch_hut",
                FullOverworldBiome::Swamp,
                StructureKind::WitchHut,
                1,
            ),
            (
                "shipwreck",
                FullOverworldBiome::Beach,
                StructureKind::Shipwreck,
                2,
            ),
            (
                "ruined_portal",
                FullOverworldBiome::Forest,
                StructureKind::RuinedPortal,
                1,
            ),
        ];

        for &(label, biome, expected_kind, expected_chests) in cases {
            let mut found = None;
            'search: for cx in 1..60 {
                for cz in 1..60 {
                    let pos = ChunkPos { x: cx, z: cz };
                    if surface_structure_for_chunk(42, pos, biome) == Some(expected_kind) {
                        found = Some(pos);
                        break 'search;
                    }
                }
            }
            let chunk = found.ok_or(NormalRegionError::AllocationCapacity)?;
            assert_eq!(
                surface_structure_for_chunk(42, chunk, biome),
                Some(expected_kind),
                "expected to find chunk for {label}"
            );
            let mut snap = make_flat_chunk(chunk, 68);
            decorate_full_overworld_w4_structures(42, &biome_grid(biome), &mut snap)?;
            assert!(snap.entries.windows(2).all(|w| w[0].0 < w[1].0));

            let chests: Vec<LocalBlockPos> = snap
                .entries
                .iter()
                .filter_map(|&(lp, st)| (st == CHEST && lp.y >= 30).then_some(lp))
                .collect();
            assert_eq!(chests.len(), expected_chests, "{label} chest count");
            for lp in chests {
                let wpos = BlockPos {
                    x: chunk.x * 16 + i32::from(lp.x),
                    y: lp.y,
                    z: chunk.z * 16 + i32::from(lp.z),
                };
                let loot = resolve_structure_chest_loot(42, wpos, biome);
                let non_empty = loot
                    .map(|slots| slots.iter().flatten().count())
                    .unwrap_or(0);
                assert!(
                    non_empty >= 4,
                    "{label} chest at {wpos:?} had loot={non_empty}"
                );
                // Same seed + pos produces identical loot; offset by 1 must be None.
                assert_eq!(loot, resolve_structure_chest_loot(42, wpos, biome));
                assert_eq!(
                    resolve_structure_chest_loot(
                        42,
                        BlockPos {
                            x: wpos.x + 1,
                            ..wpos
                        },
                        biome
                    ),
                    None
                );
            }
        }

        // Also verify underground SimpleDungeon & Mineshaft.
        for kind in [StructureKind::SimpleDungeon, StructureKind::Mineshaft] {
            let mut found = None;
            'search_u: for cx in 1..40 {
                for cz in 1..40 {
                    let pos = ChunkPos { x: cx, z: cz };
                    if underground_structure_for_chunk(42, pos) == Some(kind) {
                        found = Some(pos);
                        break 'search_u;
                    }
                }
            }
            let chunk = found.ok_or(NormalRegionError::AllocationCapacity)?;
            assert_eq!(underground_structure_for_chunk(42, chunk), Some(kind));
            let mut snap = make_flat_chunk(chunk, 68);
            decorate_full_overworld_w4_structures(
                42,
                &biome_grid(FullOverworldBiome::Plains),
                &mut snap,
            )?;
            let chest_count = snap
                .entries
                .iter()
                .filter(|&&(lp, st)| st == CHEST && lp.y <= 24)
                .count();
            assert!(chest_count >= 1, "expected underground chest for {kind:?}");
            for &(lp, st) in &snap.entries {
                if st == CHEST && lp.y <= 24 {
                    let wpos = BlockPos {
                        x: chunk.x * 16 + i32::from(lp.x),
                        y: lp.y,
                        z: chunk.z * 16 + i32::from(lp.z),
                    };
                    let loot = resolve_structure_chest_loot(42, wpos, FullOverworldBiome::Plains);
                    assert!(loot.is_some_and(|s| s.iter().flatten().count() >= 4));
                }
            }
        }
        Ok(())
    }
}
