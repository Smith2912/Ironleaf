//! Bounded resident Normal region and private chunk payload staging.
//! Staging uses the qualified Plains-only configuration.
mod structures;
pub mod vanilla_adapter;
mod vegetation;

pub use structures::{StructureKind, StructureLootTable, resolve_structure_chest_loot};

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use crate::{
    edit_owner::{ChunkEditor, EditError, MAXIMUM_STAGED_WORLD_ENTRIES},
    lifecycle::{UnloadPolicy, UnloadReport},
    loading_chunk::{
        CHUNK_CELLS, CandidateChunkError, MAXIMUM_CHUNK_BYTES, MappedChunkLimits,
        render_mapped_editor_chunk, render_mapped_snapshot_chunk,
        stage_single_editor_chunk_compressed_with_light,
    },
    mining_rates::OrdinaryHardness,
    section_projection::{
        MapLimits, ProjectionCredits, ProjectionError, StateMapping, StateRegistryMap,
    },
    session::{
        PreparedSessionEdit, SessionCommandResult, SessionError, SessionLimits, WorldSession,
    },
};
use ironleaf_java::{
    core_profile::{CandidateCoreProfile, CoreProfileError},
    section_wire::{FiniteBlockCatalogue, SectionError},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, VanillaBlockState};
use ironleaf_sim::{
    BlockCommand, BlockEvent,
    crafting::{ExtendedRecipeRules, ExtendedSurvivalItems, FullSurvivalItems, RecipeRules},
    inventory::ItemId,
    mining_tools::{ToolFamily, ToolTier},
    survival_mechanics::{FurnaceCatalog, MeleeWeaponCatalog, melee_attack_damage},
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, encode_compressed},
};
use ironleaf_world::{
    ChunkSnapshot, SnapshotCaptureError,
    chunk_light::BlockLightProps,
    normal_surface_preview::{
        NormalDepthMaterials, NormalSurfacePreviewError, OverworldBiome, OverworldDepthGenerator,
        materialize_normal_depth_preview, materialize_normal_surface_preview,
    },
    overworld_biomes::{ChunkBiomeGrid, OverworldBiomeSampler},
    overworld_environment::{
        EnvironmentMaterials, FullOverworldMaterials, OverworldEnvironmentError,
        apply_environment_to_chunk, apply_full_overworld_w1_to_chunk, chunk_in_spawn_radius,
    },
};

pub const REGION_CHUNKS: usize = 9;
pub const REGION_CHUNK_BIOMES: usize = 24 * 64;
pub const STREAMING_OVERWORLD_RADIUS: i32 = 12;
pub const CHUNK_WITH_LIGHT_PACKET_ID: i32 = 0x2e;
pub const AIR: BlockState = BlockState(2);
pub const SURFACE: BlockState = BlockState(9);
pub const STONE: BlockState = BlockState(10);
pub const GRASS: BlockState = BlockState(11);
pub const DIRT: BlockState = BlockState(12);
pub const BEDROCK: BlockState = BlockState(13);
pub const OAK_LOG: BlockState = BlockState(14);
pub const OAK_LEAVES: BlockState = BlockState(15);
pub const SHORT_GRASS: BlockState = BlockState(16);
pub const OAK_PLANKS: BlockState = BlockState(17);
pub const CRAFTING_TABLE: BlockState = BlockState(18);
pub const WATER: BlockState = BlockState(19);
pub const SAND: BlockState = BlockState(20);
pub const GRAVEL: BlockState = BlockState(21);
pub const DEEPSLATE: BlockState = BlockState(22);
pub const COAL_ORE: BlockState = BlockState(23);
pub const IRON_ORE: BlockState = BlockState(24);
pub const COPPER_ORE: BlockState = BlockState(25);
pub const BIRCH_LOG: BlockState = BlockState(26);
pub const BIRCH_LEAVES: BlockState = BlockState(27);
pub const SPRUCE_LOG: BlockState = BlockState(28);
pub const SPRUCE_LEAVES: BlockState = BlockState(29);
pub const DANDELION: BlockState = BlockState(30);
pub const POPPY: BlockState = BlockState(31);
pub const TORCH: BlockState = BlockState(32);
pub const WALL_TORCH_NORTH: BlockState = BlockState(33);
pub const WALL_TORCH_SOUTH: BlockState = BlockState(34);
pub const WALL_TORCH_WEST: BlockState = BlockState(35);
pub const WALL_TORCH_EAST: BlockState = BlockState(36);
pub const FURNACE: BlockState = BlockState(37);
pub const FURNACE_LIT: BlockState = BlockState(38);
pub const CHEST: BlockState = BlockState(39);
pub const LAVA: BlockState = BlockState(40);
pub const RED_SAND: BlockState = BlockState(41);
pub const SANDSTONE: BlockState = BlockState(42);
pub const CLAY: BlockState = BlockState(43);
pub const MUD: BlockState = BlockState(44);
pub const ROOTED_DIRT: BlockState = BlockState(45);
pub const COARSE_DIRT: BlockState = BlockState(46);
pub const PODZOL: BlockState = BlockState(47);
pub const GRANITE: BlockState = BlockState(48);
pub const DIORITE: BlockState = BlockState(49);
pub const ANDESITE: BlockState = BlockState(50);
pub const CALCITE: BlockState = BlockState(51);
pub const OBSIDIAN: BlockState = BlockState(52);
pub const SNOW_LAYER: BlockState = BlockState(53);
pub const SNOW_BLOCK: BlockState = BlockState(54);
pub const POWDER_SNOW: BlockState = BlockState(55);
pub const ICE: BlockState = BlockState(56);
pub const SCULK: BlockState = BlockState(57);
pub const GOLD_ORE: BlockState = BlockState(58);
pub const DEEPSLATE_GOLD_ORE: BlockState = BlockState(59);
pub const DEEPSLATE_IRON_ORE: BlockState = BlockState(60);
pub const DEEPSLATE_COAL_ORE: BlockState = BlockState(61);
pub const LAPIS_ORE: BlockState = BlockState(62);
pub const DEEPSLATE_LAPIS_ORE: BlockState = BlockState(63);
pub const DIAMOND_ORE: BlockState = BlockState(64);
pub const DEEPSLATE_DIAMOND_ORE: BlockState = BlockState(65);
pub const REDSTONE_ORE: BlockState = BlockState(66);
pub const DEEPSLATE_REDSTONE_ORE: BlockState = BlockState(67);
pub const EMERALD_ORE: BlockState = BlockState(68);
pub const DEEPSLATE_EMERALD_ORE: BlockState = BlockState(69);
pub const DEEPSLATE_COPPER_ORE: BlockState = BlockState(70);
pub const TUFF: BlockState = BlockState(71);
pub const SULFUR: BlockState = BlockState(72);
pub const CINNABAR: BlockState = BlockState(73);
pub const SCULK_CATALYST: BlockState = BlockState(74);
pub const DRIPSTONE_BLOCK: BlockState = BlockState(75);
pub const POINTED_DRIPSTONE_UP: BlockState = BlockState(76);
pub const POINTED_DRIPSTONE_DOWN: BlockState = BlockState(77);
pub const SULFUR_SPIKE_UP: BlockState = BlockState(78);
pub const CAVE_VINES_LIT: BlockState = BlockState(79);
pub const CAVE_VINES_PLANT_LIT: BlockState = BlockState(80);
pub const MOSS_CARPET: BlockState = BlockState(81);
pub const MOSS_BLOCK: BlockState = BlockState(82);
pub const JUNGLE_LOG: BlockState = BlockState(1100);
pub const ACACIA_LOG: BlockState = BlockState(1101);
pub const CHERRY_LOG: BlockState = BlockState(1102);
pub const DARK_OAK_LOG: BlockState = BlockState(1103);
pub const PALE_OAK_LOG: BlockState = BlockState(1104);
pub const MANGROVE_LOG: BlockState = BlockState(1105);
pub const MANGROVE_ROOTS: BlockState = BlockState(1106);
pub const JUNGLE_LEAVES: BlockState = BlockState(1107);
pub const ACACIA_LEAVES: BlockState = BlockState(1108);
pub const CHERRY_LEAVES: BlockState = BlockState(1109);
pub const DARK_OAK_LEAVES: BlockState = BlockState(1110);
pub const PALE_OAK_LEAVES: BlockState = BlockState(1111);
pub const MANGROVE_LEAVES: BlockState = BlockState(1112);
pub const AZALEA_LEAVES: BlockState = BlockState(1113);
pub const FLOWERING_AZALEA_LEAVES: BlockState = BlockState(1114);
pub const BAMBOO: BlockState = BlockState(1115);
pub const BROWN_MUSHROOM_BLOCK: BlockState = BlockState(1116);
pub const RED_MUSHROOM_BLOCK: BlockState = BlockState(1117);
pub const MUSHROOM_STEM: BlockState = BlockState(1118);
pub const FERN: BlockState = BlockState(1119);
pub const DEAD_BUSH: BlockState = BlockState(1120);
pub const SEAGRASS: BlockState = BlockState(1121);
pub const TALL_GRASS_UPPER: BlockState = BlockState(1122);
pub const TALL_GRASS_LOWER: BlockState = BlockState(1123);
pub const CACTUS: BlockState = BlockState(1124);
pub const SUGAR_CANE: BlockState = BlockState(1125);
pub const LILY_PAD: BlockState = BlockState(1126);
pub const VINE_EAST: BlockState = BlockState(1127);
pub const VINE_NORTH: BlockState = BlockState(1128);
pub const VINE_SOUTH: BlockState = BlockState(1129);
pub const VINE_WEST: BlockState = BlockState(1130);
pub const BLUE_ORCHID: BlockState = BlockState(1131);
pub const ALLIUM: BlockState = BlockState(1132);
pub const AZURE_BLUET: BlockState = BlockState(1133);
pub const RED_TULIP: BlockState = BlockState(1134);
pub const OXEYE_DAISY: BlockState = BlockState(1135);
pub const CORNFLOWER: BlockState = BlockState(1136);
pub const BROWN_MUSHROOM: BlockState = BlockState(1137);
pub const RED_MUSHROOM: BlockState = BlockState(1138);
pub const PINK_PETALS: BlockState = BlockState(1139);
pub const SUNFLOWER_UPPER: BlockState = BlockState(1140);
pub const SUNFLOWER_LOWER: BlockState = BlockState(1141);
pub const KELP: BlockState = BlockState(1142);
pub const KELP_PLANT: BlockState = BlockState(1143);
pub const MOSSY_COBBLESTONE: BlockState = BlockState(1200);
pub const STONE_BRICKS: BlockState = BlockState(1201);
pub const MOSSY_STONE_BRICKS: BlockState = BlockState(1202);
pub const CRACKED_STONE_BRICKS: BlockState = BlockState(1203);
pub const CHISELED_STONE_BRICKS: BlockState = BlockState(1204);
pub const CUT_SANDSTONE: BlockState = BlockState(1205);
pub const CHISELED_SANDSTONE: BlockState = BlockState(1206);
pub const ORANGE_TERRACOTTA: BlockState = BlockState(1207);
pub const BLUE_TERRACOTTA: BlockState = BlockState(1208);
pub const SPRUCE_PLANKS: BlockState = BlockState(1209);
pub const ACACIA_PLANKS: BlockState = BlockState(1210);
pub const DARK_OAK_PLANKS: BlockState = BlockState(1211);
pub const GLASS: BlockState = BlockState(1212);
pub const OAK_FENCE: BlockState = BlockState(1213);
pub const IRON_BARS: BlockState = BlockState(1214);
pub const HAY_BLOCK: BlockState = BlockState(1215);
pub const NETHERRACK: BlockState = BlockState(1216);
pub const MAGMA_BLOCK: BlockState = BlockState(1217);
pub const CRYING_OBSIDIAN: BlockState = BlockState(1218);
pub const GOLD_BLOCK: BlockState = BlockState(1219);
pub const SPAWNER: BlockState = BlockState(1220);
pub const COBWEB: BlockState = BlockState(1221);
pub const RAIL: BlockState = BlockState(1222);
pub const CAULDRON: BlockState = BlockState(1223);
pub const CARVED_PUMPKIN: BlockState = BlockState(1224);
pub const BOOKSHELF: BlockState = BlockState(1225);
pub const TNT: BlockState = BlockState(1226);
const OAK_LEAVES_WIRE_ID: i32 = 294;
pub const SHORT_GRASS_WIRE_ID: i32 = 2363;
pub const WATER_WIRE_ID: i32 = 89;
pub const LAVA_WIRE_ID: i32 = 105;
pub const GRANITE_WIRE_ID: i32 = 2;
pub const DIORITE_WIRE_ID: i32 = 4;
pub const ANDESITE_WIRE_ID: i32 = 6;
pub const COARSE_DIRT_WIRE_ID: i32 = 11;
pub const PODZOL_WIRE_ID: i32 = 13;
pub const SAND_WIRE_ID: i32 = 121;
pub const RED_SAND_WIRE_ID: i32 = 126;
pub const GRAVEL_WIRE_ID: i32 = 127;
pub const SANDSTONE_WIRE_ID: i32 = 677;
pub const OBSIDIAN_WIRE_ID: i32 = 4925;
pub const SNOW_LAYER_WIRE_ID: i32 = 8589;
pub const ICE_WIRE_ID: i32 = 8597;
pub const SNOW_BLOCK_WIRE_ID: i32 = 8598;
pub const CLAY_WIRE_ID: i32 = 8616;
pub const CALCITE_WIRE_ID: i32 = 30517;
pub const POWDER_SNOW_WIRE_ID: i32 = 30519;
pub const SCULK_WIRE_ID: i32 = 31000;
pub const ROOTED_DIRT_WIRE_ID: i32 = 33771;
pub const MUD_WIRE_ID: i32 = 33772;
pub const DEEPSLATE_WIRE_ID: i32 = 33774;
pub const COAL_ORE_WIRE_ID: i32 = 136;
pub const DEEPSLATE_COAL_ORE_WIRE_ID: i32 = 137;
pub const IRON_ORE_WIRE_ID: i32 = 134;
pub const DEEPSLATE_IRON_ORE_WIRE_ID: i32 = 135;
pub const COPPER_ORE_WIRE_ID: i32 = 31147;
pub const DEEPSLATE_COPPER_ORE_WIRE_ID: i32 = 31148;
pub const GOLD_ORE_WIRE_ID: i32 = 132;
pub const DEEPSLATE_GOLD_ORE_WIRE_ID: i32 = 133;
pub const LAPIS_ORE_WIRE_ID: i32 = 662;
pub const DEEPSLATE_LAPIS_ORE_WIRE_ID: i32 = 663;
pub const DIAMOND_ORE_WIRE_ID: i32 = 6863;
pub const DEEPSLATE_DIAMOND_ORE_WIRE_ID: i32 = 6864;
pub const REDSTONE_ORE_WIRE_ID: i32 = 8552;
pub const DEEPSLATE_REDSTONE_ORE_WIRE_ID: i32 = 8554;
pub const EMERALD_ORE_WIRE_ID: i32 = 11315;
pub const DEEPSLATE_EMERALD_ORE_WIRE_ID: i32 = 11316;
pub const TUFF_WIRE_ID: i32 = 26809;
pub const SULFUR_WIRE_ID: i32 = 28044;
pub const CINNABAR_WIRE_ID: i32 = 29283;
pub const SCULK_CATALYST_WIRE_ID: i32 = 31130;
pub const DRIPSTONE_BLOCK_WIRE_ID: i32 = 33565;
pub const POINTED_DRIPSTONE_UP_WIRE_ID: i32 = 33571;
pub const POINTED_DRIPSTONE_DOWN_WIRE_ID: i32 = 33573;
pub const SULFUR_SPIKE_UP_WIRE_ID: i32 = 33591;
pub const CAVE_VINES_LIT_WIRE_ID: i32 = 33606;
pub const CAVE_VINES_PLANT_LIT_WIRE_ID: i32 = 33658;
pub const MOSS_CARPET_WIRE_ID: i32 = 33663;
pub const MOSS_BLOCK_WIRE_ID: i32 = 33712;
pub const JUNGLE_LOG_WIRE_ID: i32 = 149;
pub const ACACIA_LOG_WIRE_ID: i32 = 152;
pub const CHERRY_LOG_WIRE_ID: i32 = 155;
pub const DARK_OAK_LOG_WIRE_ID: i32 = 158;
pub const PALE_OAK_LOG_WIRE_ID: i32 = 161;
pub const MANGROVE_LOG_WIRE_ID: i32 = 164;
pub const MANGROVE_ROOTS_WIRE_ID: i32 = 170;
pub const JUNGLE_LEAVES_WIRE_ID: i32 = 378;
pub const ACACIA_LEAVES_WIRE_ID: i32 = 406;
pub const CHERRY_LEAVES_WIRE_ID: i32 = 434;
pub const DARK_OAK_LEAVES_WIRE_ID: i32 = 462;
pub const PALE_OAK_LEAVES_WIRE_ID: i32 = 490;
pub const MANGROVE_LEAVES_WIRE_ID: i32 = 518;
pub const AZALEA_LEAVES_WIRE_ID: i32 = 630;
pub const FLOWERING_AZALEA_LEAVES_WIRE_ID: i32 = 658;
pub const BAMBOO_WIRE_ID: i32 = 18644;
pub const BROWN_MUSHROOM_BLOCK_WIRE_ID: i32 = 9500;
pub const RED_MUSHROOM_BLOCK_WIRE_ID: i32 = 9564;
pub const MUSHROOM_STEM_WIRE_ID: i32 = 9628;
pub const FERN_WIRE_ID: i32 = 2364;
pub const DEAD_BUSH_WIRE_ID: i32 = 2365;
pub const SEAGRASS_WIRE_ID: i32 = 2370;
pub const TALL_GRASS_UPPER_WIRE_ID: i32 = 14770;
pub const TALL_GRASS_LOWER_WIRE_ID: i32 = 14771;
pub const CACTUS_WIRE_ID: i32 = 8599;
pub const SUGAR_CANE_WIRE_ID: i32 = 8617;
pub const LILY_PAD_WIRE_ID: i32 = 10654;
pub const VINE_EAST_WIRE_ID: i32 = 10107;
pub const VINE_NORTH_WIRE_ID: i32 = 10115;
pub const VINE_SOUTH_WIRE_ID: i32 = 10119;
pub const VINE_WEST_WIRE_ID: i32 = 10122;
pub const BLUE_ORCHID_WIRE_ID: i32 = 3817;
pub const ALLIUM_WIRE_ID: i32 = 3818;
pub const AZURE_BLUET_WIRE_ID: i32 = 3819;
pub const RED_TULIP_WIRE_ID: i32 = 3820;
pub const OXEYE_DAISY_WIRE_ID: i32 = 3824;
pub const CORNFLOWER_WIRE_ID: i32 = 3825;
pub const BROWN_MUSHROOM_WIRE_ID: i32 = 3828;
pub const RED_MUSHROOM_WIRE_ID: i32 = 3829;
pub const PINK_PETALS_WIRE_ID: i32 = 33666;
pub const SUNFLOWER_UPPER_WIRE_ID: i32 = 14762;
pub const SUNFLOWER_LOWER_WIRE_ID: i32 = 14763;
pub const KELP_WIRE_ID: i32 = 18419;
pub const KELP_PLANT_WIRE_ID: i32 = 18445;
pub const BIRCH_LOG_WIRE_ID: i32 = 146;
pub const BIRCH_LEAVES_WIRE_ID: i32 = 350;
pub const SPRUCE_LOG_WIRE_ID: i32 = 143;
pub const SPRUCE_LEAVES_WIRE_ID: i32 = 322;
pub const DANDELION_WIRE_ID: i32 = 3813;
pub const POPPY_WIRE_ID: i32 = 3816;
// Exact MC 26.3 (70d65961) global block state IDs anchored to CRAFTING_TABLE=6866 and POPPY=3816.
pub const TORCH_WIRE_ID: i32 = 4926;
pub const WALL_TORCH_NORTH_WIRE_ID: i32 = 4927;
pub const WALL_TORCH_SOUTH_WIRE_ID: i32 = 4928;
pub const WALL_TORCH_WEST_WIRE_ID: i32 = 4929;
pub const WALL_TORCH_EAST_WIRE_ID: i32 = 4930;
// Chest(facing=north, type=single, waterlogged=false): base=5543 (waterlogged=true), +1=5544.
pub const CHEST_WIRE_ID: i32 = 5544;
// Furnace(facing=north, lit=true|false): base=6883 (lit=true), +1=6884 (lit=false).
pub const FURNACE_LIT_WIRE_ID: i32 = 6883;
pub const FURNACE_WIRE_ID: i32 = 6884;
// Exact MC 26.3 (2b0e90a6:assets/blocks.json & 70d65961) Wave 4 structure wire state IDs.
pub const MOSSY_COBBLESTONE_WIRE_ID: i32 = 4924;
pub const STONE_BRICKS_WIRE_ID: i32 = 9488;
pub const MOSSY_STONE_BRICKS_WIRE_ID: i32 = 9489;
pub const CRACKED_STONE_BRICKS_WIRE_ID: i32 = 9490;
pub const CHISELED_STONE_BRICKS_WIRE_ID: i32 = 9491;
pub const CUT_SANDSTONE_WIRE_ID: i32 = 679;
pub const CHISELED_SANDSTONE_WIRE_ID: i32 = 678;
pub const ORANGE_TERRACOTTA_WIRE_ID: i32 = 13212;
pub const BLUE_TERRACOTTA_WIRE_ID: i32 = 13222;
pub const SPRUCE_PLANKS_WIRE_ID: i32 = 16;
pub const ACACIA_PLANKS_WIRE_ID: i32 = 19;
pub const DARK_OAK_PLANKS_WIRE_ID: i32 = 21;
pub const GLASS_WIRE_ID: i32 = 661;
pub const OAK_FENCE_WIRE_ID: i32 = 8666;
pub const IRON_BARS_WIRE_ID: i32 = 9723;
pub const HAY_BLOCK_WIRE_ID: i32 = 14741;
pub const NETHERRACK_WIRE_ID: i32 = 8667;
pub const MAGMA_BLOCK_WIRE_ID: i32 = 16826;
pub const CRYING_OBSIDIAN_WIRE_ID: i32 = 25177;
pub const GOLD_BLOCK_WIRE_ID: i32 = 3830;
pub const SPAWNER_WIRE_ID: i32 = 5444;
pub const COBWEB_WIRE_ID: i32 = 2362;
pub const RAIL_WIRE_ID: i32 = 7316;
pub const CAULDRON_WIRE_ID: i32 = 11194;
pub const CARVED_PUMPKIN_WIRE_ID: i32 = 8689;
pub const BOOKSHELF_WIRE_ID: i32 = 3835;
pub const TNT_WIRE_ID: i32 = 3834;
// MC 26.3 BlockEntityTypes registry indices: 0 = furnace, 1 = chest, 9 = mob_spawner.
pub(crate) const REGION_BLOCK_ENTITY_TYPES: &[(i32, i32)] = &[
    (FURNACE_WIRE_ID, 0),
    (FURNACE_LIT_WIRE_ID, 0),
    (CHEST_WIRE_ID, 1),
    (SPAWNER_WIRE_ID, 9),
];
pub(crate) const FULL_DEPTH_BREAKABLE_STATES: [BlockState; 142] = [
    SURFACE,
    STONE,
    GRASS,
    DIRT,
    OAK_LOG,
    OAK_LEAVES,
    SHORT_GRASS,
    OAK_PLANKS,
    CRAFTING_TABLE,
    SAND,
    GRAVEL,
    DEEPSLATE,
    COAL_ORE,
    IRON_ORE,
    COPPER_ORE,
    BIRCH_LOG,
    BIRCH_LEAVES,
    SPRUCE_LOG,
    SPRUCE_LEAVES,
    DANDELION,
    POPPY,
    TORCH,
    WALL_TORCH_NORTH,
    WALL_TORCH_SOUTH,
    WALL_TORCH_WEST,
    WALL_TORCH_EAST,
    FURNACE,
    FURNACE_LIT,
    CHEST,
    RED_SAND,
    SANDSTONE,
    CLAY,
    MUD,
    ROOTED_DIRT,
    COARSE_DIRT,
    PODZOL,
    GRANITE,
    DIORITE,
    ANDESITE,
    CALCITE,
    OBSIDIAN,
    SNOW_LAYER,
    SNOW_BLOCK,
    POWDER_SNOW,
    ICE,
    SCULK,
    GOLD_ORE,
    DEEPSLATE_GOLD_ORE,
    DEEPSLATE_IRON_ORE,
    DEEPSLATE_COAL_ORE,
    LAPIS_ORE,
    DEEPSLATE_LAPIS_ORE,
    DIAMOND_ORE,
    DEEPSLATE_DIAMOND_ORE,
    REDSTONE_ORE,
    DEEPSLATE_REDSTONE_ORE,
    EMERALD_ORE,
    DEEPSLATE_EMERALD_ORE,
    DEEPSLATE_COPPER_ORE,
    TUFF,
    SULFUR,
    CINNABAR,
    SCULK_CATALYST,
    DRIPSTONE_BLOCK,
    POINTED_DRIPSTONE_UP,
    POINTED_DRIPSTONE_DOWN,
    SULFUR_SPIKE_UP,
    CAVE_VINES_LIT,
    CAVE_VINES_PLANT_LIT,
    MOSS_CARPET,
    MOSS_BLOCK,
    JUNGLE_LOG,
    ACACIA_LOG,
    CHERRY_LOG,
    DARK_OAK_LOG,
    PALE_OAK_LOG,
    MANGROVE_LOG,
    MANGROVE_ROOTS,
    JUNGLE_LEAVES,
    ACACIA_LEAVES,
    CHERRY_LEAVES,
    DARK_OAK_LEAVES,
    PALE_OAK_LEAVES,
    MANGROVE_LEAVES,
    AZALEA_LEAVES,
    FLOWERING_AZALEA_LEAVES,
    BAMBOO,
    BROWN_MUSHROOM_BLOCK,
    RED_MUSHROOM_BLOCK,
    MUSHROOM_STEM,
    FERN,
    DEAD_BUSH,
    SEAGRASS,
    TALL_GRASS_UPPER,
    TALL_GRASS_LOWER,
    CACTUS,
    SUGAR_CANE,
    LILY_PAD,
    VINE_EAST,
    VINE_NORTH,
    VINE_SOUTH,
    VINE_WEST,
    BLUE_ORCHID,
    ALLIUM,
    AZURE_BLUET,
    RED_TULIP,
    OXEYE_DAISY,
    CORNFLOWER,
    BROWN_MUSHROOM,
    RED_MUSHROOM,
    PINK_PETALS,
    SUNFLOWER_UPPER,
    SUNFLOWER_LOWER,
    KELP,
    KELP_PLANT,
    MOSSY_COBBLESTONE,
    STONE_BRICKS,
    MOSSY_STONE_BRICKS,
    CRACKED_STONE_BRICKS,
    CHISELED_STONE_BRICKS,
    CUT_SANDSTONE,
    CHISELED_SANDSTONE,
    ORANGE_TERRACOTTA,
    BLUE_TERRACOTTA,
    SPRUCE_PLANKS,
    ACACIA_PLANKS,
    DARK_OAK_PLANKS,
    GLASS,
    OAK_FENCE,
    IRON_BARS,
    HAY_BLOCK,
    NETHERRACK,
    MAGMA_BLOCK,
    CRYING_OBSIDIAN,
    GOLD_BLOCK,
    SPAWNER,
    COBWEB,
    RAIL,
    CAULDRON,
    CARVED_PUMPKIN,
    BOOKSHELF,
    TNT,
];
const FULL_DEPTH_MATERIALS: NormalDepthMaterials = NormalDepthMaterials {
    air: AIR,
    stone: STONE,
    grass: GRASS,
    dirt: DIRT,
    bedrock: BEDROCK,
};
const ENVIRONMENT_MATERIALS: EnvironmentMaterials = EnvironmentMaterials {
    air: AIR,
    stone: STONE,
    grass: GRASS,
    dirt: DIRT,
    bedrock: BEDROCK,
    water: WATER,
    sand: SAND,
    gravel: GRAVEL,
    deepslate: DEEPSLATE,
    coal_ore: COAL_ORE,
    iron_ore: IRON_ORE,
    copper_ore: COPPER_ORE,
};
pub const FULL_OVERWORLD_MATERIALS: FullOverworldMaterials = FullOverworldMaterials {
    air: AIR,
    stone: STONE,
    grass: GRASS,
    dirt: DIRT,
    bedrock: BEDROCK,
    water: WATER,
    lava: LAVA,
    sand: SAND,
    red_sand: RED_SAND,
    sandstone: SANDSTONE,
    gravel: GRAVEL,
    clay: CLAY,
    mud: MUD,
    rooted_dirt: ROOTED_DIRT,
    coarse_dirt: COARSE_DIRT,
    podzol: PODZOL,
    granite: GRANITE,
    diorite: DIORITE,
    andesite: ANDESITE,
    calcite: CALCITE,
    obsidian: OBSIDIAN,
    snow_layer: SNOW_LAYER,
    snow_block: SNOW_BLOCK,
    powder_snow: POWDER_SNOW,
    ice: ICE,
    sculk: SCULK,
    sculk_catalyst: SCULK_CATALYST,
    deepslate: DEEPSLATE,
    coal_ore: COAL_ORE,
    deepslate_coal_ore: DEEPSLATE_COAL_ORE,
    iron_ore: IRON_ORE,
    deepslate_iron_ore: DEEPSLATE_IRON_ORE,
    copper_ore: COPPER_ORE,
    deepslate_copper_ore: DEEPSLATE_COPPER_ORE,
    gold_ore: GOLD_ORE,
    deepslate_gold_ore: DEEPSLATE_GOLD_ORE,
    redstone_ore: REDSTONE_ORE,
    deepslate_redstone_ore: DEEPSLATE_REDSTONE_ORE,
    lapis_ore: LAPIS_ORE,
    deepslate_lapis_ore: DEEPSLATE_LAPIS_ORE,
    diamond_ore: DIAMOND_ORE,
    deepslate_diamond_ore: DEEPSLATE_DIAMOND_ORE,
    emerald_ore: EMERALD_ORE,
    deepslate_emerald_ore: DEEPSLATE_EMERALD_ORE,
    tuff: TUFF,
    dripstone_block: DRIPSTONE_BLOCK,
    pointed_dripstone_up: POINTED_DRIPSTONE_UP,
    pointed_dripstone_down: POINTED_DRIPSTONE_DOWN,
    moss_block: MOSS_BLOCK,
    moss_carpet: MOSS_CARPET,
    cave_vines_lit: CAVE_VINES_LIT,
    cave_vines_plant_lit: CAVE_VINES_PLANT_LIT,
    sulfur: SULFUR,
    cinnabar: CINNABAR,
    sulfur_spike_up: SULFUR_SPIKE_UP,
};
pub const COBBLESTONE_ITEM: ItemId = ItemId(23);
pub const STONE_PICKAXE_ITEM: ItemId = ItemId(24);
pub const DIRT_ITEM: ItemId = ItemId(25);
pub const OAK_LOG_ITEM: ItemId = ItemId(26);
pub const OAK_SAPLING_ITEM: ItemId = ItemId(27);
pub const STICK_ITEM: ItemId = ItemId(28);
pub const APPLE_ITEM: ItemId = ItemId(29);
pub const OAK_PLANKS_ITEM: ItemId = ItemId(30);
pub const CRAFTING_TABLE_ITEM: ItemId = ItemId(31);
pub const WOODEN_SHOVEL_ITEM: ItemId = ItemId(32);
pub const WOODEN_PICKAXE_ITEM: ItemId = ItemId(33);
pub const WOODEN_AXE_ITEM: ItemId = ItemId(34);
pub const STONE_SHOVEL_ITEM: ItemId = ItemId(35);
pub const STONE_AXE_ITEM: ItemId = ItemId(36);
pub const COAL_ITEM: ItemId = ItemId(37);
pub const CHARCOAL_ITEM: ItemId = ItemId(38);
pub const RAW_IRON_ITEM: ItemId = ItemId(39);
pub const RAW_COPPER_ITEM: ItemId = ItemId(40);
pub const IRON_INGOT_ITEM: ItemId = ItemId(41);
pub const COPPER_INGOT_ITEM: ItemId = ItemId(42);
pub const TORCH_ITEM: ItemId = ItemId(43);
pub const FURNACE_ITEM: ItemId = ItemId(44);
pub const CHEST_ITEM: ItemId = ItemId(45);
pub const WOODEN_SWORD_ITEM: ItemId = ItemId(46);
pub const STONE_SWORD_ITEM: ItemId = ItemId(47);
pub const IRON_SWORD_ITEM: ItemId = ItemId(48);
pub const IRON_SHOVEL_ITEM: ItemId = ItemId(49);
pub const IRON_PICKAXE_ITEM: ItemId = ItemId(50);
pub const IRON_AXE_ITEM: ItemId = ItemId(51);
pub const SAND_ITEM: ItemId = ItemId(52);
pub const GRAVEL_ITEM: ItemId = ItemId(53);
pub const BIRCH_LOG_ITEM: ItemId = ItemId(54);
pub const SPRUCE_LOG_ITEM: ItemId = ItemId(55);
pub const COBBLED_DEEPSLATE_ITEM: ItemId = ItemId(56);
pub const STONE_ITEM: ItemId = ItemId(57);
pub const RAW_PORKCHOP_ITEM: ItemId = ItemId(58);
pub const COOKED_PORKCHOP_ITEM: ItemId = ItemId(59);
pub const RAW_BEEF_ITEM: ItemId = ItemId(60);
pub const COOKED_BEEF_ITEM: ItemId = ItemId(61);
pub const RAW_MUTTON_ITEM: ItemId = ItemId(62);
pub const COOKED_MUTTON_ITEM: ItemId = ItemId(63);
pub const ROTTEN_FLESH_ITEM: ItemId = ItemId(64);
pub const GRANITE_ITEM: ItemId = ItemId(65);
pub const DIORITE_ITEM: ItemId = ItemId(66);
pub const ANDESITE_ITEM: ItemId = ItemId(67);
pub const CALCITE_ITEM: ItemId = ItemId(68);
pub const COARSE_DIRT_ITEM: ItemId = ItemId(69);
pub const PODZOL_ITEM: ItemId = ItemId(70);
pub const ROOTED_DIRT_ITEM: ItemId = ItemId(71);
pub const MUD_ITEM: ItemId = ItemId(72);
pub const RED_SAND_ITEM: ItemId = ItemId(73);
pub const SANDSTONE_ITEM: ItemId = ItemId(74);
pub const OBSIDIAN_ITEM: ItemId = ItemId(75);
pub const SNOW_BLOCK_ITEM: ItemId = ItemId(76);
pub const SCULK_ITEM: ItemId = ItemId(77);
pub const SNOWBALL_ITEM: ItemId = ItemId(78);
pub const CLAY_BALL_ITEM: ItemId = ItemId(79);
pub const TUFF_ITEM: ItemId = ItemId(80);
pub const SULFUR_ITEM: ItemId = ItemId(81);
pub const CINNABAR_ITEM: ItemId = ItemId(82);
pub const DRIPSTONE_BLOCK_ITEM: ItemId = ItemId(83);
pub const MOSS_CARPET_ITEM: ItemId = ItemId(84);
pub const MOSS_BLOCK_ITEM: ItemId = ItemId(85);
pub const SCULK_CATALYST_ITEM: ItemId = ItemId(86);
pub const REDSTONE_ITEM: ItemId = ItemId(87);
pub const DIAMOND_ITEM: ItemId = ItemId(88);
pub const EMERALD_ITEM: ItemId = ItemId(89);
pub const LAPIS_LAZULI_ITEM: ItemId = ItemId(90);
pub const RAW_GOLD_ITEM: ItemId = ItemId(91);
pub const GOLD_INGOT_ITEM: ItemId = ItemId(92);
pub const GLOW_BERRIES_ITEM: ItemId = ItemId(93);
pub const POINTED_DRIPSTONE_ITEM: ItemId = ItemId(94);
pub const SULFUR_SPIKE_ITEM: ItemId = ItemId(95);
pub const JUNGLE_LOG_ITEM: ItemId = ItemId(1100);
pub const ACACIA_LOG_ITEM: ItemId = ItemId(1101);
pub const CHERRY_LOG_ITEM: ItemId = ItemId(1102);
pub const PALE_OAK_LOG_ITEM: ItemId = ItemId(1103);
pub const DARK_OAK_LOG_ITEM: ItemId = ItemId(1104);
pub const MANGROVE_LOG_ITEM: ItemId = ItemId(1105);
pub const MANGROVE_ROOTS_ITEM: ItemId = ItemId(1106);
pub const BAMBOO_ITEM: ItemId = ItemId(1107);
pub const CACTUS_ITEM: ItemId = ItemId(1108);
pub const SUGAR_CANE_ITEM: ItemId = ItemId(1109);
pub const LILY_PAD_ITEM: ItemId = ItemId(1110);
pub const DANDELION_ITEM: ItemId = ItemId(1111);
pub const POPPY_ITEM: ItemId = ItemId(1112);
pub const BLUE_ORCHID_ITEM: ItemId = ItemId(1113);
pub const ALLIUM_ITEM: ItemId = ItemId(1114);
pub const AZURE_BLUET_ITEM: ItemId = ItemId(1115);
pub const RED_TULIP_ITEM: ItemId = ItemId(1116);
pub const OXEYE_DAISY_ITEM: ItemId = ItemId(1117);
pub const CORNFLOWER_ITEM: ItemId = ItemId(1118);
pub const PINK_PETALS_ITEM: ItemId = ItemId(1119);
pub const SUNFLOWER_ITEM: ItemId = ItemId(1120);
pub const BROWN_MUSHROOM_ITEM: ItemId = ItemId(1121);
pub const RED_MUSHROOM_ITEM: ItemId = ItemId(1122);
pub const KELP_ITEM: ItemId = ItemId(1123);
pub const BREAD_ITEM: ItemId = ItemId(1200);
pub const GOLDEN_APPLE_ITEM: ItemId = ItemId(1201);
pub const WHEAT_ITEM: ItemId = ItemId(1202);
pub const GOLD_NUGGET_ITEM: ItemId = ItemId(1203);
pub const IRON_NUGGET_ITEM: ItemId = ItemId(1204);
pub const BONE_ITEM: ItemId = ItemId(1205);
pub const STRING_ITEM: ItemId = ItemId(1206);
pub const GUNPOWDER_ITEM: ItemId = ItemId(1207);
pub const FLINT_AND_STEEL_ITEM: ItemId = ItemId(1208);
pub const FIRE_CHARGE_ITEM: ItemId = ItemId(1209);
pub const BUCKET_ITEM: ItemId = ItemId(1210);
pub const COMPASS_ITEM: ItemId = ItemId(1211);
pub const PAPER_ITEM: ItemId = ItemId(1212);
pub const BOOK_ITEM: ItemId = ItemId(1213);
pub const GLOWSTONE_DUST_ITEM: ItemId = ItemId(1214);
pub const SPIDER_EYE_ITEM: ItemId = ItemId(1215);
pub const SUGAR_ITEM: ItemId = ItemId(1216);
pub const GOLDEN_SWORD_ITEM: ItemId = ItemId(1217);
pub const GOLDEN_PICKAXE_ITEM: ItemId = ItemId(1218);
pub const COOKED_COD_ITEM: ItemId = ItemId(1219);
pub const CARROT_ITEM: ItemId = ItemId(1220);
pub const POTATO_ITEM: ItemId = ItemId(1221);
pub const SADDLE_ITEM: ItemId = ItemId(1222);
pub const NAME_TAG_ITEM: ItemId = ItemId(1223);
pub const MOSSY_COBBLESTONE_ITEM: ItemId = ItemId(1224);
pub const STONE_BRICKS_ITEM: ItemId = ItemId(1225);
pub const MOSSY_STONE_BRICKS_ITEM: ItemId = ItemId(1226);
pub const CRACKED_STONE_BRICKS_ITEM: ItemId = ItemId(1227);
pub const CHISELED_STONE_BRICKS_ITEM: ItemId = ItemId(1228);
pub const CUT_SANDSTONE_ITEM: ItemId = ItemId(1229);
pub const CHISELED_SANDSTONE_ITEM: ItemId = ItemId(1230);
pub const ORANGE_TERRACOTTA_ITEM: ItemId = ItemId(1231);
pub const BLUE_TERRACOTTA_ITEM: ItemId = ItemId(1232);
pub const SPRUCE_PLANKS_ITEM: ItemId = ItemId(1233);
pub const ACACIA_PLANKS_ITEM: ItemId = ItemId(1234);
pub const DARK_OAK_PLANKS_ITEM: ItemId = ItemId(1235);
pub const GLASS_ITEM: ItemId = ItemId(1236);
pub const OAK_FENCE_ITEM: ItemId = ItemId(1237);
pub const IRON_BARS_ITEM: ItemId = ItemId(1238);
pub const HAY_BLOCK_ITEM: ItemId = ItemId(1239);
pub const NETHERRACK_ITEM: ItemId = ItemId(1240);
pub const MAGMA_BLOCK_ITEM: ItemId = ItemId(1241);
pub const CRYING_OBSIDIAN_ITEM: ItemId = ItemId(1242);
pub const GOLD_BLOCK_ITEM: ItemId = ItemId(1243);
pub const RAIL_ITEM: ItemId = ItemId(1244);
pub const CAULDRON_ITEM: ItemId = ItemId(1245);
pub const CARVED_PUMPKIN_ITEM: ItemId = ItemId(1246);
pub const BOOKSHELF_ITEM: ItemId = ItemId(1247);
pub const TNT_ITEM: ItemId = ItemId(1248);
pub const REGION_MENU_OPEN_ID: i32 = 0x3c;
pub const REGION_MENU_CLOSE_CLIENT_ID: i32 = 0x11;
pub const REGION_MENU_CLOSE_SERVER_ID: i32 = 0x13;
pub const REGION_CRAFTING_MENU_TYPE_ID: i32 = 12;

// Exact Java 26.3 global block state IDs. Grass uses snowy=false.
const PROTECTED_TERRAIN: [(BlockState, i32); 8] = [
    (STONE, 1),
    (GRASS, 9),
    (DIRT, 10),
    (BEDROCK, 88),
    (OAK_LOG, 140),
    (OAK_LEAVES, OAK_LEAVES_WIRE_ID),
    (OAK_PLANKS, 15),
    (CRAFTING_TABLE, 6866),
];

/// Solid placement supports outside the finite cobblestone harvest policy.
pub fn protected_terrain_state_id(state: BlockState) -> Option<i32> {
    PROTECTED_TERRAIN
        .iter()
        .find(|(material, _)| *material == state)
        .map(|&(_, id)| id)
}

pub fn region_terrain_state_id(state: BlockState) -> Option<i32> {
    match state.0 {
        v if v == SHORT_GRASS.0 => Some(SHORT_GRASS_WIRE_ID),
        v if v == WATER.0 => Some(WATER_WIRE_ID),
        v if v == LAVA.0 => Some(LAVA_WIRE_ID),
        v if v == SAND.0 => Some(SAND_WIRE_ID),
        v if v == RED_SAND.0 => Some(RED_SAND_WIRE_ID),
        v if v == SANDSTONE.0 => Some(SANDSTONE_WIRE_ID),
        v if v == GRAVEL.0 => Some(GRAVEL_WIRE_ID),
        v if v == CLAY.0 => Some(CLAY_WIRE_ID),
        v if v == MUD.0 => Some(MUD_WIRE_ID),
        v if v == ROOTED_DIRT.0 => Some(ROOTED_DIRT_WIRE_ID),
        v if v == COARSE_DIRT.0 => Some(COARSE_DIRT_WIRE_ID),
        v if v == PODZOL.0 => Some(PODZOL_WIRE_ID),
        v if v == GRANITE.0 => Some(GRANITE_WIRE_ID),
        v if v == DIORITE.0 => Some(DIORITE_WIRE_ID),
        v if v == ANDESITE.0 => Some(ANDESITE_WIRE_ID),
        v if v == CALCITE.0 => Some(CALCITE_WIRE_ID),
        v if v == OBSIDIAN.0 => Some(OBSIDIAN_WIRE_ID),
        v if v == SNOW_LAYER.0 => Some(SNOW_LAYER_WIRE_ID),
        v if v == SNOW_BLOCK.0 => Some(SNOW_BLOCK_WIRE_ID),
        v if v == POWDER_SNOW.0 => Some(POWDER_SNOW_WIRE_ID),
        v if v == ICE.0 => Some(ICE_WIRE_ID),
        v if v == SCULK.0 => Some(SCULK_WIRE_ID),
        v if v == SCULK_CATALYST.0 => Some(SCULK_CATALYST_WIRE_ID),
        v if v == DEEPSLATE.0 => Some(DEEPSLATE_WIRE_ID),
        v if v == COAL_ORE.0 => Some(COAL_ORE_WIRE_ID),
        v if v == DEEPSLATE_COAL_ORE.0 => Some(DEEPSLATE_COAL_ORE_WIRE_ID),
        v if v == IRON_ORE.0 => Some(IRON_ORE_WIRE_ID),
        v if v == DEEPSLATE_IRON_ORE.0 => Some(DEEPSLATE_IRON_ORE_WIRE_ID),
        v if v == COPPER_ORE.0 => Some(COPPER_ORE_WIRE_ID),
        v if v == DEEPSLATE_COPPER_ORE.0 => Some(DEEPSLATE_COPPER_ORE_WIRE_ID),
        v if v == GOLD_ORE.0 => Some(GOLD_ORE_WIRE_ID),
        v if v == DEEPSLATE_GOLD_ORE.0 => Some(DEEPSLATE_GOLD_ORE_WIRE_ID),
        v if v == LAPIS_ORE.0 => Some(LAPIS_ORE_WIRE_ID),
        v if v == DEEPSLATE_LAPIS_ORE.0 => Some(DEEPSLATE_LAPIS_ORE_WIRE_ID),
        v if v == DIAMOND_ORE.0 => Some(DIAMOND_ORE_WIRE_ID),
        v if v == DEEPSLATE_DIAMOND_ORE.0 => Some(DEEPSLATE_DIAMOND_ORE_WIRE_ID),
        v if v == REDSTONE_ORE.0 => Some(REDSTONE_ORE_WIRE_ID),
        v if v == DEEPSLATE_REDSTONE_ORE.0 => Some(DEEPSLATE_REDSTONE_ORE_WIRE_ID),
        v if v == EMERALD_ORE.0 => Some(EMERALD_ORE_WIRE_ID),
        v if v == DEEPSLATE_EMERALD_ORE.0 => Some(DEEPSLATE_EMERALD_ORE_WIRE_ID),
        v if v == TUFF.0 => Some(TUFF_WIRE_ID),
        v if v == SULFUR.0 => Some(SULFUR_WIRE_ID),
        v if v == CINNABAR.0 => Some(CINNABAR_WIRE_ID),
        v if v == DRIPSTONE_BLOCK.0 => Some(DRIPSTONE_BLOCK_WIRE_ID),
        v if v == POINTED_DRIPSTONE_UP.0 => Some(POINTED_DRIPSTONE_UP_WIRE_ID),
        v if v == POINTED_DRIPSTONE_DOWN.0 => Some(POINTED_DRIPSTONE_DOWN_WIRE_ID),
        v if v == SULFUR_SPIKE_UP.0 => Some(SULFUR_SPIKE_UP_WIRE_ID),
        v if v == CAVE_VINES_LIT.0 => Some(CAVE_VINES_LIT_WIRE_ID),
        v if v == CAVE_VINES_PLANT_LIT.0 => Some(CAVE_VINES_PLANT_LIT_WIRE_ID),
        v if v == MOSS_CARPET.0 => Some(MOSS_CARPET_WIRE_ID),
        v if v == MOSS_BLOCK.0 => Some(MOSS_BLOCK_WIRE_ID),
        v if v == BIRCH_LOG.0 => Some(BIRCH_LOG_WIRE_ID),
        v if v == BIRCH_LEAVES.0 => Some(BIRCH_LEAVES_WIRE_ID),
        v if v == SPRUCE_LOG.0 => Some(SPRUCE_LOG_WIRE_ID),
        v if v == SPRUCE_LEAVES.0 => Some(SPRUCE_LEAVES_WIRE_ID),
        v if v == DANDELION.0 => Some(DANDELION_WIRE_ID),
        v if v == POPPY.0 => Some(POPPY_WIRE_ID),
        v if v == JUNGLE_LOG.0 => Some(JUNGLE_LOG_WIRE_ID),
        v if v == ACACIA_LOG.0 => Some(ACACIA_LOG_WIRE_ID),
        v if v == CHERRY_LOG.0 => Some(CHERRY_LOG_WIRE_ID),
        v if v == DARK_OAK_LOG.0 => Some(DARK_OAK_LOG_WIRE_ID),
        v if v == PALE_OAK_LOG.0 => Some(PALE_OAK_LOG_WIRE_ID),
        v if v == MANGROVE_LOG.0 => Some(MANGROVE_LOG_WIRE_ID),
        v if v == MANGROVE_ROOTS.0 => Some(MANGROVE_ROOTS_WIRE_ID),
        v if v == JUNGLE_LEAVES.0 => Some(JUNGLE_LEAVES_WIRE_ID),
        v if v == ACACIA_LEAVES.0 => Some(ACACIA_LEAVES_WIRE_ID),
        v if v == CHERRY_LEAVES.0 => Some(CHERRY_LEAVES_WIRE_ID),
        v if v == DARK_OAK_LEAVES.0 => Some(DARK_OAK_LEAVES_WIRE_ID),
        v if v == PALE_OAK_LEAVES.0 => Some(PALE_OAK_LEAVES_WIRE_ID),
        v if v == MANGROVE_LEAVES.0 => Some(MANGROVE_LEAVES_WIRE_ID),
        v if v == AZALEA_LEAVES.0 => Some(AZALEA_LEAVES_WIRE_ID),
        v if v == FLOWERING_AZALEA_LEAVES.0 => Some(FLOWERING_AZALEA_LEAVES_WIRE_ID),
        v if v == BAMBOO.0 => Some(BAMBOO_WIRE_ID),
        v if v == BROWN_MUSHROOM_BLOCK.0 => Some(BROWN_MUSHROOM_BLOCK_WIRE_ID),
        v if v == RED_MUSHROOM_BLOCK.0 => Some(RED_MUSHROOM_BLOCK_WIRE_ID),
        v if v == MUSHROOM_STEM.0 => Some(MUSHROOM_STEM_WIRE_ID),
        v if v == FERN.0 => Some(FERN_WIRE_ID),
        v if v == DEAD_BUSH.0 => Some(DEAD_BUSH_WIRE_ID),
        v if v == SEAGRASS.0 => Some(SEAGRASS_WIRE_ID),
        v if v == TALL_GRASS_UPPER.0 => Some(TALL_GRASS_UPPER_WIRE_ID),
        v if v == TALL_GRASS_LOWER.0 => Some(TALL_GRASS_LOWER_WIRE_ID),
        v if v == CACTUS.0 => Some(CACTUS_WIRE_ID),
        v if v == SUGAR_CANE.0 => Some(SUGAR_CANE_WIRE_ID),
        v if v == LILY_PAD.0 => Some(LILY_PAD_WIRE_ID),
        v if v == VINE_EAST.0 => Some(VINE_EAST_WIRE_ID),
        v if v == VINE_NORTH.0 => Some(VINE_NORTH_WIRE_ID),
        v if v == VINE_SOUTH.0 => Some(VINE_SOUTH_WIRE_ID),
        v if v == VINE_WEST.0 => Some(VINE_WEST_WIRE_ID),
        v if v == BLUE_ORCHID.0 => Some(BLUE_ORCHID_WIRE_ID),
        v if v == ALLIUM.0 => Some(ALLIUM_WIRE_ID),
        v if v == AZURE_BLUET.0 => Some(AZURE_BLUET_WIRE_ID),
        v if v == RED_TULIP.0 => Some(RED_TULIP_WIRE_ID),
        v if v == OXEYE_DAISY.0 => Some(OXEYE_DAISY_WIRE_ID),
        v if v == CORNFLOWER.0 => Some(CORNFLOWER_WIRE_ID),
        v if v == BROWN_MUSHROOM.0 => Some(BROWN_MUSHROOM_WIRE_ID),
        v if v == RED_MUSHROOM.0 => Some(RED_MUSHROOM_WIRE_ID),
        v if v == PINK_PETALS.0 => Some(PINK_PETALS_WIRE_ID),
        v if v == SUNFLOWER_UPPER.0 => Some(SUNFLOWER_UPPER_WIRE_ID),
        v if v == SUNFLOWER_LOWER.0 => Some(SUNFLOWER_LOWER_WIRE_ID),
        v if v == KELP.0 => Some(KELP_WIRE_ID),
        v if v == KELP_PLANT.0 => Some(KELP_PLANT_WIRE_ID),
        v if v == TORCH.0 => Some(TORCH_WIRE_ID),
        v if v == WALL_TORCH_NORTH.0 => Some(WALL_TORCH_NORTH_WIRE_ID),
        v if v == WALL_TORCH_SOUTH.0 => Some(WALL_TORCH_SOUTH_WIRE_ID),
        v if v == WALL_TORCH_WEST.0 => Some(WALL_TORCH_WEST_WIRE_ID),
        v if v == WALL_TORCH_EAST.0 => Some(WALL_TORCH_EAST_WIRE_ID),
        v if v == FURNACE.0 => Some(FURNACE_WIRE_ID),
        v if v == FURNACE_LIT.0 => Some(FURNACE_LIT_WIRE_ID),
        v if v == CHEST.0 => Some(CHEST_WIRE_ID),
        v if v == MOSSY_COBBLESTONE.0 => Some(MOSSY_COBBLESTONE_WIRE_ID),
        v if v == STONE_BRICKS.0 => Some(STONE_BRICKS_WIRE_ID),
        v if v == MOSSY_STONE_BRICKS.0 => Some(MOSSY_STONE_BRICKS_WIRE_ID),
        v if v == CRACKED_STONE_BRICKS.0 => Some(CRACKED_STONE_BRICKS_WIRE_ID),
        v if v == CHISELED_STONE_BRICKS.0 => Some(CHISELED_STONE_BRICKS_WIRE_ID),
        v if v == CUT_SANDSTONE.0 => Some(CUT_SANDSTONE_WIRE_ID),
        v if v == CHISELED_SANDSTONE.0 => Some(CHISELED_SANDSTONE_WIRE_ID),
        v if v == ORANGE_TERRACOTTA.0 => Some(ORANGE_TERRACOTTA_WIRE_ID),
        v if v == BLUE_TERRACOTTA.0 => Some(BLUE_TERRACOTTA_WIRE_ID),
        v if v == SPRUCE_PLANKS.0 => Some(SPRUCE_PLANKS_WIRE_ID),
        v if v == ACACIA_PLANKS.0 => Some(ACACIA_PLANKS_WIRE_ID),
        v if v == DARK_OAK_PLANKS.0 => Some(DARK_OAK_PLANKS_WIRE_ID),
        v if v == GLASS.0 => Some(GLASS_WIRE_ID),
        v if v == OAK_FENCE.0 => Some(OAK_FENCE_WIRE_ID),
        v if v == IRON_BARS.0 => Some(IRON_BARS_WIRE_ID),
        v if v == HAY_BLOCK.0 => Some(HAY_BLOCK_WIRE_ID),
        v if v == NETHERRACK.0 => Some(NETHERRACK_WIRE_ID),
        v if v == MAGMA_BLOCK.0 => Some(MAGMA_BLOCK_WIRE_ID),
        v if v == CRYING_OBSIDIAN.0 => Some(CRYING_OBSIDIAN_WIRE_ID),
        v if v == GOLD_BLOCK.0 => Some(GOLD_BLOCK_WIRE_ID),
        v if v == SPAWNER.0 => Some(SPAWNER_WIRE_ID),
        v if v == COBWEB.0 => Some(COBWEB_WIRE_ID),
        v if v == RAIL.0 => Some(RAIL_WIRE_ID),
        v if v == CAULDRON.0 => Some(CAULDRON_WIRE_ID),
        v if v == CARVED_PUMPKIN.0 => Some(CARVED_PUMPKIN_WIRE_ID),
        v if v == BOOKSHELF.0 => Some(BOOKSHELF_WIRE_ID),
        v if v == TNT.0 => Some(TNT_WIRE_ID),
        _ => protected_terrain_state_id(state),
    }
}

/// Explicit legacy-to-canonical MC 26.3 block state translation (`ILRG v1/v2 -> v3`).
/// Resolves legacy ID collisions (`AIR=2`, `SURFACE=9`, `STONE=10`, `GRASS=11`, `DIRT=12`)
/// into canonical `VanillaBlockState(0..=35722)`.
pub fn legacy_to_vanilla_block(state: BlockState) -> ironleaf_model::VanillaBlockState {
    if state.0 == AIR.0 {
        return ironleaf_model::VanillaBlockState::AIR;
    }
    if state.0 == SURFACE.0 {
        return ironleaf_model::VanillaBlockState(14);
    }
    if let Some(wire_id) = region_terrain_state_id(state) {
        return ironleaf_model::VanillaBlockState(wire_id as u32);
    }
    match ironleaf_model::VanillaBlockState::from_raw(state.0) {
        Some(canonical) => canonical,
        None => ironleaf_model::VanillaBlockState::AIR,
    }
}

/// Only the finite region palette has a legacy representation. Inverting the
/// forward converter's numeric fallback would turn stone (wire ID 1) into an
/// unknown legacy state and incorrectly reject unmapped log orientations.
pub fn vanilla_to_legacy_block_state(state: VanillaBlockState) -> Option<BlockState> {
    static PALETTE: OnceLock<BTreeMap<VanillaBlockState, BlockState>> = OnceLock::new();
    PALETTE
        .get_or_init(|| {
            FULL_DEPTH_BREAKABLE_STATES
                .into_iter()
                .chain([AIR, BEDROCK, WATER, LAVA])
                .map(|legacy| (legacy_to_vanilla_block(legacy), legacy))
                .collect()
        })
        .get(&state)
        .copied()
}

/// Canonical MC 26.3 `minecraft:cobblestone` item ID (`items.json` / `Items.java`).
const COBBLESTONE_VANILLA_ITEM_ID: u32 = 62;

/// Explicit legacy-to-canonical MC 26.3 item ID translation (`ILRG v1/v2 -> v3`).
/// Resolves legacy `ItemId` values (e.g. `COBBLESTONE_ITEM=23`, tools, resources)
/// into canonical `VanillaItemId(0..=1657)`.
pub const fn legacy_to_vanilla_item(item: ItemId) -> ironleaf_model::VanillaItemId {
    if item.0 == COBBLESTONE_ITEM.0 {
        return ironleaf_model::VanillaItemId(COBBLESTONE_VANILLA_ITEM_ID);
    }
    if let Some(spec) = region_tool_spec(item) {
        return ironleaf_model::VanillaItemId(spec.wire_id as u32);
    }
    if let Some(wire_id) = region_wire_item_id(item) {
        return ironleaf_model::VanillaItemId(wire_id as u32);
    }
    match ironleaf_model::VanillaItemId::from_raw(item.0) {
        Some(canonical) => canonical,
        None => ironleaf_model::VanillaItemId::AIR,
    }
}

/// Finite breakable block set in the disposable Plains region preview.
pub const fn is_region_breakable(state: BlockState) -> bool {
    matches!(
        state.0,
        v if v == SURFACE.0
            || v == STONE.0
            || v == GRASS.0
            || v == DIRT.0
            || v == OAK_LOG.0
            || v == OAK_LEAVES.0
            || v == SHORT_GRASS.0
            || v == OAK_PLANKS.0
            || v == CRAFTING_TABLE.0
            || v == SAND.0
            || v == GRAVEL.0
            || v == DEEPSLATE.0
            || v == COAL_ORE.0
            || v == IRON_ORE.0
            || v == COPPER_ORE.0
            || v == BIRCH_LOG.0
            || v == BIRCH_LEAVES.0
            || v == SPRUCE_LOG.0
            || v == SPRUCE_LEAVES.0
            || v == DANDELION.0
            || v == POPPY.0
            || v == TORCH.0
            || v == WALL_TORCH_NORTH.0
            || v == WALL_TORCH_SOUTH.0
            || v == WALL_TORCH_WEST.0
            || v == WALL_TORCH_EAST.0
            || v == FURNACE.0
            || v == FURNACE_LIT.0
            || v == CHEST.0
            || v == RED_SAND.0
            || v == SANDSTONE.0
            || v == CLAY.0
            || v == MUD.0
            || v == ROOTED_DIRT.0
            || v == COARSE_DIRT.0
            || v == PODZOL.0
            || v == GRANITE.0
            || v == DIORITE.0
            || v == ANDESITE.0
            || v == CALCITE.0
            || v == OBSIDIAN.0
            || v == SNOW_LAYER.0
            || v == SNOW_BLOCK.0
            || v == POWDER_SNOW.0
            || v == ICE.0
            || v == SCULK.0
            || v == GOLD_ORE.0
            || v == DEEPSLATE_GOLD_ORE.0
            || v == DEEPSLATE_IRON_ORE.0
            || v == DEEPSLATE_COAL_ORE.0
            || v == LAPIS_ORE.0
            || v == DEEPSLATE_LAPIS_ORE.0
            || v == DIAMOND_ORE.0
            || v == DEEPSLATE_DIAMOND_ORE.0
            || v == REDSTONE_ORE.0
            || v == DEEPSLATE_REDSTONE_ORE.0
            || v == EMERALD_ORE.0
            || v == DEEPSLATE_EMERALD_ORE.0
            || v == DEEPSLATE_COPPER_ORE.0
            || v == TUFF.0
            || v == SULFUR.0
            || v == CINNABAR.0
            || v == SCULK_CATALYST.0
            || v == DRIPSTONE_BLOCK.0
            || v == POINTED_DRIPSTONE_UP.0
            || v == POINTED_DRIPSTONE_DOWN.0
            || v == SULFUR_SPIKE_UP.0
            || v == CAVE_VINES_LIT.0
            || v == CAVE_VINES_PLANT_LIT.0
            || v == MOSS_CARPET.0
            || v == MOSS_BLOCK.0
            || v == JUNGLE_LOG.0
            || v == ACACIA_LOG.0
            || v == CHERRY_LOG.0
            || v == DARK_OAK_LOG.0
            || v == PALE_OAK_LOG.0
            || v == MANGROVE_LOG.0
            || v == MANGROVE_ROOTS.0
            || v == JUNGLE_LEAVES.0
            || v == ACACIA_LEAVES.0
            || v == CHERRY_LEAVES.0
            || v == DARK_OAK_LEAVES.0
            || v == PALE_OAK_LEAVES.0
            || v == MANGROVE_LEAVES.0
            || v == AZALEA_LEAVES.0
            || v == FLOWERING_AZALEA_LEAVES.0
            || v == BAMBOO.0
            || v == BROWN_MUSHROOM_BLOCK.0
            || v == RED_MUSHROOM_BLOCK.0
            || v == MUSHROOM_STEM.0
            || v == FERN.0
            || v == DEAD_BUSH.0
            || v == SEAGRASS.0
            || v == TALL_GRASS_UPPER.0
            || v == TALL_GRASS_LOWER.0
            || v == CACTUS.0
            || v == SUGAR_CANE.0
            || v == LILY_PAD.0
            || v == VINE_EAST.0
            || v == VINE_NORTH.0
            || v == VINE_SOUTH.0
            || v == VINE_WEST.0
            || v == BLUE_ORCHID.0
            || v == ALLIUM.0
            || v == AZURE_BLUET.0
            || v == RED_TULIP.0
            || v == OXEYE_DAISY.0
            || v == CORNFLOWER.0
            || v == BROWN_MUSHROOM.0
            || v == RED_MUSHROOM.0
            || v == PINK_PETALS.0
            || v == SUNFLOWER_UPPER.0
            || v == SUNFLOWER_LOWER.0
            || v == KELP.0
            || v == KELP_PLANT.0
            || v == MOSSY_COBBLESTONE.0
            || v == STONE_BRICKS.0
            || v == MOSSY_STONE_BRICKS.0
            || v == CRACKED_STONE_BRICKS.0
            || v == CHISELED_STONE_BRICKS.0
            || v == CUT_SANDSTONE.0
            || v == CHISELED_SANDSTONE.0
            || v == ORANGE_TERRACOTTA.0
            || v == BLUE_TERRACOTTA.0
            || v == SPRUCE_PLANKS.0
            || v == ACACIA_PLANKS.0
            || v == DARK_OAK_PLANKS.0
            || v == GLASS.0
            || v == OAK_FENCE.0
            || v == IRON_BARS.0
            || v == HAY_BLOCK.0
            || v == NETHERRACK.0
            || v == MAGMA_BLOCK.0
            || v == CRYING_OBSIDIAN.0
            || v == GOLD_BLOCK.0
            || v == SPAWNER.0
            || v == COBWEB.0
            || v == RAIL.0
            || v == CAULDRON.0
            || v == CARVED_PUMPKIN.0
            || v == BOOKSHELF.0
            || v == TNT.0
    )
}

/// Complete valid block state set for disposable Plains region persistence deltas.
pub const fn is_valid_region_block_state(state: BlockState) -> bool {
    state.0 == AIR.0
        || state.0 == BEDROCK.0
        || state.0 == WATER.0
        || state.0 == LAVA.0
        || is_region_breakable(state)
}

/// Blocks that may be replaced in place during placement in the Plains region.
pub const fn is_region_replaceable(state: BlockState) -> bool {
    state.0 == SHORT_GRASS.0
        || state.0 == FERN.0
        || state.0 == TALL_GRASS_LOWER.0
        || state.0 == TALL_GRASS_UPPER.0
        || state.0 == DEAD_BUSH.0
        || state.0 == VINE_EAST.0
        || state.0 == VINE_NORTH.0
        || state.0 == VINE_SOUTH.0
        || state.0 == VINE_WEST.0
        || state.0 == SEAGRASS.0
        || state.0 == KELP.0
        || state.0 == KELP_PLANT.0
        || state.0 == WATER.0
        || state.0 == LAVA.0
        || state.0 == SNOW_LAYER.0
}

/// Waterlogged underwater flora blocks that restore into `WATER` when broken.
pub const fn is_region_underwater_flora(state: BlockState) -> bool {
    state.0 == SEAGRASS.0 || state.0 == KELP.0 || state.0 == KELP_PLANT.0
}

/// Non-solid flora/ground-cover blocks passable to mobs and excluded as spawn obstructions.
pub const fn is_region_passable_flora(state: BlockState) -> bool {
    state.0 == SHORT_GRASS.0
        || state.0 == FERN.0
        || state.0 == DEAD_BUSH.0
        || state.0 == TALL_GRASS_LOWER.0
        || state.0 == TALL_GRASS_UPPER.0
        || state.0 == SUGAR_CANE.0
        || state.0 == VINE_EAST.0
        || state.0 == VINE_NORTH.0
        || state.0 == VINE_SOUTH.0
        || state.0 == VINE_WEST.0
        || state.0 == DANDELION.0
        || state.0 == POPPY.0
        || state.0 == BLUE_ORCHID.0
        || state.0 == ALLIUM.0
        || state.0 == AZURE_BLUET.0
        || state.0 == RED_TULIP.0
        || state.0 == OXEYE_DAISY.0
        || state.0 == CORNFLOWER.0
        || state.0 == PINK_PETALS.0
        || state.0 == SUNFLOWER_LOWER.0
        || state.0 == SUNFLOWER_UPPER.0
        || state.0 == BROWN_MUSHROOM.0
        || state.0 == RED_MUSHROOM.0
        || state.0 == SEAGRASS.0
        || state.0 == KELP.0
        || state.0 == KELP_PLANT.0
        || state.0 == MOSS_CARPET.0
        || state.0 == CAVE_VINES_LIT.0
        || state.0 == CAVE_VINES_PLANT_LIT.0
}

/// Non-solid blocks (flora, cobweb, rails) passable to mobs and excluded as spawn obstructions.
pub const fn is_region_passable(state: BlockState) -> bool {
    is_region_passable_flora(state) || state.0 == COBWEB.0 || state.0 == RAIL.0
}

/// Non-cobblestone resource items admitted in the disposable Plains region.
pub const fn is_region_resource_item(item: ItemId) -> bool {
    matches!(
        item.0,
        v if v == DIRT_ITEM.0
            || v == OAK_LOG_ITEM.0
            || v == OAK_SAPLING_ITEM.0
            || v == STICK_ITEM.0
            || v == APPLE_ITEM.0
            || v == OAK_PLANKS_ITEM.0
            || v == CRAFTING_TABLE_ITEM.0
            || v == COAL_ITEM.0
            || v == CHARCOAL_ITEM.0
            || v == RAW_IRON_ITEM.0
            || v == RAW_COPPER_ITEM.0
            || v == IRON_INGOT_ITEM.0
            || v == COPPER_INGOT_ITEM.0
            || v == TORCH_ITEM.0
            || v == FURNACE_ITEM.0
            || v == CHEST_ITEM.0
            || v == SAND_ITEM.0
            || v == GRAVEL_ITEM.0
            || v == BIRCH_LOG_ITEM.0
            || v == SPRUCE_LOG_ITEM.0
            || v == COBBLED_DEEPSLATE_ITEM.0
            || v == STONE_ITEM.0
            || v == RAW_PORKCHOP_ITEM.0
            || v == COOKED_PORKCHOP_ITEM.0
            || v == RAW_BEEF_ITEM.0
            || v == COOKED_BEEF_ITEM.0
            || v == RAW_MUTTON_ITEM.0
            || v == COOKED_MUTTON_ITEM.0
            || v == ROTTEN_FLESH_ITEM.0
            || v == GRANITE_ITEM.0
            || v == DIORITE_ITEM.0
            || v == ANDESITE_ITEM.0
            || v == CALCITE_ITEM.0
            || v == COARSE_DIRT_ITEM.0
            || v == PODZOL_ITEM.0
            || v == ROOTED_DIRT_ITEM.0
            || v == MUD_ITEM.0
            || v == RED_SAND_ITEM.0
            || v == SANDSTONE_ITEM.0
            || v == OBSIDIAN_ITEM.0
            || v == SNOW_BLOCK_ITEM.0
            || v == SCULK_ITEM.0
            || v == SNOWBALL_ITEM.0
            || v == CLAY_BALL_ITEM.0
            || v == TUFF_ITEM.0
            || v == SULFUR_ITEM.0
            || v == CINNABAR_ITEM.0
            || v == DRIPSTONE_BLOCK_ITEM.0
            || v == MOSS_CARPET_ITEM.0
            || v == MOSS_BLOCK_ITEM.0
            || v == SCULK_CATALYST_ITEM.0
            || v == REDSTONE_ITEM.0
            || v == DIAMOND_ITEM.0
            || v == EMERALD_ITEM.0
            || v == LAPIS_LAZULI_ITEM.0
            || v == RAW_GOLD_ITEM.0
            || v == GOLD_INGOT_ITEM.0
            || v == GLOW_BERRIES_ITEM.0
            || v == POINTED_DRIPSTONE_ITEM.0
            || v == SULFUR_SPIKE_ITEM.0
            || v == JUNGLE_LOG_ITEM.0
            || v == ACACIA_LOG_ITEM.0
            || v == CHERRY_LOG_ITEM.0
            || v == PALE_OAK_LOG_ITEM.0
            || v == DARK_OAK_LOG_ITEM.0
            || v == MANGROVE_LOG_ITEM.0
            || v == MANGROVE_ROOTS_ITEM.0
            || v == BAMBOO_ITEM.0
            || v == CACTUS_ITEM.0
            || v == SUGAR_CANE_ITEM.0
            || v == LILY_PAD_ITEM.0
            || v == DANDELION_ITEM.0
            || v == POPPY_ITEM.0
            || v == BLUE_ORCHID_ITEM.0
            || v == ALLIUM_ITEM.0
            || v == AZURE_BLUET_ITEM.0
            || v == RED_TULIP_ITEM.0
            || v == OXEYE_DAISY_ITEM.0
            || v == CORNFLOWER_ITEM.0
            || v == PINK_PETALS_ITEM.0
            || v == SUNFLOWER_ITEM.0
            || v == BROWN_MUSHROOM_ITEM.0
            || v == RED_MUSHROOM_ITEM.0
            || v == KELP_ITEM.0
            || v == BREAD_ITEM.0
            || v == GOLDEN_APPLE_ITEM.0
            || v == WHEAT_ITEM.0
            || v == GOLD_NUGGET_ITEM.0
            || v == IRON_NUGGET_ITEM.0
            || v == BONE_ITEM.0
            || v == STRING_ITEM.0
            || v == GUNPOWDER_ITEM.0
            || v == FLINT_AND_STEEL_ITEM.0
            || v == FIRE_CHARGE_ITEM.0
            || v == BUCKET_ITEM.0
            || v == COMPASS_ITEM.0
            || v == PAPER_ITEM.0
            || v == BOOK_ITEM.0
            || v == GLOWSTONE_DUST_ITEM.0
            || v == SPIDER_EYE_ITEM.0
            || v == SUGAR_ITEM.0
            || v == COOKED_COD_ITEM.0
            || v == CARROT_ITEM.0
            || v == POTATO_ITEM.0
            || v == SADDLE_ITEM.0
            || v == NAME_TAG_ITEM.0
            || v == MOSSY_COBBLESTONE_ITEM.0
            || v == STONE_BRICKS_ITEM.0
            || v == MOSSY_STONE_BRICKS_ITEM.0
            || v == CRACKED_STONE_BRICKS_ITEM.0
            || v == CHISELED_STONE_BRICKS_ITEM.0
            || v == CUT_SANDSTONE_ITEM.0
            || v == CHISELED_SANDSTONE_ITEM.0
            || v == ORANGE_TERRACOTTA_ITEM.0
            || v == BLUE_TERRACOTTA_ITEM.0
            || v == SPRUCE_PLANKS_ITEM.0
            || v == ACACIA_PLANKS_ITEM.0
            || v == DARK_OAK_PLANKS_ITEM.0
            || v == GLASS_ITEM.0
            || v == OAK_FENCE_ITEM.0
            || v == IRON_BARS_ITEM.0
            || v == HAY_BLOCK_ITEM.0
            || v == NETHERRACK_ITEM.0
            || v == MAGMA_BLOCK_ITEM.0
            || v == CRYING_OBSIDIAN_ITEM.0
            || v == GOLD_BLOCK_ITEM.0
            || v == RAIL_ITEM.0
            || v == CAULDRON_ITEM.0
            || v == CARVED_PUMPKIN_ITEM.0
            || v == BOOKSHELF_ITEM.0
            || v == TNT_ITEM.0
    )
}

/// Exact MC 26.3 (`70d65961` / `Items.java`) wire item IDs for region drops & crafted items.
pub const fn region_wire_item_id(item: ItemId) -> Option<i32> {
    match item.0 {
        v if v == STONE_ITEM.0 => Some(1),
        v if v == GRANITE_ITEM.0 => Some(2),
        v if v == DIORITE_ITEM.0 => Some(4),
        v if v == ANDESITE_ITEM.0 => Some(6),
        v if v == COBBLED_DEEPSLATE_ITEM.0 => Some(9),
        v if v == CALCITE_ITEM.0 => Some(11),
        v if v == DIRT_ITEM.0 => Some(55),
        v if v == COARSE_DIRT_ITEM.0 => Some(56),
        v if v == PODZOL_ITEM.0 => Some(57),
        v if v == ROOTED_DIRT_ITEM.0 => Some(58),
        v if v == MUD_ITEM.0 => Some(59),
        v if v == OAK_PLANKS_ITEM.0 => Some(63),
        v if v == OAK_SAPLING_ITEM.0 => Some(77),
        v if v == SAND_ITEM.0 => Some(88),
        v if v == RED_SAND_ITEM.0 => Some(91),
        v if v == GRAVEL_ITEM.0 => Some(92),
        v if v == OAK_LOG_ITEM.0 => Some(163),
        v if v == SPRUCE_LOG_ITEM.0 => Some(164),
        v if v == BIRCH_LOG_ITEM.0 => Some(165),
        v if v == JUNGLE_LOG_ITEM.0 => Some(166),
        v if v == ACACIA_LOG_ITEM.0 => Some(167),
        v if v == CHERRY_LOG_ITEM.0 => Some(168),
        v if v == PALE_OAK_LOG_ITEM.0 => Some(169),
        v if v == DARK_OAK_LOG_ITEM.0 => Some(170),
        v if v == MANGROVE_LOG_ITEM.0 => Some(171),
        v if v == MANGROVE_ROOTS_ITEM.0 => Some(173),
        v if v == SANDSTONE_ITEM.0 => Some(234),
        v if v == OBSIDIAN_ITEM.0 => Some(394),
        v if v == SNOW_BLOCK_ITEM.0 => Some(412),
        v if v == TORCH_ITEM.0 => Some(395),
        v if v == SCULK_ITEM.0 => Some(503),
        v if v == CHEST_ITEM.0 => Some(404),
        v if v == CRAFTING_TABLE_ITEM.0 => Some(405),
        v if v == FURNACE_ITEM.0 => Some(407),
        v if v == SNOWBALL_ITEM.0 => Some(1132),
        v if v == CLAY_BALL_ITEM.0 => Some(1143),
        v if v == APPLE_ITEM.0 => Some(1007),
        v if v == COAL_ITEM.0 => Some(1010),
        v if v == CHARCOAL_ITEM.0 => Some(1011),
        v if v == RAW_IRON_ITEM.0 => Some(1017),
        v if v == IRON_INGOT_ITEM.0 => Some(1018),
        v if v == RAW_COPPER_ITEM.0 => Some(1019),
        v if v == COPPER_INGOT_ITEM.0 => Some(1020),
        v if v == STICK_ITEM.0 => Some(1060),
        v if v == RAW_PORKCHOP_ITEM.0 => Some(1097),
        v if v == COOKED_PORKCHOP_ITEM.0 => Some(1098),
        v if v == RAW_BEEF_ITEM.0 => Some(1260),
        v if v == COOKED_BEEF_ITEM.0 => Some(1261),
        v if v == ROTTEN_FLESH_ITEM.0 => Some(1264),
        v if v == RAW_MUTTON_ITEM.0 => Some(1415),
        v if v == COOKED_MUTTON_ITEM.0 => Some(1416),
        v if v == TUFF_ITEM.0 => Some(12),
        v if v == SULFUR_ITEM.0 => Some(26),
        v if v == CINNABAR_ITEM.0 => Some(40),
        v if v == DRIPSTONE_BLOCK_ITEM.0 => Some(53),
        v if v == MOSS_CARPET_ITEM.0 => Some(332),
        v if v == MOSS_BLOCK_ITEM.0 => Some(333),
        v if v == SCULK_CATALYST_ITEM.0 => Some(505),
        v if v == REDSTONE_ITEM.0 => Some(824),
        v if v == DIAMOND_ITEM.0 => Some(1012),
        v if v == EMERALD_ITEM.0 => Some(1013),
        v if v == LAPIS_LAZULI_ITEM.0 => Some(1014),
        v if v == RAW_GOLD_ITEM.0 => Some(1021),
        v if v == GOLD_INGOT_ITEM.0 => Some(1022),
        v if v == GLOW_BERRIES_ITEM.0 => Some(1526),
        v if v == POINTED_DRIPSTONE_ITEM.0 => Some(1571),
        v if v == SULFUR_SPIKE_ITEM.0 => Some(1572),
        v if v == DANDELION_ITEM.0 => Some(298),
        v if v == POPPY_ITEM.0 => Some(302),
        v if v == BLUE_ORCHID_ITEM.0 => Some(303),
        v if v == ALLIUM_ITEM.0 => Some(304),
        v if v == AZURE_BLUET_ITEM.0 => Some(305),
        v if v == RED_TULIP_ITEM.0 => Some(306),
        v if v == OXEYE_DAISY_ITEM.0 => Some(310),
        v if v == CORNFLOWER_ITEM.0 => Some(311),
        v if v == BROWN_MUSHROOM_ITEM.0 => Some(317),
        v if v == RED_MUSHROOM_ITEM.0 => Some(318),
        v if v == SUGAR_CANE_ITEM.0 => Some(327),
        v if v == KELP_ITEM.0 => Some(328),
        v if v == PINK_PETALS_ITEM.0 => Some(329),
        v if v == BAMBOO_ITEM.0 => Some(340),
        v if v == CACTUS_ITEM.0 => Some(413),
        v if v == LILY_PAD_ITEM.0 => Some(497),
        v if v == SUNFLOWER_ITEM.0 => Some(599),
        v if v == BREAD_ITEM.0 => Some(1067),
        v if v == GOLDEN_APPLE_ITEM.0 => Some(1100),
        v if v == WHEAT_ITEM.0 => Some(1066),
        v if v == GOLD_NUGGET_ITEM.0 => Some(1268),
        v if v == IRON_NUGGET_ITEM.0 => Some(1456),
        v if v == BONE_ITEM.0 => Some(1216),
        v if v == STRING_ITEM.0 => Some(1062),
        v if v == GUNPOWDER_ITEM.0 => Some(1064),
        v if v == FLINT_AND_STEEL_ITEM.0 => Some(1005),
        v if v == FIRE_CHARGE_ITEM.0 => Some(1369),
        v if v == BUCKET_ITEM.0 => Some(1128),
        v if v == COMPASS_ITEM.0 => Some(1151),
        v if v == PAPER_ITEM.0 => Some(1145),
        v if v == BOOK_ITEM.0 => Some(1146),
        v if v == GLOWSTONE_DUST_ITEM.0 => Some(1189),
        v if v == SPIDER_EYE_ITEM.0 => Some(1272),
        v if v == SUGAR_ITEM.0 => Some(1217),
        v if v == COOKED_COD_ITEM.0 => Some(1194),
        v if v == CARROT_ITEM.0 => Some(1378),
        v if v == POTATO_ITEM.0 => Some(1379),
        v if v == SADDLE_ITEM.0 => Some(949),
        v if v == NAME_TAG_ITEM.0 => Some(1413),
        v if v == MOSSY_COBBLESTONE_ITEM.0 => Some(393),
        v if v == STONE_BRICKS_ITEM.0 => Some(449),
        v if v == MOSSY_STONE_BRICKS_ITEM.0 => Some(450),
        v if v == CRACKED_STONE_BRICKS_ITEM.0 => Some(451),
        v if v == CHISELED_STONE_BRICKS_ITEM.0 => Some(452),
        v if v == CUT_SANDSTONE_ITEM.0 => Some(236),
        v if v == CHISELED_SANDSTONE_ITEM.0 => Some(235),
        v if v == ORANGE_TERRACOTTA_ITEM.0 => Some(562),
        v if v == BLUE_TERRACOTTA_ITEM.0 => Some(572),
        v if v == SPRUCE_PLANKS_ITEM.0 => Some(64),
        v if v == ACACIA_PLANKS_ITEM.0 => Some(67),
        v if v == DARK_OAK_PLANKS_ITEM.0 => Some(69),
        v if v == GLASS_ITEM.0 => Some(231),
        v if v == OAK_FENCE_ITEM.0 => Some(417),
        v if v == IRON_BARS_ITEM.0 => Some(464),
        v if v == HAY_BLOCK_ITEM.0 => Some(579),
        v if v == NETHERRACK_ITEM.0 => Some(433),
        v if v == MAGMA_BLOCK_ITEM.0 => Some(650),
        v if v == CRYING_OBSIDIAN_ITEM.0 => Some(1536),
        v if v == GOLD_BLOCK_ITEM.0 => Some(128),
        v if v == RAIL_ITEM.0 => Some(947),
        v if v == CAULDRON_ITEM.0 => Some(1277),
        v if v == CARVED_PUMPKIN_ITEM.0 => Some(431),
        v if v == BOOKSHELF_ITEM.0 => Some(390),
        v if v == TNT_ITEM.0 => Some(853),
        _ => None,
    }
}

/// Plains region items that place a block (model state + MC 26.3 block state ID).
pub const fn region_placeable_block(item: ItemId) -> Option<(BlockState, i32)> {
    match item.0 {
        v if v == STONE_ITEM.0 => Some((STONE, 1)),
        v if v == GRANITE_ITEM.0 => Some((GRANITE, GRANITE_WIRE_ID)),
        v if v == DIORITE_ITEM.0 => Some((DIORITE, DIORITE_WIRE_ID)),
        v if v == ANDESITE_ITEM.0 => Some((ANDESITE, ANDESITE_WIRE_ID)),
        v if v == CALCITE_ITEM.0 => Some((CALCITE, CALCITE_WIRE_ID)),
        v if v == DIRT_ITEM.0 => Some((DIRT, 10)),
        v if v == COARSE_DIRT_ITEM.0 => Some((COARSE_DIRT, COARSE_DIRT_WIRE_ID)),
        v if v == PODZOL_ITEM.0 => Some((PODZOL, PODZOL_WIRE_ID)),
        v if v == ROOTED_DIRT_ITEM.0 => Some((ROOTED_DIRT, ROOTED_DIRT_WIRE_ID)),
        v if v == MUD_ITEM.0 => Some((MUD, MUD_WIRE_ID)),
        v if v == SAND_ITEM.0 => Some((SAND, SAND_WIRE_ID)),
        v if v == RED_SAND_ITEM.0 => Some((RED_SAND, RED_SAND_WIRE_ID)),
        v if v == SANDSTONE_ITEM.0 => Some((SANDSTONE, SANDSTONE_WIRE_ID)),
        v if v == GRAVEL_ITEM.0 => Some((GRAVEL, GRAVEL_WIRE_ID)),
        v if v == OBSIDIAN_ITEM.0 => Some((OBSIDIAN, OBSIDIAN_WIRE_ID)),
        v if v == SNOW_BLOCK_ITEM.0 => Some((SNOW_BLOCK, SNOW_BLOCK_WIRE_ID)),
        v if v == SCULK_ITEM.0 => Some((SCULK, SCULK_WIRE_ID)),
        v if v == TUFF_ITEM.0 => Some((TUFF, TUFF_WIRE_ID)),
        v if v == SULFUR_ITEM.0 => Some((SULFUR, SULFUR_WIRE_ID)),
        v if v == CINNABAR_ITEM.0 => Some((CINNABAR, CINNABAR_WIRE_ID)),
        v if v == DRIPSTONE_BLOCK_ITEM.0 => Some((DRIPSTONE_BLOCK, DRIPSTONE_BLOCK_WIRE_ID)),
        v if v == MOSS_CARPET_ITEM.0 => Some((MOSS_CARPET, MOSS_CARPET_WIRE_ID)),
        v if v == MOSS_BLOCK_ITEM.0 => Some((MOSS_BLOCK, MOSS_BLOCK_WIRE_ID)),
        v if v == SCULK_CATALYST_ITEM.0 => Some((SCULK_CATALYST, SCULK_CATALYST_WIRE_ID)),
        v if v == POINTED_DRIPSTONE_ITEM.0 => {
            Some((POINTED_DRIPSTONE_UP, POINTED_DRIPSTONE_UP_WIRE_ID))
        }
        v if v == SULFUR_SPIKE_ITEM.0 => Some((SULFUR_SPIKE_UP, SULFUR_SPIKE_UP_WIRE_ID)),
        v if v == OAK_LOG_ITEM.0 => Some((OAK_LOG, 140)),
        v if v == SPRUCE_LOG_ITEM.0 => Some((SPRUCE_LOG, SPRUCE_LOG_WIRE_ID)),
        v if v == BIRCH_LOG_ITEM.0 => Some((BIRCH_LOG, BIRCH_LOG_WIRE_ID)),
        v if v == JUNGLE_LOG_ITEM.0 => Some((JUNGLE_LOG, JUNGLE_LOG_WIRE_ID)),
        v if v == ACACIA_LOG_ITEM.0 => Some((ACACIA_LOG, ACACIA_LOG_WIRE_ID)),
        v if v == CHERRY_LOG_ITEM.0 => Some((CHERRY_LOG, CHERRY_LOG_WIRE_ID)),
        v if v == PALE_OAK_LOG_ITEM.0 => Some((PALE_OAK_LOG, PALE_OAK_LOG_WIRE_ID)),
        v if v == DARK_OAK_LOG_ITEM.0 => Some((DARK_OAK_LOG, DARK_OAK_LOG_WIRE_ID)),
        v if v == MANGROVE_LOG_ITEM.0 => Some((MANGROVE_LOG, MANGROVE_LOG_WIRE_ID)),
        v if v == MANGROVE_ROOTS_ITEM.0 => Some((MANGROVE_ROOTS, MANGROVE_ROOTS_WIRE_ID)),
        v if v == BAMBOO_ITEM.0 => Some((BAMBOO, BAMBOO_WIRE_ID)),
        v if v == CACTUS_ITEM.0 => Some((CACTUS, CACTUS_WIRE_ID)),
        v if v == SUGAR_CANE_ITEM.0 => Some((SUGAR_CANE, SUGAR_CANE_WIRE_ID)),
        v if v == LILY_PAD_ITEM.0 => Some((LILY_PAD, LILY_PAD_WIRE_ID)),
        v if v == DANDELION_ITEM.0 => Some((DANDELION, DANDELION_WIRE_ID)),
        v if v == POPPY_ITEM.0 => Some((POPPY, POPPY_WIRE_ID)),
        v if v == BLUE_ORCHID_ITEM.0 => Some((BLUE_ORCHID, BLUE_ORCHID_WIRE_ID)),
        v if v == ALLIUM_ITEM.0 => Some((ALLIUM, ALLIUM_WIRE_ID)),
        v if v == AZURE_BLUET_ITEM.0 => Some((AZURE_BLUET, AZURE_BLUET_WIRE_ID)),
        v if v == RED_TULIP_ITEM.0 => Some((RED_TULIP, RED_TULIP_WIRE_ID)),
        v if v == OXEYE_DAISY_ITEM.0 => Some((OXEYE_DAISY, OXEYE_DAISY_WIRE_ID)),
        v if v == CORNFLOWER_ITEM.0 => Some((CORNFLOWER, CORNFLOWER_WIRE_ID)),
        v if v == PINK_PETALS_ITEM.0 => Some((PINK_PETALS, PINK_PETALS_WIRE_ID)),
        v if v == SUNFLOWER_ITEM.0 => Some((SUNFLOWER_LOWER, SUNFLOWER_LOWER_WIRE_ID)),
        v if v == BROWN_MUSHROOM_ITEM.0 => Some((BROWN_MUSHROOM, BROWN_MUSHROOM_WIRE_ID)),
        v if v == RED_MUSHROOM_ITEM.0 => Some((RED_MUSHROOM, RED_MUSHROOM_WIRE_ID)),
        v if v == KELP_ITEM.0 => Some((KELP, KELP_WIRE_ID)),
        v if v == OAK_PLANKS_ITEM.0 => Some((OAK_PLANKS, 15)),
        v if v == CRAFTING_TABLE_ITEM.0 => Some((CRAFTING_TABLE, 6866)),
        v if v == TORCH_ITEM.0 => Some((TORCH, TORCH_WIRE_ID)),
        v if v == FURNACE_ITEM.0 => Some((FURNACE, FURNACE_WIRE_ID)),
        v if v == CHEST_ITEM.0 => Some((CHEST, CHEST_WIRE_ID)),
        v if v == MOSSY_COBBLESTONE_ITEM.0 => Some((MOSSY_COBBLESTONE, MOSSY_COBBLESTONE_WIRE_ID)),
        v if v == STONE_BRICKS_ITEM.0 => Some((STONE_BRICKS, STONE_BRICKS_WIRE_ID)),
        v if v == MOSSY_STONE_BRICKS_ITEM.0 => {
            Some((MOSSY_STONE_BRICKS, MOSSY_STONE_BRICKS_WIRE_ID))
        }
        v if v == CRACKED_STONE_BRICKS_ITEM.0 => {
            Some((CRACKED_STONE_BRICKS, CRACKED_STONE_BRICKS_WIRE_ID))
        }
        v if v == CHISELED_STONE_BRICKS_ITEM.0 => {
            Some((CHISELED_STONE_BRICKS, CHISELED_STONE_BRICKS_WIRE_ID))
        }
        v if v == CUT_SANDSTONE_ITEM.0 => Some((CUT_SANDSTONE, CUT_SANDSTONE_WIRE_ID)),
        v if v == CHISELED_SANDSTONE_ITEM.0 => {
            Some((CHISELED_SANDSTONE, CHISELED_SANDSTONE_WIRE_ID))
        }
        v if v == ORANGE_TERRACOTTA_ITEM.0 => Some((ORANGE_TERRACOTTA, ORANGE_TERRACOTTA_WIRE_ID)),
        v if v == BLUE_TERRACOTTA_ITEM.0 => Some((BLUE_TERRACOTTA, BLUE_TERRACOTTA_WIRE_ID)),
        v if v == SPRUCE_PLANKS_ITEM.0 => Some((SPRUCE_PLANKS, SPRUCE_PLANKS_WIRE_ID)),
        v if v == ACACIA_PLANKS_ITEM.0 => Some((ACACIA_PLANKS, ACACIA_PLANKS_WIRE_ID)),
        v if v == DARK_OAK_PLANKS_ITEM.0 => Some((DARK_OAK_PLANKS, DARK_OAK_PLANKS_WIRE_ID)),
        v if v == GLASS_ITEM.0 => Some((GLASS, GLASS_WIRE_ID)),
        v if v == OAK_FENCE_ITEM.0 => Some((OAK_FENCE, OAK_FENCE_WIRE_ID)),
        v if v == IRON_BARS_ITEM.0 => Some((IRON_BARS, IRON_BARS_WIRE_ID)),
        v if v == HAY_BLOCK_ITEM.0 => Some((HAY_BLOCK, HAY_BLOCK_WIRE_ID)),
        v if v == NETHERRACK_ITEM.0 => Some((NETHERRACK, NETHERRACK_WIRE_ID)),
        v if v == MAGMA_BLOCK_ITEM.0 => Some((MAGMA_BLOCK, MAGMA_BLOCK_WIRE_ID)),
        v if v == CRYING_OBSIDIAN_ITEM.0 => Some((CRYING_OBSIDIAN, CRYING_OBSIDIAN_WIRE_ID)),
        v if v == GOLD_BLOCK_ITEM.0 => Some((GOLD_BLOCK, GOLD_BLOCK_WIRE_ID)),
        v if v == RAIL_ITEM.0 => Some((RAIL, RAIL_WIRE_ID)),
        v if v == CAULDRON_ITEM.0 => Some((CAULDRON, CAULDRON_WIRE_ID)),
        v if v == CARVED_PUMPKIN_ITEM.0 => Some((CARVED_PUMPKIN, CARVED_PUMPKIN_WIRE_ID)),
        v if v == BOOKSHELF_ITEM.0 => Some((BOOKSHELF, BOOKSHELF_WIRE_ID)),
        v if v == TNT_ITEM.0 => Some((TNT, TNT_WIRE_ID)),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionToolSpec {
    pub item: ItemId,
    pub wire_id: i32,
    pub family: ToolFamily,
    pub tier: ToolTier,
    pub durability: u32,
}

pub const fn region_tool_spec(item: ItemId) -> Option<RegionToolSpec> {
    match item.0 {
        v if v == WOODEN_SWORD_ITEM.0 => Some(RegionToolSpec {
            item: WOODEN_SWORD_ITEM,
            wire_id: 1025,
            family: ToolFamily::Sword,
            tier: ToolTier::Wood,
            durability: 59,
        }),
        v if v == WOODEN_SHOVEL_ITEM.0 => Some(RegionToolSpec {
            item: WOODEN_SHOVEL_ITEM,
            wire_id: 1026,
            family: ToolFamily::Shovel,
            tier: ToolTier::Wood,
            durability: 59,
        }),
        v if v == WOODEN_PICKAXE_ITEM.0 => Some(RegionToolSpec {
            item: WOODEN_PICKAXE_ITEM,
            wire_id: 1027,
            family: ToolFamily::Pickaxe,
            tier: ToolTier::Wood,
            durability: 59,
        }),
        v if v == WOODEN_AXE_ITEM.0 => Some(RegionToolSpec {
            item: WOODEN_AXE_ITEM,
            wire_id: 1028,
            family: ToolFamily::Axe,
            tier: ToolTier::Wood,
            durability: 59,
        }),
        v if v == STONE_SWORD_ITEM.0 => Some(RegionToolSpec {
            item: STONE_SWORD_ITEM,
            wire_id: 1035,
            family: ToolFamily::Sword,
            tier: ToolTier::Stone,
            durability: 131,
        }),
        v if v == STONE_SHOVEL_ITEM.0 => Some(RegionToolSpec {
            item: STONE_SHOVEL_ITEM,
            wire_id: 1036,
            family: ToolFamily::Shovel,
            tier: ToolTier::Stone,
            durability: 131,
        }),
        v if v == STONE_PICKAXE_ITEM.0 => Some(RegionToolSpec {
            item: STONE_PICKAXE_ITEM,
            wire_id: 1037,
            family: ToolFamily::Pickaxe,
            tier: ToolTier::Stone,
            durability: 131,
        }),
        v if v == STONE_AXE_ITEM.0 => Some(RegionToolSpec {
            item: STONE_AXE_ITEM,
            wire_id: 1038,
            family: ToolFamily::Axe,
            tier: ToolTier::Stone,
            durability: 131,
        }),
        v if v == IRON_SWORD_ITEM.0 => Some(RegionToolSpec {
            item: IRON_SWORD_ITEM,
            wire_id: 1045,
            family: ToolFamily::Sword,
            tier: ToolTier::Iron,
            durability: 250,
        }),
        v if v == IRON_SHOVEL_ITEM.0 => Some(RegionToolSpec {
            item: IRON_SHOVEL_ITEM,
            wire_id: 1046,
            family: ToolFamily::Shovel,
            tier: ToolTier::Iron,
            durability: 250,
        }),
        v if v == IRON_PICKAXE_ITEM.0 => Some(RegionToolSpec {
            item: IRON_PICKAXE_ITEM,
            wire_id: 1047,
            family: ToolFamily::Pickaxe,
            tier: ToolTier::Iron,
            durability: 250,
        }),
        v if v == IRON_AXE_ITEM.0 => Some(RegionToolSpec {
            item: IRON_AXE_ITEM,
            wire_id: 1048,
            family: ToolFamily::Axe,
            tier: ToolTier::Iron,
            durability: 250,
        }),
        v if v == GOLDEN_SWORD_ITEM.0 => Some(RegionToolSpec {
            item: GOLDEN_SWORD_ITEM,
            wire_id: 1040,
            family: ToolFamily::Sword,
            tier: ToolTier::Gold,
            durability: 32,
        }),
        v if v == GOLDEN_PICKAXE_ITEM.0 => Some(RegionToolSpec {
            item: GOLDEN_PICKAXE_ITEM,
            wire_id: 1042,
            family: ToolFamily::Pickaxe,
            tier: ToolTier::Gold,
            durability: 32,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionBlockMiningSpec {
    pub hardness: OrdinaryHardness,
    pub effective: Option<ToolFamily>,
    pub requires_correct_tool: bool,
}

pub const fn region_block_mining_spec(state: BlockState) -> Option<RegionBlockMiningSpec> {
    match state.0 {
        v if v == STONE.0 || v == GRANITE.0 || v == DIORITE.0 || v == ANDESITE.0 => {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(1.5),
                effective: Some(ToolFamily::Pickaxe),
                requires_correct_tool: true,
            })
        }
        v if v == SANDSTONE.0
            || v == CUT_SANDSTONE.0
            || v == CHISELED_SANDSTONE.0
            || v == CALCITE.0 =>
        {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(0.8),
                effective: Some(ToolFamily::Pickaxe),
                requires_correct_tool: true,
            })
        }
        v if v == OBSIDIAN.0 || v == CRYING_OBSIDIAN.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(50.0),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == MOSSY_COBBLESTONE.0 || v == CAULDRON.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(2.0),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == STONE_BRICKS.0
            || v == MOSSY_STONE_BRICKS.0
            || v == CRACKED_STONE_BRICKS.0
            || v == CHISELED_STONE_BRICKS.0 =>
        {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(1.5),
                effective: Some(ToolFamily::Pickaxe),
                requires_correct_tool: true,
            })
        }
        v if v == ORANGE_TERRACOTTA.0 || v == BLUE_TERRACOTTA.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(1.25),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == IRON_BARS.0 || v == SPAWNER.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(5.0),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == GOLD_BLOCK.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(3.0),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == NETHERRACK.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.4),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == MAGMA_BLOCK.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.5),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == RAIL.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.7),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: false,
        }),
        v if v == DEEPSLATE.0
            || v == COAL_ORE.0
            || v == IRON_ORE.0
            || v == COPPER_ORE.0
            || v == GOLD_ORE.0
            || v == REDSTONE_ORE.0
            || v == LAPIS_ORE.0
            || v == DIAMOND_ORE.0
            || v == EMERALD_ORE.0 =>
        {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(3.0),
                effective: Some(ToolFamily::Pickaxe),
                requires_correct_tool: true,
            })
        }
        v if v == DEEPSLATE_GOLD_ORE.0
            || v == DEEPSLATE_IRON_ORE.0
            || v == DEEPSLATE_COAL_ORE.0
            || v == DEEPSLATE_LAPIS_ORE.0
            || v == DEEPSLATE_DIAMOND_ORE.0
            || v == DEEPSLATE_REDSTONE_ORE.0
            || v == DEEPSLATE_EMERALD_ORE.0
            || v == DEEPSLATE_COPPER_ORE.0 =>
        {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(4.5),
                effective: Some(ToolFamily::Pickaxe),
                requires_correct_tool: true,
            })
        }
        v if v == TUFF.0
            || v == SULFUR.0
            || v == CINNABAR.0
            || v == DRIPSTONE_BLOCK.0
            || v == POINTED_DRIPSTONE_UP.0
            || v == POINTED_DRIPSTONE_DOWN.0
            || v == SULFUR_SPIKE_UP.0 =>
        {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(1.5),
                effective: Some(ToolFamily::Pickaxe),
                requires_correct_tool: true,
            })
        }
        v if v == SCULK_CATALYST.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(3.0),
            effective: None,
            requires_correct_tool: false,
        }),
        v if v == MOSS_BLOCK.0 || v == MOSS_CARPET.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.1),
            effective: None,
            requires_correct_tool: false,
        }),
        v if v == SURFACE.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(2.0),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == GRASS.0 || v == GRAVEL.0 || v == CLAY.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.6),
            effective: Some(ToolFamily::Shovel),
            requires_correct_tool: false,
        }),
        v if v == DIRT.0
            || v == SAND.0
            || v == RED_SAND.0
            || v == MUD.0
            || v == ROOTED_DIRT.0
            || v == COARSE_DIRT.0
            || v == PODZOL.0 =>
        {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(0.5),
                effective: Some(ToolFamily::Shovel),
                requires_correct_tool: false,
            })
        }
        v if v == ICE.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.5),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: false,
        }),
        v if v == SNOW_BLOCK.0 || v == POWDER_SNOW.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.25),
            effective: Some(ToolFamily::Shovel),
            requires_correct_tool: false,
        }),
        v if v == SNOW_LAYER.0 || v == SCULK.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.2),
            effective: Some(ToolFamily::Shovel),
            requires_correct_tool: false,
        }),
        v if v == OAK_LOG.0
            || v == BIRCH_LOG.0
            || v == SPRUCE_LOG.0
            || v == JUNGLE_LOG.0
            || v == ACACIA_LOG.0
            || v == CHERRY_LOG.0
            || v == DARK_OAK_LOG.0
            || v == PALE_OAK_LOG.0
            || v == MANGROVE_LOG.0
            || v == OAK_PLANKS.0
            || v == SPRUCE_PLANKS.0
            || v == ACACIA_PLANKS.0
            || v == DARK_OAK_PLANKS.0
            || v == OAK_FENCE.0 =>
        {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(2.0),
                effective: Some(ToolFamily::Axe),
                requires_correct_tool: false,
            })
        }
        v if v == BOOKSHELF.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(1.5),
            effective: Some(ToolFamily::Axe),
            requires_correct_tool: false,
        }),
        v if v == CARVED_PUMPKIN.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(1.0),
            effective: Some(ToolFamily::Axe),
            requires_correct_tool: false,
        }),
        v if v == HAY_BLOCK.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.5),
            effective: Some(ToolFamily::Hoe),
            requires_correct_tool: false,
        }),
        v if v == GLASS.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.3),
            effective: None,
            requires_correct_tool: false,
        }),
        v if v == COBWEB.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(4.0),
            effective: Some(ToolFamily::Sword),
            requires_correct_tool: false,
        }),
        v if v == MANGROVE_ROOTS.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.7),
            effective: Some(ToolFamily::Axe),
            requires_correct_tool: false,
        }),
        v if v == BAMBOO.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(1.0),
            effective: Some(ToolFamily::Axe),
            requires_correct_tool: false,
        }),
        v if v == CACTUS.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.4),
            effective: None,
            requires_correct_tool: false,
        }),
        v if v == BROWN_MUSHROOM_BLOCK.0 || v == RED_MUSHROOM_BLOCK.0 || v == MUSHROOM_STEM.0 => {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(0.2),
                effective: Some(ToolFamily::Axe),
                requires_correct_tool: false,
            })
        }
        v if v == CRAFTING_TABLE.0 || v == CHEST.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(2.5),
            effective: Some(ToolFamily::Axe),
            requires_correct_tool: false,
        }),
        v if v == FURNACE.0 || v == FURNACE_LIT.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(3.5),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == OAK_LEAVES.0
            || v == BIRCH_LEAVES.0
            || v == SPRUCE_LEAVES.0
            || v == JUNGLE_LEAVES.0
            || v == ACACIA_LEAVES.0
            || v == CHERRY_LEAVES.0
            || v == DARK_OAK_LEAVES.0
            || v == PALE_OAK_LEAVES.0
            || v == MANGROVE_LEAVES.0
            || v == AZALEA_LEAVES.0
            || v == FLOWERING_AZALEA_LEAVES.0
            || v == VINE_EAST.0
            || v == VINE_NORTH.0
            || v == VINE_SOUTH.0
            || v == VINE_WEST.0 =>
        {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Timed(0.2),
                effective: None,
                requires_correct_tool: false,
            })
        }
        v if v == SHORT_GRASS.0
            || v == FERN.0
            || v == DEAD_BUSH.0
            || v == SEAGRASS.0
            || v == TALL_GRASS_LOWER.0
            || v == TALL_GRASS_UPPER.0
            || v == SUGAR_CANE.0
            || v == LILY_PAD.0
            || v == DANDELION.0
            || v == POPPY.0
            || v == BLUE_ORCHID.0
            || v == ALLIUM.0
            || v == AZURE_BLUET.0
            || v == RED_TULIP.0
            || v == OXEYE_DAISY.0
            || v == CORNFLOWER.0
            || v == BROWN_MUSHROOM.0
            || v == RED_MUSHROOM.0
            || v == PINK_PETALS.0
            || v == SUNFLOWER_LOWER.0
            || v == SUNFLOWER_UPPER.0
            || v == KELP.0
            || v == KELP_PLANT.0
            || v == CAVE_VINES_LIT.0
            || v == CAVE_VINES_PLANT_LIT.0
            || v == TORCH.0
            || v == WALL_TORCH_NORTH.0
            || v == WALL_TORCH_SOUTH.0
            || v == WALL_TORCH_WEST.0
            || v == WALL_TORCH_EAST.0
            || v == TNT.0 =>
        {
            Some(RegionBlockMiningSpec {
                hardness: OrdinaryHardness::Instant,
                effective: None,
                requires_correct_tool: false,
            })
        }
        _ => None,
    }
}

pub fn region_full_survival_items() -> FullSurvivalItems {
    FullSurvivalItems {
        log: OAK_LOG_ITEM,
        planks: OAK_PLANKS_ITEM,
        stick: STICK_ITEM,
        table: CRAFTING_TABLE_ITEM,
        cobblestone: COBBLESTONE_ITEM,
        wooden_shovel: WOODEN_SHOVEL_ITEM,
        wooden_pickaxe: WOODEN_PICKAXE_ITEM,
        wooden_axe: WOODEN_AXE_ITEM,
        stone_shovel: STONE_SHOVEL_ITEM,
        stone_pickaxe: STONE_PICKAXE_ITEM,
        stone_axe: STONE_AXE_ITEM,
    }
}

pub fn region_extended_survival_items() -> ExtendedSurvivalItems {
    ExtendedSurvivalItems {
        log: OAK_LOG_ITEM,
        birch_log: BIRCH_LOG_ITEM,
        spruce_log: SPRUCE_LOG_ITEM,
        planks: OAK_PLANKS_ITEM,
        stick: STICK_ITEM,
        table: CRAFTING_TABLE_ITEM,
        cobblestone: COBBLESTONE_ITEM,
        coal: COAL_ITEM,
        charcoal: CHARCOAL_ITEM,
        iron_ingot: IRON_INGOT_ITEM,
        torch: TORCH_ITEM,
        furnace: FURNACE_ITEM,
        chest: CHEST_ITEM,
        wooden_sword: WOODEN_SWORD_ITEM,
        wooden_shovel: WOODEN_SHOVEL_ITEM,
        wooden_pickaxe: WOODEN_PICKAXE_ITEM,
        wooden_axe: WOODEN_AXE_ITEM,
        stone_sword: STONE_SWORD_ITEM,
        stone_shovel: STONE_SHOVEL_ITEM,
        stone_pickaxe: STONE_PICKAXE_ITEM,
        stone_axe: STONE_AXE_ITEM,
        iron_sword: IRON_SWORD_ITEM,
        iron_shovel: IRON_SHOVEL_ITEM,
        iron_pickaxe: IRON_PICKAXE_ITEM,
        iron_axe: IRON_AXE_ITEM,
    }
}

pub fn region_recipe_rules() -> RecipeRules {
    let Ok(rules) = RecipeRules::new(59, 131, 131) else {
        unreachable!()
    };
    rules
}

pub fn region_extended_recipe_rules() -> ExtendedRecipeRules {
    let Ok(rules) = ExtendedRecipeRules::new(59, 131, 250, 250) else {
        unreachable!()
    };
    rules
}

/// Region furnace smelting/fuel item catalogue bound to `normal_region` item IDs.
pub const fn region_furnace_catalog() -> FurnaceCatalog {
    FurnaceCatalog {
        coal: COAL_ITEM,
        charcoal: CHARCOAL_ITEM,
        oak_log: OAK_LOG_ITEM,
        birch_log: BIRCH_LOG_ITEM,
        spruce_log: SPRUCE_LOG_ITEM,
        planks: OAK_PLANKS_ITEM,
        stick: STICK_ITEM,
        raw_iron: RAW_IRON_ITEM,
        iron_ingot: IRON_INGOT_ITEM,
        raw_copper: RAW_COPPER_ITEM,
        copper_ingot: COPPER_INGOT_ITEM,
        cobblestone: COBBLESTONE_ITEM,
        stone: STONE_ITEM,
        raw_porkchop: RAW_PORKCHOP_ITEM,
        cooked_porkchop: COOKED_PORKCHOP_ITEM,
        raw_beef: RAW_BEEF_ITEM,
        cooked_beef: COOKED_BEEF_ITEM,
        raw_mutton: RAW_MUTTON_ITEM,
        cooked_mutton: COOKED_MUTTON_ITEM,
    }
}

/// Exact MC 26.3 (`70d65961` / `Foods.java` + `FoodConstants.saturationByModifier`)
/// `(nutrition, saturation)` values for edible region items.
pub const fn region_food_nutrition(item: ItemId) -> Option<(u8, f32)> {
    match item.0 {
        v if v == APPLE_ITEM.0 => Some((4, 2.4)),
        v if v == RAW_PORKCHOP_ITEM.0 => Some((3, 1.8)),
        v if v == COOKED_PORKCHOP_ITEM.0 => Some((8, 12.8)),
        v if v == RAW_BEEF_ITEM.0 => Some((3, 1.8)),
        v if v == COOKED_BEEF_ITEM.0 => Some((8, 12.8)),
        v if v == RAW_MUTTON_ITEM.0 => Some((2, 1.2)),
        v if v == COOKED_MUTTON_ITEM.0 => Some((6, 9.6)),
        v if v == ROTTEN_FLESH_ITEM.0 => Some((4, 0.8)),
        v if v == GLOW_BERRIES_ITEM.0 => Some((2, 0.4)),
        v if v == BREAD_ITEM.0 => Some((5, 6.0)),
        v if v == GOLDEN_APPLE_ITEM.0 => Some((4, 9.6)),
        v if v == COOKED_COD_ITEM.0 => Some((5, 6.0)),
        v if v == CARROT_ITEM.0 => Some((3, 3.6)),
        v if v == POTATO_ITEM.0 => Some((1, 0.6)),
        _ => None,
    }
}

/// Passive and hostile overworld mob species for deterministic drop lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionMobSpecies {
    Pig,
    Cow,
    Sheep,
    Zombie,
}

/// Primary food/drop item yielded by a mob species.
pub const fn raw_mob_drop_item(species: RegionMobSpecies, cooked_by_fire: bool) -> ItemId {
    match species {
        RegionMobSpecies::Pig => {
            if cooked_by_fire {
                COOKED_PORKCHOP_ITEM
            } else {
                RAW_PORKCHOP_ITEM
            }
        }
        RegionMobSpecies::Cow => {
            if cooked_by_fire {
                COOKED_BEEF_ITEM
            } else {
                RAW_BEEF_ITEM
            }
        }
        RegionMobSpecies::Sheep => {
            if cooked_by_fire {
                COOKED_MUTTON_ITEM
            } else {
                RAW_MUTTON_ITEM
            }
        }
        RegionMobSpecies::Zombie => ROTTEN_FLESH_ITEM,
    }
}

/// Returns authoritative MC 26.3 melee damage for the held region item (`1.0` hand).
pub const fn region_melee_attack_damage(held: Option<ItemId>) -> f32 {
    melee_attack_damage(
        held,
        MeleeWeaponCatalog {
            wooden_sword: WOODEN_SWORD_ITEM,
            stone_sword: STONE_SWORD_ITEM,
            iron_sword: IRON_SWORD_ITEM,
            wooden_shovel: WOODEN_SHOVEL_ITEM,
            stone_shovel: STONE_SHOVEL_ITEM,
            iron_shovel: IRON_SHOVEL_ITEM,
            wooden_pickaxe: WOODEN_PICKAXE_ITEM,
            stone_pickaxe: STONE_PICKAXE_ITEM,
            iron_pickaxe: IRON_PICKAXE_ITEM,
            wooden_axe: WOODEN_AXE_ITEM,
            stone_axe: STONE_AXE_ITEM,
            iron_axe: IRON_AXE_ITEM,
        },
    )
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Deterministic Plains & survival block-drop selection for region blocks given the held tool.
pub fn region_harvest_drop(
    block: BlockState,
    held: Option<ItemId>,
    pos: BlockPos,
    resource_revision: u64,
) -> Option<ItemId> {
    let held_pickaxe_tier = held
        .and_then(region_tool_spec)
        .filter(|tool| tool.family == ToolFamily::Pickaxe)
        .map(|tool| tool.tier);
    match block {
        b if b == STONE || b == SURFACE => held_pickaxe_tier.map(|_| COBBLESTONE_ITEM),
        b if b == GRANITE => held_pickaxe_tier.map(|_| GRANITE_ITEM),
        b if b == DIORITE => held_pickaxe_tier.map(|_| DIORITE_ITEM),
        b if b == ANDESITE => held_pickaxe_tier.map(|_| ANDESITE_ITEM),
        b if b == SANDSTONE => held_pickaxe_tier.map(|_| SANDSTONE_ITEM),
        b if b == CUT_SANDSTONE => held_pickaxe_tier.map(|_| CUT_SANDSTONE_ITEM),
        b if b == CHISELED_SANDSTONE => held_pickaxe_tier.map(|_| CHISELED_SANDSTONE_ITEM),
        b if b == MOSSY_COBBLESTONE => held_pickaxe_tier.map(|_| MOSSY_COBBLESTONE_ITEM),
        b if b == STONE_BRICKS => held_pickaxe_tier.map(|_| STONE_BRICKS_ITEM),
        b if b == MOSSY_STONE_BRICKS => held_pickaxe_tier.map(|_| MOSSY_STONE_BRICKS_ITEM),
        b if b == CRACKED_STONE_BRICKS => held_pickaxe_tier.map(|_| CRACKED_STONE_BRICKS_ITEM),
        b if b == CHISELED_STONE_BRICKS => held_pickaxe_tier.map(|_| CHISELED_STONE_BRICKS_ITEM),
        b if b == ORANGE_TERRACOTTA => held_pickaxe_tier.map(|_| ORANGE_TERRACOTTA_ITEM),
        b if b == BLUE_TERRACOTTA => held_pickaxe_tier.map(|_| BLUE_TERRACOTTA_ITEM),
        b if b == IRON_BARS => held_pickaxe_tier.map(|_| IRON_BARS_ITEM),
        b if b == NETHERRACK => held_pickaxe_tier.map(|_| NETHERRACK_ITEM),
        b if b == MAGMA_BLOCK => held_pickaxe_tier.map(|_| MAGMA_BLOCK_ITEM),
        b if b == GOLD_BLOCK => held_pickaxe_tier.map(|_| GOLD_BLOCK_ITEM),
        b if b == CAULDRON => held_pickaxe_tier.map(|_| CAULDRON_ITEM),
        b if b == CALCITE => held_pickaxe_tier.map(|_| CALCITE_ITEM),
        b if b == OBSIDIAN => held_pickaxe_tier.map(|_| OBSIDIAN_ITEM),
        b if b == CRYING_OBSIDIAN => held_pickaxe_tier.map(|_| CRYING_OBSIDIAN_ITEM),
        b if b == TUFF => held_pickaxe_tier.map(|_| TUFF_ITEM),
        b if b == DRIPSTONE_BLOCK => held_pickaxe_tier.map(|_| DRIPSTONE_BLOCK_ITEM),
        b if b == POINTED_DRIPSTONE_UP || b == POINTED_DRIPSTONE_DOWN => {
            held_pickaxe_tier.map(|_| POINTED_DRIPSTONE_ITEM)
        }
        b if b == SULFUR => held_pickaxe_tier.map(|_| SULFUR_ITEM),
        b if b == CINNABAR => held_pickaxe_tier.map(|_| CINNABAR_ITEM),
        b if b == SULFUR_SPIKE_UP => held_pickaxe_tier.map(|_| SULFUR_SPIKE_ITEM),
        b if b == DEEPSLATE => held_pickaxe_tier.map(|_| COBBLED_DEEPSLATE_ITEM),
        b if b == COAL_ORE || b == DEEPSLATE_COAL_ORE => held_pickaxe_tier.map(|_| COAL_ITEM),
        b if b == IRON_ORE || b == DEEPSLATE_IRON_ORE => held_pickaxe_tier
            .filter(|tier| !matches!(tier, ToolTier::Wood | ToolTier::Gold))
            .map(|_| RAW_IRON_ITEM),
        b if b == COPPER_ORE || b == DEEPSLATE_COPPER_ORE => held_pickaxe_tier
            .filter(|tier| !matches!(tier, ToolTier::Wood | ToolTier::Gold))
            .map(|_| RAW_COPPER_ITEM),
        b if b == LAPIS_ORE || b == DEEPSLATE_LAPIS_ORE => held_pickaxe_tier
            .filter(|tier| !matches!(tier, ToolTier::Wood | ToolTier::Gold))
            .map(|_| LAPIS_LAZULI_ITEM),
        b if b == GOLD_ORE || b == DEEPSLATE_GOLD_ORE => held_pickaxe_tier
            .filter(|tier| !matches!(tier, ToolTier::Wood | ToolTier::Gold | ToolTier::Stone))
            .map(|_| RAW_GOLD_ITEM),
        b if b == REDSTONE_ORE || b == DEEPSLATE_REDSTONE_ORE => held_pickaxe_tier
            .filter(|tier| !matches!(tier, ToolTier::Wood | ToolTier::Gold | ToolTier::Stone))
            .map(|_| REDSTONE_ITEM),
        b if b == DIAMOND_ORE || b == DEEPSLATE_DIAMOND_ORE => held_pickaxe_tier
            .filter(|tier| !matches!(tier, ToolTier::Wood | ToolTier::Gold | ToolTier::Stone))
            .map(|_| DIAMOND_ITEM),
        b if b == EMERALD_ORE || b == DEEPSLATE_EMERALD_ORE => held_pickaxe_tier
            .filter(|tier| !matches!(tier, ToolTier::Wood | ToolTier::Gold | ToolTier::Stone))
            .map(|_| EMERALD_ITEM),
        b if b == FURNACE || b == FURNACE_LIT => held_pickaxe_tier.map(|_| FURNACE_ITEM),
        b if b == MOSS_BLOCK => Some(MOSS_BLOCK_ITEM),
        b if b == MOSS_CARPET => Some(MOSS_CARPET_ITEM),
        b if b == CAVE_VINES_LIT || b == CAVE_VINES_PLANT_LIT => Some(GLOW_BERRIES_ITEM),
        b if b == SCULK_CATALYST => Some(SCULK_CATALYST_ITEM),
        b if b == DIRT || b == GRASS || b == PODZOL => Some(DIRT_ITEM),
        b if b == COARSE_DIRT => Some(COARSE_DIRT_ITEM),
        b if b == ROOTED_DIRT => Some(ROOTED_DIRT_ITEM),
        b if b == MUD => Some(MUD_ITEM),
        b if b == CLAY => Some(CLAY_BALL_ITEM),
        b if b == SAND => Some(SAND_ITEM),
        b if b == RED_SAND => Some(RED_SAND_ITEM),
        b if b == GRAVEL => Some(GRAVEL_ITEM),
        b if b == SNOW_LAYER || b == SNOW_BLOCK || b == POWDER_SNOW => Some(SNOWBALL_ITEM),
        b if b == SCULK => Some(SCULK_ITEM),
        b if b == ICE => None,
        b if b == OAK_LOG => Some(OAK_LOG_ITEM),
        b if b == BIRCH_LOG => Some(BIRCH_LOG_ITEM),
        b if b == SPRUCE_LOG => Some(SPRUCE_LOG_ITEM),
        b if b == JUNGLE_LOG => Some(JUNGLE_LOG_ITEM),
        b if b == ACACIA_LOG => Some(ACACIA_LOG_ITEM),
        b if b == CHERRY_LOG => Some(CHERRY_LOG_ITEM),
        b if b == DARK_OAK_LOG => Some(DARK_OAK_LOG_ITEM),
        b if b == PALE_OAK_LOG => Some(PALE_OAK_LOG_ITEM),
        b if b == MANGROVE_LOG => Some(MANGROVE_LOG_ITEM),
        b if b == MANGROVE_ROOTS => Some(MANGROVE_ROOTS_ITEM),
        b if b == BAMBOO => Some(BAMBOO_ITEM),
        b if b == CACTUS => Some(CACTUS_ITEM),
        b if b == SUGAR_CANE => Some(SUGAR_CANE_ITEM),
        b if b == LILY_PAD => Some(LILY_PAD_ITEM),
        b if b == KELP || b == KELP_PLANT => Some(KELP_ITEM),
        b if b == DANDELION => Some(DANDELION_ITEM),
        b if b == POPPY => Some(POPPY_ITEM),
        b if b == BLUE_ORCHID => Some(BLUE_ORCHID_ITEM),
        b if b == ALLIUM => Some(ALLIUM_ITEM),
        b if b == AZURE_BLUET => Some(AZURE_BLUET_ITEM),
        b if b == RED_TULIP => Some(RED_TULIP_ITEM),
        b if b == OXEYE_DAISY => Some(OXEYE_DAISY_ITEM),
        b if b == CORNFLOWER => Some(CORNFLOWER_ITEM),
        b if b == PINK_PETALS => Some(PINK_PETALS_ITEM),
        b if b == SUNFLOWER_LOWER => Some(SUNFLOWER_ITEM),
        b if b == BROWN_MUSHROOM => Some(BROWN_MUSHROOM_ITEM),
        b if b == RED_MUSHROOM => Some(RED_MUSHROOM_ITEM),
        b if b == BROWN_MUSHROOM_BLOCK || b == RED_MUSHROOM_BLOCK => {
            let mut state = resource_revision;
            for component in [pos.x, pos.y, pos.z] {
                state = splitmix64(state ^ (i64::from(component) as u64));
            }
            if splitmix64(state).is_multiple_of(5) {
                Some(if b == BROWN_MUSHROOM_BLOCK {
                    BROWN_MUSHROOM_ITEM
                } else {
                    RED_MUSHROOM_ITEM
                })
            } else {
                None
            }
        }
        b if b == DEAD_BUSH => {
            let mut state = resource_revision;
            for component in [pos.x, pos.y, pos.z] {
                state = splitmix64(state ^ (i64::from(component) as u64));
            }
            if splitmix64(state).is_multiple_of(2) {
                Some(STICK_ITEM)
            } else {
                None
            }
        }
        b if b == OAK_PLANKS => Some(OAK_PLANKS_ITEM),
        b if b == SPRUCE_PLANKS => Some(SPRUCE_PLANKS_ITEM),
        b if b == ACACIA_PLANKS => Some(ACACIA_PLANKS_ITEM),
        b if b == DARK_OAK_PLANKS => Some(DARK_OAK_PLANKS_ITEM),
        b if b == OAK_FENCE => Some(OAK_FENCE_ITEM),
        b if b == HAY_BLOCK => Some(HAY_BLOCK_ITEM),
        b if b == RAIL => Some(RAIL_ITEM),
        b if b == CARVED_PUMPKIN => Some(CARVED_PUMPKIN_ITEM),
        b if b == BOOKSHELF => Some(BOOK_ITEM),
        b if b == COBWEB => Some(STRING_ITEM),
        b if b == TNT => Some(TNT_ITEM),
        b if b == GLASS || b == SPAWNER => None,
        b if b == CRAFTING_TABLE => Some(CRAFTING_TABLE_ITEM),
        b if b == CHEST => Some(CHEST_ITEM),
        b if b == TORCH
            || b == WALL_TORCH_NORTH
            || b == WALL_TORCH_SOUTH
            || b == WALL_TORCH_WEST
            || b == WALL_TORCH_EAST =>
        {
            Some(TORCH_ITEM)
        }
        b if b == OAK_LEAVES
            || b == BIRCH_LEAVES
            || b == SPRUCE_LEAVES
            || b == JUNGLE_LEAVES
            || b == ACACIA_LEAVES
            || b == CHERRY_LEAVES
            || b == DARK_OAK_LEAVES
            || b == PALE_OAK_LEAVES
            || b == MANGROVE_LEAVES
            || b == AZALEA_LEAVES
            || b == FLOWERING_AZALEA_LEAVES =>
        {
            let mut state = resource_revision;
            for component in [pos.x, pos.y, pos.z] {
                state = splitmix64(state ^ (i64::from(component) as u64));
            }
            match splitmix64(state) % 1000 {
                0..50 => Some(OAK_SAPLING_ITEM),
                50..70 => Some(STICK_ITEM),
                70..75 if b == OAK_LEAVES || b == DARK_OAK_LEAVES => Some(APPLE_ITEM),
                _ => None,
            }
        }
        _ => None,
    }
}

#[derive(Debug)]
pub enum NormalRegionError {
    CoordinateOverflow,
    UnavailableResident(ChunkPos),
    MissingBiomes(ChunkPos),
    InvalidEdit,
    OutputBudget,
    AllocationCapacity,
    Generation(NormalSurfacePreviewError),
    Environment(OverworldEnvironmentError),
    Session(SessionError),
    Editor(EditError),
    Capture(SnapshotCaptureError),
    Profile(CoreProfileError),
    Mapping(ProjectionError),
    Catalogue(SectionError),
    Chunk(CandidateChunkError),
    Wire(WireError),
}

#[derive(Debug)]
pub struct NormalRegion {
    center: ChunkPos,
    world: WorldSession,
}

#[derive(Debug)]
pub struct StagedRegionChunk {
    pub position: ChunkPos,
    pub revision: u64,
    pub payload: Vec<u8>,
}

#[must_use = "commit the accepted edit or drop the candidate without publishing"]
pub struct PreparedRegionEdit<'a> {
    edit: PreparedSessionEdit<'a>,
}

impl PreparedRegionEdit<'_> {
    pub fn event(&self) -> BlockEvent {
        self.edit.event()
    }

    pub fn occupied_after(&self, position: BlockPos) -> Option<bool> {
        occupancy(position, |pos| self.edit.block_after(pos).ok())
    }

    pub fn commit(self) -> SessionCommandResult {
        self.edit.commit()
    }
}

/// Split the staged chunks at packet boundaries for an ordered loading exchange.
/// The byte allowance covers chunk payloads. The caller still owns framing,
/// any bootstrap packets and the per-batch acknowledgement.
pub fn group_chunk_payloads(
    chunks: &[StagedRegionChunk],
    maximum_payload_bytes: usize,
) -> Result<Vec<&[StagedRegionChunk]>, NormalRegionError> {
    if chunks.len() != REGION_CHUNKS
        || chunks
            .iter()
            .any(|chunk| chunk.payload.len() > maximum_payload_bytes)
    {
        return Err(NormalRegionError::OutputBudget);
    }
    let mut groups = Vec::new();
    groups
        .try_reserve_exact(chunks.len())
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    let mut first = 0;
    let mut remaining = maximum_payload_bytes;
    for (index, chunk) in chunks.iter().enumerate() {
        if chunk.payload.len() > remaining {
            groups.push(&chunks[first..index]);
            first = index;
            remaining = maximum_payload_bytes;
        }
        remaining -= chunk.payload.len();
    }
    groups.push(&chunks[first..]);
    Ok(groups)
}

impl NormalRegion {
    /// Explicit all-or-nothing generation and admission of the nine residents.
    /// No store is opened and no read triggers generation.
    pub fn generate(seed: i64, center: ChunkPos) -> Result<Self, NormalRegionError> {
        let positions = positions(center)?;
        let mut world = WorldSession::new_disposable(SessionLimits {
            maximum_resident_chunks: REGION_CHUNKS,
            maximum_entries_per_chunk: MAXIMUM_STAGED_WORLD_ENTRIES,
            maximum_total_entries: REGION_CHUNKS * MAXIMUM_STAGED_WORLD_ENTRIES,
            maximum_commands_per_step: 1,
        })
        .map_err(NormalRegionError::Session)?;
        for position in positions {
            let mut snapshot = materialize_normal_surface_preview(seed, position, AIR, SURFACE)
                .map_err(NormalRegionError::Generation)?;
            let mut tops = [[i32::MIN; 16]; 16];
            for (cell, _) in &snapshot.entries {
                let top = &mut tops[usize::from(cell.z)][usize::from(cell.x)];
                *top = (*top).max(cell.y);
            }
            for (cell, state) in &mut snapshot.entries {
                if cell.y < tops[usize::from(cell.z)][usize::from(cell.x)] {
                    *state = STONE;
                }
            }
            world
                .create_snapshot(snapshot)
                .map_err(NormalRegionError::Session)?;
        }
        Ok(Self { center, world })
    }

    pub fn world(&self) -> &WorldSession {
        &self.world
    }

    /// Move generation custody into the editor used by the private player.
    /// The staging world is consumed before a session can use the editor.
    pub fn into_editor(self, maximum_entries: usize) -> Result<ChunkEditor, NormalRegionError> {
        let mut snapshots = Vec::new();
        snapshots
            .try_reserve_exact(REGION_CHUNKS)
            .map_err(|_| NormalRegionError::AllocationCapacity)?;
        for position in positions(self.center)? {
            let resident = self
                .world
                .resident(position)
                .ok_or(NormalRegionError::UnavailableResident(position))?;
            snapshots.push(
                resident
                    .capture_projection_source(maximum_entries)
                    .map_err(NormalRegionError::Capture)?,
            );
        }
        ChunkEditor::new_disposable_region(self.center, snapshots, maximum_entries)
            .map_err(NormalRegionError::Editor)
    }

    pub fn apply_step(
        &mut self,
        commands: &[BlockCommand],
    ) -> Result<Vec<SessionCommandResult>, NormalRegionError> {
        if commands.len() > 1 || commands.iter().any(|command| !valid_command(command)) {
            return Err(NormalRegionError::InvalidEdit);
        }
        self.world
            .apply_step(commands)
            .map_err(NormalRegionError::Session)
    }

    /// Stage a single changed terrain edit and hold the exact resident set.
    /// The actor, material ledger and output must be prepared before commit.
    pub fn prepare_edit(
        &mut self,
        command: BlockCommand,
    ) -> Result<PreparedRegionEdit<'_>, NormalRegionError> {
        if !valid_command(&command) {
            return Err(NormalRegionError::InvalidEdit);
        }
        let edit = self
            .world
            .prepare_changed(command, MAXIMUM_STAGED_WORLD_ENTRIES)
            .map_err(NormalRegionError::Session)?;
        Ok(PreparedRegionEdit { edit })
    }

    /// End custody for one chunk. Subsequent full-region staging refuses the
    /// missing resident until a new region is generated.
    pub fn unload(&mut self, position: ChunkPos) -> Result<UnloadReport, NormalRegionError> {
        self.world
            .unload(position, UnloadPolicy::DiscardDirty)
            .map_err(NormalRegionError::Session)
    }

    pub fn occupied(&self, position: BlockPos) -> Option<bool> {
        occupancy(position, |pos| self.world.block(pos).ok())
    }

    /// Prepare all nine real chunk-data payloads under the exact current biome
    /// profile. The batch remains private until every resident is rendered.
    pub fn stage_chunk_batch(
        &self,
        profile: &CandidateCoreProfile,
        maximum_bytes: usize,
    ) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
        let plains = ["minecraft:plains"; REGION_CHUNK_BIOMES];
        self.stage_chunk_batch_with_biomes(profile, maximum_bytes, |_| Some(&plains))
    }

    /// Accept semantic names in section order, each section x-fastest, then z,
    /// then quart y. Resolve against this exact configuration's ordered family.
    /// Every resident must supply all quart cells; missing names are errors.
    pub fn stage_chunk_batch_with_biomes<'a>(
        &self,
        profile: &CandidateCoreProfile,
        maximum_bytes: usize,
        biomes: impl Fn(ChunkPos) -> Option<&'a [&'a str; REGION_CHUNK_BIOMES]>,
    ) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
        stage_region_chunk_batch(
            self.center,
            profile,
            MAXIMUM_STAGED_WORLD_ENTRIES,
            maximum_bytes,
            biomes,
            |position| {
                let editor = self
                    .world
                    .resident(position)
                    .ok_or(NormalRegionError::UnavailableResident(position))?;
                let snapshot = editor
                    .capture_projection_source(MAXIMUM_STAGED_WORLD_ENTRIES)
                    .map_err(NormalRegionError::Capture)?;
                Ok((snapshot, editor.revision()))
            },
        )
    }
}

/// Generate and admit full-height density for the nine disposable residents.
/// The client renderer and all player actions borrow the returned editor.
pub fn generate_full_depth_region(
    seed: i64,
    center: ChunkPos,
) -> Result<ChunkEditor, NormalRegionError> {
    if seed == 0 && center == (ChunkPos { x: 0, z: 0 }) {
        let snapshots = cached_seed_zero_origin()?.iter().cloned().collect();
        return ChunkEditor::new_full_depth_region(center, snapshots)
            .map_err(NormalRegionError::Editor);
    }
    let mut snapshots = Vec::new();
    snapshots
        .try_reserve_exact(REGION_CHUNKS)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    for position in positions(center)? {
        let snapshot = materialize_normal_depth_preview(seed, position, FULL_DEPTH_MATERIALS)
            .map_err(NormalRegionError::Generation)?;
        snapshots.push(snapshot);
    }
    vegetation::decorate(seed, center, &mut snapshots)?;
    ChunkEditor::new_full_depth_region(center, snapshots).map_err(NormalRegionError::Editor)
}

const MAX_PREFETCH_CACHE: usize = 256;

fn parallel_workers(item_count: usize, cap: usize) -> usize {
    std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(2, cap)
        .min(item_count.max(1))
}

fn build_origin_region(seed: i64) -> Result<[ChunkSnapshot; REGION_CHUNKS], NormalRegionError> {
    let origin = ChunkPos { x: 0, z: 0 };
    let targets = positions(origin)?;
    let slots: [Mutex<Option<Result<ChunkSnapshot, NormalRegionError>>>; REGION_CHUNKS] =
        core::array::from_fn(|_| Mutex::new(None));
    let next_idx = AtomicUsize::new(0);
    let worker_count = parallel_workers(REGION_CHUNKS, 8);
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                let mut generator = match OverworldDepthGenerator::new(seed) {
                    Ok(generator) => generator,
                    Err(err) => {
                        loop {
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            if idx >= REGION_CHUNKS {
                                break;
                            }
                            *slots[idx].lock().unwrap_or_else(|e| e.into_inner()) =
                                Some(Err(NormalRegionError::Generation(
                                    NormalSurfacePreviewError::EqualStates,
                                )));
                            let _ = &err;
                        }
                        return;
                    }
                };
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= REGION_CHUNKS {
                        break;
                    }
                    let res = generator
                        .materialize_depth_chunk(
                            targets[idx],
                            FULL_DEPTH_MATERIALS,
                            OverworldBiome::Plains,
                        )
                        .map_err(NormalRegionError::Generation);
                    *slots[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
                }
            });
        }
    });
    let mut snapshots = Vec::new();
    snapshots
        .try_reserve_exact(REGION_CHUNKS)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    for slot in &slots {
        let item = slot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_else(|| {
                materialize_normal_depth_preview(seed, origin, FULL_DEPTH_MATERIALS)
                    .map_err(NormalRegionError::Generation)
            })?;
        snapshots.push(item);
    }
    vegetation::decorate(seed, origin, &mut snapshots)?;
    snapshots
        .try_into()
        .map_err(|_| NormalRegionError::AllocationCapacity)
}

fn cached_seed_zero_origin() -> Result<Arc<[ChunkSnapshot; REGION_CHUNKS]>, NormalRegionError> {
    static SEED_ZERO_ORIGIN: OnceLock<Arc<[ChunkSnapshot; REGION_CHUNKS]>> = OnceLock::new();
    if let Some(origin) = SEED_ZERO_ORIGIN.get() {
        return Ok(Arc::clone(origin));
    }
    let built = Arc::new(build_origin_region(0)?);
    let _ = SEED_ZERO_ORIGIN.set(Arc::clone(&built));
    Ok(SEED_ZERO_ORIGIN.get().map_or(built, Arc::clone))
}

struct PrefetchState {
    center: ChunkPos,
    heading: (i64, i64),
    environment_preserve_spawn_radius: Option<i32>,
    full_overworld_w1: bool,
    queue: VecDeque<ChunkPos>,
    in_flight: BTreeSet<ChunkPos>,
    pinned: BTreeSet<ChunkPos>,
    cache: BTreeMap<ChunkPos, ChunkSnapshot>,
    errors: BTreeMap<ChunkPos, NormalRegionError>,
    shutdown: bool,
}

struct OverworldPrefetchPool {
    shared: Arc<(Mutex<PrefetchState>, Condvar)>,
    workers: Vec<std::thread::JoinHandle<()>>,
}

impl OverworldPrefetchPool {
    fn new(
        seed: i64,
        environment_preserve_spawn_radius: Option<i32>,
        full_overworld_w1: bool,
    ) -> Self {
        let shared = Arc::new((
            Mutex::new(PrefetchState {
                center: ChunkPos { x: 0, z: 0 },
                heading: (0, 0),
                environment_preserve_spawn_radius,
                full_overworld_w1,
                queue: VecDeque::new(),
                in_flight: BTreeSet::new(),
                pinned: BTreeSet::new(),
                cache: BTreeMap::new(),
                errors: BTreeMap::new(),
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let worker_count = std::thread::available_parallelism()
            .map_or(2, |n| n.get())
            .clamp(2, 4);
        let mut workers = Vec::with_capacity(worker_count);
        for worker_idx in 0..worker_count {
            let shared = Arc::clone(&shared);
            let spawned = std::thread::Builder::new()
                .name(format!("ironleaf-prefetch-{worker_idx}"))
                .spawn(move || {
                    let mut generator: Option<OverworldDepthGenerator> = None;
                    let mut biome_sampler: Option<OverworldBiomeSampler> = None;
                    let (lock, cvar) = &*shared;
                    loop {
                        let (pos, env_radius, w1_enabled) = {
                            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                            while !state.shutdown && state.queue.is_empty() {
                                state = cvar.wait(state).unwrap_or_else(|e| e.into_inner());
                            }
                            if state.shutdown {
                                break;
                            }
                            let Some(pos) = state.queue.pop_front() else {
                                continue;
                            };
                            if state.cache.contains_key(&pos) || state.in_flight.contains(&pos) {
                                continue;
                            }
                            state.in_flight.insert(pos);
                            (
                                pos,
                                state.environment_preserve_spawn_radius,
                                state.full_overworld_w1,
                            )
                        };
                        let result = (|| -> Result<ChunkSnapshot, NormalRegionError> {
                            let generator = match generator.as_mut() {
                                Some(existing) => existing,
                                None => {
                                    let created = OverworldDepthGenerator::new(seed)
                                        .map_err(NormalRegionError::Generation)?;
                                    generator.insert(created)
                                }
                            };
                            if w1_enabled && biome_sampler.is_none() {
                                let sampler = OverworldBiomeSampler::new(seed).map_err(|err| {
                                    NormalRegionError::Generation(
                                        NormalSurfacePreviewError::Climate(err),
                                    )
                                })?;
                                biome_sampler = Some(sampler);
                            }
                            generate_streaming_chunk_with(
                                generator,
                                biome_sampler.as_mut(),
                                seed,
                                pos,
                                env_radius,
                                w1_enabled,
                            )
                        })();
                        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                        state.in_flight.remove(&pos);
                        if state.environment_preserve_spawn_radius == env_radius
                            && state.full_overworld_w1 == w1_enabled
                        {
                            match result {
                                Ok(snapshot) => {
                                    while state.cache.len() >= MAX_PREFETCH_CACHE {
                                        let center = state.center;
                                        let evict = state
                                            .cache
                                            .keys()
                                            .filter(|k| !state.pinned.contains(k))
                                            .copied()
                                            .max_by_key(|k| {
                                                let dx = i64::from(k.x) - i64::from(center.x);
                                                let dz = i64::from(k.z) - i64::from(center.z);
                                                dx * dx + dz * dz
                                            });
                                        if let Some(key) = evict {
                                            state.cache.remove(&key);
                                        } else {
                                            break;
                                        }
                                    }
                                    state.errors.remove(&pos);
                                    state.cache.insert(pos, snapshot);
                                }
                                Err(err) => {
                                    state.errors.insert(pos, err);
                                }
                            }
                        }
                        cvar.notify_all();
                    }
                });
            if let Ok(handle) = spawned {
                workers.push(handle);
            }
        }
        Self { shared, workers }
    }
}

impl Drop for OverworldPrefetchPool {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        {
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            state.shutdown = true;
            state.queue.clear();
            cvar.notify_all();
        }
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

impl fmt::Debug for OverworldPrefetchPool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OverworldPrefetchPool")
            .field("workers", &self.workers.len())
            .finish()
    }
}

fn generate_streaming_chunk_with(
    generator: &mut OverworldDepthGenerator,
    biome_sampler: Option<&mut OverworldBiomeSampler>,
    seed: i64,
    position: ChunkPos,
    env_preserve_radius: Option<i32>,
    full_overworld_w1: bool,
) -> Result<ChunkSnapshot, NormalRegionError> {
    if full_overworld_w1 {
        let sampler = biome_sampler.ok_or(NormalRegionError::MissingBiomes(position))?;
        let biomes = sampler
            .sample_chunk(position)
            .map_err(NormalRegionError::Generation)?;
        let mut snapshot = generator
            .materialize_depth_chunk(position, FULL_DEPTH_MATERIALS, OverworldBiome::Plains)
            .map_err(NormalRegionError::Generation)?;
        apply_full_overworld_w1_to_chunk(seed, &biomes, FULL_OVERWORLD_MATERIALS, &mut snapshot)
            .map_err(NormalRegionError::Environment)?;
        vegetation::decorate_full_overworld_w1_chunk(seed, &biomes, &mut snapshot)?;
        structures::decorate_full_overworld_w4_structures(seed, &biomes, &mut snapshot)?;
        return Ok(snapshot);
    }
    let biome = generator
        .classify_biome(position)
        .map_err(NormalRegionError::Generation)?;
    let mut snapshot = generator
        .materialize_depth_chunk(position, FULL_DEPTH_MATERIALS, biome)
        .map_err(NormalRegionError::Generation)?;
    match env_preserve_radius {
        None => {
            vegetation::decorate_streaming_chunk(seed, biome, &mut snapshot)?;
        }
        Some(radius) => {
            let preserve = chunk_in_spawn_radius(position, radius);
            apply_environment_to_chunk(seed, biome, preserve, ENVIRONMENT_MATERIALS, &mut snapshot)
                .map_err(NormalRegionError::Environment)?;
            if preserve {
                vegetation::decorate_streaming_chunk(seed, biome, &mut snapshot)?;
            } else {
                vegetation::decorate_environment_streaming_chunk(seed, biome, &mut snapshot)?;
            }
        }
    }
    Ok(snapshot)
}

const MAX_BIOME_CACHE_CHUNKS: usize = 512;

/// Deterministic streaming overworld base-chunk generator.
/// The 3x3 origin around `(0, 0)` matches `generate_full_depth_region`; chunks outside it
/// are biome-classified and decorated within their single-chunk footprint.
#[derive(Debug)]
pub struct OverworldStreamer {
    generator: OverworldDepthGenerator,
    biome_sampler: OverworldBiomeSampler,
    biome_cache: BTreeMap<ChunkPos, ChunkBiomeGrid>,
    origin_region: Option<Arc<[ChunkSnapshot; REGION_CHUNKS]>>,
    environment_preserve_spawn_radius: Option<i32>,
    full_overworld_w1: bool,
    prefetch: Option<OverworldPrefetchPool>,
}

impl OverworldStreamer {
    pub fn new(seed: i64) -> Result<Self, NormalRegionError> {
        Self::build(seed, false)
    }

    /// Start directly in full Overworld mode. Its generator never consults
    /// the nine depth-preview chunks, even when the window includes spawn.
    pub fn new_full_overworld(seed: i64) -> Result<Self, NormalRegionError> {
        Self::build(seed, true)
    }

    fn build(seed: i64, full_overworld_w1: bool) -> Result<Self, NormalRegionError> {
        let generator =
            OverworldDepthGenerator::new(seed).map_err(NormalRegionError::Generation)?;
        let biome_sampler = OverworldBiomeSampler::new(seed).map_err(|err| {
            NormalRegionError::Generation(NormalSurfacePreviewError::Climate(err))
        })?;
        let origin_region = if full_overworld_w1 {
            None
        } else if seed == 0 {
            Some(cached_seed_zero_origin()?)
        } else {
            Some(Arc::new(build_origin_region(seed)?))
        };
        Ok(Self {
            generator,
            biome_sampler,
            biome_cache: BTreeMap::new(),
            origin_region,
            environment_preserve_spawn_radius: None,
            full_overworld_w1,
            prefetch: None,
        })
    }

    /// Enable opt-in Overworld environment enrichment (water, shorelines,
    /// deepslate, ores, birch/spruce trees, and flowers). Legacy callers leave
    /// this disabled for exact depth-preview parity.
    pub fn enable_environment_pack(&mut self, preserve_spawn_surface_radius: i32) {
        self.environment_preserve_spawn_radius = Some(preserve_spawn_surface_radius);
        if let Some(pool) = &self.prefetch {
            let (lock, cvar) = &*pool.shared;
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            state.environment_preserve_spawn_radius = Some(preserve_spawn_surface_radius);
            state.cache.clear();
            state.errors.clear();
            state.queue.clear();
            cvar.notify_all();
        }
    }

    /// Enable Wave W1 full 56-biome Overworld terrain, shorelines, snow, ice,
    /// lava aquifers, and biome vegetation everywhere (including spawn).
    pub fn enable_full_overworld_worldgen(&mut self) {
        self.full_overworld_w1 = true;
        self.origin_region = None;
        self.environment_preserve_spawn_radius = None;
        self.biome_cache.clear();
        if let Some(pool) = &self.prefetch {
            let (lock, cvar) = &*pool.shared;
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            state.full_overworld_w1 = true;
            state.environment_preserve_spawn_radius = None;
            state.cache.clear();
            state.errors.clear();
            state.queue.clear();
            cvar.notify_all();
        }
    }

    pub fn is_full_overworld_worldgen_enabled(&self) -> bool {
        self.full_overworld_w1
    }

    fn sample_chunk_cached(
        &mut self,
        position: ChunkPos,
    ) -> Result<&ChunkBiomeGrid, NormalRegionError> {
        if !self.biome_cache.contains_key(&position) {
            let sampled = self
                .biome_sampler
                .sample_chunk(position)
                .map_err(NormalRegionError::Generation)?;
            if self.biome_cache.len() >= MAX_BIOME_CACHE_CHUNKS
                && let Some(evict) = self.biome_cache.keys().next().copied()
            {
                self.biome_cache.remove(&evict);
            }
            self.biome_cache.insert(position, sampled);
        }
        self.biome_cache
            .get(&position)
            .ok_or(NormalRegionError::MissingBiomes(position))
    }

    /// Sample (with bounded LRU-style eviction) the 24x64 wire-encoded biome sections for `position`.
    pub fn sample_chunk_wire_biomes(
        &mut self,
        position: ChunkPos,
    ) -> Result<[[i32; 64]; 24], NormalRegionError> {
        Ok(self.sample_chunk_cached(position)?.wire_sections)
    }

    /// Sample (with bounded cache reuse) the chunk-center surface biome for `position`.
    pub fn sample_chunk_surface_biome(
        &mut self,
        position: ChunkPos,
    ) -> Result<ironleaf_world::overworld_biomes::FullOverworldBiome, NormalRegionError> {
        Ok(self.sample_chunk_cached(position)?.surface[10])
    }

    pub fn seed(&self) -> i64 {
        self.generator.seed()
    }

    pub fn enable_background_prefetch(&mut self) {
        if self.prefetch.is_none() {
            self.prefetch = Some(OverworldPrefetchPool::new(
                self.seed(),
                self.environment_preserve_spawn_radius,
                self.full_overworld_w1,
            ));
        }
    }

    pub fn prefetch_ring(&mut self, center: ChunkPos, ring_radius: i32) {
        let Some(pool) = &self.prefetch else {
            return;
        };
        if ring_radius <= 0 {
            return;
        }
        let keep_bound = u32::try_from(ring_radius).unwrap_or(0).saturating_add(2);
        let (lock, cvar) = &*pool.shared;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        let state = &mut *state;
        if center != state.center {
            state.heading = (
                i64::from(center.x) - i64::from(state.center.x),
                i64::from(center.z) - i64::from(state.center.z),
            );
            state.center = center;
        }
        let heading = state.heading;
        let ring = ordered_ring_positions(center, heading, ring_radius);
        let pinned = &state.pinned;
        state.cache.retain(|k, _| {
            k.x.abs_diff(center.x).max(k.z.abs_diff(center.z)) <= keep_bound || pinned.contains(k)
        });
        for pos in ring {
            if !state.cache.contains_key(&pos)
                && !state.in_flight.contains(&pos)
                && !state.queue.contains(&pos)
            {
                state.queue.push_back(pos);
            }
        }
        state.queue.retain(|pos| {
            pinned.contains(pos)
                || (pos.x.abs_diff(center.x).max(pos.z.abs_diff(center.z)) <= keep_bound
                    && !state.cache.contains_key(pos))
        });
        state.queue.make_contiguous().sort_by_key(|&pos| {
            (
                !pinned.contains(&pos),
                prefetch_priority_key(center, heading, pos),
            )
        });
        cvar.notify_all();
    }

    fn origin_chunk_if_applicable(
        &self,
        pos: ChunkPos,
    ) -> Result<Option<ChunkSnapshot>, NormalRegionError> {
        let Some(origin) = &self.origin_region else {
            return Ok(None);
        };
        let Some(cached) = origin.iter().find(|snapshot| snapshot.position == pos) else {
            return Ok(None);
        };
        match self.environment_preserve_spawn_radius {
            None => Ok(Some(cached.clone())),
            Some(radius) if chunk_in_spawn_radius(pos, radius) => {
                let mut snapshot = cached.clone();
                apply_environment_to_chunk(
                    self.seed(),
                    OverworldBiome::Plains,
                    true,
                    ENVIRONMENT_MATERIALS,
                    &mut snapshot,
                )
                .map_err(NormalRegionError::Environment)?;
                Ok(Some(snapshot))
            }
            Some(_) => Ok(None),
        }
    }

    pub fn take_or_generate_batch(
        &mut self,
        positions: &[ChunkPos],
    ) -> Result<Vec<ChunkSnapshot>, NormalRegionError> {
        let mut results: Vec<Option<ChunkSnapshot>> = vec![None; positions.len()];
        let mut misses = Vec::new();
        for (idx, &pos) in positions.iter().enumerate() {
            if let Some(origin) = self.origin_chunk_if_applicable(pos)? {
                results[idx] = Some(origin);
            } else {
                misses.push((idx, pos));
            }
        }
        if !misses.is_empty()
            && let Some(pool) = &self.prefetch
        {
            let (lock, cvar) = &*pool.shared;
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            for &(_, pos) in &misses {
                state.pinned.insert(pos);
            }
            let mut fallback = Vec::new();
            loop {
                let mut pushed = false;
                for &(idx, pos) in &misses {
                    if results[idx].is_some() || fallback.iter().any(|&(f_idx, _)| f_idx == idx) {
                        continue;
                    }
                    if let Some(snap) = state.cache.remove(&pos) {
                        results[idx] = Some(snap);
                    } else if state.errors.remove(&pos).is_some()
                        || state.shutdown
                        || pool.workers.is_empty()
                    {
                        fallback.push((idx, pos));
                    } else if !state.in_flight.contains(&pos) && !state.queue.contains(&pos) {
                        state.queue.push_front(pos);
                        pushed = true;
                    }
                }
                if pushed {
                    cvar.notify_all();
                }
                if misses.iter().all(|&(idx, _)| {
                    results[idx].is_some() || fallback.iter().any(|&(f_idx, _)| f_idx == idx)
                }) {
                    break;
                }
                state = cvar.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            for &(_, pos) in &misses {
                state.pinned.remove(&pos);
            }
        }
        for (idx, pos) in misses {
            if results[idx].is_none() {
                results[idx] = Some(self.generate_base_chunk(pos)?);
            }
        }
        let mut out = Vec::new();
        out.try_reserve_exact(positions.len())
            .map_err(|_| NormalRegionError::AllocationCapacity)?;
        for slot in results {
            out.push(slot.ok_or(NormalRegionError::AllocationCapacity)?);
        }
        Ok(out)
    }

    pub fn generate_base_chunk(
        &mut self,
        position: ChunkPos,
    ) -> Result<ChunkSnapshot, NormalRegionError> {
        if let Some(origin) = self.origin_chunk_if_applicable(position)? {
            return Ok(origin);
        }
        let seed = self.seed();
        generate_streaming_chunk_with(
            &mut self.generator,
            Some(&mut self.biome_sampler),
            seed,
            position,
            self.environment_preserve_spawn_radius,
            self.full_overworld_w1,
        )
    }

    pub fn generate_window(
        &mut self,
        center: ChunkPos,
        radius: i32,
    ) -> Result<Vec<ChunkSnapshot>, NormalRegionError> {
        if radius < 0 {
            return Err(NormalRegionError::CoordinateOverflow);
        }
        let side_i32 = radius
            .checked_mul(2)
            .and_then(|v| v.checked_add(1))
            .ok_or(NormalRegionError::CoordinateOverflow)?;
        let side = usize::try_from(side_i32).map_err(|_| NormalRegionError::CoordinateOverflow)?;
        let count = side
            .checked_mul(side)
            .ok_or(NormalRegionError::CoordinateOverflow)?;
        let mut targets = Vec::new();
        targets
            .try_reserve_exact(count)
            .map_err(|_| NormalRegionError::AllocationCapacity)?;
        for dz in -radius..=radius {
            let z = center
                .z
                .checked_add(dz)
                .ok_or(NormalRegionError::CoordinateOverflow)?;
            z.checked_mul(16)
                .and_then(|origin| origin.checked_add(19))
                .ok_or(NormalRegionError::CoordinateOverflow)?;
            for dx in -radius..=radius {
                let x = center
                    .x
                    .checked_add(dx)
                    .ok_or(NormalRegionError::CoordinateOverflow)?;
                x.checked_mul(16)
                    .and_then(|origin| origin.checked_add(19))
                    .ok_or(NormalRegionError::CoordinateOverflow)?;
                targets.push(ChunkPos { x, z });
            }
        }

        let mut snapshots: Vec<Option<ChunkSnapshot>> = vec![None; count];
        let mut misses = Vec::new();
        for (slot_idx, &pos) in targets.iter().enumerate() {
            if let Some(origin) = self.origin_chunk_if_applicable(pos)? {
                snapshots[slot_idx] = Some(origin);
            } else {
                misses.push((slot_idx, pos));
            }
        }
        if misses.len() < 2 {
            for (slot_idx, pos) in misses {
                snapshots[slot_idx] = Some(self.generate_base_chunk(pos)?);
            }
        } else {
            let seed = self.seed();
            let env_radius = self.environment_preserve_spawn_radius;
            let full_w1 = self.full_overworld_w1;
            let miss_slots: Vec<Mutex<Option<Result<ChunkSnapshot, NormalRegionError>>>> =
                (0..misses.len()).map(|_| Mutex::new(None)).collect();
            let next_idx = AtomicUsize::new(0);
            let worker_count = parallel_workers(misses.len(), 8);
            std::thread::scope(|scope| {
                for _ in 0..worker_count {
                    scope.spawn(|| {
                        let mut generator = match OverworldDepthGenerator::new(seed) {
                            Ok(generator) => generator,
                            Err(err) => {
                                loop {
                                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                                    if idx >= misses.len() {
                                        break;
                                    }
                                    *miss_slots[idx].lock().unwrap_or_else(|e| e.into_inner()) =
                                        Some(Err(NormalRegionError::Generation(
                                            NormalSurfacePreviewError::EqualStates,
                                        )));
                                    let _ = &err;
                                }
                                return;
                            }
                        };
                        let mut biome_sampler = if full_w1 {
                            match OverworldBiomeSampler::new(seed) {
                                Ok(sampler) => Some(sampler),
                                Err(err) => {
                                    loop {
                                        let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                                        if idx >= misses.len() {
                                            break;
                                        }
                                        *miss_slots[idx]
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner()) =
                                            Some(Err(NormalRegionError::Generation(
                                                NormalSurfacePreviewError::Climate(err),
                                            )));
                                    }
                                    return;
                                }
                            }
                        } else {
                            None
                        };
                        loop {
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            if idx >= misses.len() {
                                break;
                            }
                            let (_, pos) = misses[idx];
                            let res = generate_streaming_chunk_with(
                                &mut generator,
                                biome_sampler.as_mut(),
                                seed,
                                pos,
                                env_radius,
                                full_w1,
                            );
                            *miss_slots[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
                        }
                    });
                }
            });
            for (miss_idx, &(slot_idx, pos)) in misses.iter().enumerate() {
                let res = miss_slots[miss_idx]
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take();
                let snapshot = match res {
                    Some(res) => res?,
                    None => self.generate_base_chunk(pos)?,
                };
                snapshots[slot_idx] = Some(snapshot);
            }
        }

        let mut out = Vec::new();
        out.try_reserve_exact(count)
            .map_err(|_| NormalRegionError::AllocationCapacity)?;
        for slot in snapshots {
            out.push(slot.ok_or(NormalRegionError::AllocationCapacity)?);
        }
        Ok(out)
    }
}

/// Stage the initial 3x3 inner chunk batch around a streaming overworld editor's spawn center.
pub fn stage_initial_streaming_chunk_batch(
    editor: &ChunkEditor,
    profile: &CandidateCoreProfile,
    maximum_bytes: usize,
) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
    if !editor.is_streaming_overworld() {
        return Err(NormalRegionError::UnavailableResident(editor.position()));
    }
    stage_disposable_editor_chunk_batch(editor, profile, maximum_bytes)
}

/// Stage a single resident chunk from an active region or streaming editor,
/// returning the shared cached `Arc<[u8]>` wire payload keyed by `(position, editor.revision())`.
pub fn stage_single_editor_chunk_cached(
    editor: &ChunkEditor,
    position: ChunkPos,
    profile: &CandidateCoreProfile,
    maximum_bytes: usize,
) -> Result<Arc<[u8]>, NormalRegionError> {
    if !editor.is_disposable_region() || !editor.contains_chunk(position) {
        return Err(NormalRegionError::UnavailableResident(position));
    }
    let renderer = cached_region_renderer()?;
    let plains = ["minecraft:plains"; REGION_CHUNK_BIOMES];
    renderer.render_editor(
        editor,
        position,
        &plains,
        profile,
        editor.entry_ceiling(),
        maximum_bytes.min(MAXIMUM_CHUNK_BYTES),
    )
}

/// Stage a single resident chunk from an active region or streaming editor.
pub fn stage_single_editor_chunk(
    editor: &ChunkEditor,
    position: ChunkPos,
    profile: &CandidateCoreProfile,
    maximum_bytes: usize,
) -> Result<StagedRegionChunk, NormalRegionError> {
    let payload = stage_single_editor_chunk_cached(editor, position, profile, maximum_bytes)?;
    Ok(StagedRegionChunk {
        position,
        revision: editor.revision(),
        payload: payload.to_vec(),
    })
}

fn map_items_parallel<Item: Copy + Sync, Out: Send>(
    items: &[Item],
    max_workers: usize,
    map_one: impl Fn(Item) -> Result<Out, NormalRegionError> + Sync,
) -> Result<Vec<Out>, NormalRegionError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(items.len())
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    if items.len() < 2 {
        for &item in items {
            result.push(map_one(item)?);
        }
        return Ok(result);
    }
    let slots: Vec<Mutex<Option<Result<Out, NormalRegionError>>>> =
        (0..items.len()).map(|_| Mutex::new(None)).collect();
    let next_idx = AtomicUsize::new(0);
    let worker_count = parallel_workers(items.len(), max_workers);
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= items.len() {
                        break;
                    }
                    let res = map_one(items[idx]);
                    *slots[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
                }
            });
        }
    });
    for slot in &slots {
        let out = slot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .ok_or(NormalRegionError::AllocationCapacity)??;
        result.push(out);
    }
    Ok(result)
}

fn plains_compressed_context_key(
    profile: &CandidateCoreProfile,
) -> Result<u128, NormalRegionError> {
    let wire_id = profile
        .id("minecraft:worldgen/biome", "minecraft:plains")
        .map_err(NormalRegionError::Profile)?
        .wire_id();
    Ok(u128::from(wire_id as u32))
}

/// Light propagation properties for every original region block state.
pub fn region_block_light_props(state: BlockState) -> BlockLightProps {
    if matches!(
        state,
        AIR | SHORT_GRASS
            | FERN
            | DEAD_BUSH
            | TALL_GRASS_UPPER
            | TALL_GRASS_LOWER
            | CACTUS
            | SUGAR_CANE
            | LILY_PAD
            | VINE_EAST
            | VINE_NORTH
            | VINE_SOUTH
            | VINE_WEST
            | DANDELION
            | POPPY
            | BLUE_ORCHID
            | ALLIUM
            | AZURE_BLUET
            | RED_TULIP
            | OXEYE_DAISY
            | CORNFLOWER
            | BROWN_MUSHROOM
            | RED_MUSHROOM
            | PINK_PETALS
            | SUNFLOWER_UPPER
            | SUNFLOWER_LOWER
            | BAMBOO
            | SNOW_LAYER
            | POWDER_SNOW
            | MOSS_CARPET
            | POINTED_DRIPSTONE_UP
            | POINTED_DRIPSTONE_DOWN
            | SULFUR_SPIKE_UP
            | GLASS
            | OAK_FENCE
            | IRON_BARS
            | SPAWNER
            | COBWEB
            | RAIL
            | CAULDRON
    ) {
        BlockLightProps::TRANSPARENT
    } else if matches!(
        state,
        TORCH
            | WALL_TORCH_NORTH
            | WALL_TORCH_SOUTH
            | WALL_TORCH_WEST
            | WALL_TORCH_EAST
            | CAVE_VINES_LIT
            | CAVE_VINES_PLANT_LIT
    ) {
        BlockLightProps {
            opacity: 0,
            emission: 14,
        }
    } else if state == SCULK_CATALYST {
        BlockLightProps {
            opacity: 15,
            emission: 6,
        }
    } else if state == LAVA {
        BlockLightProps {
            opacity: 1,
            emission: 15,
        }
    } else if matches!(
        state,
        OAK_LEAVES
            | BIRCH_LEAVES
            | SPRUCE_LEAVES
            | JUNGLE_LEAVES
            | ACACIA_LEAVES
            | CHERRY_LEAVES
            | DARK_OAK_LEAVES
            | PALE_OAK_LEAVES
            | MANGROVE_LEAVES
            | MANGROVE_ROOTS
            | AZALEA_LEAVES
            | FLOWERING_AZALEA_LEAVES
            | SEAGRASS
            | KELP
            | KELP_PLANT
            | WATER
            | ICE
    ) {
        BlockLightProps {
            opacity: 1,
            emission: 0,
        }
    } else if state == FURNACE_LIT {
        BlockLightProps {
            opacity: 15,
            emission: 13,
        }
    } else if state == CRYING_OBSIDIAN {
        BlockLightProps {
            opacity: 15,
            emission: 10,
        }
    } else if state == MAGMA_BLOCK {
        BlockLightProps {
            opacity: 15,
            emission: 3,
        }
    } else {
        BlockLightProps::OPAQUE
    }
}

/// Stage a single resident chunk with explicit per-4x4x4-quart wire biome sections and real
/// BFS sky/block lighting computed via `editor.chunk_light_or_compute`.
pub fn stage_single_editor_chunk_compressed_with_biomes_and_real_light(
    editor: &ChunkEditor,
    position: ChunkPos,
    biome_sections: &[[i32; 64]; 24],
    maximum_bytes: usize,
    threshold: usize,
    limits: FrameLimits,
) -> Result<Arc<[u8]>, NormalRegionError> {
    if !editor.is_disposable_region() || !editor.contains_chunk(position) {
        return Err(NormalRegionError::UnavailableResident(position));
    }
    let output_limit = maximum_bytes.min(MAXIMUM_CHUNK_BYTES);
    let renderer = cached_region_renderer()?;
    stage_single_editor_chunk_compressed_with_light(
        editor,
        position,
        &renderer.map,
        &renderer.catalogue,
        biome_sections,
        MappedChunkLimits {
            maximum_entries: editor.entry_ceiling(),
            maximum_output_bytes: output_limit,
            ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
            leaves_id: Some(OAK_LEAVES_WIRE_ID),
            block_entity_types: REGION_BLOCK_ENTITY_TYPES,
        },
        threshold,
        limits,
        region_block_light_props,
        &mut ProjectionCredits {
            cells: CHUNK_CELLS,
            comparisons: CHUNK_CELLS * renderer.map.len(),
        },
    )
    .map_err(NormalRegionError::Chunk)
}

/// Stage a single resident chunk from an active region or streaming editor as a
/// pre-compressed `0x2e` wire frame (`[PacketLength][DataLength][body]`), caching
/// the resulting `Arc<[u8]>` by `(position, editor.revision(), threshold)` with real
/// BFS sky/block lighting computed via `editor.chunk_light_or_compute`.
pub fn stage_single_editor_chunk_compressed_with_real_light(
    editor: &ChunkEditor,
    position: ChunkPos,
    profile: &CandidateCoreProfile,
    maximum_bytes: usize,
    threshold: usize,
    limits: FrameLimits,
) -> Result<Arc<[u8]>, NormalRegionError> {
    let wire_id = profile
        .id("minecraft:worldgen/biome", "minecraft:plains")
        .map_err(NormalRegionError::Profile)?
        .wire_id();
    let biome_sections = [[wire_id; 64]; 24];
    stage_single_editor_chunk_compressed_with_biomes_and_real_light(
        editor,
        position,
        &biome_sections,
        maximum_bytes,
        threshold,
        limits,
    )
}

/// Stage a single resident chunk from an active region or streaming editor as a
/// pre-compressed `0x2e` wire frame (`[PacketLength][DataLength][body]`), caching
/// the resulting `Arc<[u8]>` by `(position, editor.revision(), threshold)` so
/// concurrent player broadcasts share one zlib pass per chunk revision.
pub fn stage_single_editor_chunk_compressed_cached(
    editor: &ChunkEditor,
    position: ChunkPos,
    profile: &CandidateCoreProfile,
    maximum_bytes: usize,
    threshold: usize,
    limits: FrameLimits,
) -> Result<Arc<[u8]>, NormalRegionError> {
    if !editor.is_disposable_region() || !editor.contains_chunk(position) {
        return Err(NormalRegionError::UnavailableResident(position));
    }
    let output_limit = maximum_bytes.min(MAXIMUM_CHUNK_BYTES);
    let context_key = plains_compressed_context_key(profile)?;
    if let Some(cached) = editor.cached_compressed_frame_for_context(
        position,
        threshold,
        context_key,
        output_limit,
        limits,
    ) {
        return Ok(cached);
    }
    let renderer = cached_region_renderer()?;
    let plains = ["minecraft:plains"; REGION_CHUNK_BIOMES];
    renderer.render_and_cache_compressed_frame(
        editor,
        position,
        &plains,
        profile,
        editor.entry_ceiling(),
        output_limit,
        context_key,
        threshold,
        limits,
    )
}

/// Stage multiple resident chunks as pre-compressed `0x2e` wire frames (`Arc<[u8]>`)
/// in parallel on cache misses while serving cache hits lock-free via `Arc::clone`.
pub fn stage_editor_chunks_compressed_cached_parallel(
    editor: &ChunkEditor,
    positions: &[ChunkPos],
    profile: &CandidateCoreProfile,
    maximum_chunk_bytes: usize,
    threshold: usize,
    limits: FrameLimits,
) -> Result<Vec<Arc<[u8]>>, NormalRegionError> {
    if !editor.is_disposable_region() {
        return Err(NormalRegionError::UnavailableResident(editor.position()));
    }
    let output_limit = maximum_chunk_bytes.min(MAXIMUM_CHUNK_BYTES);
    let context_key = plains_compressed_context_key(profile)?;
    let mut staged: Vec<Option<Arc<[u8]>>> = Vec::new();
    staged
        .try_reserve_exact(positions.len())
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    let mut misses: Vec<usize> = Vec::new();
    for (idx, &position) in positions.iter().enumerate() {
        if !editor.contains_chunk(position) {
            return Err(NormalRegionError::UnavailableResident(position));
        }
        if let Some(cached) = editor.cached_compressed_frame_for_context(
            position,
            threshold,
            context_key,
            output_limit,
            limits,
        ) {
            staged.push(Some(cached));
        } else {
            staged.push(None);
            misses.push(idx);
        }
    }
    if !misses.is_empty() {
        let renderer = cached_region_renderer()?;
        let maximum_entries = editor.entry_ceiling();
        let plains = ["minecraft:plains"; REGION_CHUNK_BIOMES];
        let encoded_misses = map_items_parallel(&misses, 8, |idx| {
            renderer.render_and_cache_compressed_frame(
                editor,
                positions[idx],
                &plains,
                profile,
                maximum_entries,
                output_limit,
                context_key,
                threshold,
                limits,
            )
        })?;
        for (idx, frame) in misses.into_iter().zip(encoded_misses) {
            staged[idx] = Some(frame);
        }
    }
    let mut result = Vec::new();
    result
        .try_reserve_exact(staged.len())
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    for slot in staged {
        result.push(slot.ok_or(NormalRegionError::AllocationCapacity)?);
    }
    Ok(result)
}

/// Stage multiple resident chunks in parallel while preserving exact `positions` order.
pub fn stage_editor_chunks_parallel(
    editor: &ChunkEditor,
    positions: &[ChunkPos],
    profile: &CandidateCoreProfile,
    maximum_chunk_bytes: usize,
) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
    if !editor.is_disposable_region() {
        return Err(NormalRegionError::UnavailableResident(editor.position()));
    }
    for &position in positions {
        if !editor.contains_chunk(position) {
            return Err(NormalRegionError::UnavailableResident(position));
        }
    }
    let renderer = cached_region_renderer()?;
    let maximum_entries = editor.entry_ceiling();
    let revision = editor.revision();
    let output_limit = maximum_chunk_bytes.min(MAXIMUM_CHUNK_BYTES);
    let plains = ["minecraft:plains"; REGION_CHUNK_BIOMES];
    map_items_parallel(positions, 8, |position| {
        let payload = renderer.render_editor(
            editor,
            position,
            &plains,
            profile,
            maximum_entries,
            output_limit,
        )?;
        Ok(StagedRegionChunk {
            position,
            revision,
            payload: payload.to_vec(),
        })
    })
}

/// Stage from the same editor that will own private player actions.
pub fn stage_disposable_editor_chunk_batch(
    editor: &ChunkEditor,
    profile: &CandidateCoreProfile,
    maximum_bytes: usize,
) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
    if !editor.is_disposable_region() {
        return Err(NormalRegionError::UnavailableResident(editor.position()));
    }
    if maximum_bytes > REGION_CHUNKS * MAXIMUM_CHUNK_BYTES {
        return Err(NormalRegionError::OutputBudget);
    }
    let batch_positions = positions(editor.position())?;
    let result = stage_editor_chunks_parallel(
        editor,
        &batch_positions,
        profile,
        maximum_bytes.min(MAXIMUM_CHUNK_BYTES),
    )?;
    let total_bytes: usize = result.iter().map(|chunk| chunk.payload.len()).sum();
    if total_bytes > maximum_bytes {
        return Err(NormalRegionError::OutputBudget);
    }
    Ok(result)
}

struct RegionChunkRenderer {
    map: StateRegistryMap,
    catalogue: FiniteBlockCatalogue,
}

fn cached_region_renderer() -> Result<&'static RegionChunkRenderer, NormalRegionError> {
    static RENDERER: OnceLock<RegionChunkRenderer> = OnceLock::new();
    if let Some(renderer) = RENDERER.get() {
        return Ok(renderer);
    }
    let renderer = RegionChunkRenderer::new()?;
    let _ = RENDERER.set(renderer);
    RENDERER.get().ok_or(NormalRegionError::AllocationCapacity)
}

impl RegionChunkRenderer {
    fn new() -> Result<Self, NormalRegionError> {
        let [stone, grass, dirt, bedrock, log, leaves, planks, table] = PROTECTED_TERRAIN;
        let states = [
            (AIR, 0),
            (SURFACE, 14),
            stone,
            grass,
            dirt,
            bedrock,
            log,
            leaves,
            planks,
            table,
            (SHORT_GRASS, SHORT_GRASS_WIRE_ID),
            (WATER, WATER_WIRE_ID),
            (SAND, SAND_WIRE_ID),
            (GRAVEL, GRAVEL_WIRE_ID),
            (DEEPSLATE, DEEPSLATE_WIRE_ID),
            (COAL_ORE, COAL_ORE_WIRE_ID),
            (IRON_ORE, IRON_ORE_WIRE_ID),
            (COPPER_ORE, COPPER_ORE_WIRE_ID),
            (BIRCH_LOG, BIRCH_LOG_WIRE_ID),
            (BIRCH_LEAVES, BIRCH_LEAVES_WIRE_ID),
            (SPRUCE_LOG, SPRUCE_LOG_WIRE_ID),
            (SPRUCE_LEAVES, SPRUCE_LEAVES_WIRE_ID),
            (DANDELION, DANDELION_WIRE_ID),
            (POPPY, POPPY_WIRE_ID),
            (TORCH, TORCH_WIRE_ID),
            (WALL_TORCH_NORTH, WALL_TORCH_NORTH_WIRE_ID),
            (WALL_TORCH_SOUTH, WALL_TORCH_SOUTH_WIRE_ID),
            (WALL_TORCH_WEST, WALL_TORCH_WEST_WIRE_ID),
            (WALL_TORCH_EAST, WALL_TORCH_EAST_WIRE_ID),
            (FURNACE, FURNACE_WIRE_ID),
            (FURNACE_LIT, FURNACE_LIT_WIRE_ID),
            (CHEST, CHEST_WIRE_ID),
            (LAVA, LAVA_WIRE_ID),
            (RED_SAND, RED_SAND_WIRE_ID),
            (SANDSTONE, SANDSTONE_WIRE_ID),
            (CLAY, CLAY_WIRE_ID),
            (MUD, MUD_WIRE_ID),
            (ROOTED_DIRT, ROOTED_DIRT_WIRE_ID),
            (COARSE_DIRT, COARSE_DIRT_WIRE_ID),
            (PODZOL, PODZOL_WIRE_ID),
            (GRANITE, GRANITE_WIRE_ID),
            (DIORITE, DIORITE_WIRE_ID),
            (ANDESITE, ANDESITE_WIRE_ID),
            (CALCITE, CALCITE_WIRE_ID),
            (OBSIDIAN, OBSIDIAN_WIRE_ID),
            (SNOW_LAYER, SNOW_LAYER_WIRE_ID),
            (SNOW_BLOCK, SNOW_BLOCK_WIRE_ID),
            (POWDER_SNOW, POWDER_SNOW_WIRE_ID),
            (ICE, ICE_WIRE_ID),
            (SCULK, SCULK_WIRE_ID),
            (GOLD_ORE, GOLD_ORE_WIRE_ID),
            (DEEPSLATE_GOLD_ORE, DEEPSLATE_GOLD_ORE_WIRE_ID),
            (DEEPSLATE_IRON_ORE, DEEPSLATE_IRON_ORE_WIRE_ID),
            (DEEPSLATE_COAL_ORE, DEEPSLATE_COAL_ORE_WIRE_ID),
            (LAPIS_ORE, LAPIS_ORE_WIRE_ID),
            (DEEPSLATE_LAPIS_ORE, DEEPSLATE_LAPIS_ORE_WIRE_ID),
            (DIAMOND_ORE, DIAMOND_ORE_WIRE_ID),
            (DEEPSLATE_DIAMOND_ORE, DEEPSLATE_DIAMOND_ORE_WIRE_ID),
            (REDSTONE_ORE, REDSTONE_ORE_WIRE_ID),
            (DEEPSLATE_REDSTONE_ORE, DEEPSLATE_REDSTONE_ORE_WIRE_ID),
            (EMERALD_ORE, EMERALD_ORE_WIRE_ID),
            (DEEPSLATE_EMERALD_ORE, DEEPSLATE_EMERALD_ORE_WIRE_ID),
            (DEEPSLATE_COPPER_ORE, DEEPSLATE_COPPER_ORE_WIRE_ID),
            (TUFF, TUFF_WIRE_ID),
            (SULFUR, SULFUR_WIRE_ID),
            (CINNABAR, CINNABAR_WIRE_ID),
            (SCULK_CATALYST, SCULK_CATALYST_WIRE_ID),
            (DRIPSTONE_BLOCK, DRIPSTONE_BLOCK_WIRE_ID),
            (POINTED_DRIPSTONE_UP, POINTED_DRIPSTONE_UP_WIRE_ID),
            (POINTED_DRIPSTONE_DOWN, POINTED_DRIPSTONE_DOWN_WIRE_ID),
            (SULFUR_SPIKE_UP, SULFUR_SPIKE_UP_WIRE_ID),
            (CAVE_VINES_LIT, CAVE_VINES_LIT_WIRE_ID),
            (CAVE_VINES_PLANT_LIT, CAVE_VINES_PLANT_LIT_WIRE_ID),
            (MOSS_CARPET, MOSS_CARPET_WIRE_ID),
            (MOSS_BLOCK, MOSS_BLOCK_WIRE_ID),
            (JUNGLE_LOG, JUNGLE_LOG_WIRE_ID),
            (ACACIA_LOG, ACACIA_LOG_WIRE_ID),
            (CHERRY_LOG, CHERRY_LOG_WIRE_ID),
            (DARK_OAK_LOG, DARK_OAK_LOG_WIRE_ID),
            (PALE_OAK_LOG, PALE_OAK_LOG_WIRE_ID),
            (MANGROVE_LOG, MANGROVE_LOG_WIRE_ID),
            (MANGROVE_ROOTS, MANGROVE_ROOTS_WIRE_ID),
            (JUNGLE_LEAVES, JUNGLE_LEAVES_WIRE_ID),
            (ACACIA_LEAVES, ACACIA_LEAVES_WIRE_ID),
            (CHERRY_LEAVES, CHERRY_LEAVES_WIRE_ID),
            (DARK_OAK_LEAVES, DARK_OAK_LEAVES_WIRE_ID),
            (PALE_OAK_LEAVES, PALE_OAK_LEAVES_WIRE_ID),
            (MANGROVE_LEAVES, MANGROVE_LEAVES_WIRE_ID),
            (AZALEA_LEAVES, AZALEA_LEAVES_WIRE_ID),
            (FLOWERING_AZALEA_LEAVES, FLOWERING_AZALEA_LEAVES_WIRE_ID),
            (BAMBOO, BAMBOO_WIRE_ID),
            (BROWN_MUSHROOM_BLOCK, BROWN_MUSHROOM_BLOCK_WIRE_ID),
            (RED_MUSHROOM_BLOCK, RED_MUSHROOM_BLOCK_WIRE_ID),
            (MUSHROOM_STEM, MUSHROOM_STEM_WIRE_ID),
            (FERN, FERN_WIRE_ID),
            (DEAD_BUSH, DEAD_BUSH_WIRE_ID),
            (SEAGRASS, SEAGRASS_WIRE_ID),
            (TALL_GRASS_UPPER, TALL_GRASS_UPPER_WIRE_ID),
            (TALL_GRASS_LOWER, TALL_GRASS_LOWER_WIRE_ID),
            (CACTUS, CACTUS_WIRE_ID),
            (SUGAR_CANE, SUGAR_CANE_WIRE_ID),
            (LILY_PAD, LILY_PAD_WIRE_ID),
            (VINE_EAST, VINE_EAST_WIRE_ID),
            (VINE_NORTH, VINE_NORTH_WIRE_ID),
            (VINE_SOUTH, VINE_SOUTH_WIRE_ID),
            (VINE_WEST, VINE_WEST_WIRE_ID),
            (BLUE_ORCHID, BLUE_ORCHID_WIRE_ID),
            (ALLIUM, ALLIUM_WIRE_ID),
            (AZURE_BLUET, AZURE_BLUET_WIRE_ID),
            (RED_TULIP, RED_TULIP_WIRE_ID),
            (OXEYE_DAISY, OXEYE_DAISY_WIRE_ID),
            (CORNFLOWER, CORNFLOWER_WIRE_ID),
            (BROWN_MUSHROOM, BROWN_MUSHROOM_WIRE_ID),
            (RED_MUSHROOM, RED_MUSHROOM_WIRE_ID),
            (PINK_PETALS, PINK_PETALS_WIRE_ID),
            (SUNFLOWER_UPPER, SUNFLOWER_UPPER_WIRE_ID),
            (SUNFLOWER_LOWER, SUNFLOWER_LOWER_WIRE_ID),
            (KELP, KELP_WIRE_ID),
            (KELP_PLANT, KELP_PLANT_WIRE_ID),
            (MOSSY_COBBLESTONE, MOSSY_COBBLESTONE_WIRE_ID),
            (STONE_BRICKS, STONE_BRICKS_WIRE_ID),
            (MOSSY_STONE_BRICKS, MOSSY_STONE_BRICKS_WIRE_ID),
            (CRACKED_STONE_BRICKS, CRACKED_STONE_BRICKS_WIRE_ID),
            (CHISELED_STONE_BRICKS, CHISELED_STONE_BRICKS_WIRE_ID),
            (CUT_SANDSTONE, CUT_SANDSTONE_WIRE_ID),
            (CHISELED_SANDSTONE, CHISELED_SANDSTONE_WIRE_ID),
            (ORANGE_TERRACOTTA, ORANGE_TERRACOTTA_WIRE_ID),
            (BLUE_TERRACOTTA, BLUE_TERRACOTTA_WIRE_ID),
            (SPRUCE_PLANKS, SPRUCE_PLANKS_WIRE_ID),
            (ACACIA_PLANKS, ACACIA_PLANKS_WIRE_ID),
            (DARK_OAK_PLANKS, DARK_OAK_PLANKS_WIRE_ID),
            (GLASS, GLASS_WIRE_ID),
            (OAK_FENCE, OAK_FENCE_WIRE_ID),
            (IRON_BARS, IRON_BARS_WIRE_ID),
            (HAY_BLOCK, HAY_BLOCK_WIRE_ID),
            (NETHERRACK, NETHERRACK_WIRE_ID),
            (MAGMA_BLOCK, MAGMA_BLOCK_WIRE_ID),
            (CRYING_OBSIDIAN, CRYING_OBSIDIAN_WIRE_ID),
            (GOLD_BLOCK, GOLD_BLOCK_WIRE_ID),
            (SPAWNER, SPAWNER_WIRE_ID),
            (COBWEB, COBWEB_WIRE_ID),
            (RAIL, RAIL_WIRE_ID),
            (CAULDRON, CAULDRON_WIRE_ID),
            (CARVED_PUMPKIN, CARVED_PUMPKIN_WIRE_ID),
            (BOOKSHELF, BOOKSHELF_WIRE_ID),
            (TNT, TNT_WIRE_ID),
        ]
        .map(|(state, external_id)| StateMapping { state, external_id });
        let map = StateRegistryMap::new(
            &states,
            MapLimits {
                maximum_entries: states.len(),
            },
        )
        .map_err(NormalRegionError::Mapping)?;
        let catalogue = FiniteBlockCatalogue::new(0, &states.map(|entry| entry.external_id))
            .map_err(NormalRegionError::Catalogue)?
            .with_fluid_id(WATER_WIRE_ID)
            .map_err(NormalRegionError::Catalogue)?
            .with_secondary_fluid_id(LAVA_WIRE_ID)
            .map_err(NormalRegionError::Catalogue)?
            .with_extra_fluid_id(SEAGRASS_WIRE_ID)
            .map_err(NormalRegionError::Catalogue)?
            .with_extra_fluid_id(KELP_WIRE_ID)
            .map_err(NormalRegionError::Catalogue)?
            .with_extra_fluid_id(KELP_PLANT_WIRE_ID)
            .map_err(NormalRegionError::Catalogue)?;
        Ok(Self { map, catalogue })
    }

    #[expect(clippy::too_many_arguments)]
    fn render(
        &self,
        position: ChunkPos,
        revision: u64,
        snapshot: &ChunkSnapshot,
        names: &[&str],
        profile: &CandidateCoreProfile,
        maximum_entries: usize,
        maximum_output_bytes: usize,
    ) -> Result<StagedRegionChunk, NormalRegionError> {
        let biome_sections = if !names.is_empty() && names.iter().all(|&name| name == names[0]) {
            let wire_id = profile
                .id("minecraft:worldgen/biome", names[0])
                .map_err(NormalRegionError::Profile)?
                .wire_id();
            [[wire_id; 64]; 24]
        } else {
            let mut sections = [[0; 64]; 24];
            for (id, name) in sections.iter_mut().flatten().zip(names) {
                *id = profile
                    .id("minecraft:worldgen/biome", name)
                    .map_err(NormalRegionError::Profile)?
                    .wire_id();
            }
            sections
        };
        let payload = render_mapped_snapshot_chunk(
            snapshot,
            &self.map,
            &self.catalogue,
            &biome_sections,
            MappedChunkLimits {
                maximum_entries,
                maximum_output_bytes,
                ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
                leaves_id: Some(OAK_LEAVES_WIRE_ID),
                block_entity_types: REGION_BLOCK_ENTITY_TYPES,
            },
            &mut ProjectionCredits {
                cells: CHUNK_CELLS,
                comparisons: CHUNK_CELLS * self.map.len(),
            },
        )
        .map_err(NormalRegionError::Chunk)?;
        Ok(StagedRegionChunk {
            position,
            revision,
            payload,
        })
    }

    #[expect(clippy::too_many_arguments)]
    fn render_and_cache_compressed_frame(
        &self,
        editor: &ChunkEditor,
        position: ChunkPos,
        plains: &[&str; REGION_CHUNK_BIOMES],
        profile: &CandidateCoreProfile,
        maximum_entries: usize,
        output_limit: usize,
        context_key: u128,
        threshold: usize,
        limits: FrameLimits,
    ) -> Result<Arc<[u8]>, NormalRegionError> {
        let payload = self.render_editor(
            editor,
            position,
            plains,
            profile,
            maximum_entries,
            output_limit,
        )?;
        let framed = encode_compressed(CHUNK_WITH_LIGHT_PACKET_ID, &payload, threshold, limits)
            .map_err(NormalRegionError::Wire)?;
        let arc_frame: Arc<[u8]> = Arc::from(framed);
        editor.cache_compressed_frame_for_context(
            position,
            threshold,
            context_key,
            payload.len(),
            limits,
            Arc::clone(&arc_frame),
        );
        Ok(arc_frame)
    }

    fn render_editor(
        &self,
        editor: &ChunkEditor,
        position: ChunkPos,
        names: &[&str],
        profile: &CandidateCoreProfile,
        maximum_entries: usize,
        maximum_output_bytes: usize,
    ) -> Result<Arc<[u8]>, NormalRegionError> {
        let biome_sections = if !names.is_empty() && names.iter().all(|&name| name == names[0]) {
            let wire_id = profile
                .id("minecraft:worldgen/biome", names[0])
                .map_err(NormalRegionError::Profile)?
                .wire_id();
            [[wire_id; 64]; 24]
        } else {
            let mut sections = [[0; 64]; 24];
            for (id, name) in sections.iter_mut().flatten().zip(names) {
                *id = profile
                    .id("minecraft:worldgen/biome", name)
                    .map_err(NormalRegionError::Profile)?
                    .wire_id();
            }
            sections
        };
        render_mapped_editor_chunk(
            editor,
            position,
            &self.map,
            &self.catalogue,
            &biome_sections,
            MappedChunkLimits {
                maximum_entries,
                maximum_output_bytes,
                ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
                leaves_id: Some(OAK_LEAVES_WIRE_ID),
                block_entity_types: REGION_BLOCK_ENTITY_TYPES,
            },
            &mut ProjectionCredits {
                cells: CHUNK_CELLS,
                comparisons: CHUNK_CELLS * self.map.len(),
            },
        )
        .map_err(NormalRegionError::Chunk)
    }
}

fn encode_captured_chunks_parallel(
    renderer: &RegionChunkRenderer,
    captured: &[(ChunkPos, u64, ChunkSnapshot, &[&str])],
    profile: &CandidateCoreProfile,
    maximum_entries: usize,
    maximum_output_bytes: usize,
) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(captured.len())
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    if captured.len() < 2 {
        for (position, revision, snapshot, names) in captured {
            result.push(renderer.render(
                *position,
                *revision,
                snapshot,
                names,
                profile,
                maximum_entries,
                maximum_output_bytes,
            )?);
        }
        return Ok(result);
    }
    let slots: Vec<Mutex<Option<Result<StagedRegionChunk, NormalRegionError>>>> =
        (0..captured.len()).map(|_| Mutex::new(None)).collect();
    let next_idx = AtomicUsize::new(0);
    let worker_count = parallel_workers(captured.len(), 8);
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= captured.len() {
                        break;
                    }
                    let (position, revision, ref snapshot, names) = captured[idx];
                    let res = renderer.render(
                        position,
                        revision,
                        snapshot,
                        names,
                        profile,
                        maximum_entries,
                        maximum_output_bytes,
                    );
                    *slots[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
                }
            });
        }
    });
    for slot in &slots {
        let chunk = slot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .ok_or(NormalRegionError::AllocationCapacity)??;
        result.push(chunk);
    }
    Ok(result)
}

fn stage_region_chunk_batch<'a>(
    center: ChunkPos,
    profile: &CandidateCoreProfile,
    maximum_entries: usize,
    maximum_bytes: usize,
    biomes: impl Fn(ChunkPos) -> Option<&'a [&'a str; REGION_CHUNK_BIOMES]>,
    capture: impl Fn(ChunkPos) -> Result<(ChunkSnapshot, u64), NormalRegionError>,
) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
    if maximum_bytes > REGION_CHUNKS * MAXIMUM_CHUNK_BYTES {
        return Err(NormalRegionError::OutputBudget);
    }
    let renderer = cached_region_renderer()?;
    let mut captured = Vec::new();
    captured
        .try_reserve_exact(REGION_CHUNKS)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    for position in positions(center)? {
        let (snapshot, revision) = capture(position)?;
        let names = biomes(position).ok_or(NormalRegionError::MissingBiomes(position))?;
        captured.push((position, revision, snapshot, &names[..]));
    }
    let result = encode_captured_chunks_parallel(
        renderer,
        &captured,
        profile,
        maximum_entries,
        maximum_bytes.min(MAXIMUM_CHUNK_BYTES),
    )?;
    let total_bytes: usize = result.iter().map(|chunk| chunk.payload.len()).sum();
    if total_bytes > maximum_bytes {
        return Err(NormalRegionError::OutputBudget);
    }
    Ok(result)
}

fn valid_command(command: &BlockCommand) -> bool {
    (-64..320).contains(&command.position.y)
        && matches!(command.expected, AIR | STONE | SURFACE)
        && matches!(command.replacement, AIR | STONE | SURFACE)
}

fn occupancy(
    position: BlockPos,
    block: impl FnOnce(BlockPos) -> Option<BlockState>,
) -> Option<bool> {
    if !(-64..320).contains(&position.y) {
        return None;
    }
    match block(position)? {
        AIR => Some(false),
        STONE | SURFACE => Some(true),
        _ => None,
    }
}

fn positions(center: ChunkPos) -> Result<[ChunkPos; REGION_CHUNKS], NormalRegionError> {
    let mut positions = [center; REGION_CHUNKS];
    let mut index = 1;
    for dz in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            let x = center
                .x
                .checked_add(dx)
                .ok_or(NormalRegionError::CoordinateOverflow)?;
            let z = center
                .z
                .checked_add(dz)
                .ok_or(NormalRegionError::CoordinateOverflow)?;
            positions[index] = ChunkPos { x, z };
            index += 1;
        }
    }
    for coord in positions {
        for axis in [coord.x, coord.z] {
            axis.checked_mul(16)
                .and_then(|origin| origin.checked_add(19))
                .ok_or(NormalRegionError::CoordinateOverflow)?;
        }
    }
    Ok(positions)
}

fn prefetch_priority_key(
    center: ChunkPos,
    heading: (i64, i64),
    pos: ChunkPos,
) -> (i64, i64, i32, i32) {
    let dx = i64::from(pos.x) - i64::from(center.x);
    let dz = i64::from(pos.z) - i64::from(center.z);
    let dot = dx * heading.0 + dz * heading.1;
    let dist = dx * dx + dz * dz;
    (-dot, dist, pos.x, pos.z)
}

fn ordered_ring_positions(
    center: ChunkPos,
    heading: (i64, i64),
    ring_radius: i32,
) -> Vec<ChunkPos> {
    let mut ring = Vec::new();
    for dz in -ring_radius..=ring_radius {
        let Some(z) = center.z.checked_add(dz) else {
            continue;
        };
        if z.checked_mul(16).and_then(|o| o.checked_add(19)).is_none() {
            continue;
        }
        for dx in -ring_radius..=ring_radius {
            if dx.abs().max(dz.abs()) != ring_radius {
                continue;
            }
            let Some(x) = center.x.checked_add(dx) else {
                continue;
            };
            if x.checked_mul(16).and_then(|o| o.checked_add(19)).is_none() {
                continue;
            }
            if (-1..=1).contains(&x) && (-1..=1).contains(&z) {
                continue;
            }
            ring.push(ChunkPos { x, z });
        }
    }
    ring.sort_unstable_by_key(|&pos| prefetch_priority_key(center, heading, pos));
    ring
}

#[cfg(test)]
mod streaming_parallel_tests {
    use super::*;

    #[test]
    fn direct_full_overworld_matches_preview_then_switch() -> Result<(), NormalRegionError> {
        let mut previous = OverworldStreamer::new(42)?;
        assert!(previous.origin_region.is_some());
        previous.enable_full_overworld_worldgen();
        let mut direct = OverworldStreamer::new_full_overworld(42)?;
        assert!(previous.origin_region.is_none() && direct.origin_region.is_none());
        assert!(direct.is_full_overworld_worldgen_enabled());
        for pos in [ChunkPos { x: 0, z: 0 }, ChunkPos { x: -7, z: 12 }] {
            assert_eq!(
                direct.generate_base_chunk(pos)?,
                previous.generate_base_chunk(pos)?
            );
        }
        Ok(())
    }

    #[test]
    fn parallel_generate_window_and_stage_match_sequential_and_prefetch_recovers_cleanly()
    -> Result<(), NormalRegionError> {
        let mut streamer = OverworldStreamer::new(7)?;
        let window_center = ChunkPos { x: 2, z: 1 };
        let window = streamer.generate_window(window_center, 2)?;
        assert_eq!(window.len(), 25);
        for snapshot in &window {
            assert_eq!(snapshot, &streamer.generate_base_chunk(snapshot.position)?);
        }

        let editor = ChunkEditor::new_streaming_overworld(window_center, 2, window)
            .map_err(NormalRegionError::Editor)?;
        let profile = CandidateCoreProfile::new().map_err(NormalRegionError::Profile)?;
        let targets = [
            ChunkPos { x: 2, z: 1 },
            ChunkPos { x: 3, z: 1 },
            ChunkPos { x: 4, z: 1 },
            ChunkPos { x: 4, z: 2 },
        ];
        let parallel_staged =
            stage_editor_chunks_parallel(&editor, &targets, &profile, MAXIMUM_CHUNK_BYTES)?;
        assert_eq!(parallel_staged.len(), targets.len());
        for (staged, &pos) in parallel_staged.iter().zip(&targets) {
            let single = stage_single_editor_chunk(&editor, pos, &profile, MAXIMUM_CHUNK_BYTES)?;
            assert_eq!(staged.position, single.position);
            assert_eq!(staged.revision, single.revision);
            assert_eq!(staged.payload, single.payload);
        }

        streamer.enable_background_prefetch();
        streamer.prefetch_ring(window_center, 3);
        let batch_positions = [
            ChunkPos { x: 5, z: 1 },
            ChunkPos { x: 0, z: 0 },
            ChunkPos { x: 5, z: 2 },
        ];
        let prefetched = streamer.take_or_generate_batch(&batch_positions)?;
        assert_eq!(prefetched.len(), batch_positions.len());
        for (snap, &pos) in prefetched.iter().zip(&batch_positions) {
            assert_eq!(snap.position, pos);
            assert_eq!(snap, &streamer.generate_base_chunk(pos)?);
        }
        Ok(())
    }

    #[test]
    fn prefetch_ring_orders_leading_heading_chunks_ahead_of_trailing_chunks() {
        let center = ChunkPos { x: 2, z: 0 };
        let east_ring = ordered_ring_positions(center, (1, 0), 9);
        assert_eq!(east_ring.first().copied(), Some(ChunkPos { x: 11, z: 0 }));
        let leading_pos = east_ring
            .iter()
            .position(|&p| p == ChunkPos { x: 11, z: 0 })
            .unwrap_or(usize::MAX);
        let trailing_pos = east_ring
            .iter()
            .position(|&p| p == ChunkPos { x: -7, z: 0 })
            .unwrap_or(0);
        assert!(leading_pos < trailing_pos);
    }

    #[test]
    fn compressed_chunk_cache_matches_encode_compressed_and_invalidates_on_edit_and_unload()
    -> Result<(), NormalRegionError> {
        use ironleaf_wire::frame::decode_compressed;
        use std::{hint::black_box, time::Instant};

        let mut streamer = OverworldStreamer::new(7)?;
        let window_center = ChunkPos { x: 2, z: 1 };
        let window = streamer.generate_window(window_center, 2)?;
        let mut editor = ChunkEditor::new_streaming_overworld(window_center, 2, window)
            .map_err(NormalRegionError::Editor)?;
        let profile = CandidateCoreProfile::new().map_err(NormalRegionError::Profile)?;
        let limits = FrameLimits {
            maximum_body_bytes: MAXIMUM_CHUNK_BYTES * 2,
            maximum_length_prefix_bytes: 5,
        };
        let threshold = 256_usize;
        let targets = [
            ChunkPos { x: 0, z: 1 },
            ChunkPos { x: 2, z: 1 },
            ChunkPos { x: 3, z: 1 },
            ChunkPos { x: 4, z: 2 },
        ];

        let parallel_frames = stage_editor_chunks_compressed_cached_parallel(
            &editor,
            &targets,
            &profile,
            MAXIMUM_CHUNK_BYTES,
            threshold,
            limits,
        )?;
        assert_eq!(parallel_frames.len(), targets.len());

        for (frame, &pos) in parallel_frames.iter().zip(&targets) {
            let raw =
                stage_single_editor_chunk_cached(&editor, pos, &profile, MAXIMUM_CHUNK_BYTES)?;
            let expected = encode_compressed(CHUNK_WITH_LIGHT_PACKET_ID, &raw, threshold, limits)
                .map_err(NormalRegionError::Wire)?;
            assert_eq!(frame.as_ref(), expected.as_slice());

            let decoded = decode_compressed(frame.as_ref(), threshold, limits)
                .map_err(NormalRegionError::Wire)?
                .ok_or(NormalRegionError::OutputBudget)?;
            assert_eq!(decoded.id, CHUNK_WITH_LIGHT_PACKET_ID);
            assert_eq!(decoded.consumed, frame.len());
            assert_eq!(decoded.payload.as_ref(), raw.as_ref());

            let hit = stage_single_editor_chunk_compressed_cached(
                &editor,
                pos,
                &profile,
                MAXIMUM_CHUNK_BYTES,
                threshold,
                limits,
            )?;
            assert!(Arc::ptr_eq(frame, &hit));
        }

        // Tighter raw budget and tighter FrameLimits must fail closed despite cache warm state.
        assert!(matches!(
            stage_single_editor_chunk_compressed_cached(
                &editor, targets[1], &profile, 64, threshold, limits,
            ),
            Err(NormalRegionError::Chunk(CandidateChunkError::OutputLimit))
        ));
        assert!(matches!(
            stage_single_editor_chunk_compressed_cached(
                &editor,
                targets[1],
                &profile,
                MAXIMUM_CHUNK_BYTES,
                threshold,
                FrameLimits {
                    maximum_body_bytes: 64,
                    maximum_length_prefix_bytes: 5,
                },
            ),
            Err(NormalRegionError::Wire(WireError::LimitExceeded))
        ));

        // 100-player concurrent broadcast simulation shares the same Arc<[u8]> per chunk.
        let broadcast_start = Instant::now();
        let mut total_broadcast_bytes = 0_usize;
        for _ in 0..100 {
            let hit = stage_single_editor_chunk_compressed_cached(
                &editor,
                targets[1],
                &profile,
                MAXIMUM_CHUNK_BYTES,
                threshold,
                limits,
            )?;
            assert!(Arc::ptr_eq(&parallel_frames[1], &hit));
            total_broadcast_bytes += black_box(hit.len());
        }
        let per_player_us = (broadcast_start.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;
        assert_eq!(total_broadcast_bytes, parallel_frames[1].len() * 100);
        #[cfg(not(debug_assertions))]
        assert!(
            per_player_us <= 1.0,
            "expected <= 1.0 us per cached player chunk broadcast in release, got {per_player_us:.4} us"
        );
        eprintln!("cached_100p_chunk_broadcast_us={per_player_us:.4}");

        // Block mutation invalidates cached frames and recomputes byte-exact output.
        let edit_pos = BlockPos {
            x: targets[1].x * 16,
            y: 300,
            z: targets[1].z * 16,
        };
        editor
            .apply(BlockCommand {
                position: edit_pos,
                expected: AIR,
                replacement: STONE,
            })
            .map_err(NormalRegionError::Editor)?;
        let edited_frame = stage_single_editor_chunk_compressed_cached(
            &editor,
            targets[1],
            &profile,
            MAXIMUM_CHUNK_BYTES,
            threshold,
            limits,
        )?;
        assert!(!Arc::ptr_eq(&parallel_frames[1], &edited_frame));
        assert_ne!(edited_frame.as_ref(), parallel_frames[1].as_ref());
        let edited_raw =
            stage_single_editor_chunk_cached(&editor, targets[1], &profile, MAXIMUM_CHUNK_BYTES)?;
        let expected_edited =
            encode_compressed(CHUNK_WITH_LIGHT_PACKET_ID, &edited_raw, threshold, limits)
                .map_err(NormalRegionError::Wire)?;
        assert_eq!(edited_frame.as_ref(), expected_edited.as_slice());

        // Window shift evicts leaving chunks cleanly while retaining resident cached frames.
        let kept = stage_single_editor_chunk_compressed_cached(
            &editor,
            targets[2],
            &profile,
            MAXIMUM_CHUNK_BYTES,
            threshold,
            limits,
        )?;
        let leaving: Vec<ChunkPos> = (-1..=3).map(|z| ChunkPos { x: 0, z }).collect();
        let entering: Vec<ChunkSnapshot> = (-1..=3)
            .map(|z| streamer.generate_base_chunk(ChunkPos { x: 5, z }))
            .collect::<Result<_, _>>()?;
        editor
            .shift_streaming_window(ChunkPos { x: 3, z: 1 }, &leaving, entering)
            .map_err(NormalRegionError::Editor)?;
        assert!(matches!(
            stage_single_editor_chunk_compressed_cached(
                &editor,
                targets[0],
                &profile,
                MAXIMUM_CHUNK_BYTES,
                threshold,
                limits,
            ),
            Err(NormalRegionError::UnavailableResident(pos)) if pos == targets[0]
        ));
        let kept_after = stage_single_editor_chunk_compressed_cached(
            &editor,
            targets[2],
            &profile,
            MAXIMUM_CHUNK_BYTES,
            threshold,
            limits,
        )?;
        assert!(Arc::ptr_eq(&kept, &kept_after));
        Ok(())
    }
}

#[cfg(test)]
mod environment_pack_tests {
    use super::*;
    use ironleaf_java::section_wire::{
        MAXIMUM_BYTES, MAXIMUM_CELLS, MAXIMUM_FINITE_SECTION_BYTES, SectionInput, SectionLimits,
        decode_section_with_catalogue, encode_section_with_catalogue,
    };

    #[test]
    fn environment_pack_off_by_default_and_preserves_spawn_surface_when_enabled()
    -> Result<(), NormalRegionError> {
        let mut legacy = OverworldStreamer::new(0)?;
        let mut env = OverworldStreamer::new(0)?;
        env.enable_environment_pack(1);

        for dz in -1..=1 {
            for dx in -1..=1 {
                let pos = ChunkPos { x: dx, z: dz };
                let base = legacy.generate_base_chunk(pos)?;
                let enriched = env.generate_base_chunk(pos)?;
                assert_eq!(base.entries.len(), enriched.entries.len());
                for ((bpos, bstate), (epos, estate)) in base.entries.iter().zip(&enriched.entries) {
                    assert_eq!(bpos, epos);
                    if bpos.y >= 0 || *bstate != STONE {
                        assert_eq!(estate, bstate);
                    } else {
                        assert!(matches!(
                            *estate,
                            DEEPSLATE | COAL_ORE | IRON_ORE | COPPER_ORE
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn environment_pack_generates_water_beaches_ores_trees_flowers_and_wire_fluid_counts()
    -> Result<(), NormalRegionError> {
        let mut env = OverworldStreamer::new(7)?;
        env.enable_environment_pack(1);
        let window = env.generate_window(ChunkPos { x: 0, z: 0 }, 6)?;
        let mut found_water = false;
        let mut found_sand = false;
        let mut found_gravel = false;
        let mut found_deepslate = false;
        let mut found_coal = false;
        let mut found_iron = false;
        let mut found_copper = false;
        let mut found_oak = false;
        let mut found_birch = false;
        let mut found_spruce = false;
        let mut found_dandelion = false;
        let mut found_poppy = false;
        let mut water_section_blocks: Option<[i32; 4096]> = None;

        let renderer = RegionChunkRenderer::new()?;
        assert_eq!(renderer.catalogue.fluid_id(), Some(WATER_WIRE_ID));

        for snap in &window {
            let in_spawn = chunk_in_spawn_radius(snap.position, 1);
            for &(cell, state) in &snap.entries {
                assert!(is_valid_region_block_state(state));
                assert!(region_terrain_state_id(state).is_some());
                if state != WATER {
                    assert!(region_block_mining_spec(state).is_some() || state == BEDROCK);
                } else {
                    assert!(region_block_mining_spec(state).is_none());
                    assert!(is_region_replaceable(state));
                }
                if in_spawn {
                    continue;
                }
                if state == WATER {
                    found_water = true;
                    if water_section_blocks.is_none() && (48..64).contains(&cell.y) {
                        let mut blocks = [0_i32; 4096];
                        for &(entry_pos, entry_state) in &snap.entries {
                            if (48..64).contains(&entry_pos.y) {
                                let ly = (entry_pos.y - 48) as usize;
                                let idx = ly * 256
                                    + usize::from(entry_pos.z) * 16
                                    + usize::from(entry_pos.x);
                                blocks[idx] = region_terrain_state_id(entry_state).unwrap_or(0);
                            }
                        }
                        water_section_blocks = Some(blocks);
                    }
                } else if state == SAND {
                    found_sand = true;
                } else if state == GRAVEL {
                    found_gravel = true;
                } else if state == DEEPSLATE {
                    found_deepslate = true;
                } else if state == COAL_ORE {
                    found_coal = true;
                } else if state == IRON_ORE {
                    found_iron = true;
                } else if state == COPPER_ORE {
                    found_copper = true;
                } else if state == OAK_LOG || state == OAK_LEAVES {
                    found_oak = true;
                } else if state == BIRCH_LOG || state == BIRCH_LEAVES {
                    found_birch = true;
                } else if state == SPRUCE_LOG || state == SPRUCE_LEAVES {
                    found_spruce = true;
                } else if state == DANDELION {
                    found_dandelion = true;
                } else if state == POPPY {
                    found_poppy = true;
                }
            }
        }

        // Also verify all biome-specific vegetation mixes on flat grass chunks across seeds/biomes.
        for biome in [
            OverworldBiome::Plains,
            OverworldBiome::Forest,
            OverworldBiome::Meadow,
            OverworldBiome::RockyPeaks,
        ] {
            for seed in 0..8_i64 {
                let mut flat = ChunkSnapshot {
                    position: ChunkPos { x: 2, z: 2 },
                    default_state: AIR,
                    entries: (0..16_u8)
                        .flat_map(|x| {
                            (0..16_u8).map(move |z| {
                                (ironleaf_world::LocalBlockPos { x, y: 64, z }, GRASS)
                            })
                        })
                        .collect(),
                };
                vegetation::decorate_environment_streaming_chunk(seed, biome, &mut flat)?;
                for &(_, state) in &flat.entries {
                    if state == OAK_LOG || state == OAK_LEAVES {
                        found_oak = true;
                    } else if state == BIRCH_LOG || state == BIRCH_LEAVES {
                        found_birch = true;
                    } else if state == SPRUCE_LOG || state == SPRUCE_LEAVES {
                        found_spruce = true;
                    } else if state == DANDELION {
                        found_dandelion = true;
                    } else if state == POPPY {
                        found_poppy = true;
                    }
                }
            }
        }

        assert!(found_water);
        assert!(found_sand);
        assert!(found_gravel);
        assert!(found_deepslate);
        assert!(found_coal);
        assert!(found_iron);
        assert!(found_copper);
        assert!(found_oak);
        assert!(found_birch);
        assert!(found_spruce);
        assert!(found_dandelion);
        assert!(found_poppy);

        let blocks = water_section_blocks.ok_or(NormalRegionError::OutputBudget)?;
        let limits = SectionLimits {
            maximum_bytes: MAXIMUM_BYTES.min(MAXIMUM_FINITE_SECTION_BYTES),
            maximum_cells: MAXIMUM_CELLS,
            maximum_comparisons: renderer.catalogue.comparison_ceiling(),
        };
        let encoded = encode_section_with_catalogue(
            SectionInput {
                blocks: &blocks,
                biomes: &[0; 64],
            },
            &renderer.catalogue,
            limits,
        )
        .map_err(NormalRegionError::Catalogue)?;
        let decoded = decode_section_with_catalogue(&encoded, &renderer.catalogue, limits)
            .map_err(NormalRegionError::Catalogue)?;
        assert!(decoded.fluid_count > 0);
        Ok(())
    }

    #[test]
    fn survival_extension_blocks_items_tools_lights_and_32_state_palette_roundtrip()
    -> Result<(), NormalRegionError> {
        let renderer = RegionChunkRenderer::new()?;
        assert!(renderer.map.len() >= 32);

        // Verify all 8 new light/container block states encode & emit expected light.
        for (state, wire_id, opacity, emission) in [
            (TORCH, TORCH_WIRE_ID, 0, 14),
            (WALL_TORCH_NORTH, WALL_TORCH_NORTH_WIRE_ID, 0, 14),
            (WALL_TORCH_SOUTH, WALL_TORCH_SOUTH_WIRE_ID, 0, 14),
            (WALL_TORCH_WEST, WALL_TORCH_WEST_WIRE_ID, 0, 14),
            (WALL_TORCH_EAST, WALL_TORCH_EAST_WIRE_ID, 0, 14),
            (FURNACE, FURNACE_WIRE_ID, 15, 0),
            (FURNACE_LIT, FURNACE_LIT_WIRE_ID, 15, 13),
            (CHEST, CHEST_WIRE_ID, 15, 0),
        ] {
            assert!(is_region_breakable(state));
            assert!(is_valid_region_block_state(state));
            assert_eq!(region_terrain_state_id(state), Some(wire_id));
            let props = region_block_light_props(state);
            assert_eq!(props.opacity, opacity);
            assert_eq!(props.emission, emission);
        }

        // Verify wire item IDs, placeables, tools, and melee damages.
        for (item, wire_id) in [
            (COAL_ITEM, 1010),
            (CHARCOAL_ITEM, 1011),
            (RAW_IRON_ITEM, 1017),
            (RAW_COPPER_ITEM, 1019),
            (IRON_INGOT_ITEM, 1018),
            (COPPER_INGOT_ITEM, 1020),
            (TORCH_ITEM, 395),
            (FURNACE_ITEM, 407),
            (CHEST_ITEM, 404),
            (SAND_ITEM, 88),
            (GRAVEL_ITEM, 92),
            (BIRCH_LOG_ITEM, 165),
            (SPRUCE_LOG_ITEM, 164),
            (COBBLED_DEEPSLATE_ITEM, 9),
        ] {
            assert!(is_region_resource_item(item));
            assert_eq!(region_wire_item_id(item), Some(wire_id));
        }

        assert_eq!(region_placeable_block(TORCH_ITEM), Some((TORCH, 4926)));
        assert_eq!(region_placeable_block(FURNACE_ITEM), Some((FURNACE, 6884)));
        assert_eq!(region_placeable_block(CHEST_ITEM), Some((CHEST, 5544)));

        for (tool, wire_id, dur) in [
            (WOODEN_SWORD_ITEM, 1025, 59),
            (STONE_SWORD_ITEM, 1035, 131),
            (IRON_SWORD_ITEM, 1045, 250),
            (IRON_SHOVEL_ITEM, 1046, 250),
            (IRON_PICKAXE_ITEM, 1047, 250),
            (IRON_AXE_ITEM, 1048, 250),
        ] {
            let spec = region_tool_spec(tool).ok_or(NormalRegionError::InvalidEdit)?;
            assert_eq!(spec.wire_id, wire_id);
            assert_eq!(spec.durability, dur);
        }
        assert_eq!(region_melee_attack_damage(None), 1.0);
        assert_eq!(region_melee_attack_damage(Some(WOODEN_SWORD_ITEM)), 4.0);
        assert_eq!(region_melee_attack_damage(Some(STONE_SWORD_ITEM)), 5.0);
        assert_eq!(region_melee_attack_damage(Some(IRON_SWORD_ITEM)), 6.0);

        // Harvest drop rules: wood pickaxe mines coal/deepslate/furnace but not iron/copper ore.
        let origin = BlockPos { x: 0, y: 0, z: 0 };
        assert_eq!(
            region_harvest_drop(COAL_ORE, Some(WOODEN_PICKAXE_ITEM), origin, 0),
            Some(COAL_ITEM)
        );
        assert_eq!(
            region_harvest_drop(DEEPSLATE, Some(WOODEN_PICKAXE_ITEM), origin, 0),
            Some(COBBLED_DEEPSLATE_ITEM)
        );
        assert_eq!(
            region_harvest_drop(IRON_ORE, Some(WOODEN_PICKAXE_ITEM), origin, 0),
            None
        );
        assert_eq!(
            region_harvest_drop(IRON_ORE, Some(STONE_PICKAXE_ITEM), origin, 0),
            Some(RAW_IRON_ITEM)
        );
        assert_eq!(
            region_harvest_drop(COPPER_ORE, Some(IRON_PICKAXE_ITEM), origin, 0),
            Some(RAW_COPPER_ITEM)
        );
        assert_eq!(
            region_harvest_drop(FURNACE_LIT, Some(STONE_PICKAXE_ITEM), origin, 0),
            Some(FURNACE_ITEM)
        );
        assert_eq!(
            region_harvest_drop(CHEST, None, origin, 0),
            Some(CHEST_ITEM)
        );
        assert_eq!(
            region_harvest_drop(WALL_TORCH_EAST, None, origin, 0),
            Some(TORCH_ITEM)
        );

        // 32-state section fits 5-bit palette and round-trips cleanly.
        let all_states = [
            0,
            14,
            1,
            9,
            10,
            88,
            140,
            OAK_LEAVES_WIRE_ID,
            15,
            6866,
            SHORT_GRASS_WIRE_ID,
            WATER_WIRE_ID,
            SAND_WIRE_ID,
            GRAVEL_WIRE_ID,
            DEEPSLATE_WIRE_ID,
            COAL_ORE_WIRE_ID,
            IRON_ORE_WIRE_ID,
            COPPER_ORE_WIRE_ID,
            BIRCH_LOG_WIRE_ID,
            BIRCH_LEAVES_WIRE_ID,
            SPRUCE_LOG_WIRE_ID,
            SPRUCE_LEAVES_WIRE_ID,
            DANDELION_WIRE_ID,
            POPPY_WIRE_ID,
            TORCH_WIRE_ID,
            WALL_TORCH_NORTH_WIRE_ID,
            WALL_TORCH_SOUTH_WIRE_ID,
            WALL_TORCH_WEST_WIRE_ID,
            WALL_TORCH_EAST_WIRE_ID,
            FURNACE_WIRE_ID,
            FURNACE_LIT_WIRE_ID,
            CHEST_WIRE_ID,
        ];
        let mut blocks = [0_i32; 4096];
        blocks[..all_states.len()].copy_from_slice(&all_states);
        let limits = SectionLimits {
            maximum_bytes: MAXIMUM_BYTES.min(MAXIMUM_FINITE_SECTION_BYTES),
            maximum_cells: MAXIMUM_CELLS,
            maximum_comparisons: renderer.catalogue.comparison_ceiling(),
        };
        let encoded = encode_section_with_catalogue(
            SectionInput {
                blocks: &blocks,
                biomes: &[0; 64],
            },
            &renderer.catalogue,
            limits,
        )
        .map_err(NormalRegionError::Catalogue)?;
        assert_eq!(encoded[4], 5);
        let decoded = decode_section_with_catalogue(&encoded, &renderer.catalogue, limits)
            .map_err(NormalRegionError::Catalogue)?;
        assert_eq!(&decoded.blocks[..32], &blocks[..32]);
        Ok(())
    }

    #[test]
    fn mob_foods_wire_ids_furnace_cooking_and_nutrition_match_mc_26_3() {
        for (item, wire_id, nutrition, saturation) in [
            (APPLE_ITEM, 1007, 4, 2.4),
            (RAW_PORKCHOP_ITEM, 1097, 3, 1.8),
            (COOKED_PORKCHOP_ITEM, 1098, 8, 12.8),
            (RAW_BEEF_ITEM, 1260, 3, 1.8),
            (COOKED_BEEF_ITEM, 1261, 8, 12.8),
            (ROTTEN_FLESH_ITEM, 1264, 4, 0.8),
            (RAW_MUTTON_ITEM, 1415, 2, 1.2),
            (COOKED_MUTTON_ITEM, 1416, 6, 9.6),
        ] {
            assert!(is_region_resource_item(item));
            assert_eq!(region_wire_item_id(item), Some(wire_id));
            let Some((food, sat)) = region_food_nutrition(item) else {
                unreachable!()
            };
            assert_eq!(food, nutrition);
            assert!((sat - saturation).abs() < 1e-5);
        }

        let cat = region_furnace_catalog();
        assert_eq!(
            cat.smelt_result(RAW_PORKCHOP_ITEM),
            Some(COOKED_PORKCHOP_ITEM)
        );
        assert_eq!(cat.smelt_result(RAW_BEEF_ITEM), Some(COOKED_BEEF_ITEM));
        assert_eq!(cat.smelt_result(RAW_MUTTON_ITEM), Some(COOKED_MUTTON_ITEM));

        assert_eq!(
            raw_mob_drop_item(RegionMobSpecies::Pig, false),
            RAW_PORKCHOP_ITEM
        );
        assert_eq!(
            raw_mob_drop_item(RegionMobSpecies::Pig, true),
            COOKED_PORKCHOP_ITEM
        );
        assert_eq!(
            raw_mob_drop_item(RegionMobSpecies::Cow, false),
            RAW_BEEF_ITEM
        );
        assert_eq!(
            raw_mob_drop_item(RegionMobSpecies::Cow, true),
            COOKED_BEEF_ITEM
        );
        assert_eq!(
            raw_mob_drop_item(RegionMobSpecies::Sheep, false),
            RAW_MUTTON_ITEM
        );
        assert_eq!(
            raw_mob_drop_item(RegionMobSpecies::Sheep, true),
            COOKED_MUTTON_ITEM
        );
        assert_eq!(
            raw_mob_drop_item(RegionMobSpecies::Zombie, true),
            ROTTEN_FLESH_ITEM
        );
    }

    #[test]
    fn w1_catalogue_supports_all_50_states_lava_fluid_and_biomes() -> Result<(), NormalRegionError>
    {
        let renderer = RegionChunkRenderer::new()?;
        let limits = SectionLimits {
            maximum_bytes: MAXIMUM_BYTES.min(MAXIMUM_FINITE_SECTION_BYTES),
            maximum_cells: MAXIMUM_CELLS,
            maximum_comparisons: renderer.catalogue.comparison_ceiling(),
        };
        let mut blocks = [0_i32; 4096];
        blocks[0] = LAVA_WIRE_ID;
        blocks[1] = RED_SAND_WIRE_ID;
        blocks[2] = SANDSTONE_WIRE_ID;
        blocks[3] = CLAY_WIRE_ID;
        blocks[4] = MUD_WIRE_ID;
        blocks[5] = ROOTED_DIRT_WIRE_ID;
        blocks[6] = COARSE_DIRT_WIRE_ID;
        blocks[7] = PODZOL_WIRE_ID;
        blocks[8] = GRANITE_WIRE_ID;
        blocks[9] = DIORITE_WIRE_ID;
        blocks[10] = ANDESITE_WIRE_ID;
        blocks[11] = CALCITE_WIRE_ID;
        blocks[12] = OBSIDIAN_WIRE_ID;
        blocks[13] = SNOW_LAYER_WIRE_ID;
        blocks[14] = SNOW_BLOCK_WIRE_ID;
        blocks[15] = POWDER_SNOW_WIRE_ID;
        blocks[16] = ICE_WIRE_ID;
        blocks[17] = SCULK_WIRE_ID;
        let mut biomes = [0_i32; 64];
        biomes[0] = 4; // desert
        biomes[1] = 27; // badlands
        biomes[2] = 54; // deep_dark
        let encoded = encode_section_with_catalogue(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes,
            },
            &renderer.catalogue,
            limits,
        )
        .map_err(NormalRegionError::Catalogue)?;
        let decoded = decode_section_with_catalogue(&encoded, &renderer.catalogue, limits)
            .map_err(NormalRegionError::Catalogue)?;
        assert_eq!(&decoded.blocks[..18], &blocks[..18]);
        assert_eq!(decoded.biomes[..3], [4, 27, 54]);
        assert!(!is_region_breakable(LAVA));
        assert!(is_valid_region_block_state(LAVA));
        assert!(is_region_breakable(SCULK));
        assert_eq!(
            region_harvest_drop(CLAY, None, BlockPos { x: 0, y: 60, z: 0 }, 0),
            Some(CLAY_BALL_ITEM)
        );
        assert_eq!(
            region_placeable_block(RED_SAND_ITEM),
            Some((RED_SAND, RED_SAND_WIRE_ID))
        );

        let mut streamer = OverworldStreamer::new(0)?;
        streamer.enable_full_overworld_worldgen();
        let snap = streamer.generate_base_chunk(ChunkPos { x: 0, z: 0 })?;
        let sec = streamer.sample_chunk_wire_biomes(ChunkPos { x: 0, z: 0 })?;
        assert!(!snap.entries.is_empty());
        assert_eq!(sec.len(), 24);
        Ok(())
    }

    #[test]
    fn w2_catalogue_supports_all_75_states_ores_lights_and_drops() -> Result<(), NormalRegionError>
    {
        let renderer = RegionChunkRenderer::new()?;
        assert!(renderer.catalogue.ids().len() >= 75);
        let limits = SectionLimits {
            maximum_bytes: MAXIMUM_BYTES.min(MAXIMUM_FINITE_SECTION_BYTES),
            maximum_cells: MAXIMUM_CELLS,
            maximum_comparisons: renderer.catalogue.comparison_ceiling(),
        };
        let mut blocks = [0_i32; 4096];
        for (idx, &mapping) in renderer.catalogue.ids().iter().take(75).enumerate() {
            blocks[idx] = mapping;
        }
        let encoded = encode_section_with_catalogue(
            SectionInput {
                blocks: &blocks,
                biomes: &[0; 64],
            },
            &renderer.catalogue,
            limits,
        )
        .map_err(NormalRegionError::Catalogue)?;
        assert_eq!(encoded[4], 7);
        let decoded = decode_section_with_catalogue(&encoded, &renderer.catalogue, limits)
            .map_err(NormalRegionError::Catalogue)?;
        assert_eq!(&decoded.blocks[..75], &blocks[..75]);

        let origin = BlockPos { x: 0, y: -20, z: 0 };
        assert_eq!(
            region_harvest_drop(DEEPSLATE_DIAMOND_ORE, Some(STONE_PICKAXE_ITEM), origin, 0),
            None
        );
        assert_eq!(
            region_harvest_drop(DEEPSLATE_DIAMOND_ORE, Some(IRON_PICKAXE_ITEM), origin, 0),
            Some(DIAMOND_ITEM)
        );
        assert_eq!(
            region_harvest_drop(DEEPSLATE_GOLD_ORE, Some(IRON_PICKAXE_ITEM), origin, 0),
            Some(RAW_GOLD_ITEM)
        );
        assert_eq!(
            region_harvest_drop(CAVE_VINES_LIT, None, origin, 0),
            Some(GLOW_BERRIES_ITEM)
        );
        assert_eq!(region_food_nutrition(GLOW_BERRIES_ITEM), Some((2, 0.4)));
        assert_eq!(region_block_light_props(CAVE_VINES_LIT).emission, 14);
        assert_eq!(region_block_light_props(SCULK_CATALYST).emission, 6);
        Ok(())
    }

    #[test]
    fn w3_catalogue_supports_all_119_states_trees_flora_and_waterlogged_fluids()
    -> Result<(), NormalRegionError> {
        let renderer = RegionChunkRenderer::new()?;
        assert!(renderer.catalogue.ids().len() >= 119);
        assert_eq!(TUFF_WIRE_ID, 26809);
        assert_eq!(COPPER_ORE_WIRE_ID, 31147);
        assert_eq!(DEEPSLATE_WIRE_ID, 33774);
        assert_eq!(CAVE_VINES_LIT_WIRE_ID, 33606);
        assert_eq!(region_wire_item_id(OBSIDIAN_ITEM), Some(394));

        let limits = SectionLimits {
            maximum_bytes: MAXIMUM_BYTES.min(MAXIMUM_FINITE_SECTION_BYTES),
            maximum_cells: MAXIMUM_CELLS,
            maximum_comparisons: renderer.catalogue.comparison_ceiling(),
        };
        let mut blocks = [0_i32; 4096];
        for (idx, &mapping) in renderer.catalogue.ids().iter().take(119).enumerate() {
            blocks[idx] = mapping;
        }
        blocks[200..210].fill(SEAGRASS_WIRE_ID);
        blocks[210..220].fill(KELP_WIRE_ID);
        blocks[220..225].fill(KELP_PLANT_WIRE_ID);
        let encoded = encode_section_with_catalogue(
            SectionInput {
                blocks: &blocks,
                biomes: &[0; 64],
            },
            &renderer.catalogue,
            limits,
        )
        .map_err(NormalRegionError::Catalogue)?;
        assert_eq!(encoded[4], 7);
        let decoded = decode_section_with_catalogue(&encoded, &renderer.catalogue, limits)
            .map_err(NormalRegionError::Catalogue)?;
        assert_eq!(&decoded.blocks[..119], &blocks[..119]);
        // WATER + LAVA + 11 seagrass + 11 kelp + 6 kelp_plant = 30 fluid cells.
        assert!(renderer.catalogue.is_fluid(SEAGRASS_WIRE_ID));
        assert!(renderer.catalogue.is_fluid(KELP_WIRE_ID));
        assert!(renderer.catalogue.is_fluid(KELP_PLANT_WIRE_ID));
        assert_eq!(decoded.fluid_count, 30);

        let origin = BlockPos { x: 0, y: 64, z: 0 };
        assert_eq!(
            region_harvest_drop(JUNGLE_LOG, None, origin, 0),
            Some(JUNGLE_LOG_ITEM)
        );
        assert_eq!(
            region_harvest_drop(KELP_PLANT, None, origin, 0),
            Some(KELP_ITEM)
        );
        assert_eq!(
            region_harvest_drop(SUNFLOWER_LOWER, None, origin, 0),
            Some(SUNFLOWER_ITEM)
        );
        assert_eq!(region_harvest_drop(SUNFLOWER_UPPER, None, origin, 0), None);
        assert_eq!(
            region_placeable_block(SUNFLOWER_ITEM),
            Some((SUNFLOWER_LOWER, SUNFLOWER_LOWER_WIRE_ID))
        );
        assert_eq!(region_block_light_props(PINK_PETALS).opacity, 0);
        assert_eq!(region_block_light_props(CHERRY_LEAVES).opacity, 1);
        Ok(())
    }

    #[test]
    fn w4_catalogue_supports_all_146_states_structures_foods_tools_and_block_entities()
    -> Result<(), NormalRegionError> {
        let renderer = RegionChunkRenderer::new()?;
        assert_eq!(renderer.catalogue.ids().len(), 146);
        assert_eq!(STONE_BRICKS_WIRE_ID, 9488);
        assert_eq!(SPAWNER_WIRE_ID, 5444);
        assert_eq!(CRYING_OBSIDIAN_WIRE_ID, 25177);
        assert_eq!(region_wire_item_id(GOLDEN_APPLE_ITEM), Some(1100));
        assert_eq!(region_wire_item_id(BREAD_ITEM), Some(1067));
        assert_eq!(region_food_nutrition(GOLDEN_APPLE_ITEM), Some((4, 9.6)));
        assert_eq!(
            region_tool_spec(GOLDEN_PICKAXE_ITEM).map(|s| (s.tier, s.wire_id, s.durability)),
            Some((ToolTier::Gold, 1042, 32))
        );
        assert_eq!(
            region_placeable_block(CRYING_OBSIDIAN_ITEM),
            Some((CRYING_OBSIDIAN, CRYING_OBSIDIAN_WIRE_ID))
        );
        assert_eq!(region_block_light_props(CRYING_OBSIDIAN).emission, 10);
        assert_eq!(region_block_light_props(MAGMA_BLOCK).emission, 3);
        assert!(is_region_passable(COBWEB));
        assert!(is_region_passable(RAIL));
        assert_eq!(
            region_harvest_drop(COBWEB, None, BlockPos { x: 0, y: 20, z: 0 }, 0),
            Some(STRING_ITEM)
        );
        assert_eq!(
            region_harvest_drop(BOOKSHELF, None, BlockPos { x: 0, y: 64, z: 0 }, 0),
            Some(BOOK_ITEM)
        );
        assert_eq!(
            region_harvest_drop(
                GLASS,
                Some(IRON_PICKAXE_ITEM),
                BlockPos { x: 0, y: 64, z: 0 },
                0
            ),
            None
        );

        let limits = SectionLimits {
            maximum_bytes: MAXIMUM_BYTES.min(MAXIMUM_FINITE_SECTION_BYTES),
            maximum_cells: MAXIMUM_CELLS,
            maximum_comparisons: renderer.catalogue.comparison_ceiling(),
        };
        let mut blocks = [0_i32; 4096];
        for (idx, &mapping) in renderer.catalogue.ids().iter().enumerate() {
            blocks[idx] = mapping;
        }
        let encoded = encode_section_with_catalogue(
            SectionInput {
                blocks: &blocks,
                biomes: &[0; 64],
            },
            &renderer.catalogue,
            limits,
        )
        .map_err(NormalRegionError::Catalogue)?;
        assert_eq!(encoded[4], 8);
        let decoded = decode_section_with_catalogue(&encoded, &renderer.catalogue, limits)
            .map_err(NormalRegionError::Catalogue)?;
        assert_eq!(&decoded.blocks[..146], &blocks[..146]);
        Ok(())
    }
}

#[cfg(test)]
mod legacy_migration_tests {
    use super::*;
    use ironleaf_model::{VanillaBlockState, VanillaItemId, blocks, items};

    #[test]
    fn legacy_to_vanilla_block_resolves_all_146_states_and_collisions() -> Result<(), String> {
        assert_eq!(legacy_to_vanilla_block(AIR), VanillaBlockState(0));
        assert_eq!(legacy_to_vanilla_block(STONE), VanillaBlockState(1));
        assert_eq!(legacy_to_vanilla_block(GRASS), VanillaBlockState(9));
        assert_eq!(legacy_to_vanilla_block(DIRT), VanillaBlockState(10));
        assert_eq!(legacy_to_vanilla_block(SURFACE), VanillaBlockState(14));

        for state in FULL_DEPTH_BREAKABLE_STATES {
            let vanilla = legacy_to_vanilla_block(state);
            assert_eq!(vanilla_to_legacy_block_state(vanilla), Some(state));
            assert!(
                vanilla.is_valid(),
                "invalid vanilla state for {state:?}: {vanilla:?}"
            );
            assert!(
                blocks::state_to_block(vanilla).is_some(),
                "unmapped block for {vanilla:?}"
            );
        }
        for state in [AIR, BEDROCK, WATER, LAVA] {
            let vanilla = legacy_to_vanilla_block(state);
            assert_eq!(vanilla_to_legacy_block_state(vanilla), Some(state));
            assert!(vanilla.is_valid());
            assert!(blocks::state_to_block(vanilla).is_some());
        }
        Ok(())
    }

    #[test]
    fn reverse_palette_never_invents_legacy_states_from_wire_ids() {
        let mut mapped = 0;
        for id in 0..=ironleaf_model::MAX_VANILLA_BLOCK_STATE {
            let state = VanillaBlockState(id);
            if let Some(legacy) = vanilla_to_legacy_block_state(state) {
                assert!(is_valid_region_block_state(legacy));
                assert_eq!(legacy_to_vanilla_block(legacy), state);
                mapped += 1;
            }
        }
        assert_eq!(mapped, FULL_DEPTH_BREAKABLE_STATES.len() + 4);
    }

    #[test]
    fn legacy_to_vanilla_item_resolves_cobblestone_tools_and_resources() -> Result<(), String> {
        assert_eq!(legacy_to_vanilla_item(COBBLESTONE_ITEM), VanillaItemId(62));
        assert_eq!(
            items::item_name(legacy_to_vanilla_item(COBBLESTONE_ITEM)),
            Some("cobblestone")
        );
        assert_eq!(
            items::item_name(legacy_to_vanilla_item(STONE_PICKAXE_ITEM)),
            Some("stone_pickaxe")
        );
        assert_eq!(
            items::item_name(legacy_to_vanilla_item(GOLDEN_APPLE_ITEM)),
            Some("golden_apple")
        );
        assert_eq!(
            items::item_name(legacy_to_vanilla_item(CHEST_ITEM)),
            Some("chest")
        );
        assert_eq!(
            items::item_name(legacy_to_vanilla_item(FURNACE_ITEM)),
            Some("furnace")
        );
        for raw_id in 23..=95_u32 {
            let vanilla = legacy_to_vanilla_item(ItemId(raw_id));
            assert!(vanilla.is_valid(), "invalid item for {raw_id}");
            assert!(items::item_meta(vanilla).is_some());
        }
        for raw_id in 1100..=1123_u32 {
            let vanilla = legacy_to_vanilla_item(ItemId(raw_id));
            assert!(vanilla.is_valid(), "invalid item for {raw_id}");
            assert!(items::item_meta(vanilla).is_some());
        }
        for raw_id in 1200..=1248_u32 {
            let vanilla = legacy_to_vanilla_item(ItemId(raw_id));
            assert!(vanilla.is_valid(), "invalid item for {raw_id}");
            assert!(items::item_meta(vanilla).is_some());
        }
        Ok(())
    }
}
