//! Additive region-sharded multi-player world coordinator with non-blocking
//! `AsyncRegionWriter` persistence, `ILRG v2` per-UUID state (with `ILRG v1`
//! lossless auto-upgrade), and authoritative PvP / fall / respawn / commands.

use crate::{
    assembly,
    railway_config::{MultiUuidAllowlist, RailwayConfig},
    yard_policy::YardPolicy,
};
use ironleaf_host::session_custody::PLAYER_CUSTODY_SLOTS;
use ironleaf_integration::{
    edit_owner::{ChunkEditor, EditError},
    mining_resources::{MiningResources, ResourceView},
    normal_region::{
        ACACIA_LOG_ITEM, ACACIA_PLANKS_ITEM, AIR, APPLE_ITEM, BAMBOO_ITEM, BOOKSHELF_ITEM,
        BREAD_ITEM, CARROT_ITEM, CHERRY_LOG_ITEM, COARSE_DIRT, COOKED_BEEF_ITEM, COOKED_COD_ITEM,
        COOKED_MUTTON_ITEM, COOKED_PORKCHOP_ITEM, CRAFTING_TABLE_ITEM, DARK_OAK_LOG_ITEM,
        DARK_OAK_PLANKS_ITEM, GLOW_BERRIES_ITEM, GOLD_INGOT_ITEM, GOLDEN_APPLE_ITEM, GRASS,
        JUNGLE_LOG_ITEM, LAVA, MANGROVE_LOG_ITEM, MANGROVE_ROOTS_ITEM, MUD, OAK_FENCE_ITEM,
        OAK_SAPLING_ITEM, OverworldStreamer, PALE_OAK_LOG_ITEM, PODZOL, POTATO_ITEM, POWDER_SNOW,
        RAW_BEEF_ITEM, RAW_GOLD_ITEM, RAW_MUTTON_ITEM, RAW_PORKCHOP_ITEM, RED_SAND,
        ROTTEN_FLESH_ITEM, SAND, SNOW_BLOCK, SNOW_LAYER, SPRUCE_PLANKS_ITEM, STONE_AXE_ITEM,
        STONE_PICKAXE_ITEM, STONE_SHOVEL_ITEM, STREAMING_OVERWORLD_RADIUS, TORCH, WALL_TORCH_EAST,
        WALL_TORCH_NORTH, WALL_TORCH_SOUTH, WALL_TORCH_WEST, WATER, WOODEN_AXE_ITEM,
        WOODEN_PICKAXE_ITEM, WOODEN_SHOVEL_ITEM, WOODEN_SWORD_ITEM, is_region_breakable,
        is_region_passable, is_region_underwater_flora, is_valid_region_block_state,
        region_food_nutrition, region_furnace_catalog,
    },
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::{
    BlockCommand, BlockOutcome,
    combat_effects::DamageKind as SimDamageKind,
    inventory::{Inventory, Stack, ToolWear},
    mob_ai::{MobDropKind, MobEntity, MobKind, PlayerTarget, apply_mob_hit, splitmix64, tick_mob},
    survival_mechanics::AirChange,
};
use ironleaf_storage::{
    actors::{StoredStack, StoredToolWear},
    host::{
        async_region::{AsyncRegionError, AsyncRegionStatus, AsyncRegionWriter},
        region::{RegionStore, SafetyCopy},
    },
    region_checkpoint::{
        DEFAULT_PLAYER_FOOD, DEFAULT_PLAYER_HEALTH, DEFAULT_PLAYER_SATURATION,
        MAX_REGION_GROUND_ITEMS, MAX_REGION_V2_CONTAINERS, MAX_REGION_V2_PLAYERS,
        REGION_INVENTORY_SLOTS, StoredContainerKind, StoredPlayerRecord, StoredRegionGround,
        StoredRegionGroundItem, StoredRegionLedger, StoredRegionMotion,
    },
};
use ironleaf_world::chunk_position;
use std::{
    collections::{BTreeMap, BTreeSet},
    thread,
};

const PVP_REACH_BLOCKS: f64 = 4.0;
mod fall_recovery;
const PVP_IFRAME_TICKS: u64 = ironleaf_sim::entities::DEFAULT_IFRAME_TICKS as u64;
const KNOCKBACK_HORIZONTAL: f64 = 0.4;
const KNOCKBACK_VERTICAL: f64 = 0.4;
const DEFAULT_PLAYER_AIR_TICKS: i16 = 300;
const PLAYER_EYE_HEIGHT: f64 = 1.62;
const FOOD_MAX_EXHAUSTION: f32 = 40.0;
const FOOD_EXHAUSTION_DROP: f32 = 4.0;
const FOOD_REGEN_SATURATED_TICKS: u32 = 10;
const FOOD_REGEN_STANDARD_TICKS: u32 = 80;
const FOOD_STARVE_TICKS: u32 = 80;
const DROWN_DAMAGE_AIR_THRESHOLD: i16 = -20;
const DROWN_DAMAGE: f32 = 2.0;
const AIR_REFILL_PER_TICK: i16 = 4;

pub const CHEST_SLOT_COUNT: usize = 27;
pub const FURNACE_SLOT_COUNT: usize = 3;
pub const FURNACE_SLOT_INPUT: usize = 0;
pub const FURNACE_SLOT_FUEL: usize = 1;
pub const FURNACE_SLOT_OUTPUT: usize = 2;
pub const FURNACE_COOK_TOTAL_TICKS: u16 = 200;
pub const FUEL_BURN_COAL_TICKS: u16 = 1600;
pub const FUEL_BURN_WOOD_TICKS: u16 = 300;
pub const FUEL_BURN_WOOD_TOOL_TICKS: u16 = 200;
pub const FUEL_BURN_STICK_TICKS: u16 = 100;

const CONTAINER_DEFAULT_MAX_STACK: u32 = 64;

pub const MAX_PASSIVE_PER_SHARD: usize = 12;
pub const MAX_HOSTILE_PER_SHARD: usize = 12;
pub const MOB_ENTITY_ID_BASE: i32 = 100_000;
pub const MOB_SPAWN_MIN_DIST: f64 = 24.0;
pub const MOB_SPAWN_MAX_DIST: f64 = 64.0;
pub const MOB_DESPAWN_DIST: f64 = 96.0;
pub const NIGHT_ZOMBIE_SPAWN_TIME: i64 = 13_000;

/// Each region shard owns a `32x32` chunk tile centered at `(rx * 32, rz * 32)`,
/// keeping streaming windows up to `radius = 12` (`25x25`) strictly disjoint.
pub const SHARD_CHUNK_SPAN: i32 = 32;
pub const DEFAULT_MAX_MULTIPLAYER_PLAYERS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegionShardId {
    pub rx: i32,
    pub rz: i32,
}

impl RegionShardId {
    pub fn from_chunk(chunk: ChunkPos) -> Self {
        let half = SHARD_CHUNK_SPAN / 2;
        Self {
            rx: chunk.x.saturating_add(half).div_euclid(SHARD_CHUNK_SPAN),
            rz: chunk.z.saturating_add(half).div_euclid(SHARD_CHUNK_SPAN),
        }
    }

    pub fn from_block(pos: BlockPos) -> Self {
        Self::from_chunk(chunk_position(pos))
    }

    pub const fn center_chunk(self) -> ChunkPos {
        ChunkPos {
            x: self.rx.saturating_mul(SHARD_CHUNK_SPAN),
            z: self.rz.saturating_mul(SHARD_CHUNK_SPAN),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerBlockAction {
    Break {
        pos: BlockPos,
        expected: BlockState,
    },
    Place {
        pos: BlockPos,
        expected: BlockState,
        state: BlockState,
    },
}

impl PlayerBlockAction {
    fn runtime_change(self) -> (BlockPos, VanillaBlockState) {
        match self {
            PlayerBlockAction::Break { pos, expected } => (
                pos,
                if is_region_underwater_flora(expected) {
                    legacy_to_vanilla_block(WATER)
                } else {
                    VanillaBlockState::AIR
                },
            ),
            PlayerBlockAction::Place { pos, state, .. } => (pos, legacy_to_vanilla_block(state)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerTickIntent {
    pub player_uuid: [u8; 16],
    pub move_to: Option<[f64; 3]>,
    pub grounded: Option<bool>,
    pub rotation: Option<[f32; 2]>,
    pub selected_slot: Option<u8>,
    pub action: Option<PlayerBlockAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerVitalsIntent {
    pub player_uuid: [u8; 16],
    pub head_in_water: Option<bool>,
    pub exhaustion_delta: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MultiplayerPlayerState {
    pub uuid: [u8; 16],
    pub entity_id: i32,
    pub username: String,
    pub shard: RegionShardId,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub actor_position: BlockPos,
    pub rotation: [f32; 2],
    pub selected_slot: u8,
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
    pub air_ticks: i16,
    pub exhaustion: f32,
    pub food_tick_timer: u32,
    pub head_in_water: bool,
    pub invulnerable: bool,
    pub water_breathing_active: bool,
    pub skip_air_decrement_this_tick: bool,
    pub melee_damage_override: Option<f32>,
    pub invulnerable_until_tick: u64,
    pub fall_start_y: Option<f64>,
    pub grounded: bool,
    pub dead: bool,
    pub slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    pub cursor: Option<StoredStack>,
    pub ledger: StoredRegionLedger,
    pub ticks_stepped: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageKind {
    Melee,
    Fall,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CombatEvent {
    Damage {
        victim_uuid: [u8; 16],
        victim_entity_id: i32,
        attacker_uuid: Option<[u8; 16]>,
        damage: f32,
        remaining_health: f32,
        knockback: [f64; 3],
        source: DamageKind,
    },
    Death {
        victim_uuid: [u8; 16],
        victim_entity_id: i32,
        attacker_uuid: Option<[u8; 16]>,
        damage: f32,
        knockback: [f64; 3],
        drops: Vec<StoredStack>,
        source: DamageKind,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatRefusal {
    AttackerNotFound,
    AttackerDead,
    TargetNotFound,
    TargetDead,
    SelfAttack,
    OutOfReach,
    Invulnerable,
    NotDead,
    PlayerDead,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum WorldContainer {
    Chest {
        slots: [Option<StoredStack>; CHEST_SLOT_COUNT],
    },
    Furnace {
        burn_time: u16,
        burn_duration: u16,
        cook_time: u16,
        slots: [Option<StoredStack>; FURNACE_SLOT_COUNT],
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FurnaceRules {
    smelt_recipes: BTreeMap<u32, u32>,
    fuel_durations: BTreeMap<u32, u16>,
}

impl Default for FurnaceRules {
    fn default() -> Self {
        let catalog = region_furnace_catalog();
        let mut smelt_recipes = BTreeMap::new();
        smelt_recipes.insert(catalog.raw_iron.0, catalog.iron_ingot.0);
        smelt_recipes.insert(catalog.raw_copper.0, catalog.copper_ingot.0);
        smelt_recipes.insert(RAW_GOLD_ITEM.0, GOLD_INGOT_ITEM.0);
        smelt_recipes.insert(catalog.oak_log.0, catalog.charcoal.0);
        smelt_recipes.insert(catalog.birch_log.0, catalog.charcoal.0);
        smelt_recipes.insert(catalog.spruce_log.0, catalog.charcoal.0);
        smelt_recipes.insert(JUNGLE_LOG_ITEM.0, catalog.charcoal.0);
        smelt_recipes.insert(ACACIA_LOG_ITEM.0, catalog.charcoal.0);
        smelt_recipes.insert(CHERRY_LOG_ITEM.0, catalog.charcoal.0);
        smelt_recipes.insert(DARK_OAK_LOG_ITEM.0, catalog.charcoal.0);
        smelt_recipes.insert(PALE_OAK_LOG_ITEM.0, catalog.charcoal.0);
        smelt_recipes.insert(MANGROVE_LOG_ITEM.0, catalog.charcoal.0);
        smelt_recipes.insert(catalog.cobblestone.0, catalog.stone.0);
        smelt_recipes.insert(catalog.raw_porkchop.0, catalog.cooked_porkchop.0);
        smelt_recipes.insert(catalog.raw_beef.0, catalog.cooked_beef.0);
        smelt_recipes.insert(catalog.raw_mutton.0, catalog.cooked_mutton.0);

        let mut fuel_durations = BTreeMap::new();
        fuel_durations.insert(catalog.coal.0, FUEL_BURN_COAL_TICKS);
        fuel_durations.insert(catalog.charcoal.0, FUEL_BURN_COAL_TICKS);
        fuel_durations.insert(catalog.planks.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(catalog.oak_log.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(catalog.birch_log.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(catalog.spruce_log.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(JUNGLE_LOG_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(ACACIA_LOG_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(CHERRY_LOG_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(DARK_OAK_LOG_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(PALE_OAK_LOG_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(MANGROVE_LOG_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(MANGROVE_ROOTS_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(SPRUCE_PLANKS_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(ACACIA_PLANKS_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(DARK_OAK_PLANKS_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(OAK_FENCE_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(BOOKSHELF_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(BAMBOO_ITEM.0, 50);
        fuel_durations.insert(CRAFTING_TABLE_ITEM.0, FUEL_BURN_WOOD_TICKS);
        fuel_durations.insert(WOODEN_SWORD_ITEM.0, FUEL_BURN_WOOD_TOOL_TICKS);
        fuel_durations.insert(WOODEN_SHOVEL_ITEM.0, FUEL_BURN_WOOD_TOOL_TICKS);
        fuel_durations.insert(WOODEN_PICKAXE_ITEM.0, FUEL_BURN_WOOD_TOOL_TICKS);
        fuel_durations.insert(WOODEN_AXE_ITEM.0, FUEL_BURN_WOOD_TOOL_TICKS);
        fuel_durations.insert(catalog.stick.0, FUEL_BURN_STICK_TICKS);
        fuel_durations.insert(OAK_SAPLING_ITEM.0, FUEL_BURN_STICK_TICKS);

        Self {
            smelt_recipes,
            fuel_durations,
        }
    }
}

impl FurnaceRules {
    pub fn smelt_result(&self, input_item: u32) -> Option<u32> {
        self.smelt_recipes.get(&input_item).copied()
    }

    pub fn fuel_burn_time(&self, fuel_item: u32) -> u16 {
        self.fuel_durations.get(&fuel_item).copied().unwrap_or(0)
    }

    pub fn register_smelt_recipe(&mut self, input_item: u32, output_item: u32) {
        self.smelt_recipes.insert(input_item, output_item);
    }

    pub fn register_fuel(&mut self, fuel_item: u32, burn_ticks: u16) {
        if burn_ticks == 0 {
            self.fuel_durations.remove(&fuel_item);
        } else {
            self.fuel_durations.insert(fuel_item, burn_ticks);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerSlotChange {
    pub menu_slot: usize,
    pub container_slot: Option<usize>,
    pub stack: Option<StoredStack>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerSlotChange {
    pub player_slot: usize,
    pub menu_slot: usize,
    pub stack: Option<StoredStack>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerClickOutcome {
    pub position: BlockPos,
    pub viewers: Vec<[u8; 16]>,
    pub container_changes: Vec<ContainerSlotChange>,
    pub player_slot_changes: Vec<PlayerSlotChange>,
    pub cursor: Option<StoredStack>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerTickEvent {
    pub position: BlockPos,
    pub lit_changed: Option<bool>,
    pub burn_time: u16,
    pub burn_duration: u16,
    pub cook_time: u16,
    pub cook_total: u16,
    pub slots_changed: Vec<(usize, Option<StoredStack>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VitalsCause {
    Tick,
    NaturalRegen,
    Starvation,
    Drowning,
    Eat,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VitalsEvent {
    pub player_uuid: [u8; 16],
    pub entity_id: i32,
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
    pub air_ticks: i16,
    pub exhaustion: f32,
    pub cause: VitalsCause,
    pub dead: bool,
    pub drops: Vec<StoredStack>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MobDropTable {
    pub porkchop: u32,
    pub beef: u32,
    pub mutton: u32,
    pub rotten_flesh: u32,
}

impl Default for MobDropTable {
    fn default() -> Self {
        Self {
            porkchop: RAW_PORKCHOP_ITEM.0,
            beef: RAW_BEEF_ITEM.0,
            mutton: RAW_MUTTON_ITEM.0,
            rotten_flesh: ROTTEN_FLESH_ITEM.0,
        }
    }
}

impl MobDropTable {
    pub const fn item_for(&self, drop: MobDropKind) -> u32 {
        match drop {
            MobDropKind::Porkchop => self.porkchop,
            MobDropKind::Beef => self.beef,
            MobDropKind::Mutton => self.mutton,
            MobDropKind::RottenFlesh => self.rotten_flesh,
        }
    }

    fn drops_for(&self, kind: MobKind, entity_id: i32, world_tick: u64) -> Vec<StoredStack> {
        let count =
            kind.roll_drop_count(world_tick ^ ((entity_id as u64).wrapping_mul(0x9E37_79B9)));
        if count == 0 {
            return Vec::new();
        }
        vec![StoredStack {
            item: self.item_for(kind.drop_kind()),
            count,
            wear: None,
        }]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MobTickEvent {
    Spawned {
        entity_id: i32,
        uuid: [u8; 16],
        kind: MobKind,
        position: [f64; 3],
        yaw: f32,
        pitch: f32,
        head_yaw: f32,
        health: f32,
    },
    Moved {
        entity_id: i32,
        position: [f64; 3],
        yaw: f32,
        pitch: f32,
        head_yaw: f32,
        grounded: bool,
    },
    Damaged {
        entity_id: i32,
        attacker_uuid: Option<[u8; 16]>,
        damage: f32,
        remaining_health: f32,
        knockback: [f64; 3],
        on_fire: bool,
    },
    Died {
        entity_id: i32,
        attacker_uuid: Option<[u8; 16]>,
        drops: Vec<StoredStack>,
    },
    Despawned {
        entity_id: i32,
    },
    PlayerAttacked {
        mob_entity_id: i32,
        mob_kind: MobKind,
        victim_uuid: [u8; 16],
        victim_entity_id: i32,
        damage: f32,
        remaining_health: f32,
        knockback: [f64; 3],
        died: bool,
        drops: Vec<StoredStack>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct MobAttackOutcome {
    pub entity_id: i32,
    pub kind: MobKind,
    pub damage: f32,
    pub remaining_health: f32,
    pub knockback: [f64; 3],
    pub died: bool,
    pub drops: Vec<StoredStack>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShardStepReport {
    pub shard_id: RegionShardId,
    pub players_stepped: usize,
    pub edits_applied: usize,
    pub player_state_updated: usize,
    pub editor_revision: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MultiplayerTickReport {
    pub world_tick: u64,
    pub world_time: i64,
    pub day_time: i64,
    pub worker_threads_used: usize,
    pub players_migrated: usize,
    pub shard_reports: Vec<ShardStepReport>,
    pub combat_events: Vec<CombatEvent>,
    pub container_events: Vec<ContainerTickEvent>,
    pub vitals_events: Vec<VitalsEvent>,
    pub mob_events: Vec<MobTickEvent>,
    pub checkpoint_enqueued_generation: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiplayerAdmissionError {
    UuidNotAllowed,
    AlreadyActive,
    WorldFull,
    PlayerNotFound,
}

#[derive(Debug)]
pub enum MultiplayerError {
    Runtime(ironleaf_integration::world_runtime::WorldRuntimeError),
    Configuration(&'static str),
    Assembly(String),
    Admission(MultiplayerAdmissionError),
    Combat(CombatRefusal),
    Storage(AsyncRegionError),
    Edit(EditError),
    InvalidIntent(&'static str),
    DeltaLimitExceeded,
}

impl From<CombatRefusal> for MultiplayerError {
    fn from(error: CombatRefusal) -> Self {
        Self::Combat(error)
    }
}

impl From<AsyncRegionError> for MultiplayerError {
    fn from(error: AsyncRegionError) -> Self {
        Self::Storage(error)
    }
}

impl From<EditError> for MultiplayerError {
    fn from(error: EditError) -> Self {
        Self::Edit(error)
    }
}

impl From<MultiplayerAdmissionError> for MultiplayerError {
    fn from(error: MultiplayerAdmissionError) -> Self {
        Self::Admission(error)
    }
}

struct RegionShard {
    shard_id: RegionShardId,
    // Socket sessions already use WorldRuntime for terrain and actors.
    editor: Option<ChunkEditor>,
    players: Vec<MultiplayerPlayerState>,
    player_slots: BTreeMap<[u8; 16], usize>,
    mobs: Vec<MobEntity>,
    tick: u64,
    dirty: bool,
}

impl RegionShard {
    fn add_player(&mut self, player: MultiplayerPlayerState) {
        self.player_slots.insert(player.uuid, self.players.len());
        self.players.push(player);
    }

    fn reindex_players(&mut self) {
        self.player_slots.clear();
        for (slot, player) in self.players.iter().enumerate() {
            self.player_slots.insert(player.uuid, slot);
        }
    }

    fn remove_player(&mut self, slot: usize) -> MultiplayerPlayerState {
        let player = self.players.remove(slot);
        self.reindex_players();
        player
    }
}

use ironleaf_integration::normal_region::{
    legacy_to_vanilla_block, legacy_to_vanilla_item, vanilla_to_legacy_block_state,
};
use ironleaf_integration::world_runtime::{RuntimeItemStack, WorldRuntime, WorldRuntimeConfig};
use ironleaf_model::{DimensionId, VanillaBlockState};
use ironleaf_sim::inventory::ItemId as LegacyItemId;
use ironleaf_storage::region_checkpoint::{
    BlockEntityDisambiguationV3, RegionCheckpointV3, StoredBlockEntityRecord, StoredPlayerV3,
    StoredStackV3, disambiguate_block_entity_v3,
};

#[derive(Debug, Clone, Copy)]
struct ShardDeltaBudget {
    broken_delta: u64,
    placed_delta: u64,
}

pub struct MultiplayerWorldCoordinator {
    functions: functions::Functions,
    allowlist: MultiUuidAllowlist,
    yard_policy: YardPolicy,
    world_seed: i64,
    editor_radius: Option<i32>,
    max_players: usize,
    auto_checkpoint_interval: Option<u64>,
    world_tick: u64,
    world_time: i64,
    day_time: i64,
    next_entity_id: i32,
    next_mob_entity_id: i32,
    mob_spawning_enabled: bool,
    mob_drop_table: MobDropTable,
    shards: BTreeMap<RegionShardId, RegionShard>,
    player_shards: BTreeMap<[u8; 16], RegionShardId>,
    entity_uuids: BTreeMap<i32, [u8; 16]>,
    saved_players: BTreeMap<[u8; 16], StoredPlayerRecord>,
    saved_players_v3: BTreeMap<[u8; 16], StoredPlayerV3>,
    containers: BTreeMap<BlockPos, WorldContainer>,
    legacy_container_dirty: BTreeSet<BlockPos>,
    open_containers: BTreeMap<[u8; 16], BlockPos>,
    furnace_rules: FurnaceRules,
    food_table: BTreeMap<u32, (i32, f32)>,
    natural_regeneration: bool,
    primary_player_uuid: Option<[u8; 16]>,
    loaded_checkpoint: Option<RegionCheckpointV3>,
    runtime: Box<WorldRuntime>,
    starter_ledger: StoredRegionLedger,
    base_ledger: StoredRegionLedger,
    base_slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    base_cursor: Option<StoredStack>,
    base_ground: StoredRegionGround,
    base_inventory_max_count: u32,
    async_writer: Option<AsyncRegionWriter>,
    dirty_since_enqueue: bool,
}

mod functions;
impl MultiplayerWorldCoordinator {
    /// Open or initialize the shared multi-player Overworld coordinator using
    /// `STREAMING_OVERWORLD_RADIUS` (`radius = 12`) and optional `AsyncRegionWriter`.
    pub fn open(
        config: &RailwayConfig,
        policy: SessionPolicy,
        yard_policy: YardPolicy,
    ) -> Result<Self, MultiplayerError> {
        Self::open_with_shard_radius(
            config,
            policy,
            yard_policy,
            STREAMING_OVERWORLD_RADIUS,
            DEFAULT_MAX_MULTIPLAYER_PLAYERS,
        )
    }

    /// Open with an explicit per-shard streaming window radius (`1..=STREAMING_OVERWORLD_RADIUS`)
    /// and maximum active player count.
    pub fn open_with_shard_radius(
        config: &RailwayConfig,
        policy: SessionPolicy,
        yard_policy: YardPolicy,
        shard_radius: i32,
        max_players: usize,
    ) -> Result<Self, MultiplayerError> {
        Self::open_with_radii(
            config,
            policy,
            yard_policy,
            shard_radius,
            shard_radius.min(2),
            max_players,
        )
    }

    /// Test/lightweight entry point allowing an explicit `ChunkEditor` pre-generation radius (`0..=2`)
    /// while preserving `WorldRuntime` and shard streaming configuration.
    #[doc(hidden)]
    pub fn open_with_radii(
        config: &RailwayConfig,
        _policy: SessionPolicy,
        yard_policy: YardPolicy,
        shard_radius: i32,
        editor_radius: i32,
        max_players: usize,
    ) -> Result<Self, MultiplayerError> {
        Self::open_inner(
            config,
            yard_policy,
            shard_radius,
            editor_radius,
            max_players,
            true,
        )
    }

    /// The socket path owns blocks and mobs in WorldRuntime. Building a
    /// second terrain window for every player migration stalls all clients.
    #[cfg(any(feature = "railway-playtest", test))]
    pub(crate) fn open_for_streaming(
        config: &RailwayConfig,
        yard_policy: YardPolicy,
        radius: i32,
        bootstrap_radius: i32,
        max_players: usize,
    ) -> Result<Self, MultiplayerError> {
        Self::open_inner(
            config,
            yard_policy,
            radius,
            bootstrap_radius,
            max_players,
            false,
        )
    }

    fn open_inner(
        config: &RailwayConfig,
        yard_policy: YardPolicy,
        shard_radius: i32,
        bootstrap_radius: i32,
        max_players: usize,
        legacy_editors: bool,
    ) -> Result<Self, MultiplayerError> {
        if !(1..=STREAMING_OVERWORLD_RADIUS).contains(&shard_radius) {
            return Err(MultiplayerError::Configuration(
                "shard radius must be between 1 and STREAMING_OVERWORLD_RADIUS",
            ));
        }
        let bootstrap_radius = bootstrap_radius.clamp(0, 2);
        let editor_radius = legacy_editors.then_some(bootstrap_radius);
        if max_players == 0 || config.multi_membership().is_empty() {
            return Err(MultiplayerError::Configuration(
                "multiplayer host requires non-empty allowlist and positive player limit",
            ));
        }

        let (mut region_store, mut loaded_checkpoint) = match config.region_save_dir() {
            Some(save_dir) => {
                let (store, loaded) = RegionStore::load_v3_or_upgrade(
                    save_dir,
                    |b| legacy_to_vanilla_block(b).0,
                    |i| legacy_to_vanilla_item(LegacyItemId(i)).0,
                )
                .map_err(AsyncRegionError::from)?;
                if let Some(ref checkpoint) = loaded {
                    // Membership gates admission, never retention of offline
                    // records. The decoder has already validated the roster.
                    if checkpoint.seed != config.world_seed() {
                        return Err(MultiplayerError::Configuration(
                            "region checkpoint seed mismatch",
                        ));
                    }
                    // Preserve original bytes before runtime conversion, terrain
                    // generation or a background writer can change anything.
                    match store.preserve_checkpoint_once().map_err(|err| {
                        eprintln!("Ironleaf safety copy verification failed, refusing to start");
                        AsyncRegionError::from(err)
                    })? {
                        SafetyCopy::Created(generation) => println!(
                            "Ironleaf safety_copy=created generation={generation} byte_match=true"
                        ),
                        SafetyCopy::Retained(generation) => println!(
                            "Ironleaf safety_copy=retained generation={generation} crc_valid=true"
                        ),
                    }
                } else {
                    println!("Ironleaf safety_copy=unavailable reason=no_prior_checkpoint");
                }
                (Some(store), loaded)
            }
            None => (None, None),
        };

        let world_seed = config.world_seed();
        let mut shards = BTreeMap::new();
        let origin_id = RegionShardId { rx: 0, rz: 0 };
        // The material ledger still uses the original bootstrap window.
        let origin_editor = build_shard_editor(origin_id, bootstrap_radius, world_seed)?;
        let (starter_ledger, base_slots, base_cursor, base_inventory_max_count) = {
            let resource_cfg = assembly::resource_yard_config_for(yard_policy)
                .map_err(MultiplayerError::Assembly)?
                .for_full_depth_region(&origin_editor);
            let profile = resource_cfg.profile();
            let mut inventory = Inventory::new(
                PLAYER_CUSTODY_SLOTS,
                PLAYER_CUSTODY_SLOTS,
                profile.resource_stack_limit(),
            )
            .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
            let tool = Stack::tool(
                profile.tool(),
                ToolWear::new(0, profile.tool_durability())
                    .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?,
            );
            inventory
                .set_slot(0, Some(tool))
                .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
            let fresh_resources = MiningResources::fresh(
                profile,
                ResourceView {
                    editor: &origin_editor,
                    inventory: &inventory,
                    cursor: None,
                    ground: &[],
                },
            )
            .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
            let mut slots = [None; REGION_INVENTORY_SLOTS];
            for (dst, src) in slots.iter_mut().zip(inventory.slots().iter().copied()) {
                *dst = src.map(|stack| StoredStack {
                    item: stack.item().0,
                    count: stack.count(),
                    wear: stack.wear().map(|wear| StoredToolWear {
                        damage: wear.damage(),
                        maximum: wear.maximum(),
                    }),
                });
            }
            let snap = fresh_resources.snapshot();
            let ledger = StoredRegionLedger {
                material_state: snap.profile.material().0,
                resource_item: snap.profile.resource().0,
                resource_stack_limit: snap.profile.resource_stack_limit(),
                tool_item: snap.profile.tool().0,
                tool_durability: snap.profile.tool_durability(),
                revision: snap.revision,
                material_budget: snap.material_budget,
                destroyed_material: snap.destroyed_material,
                tool_budget: snap.tool_budget,
                spent_wear: snap.spent_wear,
                broken_tools: snap.broken_tools,
                issued_wear: fresh_resources.issued_wear(),
                broken_wear: fresh_resources.broken_wear(),
            };
            (ledger, slots, None, profile.resource_stack_limit())
        };

        shards.insert(
            origin_id,
            RegionShard {
                shard_id: origin_id,
                editor: legacy_editors.then_some(origin_editor),
                players: Vec::new(),
                player_slots: BTreeMap::new(),
                mobs: Vec::new(),
                tick: 0,
                dirty: false,
            },
        );

        let mut saved_players = BTreeMap::new();
        let mut saved_players_v3 = BTreeMap::new();
        let capacity = ironleaf_world::dimensions::TerrainCapacity::detect();
        if !legacy_editors {
            eprintln!(
                "Ironleaf capacity logical_cpus={} memory_bytes={:?} terrain_workers={} chunks_per_dimension={} frame_workers={}",
                capacity.logical_cpus,
                capacity.memory_bytes,
                capacity.view_workers,
                capacity.chunks_per_dimension,
                capacity.frame_workers()
            );
        }
        let rt_cfg = WorldRuntimeConfig {
            seed: world_seed,
            overworld_radius: shard_radius.clamp(1, 4),
            secondary_radius: 1,
            max_chunks_per_dimension: if legacy_editors {
                1024
            } else {
                capacity.chunks_per_dimension
            },
            ..WorldRuntimeConfig::default()
        };
        let mut runtime = Box::new(if let Some(ref cp3) = loaded_checkpoint {
            WorldRuntime::from_checkpoint_v3_offline(rt_cfg, cp3)
                .map_err(|e| MultiplayerError::Assembly(e.to_string()))?
        } else {
            let mut rt =
                WorldRuntime::new(rt_cfg).map_err(|e| MultiplayerError::Assembly(e.to_string()))?;
            rt.set_default_spawn(DimensionId::Overworld, BlockPos { x: 8, y: 64, z: 8 });
            rt
        });

        if let (Some(source), Some(store), Some(checkpoint)) = (
            config.recover_fallen_from,
            region_store.as_mut(),
            loaded_checkpoint.as_mut(),
        ) {
            fall_recovery::recover_once(source, store, checkpoint, &mut runtime)?;
        }
        let async_writer = region_store
            .map(AsyncRegionWriter::from_store)
            .transpose()?;
        if let Some(writer) = &async_writer {
            Self::update_save_budget(&mut runtime, writer.status()?);
        }

        let (primary_player_uuid, world_time, day_time, containers, base_ledger) =
            if let Some(ref checkpoint) = loaded_checkpoint {
                let overworld_data = checkpoint
                    .dimensions
                    .iter()
                    .find(|d| d.dimension_key == "minecraft:overworld")
                    .or_else(|| checkpoint.dimensions.first());
                if let Some(ow) = overworld_data.filter(|_| legacy_editors) {
                    let mut partitioned: BTreeMap<RegionShardId, Vec<(BlockPos, BlockState)>> =
                        BTreeMap::new();
                    for &(pos, raw_state) in &ow.block_deltas {
                        if let Some(legacy_state) =
                            vanilla_to_legacy_block_state(VanillaBlockState(raw_state))
                        {
                            partitioned
                                .entry(RegionShardId::from_block(pos))
                                .or_default()
                                .push((pos, legacy_state));
                        }
                    }
                    for (shard_id, deltas) in partitioned {
                        let shard = ensure_shard(&mut shards, shard_id, editor_radius, world_seed)?;
                        let editor = shard
                            .editor
                            .as_mut()
                            .ok_or(MultiplayerError::Configuration("missing checkpoint editor"))?;
                        let in_window: Vec<(BlockPos, BlockState)> = deltas
                            .into_iter()
                            .filter(|&(pos, _)| {
                                editor.contains_chunk(ironleaf_world::chunk_position(pos))
                            })
                            .collect();
                        if !in_window.is_empty() {
                            editor.apply_streaming_deltas(&in_window, checkpoint.generation)?;
                        }
                    }
                }
                for player in &checkpoint.players {
                    saved_players_v3.insert(player.player_uuid, player.clone());
                    saved_players.insert(player.player_uuid, stored_v3_to_v2_player(player));
                }
                // Older multiplayer checkpoints may contain many seconds of
                // pushes accumulated while an animal's terrain was unloaded.
                // Discard only extreme lateral impulses on unoccupied animals
                // at startup. Leave falls, normal motion and live knockback alone.
                let mut stopped = 0_usize;
                for dim in [
                    DimensionId::Overworld,
                    DimensionId::Nether,
                    DimensionId::End,
                ] {
                    for e in runtime.dim_runtime_mut(dim).entities.entities_mut() {
                        if e.meta().category == ironleaf_sim::entities::EntityCategory::Creature
                            && e.passenger_ids.is_empty()
                            && e.riding_entity_id.is_none()
                            && e.vel[0].hypot(e.vel[2]) > 4.0
                        {
                            e.vel[0] = 0.0;
                            e.vel[2] = 0.0;
                            stopped += 1;
                        }
                    }
                }
                if stopped > 0 {
                    println!("Ironleaf checkpoint excessive_animal_velocities_reset={stopped}");
                }
                // V1/V2 upgrades already have an owning UUID. Only the legacy
                // editor uses the primary player's shared world material budget.
                // Player admission always starts from the configured kit.
                let shared_ledger = checkpoint
                    .players
                    .first()
                    .filter(|_| legacy_editors)
                    .map_or(starter_ledger, |player| player.ledger);
                let containers = overworld_data
                    .map(|ow| hydrate_containers_v3(&ow.block_entities))
                    .transpose()?
                    .unwrap_or_default();
                (
                    checkpoint.players.first().map(|p| p.player_uuid),
                    checkpoint.world_time,
                    checkpoint.day_time,
                    containers,
                    shared_ledger,
                )
            } else {
                (None, 0, 0, BTreeMap::new(), starter_ledger)
            };

        // Existing ground records were imported into the runtime above.
        let base_ground = StoredRegionGround {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: Vec::new(),
        };

        let mut food_table = BTreeMap::new();
        for item in [
            APPLE_ITEM,
            RAW_PORKCHOP_ITEM,
            COOKED_PORKCHOP_ITEM,
            RAW_BEEF_ITEM,
            COOKED_BEEF_ITEM,
            RAW_MUTTON_ITEM,
            COOKED_MUTTON_ITEM,
            ROTTEN_FLESH_ITEM,
            GLOW_BERRIES_ITEM,
            BREAD_ITEM,
            GOLDEN_APPLE_ITEM,
            COOKED_COD_ITEM,
            CARROT_ITEM,
            POTATO_ITEM,
        ] {
            if let Some((nutrition, saturation)) = region_food_nutrition(item) {
                food_table.insert(item.0, (i32::from(nutrition), saturation));
            }
        }

        Ok(Self {
            allowlist: config.multi_membership().clone(),
            yard_policy,
            world_seed,
            editor_radius,
            max_players,
            auto_checkpoint_interval: None,
            world_tick: 0,
            world_time,
            day_time,
            next_entity_id: 1_000_001,
            next_mob_entity_id: MOB_ENTITY_ID_BASE,
            mob_spawning_enabled: legacy_editors,
            mob_drop_table: MobDropTable::default(),
            shards,
            player_shards: BTreeMap::new(),
            entity_uuids: BTreeMap::new(),
            saved_players,
            saved_players_v3,
            containers,
            legacy_container_dirty: BTreeSet::new(),
            open_containers: BTreeMap::new(),
            furnace_rules: FurnaceRules::default(),
            food_table,
            natural_regeneration: true,
            primary_player_uuid,
            loaded_checkpoint,
            runtime,
            starter_ledger,
            base_ledger,
            base_slots,
            base_cursor,
            base_ground,
            base_inventory_max_count,
            async_writer,
            functions: functions::Functions::load(config.region_save_dir())
                .map_err(MultiplayerError::Assembly)?,
            dirty_since_enqueue: false,
        })
    }

    pub fn set_natural_regeneration(&mut self, enabled: bool) {
        self.natural_regeneration = enabled;
    }

    pub fn natural_regeneration(&self) -> bool {
        self.natural_regeneration && self.runtime.rule_bool("natural_health_regeneration")
    }

    pub fn furnace_rules(&self) -> &FurnaceRules {
        &self.furnace_rules
    }

    pub fn register_smelt_recipe(&mut self, input_item: u32, output_item: u32) {
        self.furnace_rules
            .register_smelt_recipe(input_item, output_item);
    }

    pub fn register_furnace_fuel(&mut self, fuel_item: u32, burn_ticks: u16) {
        self.furnace_rules.register_fuel(fuel_item, burn_ticks);
    }

    pub fn register_food_item(
        &mut self,
        item: u32,
        nutrition: i32,
        saturation: f32,
    ) -> Result<(), MultiplayerError> {
        if nutrition <= 0 || !saturation.is_finite() || saturation < 0.0 {
            return Err(MultiplayerError::InvalidIntent("invalid food properties"));
        }
        self.food_table.insert(item, (nutrition, saturation));
        Ok(())
    }

    pub fn set_mob_spawning_enabled(&mut self, enabled: bool) {
        self.mob_spawning_enabled = enabled;
    }

    pub fn mob_spawning_enabled(&self) -> bool {
        self.mob_spawning_enabled
    }

    pub fn set_mob_drop_table(&mut self, table: MobDropTable) {
        self.mob_drop_table = table;
    }

    pub fn register_mob_drop(&mut self, drop_kind: MobDropKind, item: u32) {
        match drop_kind {
            MobDropKind::Porkchop => self.mob_drop_table.porkchop = item,
            MobDropKind::Beef => self.mob_drop_table.beef = item,
            MobDropKind::Mutton => self.mob_drop_table.mutton = item,
            MobDropKind::RottenFlesh => self.mob_drop_table.rotten_flesh = item,
        }
    }

    pub fn mobs_snapshot(&self) -> Vec<MobEntity> {
        let mut all: Vec<MobEntity> = self
            .shards
            .values()
            .flat_map(|shard| shard.mobs.iter().cloned())
            .collect();
        all.sort_by_key(|mob| mob.entity_id);
        all
    }

    pub fn mob(&self, entity_id: i32) -> Option<&MobEntity> {
        self.shards
            .values()
            .flat_map(|shard| shard.mobs.iter())
            .find(|mob| mob.entity_id == entity_id)
    }

    /// Manually spawn a deterministic `MobEntity` at `position` inside its
    /// owning `RegionShard`, allocating a disjoint `entity_id >= 100_000`.
    pub fn spawn_mob(
        &mut self,
        kind: MobKind,
        position: [f64; 3],
    ) -> Result<MobEntity, MultiplayerError> {
        if !position.iter().all(|v| v.is_finite()) {
            return Err(MultiplayerError::InvalidIntent(
                "mob spawn position must be finite",
            ));
        }
        let entity_id = self.allocate_mob_entity_id()?;
        let uuid = deterministic_mob_uuid(entity_id, self.world_tick);
        let mob = MobEntity::new(entity_id, uuid, kind, position);
        let block_pos = BlockPos {
            x: position[0].floor() as i32,
            y: position[1].floor() as i32,
            z: position[2].floor() as i32,
        };
        let shard_id = RegionShardId::from_block(block_pos);
        let shard = ensure_shard(
            &mut self.shards,
            shard_id,
            self.editor_radius,
            self.world_seed,
        )?;
        shard.mobs.push(mob.clone());
        Ok(mob)
    }

    fn allocate_mob_entity_id(&mut self) -> Result<i32, MultiplayerError> {
        let id = self.next_mob_entity_id;
        self.next_mob_entity_id = self
            .next_mob_entity_id
            .checked_add(1)
            .ok_or(MultiplayerError::Configuration("mob entity id exhausted"))?;
        Ok(id)
    }

    pub fn set_auto_checkpoint_interval(&mut self, interval_ticks: Option<u64>) {
        self.auto_checkpoint_interval = interval_ticks.filter(|&v| v > 0);
    }

    pub fn loaded_checkpoint(&self) -> Option<&RegionCheckpointV3> {
        self.loaded_checkpoint.as_ref()
    }

    pub fn runtime(&self) -> &WorldRuntime {
        &self.runtime
    }

    pub fn runtime_mut(&mut self) -> &mut WorldRuntime {
        &mut self.runtime
    }

    pub fn sync_day_time_from_runtime(&mut self) {
        self.day_time = (self.runtime.day_time % 24_000) as i64;
        self.dirty_since_enqueue = true;
    }

    pub fn has_saved_player(&self, uuid: &[u8; 16]) -> bool {
        self.saved_players_v3.contains_key(uuid) || self.saved_players.contains_key(uuid)
    }

    // Match capture_checkpoint_v3's UUID union. Count other identities so
    // returning players can reuse a slot, even when the roster is full.
    // Stop after at most MAX_REGION_V2_PLAYERS distinct borrowed keys.
    pub(crate) fn has_player_save_slot(&self, uuid: &[u8; 16]) -> bool {
        let mut other = BTreeSet::new();
        for id in self
            .saved_players
            .keys()
            .chain(self.saved_players_v3.keys())
            .chain(self.player_shards.keys())
            .chain(self.runtime.players.keys())
        {
            if id != uuid && other.insert(id) && other.len() == MAX_REGION_V2_PLAYERS {
                return false;
            }
        }
        true
    }

    #[cfg(feature = "railway-playtest")]
    pub(crate) fn saved_location(&self, uuid: &[u8; 16]) -> Option<(DimensionId, [f64; 3])> {
        let stored = self.saved_players_v3.get(uuid)?;
        let dim = DimensionId::from_key(&stored.dimension_key).unwrap_or(DimensionId::Overworld);
        Some((dim, stored.position))
    }

    pub fn mark_player_dead(&mut self, uuid: [u8; 16]) {
        if let Some(p) = self.player_mut(&uuid) {
            p.dead = true;
            p.health = 0.0;
        }
        self.dirty_since_enqueue = true;
    }

    pub fn sync_runtime_player_vitals_to_coordinator(&mut self, uuid: [u8; 16]) {
        let Some((health, food, saturation, air_ticks)) = self
            .runtime
            .players
            .get(&uuid)
            .map(|rp| (rp.health, i32::from(rp.food), rp.saturation, rp.air_ticks))
        else {
            return;
        };
        if let Some(p) = self.player_mut(&uuid) {
            p.health = health;
            p.food = food;
            p.saturation = saturation;
            p.air_ticks = air_ticks;
            p.dead = health <= 0.0;
        }
        self.dirty_since_enqueue = true;
    }

    // Streaming sockets use the runtime for every health change. The
    // coordinator mirrors final vitals for admission and the next turn,
    // and only supplies feedback for real drowning or starvation hits.
    // The runtime emits its own health/air and inventory packets.
    fn project_survival_hits(
        &mut self,
        events: &mut Vec<VitalsEvent>,
    ) -> Result<(), MultiplayerError> {
        for shard in self.shards.values_mut() {
            for player in &mut shard.players {
                let Some(rp) = self.runtime.players.get(&player.uuid) else {
                    continue;
                };
                if player.dead {
                    continue;
                }
                let vitals = (
                    rp.health,
                    i32::from(rp.food),
                    rp.saturation,
                    rp.air_ticks,
                    rp.exhaustion,
                );
                let current = (
                    player.health,
                    player.food,
                    player.saturation,
                    player.air_ticks,
                    player.exhaustion,
                );
                if current != vitals || rp.last_survival_damage.is_some() {
                    (
                        player.health,
                        player.food,
                        player.saturation,
                        player.air_ticks,
                        player.exhaustion,
                    ) = vitals;
                    self.dirty_since_enqueue = true;
                }
                let cause = match rp.last_survival_damage {
                    Some(SimDamageKind::Drown) => VitalsCause::Drowning,
                    Some(SimDamageKind::Starve) => VitalsCause::Starvation,
                    _ => continue,
                };
                player.dead = player.health <= 0.;
                if player.dead {
                    self.open_containers.remove(&player.uuid);
                    self.runtime
                        .handle_player_death(player.uuid)
                        .map_err(MultiplayerError::Runtime)?;
                }
                events.push(VitalsEvent {
                    player_uuid: player.uuid,
                    entity_id: player.entity_id,
                    health: player.health,
                    food: player.food,
                    saturation: player.saturation,
                    air_ticks: player.air_ticks,
                    exhaustion: player.exhaustion,
                    cause,
                    dead: player.dead,
                    drops: Vec::new(),
                });
            }
        }
        Ok(())
    }

    pub fn mark_dirty(&mut self) {
        self.dirty_since_enqueue = true;
    }

    pub fn world_tick(&self) -> u64 {
        self.world_tick
    }

    pub fn world_time(&self) -> i64 {
        self.world_time
    }

    pub fn day_time(&self) -> i64 {
        self.day_time
    }

    pub fn daylight_frozen(&self) -> bool {
        !self.runtime.rule_bool("advance_time")
    }

    pub fn active_shard_count(&self) -> usize {
        self.shards.len()
    }

    pub fn active_player_count(&self) -> usize {
        self.player_shards.len()
    }

    pub fn yard_policy(&self) -> YardPolicy {
        self.yard_policy
    }

    pub fn resident_memory_bytes(&self) -> usize {
        self.shards
            .values()
            .filter_map(|shard| shard.editor.as_ref())
            .map(ChunkEditor::resident_memory_bytes)
            .sum()
    }

    fn update_save_budget(runtime: &mut WorldRuntime, status: AsyncRegionStatus) {
        runtime.update_save_budget(
            status.last_committed_generation,
            status.committed_bytes,
            status.committed_deltas,
            status.committed_surveys,
            status.validation_error
                == Some(ironleaf_storage::region_checkpoint::RegionCheckpointError::ByteLimit),
        );
    }

    pub fn persistence_status(&self) -> Option<AsyncRegionStatus> {
        self.async_writer
            .as_ref()
            .and_then(|writer| writer.status().ok())
    }

    pub fn ground_items(&self) -> &[StoredRegionGroundItem] {
        &self.base_ground.entries
    }

    pub fn player(&self, uuid: &[u8; 16]) -> Option<&MultiplayerPlayerState> {
        let shard_id = self.player_shards.get(uuid)?;
        let shard = self.shards.get(shard_id)?;
        let slot = *shard.player_slots.get(uuid)?;
        shard.players.get(slot).filter(|p| p.uuid == *uuid)
    }

    pub fn player_by_entity_id(&self, entity_id: i32) -> Option<&MultiplayerPlayerState> {
        let uuid = self.entity_uuids.get(&entity_id)?;
        self.player(uuid)
    }

    pub(crate) fn player_mut(&mut self, uuid: &[u8; 16]) -> Option<&mut MultiplayerPlayerState> {
        let shard_id = self.player_shards.get(uuid).copied()?;
        let shard = self.shards.get_mut(&shard_id)?;
        let slot = *shard.player_slots.get(uuid)?;
        shard.players.get_mut(slot).filter(|p| p.uuid == *uuid)
    }

    pub fn block_at(&self, pos: BlockPos) -> Option<BlockState> {
        let shard_id = RegionShardId::from_block(pos);
        self.shards.get(&shard_id)?.editor.as_ref()?.block(pos).ok()
    }

    /// Admit a player UUID checked against the configured single/multi allowlist.
    pub fn admit_player(
        &mut self,
        uuid: [u8; 16],
    ) -> Result<&MultiplayerPlayerState, MultiplayerError> {
        self.admit_player_at(uuid, None)
    }

    /// Admit a player UUID at an optional starting chunk (defaulting to the
    /// saved `ILRG` state for that UUID, or `(0, 0)` otherwise).
    pub fn admit_player_at(
        &mut self,
        uuid: [u8; 16],
        preferred_chunk: Option<ChunkPos>,
    ) -> Result<&MultiplayerPlayerState, MultiplayerError> {
        let default_name = format!(
            "player-{:02x}{:02x}{:02x}{:02x}",
            uuid[0], uuid[1], uuid[2], uuid[3]
        );
        self.admit_player_with_username(uuid, &default_name, preferred_chunk)
    }

    /// Admit a player UUID with an explicit username and optional starting chunk.
    pub fn admit_player_with_username(
        &mut self,
        uuid: [u8; 16],
        username: &str,
        preferred_chunk: Option<ChunkPos>,
    ) -> Result<&MultiplayerPlayerState, MultiplayerError> {
        if !self.allowlist.contains(&uuid) {
            return Err(MultiplayerAdmissionError::UuidNotAllowed.into());
        }
        if self.player_shards.contains_key(&uuid) {
            return Err(MultiplayerAdmissionError::AlreadyActive.into());
        }
        // Recheck after login. Another admission can take the final slot
        // between the network preflight and this mutation.
        if self.player_shards.len() >= self.max_players || !self.has_player_save_slot(&uuid) {
            return Err(MultiplayerAdmissionError::WorldFull.into());
        }
        if username.is_empty() || username.len() > 16 {
            return Err(MultiplayerError::InvalidIntent(
                "username must be 1..=16 characters",
            ));
        }

        let entity_id = self.next_entity_id;
        self.next_entity_id = self
            .next_entity_id
            .checked_add(1)
            .ok_or(MultiplayerError::Configuration("entity id exhausted"))?;

        let (
            shard_id,
            position,
            actor_position,
            rotation,
            selected_slot,
            health,
            food,
            saturation,
            grounded,
            slots,
            cursor,
            ledger,
        ) = if let Some(saved) = self.saved_players.get(&uuid) {
            // An explicit spawn hint can relocate this UUID. It cannot
            // turn an existing record into a first login.
            let (actor, pos) = if let Some(target) = preferred_chunk {
                let center = RegionShardId::from_chunk(target).center_chunk();
                let actor = BlockPos {
                    x: center.x.saturating_mul(16).saturating_add(8),
                    y: 64,
                    z: center.z.saturating_mul(16).saturating_add(8),
                };
                (
                    actor,
                    [
                        f64::from(actor.x) + 0.5,
                        f64::from(actor.y),
                        f64::from(actor.z) + 0.5,
                    ],
                )
            } else {
                let actor = saved.actor_position;
                (
                    actor,
                    saved.motion.map(|m| m.position).unwrap_or([
                        f64::from(actor.x) + 0.5,
                        f64::from(actor.y),
                        f64::from(actor.z) + 0.5,
                    ]),
                )
            };
            let shard_id = RegionShardId::from_block(actor);
            (
                shard_id,
                pos,
                actor,
                saved.rotation,
                saved.selected_slot,
                saved.health,
                saved.food,
                saved.saturation,
                saved.motion.is_none_or(|m| m.grounded),
                saved.slots,
                saved.cursor,
                saved.ledger,
            )
        } else {
            // Explicit editor hints retain their shard-center contract. A
            // normal first join follows the operator's current world spawn.
            let actor = if let Some(target) = preferred_chunk {
                let center = RegionShardId::from_chunk(target).center_chunk();
                BlockPos {
                    x: center.x.saturating_mul(16).saturating_add(8),
                    y: 64,
                    z: center.z.saturating_mul(16).saturating_add(8),
                }
            } else {
                self.runtime.default_spawn_pos
            };
            let shard_id = RegionShardId::from_block(actor);
            let pos = [
                f64::from(actor.x) + 0.5,
                f64::from(actor.y),
                f64::from(actor.z) + 0.5,
            ];
            (
                shard_id,
                pos,
                actor,
                [0.0, 0.0],
                0,
                DEFAULT_PLAYER_HEALTH,
                DEFAULT_PLAYER_FOOD,
                DEFAULT_PLAYER_SATURATION,
                true,
                self.base_slots,
                self.base_cursor,
                self.starter_ledger,
            )
        };

        let shard = ensure_shard(
            &mut self.shards,
            shard_id,
            self.editor_radius,
            self.world_seed,
        )?;
        shard.add_player(MultiplayerPlayerState {
            uuid,
            entity_id,
            username: username.to_owned(),
            shard: shard_id,
            position,
            velocity: [0.0; 3],
            actor_position,
            rotation,
            selected_slot,
            health,
            food,
            saturation,
            air_ticks: DEFAULT_PLAYER_AIR_TICKS,
            exhaustion: 0.0,
            food_tick_timer: 0,
            head_in_water: false,
            invulnerable: false,
            water_breathing_active: false,
            skip_air_decrement_this_tick: false,
            melee_damage_override: None,
            invulnerable_until_tick: 0,
            fall_start_y: None,
            grounded,
            dead: health <= 0.0,
            slots,
            cursor,
            ledger,
            ticks_stepped: 0,
        });
        self.player_shards.insert(uuid, shard_id);
        self.entity_uuids.insert(entity_id, uuid);
        if self.primary_player_uuid.is_none() {
            self.primary_player_uuid = Some(uuid);
        }
        if let Some(mut v3) = self.saved_players_v3.get(&uuid).cloned() {
            if preferred_chunk.is_some() {
                v3.dimension_key = DimensionId::Overworld.as_str().to_owned();
                v3.position = position;
                v3.velocity = [0.0; 3];
                v3.motion = None;
            }
            let restored = self.runtime.restore_player_v3(&v3, username.to_owned());
            let invulnerable = restored.creative || restored.spectator;
            self.set_player_invulnerable(uuid, invulnerable)?;
        } else {
            let _ = self.runtime.admit_or_get_player(uuid, username.to_owned());
            if let Some(rp) = self.runtime.players.get_mut(&uuid) {
                rp.position = position;
                rp.yaw = rotation[0];
                rp.pitch = rotation[1];
                rp.selected_slot = selected_slot.min(8);
                rp.on_ground = grounded;
                rp.health = health;
                rp.food = u8::try_from(food.clamp(0, 20)).unwrap_or(20);
                rp.saturation = saturation;
                rp.ledger = ledger;
                if rp.slots.iter().all(Option::is_none) {
                    for (i, st) in slots.iter().enumerate() {
                        if let Some(s) = st {
                            let vid = legacy_to_vanilla_item(LegacyItemId(s.item));
                            if vid.is_valid() {
                                let mut rstack = RuntimeItemStack::new(
                                    vid,
                                    u8::try_from(s.count.clamp(1, 99)).unwrap_or(1),
                                );
                                if let Some(w) = s.wear {
                                    rstack.damage = u16::try_from(w.damage).unwrap_or(u16::MAX);
                                }
                                rp.slots[i] = Some(rstack);
                            }
                        }
                    }
                }
                if rp.cursor.is_none()
                    && let Some(c) = cursor
                {
                    let vid = legacy_to_vanilla_item(LegacyItemId(c.item));
                    if vid.is_valid() {
                        let mut rstack = RuntimeItemStack::new(
                            vid,
                            u8::try_from(c.count.clamp(1, 99)).unwrap_or(1),
                        );
                        if let Some(w) = c.wear {
                            rstack.damage = u16::try_from(w.damage).unwrap_or(u16::MAX);
                        }
                        rp.cursor = Some(rstack);
                    }
                }
            }
        }
        self.player(&uuid)
            .ok_or(MultiplayerError::Configuration("admitted player missing"))
    }

    pub fn retire_player(&mut self, uuid: [u8; 16]) -> Result<(), MultiplayerError> {
        let Some(shard_id) = self.player_shards.remove(&uuid) else {
            return Err(MultiplayerAdmissionError::PlayerNotFound.into());
        };
        let removed = if let Some(shard) = self.shards.get_mut(&shard_id) {
            let slot = shard.player_slots.get(&uuid).copied();
            let found = slot.map(|i| shard.remove_player(i));
            shard.dirty = true;
            found
        } else {
            None
        };
        if let Some(removed_player) = removed {
            self.open_containers.remove(&uuid);
            self.entity_uuids.remove(&removed_player.entity_id);
            let record = self.stored_record_from_player(&removed_player);
            if let Some(mut v3) = self.runtime.remove_player(uuid) {
                v3.ledger = record.ledger;
                self.saved_players_v3.insert(uuid, v3);
            }
            self.saved_players.insert(uuid, record);
            self.dirty_since_enqueue = true;
        }
        Ok(())
    }

    pub fn container(&self, pos: BlockPos) -> Option<&WorldContainer> {
        self.containers.get(&pos)
    }

    pub fn container_count(&self) -> usize {
        self.containers.len()
    }

    pub fn place_container(
        &mut self,
        pos: BlockPos,
        kind: StoredContainerKind,
    ) -> Result<(), MultiplayerError> {
        if self.containers.contains_key(&pos) {
            return Err(MultiplayerError::InvalidIntent(
                "container already exists at position",
            ));
        }
        if self.containers.len() >= MAX_REGION_V2_CONTAINERS {
            return Err(MultiplayerError::DeltaLimitExceeded);
        }
        let container = match kind {
            StoredContainerKind::Chest => WorldContainer::Chest {
                slots: [None; CHEST_SLOT_COUNT],
            },
            StoredContainerKind::Furnace => WorldContainer::Furnace {
                burn_time: 0,
                burn_duration: 0,
                cook_time: 0,
                slots: [None; FURNACE_SLOT_COUNT],
            },
        };
        self.containers.insert(pos, container);
        self.legacy_container_dirty.insert(pos);
        self.dirty_since_enqueue = true;
        Ok(())
    }

    /// Seed an unexplored structure chest once at `pos` with deterministic loot slots.
    pub fn place_seeded_chest(
        &mut self,
        pos: BlockPos,
        slots: [Option<StoredStack>; CHEST_SLOT_COUNT],
    ) -> Result<bool, MultiplayerError> {
        if self.containers.contains_key(&pos) {
            return Ok(false);
        }
        if self.containers.len() >= MAX_REGION_V2_CONTAINERS {
            return Err(MultiplayerError::DeltaLimitExceeded);
        }
        self.containers.insert(pos, WorldContainer::Chest { slots });
        self.legacy_container_dirty.insert(pos);
        self.dirty_since_enqueue = true;
        Ok(true)
    }

    pub fn break_container(&mut self, pos: BlockPos) -> Result<Vec<StoredStack>, MultiplayerError> {
        let Some(removed) = self.containers.remove(&pos) else {
            return Ok(Vec::new());
        };
        self.legacy_container_dirty.insert(pos);
        self.open_containers.retain(|_, open_pos| *open_pos != pos);
        let drops: Vec<StoredStack> = match removed {
            WorldContainer::Chest { slots } => slots.into_iter().flatten().collect(),
            WorldContainer::Furnace { slots, .. } => slots.into_iter().flatten().collect(),
        };
        if !drops.is_empty() {
            self.spawn_ground_drops(pos, &drops);
        }
        self.dirty_since_enqueue = true;
        Ok(drops)
    }

    pub fn open_container(
        &mut self,
        uuid: [u8; 16],
        pos: BlockPos,
    ) -> Result<&WorldContainer, MultiplayerError> {
        let player = self
            .player(&uuid)
            .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
        if player.dead {
            return Err(CombatRefusal::PlayerDead.into());
        }
        if !self.containers.contains_key(&pos) {
            return Err(MultiplayerError::InvalidIntent("container not found"));
        }
        self.open_containers.insert(uuid, pos);
        self.containers
            .get(&pos)
            .ok_or(MultiplayerError::InvalidIntent("container not found"))
    }

    pub fn close_container(&mut self, uuid: [u8; 16]) -> Option<BlockPos> {
        self.open_containers.remove(&uuid)
    }

    pub fn open_container_of(&self, uuid: &[u8; 16]) -> Option<BlockPos> {
        self.open_containers.get(uuid).copied()
    }

    pub fn viewers_of(&self, pos: BlockPos) -> Vec<[u8; 16]> {
        self.open_containers
            .iter()
            .filter_map(|(&uuid, &open_pos)| (open_pos == pos).then_some(uuid))
            .collect()
    }

    /// Apply a `mode = 0` (Pickup/Swap) or `mode = 1` (Shift-Click `QuickMove`)
    /// click against an open shared container and the player's 36-slot inventory.
    pub fn click_container_slot(
        &mut self,
        uuid: [u8; 16],
        pos: BlockPos,
        slot_index: usize,
        mode: u8,
        button: u8,
        max_stack: u32,
    ) -> Result<ContainerClickOutcome, MultiplayerError> {
        if max_stack == 0 {
            return Err(MultiplayerError::InvalidIntent(
                "max_stack must be positive",
            ));
        }
        if !matches!(mode, 0 | 1) {
            return Err(MultiplayerError::InvalidIntent(
                "unsupported container click mode",
            ));
        }
        if button > 1 {
            return Err(MultiplayerError::InvalidIntent(
                "unsupported container click button",
            ));
        }
        if let Some(&open_pos) = self.open_containers.get(&uuid)
            && open_pos != pos
        {
            return Err(MultiplayerError::InvalidIntent(
                "player has a different container open",
            ));
        }

        let (mut player_slots, mut cursor) = {
            let player = self
                .player(&uuid)
                .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
            if player.dead {
                return Err(CombatRefusal::PlayerDead.into());
            }
            (player.slots, player.cursor)
        };
        let orig_player_slots = player_slots;
        let orig_cursor = cursor;

        let (container_len, is_furnace, mut container_slots) = {
            let container = self
                .containers
                .get(&pos)
                .ok_or(MultiplayerError::InvalidIntent("container not found"))?;
            match container {
                WorldContainer::Chest { slots } => (CHEST_SLOT_COUNT, false, slots.to_vec()),
                WorldContainer::Furnace { slots, .. } => (FURNACE_SLOT_COUNT, true, slots.to_vec()),
            }
        };
        let total_menu_slots = container_len + 36;
        if slot_index >= total_menu_slots {
            return Err(MultiplayerError::InvalidIntent(
                "container slot index out of range",
            ));
        }
        let orig_container_slots = container_slots.clone();
        let effective_max_stack = max_stack.min(CONTAINER_DEFAULT_MAX_STACK);

        if mode == 0 {
            apply_pickup_click(
                slot_index,
                button,
                is_furnace,
                container_len,
                effective_max_stack,
                &mut container_slots,
                &mut player_slots,
                &mut cursor,
            );
        } else {
            apply_quick_move_click(
                slot_index,
                is_furnace,
                container_len,
                effective_max_stack,
                &self.furnace_rules,
                &mut container_slots,
                &mut player_slots,
            );
        }

        let container_changes: Vec<ContainerSlotChange> = container_slots
            .iter()
            .enumerate()
            .filter_map(|(idx, &after)| {
                (orig_container_slots[idx] != after).then_some(ContainerSlotChange {
                    menu_slot: idx,
                    container_slot: Some(idx),
                    stack: after,
                })
            })
            .collect();

        let player_slot_changes: Vec<PlayerSlotChange> = (0..36)
            .filter_map(|p_idx| {
                let after = player_slots[p_idx];
                (orig_player_slots[p_idx] != after).then_some(PlayerSlotChange {
                    player_slot: p_idx,
                    menu_slot: player_slot_to_menu(p_idx, container_len),
                    stack: after,
                })
            })
            .collect();

        if !container_changes.is_empty() || !player_slot_changes.is_empty() || cursor != orig_cursor
        {
            if let Some(container) = self.containers.get_mut(&pos) {
                match container {
                    WorldContainer::Chest { slots } => {
                        for (dst, &src) in slots.iter_mut().zip(container_slots.iter()) {
                            *dst = src;
                        }
                    }
                    WorldContainer::Furnace {
                        cook_time, slots, ..
                    } => {
                        let input_changed = orig_container_slots[FURNACE_SLOT_INPUT]
                            .map(|s| s.item)
                            != container_slots[FURNACE_SLOT_INPUT].map(|s| s.item);
                        if input_changed {
                            *cook_time = 0;
                        }
                        for (dst, &src) in slots.iter_mut().zip(container_slots.iter()) {
                            *dst = src;
                        }
                    }
                }
            }
            if let Some(player) = self.player_mut(&uuid) {
                player.slots = player_slots;
                player.cursor = cursor;
            }
            self.legacy_container_dirty.insert(pos);
            if let Some(&shard_id) = self.player_shards.get(&uuid)
                && let Some(shard) = self.shards.get_mut(&shard_id)
            {
                shard.dirty = true;
            }
            self.dirty_since_enqueue = true;
        }

        Ok(ContainerClickOutcome {
            position: pos,
            viewers: self.viewers_of(pos),
            container_changes,
            player_slot_changes,
            cursor,
        })
    }

    pub fn set_player_head_in_water(
        &mut self,
        uuid: [u8; 16],
        head_in_water: bool,
    ) -> Result<(), MultiplayerError> {
        let player = self
            .player_mut(&uuid)
            .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
        if player.head_in_water != head_in_water {
            player.head_in_water = head_in_water;
            self.dirty_since_enqueue = true;
        }
        Ok(())
    }

    pub fn set_player_invulnerable(
        &mut self,
        uuid: [u8; 16],
        invulnerable: bool,
    ) -> Result<(), MultiplayerError> {
        let player = self
            .player_mut(&uuid)
            .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
        player.invulnerable = invulnerable;
        Ok(())
    }

    pub fn set_player_position(
        &mut self,
        uuid: [u8; 16],
        position: [f64; 3],
        rotation: [f32; 2],
    ) -> Result<(), MultiplayerError> {
        if !position.iter().all(|v| v.is_finite()) || !rotation.iter().all(|v| v.is_finite()) {
            return Err(MultiplayerError::InvalidIntent(
                "non-finite teleport coords",
            ));
        }
        let player = self
            .player_mut(&uuid)
            .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
        player.position = position;
        player.rotation = rotation;
        player.velocity = [0.0; 3];
        player.fall_start_y = None;
        player.grounded = true;
        player.actor_position = BlockPos {
            x: position[0].floor() as i32,
            y: position[1].floor() as i32,
            z: position[2].floor() as i32,
        };
        self.runtime.update_player_movement(
            uuid,
            position,
            rotation[0],
            rotation[1],
            true,
            None,
            None,
        );
        self.dirty_since_enqueue = true;
        Ok(())
    }

    /// Project one already resolved landing. No second damage calculation.
    pub(crate) fn finish_landing(&mut self, uuid: [u8; 16], before: f32) -> Option<CombatEvent> {
        let health = self.runtime.players.get(&uuid)?.health;
        if health >= before {
            return None;
        }
        let damage = before - health;
        let keep = self.runtime.keep_inventory();
        let until = self.world_tick.saturating_add(PVP_IFRAME_TICKS);
        self.sync_runtime_player_vitals_to_coordinator(uuid);
        let p = self.player_mut(&uuid)?;
        p.invulnerable_until_tick = until;
        let id = p.entity_id;
        if health <= 0.0 {
            let drops = if keep {
                Vec::new()
            } else {
                drain_player_drops(p)
            };
            self.open_containers.remove(&uuid);
            let _ = self.runtime.handle_player_death(uuid);
            Some(CombatEvent::Death {
                victim_uuid: uuid,
                victim_entity_id: id,
                attacker_uuid: None,
                damage,
                knockback: [0.; 3],
                drops,
                source: DamageKind::Fall,
            })
        } else {
            Some(CombatEvent::Damage {
                victim_uuid: uuid,
                victim_entity_id: id,
                attacker_uuid: None,
                damage,
                remaining_health: health,
                knockback: [0.; 3],
                source: DamageKind::Fall,
            })
        }
    }

    pub fn set_player_health_dead(
        &mut self,
        uuid: [u8; 16],
        health: f32,
    ) -> Result<(), MultiplayerError> {
        let player = self
            .player_mut(&uuid)
            .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
        player.health = health.max(0.0);
        if player.health <= 0.0 {
            player.dead = true;
            self.open_containers.remove(&uuid);
            let _ = self.runtime.handle_player_death(uuid);
        } else if let Some(rp) = self.runtime.players.get_mut(&uuid) {
            rp.health = health;
        }
        self.dirty_since_enqueue = true;
        Ok(())
    }

    pub fn add_player_exhaustion(
        &mut self,
        uuid: [u8; 16],
        amount: f32,
    ) -> Result<(), MultiplayerError> {
        if !amount.is_finite() || amount < 0.0 {
            return Err(MultiplayerError::InvalidIntent("invalid exhaustion amount"));
        }
        let player = self
            .player_mut(&uuid)
            .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
        if player.dead {
            return Err(CombatRefusal::PlayerDead.into());
        }
        player.exhaustion = (player.exhaustion + amount).min(FOOD_MAX_EXHAUSTION);
        if self.editor_radius.is_none()
            && let Some(rp) = self.runtime.players.get_mut(&uuid)
        {
            rp.exhaustion = (rp.exhaustion + amount).min(FOOD_MAX_EXHAUSTION);
        }
        self.dirty_since_enqueue = true;
        Ok(())
    }

    pub fn set_player_melee_damage_override(
        &mut self,
        uuid: [u8; 16],
        damage: Option<f32>,
    ) -> Result<(), MultiplayerError> {
        if let Some(d) = damage
            && (!d.is_finite() || d < 0.0)
        {
            return Err(MultiplayerError::InvalidIntent(
                "invalid melee damage override",
            ));
        }
        let player = self
            .player_mut(&uuid)
            .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
        player.melee_damage_override = damage;
        Ok(())
    }

    /// Consume one food item (e.g. `APPLE_ITEM`) from the player's held slot.
    pub fn eat_held_food(&mut self, uuid: [u8; 16]) -> Result<VitalsEvent, MultiplayerError> {
        let food_table = &self.food_table;
        let (entity_id, health, food, saturation, air_ticks, exhaustion, updated_slot) = {
            let shard_id = *self
                .player_shards
                .get(&uuid)
                .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
            let shard = self
                .shards
                .get_mut(&shard_id)
                .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
            let player = shard
                .players
                .iter_mut()
                .find(|p| p.uuid == uuid)
                .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
            if player.dead {
                return Err(CombatRefusal::PlayerDead.into());
            }
            if player.food >= DEFAULT_PLAYER_FOOD {
                return Err(MultiplayerError::InvalidIntent("player is not hungry"));
            }
            let slot_idx = usize::from(player.selected_slot);
            let Some(mut held) = player.slots.get(slot_idx).copied().flatten() else {
                return Err(MultiplayerError::InvalidIntent("held slot is empty"));
            };
            let Some(&(nutrition, sat_gain)) = food_table.get(&held.item) else {
                return Err(MultiplayerError::InvalidIntent("held item is not edible"));
            };
            if held.count <= 1 {
                player.slots[slot_idx] = None;
            } else {
                held.count -= 1;
                player.slots[slot_idx] = Some(held);
            }
            player.food = (player.food + nutrition).clamp(0, DEFAULT_PLAYER_FOOD);
            player.saturation = (player.saturation + sat_gain).clamp(0.0, player.food as f32);
            shard.dirty = true;
            let updated_slot = player.slots[slot_idx];
            (
                player.entity_id,
                player.health,
                player.food,
                player.saturation,
                player.air_ticks,
                player.exhaustion,
                updated_slot,
            )
        };
        let selected_slot_idx =
            usize::from(self.player(&uuid).map_or(0, |p| p.selected_slot.min(8)));
        if let Some(rp) = self.runtime.players.get_mut(&uuid) {
            rp.slots[selected_slot_idx] = updated_slot.and_then(legacy_stored_to_runtime_stack);
            rp.food = u8::try_from(food.clamp(0, 20)).unwrap_or(20);
            rp.saturation = saturation;
        }
        self.dirty_since_enqueue = true;
        Ok(VitalsEvent {
            player_uuid: uuid,
            entity_id,
            health,
            food,
            saturation,
            air_ticks,
            exhaustion,
            cause: VitalsCause::Eat,
            dead: false,
            drops: Vec::new(),
        })
    }

    /// Validate both call paths before touching a cooldown, shield or item.
    /// The runtime tracks mob hits and the coordinator tracks peer hits.
    pub(crate) fn check_pvp_attack(
        &self,
        attacker_uuid: [u8; 16],
        target_entity_id: i32,
    ) -> Result<(&MultiplayerPlayerState, &MultiplayerPlayerState), CombatRefusal> {
        let attacker = self
            .player(&attacker_uuid)
            .ok_or(CombatRefusal::AttackerNotFound)?;
        let source = self
            .runtime
            .players
            .get(&attacker_uuid)
            .ok_or(CombatRefusal::AttackerNotFound)?;
        if attacker.dead || source.health <= 0. {
            return Err(CombatRefusal::AttackerDead);
        }
        let target = self
            .player_by_entity_id(target_entity_id)
            .ok_or(CombatRefusal::TargetNotFound)?;
        if target.uuid == attacker_uuid {
            return Err(CombatRefusal::SelfAttack);
        }
        let defender = self
            .runtime
            .players
            .get(&target.uuid)
            .ok_or(CombatRefusal::TargetNotFound)?;
        if target.dead || defender.health <= 0. {
            return Err(CombatRefusal::TargetDead);
        }
        let dx = target.position[0] - attacker.position[0];
        let dy = target.position[1] - attacker.position[1];
        let dz = target.position[2] - attacker.position[2];
        let distance_sq = dx * dx + dy * dy + dz * dz;
        if source.dimension != defender.dimension
            || !distance_sq.is_finite()
            || distance_sq > PVP_REACH_BLOCKS * PVP_REACH_BLOCKS
        {
            return Err(CombatRefusal::OutOfReach);
        }
        if source.spectator
            || target.invulnerable
            || self.world_tick < target.invulnerable_until_tick
            || !self.runtime.can_receive_player_melee(target.uuid)
        {
            return Err(CombatRefusal::Invulnerable);
        }
        Ok((attacker, target))
    }

    /// Authoritative melee PvP attack validated by reach (`<= 4.0` blocks),
    /// alive status, and 10-tick invulnerability frames.
    pub fn apply_pvp_attack(
        &mut self,
        attacker_uuid: [u8; 16],
        target_entity_id: i32,
    ) -> Result<CombatEvent, MultiplayerError> {
        self.apply_pvp_attack_with_damage(attacker_uuid, target_entity_id, None)
    }

    /// Authoritative melee PvP attack with optional `melee_damage_override`.
    pub fn apply_pvp_attack_with_damage(
        &mut self,
        attacker_uuid: [u8; 16],
        target_entity_id: i32,
        melee_damage_override: Option<f32>,
    ) -> Result<CombatEvent, MultiplayerError> {
        self.commit_pvp_attack(attacker_uuid, target_entity_id, melee_damage_override, None)
    }

    pub(crate) fn commit_pvp_attack(
        &mut self,
        attacker_uuid: [u8; 16],
        target_entity_id: i32,
        melee_damage_override: Option<f32>,
        armor_impact: Option<f32>,
    ) -> Result<CombatEvent, MultiplayerError> {
        if let Some(dmg) = melee_damage_override
            && (!dmg.is_finite() || dmg < 0.0)
        {
            return Err(MultiplayerError::InvalidIntent(
                "invalid melee damage override",
            ));
        }
        let (attacker, target) = self.check_pvp_attack(attacker_uuid, target_entity_id)?;
        let target_uuid = target.uuid;
        let damage = match melee_damage_override.or(attacker.melee_damage_override) {
            Some(override_dmg) => override_dmg,
            None => melee_damage_for_item(
                attacker
                    .slots
                    .get(usize::from(attacker.selected_slot))
                    .copied()
                    .flatten(),
            ),
        };
        let knockback =
            compute_knockback_vector(attacker.position, attacker.rotation, target.position);
        let invuln_until = self.world_tick.saturating_add(PVP_IFRAME_TICKS);

        let keep_inv = self.runtime.keep_inventory();
        let health = self
            .runtime
            .apply_resolved_melee(target_uuid, damage, armor_impact.unwrap_or(damage))
            .map_err(MultiplayerError::Runtime)?;
        let (remaining_health, died, drops) = {
            let target_mut = self
                .player_mut(&target_uuid)
                .ok_or(CombatRefusal::TargetNotFound)?;
            target_mut.health = health;
            target_mut.invulnerable_until_tick = invuln_until;
            target_mut.velocity = knockback;
            let died = target_mut.health <= 0.0;
            let drops = if died {
                target_mut.dead = true;
                if keep_inv {
                    Vec::new()
                } else {
                    drain_player_drops(target_mut)
                }
            } else {
                Vec::new()
            };
            (target_mut.health, died, drops)
        };
        if let Some(&shard_id) = self.player_shards.get(&target_uuid)
            && let Some(shard) = self.shards.get_mut(&shard_id)
        {
            shard.dirty = true;
        }
        self.dirty_since_enqueue = true;

        if died {
            self.open_containers.remove(&target_uuid);
            // The event is a legacy projection. Only the runtime owns the
            // actual inventory, its components and its death drops.
            let _ = self.runtime.handle_player_death(target_uuid);
            Ok(CombatEvent::Death {
                victim_uuid: target_uuid,
                victim_entity_id: target_entity_id,
                attacker_uuid: Some(attacker_uuid),
                damage,
                knockback,
                drops,
                source: DamageKind::Melee,
            })
        } else {
            Ok(CombatEvent::Damage {
                victim_uuid: target_uuid,
                victim_entity_id: target_entity_id,
                attacker_uuid: Some(attacker_uuid),
                damage,
                remaining_health,
                knockback,
                source: DamageKind::Melee,
            })
        }
    }

    /// Authoritative player melee hit on a shard mob (`<= 4.0` reach, 10t
    /// i-frames, knockback, passive panic, and deterministic death drops).
    pub fn apply_player_attack_mob(
        &mut self,
        attacker_uuid: [u8; 16],
        mob_entity_id: i32,
        damage_override: Option<f32>,
    ) -> Result<MobAttackOutcome, MultiplayerError> {
        if let Some(dmg) = damage_override
            && (!dmg.is_finite() || dmg < 0.0)
        {
            return Err(MultiplayerError::InvalidIntent(
                "invalid melee damage override",
            ));
        }
        let attacker = self
            .player(&attacker_uuid)
            .ok_or(CombatRefusal::AttackerNotFound)?
            .clone();
        if attacker.dead {
            return Err(CombatRefusal::AttackerDead.into());
        }

        let (target_shard_id, mob_idx, mob_pos, invuln_until) = self
            .shards
            .iter()
            .find_map(|(&shard_id, shard)| {
                shard
                    .mobs
                    .iter()
                    .position(|mob| mob.entity_id == mob_entity_id)
                    .map(|idx| {
                        (
                            shard_id,
                            idx,
                            shard.mobs[idx].position,
                            shard.mobs[idx].invulnerable_until_tick,
                        )
                    })
            })
            .ok_or(CombatRefusal::TargetNotFound)?;

        let dx = mob_pos[0] - attacker.position[0];
        let dy = mob_pos[1] - attacker.position[1];
        let dz = mob_pos[2] - attacker.position[2];
        if dx * dx + dy * dy + dz * dz > PVP_REACH_BLOCKS * PVP_REACH_BLOCKS {
            return Err(CombatRefusal::OutOfReach.into());
        }
        if self.world_tick < invuln_until {
            return Err(CombatRefusal::Invulnerable.into());
        }

        let damage = match damage_override.or(attacker.melee_damage_override) {
            Some(override_dmg) => override_dmg,
            None => melee_damage_for_item(
                attacker
                    .slots
                    .get(usize::from(attacker.selected_slot))
                    .copied()
                    .flatten(),
            ),
        };

        let world_tick = self.world_tick;
        let hit_result = {
            let shard = self
                .shards
                .get_mut(&target_shard_id)
                .ok_or(CombatRefusal::TargetNotFound)?;
            let Some(mob) = shard.mobs.get_mut(mob_idx) else {
                return Err(CombatRefusal::TargetNotFound.into());
            };
            let hit = apply_mob_hit(mob, attacker.position, damage, world_tick)
                .ok_or(CombatRefusal::Invulnerable)?;
            let kind = mob.kind;
            let drops = if hit.died {
                let d = self
                    .mob_drop_table
                    .drops_for(kind, mob_entity_id, world_tick);
                let _ = shard.mobs.remove(mob_idx);
                d
            } else {
                Vec::new()
            };
            (hit, kind, drops)
        };

        let (hit, kind, drops) = hit_result;
        if hit.died && !drops.is_empty() {
            let drop_pos = BlockPos {
                x: mob_pos[0].floor() as i32,
                y: mob_pos[1].floor() as i32,
                z: mob_pos[2].floor() as i32,
            };
            self.spawn_ground_drops(drop_pos, &drops);
        }
        self.dirty_since_enqueue = true;

        Ok(MobAttackOutcome {
            entity_id: mob_entity_id,
            kind,
            damage: hit.damage,
            remaining_health: hit.remaining_health,
            knockback: hit.knockback,
            died: hit.died,
            drops,
        })
    }

    /// Respawn a dead player back at bed/anchor or world spawn via [`WorldRuntime::respawn_player`].
    pub fn respawn_player(
        &mut self,
        uuid: [u8; 16],
    ) -> Result<&MultiplayerPlayerState, MultiplayerError> {
        let current_shard_id = *self
            .player_shards
            .get(&uuid)
            .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;

        let mut player = {
            let shard = self
                .shards
                .get_mut(&current_shard_id)
                .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
            let idx = shard
                .players
                .iter()
                .position(|p| p.uuid == uuid)
                .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
            if !shard.players[idx].dead {
                return Err(CombatRefusal::NotDead.into());
            }
            shard.dirty = true;
            shard.remove_player(idx)
        };

        let rt_info = self
            .runtime
            .respawn_player(uuid)
            .map_err(|_| MultiplayerAdmissionError::PlayerNotFound)?;
        let spawn_pos = rt_info.position;
        let spawn_actor = BlockPos {
            x: spawn_pos[0].floor() as i32,
            y: spawn_pos[1].floor() as i32,
            z: spawn_pos[2].floor() as i32,
        };
        let spawn_shard_id = if rt_info.dimension == DimensionId::Overworld {
            RegionShardId::from_block(spawn_actor)
        } else {
            RegionShardId { rx: 0, rz: 0 }
        };
        let _ = ensure_shard(
            &mut self.shards,
            spawn_shard_id,
            self.editor_radius,
            self.world_seed,
        )?;

        player.dead = false;
        player.health = rt_info.health;
        player.food = i32::from(rt_info.food);
        player.saturation = rt_info.saturation;
        player.air_ticks = DEFAULT_PLAYER_AIR_TICKS;
        player.exhaustion = 0.0;
        player.food_tick_timer = 0;
        player.head_in_water = false;
        player.fall_start_y = None;
        player.grounded = true;
        player.velocity = [0.0; 3];
        player.rotation = [rt_info.yaw, rt_info.pitch];
        player.invulnerable_until_tick = self.world_tick.saturating_add(PVP_IFRAME_TICKS);
        player.actor_position = spawn_actor;
        player.position = spawn_pos;
        player.shard = spawn_shard_id;
        if !self.runtime.keep_inventory() {
            player.slots = [None; REGION_INVENTORY_SLOTS];
            player.cursor = None;
        }
        self.open_containers.remove(&uuid);

        if let Some(dest) = self.shards.get_mut(&spawn_shard_id) {
            dest.dirty = true;
            dest.add_player(player);
        }
        self.player_shards.insert(uuid, spawn_shard_id);
        self.dirty_since_enqueue = true;
        self.player(&uuid)
            .ok_or(MultiplayerError::Configuration("respawned player missing"))
    }

    /// Execute `/list` or `/time` commands cleanly against the coordinator state.
    pub fn handle_command(
        &mut self,
        caller_uuid: [u8; 16],
        raw_command: &str,
    ) -> Result<String, MultiplayerError> {
        if !self.player_shards.contains_key(&caller_uuid) {
            return Err(MultiplayerAdmissionError::PlayerNotFound.into());
        }
        let trimmed = raw_command.trim().trim_start_matches('/');
        let mut parts = trimmed.split_whitespace();
        let Some(cmd) = parts.next() else {
            return Err(MultiplayerError::InvalidIntent("empty command"));
        };
        match cmd {
            "list" => {
                if parts.next().is_some() {
                    return Err(MultiplayerError::InvalidIntent(
                        "unexpected arguments for /list",
                    ));
                }
                let mut names: Vec<(i32, String)> = self
                    .shards
                    .values()
                    .flat_map(|shard| shard.players.iter())
                    .map(|player| (player.entity_id, player.username.clone()))
                    .collect();
                names.sort_by_key(|(entity_id, _)| *entity_id);
                let joined = names
                    .iter()
                    .map(|(_, name)| name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                Ok(format!(
                    "There are {} of a max of {} players online: {}",
                    names.len(),
                    self.max_players,
                    joined
                ))
            }
            "time" => match parts.next() {
                None => Ok(format!(
                    "The time is {} (world_time={})",
                    self.day_time, self.world_time
                )),
                Some("query") => match parts.next() {
                    None => Ok(format!(
                        "The time is {} (world_time={})",
                        self.day_time, self.world_time
                    )),
                    Some("daytime") | Some("day") if parts.next().is_none() => {
                        Ok(format!("The time is {}", self.day_time.rem_euclid(24_000)))
                    }
                    Some("gametime") if parts.next().is_none() => {
                        Ok(format!("The time is {}", self.world_time))
                    }
                    _ => Err(MultiplayerError::InvalidIntent("invalid /time query")),
                },
                Some("set") => {
                    let Some(arg) = parts.next() else {
                        return Err(MultiplayerError::InvalidIntent("missing /time set value"));
                    };
                    if parts.next().is_some() {
                        return Err(MultiplayerError::InvalidIntent(
                            "unexpected arguments for /time set",
                        ));
                    }
                    let next_time = match arg {
                        "day" => 1_000,
                        "noon" => 6_000,
                        "sunset" => 12_000,
                        "night" => 13_000,
                        "midnight" => 18_000,
                        num => num
                            .parse::<i64>()
                            .ok()
                            .filter(|&v| v >= 0)
                            .map(|v| v % 24_000)
                            .ok_or(MultiplayerError::InvalidIntent("invalid /time set value"))?,
                    };
                    self.day_time = next_time;
                    self.runtime.day_time = self.day_time.max(0) as u64;
                    self.dirty_since_enqueue = true;
                    Ok(format!("Set the time to {}", self.day_time))
                }
                Some("add") => {
                    let Some(arg) = parts.next() else {
                        return Err(MultiplayerError::InvalidIntent("missing /time add value"));
                    };
                    if parts.next().is_some() {
                        return Err(MultiplayerError::InvalidIntent(
                            "unexpected arguments for /time add",
                        ));
                    }
                    let delta = arg
                        .parse::<i64>()
                        .ok()
                        .filter(|&v| v >= 0)
                        .ok_or(MultiplayerError::InvalidIntent("invalid /time add value"))?;
                    self.day_time =
                        (self.day_time.rem_euclid(24_000).saturating_add(delta)) % 24_000;
                    self.runtime.day_time = self.day_time.max(0) as u64;
                    self.dirty_since_enqueue = true;
                    Ok(format!("Set the time to {}", self.day_time))
                }
                Some("freeze") if parts.next().is_none() => {
                    self.runtime
                        .set_gamerule("advance_time", "false")
                        .map_err(|_| MultiplayerError::Configuration("advance_time unavailable"))?;
                    self.dirty_since_enqueue = true;
                    Ok(format!("Daylight cycle frozen at {}", self.day_time))
                }
                Some("resume") if parts.next().is_none() => {
                    self.runtime
                        .set_gamerule("advance_time", "true")
                        .map_err(|_| MultiplayerError::Configuration("advance_time unavailable"))?;
                    self.dirty_since_enqueue = true;
                    Ok(format!("Daylight cycle resumed at {}", self.day_time))
                }
                _ => Err(MultiplayerError::InvalidIntent("invalid /time subcommand")),
            },
            _ => Err(MultiplayerError::InvalidIntent("unsupported command")),
        }
    }

    fn spawn_ground_drops(&mut self, pos: BlockPos, drops: &[StoredStack]) {
        // Streaming containers already emit their contents from the
        // runtime. Legacy editors produce genuine container and mob drops.
        if self.editor_radius.is_none() {
            return;
        }
        let tick = self.world_tick;
        for &stack in drops {
            if let Some(runtime_stack) = legacy_stored_to_runtime_stack(stack) {
                let at = [
                    f64::from(pos.x) + 0.5,
                    f64::from(pos.y) + 0.25,
                    f64::from(pos.z) + 0.5,
                ];
                let _ =
                    self.runtime
                        .spawn_item_stack_entity(DimensionId::Overworld, at, runtime_stack);
            }
            if self.base_ground.entries.len() >= MAX_REGION_GROUND_ITEMS {
                continue;
            }
            let id = self.base_ground.next_id;
            self.base_ground.next_id = self.base_ground.next_id.saturating_add(1);
            self.base_ground.revision = self.base_ground.revision.saturating_add(1);
            self.base_ground.tick = tick;
            self.base_ground.entries.push(StoredRegionGroundItem {
                id,
                position: pos,
                stack,
                available_at: tick,
            });
        }
    }

    /// Step active regions in order. Standalone regions with local simulation
    /// work can run in parallel before their results are reconciled.
    pub fn step_tick(
        &mut self,
        intents: &[PlayerTickIntent],
    ) -> Result<MultiplayerTickReport, MultiplayerError> {
        self.step_tick_with_vitals(intents, &[])
    }

    /// Execute one simulation tick with optional per-player vitals intents
    /// (`head_in_water`, `exhaustion_delta`), active furnace smelting, and
    /// vitals progression.
    pub fn step_tick_with_vitals(
        &mut self,
        intents: &[PlayerTickIntent],
        vitals_intents: &[PlayerVitalsIntent],
    ) -> Result<MultiplayerTickReport, MultiplayerError> {
        if let Some(ref writer) = self.async_writer {
            writer.poll_fatal_error()?;
            Self::update_save_budget(&mut self.runtime, writer.status()?);
        }

        if self.editor_radius.is_some() {
            self.runtime
                .preflight_batch(
                    DimensionId::Overworld,
                    intents
                        .iter()
                        .filter_map(|intent| intent.action.map(PlayerBlockAction::runtime_change)),
                )
                .map_err(|e| MultiplayerError::Runtime(e.into()))?;
        }

        for v in vitals_intents {
            if !v.exhaustion_delta.is_finite() || v.exhaustion_delta < 0.0 {
                return Err(MultiplayerError::InvalidIntent("invalid exhaustion delta"));
            }
            let player = self
                .player_mut(&v.player_uuid)
                .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
            if player.dead {
                return Err(CombatRefusal::PlayerDead.into());
            }
            if let Some(in_water) = v.head_in_water {
                player.head_in_water = in_water;
            }
            if v.exhaustion_delta > 0.0 {
                self.add_player_exhaustion(v.player_uuid, v.exhaustion_delta)?;
            }
        }

        let mut intents_by_shard: BTreeMap<RegionShardId, Vec<PlayerTickIntent>> = BTreeMap::new();
        let mut motion = BTreeMap::new();
        for &intent in intents {
            let Some(&shard_id) = self.player_shards.get(&intent.player_uuid) else {
                return Err(MultiplayerAdmissionError::PlayerNotFound.into());
            };
            if let Some(pos) = intent.move_to
                && !pos.iter().all(|v| v.is_finite())
            {
                return Err(MultiplayerError::InvalidIntent(
                    "player move position must be finite",
                ));
            }
            if let Some(rot) = intent.rotation
                && (!rot.iter().all(|v| v.is_finite()) || !(-90.0..=90.0).contains(&rot[1]))
            {
                return Err(MultiplayerError::InvalidIntent(
                    "player rotation out of valid range",
                ));
            }
            if let Some(slot) = intent.selected_slot
                && slot >= 9
            {
                return Err(MultiplayerError::InvalidIntent(
                    "selected hotbar slot out of range",
                ));
            }
            // A look-only or ground-only packet can follow a move in the same
            // tick. Merge fields in packet order instead of filling each gap
            // from a stale copy of the player at the start of the tick.
            if (intent.move_to.is_some() || intent.rotation.is_some() || intent.grounded.is_some())
                && let Some(p) = self.runtime.players.get(&intent.player_uuid)
            {
                let (pos, rot, ground) = motion.entry(intent.player_uuid).or_insert((
                    p.position,
                    [p.yaw, p.pitch],
                    p.on_ground,
                ));
                *pos = intent.move_to.unwrap_or(*pos);
                *rot = intent.rotation.unwrap_or(*rot);
                *ground = intent.grounded.unwrap_or(*ground);
            }
            if let Some(slot) = intent.selected_slot
                && let Some(rp) = self.runtime.players.get_mut(&intent.player_uuid)
            {
                rp.selected_slot = slot;
            }
            intents_by_shard.entry(shard_id).or_default().push(intent);
        }
        // The socket path already applied validated motion, including pose
        // and fall distance. Only synchronize outstanding coordinator moves.
        for (uuid, (pos, rot, ground)) in motion {
            if self
                .runtime
                .players
                .get(&uuid)
                .is_some_and(|p| (p.position, [p.yaw, p.pitch], p.on_ground) != (pos, rot, ground))
            {
                self.runtime
                    .update_player_movement(uuid, pos, rot[0], rot[1], ground, None, None);
            }
        }

        let natural_regeneration = self.natural_regeneration();
        let tick_for_breath = self.world_tick;
        for shard in self.shards.values_mut() {
            for player in &mut shard.players {
                if player.dead {
                    continue;
                }
                let rp = self.runtime.players.get(&player.uuid);
                let has_water_breathing = rp.is_some_and(|r| {
                    r.effects
                        .has(ironleaf_sim::combat_effects::EffectId::WATER_BREATHING)
                        || r.effects
                            .has(ironleaf_sim::combat_effects::EffectId::CONDUIT_POWER)
                });
                let respiration_lvl = rp.and_then(|r| r.slots[39].as_ref()).map_or(0, |s| {
                    s.enchantments()
                        .into_iter()
                        .find(|&(id, _)| {
                            id == ironleaf_sim::combat_effects::EnchantmentId::RESPIRATION
                        })
                        .map_or(0, |(_, lvl)| lvl)
                });
                let eye_h = rp.map_or(PLAYER_EYE_HEIGHT, |r| {
                    if r.crouching { 1.27 } else { PLAYER_EYE_HEIGHT }
                });
                let eye_pos = BlockPos {
                    x: player.position[0].floor() as i32,
                    y: (player.position[1] + eye_h).floor() as i32,
                    z: player.position[2].floor() as i32,
                };
                let in_bubble_column = rp.is_some_and(|r| {
                    self.runtime
                        .get_block(r.dimension, eye_pos)
                        .is_ok_and(|vs| {
                            ironleaf_model::blocks::state_to_block(vs)
                                .and_then(ironleaf_model::blocks::block_meta)
                                .is_some_and(|m| m.name == "bubble_column")
                        })
                });
                player.water_breathing_active =
                    player.invulnerable || has_water_breathing || in_bubble_column;
                let seed = tick_for_breath
                    ^ u64::from(player.entity_id as u32).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let roll = (splitmix64(seed) as f64) / (u64::MAX as f64);
                player.skip_air_decrement_this_tick =
                    respiration_lvl > 0 && roll >= 1.0 / (f64::from(respiration_lvl) + 1.0);
                if self.editor_radius.is_none()
                    && let Some(rp) = self.runtime.players.get_mut(&player.uuid)
                {
                    let air = if player.water_breathing_active || !player.head_in_water {
                        AirChange::Refill
                    } else if player.skip_air_decrement_this_tick {
                        AirChange::Hold
                    } else {
                        AirChange::Drain
                    };
                    rp.prepare_survival_tick(air, natural_regeneration);
                }
            }
        }
        let mut shard_refs: Vec<&mut RegionShard> = self.shards.values_mut().collect();
        let shard_count = shard_refs.len();
        // WorldRuntime owns blocks and entities on the socket path. For
        // player-only regions, creating and joining threads every 50 ms
        // costs more than stepping the players on the tick thread.
        let players_only = shard_refs
            .iter()
            .all(|shard| shard.editor.is_none() && shard.mobs.is_empty());
        let worker_threads = if shard_count <= 1 || players_only {
            1
        } else {
            thread::available_parallelism().map_or(1, |n| n.get().min(shard_count))
        };
        let batch_size = shard_count.div_ceil(worker_threads).max(1);

        let current_tick = self.world_tick;
        let current_day_time = self.day_time;
        let keep_inventory = self.runtime.keep_inventory();
        let mob_drop_table = &self.mob_drop_table;
        let step = |shard: &mut RegionShard| {
            let intents = intents_by_shard
                .get(&shard.shard_id)
                .map_or(&[][..], Vec::as_slice);
            step_single_shard(
                shard,
                intents,
                current_tick,
                current_day_time,
                natural_regeneration,
                keep_inventory,
                mob_drop_table,
            )
        };
        let scoped_results: Vec<Result<ShardStepOutcome, MultiplayerError>> = if worker_threads == 1
        {
            shard_refs.into_iter().map(step).collect()
        } else {
            thread::scope(|scope| {
                let mut handles = Vec::with_capacity(worker_threads);
                for chunk in shard_refs.chunks_mut(batch_size) {
                    handles.push(scope.spawn(move || {
                        chunk
                            .iter_mut()
                            .map(|shard| step(shard))
                            .collect::<Vec<_>>()
                    }));
                }
                let mut combined = Vec::with_capacity(shard_count);
                for handle in handles {
                    match handle.join() {
                        Ok(items) => combined.extend(items),
                        Err(_) => {
                            combined.push(Err(MultiplayerError::Storage(
                                AsyncRegionError::WorkerPanicked,
                            )));
                        }
                    }
                }
                combined
            })
        };

        let mut shard_reports = Vec::with_capacity(scoped_results.len());
        let mut migrations = Vec::new();
        let mut migrated_mobs = Vec::new();
        let mut combat_events = Vec::new();
        let mut landings = Vec::new();
        let mut vitals_events = Vec::new();
        let mut mob_events = Vec::new();
        let mut broken_positions = Vec::new();
        let mut dead_player_uuids = Vec::new();
        let mut pending_ground_drops = Vec::new();
        let mut total_broken_delta = 0_u64;
        let mut total_placed_delta = 0_u64;
        for item in scoped_results {
            let outcome = item?;
            total_broken_delta =
                total_broken_delta.saturating_add(outcome.delta_budget.broken_delta);
            total_placed_delta =
                total_placed_delta.saturating_add(outcome.delta_budget.placed_delta);
            if outcome.report.edits_applied > 0
                || outcome.report.player_state_updated > 0
                || !outcome.vitals_events.is_empty()
            {
                self.dirty_since_enqueue = true;
            }
            shard_reports.push(outcome.report);
            migrations.extend(outcome.migrated);
            migrated_mobs.extend(outcome.migrated_mobs);
            landings.extend(outcome.landings);
            vitals_events.extend(outcome.vitals_events);
            mob_events.extend(outcome.mob_events);
            broken_positions.extend(outcome.broken_positions);
            dead_player_uuids.extend(outcome.dead_player_uuids);
            pending_ground_drops.extend(outcome.ground_drops);
        }
        for uuid in dead_player_uuids {
            self.open_containers.remove(&uuid);
            let _ = self.runtime.handle_player_death(uuid);
        }
        for action in intents.iter().filter_map(|intent| intent.action) {
            let (pos, replacement) = action.runtime_change();
            self.runtime
                .set_block(DimensionId::Overworld, pos, replacement)
                .map_err(MultiplayerError::Runtime)?;
        }
        for (pos, drops) in pending_ground_drops {
            self.spawn_ground_drops(pos, &drops);
        }
        if !self.containers.is_empty() {
            for pos in broken_positions {
                let _ = self.break_container(pos)?;
            }
        }
        let mut container_events = Vec::new();
        for (&pos, container) in &mut self.containers {
            if let Some(event) = tick_single_furnace(pos, container, &self.furnace_rules) {
                if event.lit_changed.is_some()
                    || !event.slots_changed.is_empty()
                    || event.burn_time > 0
                    || event.cook_time > 0
                {
                    self.dirty_since_enqueue = true;
                }
                container_events.push(event);
            }
        }

        if total_broken_delta > 0 {
            self.base_ledger.destroyed_material = self
                .base_ledger
                .destroyed_material
                .saturating_add(total_broken_delta);
        }
        if total_placed_delta > 0 {
            if self.base_ledger.destroyed_material >= total_placed_delta {
                self.base_ledger.destroyed_material -= total_placed_delta;
            } else {
                let overflow = total_placed_delta - self.base_ledger.destroyed_material;
                self.base_ledger.destroyed_material = 0;
                self.base_ledger.material_budget =
                    self.base_ledger.material_budget.saturating_add(overflow);
            }
        }

        let players_migrated = migrations.len();
        for (mut player, dest_shard_id) in migrations {
            player.shard = dest_shard_id;
            let dest = ensure_shard(
                &mut self.shards,
                dest_shard_id,
                self.editor_radius,
                self.world_seed,
            )?;
            dest.dirty = true;
            self.player_shards.insert(player.uuid, dest_shard_id);
            dest.add_player(player);
            self.dirty_since_enqueue = true;
        }
        for (uuid, distance) in landings {
            let before = self.runtime.players.get(&uuid).map_or(0., |p| p.health);
            self.runtime
                .apply_landing(uuid, distance)
                .map_err(MultiplayerError::Runtime)?;
            if let Some(event) = self.finish_landing(uuid, before) {
                combat_events.push(event);
            }
        }
        if self.editor_radius.is_none() {
            // A traversed socket region has no independent block or mob
            // state. Keep the shard list bounded by the active sessions.
            self.shards
                .retain(|_, shard| !shard.players.is_empty() || !shard.mobs.is_empty());
        }
        for (mob, dest_shard_id) in migrated_mobs {
            if let Some(dest) = self.shards.get_mut(&dest_shard_id)
                && !dest.players.is_empty()
            {
                dest.mobs.push(mob);
            } else {
                mob_events.push(MobTickEvent::Despawned {
                    entity_id: mob.entity_id,
                });
            }
        }
        if self.mob_spawning_enabled {
            self.spawn_shard_mobs(&mut mob_events)?;
        }

        self.world_tick = self.world_tick.saturating_add(1);
        self.world_time = self.world_time.saturating_add(1);
        let frozen_day_time = self.day_time;
        self.runtime
            .step_tick()
            .map_err(MultiplayerError::Runtime)?;
        if self.editor_radius.is_none() {
            self.project_survival_hits(&mut vitals_events)?;
        }
        if self.daylight_frozen() {
            self.runtime.day_time = frozen_day_time.max(0) as u64;
        } else {
            self.day_time = (self.runtime.day_time % 24_000) as i64;
            self.dirty_since_enqueue = true;
        }
        self.run_due_functions();
        let checkpoint_enqueued_generation = match self.auto_checkpoint_interval {
            Some(interval)
                if self.dirty_since_enqueue
                    && self.async_writer.is_some()
                    && self.world_tick.is_multiple_of(interval) =>
            {
                self.enqueue_checkpoint()?
            }
            _ => None,
        };

        Ok(MultiplayerTickReport {
            world_tick: self.world_tick,
            world_time: self.world_time,
            day_time: self.day_time,
            worker_threads_used: worker_threads,
            players_migrated,
            shard_reports,
            combat_events,
            container_events,
            vitals_events,
            mob_events,
            checkpoint_enqueued_generation,
        })
    }

    fn spawn_shard_mobs(
        &mut self,
        mob_events: &mut Vec<MobTickEvent>,
    ) -> Result<(), MultiplayerError> {
        let night_spawning = self.day_time.rem_euclid(24_000) >= NIGHT_ZOMBIE_SPAWN_TIME;
        let world_tick = self.world_tick;
        let mut pending: Vec<(RegionShardId, MobKind, [f64; 3])> = Vec::new();

        for (&shard_id, shard) in &self.shards {
            let Some(editor) = shard.editor.as_ref() else {
                continue;
            };
            if shard.players.is_empty() {
                continue;
            }
            let alive_players: Vec<[f64; 3]> = shard
                .players
                .iter()
                .filter(|p| !p.dead)
                .map(|p| p.position)
                .collect();
            if alive_players.is_empty() {
                continue;
            }
            let passive_count = shard
                .mobs
                .iter()
                .filter(|m| !m.kind.stats().hostile)
                .count();
            let hostile_count = shard.mobs.len().saturating_sub(passive_count);
            let shard_seed = (world_tick.wrapping_add(1))
                ^ (shard_id.rx as i64 as u64).wrapping_mul(0x9E37_79B9)
                ^ (shard_id.rz as i64 as u64).wrapping_mul(0xBF58_476D);

            if passive_count < MAX_PASSIVE_PER_SHARD
                && let Some(pos) = find_mob_spawn_pos(editor, &alive_players, true, shard_seed)
            {
                let kind = match splitmix64(shard_seed ^ 0x11) % 3 {
                    0 => MobKind::Pig,
                    1 => MobKind::Cow,
                    _ => MobKind::Sheep,
                };
                pending.push((shard_id, kind, pos));
            }
            if night_spawning
                && hostile_count < MAX_HOSTILE_PER_SHARD
                && let Some(pos) =
                    find_mob_spawn_pos(editor, &alive_players, false, shard_seed ^ 0x55)
            {
                pending.push((shard_id, MobKind::Zombie, pos));
            }
        }

        for (shard_id, kind, pos) in pending {
            let entity_id = self.allocate_mob_entity_id()?;
            let uuid = deterministic_mob_uuid(entity_id, world_tick);
            let mob = MobEntity::new(entity_id, uuid, kind, pos);
            if let Some(shard) = self.shards.get_mut(&shard_id) {
                mob_events.push(MobTickEvent::Spawned {
                    entity_id: mob.entity_id,
                    uuid: mob.uuid,
                    kind: mob.kind,
                    position: mob.position,
                    yaw: mob.yaw,
                    pitch: mob.pitch,
                    head_yaw: mob.head_yaw,
                    health: mob.health,
                });
                shard.mobs.push(mob);
            }
        }
        Ok(())
    }

    /// Build a coherent `RegionCheckpointV3` across all dirty/active dimensions and
    /// enqueue it non-blocking to `AsyncRegionWriter`.
    pub fn enqueue_checkpoint(&mut self) -> Result<Option<u64>, MultiplayerError> {
        let Some(ref writer) = self.async_writer else {
            return Ok(None);
        };
        let generation = writer.next_generation()?;
        let checkpoint = self.capture_checkpoint_v3(generation)?;
        writer.enqueue_v3(checkpoint)?;
        self.dirty_since_enqueue = false;
        for shard in self.shards.values_mut() {
            shard.dirty = false;
        }
        Ok(Some(generation))
    }

    /// Enqueue any dirty world state and wait until `AsyncRegionWriter` durably
    /// syncs the newest pending generation.
    pub fn flush_persistence(&mut self) -> Result<Option<u64>, MultiplayerError> {
        if self.async_writer.is_none() {
            return Ok(None);
        }
        if self.dirty_since_enqueue {
            let _ = self.enqueue_checkpoint()?;
        }
        let Some(ref writer) = self.async_writer else {
            return Ok(None);
        };
        let flushed = writer.flush();
        Self::update_save_budget(&mut self.runtime, writer.status()?);
        Ok(Some(flushed?))
    }

    /// Flush persistence and stop the background `AsyncRegionWriter` thread cleanly via `&mut self`.
    pub fn shutdown_in_place(&mut self) -> Result<Option<u64>, MultiplayerError> {
        Ok(self
            .shutdown_with_status()?
            .map(|s| s.last_committed_generation))
    }

    pub(crate) fn shutdown_with_status(
        &mut self,
    ) -> Result<Option<AsyncRegionStatus>, MultiplayerError> {
        if self.dirty_since_enqueue && self.async_writer.is_some() {
            let _ = self.enqueue_checkpoint()?;
        }
        let Some(writer) = self.async_writer.take() else {
            return Ok(None);
        };
        Ok(Some(writer.shutdown_with_status()?))
    }

    /// Flush persistence and stop the background `AsyncRegionWriter` thread cleanly.
    pub fn shutdown(mut self) -> Result<Option<u64>, MultiplayerError> {
        self.shutdown_in_place()
    }

    fn stored_record_from_player(&self, player: &MultiplayerPlayerState) -> StoredPlayerRecord {
        let mut ledger = player.ledger;
        if let Some(live) = self.runtime.players.get(&player.uuid) {
            // Wear and breaks are cumulative. The editor and live tool
            // path advance different counters for the same UUID.
            ledger.broken_tools = ledger.broken_tools.max(live.ledger.broken_tools);
            ledger.spent_wear = ledger.spent_wear.max(live.ledger.spent_wear);
        }
        if self.editor_radius.is_some() && Some(player.uuid) == self.primary_player_uuid {
            ledger.material_budget = self.base_ledger.material_budget;
            ledger.destroyed_material = self.base_ledger.destroyed_material;
        }
        StoredPlayerRecord {
            player_uuid: player.uuid,
            actor_position: player.actor_position,
            selected_slot: player.selected_slot,
            rotation: player.rotation,
            motion: Some(StoredRegionMotion {
                position: player.position,
                vertical_velocity: player.velocity[1],
                grounded: player.grounded,
                jump_held: false,
                jump_delay: 0,
                crouching: false,
                sprinting: false,
                jump_requested: false,
            }),
            health: player.health,
            food: player.food,
            saturation: player.saturation,
            inventory_max_count: self.base_inventory_max_count,
            slots: player.slots,
            cursor: player.cursor,
            ledger,
        }
    }

    fn capture_checkpoint_v3(
        &self,
        generation: u64,
    ) -> Result<RegionCheckpointV3, MultiplayerError> {
        let mut cp3 = self
            .runtime
            .to_checkpoint_v3(generation)
            .map_err(|e| MultiplayerError::Assembly(e.to_string()))?;
        cp3.world_time = self.world_time;
        cp3.day_time = self.day_time;

        let mut players_map: BTreeMap<[u8; 16], StoredPlayerV3> = BTreeMap::new();
        for p3 in cp3.players {
            players_map.insert(p3.player_uuid, p3);
        }
        for (&uuid, v3) in &self.saved_players_v3 {
            players_map.entry(uuid).or_insert_with(|| v3.clone());
        }
        for (&uuid, rec) in &self.saved_players {
            players_map
                .entry(uuid)
                .or_insert_with(|| stored_v2_to_v3_player(rec));
        }
        for shard in self.shards.values() {
            for player in &shard.players {
                let mut rec = self.stored_record_from_player(player);
                rec.ledger.revision = rec.ledger.revision.max(generation);
                if let Some(existing) = players_map.get_mut(&player.uuid) {
                    rec.ledger.revision = rec.ledger.revision.max(existing.ledger.revision);
                    existing.ledger = rec.ledger;
                } else {
                    players_map.insert(player.uuid, stored_v2_to_v3_player(&rec));
                }
            }
        }
        cp3.players = players_map.into_values().collect();

        // Streaming already has the canonical runtime deltas. Do not rebuild
        // hundreds of thousands of entries on the tick thread or overlay a
        // stale legacy container after the player has replaced it.
        if self.editor_radius.is_none() {
            return Ok(cp3);
        }
        // Merge editor-only state for the legacy coordinator.
        let mut merged_deltas: BTreeMap<BlockPos, u32> = BTreeMap::new();
        if let Some(ow) = cp3.dimensions.first() {
            for &(pos, raw) in &ow.block_deltas {
                merged_deltas.insert(pos, raw);
            }
        }
        let mut world_revision = 0_u64;
        for editor in self.shards.values().filter_map(|s| s.editor.as_ref()) {
            world_revision = world_revision.saturating_add(editor.revision());
            for &(pos, legacy_state) in &editor.streaming_deltas() {
                merged_deltas
                    .entry(pos)
                    .or_insert_with(|| legacy_to_vanilla_block(legacy_state).0);
            }
        }
        cp3.world_revision = cp3.world_revision.max(world_revision);
        if let Some(ow) = cp3.dimensions.first_mut() {
            ow.block_deltas = merged_deltas.into_iter().collect();
            let mut be_map: BTreeMap<BlockPos, StoredBlockEntityRecord> = ow
                .block_entities
                .iter()
                .map(|be| (be.pos, be.clone()))
                .collect();
            for &pos in &self.legacy_container_dirty {
                if let Some(container) = self.containers.get(&pos) {
                    be_map.insert(pos, encode_container_v3(pos, container));
                } else {
                    be_map.remove(&pos);
                }
            }
            ow.block_entities = be_map.into_values().collect();
        }
        Ok(cp3)
    }
}

fn build_shard_editor(
    shard_id: RegionShardId,
    editor_radius: i32,
    world_seed: i64,
) -> Result<ChunkEditor, MultiplayerError> {
    let center = shard_id.center_chunk();
    let editor_radius = editor_radius.clamp(0, 2);
    let mut streamer = OverworldStreamer::new_full_overworld(world_seed)
        .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
    let snapshots = streamer
        .generate_window(center, editor_radius)
        .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
    Ok(ChunkEditor::new_streaming_overworld(
        center,
        editor_radius,
        snapshots,
    )?)
}

fn ensure_shard(
    shards: &mut BTreeMap<RegionShardId, RegionShard>,
    shard_id: RegionShardId,
    editor_radius: Option<i32>,
    world_seed: i64,
) -> Result<&mut RegionShard, MultiplayerError> {
    match shards.entry(shard_id) {
        std::collections::btree_map::Entry::Occupied(entry) => Ok(entry.into_mut()),
        std::collections::btree_map::Entry::Vacant(entry) => {
            let editor = editor_radius
                .map(|radius| build_shard_editor(shard_id, radius, world_seed))
                .transpose()?;
            Ok(entry.insert(RegionShard {
                shard_id,
                editor,
                players: Vec::new(),
                player_slots: BTreeMap::new(),
                mobs: Vec::new(),
                tick: 0,
                dirty: false,
            }))
        }
    }
}

fn melee_damage_for_item(held: Option<StoredStack>) -> f32 {
    let Some(stack) = held else {
        return 1.0;
    };
    let id = stack.item;
    if id == STONE_AXE_ITEM.0 {
        5.0
    } else if id == WOODEN_AXE_ITEM.0 {
        4.0
    } else if id == STONE_PICKAXE_ITEM.0 {
        3.0
    } else if id == STONE_SHOVEL_ITEM.0 {
        2.5
    } else if id == WOODEN_PICKAXE_ITEM.0 || id == WOODEN_SHOVEL_ITEM.0 {
        2.0
    } else {
        1.0
    }
}

fn compute_knockback_vector(
    attacker_pos: [f64; 3],
    attacker_rot: [f32; 2],
    target_pos: [f64; 3],
) -> [f64; 3] {
    let dx = target_pos[0] - attacker_pos[0];
    let dz = target_pos[2] - attacker_pos[2];
    let dist_sq = dx * dx + dz * dz;
    let (nx, nz) = if dist_sq > 1.0e-8 {
        let inv = 1.0 / dist_sq.sqrt();
        (dx * inv, dz * inv)
    } else {
        let yaw_rad = f64::from(attacker_rot[0]).to_radians();
        (-yaw_rad.sin(), yaw_rad.cos())
    };
    [
        nx * KNOCKBACK_HORIZONTAL,
        KNOCKBACK_VERTICAL,
        nz * KNOCKBACK_HORIZONTAL,
    ]
}

fn drain_player_drops(player: &mut MultiplayerPlayerState) -> Vec<StoredStack> {
    let mut drops = Vec::new();
    for slot in &mut player.slots {
        if let Some(stack) = slot.take() {
            drops.push(stack);
        }
    }
    if let Some(cursor) = player.cursor.take() {
        drops.push(cursor);
    }
    drops
}

struct ShardStepOutcome {
    report: ShardStepReport,
    migrated: Vec<(MultiplayerPlayerState, RegionShardId)>,
    migrated_mobs: Vec<(MobEntity, RegionShardId)>,
    delta_budget: ShardDeltaBudget,
    landings: Vec<([u8; 16], f32)>,
    vitals_events: Vec<VitalsEvent>,
    mob_events: Vec<MobTickEvent>,
    broken_positions: Vec<BlockPos>,
    dead_player_uuids: Vec<[u8; 16]>,
    ground_drops: Vec<(BlockPos, Vec<StoredStack>)>,
}

fn step_single_shard(
    shard: &mut RegionShard,
    intents: &[PlayerTickIntent],
    world_tick: u64,
    day_time: i64,
    natural_regeneration: bool,
    keep_inventory: bool,
    mob_drop_table: &MobDropTable,
) -> Result<ShardStepOutcome, MultiplayerError> {
    let mut edits_applied = 0_usize;
    let mut player_state_updated = 0_usize;
    let mut broken_delta = 0_u64;
    let mut placed_delta = 0_u64;
    let mut landings = Vec::new();
    let mut vitals_events = Vec::new();
    let mut mob_events = Vec::new();
    let mut broken_positions = Vec::new();
    let mut dead_player_uuids = Vec::new();
    let mut ground_drops = Vec::new();

    for intent in intents {
        let Some(&slot) = shard.player_slots.get(&intent.player_uuid) else {
            return Err(MultiplayerAdmissionError::PlayerNotFound.into());
        };
        let Some(player) = shard.players.get_mut(slot) else {
            return Err(MultiplayerAdmissionError::PlayerNotFound.into());
        };
        if player.dead {
            return Err(CombatRefusal::PlayerDead.into());
        }
        let prev_y = player.position[1];
        if let Some(pos) = intent.move_to {
            player.position = pos;
            player.actor_position = BlockPos {
                x: pos[0].floor() as i32,
                y: pos[1].floor() as i32,
                z: pos[2].floor() as i32,
            };
            shard.dirty = true;
            player_state_updated = player_state_updated.saturating_add(1);
        }
        let curr_y = player.position[1];
        if let Some(is_grounded) = intent.grounded {
            // Validated socket moves already resolved this landing in the
            // runtime. Only legacy editor intents need a distance sample.
            if shard.editor.is_some() {
                if !is_grounded {
                    player.fall_start_y = Some(
                        player
                            .fall_start_y
                            .unwrap_or(prev_y)
                            .max(prev_y)
                            .max(curr_y),
                    );
                } else if let Some(peak) = player.fall_start_y.take() {
                    landings.push((player.uuid, (peak - curr_y) as f32));
                }
            }
            player.grounded = is_grounded;
        }
        if let Some(rot) = intent.rotation {
            player.rotation = rot;
            shard.dirty = true;
            player_state_updated = player_state_updated.saturating_add(1);
        }
        if let Some(slot) = intent.selected_slot {
            player.selected_slot = slot;
            shard.dirty = true;
            player_state_updated = player_state_updated.saturating_add(1);
        }
        if let Some(action) = intent.action {
            if player.dead {
                return Err(CombatRefusal::PlayerDead.into());
            }
            let broken_pos = match action {
                PlayerBlockAction::Break { pos, .. } => Some(pos),
                PlayerBlockAction::Place { .. } => None,
            };
            let command = match action {
                PlayerBlockAction::Break { pos, expected } => BlockCommand {
                    position: pos,
                    expected,
                    replacement: if is_region_underwater_flora(expected) {
                        WATER
                    } else {
                        AIR
                    },
                },
                PlayerBlockAction::Place {
                    pos,
                    expected,
                    state,
                } => {
                    if !is_valid_region_block_state(state) {
                        return Err(MultiplayerError::InvalidIntent(
                            "unsupported placement block state",
                        ));
                    }
                    BlockCommand {
                        position: pos,
                        expected,
                        replacement: state,
                    }
                }
            };
            let editor = shard
                .editor
                .as_mut()
                .ok_or(MultiplayerError::InvalidIntent(
                    "legacy block action without an editor",
                ))?;
            let outcome = match editor.apply(command) {
                Ok(event) => Some(event.outcome),
                Err(ironleaf_integration::edit_owner::EditError::WrongChunk) => {
                    if command.expected != command.replacement {
                        Some(BlockOutcome::Applied {
                            previous: command.expected,
                            current: command.replacement,
                        })
                    } else {
                        None
                    }
                }
                Err(err) => return Err(err.into()),
            };
            if let Some(BlockOutcome::Applied { previous, current }) = outcome
                && previous != current
            {
                edits_applied = edits_applied.saturating_add(1);
                shard.dirty = true;
                if let Some(pos) = broken_pos {
                    broken_positions.push(pos);
                }
                if is_region_breakable(previous) && !is_region_breakable(current) {
                    broken_delta = broken_delta.saturating_add(1);
                } else if !is_region_breakable(previous) && is_region_breakable(current) {
                    placed_delta = placed_delta.saturating_add(1);
                }
            }
        }
        player.ticks_stepped = player.ticks_stepped.saturating_add(1);
    }

    // Only standalone shards own a second, legacy food and air model.
    // Socket shards project WorldRuntime after its single survival tick.
    for player in &mut shard.players {
        if shard.editor.is_none() || player.dead {
            continue;
        }
        let eye_pos = BlockPos {
            x: player.position[0].floor() as i32,
            y: (player.position[1] + PLAYER_EYE_HEIGHT).floor() as i32,
            z: player.position[2].floor() as i32,
        };
        let in_water = player.head_in_water
            || shard
                .editor
                .as_ref()
                .and_then(|editor| editor.block(eye_pos).ok())
                .is_some_and(|s| s == WATER || is_region_underwater_flora(s));
        if let Some(event) = tick_player_vitals(player, in_water, natural_regeneration) {
            shard.dirty = true;
            if event.dead {
                dead_player_uuids.push(player.uuid);
            }
            vitals_events.push(event);
        }
    }

    let player_targets: Vec<PlayerTarget> = shard
        .players
        .iter()
        .filter(|p| !p.dead)
        .map(|p| PlayerTarget {
            uuid: p.uuid,
            position: p.position,
        })
        .collect();
    let mut migrated_mobs = Vec::new();
    let mut retained_mobs = Vec::with_capacity(shard.mobs.len());
    for mut mob in shard.mobs.drain(..) {
        if player_targets.is_empty() {
            mob_events.push(MobTickEvent::Despawned {
                entity_id: mob.entity_id,
            });
            continue;
        }
        let nearest = player_targets
            .iter()
            .copied()
            .map(|target| {
                let dx = target.position[0] - mob.position[0];
                let dy = target.position[1] - mob.position[1];
                let dz = target.position[2] - mob.position[2];
                (target, dx * dx + dy * dy + dz * dz)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((_, min_dist_sq)) = nearest
            && mob.kind.stats().hostile
            && min_dist_sq > MOB_DESPAWN_DIST * MOB_DESPAWN_DIST
        {
            mob_events.push(MobTickEvent::Despawned {
                entity_id: mob.entity_id,
            });
            continue;
        }

        let editor = shard
            .editor
            .as_ref()
            .ok_or(MultiplayerError::Configuration(
                "legacy mob without an editor",
            ))?;
        let outcome = tick_mob(
            &mut mob,
            world_tick,
            day_time,
            nearest.map(|(t, _)| t),
            |pos| is_mob_solid_block(editor, pos),
            |pos| editor.block(pos) == Ok(WATER),
            |pos| is_mob_sky_exposed(editor, pos),
        );

        if let Some(fire_dmg) = outcome.damaged_by_fire {
            mob_events.push(MobTickEvent::Damaged {
                entity_id: mob.entity_id,
                attacker_uuid: None,
                damage: fire_dmg,
                remaining_health: mob.health,
                knockback: [0.0; 3],
                on_fire: mob.on_fire_ticks > 0,
            });
        }
        if outcome.died {
            let drops = mob_drop_table.drops_for(mob.kind, mob.entity_id, world_tick);
            if !drops.is_empty() {
                ground_drops.push((mob_block_pos(mob.position), drops.clone()));
            }
            mob_events.push(MobTickEvent::Died {
                entity_id: mob.entity_id,
                attacker_uuid: None,
                drops,
            });
            continue;
        }
        if let Some((victim_uuid, atk_dmg)) = outcome.attacked_player
            && let Some(victim) = shard
                .players
                .iter_mut()
                .find(|p| p.uuid == victim_uuid && !p.dead)
            && world_tick >= victim.invulnerable_until_tick
        {
            let kb = compute_knockback_vector(mob.position, [mob.yaw, mob.pitch], victim.position);
            victim.health = (victim.health - atk_dmg).max(0.0);
            victim.invulnerable_until_tick = world_tick.saturating_add(PVP_IFRAME_TICKS);
            victim.velocity = kb;
            shard.dirty = true;
            let died = victim.health <= 0.0;
            let drops = if died {
                victim.dead = true;
                dead_player_uuids.push(victim.uuid);
                if keep_inventory {
                    Vec::new()
                } else {
                    drain_player_drops(victim)
                }
            } else {
                Vec::new()
            };
            mob_events.push(MobTickEvent::PlayerAttacked {
                mob_entity_id: mob.entity_id,
                mob_kind: mob.kind,
                victim_uuid: victim.uuid,
                victim_entity_id: victim.entity_id,
                damage: atk_dmg,
                remaining_health: victim.health,
                knockback: kb,
                died,
                drops,
            });
        }
        if outcome.moved {
            mob_events.push(MobTickEvent::Moved {
                entity_id: mob.entity_id,
                position: mob.position,
                yaw: mob.yaw,
                pitch: mob.pitch,
                head_yaw: mob.head_yaw,
                grounded: mob.grounded,
            });
        }
        let target_shard = RegionShardId::from_block(mob_block_pos(mob.position));
        if target_shard != shard.shard_id {
            migrated_mobs.push((mob, target_shard));
        } else {
            retained_mobs.push(mob);
        }
    }
    shard.mobs = retained_mobs;

    let mut migrated = Vec::new();
    // Keep resident inventories in place. Extraction preserves both
    // iteration orders and moves only the suffix after the first departure.
    let origin = shard.shard_id;
    let leaving = shard
        .players
        .extract_if(.., |p| RegionShardId::from_block(p.actor_position) != origin);
    for player in leaving {
        let destination = RegionShardId::from_block(player.actor_position);
        migrated.push((player, destination));
    }
    if !migrated.is_empty() {
        shard.reindex_players();
    }
    shard.tick = shard.tick.saturating_add(1);

    let players_stepped = intents.len();
    let report = ShardStepReport {
        shard_id: shard.shard_id,
        players_stepped,
        edits_applied,
        player_state_updated,
        editor_revision: shard.editor.as_ref().map_or(0, ChunkEditor::revision),
    };
    Ok(ShardStepOutcome {
        report,
        migrated,
        migrated_mobs,
        delta_budget: ShardDeltaBudget {
            broken_delta,
            placed_delta,
        },
        landings,
        vitals_events,
        mob_events,
        broken_positions,
        dead_player_uuids,
        ground_drops,
    })
}

fn deterministic_mob_uuid(entity_id: i32, world_tick: u64) -> [u8; 16] {
    let hi = splitmix64((entity_id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ world_tick);
    let lo = splitmix64(hi ^ 0xD1B5_4A32_D192_ED03);
    let mut uuid = [0_u8; 16];
    uuid[..8].copy_from_slice(&hi.to_be_bytes());
    uuid[8..].copy_from_slice(&lo.to_be_bytes());
    uuid[6] = (uuid[6] & 0x0f) | 0x40;
    uuid[8] = (uuid[8] & 0x3f) | 0x80;
    uuid
}

fn mob_block_pos(position: [f64; 3]) -> BlockPos {
    BlockPos {
        x: position[0].floor() as i32,
        y: position[1].floor() as i32,
        z: position[2].floor() as i32,
    }
}

fn is_mob_passable_state(state: BlockState) -> bool {
    state.0 == AIR.0
        || state.0 == WATER.0
        || state.0 == LAVA.0
        || state.0 == SNOW_LAYER.0
        || state.0 == POWDER_SNOW.0
        || state.0 == TORCH.0
        || state.0 == WALL_TORCH_NORTH.0
        || state.0 == WALL_TORCH_SOUTH.0
        || state.0 == WALL_TORCH_WEST.0
        || state.0 == WALL_TORCH_EAST.0
        || is_region_passable(state)
}

fn is_mob_solid_block(editor: &ChunkEditor, pos: BlockPos) -> bool {
    match editor.block(pos) {
        Ok(state) => !is_mob_passable_state(state),
        Err(_) => true,
    }
}

fn is_mob_sky_exposed(editor: &ChunkEditor, pos: BlockPos) -> bool {
    let max_y = pos.y.saturating_add(32).min(255);
    for y in (pos.y + 1)..=max_y {
        let Ok(state) = editor.block(BlockPos {
            x: pos.x,
            y,
            z: pos.z,
        }) else {
            break;
        };
        if !is_mob_passable_state(state) {
            return false;
        }
    }
    true
}

fn find_mob_spawn_pos(
    editor: &ChunkEditor,
    players: &[[f64; 3]],
    require_grass: bool,
    seed: u64,
) -> Option<[f64; 3]> {
    const RADII: [f64; 5] = [25.0, 28.0, 32.0, 42.0, 56.0];
    let &anchor = players.first()?;
    let start_dir = (splitmix64(seed) % 16) as usize;
    for &radius in &RADII {
        for step in 0..16 {
            let dir = (start_dir + step) % 16;
            let angle = (dir as f64) * (core::f64::consts::TAU / 16.0);
            let bx = (anchor[0] + radius * angle.cos()).floor() as i32;
            let bz = (anchor[2] + radius * angle.sin()).floor() as i32;
            let cx = f64::from(bx) + 0.5;
            let cz = f64::from(bz) + 0.5;

            let min_p_sq = players
                .iter()
                .map(|p| {
                    let dx = cx - p[0];
                    let dz = cz - p[2];
                    dx * dx + dz * dz
                })
                .fold(f64::INFINITY, f64::min);
            if !(MOB_SPAWN_MIN_DIST * MOB_SPAWN_MIN_DIST..=MOB_SPAWN_MAX_DIST * MOB_SPAWN_MAX_DIST)
                .contains(&min_p_sq)
            {
                continue;
            }
            for y in (56..=200).rev() {
                let floor_pos = BlockPos { x: bx, y, z: bz };
                let Ok(floor_state) = editor.block(floor_pos) else {
                    break;
                };
                if is_mob_passable_state(floor_state) {
                    continue;
                }
                if require_grass
                    && !matches!(
                        floor_state,
                        s if s == GRASS
                            || s == PODZOL
                            || s == COARSE_DIRT
                            || s == SNOW_BLOCK
                            || s == SAND
                            || s == RED_SAND
                            || s == MUD
                    )
                {
                    break;
                }
                let ok1 = editor
                    .block(BlockPos {
                        x: bx,
                        y: y + 1,
                        z: bz,
                    })
                    .is_ok_and(|s| {
                        s != WATER && s != LAVA && s != POWDER_SNOW && is_mob_passable_state(s)
                    });
                let ok2 = editor
                    .block(BlockPos {
                        x: bx,
                        y: y + 2,
                        z: bz,
                    })
                    .is_ok_and(|s| {
                        s != WATER && s != LAVA && s != POWDER_SNOW && is_mob_passable_state(s)
                    });
                if ok1 && ok2 {
                    return Some([cx, f64::from(y + 1), cz]);
                }
                break;
            }
        }
    }
    None
}

fn player_slot_to_menu(player_slot: usize, container_len: usize) -> usize {
    if player_slot < 9 {
        container_len + 27 + player_slot
    } else {
        container_len + (player_slot - 9)
    }
}

fn menu_slot_to_target(menu_slot: usize, container_len: usize) -> (bool, usize) {
    if menu_slot < container_len {
        (true, menu_slot)
    } else {
        let rel = menu_slot - container_len;
        if rel < 27 {
            (false, 9 + rel)
        } else {
            (false, rel - 27)
        }
    }
}

fn read_menu_slot(
    menu_slot: usize,
    container_len: usize,
    container_slots: &[Option<StoredStack>],
    player_slots: &[Option<StoredStack>; REGION_INVENTORY_SLOTS],
) -> Option<StoredStack> {
    let (is_container, idx) = menu_slot_to_target(menu_slot, container_len);
    if is_container {
        container_slots.get(idx).copied().flatten()
    } else {
        player_slots.get(idx).copied().flatten()
    }
}

fn write_menu_slot(
    menu_slot: usize,
    container_len: usize,
    container_slots: &mut [Option<StoredStack>],
    player_slots: &mut [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    value: Option<StoredStack>,
) {
    let (is_container, idx) = menu_slot_to_target(menu_slot, container_len);
    if is_container {
        if let Some(slot) = container_slots.get_mut(idx) {
            *slot = value;
        }
    } else if let Some(slot) = player_slots.get_mut(idx) {
        *slot = value;
    }
}

fn can_merge_stacks(a: StoredStack, b: StoredStack) -> bool {
    a.item == b.item && a.wear.is_none() && b.wear.is_none()
}

fn effective_stack_cap(stack: StoredStack, max_stack: u32) -> u32 {
    if stack.wear.is_some() {
        1
    } else {
        max_stack.max(1)
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_pickup_click(
    slot_index: usize,
    button: u8,
    is_furnace: bool,
    container_len: usize,
    max_stack: u32,
    container_slots: &mut [Option<StoredStack>],
    player_slots: &mut [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    cursor: &mut Option<StoredStack>,
) {
    let slot_val = read_menu_slot(slot_index, container_len, container_slots, player_slots);
    let is_furnace_output = is_furnace && slot_index == FURNACE_SLOT_OUTPUT;

    if is_furnace_output {
        if let Some(out_stack) = slot_val {
            match *cursor {
                None => {
                    *cursor = Some(out_stack);
                    write_menu_slot(
                        slot_index,
                        container_len,
                        container_slots,
                        player_slots,
                        None,
                    );
                }
                Some(mut cur)
                    if can_merge_stacks(cur, out_stack)
                        && cur.count.saturating_add(out_stack.count)
                            <= effective_stack_cap(out_stack, max_stack) =>
                {
                    cur.count = cur.count.saturating_add(out_stack.count);
                    *cursor = Some(cur);
                    write_menu_slot(
                        slot_index,
                        container_len,
                        container_slots,
                        player_slots,
                        None,
                    );
                }
                _ => {}
            }
        }
        return;
    }

    match (*cursor, slot_val, button) {
        (None, Some(mut s), 0) => {
            let cap = effective_stack_cap(s, max_stack);
            if s.count <= cap {
                *cursor = Some(s);
                write_menu_slot(
                    slot_index,
                    container_len,
                    container_slots,
                    player_slots,
                    None,
                );
            } else {
                let remaining = s.count - cap;
                s.count = cap;
                *cursor = Some(s);
                let mut left = s;
                left.count = remaining;
                write_menu_slot(
                    slot_index,
                    container_len,
                    container_slots,
                    player_slots,
                    Some(left),
                );
            }
        }
        (None, Some(mut s), 1) => {
            let take = s.count.div_ceil(2);
            let mut picked = s;
            picked.count = take;
            *cursor = Some(picked);
            if s.count <= take {
                write_menu_slot(
                    slot_index,
                    container_len,
                    container_slots,
                    player_slots,
                    None,
                );
            } else {
                s.count -= take;
                write_menu_slot(
                    slot_index,
                    container_len,
                    container_slots,
                    player_slots,
                    Some(s),
                );
            }
        }
        (Some(mut c), None, 0) => {
            let cap = effective_stack_cap(c, max_stack);
            let place = c.count.min(cap);
            let mut placed = c;
            placed.count = place;
            write_menu_slot(
                slot_index,
                container_len,
                container_slots,
                player_slots,
                Some(placed),
            );
            if c.count <= place {
                *cursor = None;
            } else {
                c.count -= place;
                *cursor = Some(c);
            }
        }
        (Some(mut c), None, 1) => {
            let mut placed = c;
            placed.count = 1;
            write_menu_slot(
                slot_index,
                container_len,
                container_slots,
                player_slots,
                Some(placed),
            );
            if c.count <= 1 {
                *cursor = None;
            } else {
                c.count -= 1;
                *cursor = Some(c);
            }
        }
        (Some(mut c), Some(mut s), 0) => {
            if can_merge_stacks(c, s) {
                let cap = effective_stack_cap(s, max_stack);
                let space = cap.saturating_sub(s.count);
                let moved = c.count.min(space);
                s.count = s.count.saturating_add(moved);
                write_menu_slot(
                    slot_index,
                    container_len,
                    container_slots,
                    player_slots,
                    Some(s),
                );
                if c.count <= moved {
                    *cursor = None;
                } else {
                    c.count -= moved;
                    *cursor = Some(c);
                }
            } else {
                *cursor = Some(s);
                write_menu_slot(
                    slot_index,
                    container_len,
                    container_slots,
                    player_slots,
                    Some(c),
                );
            }
        }
        (Some(mut c), Some(mut s), 1) => {
            if can_merge_stacks(c, s) {
                let cap = effective_stack_cap(s, max_stack);
                if s.count < cap {
                    s.count = s.count.saturating_add(1);
                    write_menu_slot(
                        slot_index,
                        container_len,
                        container_slots,
                        player_slots,
                        Some(s),
                    );
                    if c.count <= 1 {
                        *cursor = None;
                    } else {
                        c.count -= 1;
                        *cursor = Some(c);
                    }
                }
            } else {
                *cursor = Some(s);
                write_menu_slot(
                    slot_index,
                    container_len,
                    container_slots,
                    player_slots,
                    Some(c),
                );
            }
        }
        _ => {}
    }
}

fn move_stack_into_targets(
    source_stack: &mut Option<StoredStack>,
    target_menu_slots: &[usize],
    container_len: usize,
    max_stack: u32,
    container_slots: &mut [Option<StoredStack>],
    player_slots: &mut [Option<StoredStack>; REGION_INVENTORY_SLOTS],
) {
    let Some(mut src) = *source_stack else {
        return;
    };
    let cap = effective_stack_cap(src, max_stack);

    // Pass 1: merge into existing partial stacks of the same stackable item.
    if src.wear.is_none() {
        for &target_menu in target_menu_slots {
            if src.count == 0 {
                break;
            }
            if let Some(mut dst) =
                read_menu_slot(target_menu, container_len, container_slots, player_slots)
                && can_merge_stacks(src, dst)
                && dst.count < cap
            {
                let moved = src.count.min(cap - dst.count);
                dst.count += moved;
                src.count -= moved;
                write_menu_slot(
                    target_menu,
                    container_len,
                    container_slots,
                    player_slots,
                    Some(dst),
                );
            }
        }
    }

    // Pass 2: fill empty slots.
    for &target_menu in target_menu_slots {
        if src.count == 0 {
            break;
        }
        if read_menu_slot(target_menu, container_len, container_slots, player_slots).is_none() {
            let moved = src.count.min(cap);
            let mut placed = src;
            placed.count = moved;
            src.count -= moved;
            write_menu_slot(
                target_menu,
                container_len,
                container_slots,
                player_slots,
                Some(placed),
            );
        }
    }

    *source_stack = if src.count == 0 { None } else { Some(src) };
}

fn apply_quick_move_click(
    slot_index: usize,
    is_furnace: bool,
    container_len: usize,
    max_stack: u32,
    furnace_rules: &FurnaceRules,
    container_slots: &mut [Option<StoredStack>],
    player_slots: &mut [Option<StoredStack>; REGION_INVENTORY_SLOTS],
) {
    let mut source = read_menu_slot(slot_index, container_len, container_slots, player_slots);
    let Some(src_peek) = source else {
        return;
    };

    let targets: Vec<usize> = if slot_index < container_len {
        // Container -> player inventory (MC reverseDirection: hotbar 8..=0, then main 35..=9).
        (container_len..(container_len + 36)).rev().collect()
    } else if !is_furnace {
        // Player inventory -> Chest 0..27.
        (0..container_len).collect()
    } else if furnace_rules.smelt_result(src_peek.item).is_some() {
        // Smeltable item -> Furnace input slot 0.
        vec![FURNACE_SLOT_INPUT]
    } else if furnace_rules.fuel_burn_time(src_peek.item) > 0 {
        // Fuel item -> Furnace fuel slot 1.
        vec![FURNACE_SLOT_FUEL]
    } else if slot_index < container_len + 27 {
        // Main inventory -> hotbar.
        ((container_len + 27)..(container_len + 36)).collect()
    } else {
        // Hotbar -> main inventory.
        (container_len..(container_len + 27)).collect()
    };

    move_stack_into_targets(
        &mut source,
        &targets,
        container_len,
        max_stack,
        container_slots,
        player_slots,
    );
    write_menu_slot(
        slot_index,
        container_len,
        container_slots,
        player_slots,
        source,
    );
}

fn furnace_can_accept_output(output_slot: Option<StoredStack>, output_item: u32) -> bool {
    match output_slot {
        None => true,
        Some(existing) => {
            existing.item == output_item
                && existing.wear.is_none()
                && existing.count < CONTAINER_DEFAULT_MAX_STACK
        }
    }
}

fn tick_single_furnace(
    position: BlockPos,
    container: &mut WorldContainer,
    rules: &FurnaceRules,
) -> Option<ContainerTickEvent> {
    let WorldContainer::Furnace {
        burn_time,
        burn_duration,
        cook_time,
        slots,
    } = container
    else {
        return None;
    };

    let orig_slots = *slots;
    let orig_cook_time = *cook_time;
    let was_lit = *burn_time > 0;
    let mut is_lit = if *burn_time > 0 {
        *burn_time -= 1;
        *burn_time > 0
    } else {
        false
    };

    let input_item = slots[FURNACE_SLOT_INPUT].map(|s| s.item);
    let smelt_output = input_item.and_then(|item| rules.smelt_result(item));
    let has_input = input_item.is_some();
    let has_fuel = slots[FURNACE_SLOT_FUEL].is_some();

    if !is_lit && (!has_fuel || !has_input) {
        if *cook_time > 0 {
            *cook_time = cook_time.saturating_sub(2);
        }
    } else if let Some(output_item) = smelt_output
        && furnace_can_accept_output(slots[FURNACE_SLOT_OUTPUT], output_item)
    {
        if !is_lit && let Some(mut fuel_stack) = slots[FURNACE_SLOT_FUEL] {
            let new_burn = rules.fuel_burn_time(fuel_stack.item);
            if new_burn > 0 {
                *burn_time = new_burn;
                *burn_duration = new_burn;
                if fuel_stack.count <= 1 {
                    slots[FURNACE_SLOT_FUEL] = None;
                } else {
                    fuel_stack.count -= 1;
                    slots[FURNACE_SLOT_FUEL] = Some(fuel_stack);
                }
                is_lit = true;
            }
        }
        if is_lit {
            *cook_time = cook_time.saturating_add(1);
            if *cook_time >= FURNACE_COOK_TOTAL_TICKS {
                *cook_time = 0;
                if let Some(mut ing) = slots[FURNACE_SLOT_INPUT] {
                    if ing.count <= 1 {
                        slots[FURNACE_SLOT_INPUT] = None;
                    } else {
                        ing.count -= 1;
                        slots[FURNACE_SLOT_INPUT] = Some(ing);
                    }
                }
                slots[FURNACE_SLOT_OUTPUT] = Some(match slots[FURNACE_SLOT_OUTPUT] {
                    Some(mut out) => {
                        out.count = out.count.saturating_add(1);
                        out
                    }
                    None => StoredStack {
                        item: output_item,
                        count: 1,
                        wear: None,
                    },
                });
            }
        } else {
            *cook_time = 0;
        }
    } else {
        *cook_time = 0;
    }

    if !is_lit {
        *burn_duration = 0;
    }

    let lit_changed = if was_lit != is_lit {
        Some(is_lit)
    } else {
        None
    };
    let slots_changed: Vec<(usize, Option<StoredStack>)> = slots
        .iter()
        .enumerate()
        .filter_map(|(idx, &after)| (orig_slots[idx] != after).then_some((idx, after)))
        .collect();

    if was_lit
        || is_lit
        || *cook_time != orig_cook_time
        || lit_changed.is_some()
        || !slots_changed.is_empty()
    {
        Some(ContainerTickEvent {
            position,
            lit_changed,
            burn_time: *burn_time,
            burn_duration: *burn_duration,
            cook_time: *cook_time,
            cook_total: FURNACE_COOK_TOTAL_TICKS,
            slots_changed,
        })
    } else {
        None
    }
}

fn tick_player_vitals(
    player: &mut MultiplayerPlayerState,
    in_water: bool,
    natural_regeneration: bool,
) -> Option<VitalsEvent> {
    let prev_health = player.health;
    let prev_food = player.food;
    let prev_sat = player.saturation;
    let prev_air = player.air_ticks;
    let prev_exh = player.exhaustion;
    let mut cause = VitalsCause::Tick;

    if player.exhaustion > FOOD_EXHAUSTION_DROP {
        player.exhaustion -= FOOD_EXHAUSTION_DROP;
        if player.saturation > 0.0 {
            player.saturation = (player.saturation - 1.0).max(0.0);
        } else {
            player.food = (player.food - 1).max(0);
        }
    }

    if natural_regeneration
        && player.saturation > 0.0
        && player.health < DEFAULT_PLAYER_HEALTH
        && player.food >= DEFAULT_PLAYER_FOOD
    {
        player.food_tick_timer = player.food_tick_timer.saturating_add(1);
        if player.food_tick_timer >= FOOD_REGEN_SATURATED_TICKS {
            let sat_spent = player.saturation.min(6.0);
            player.health = (player.health + sat_spent / 6.0).min(DEFAULT_PLAYER_HEALTH);
            player.exhaustion = (player.exhaustion + sat_spent).min(FOOD_MAX_EXHAUSTION);
            player.food_tick_timer = 0;
            cause = VitalsCause::NaturalRegen;
        }
    } else if natural_regeneration && player.food >= 18 && player.health < DEFAULT_PLAYER_HEALTH {
        player.food_tick_timer = player.food_tick_timer.saturating_add(1);
        if player.food_tick_timer >= FOOD_REGEN_STANDARD_TICKS {
            player.health = (player.health + 1.0).min(DEFAULT_PLAYER_HEALTH);
            player.exhaustion = (player.exhaustion + 6.0).min(FOOD_MAX_EXHAUSTION);
            player.food_tick_timer = 0;
            cause = VitalsCause::NaturalRegen;
        }
    } else if player.food <= 0 {
        player.food_tick_timer = player.food_tick_timer.saturating_add(1);
        if player.food_tick_timer >= FOOD_STARVE_TICKS {
            if player.health > 1.0 {
                player.health = (player.health - 1.0).max(1.0);
                cause = VitalsCause::Starvation;
            }
            player.food_tick_timer = 0;
        }
    } else {
        player.food_tick_timer = 0;
    }

    let mut drops = Vec::new();
    let effective_in_water = in_water && !player.water_breathing_active;
    if effective_in_water {
        if !player.skip_air_decrement_this_tick {
            player.air_ticks = player.air_ticks.saturating_sub(1);
        }
        if player.air_ticks <= DROWN_DAMAGE_AIR_THRESHOLD {
            player.air_ticks = 0;
            player.health = (player.health - DROWN_DAMAGE).max(0.0);
            cause = VitalsCause::Drowning;
            if player.health <= 0.0 {
                player.dead = true;
                drops = drain_player_drops(player);
            }
        }
    } else if player.air_ticks < DEFAULT_PLAYER_AIR_TICKS {
        player.air_ticks = (player.air_ticks + AIR_REFILL_PER_TICK).min(DEFAULT_PLAYER_AIR_TICKS);
    }
    player.water_breathing_active = false;
    player.skip_air_decrement_this_tick = false;

    let changed = (player.health - prev_health).abs() > 1.0e-6
        || player.food != prev_food
        || (player.saturation - prev_sat).abs() > 1.0e-6
        || player.air_ticks != prev_air
        || (player.exhaustion - prev_exh).abs() > 1.0e-6
        || player.dead;

    changed.then_some(VitalsEvent {
        player_uuid: player.uuid,
        entity_id: player.entity_id,
        health: player.health,
        food: player.food,
        saturation: player.saturation,
        air_ticks: player.air_ticks,
        exhaustion: player.exhaustion,
        cause,
        dead: player.dead,
        drops,
    })
}

fn legacy_stored_to_runtime_stack(s: StoredStack) -> Option<RuntimeItemStack> {
    let vid = legacy_to_vanilla_item(LegacyItemId(s.item));
    if !vid.is_valid() {
        return None;
    }
    let mut r = RuntimeItemStack::new(vid, u8::try_from(s.count.clamp(1, 99)).unwrap_or(1));
    if let Some(w) = s.wear {
        r.damage = u16::try_from(w.damage).unwrap_or(u16::MAX);
    }
    Some(r)
}

fn stored_stack_v2_to_v3(s: &StoredStack) -> StoredStackV3 {
    StoredStackV3 {
        item: legacy_to_vanilla_item(LegacyItemId(s.item)).0,
        count: s.count,
        wear: s.wear,
        components_payload: Vec::new(),
    }
}

fn stored_stack_v3_to_v2(s: &StoredStackV3) -> Option<StoredStack> {
    if s.item == 0 {
        return None;
    }
    let legacy_id = (1..=300_u32)
        .find(|&raw| legacy_to_vanilla_item(LegacyItemId(raw)).0 == s.item)
        .unwrap_or(s.item);
    Some(StoredStack {
        item: legacy_id,
        count: s.count,
        wear: s.wear,
    })
}

fn stored_v2_to_v3_player(p: &StoredPlayerRecord) -> StoredPlayerV3 {
    let mut slots: [Option<StoredStackV3>; 41] = std::array::from_fn(|_| None);
    for (i, slot) in p.slots.iter().enumerate() {
        if i < 41 {
            slots[i] = slot.as_ref().map(stored_stack_v2_to_v3);
        }
    }
    let pos = p.motion.map_or(
        [
            f64::from(p.actor_position.x) + 0.5,
            f64::from(p.actor_position.y),
            f64::from(p.actor_position.z) + 0.5,
        ],
        |m| m.position,
    );
    let vy = p.motion.map_or(0.0, |m| m.vertical_velocity);
    StoredPlayerV3 {
        gameplay: None,
        player_uuid: p.player_uuid,
        dimension_key: "minecraft:overworld".to_string(),
        position: pos,
        velocity: [0.0, vy, 0.0],
        rotation: p.rotation,
        motion: p.motion,
        health: p.health,
        food: p.food,
        saturation: p.saturation,
        exhaustion: 0.0,
        air_ticks: DEFAULT_PLAYER_AIR_TICKS,
        xp_level: 0,
        xp_progress: 0.0,
        xp_total: 0,
        selected_slot: p.selected_slot,
        respawn: None,
        effects: Vec::new(),
        inventory_max_count: p.inventory_max_count,
        slots,
        ender_chest: std::array::from_fn(|_| None),
        cursor: p.cursor.as_ref().map(stored_stack_v2_to_v3),
        ledger: p.ledger,
    }
}

fn stored_v3_to_v2_player(p: &StoredPlayerV3) -> StoredPlayerRecord {
    let mut slots = [None; REGION_INVENTORY_SLOTS];
    for (i, slot) in slots.iter_mut().enumerate() {
        *slot = p.slots[i].as_ref().and_then(stored_stack_v3_to_v2);
    }
    let actor_position = BlockPos {
        x: p.position[0].floor() as i32,
        y: p.position[1].floor() as i32,
        z: p.position[2].floor() as i32,
    };
    let motion = p.motion.or(Some(StoredRegionMotion {
        position: p.position,
        vertical_velocity: p.velocity[1],
        grounded: true,
        jump_held: false,
        jump_delay: 0,
        crouching: false,
        sprinting: false,
        jump_requested: false,
    }));
    StoredPlayerRecord {
        player_uuid: p.player_uuid,
        actor_position,
        selected_slot: p.selected_slot,
        rotation: p.rotation,
        motion,
        health: p.health,
        food: p.food,
        saturation: p.saturation,
        inventory_max_count: p.inventory_max_count,
        slots,
        cursor: p.cursor.as_ref().and_then(stored_stack_v3_to_v2),
        ledger: p.ledger,
    }
}

fn push_opt_stack(out: &mut Vec<u8>, stack: Option<&StoredStack>) {
    match stack {
        None => out.push(0),
        Some(s) => {
            out.push(1);
            out.extend_from_slice(&s.item.to_le_bytes());
            out.extend_from_slice(&s.count.to_le_bytes());
            match s.wear {
                None => out.push(0),
                Some(w) => {
                    out.push(1);
                    out.extend_from_slice(&w.damage.to_le_bytes());
                    out.extend_from_slice(&w.maximum.to_le_bytes());
                }
            }
        }
    }
}

fn read_opt_stack(buf: &[u8], off: &mut usize) -> Option<Option<StoredStack>> {
    let tag = *buf.get(*off)?;
    *off += 1;
    if tag == 0 {
        return Some(None);
    }
    if tag != 1 || buf.len() < *off + 9 {
        return None;
    }
    let item = u32::from_le_bytes([buf[*off], buf[*off + 1], buf[*off + 2], buf[*off + 3]]);
    let count = u32::from_le_bytes([buf[*off + 4], buf[*off + 5], buf[*off + 6], buf[*off + 7]]);
    let wear_tag = buf[*off + 8];
    *off += 9;
    let wear = if wear_tag == 1 {
        if buf.len() < *off + 8 {
            return None;
        }
        let damage = u32::from_le_bytes([buf[*off], buf[*off + 1], buf[*off + 2], buf[*off + 3]]);
        let maximum =
            u32::from_le_bytes([buf[*off + 4], buf[*off + 5], buf[*off + 6], buf[*off + 7]]);
        *off += 8;
        Some(StoredToolWear { damage, maximum })
    } else {
        None
    };
    Some(Some(StoredStack { item, count, wear }))
}

fn encode_container_v3(pos: BlockPos, container: &WorldContainer) -> StoredBlockEntityRecord {
    let mut payload = Vec::from(*b"ILC2");
    let be_type = match container {
        WorldContainer::Chest { slots } => {
            payload.push(0);
            for s in slots {
                push_opt_stack(&mut payload, s.as_ref());
            }
            1
        }
        WorldContainer::Furnace {
            burn_time,
            burn_duration,
            cook_time,
            slots,
        } => {
            payload.push(1);
            payload.extend_from_slice(&burn_time.to_le_bytes());
            payload.extend_from_slice(&burn_duration.to_le_bytes());
            payload.extend_from_slice(&cook_time.to_le_bytes());
            for s in slots {
                push_opt_stack(&mut payload, s.as_ref());
            }
            2
        }
    };
    StoredBlockEntityRecord {
        pos,
        be_type,
        nbt_payload: payload,
    }
}

fn hydrate_containers_v3(
    records: &[StoredBlockEntityRecord],
) -> Result<BTreeMap<BlockPos, WorldContainer>, MultiplayerError> {
    let mut map = BTreeMap::new();
    for rec in records {
        if rec.nbt_payload.starts_with(b"ILC2") && rec.nbt_payload.len() >= 5 {
            let disamb = disambiguate_block_entity_v3(rec);
            let mut off = 5_usize;
            match (disamb, rec.nbt_payload[4]) {
                (
                    BlockEntityDisambiguationV3::Chest
                    | BlockEntityDisambiguationV3::TrappedChest
                    | BlockEntityDisambiguationV3::Other(_),
                    0,
                ) => {
                    let mut slots = [None; CHEST_SLOT_COUNT];
                    for slot in &mut slots {
                        *slot = read_opt_stack(&rec.nbt_payload, &mut off).ok_or(
                            MultiplayerError::Configuration("corrupt v3 chest container"),
                        )?;
                    }
                    map.insert(rec.pos, WorldContainer::Chest { slots });
                }
                (
                    BlockEntityDisambiguationV3::Furnace | BlockEntityDisambiguationV3::Other(_),
                    1,
                ) if rec.nbt_payload.len() >= off + 6 => {
                    let burn_time =
                        u16::from_le_bytes([rec.nbt_payload[off], rec.nbt_payload[off + 1]]);
                    let burn_duration =
                        u16::from_le_bytes([rec.nbt_payload[off + 2], rec.nbt_payload[off + 3]]);
                    let cook_time =
                        u16::from_le_bytes([rec.nbt_payload[off + 4], rec.nbt_payload[off + 5]]);
                    off += 6;
                    let mut slots = [None; FURNACE_SLOT_COUNT];
                    for slot in &mut slots {
                        *slot = read_opt_stack(&rec.nbt_payload, &mut off).ok_or(
                            MultiplayerError::Configuration("corrupt v3 furnace container"),
                        )?;
                    }
                    map.insert(
                        rec.pos,
                        WorldContainer::Furnace {
                            burn_time,
                            burn_duration,
                            cook_time,
                            slots,
                        },
                    );
                }
                _ => {}
            }
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::railway_config::RailwayWorldMode;
    use ironleaf_integration::normal_region::{
        COAL_ITEM, IRON_INGOT_ITEM, OAK_PLANKS_ITEM, RAW_IRON_ITEM, STICK_ITEM,
    };
    use ironleaf_storage::host::region::RegionStoreError;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT: AtomicU64 = AtomicU64::new(1);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Result<Self, String> {
            let parent = fs::canonicalize(std::env::temp_dir()).map_err(|e| e.to_string())?;
            for _ in 0..32 {
                let candidate = parent.join(format!(
                    "ironleaf-mp-test-{label}-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&candidate) {
                    Ok(()) => return Ok(Self(candidate)),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.to_string()),
                }
            }
            Err("exhausted unique temp directory attempts".into())
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn show<E: core::fmt::Debug>(error: E) -> String {
        format!("{error:?}")
    }

    fn find_surface_breakable(
        editor: &ChunkEditor,
        chunk: ChunkPos,
    ) -> Option<(BlockPos, BlockState)> {
        let base_x = chunk.x * 16 + 8;
        let base_z = chunk.z * 16 + 8;
        for y in (1..160).rev() {
            let pos = BlockPos {
                x: base_x,
                y,
                z: base_z,
            };
            if let Ok(state) = editor.block(pos)
                && is_region_breakable(state)
            {
                return Some((pos, state));
            }
        }
        None
    }

    #[test]
    fn multi_uuid_admission_enforces_allowlist_duplicates_and_capacity() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";
        let u3_str = "03030303-0303-0303-0303-030303030303";
        let config =
            RailwayConfig::from_uuid_sources(Some(u1_str), Some(&format!("{u2_str},{u3_str}")))
                .map_err(show)?
                .with_world_mode(RailwayWorldMode::OverworldMultiplayer);

        let mut coord = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            2,
        )
        .map_err(show)?;

        // Unlisted UUID rejected.
        assert!(matches!(
            coord.admit_player([9; 16]),
            Err(MultiplayerError::Admission(
                MultiplayerAdmissionError::UuidNotAllowed
            ))
        ));
        // Allowed UUID 1 and 2 admitted.
        assert_eq!(coord.admit_player([1; 16]).map_err(show)?.uuid, [1; 16]);
        // Duplicate active UUID rejected.
        assert!(matches!(
            coord.admit_player([1; 16]),
            Err(MultiplayerError::Admission(
                MultiplayerAdmissionError::AlreadyActive
            ))
        ));
        assert_eq!(coord.admit_player([2; 16]).map_err(show)?.uuid, [2; 16]);
        // World full at max_players=2.
        assert!(matches!(
            coord.admit_player([3; 16]),
            Err(MultiplayerError::Admission(
                MultiplayerAdmissionError::WorldFull
            ))
        ));
        // Retiring player 1 frees slot for player 3.
        coord.retire_player([1; 16]).map_err(show)?;
        assert_eq!(coord.admit_player([3; 16]).map_err(show)?.uuid, [3; 16]);
        assert_eq!(coord.active_player_count(), 2);
        coord.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn streaming_migrations_reuse_runtime_terrain_and_keep_distant_edits() -> Result<(), String> {
        let dir = TempDir::new("runtime-terrain")?;
        let cfg =
            RailwayConfig::from_uuid_sources(Some("01010101-0101-0101-0101-010101010101"), None)
                .map_err(show)?
                .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
                .with_region_save_dir(Some(dir.0.clone()));
        let open = || {
            MultiplayerWorldCoordinator::open_for_streaming(&cfg, YardPolicy::Material64, 1, 2, 4)
                .map_err(show)
        };
        let mut server = open()?;
        let uuid = [1; 16];
        server.admit_player(uuid).map_err(show)?;
        server.runtime_mut().set_gamerule("spawn_mobs", "false")?;
        for x in [
            255.75, 256.05, 255.75, -255.75, -256.05, -255.75, 256.05, 768.05, 255.75,
        ] {
            let pos = [x, 140.0, 0.5];
            let start = std::time::Instant::now();
            let report = server
                .step_tick(&[PlayerTickIntent {
                    player_uuid: uuid,
                    move_to: Some(pos),
                    grounded: Some(true),
                    rotation: None,
                    selected_slot: None,
                    action: None,
                }])
                .map_err(show)?;
            println!(
                "x={x} step_us={} migrated={} size={} kb shards={}",
                start.elapsed().as_micros(),
                report.players_migrated,
                server.resident_memory_bytes() / 1024,
                server.active_shard_count()
            );
            assert_eq!(server.active_shard_count(), 1);
            assert_eq!(server.resident_memory_bytes(), 0);
            assert_eq!(server.player(&uuid).ok_or("player")?.position, pos);
            assert_eq!(server.runtime().players[&uuid].position, pos);
        }
        let dim = DimensionId::Overworld;
        let pos = BlockPos {
            x: 512,
            y: 141,
            z: 1,
        };
        let chunk = chunk_position(pos);
        server
            .runtime_mut()
            .ensure_chunk(dim, chunk)
            .map_err(show)?;
        server
            .runtime_mut()
            .set_block_by_name(dim, pos, "diamond_block")
            .map_err(show)?;
        let expected = server.runtime().get_block(dim, pos).map_err(show)?;
        server.mark_dirty();
        server.shutdown().map_err(show)?;
        let mut loaded = open()?;
        assert_eq!(loaded.resident_memory_bytes(), 0);
        loaded
            .runtime_mut()
            .ensure_chunk(dim, chunk)
            .map_err(show)?;
        assert_eq!(
            loaded.runtime().get_block(dim, pos).map_err(show)?,
            expected
        );
        loaded.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn streaming_player_shards_step_inline_and_migrate_in_order() -> Result<(), String> {
        let config = RailwayConfig::from_uuid_sources(
            Some("01010101-0101-0101-0101-010101010101"),
            Some("02020202-0202-0202-0202-020202020202"),
        )
        .map_err(show)?
        .with_world_mode(RailwayWorldMode::OverworldMultiplayer);
        let mut server = MultiplayerWorldCoordinator::open_for_streaming(
            &config,
            YardPolicy::Material64,
            1,
            1,
            2,
        )
        .map_err(show)?;
        server.admit_player([1; 16]).map_err(show)?;
        server.admit_player([2; 16]).map_err(show)?;
        server.runtime_mut().set_gamerule("spawn_mobs", "false")?;
        // Cross the positive and negative boundaries, then reunite.
        for (step, (x, regions, migrations)) in [
            (520.5, 2, 1),
            (521.0, 2, 0),
            (-503.5, 2, 1),
            (-504.0, 2, 0),
            (10.5, 1, 1),
            (11.0, 1, 0),
        ]
        .into_iter()
        .enumerate()
        {
            let before: Vec<_> = server.shards.keys().copied().collect();
            let moves = [(2, x), (1, 8.5)].map(|(id, px)| PlayerTickIntent {
                player_uuid: [id; 16],
                move_to: Some([px, 135.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            });
            let report = server.step_tick(&moves).map_err(show)?;
            assert_eq!(report.worker_threads_used, 1);
            assert!(report.shard_reports.iter().map(|r| r.shard_id).eq(before));
            assert_eq!(report.players_migrated, migrations);
            assert_eq!(server.active_shard_count(), regions);
            for intent in moves {
                let player = server.player(&intent.player_uuid).ok_or("missing player")?;
                assert_eq!(player.ticks_stepped, step as u64 + 1);
                assert_eq!(Some(player.position), intent.move_to);
                assert_eq!(
                    player.position,
                    server.runtime().players[&intent.player_uuid].position
                );
            }
        }
        server.retire_player([1; 16]).map_err(show)?;
        assert!(server.player(&[1; 16]).is_none());
        let second = server.player_mut(&[2; 16]).ok_or("missing resident")?;
        assert_eq!(second.uuid, [2; 16]);
        server.admit_player([1; 16]).map_err(show)?;
        for shard in server.shards.values() {
            assert_eq!(shard.players.len(), shard.player_slots.len());
            for (i, p) in shard.players.iter().enumerate() {
                assert_eq!(shard.player_slots.get(&p.uuid), Some(&i));
            }
        }
        server.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn parallel_sharded_ticks_step_disjoint_regions_and_migrate_players() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";
        let u3_str = "03030303-0303-0303-0303-030303030303";
        let config =
            RailwayConfig::from_uuid_sources(Some(u1_str), Some(&format!("{u2_str},{u3_str}")))
                .map_err(show)?
                .with_world_mode(RailwayWorldMode::OverworldMultiplayer);

        let mut coord = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            16,
        )
        .map_err(show)?;

        coord
            .admit_player_at([1; 16], Some(ChunkPos { x: 0, z: 0 }))
            .map_err(show)?;
        coord
            .admit_player_at([2; 16], Some(ChunkPos { x: 32, z: 0 }))
            .map_err(show)?;
        coord
            .admit_player_at([3; 16], Some(ChunkPos { x: -32, z: 32 }))
            .map_err(show)?;
        assert_eq!(coord.active_shard_count(), 3);

        let shard0 = coord
            .shards
            .get(&RegionShardId { rx: 0, rz: 0 })
            .ok_or("shard 0 missing")?;
        let shard1 = coord
            .shards
            .get(&RegionShardId { rx: 1, rz: 0 })
            .ok_or("shard 1 missing")?;
        let shard2 = coord
            .shards
            .get(&RegionShardId { rx: -1, rz: 1 })
            .ok_or("shard 2 missing")?;
        let (pos0, st0) = find_surface_breakable(
            shard0.editor.as_ref().ok_or("editor")?,
            ChunkPos { x: 0, z: 0 },
        )
        .ok_or("no block 0")?;
        let (pos1, st1) = find_surface_breakable(
            shard1.editor.as_ref().ok_or("editor")?,
            ChunkPos { x: 32, z: 0 },
        )
        .ok_or("no block 1")?;
        let (pos2, st2) = find_surface_breakable(
            shard2.editor.as_ref().ok_or("editor")?,
            ChunkPos { x: -32, z: 32 },
        )
        .ok_or("no block 2")?;

        let report = coord
            .step_tick(&[
                PlayerTickIntent {
                    player_uuid: [1; 16],
                    move_to: Some([8.5, 65.0, 8.5]),
                    grounded: Some(true),
                    rotation: Some([45.0, 0.0]),
                    selected_slot: Some(1),
                    action: Some(PlayerBlockAction::Break {
                        pos: pos0,
                        expected: st0,
                    }),
                },
                PlayerTickIntent {
                    player_uuid: [2; 16],
                    move_to: Some([520.5, 65.0, 8.5]),
                    grounded: Some(true),
                    rotation: None,
                    selected_slot: None,
                    action: Some(PlayerBlockAction::Break {
                        pos: pos1,
                        expected: st1,
                    }),
                },
                PlayerTickIntent {
                    player_uuid: [3; 16],
                    move_to: Some([-504.5, 65.0, 520.5]),
                    grounded: Some(true),
                    rotation: None,
                    selected_slot: None,
                    action: Some(PlayerBlockAction::Break {
                        pos: pos2,
                        expected: st2,
                    }),
                },
            ])
            .map_err(show)?;

        assert_eq!(report.world_tick, 1);
        assert_eq!(report.shard_reports.len(), 3);
        assert_eq!(
            report
                .shard_reports
                .iter()
                .map(|r| r.edits_applied)
                .sum::<usize>(),
            3
        );
        assert_eq!(coord.block_at(pos0), Some(AIR));
        assert_eq!(coord.block_at(pos1), Some(AIR));
        assert_eq!(coord.block_at(pos2), Some(AIR));

        // Move player 1 into shard (0, 1) (chunk z=32 => block z=512).
        let migrate_report = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 65.0, 520.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert_eq!(migrate_report.players_migrated, 1);
        assert_eq!(coord.active_shard_count(), 4);
        assert_eq!(
            coord.player(&[1; 16]).map(|p| p.shard),
            Some(RegionShardId { rx: 0, rz: 1 })
        );
        coord.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn restart_preserves_animals_without_replaying_extreme_horizontal_pushes() -> Result<(), String>
    {
        use ironleaf_sim::entities::EntityTypeId;
        let dir = TempDir::new("paused-collisions")?;
        let config =
            RailwayConfig::from_uuid_sources(Some("01010101-0101-0101-0101-010101010101"), None)
                .map_err(show)?
                .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
                .with_region_save_dir(Some(dir.0.clone()));
        let open = || {
            MultiplayerWorldCoordinator::open_with_radii(
                &config,
                SessionPolicy::Multiplayer,
                YardPolicy::Material64,
                1,
                0,
                2,
            )
            .map_err(show)
        };
        let mut server = open()?;
        let dim = DimensionId::Overworld;
        let mut expected = Vec::new();
        for (i, (ty, velocity, after)) in [
            (EntityTypeId::COW, [-10.9545, 0.1, 0.0], [0.0, 0.1, 0.0]),
            (EntityTypeId::HORSE, [3.0, -0.2, -3.0], [0.0, -0.2, 0.0]),
            (EntityTypeId::PIG, [0.4, 0.1, -0.1], [0.4, 0.1, -0.1]),
            (EntityTypeId::ZOMBIE, [5.0, 0.1, 0.0], [5.0, 0.1, 0.0]),
        ]
        .into_iter()
        .enumerate()
        {
            let pos = [512.5 + i as f64 * 0.3, 64.2, 0.5];
            let rt = server.runtime_mut();
            let id = rt.spawn_mob(dim, ty, pos).map_err(show)?;
            let e = rt
                .dim_runtime_mut(dim)
                .entities
                .get_mut(id)
                .ok_or("missing fixture")?;
            e.vel = velocity;
            expected.push((e.uuid, ty, pos, after));
        }
        server.mark_dirty();
        server.shutdown().map_err(show)?;
        let restarted = open()?;
        let animals = restarted.runtime().dim_runtime(dim).entities.entities();
        for (uuid, ty, pos, after) in expected {
            let e = animals
                .iter()
                .find(|e| e.uuid == uuid)
                .ok_or("missing on restart")?;
            assert_eq!((e.type_id, e.pos, e.vel), (ty, pos, after));
        }
        restarted.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn fall_recovery_requires_failed_physics_and_never_rewinds_the_save() -> Result<(), String> {
        use ironleaf_sim::entities::EntityTypeId;
        use ironleaf_storage::region_checkpoint::encode_region_checkpoint_v3;
        let dir = TempDir::new("recover-stalled")?;
        let open = |source: Option<&str>| {
            let cfg = RailwayConfig::new("01010101-0101-0101-0101-010101010101")
                .map_err(show)?
                .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
                .with_region_save_dir(Some(dir.0.clone()))
                .with_fall_recovery(source.map(std::ffi::OsStr::new))
                .map_err(show)?;
            MultiplayerWorldCoordinator::open_with_radii(
                &cfg,
                SessionPolicy::Multiplayer,
                YardPolicy::Material64,
                1,
                0,
                2,
            )
            .map_err(show)
        };
        let dim = DimensionId::Overworld;
        let mut server = open(None)?;
        server.admit_player([1; 16]).map_err(show)?;
        for (index, ty) in [
            EntityTypeId::COW,
            EntityTypeId::PIG,
            EntityTypeId::SHEEP,
            EntityTypeId::CHICKEN,
            EntityTypeId::COW,
            EntityTypeId::HORSE,
            EntityTypeId::PIG,
            EntityTypeId::COW,
        ]
        .into_iter()
        .enumerate()
        {
            let mut pos = [4.5 + index as f64, -62.865, 8.5];
            if index == 2 {
                pos[1] = 64.0;
            }
            let id = server.runtime_mut().spawn_mob(dim, ty, pos).map_err(show)?;
            let e = server
                .runtime_mut()
                .dim_runtime_mut(dim)
                .entities
                .get_mut(id)
                .ok_or("missing fixture")?;
            e.fall_distance = 126.865;
            e.on_ground = false;
            match index {
                0 => {
                    e.custom_name = Some("Daisy".into());
                    e.health = 7.0;
                }
                1 => e.vel[1] = -1.5,
                2 => {
                    e.fall_distance = 0.0;
                    e.on_ground = true;
                }
                4 => e.fall_distance = 2.0,
                6 => e.no_gravity = true,
                _ => {}
            }
        }
        let mut old = server.capture_checkpoint_v3(10).map_err(show)?;
        drop(server);
        let oi = old
            .dimensions
            .iter()
            .position(|d| d.dimension_key == dim.as_str())
            .ok_or("world")?;
        let ids: Vec<_> = old.dimensions[oi].entities.iter().map(|e| e.uuid).collect();
        assert_eq!(ids.len(), 8);
        // A real excavated shaft must never be mistaken for a phantom fall.
        for y in -63..=63 {
            old.dimensions[oi]
                .block_deltas
                .push((BlockPos { x: 11, y, z: 8 }, 0));
        }
        let mut live = old.clone();
        live.generation = 12;
        live.world_time += 301;
        live.players[0].xp_level = 42;
        live.dimensions[oi].entities.retain(|e| e.uuid == ids[5]);
        let path = dir.0.join("region.ilrg");
        let safety = dir.0.join("region.ilrg.safety");
        let original = encode_region_checkpoint_v3(&old).map_err(show)?;
        let current = encode_region_checkpoint_v3(&live).map_err(show)?;
        fs::write(&safety, &original).map_err(show)?;
        fs::write(&path, &current).map_err(show)?;
        for selector in [None, Some("9")] {
            let server = open(selector)?;
            assert_eq!(server.loaded_checkpoint(), Some(&live));
            drop(server);
            assert_eq!(fs::read(&path).map_err(show)?, current);
        }
        let mut server = open(Some("10"))?;
        let updated = server
            .loaded_checkpoint()
            .ok_or("missing recovered checkpoint")?;
        assert_eq!(updated.generation, 13);
        assert_eq!(updated.world_time, live.world_time);
        assert_eq!(updated.players, live.players);
        assert_eq!(
            updated.dimensions[oi].block_deltas,
            live.dimensions[oi].block_deltas
        );
        assert_eq!(updated.dimensions[oi].entities.len(), 2);
        for i in [0, 5] {
            let e = updated.dimensions[oi]
                .entities
                .iter()
                .find(|e| e.uuid == ids[i])
                .ok_or("missing animal")?;
            let src = &old.dimensions[oi].entities[i];
            assert_eq!(e.type_id, src.type_id);
            assert_eq!(e.health, src.health);
            assert_eq!(
                e.instance.as_ref().ok_or("state")?.custom_name,
                src.instance.as_ref().ok_or("source")?.custom_name
            );
            assert!(e.position[1] >= 57.0);
            assert!(
                (e.position[0] - src.position[0]).hypot(e.position[2] - src.position[2]) <= 12.0
            );
            assert_eq!(e.velocity, [0.0; 3]);
        }
        for _ in 0..3 {
            server.step_tick(&[]).map_err(show)?;
        }
        for i in [0, 5] {
            let e = server
                .runtime()
                .dim_runtime(dim)
                .entities
                .entities()
                .iter()
                .find(|e| e.uuid == ids[i] && !e.removed)
                .ok_or("lost animal")?;
            assert_eq!(e.health, old.dimensions[oi].entities[i].health);
        }
        drop(server);
        // An ordinary death later must not be silently undone at restart.
        live.generation = 14;
        live.dimensions[oi].entities.clear();
        fs::write(&path, encode_region_checkpoint_v3(&live).map_err(show)?).map_err(show)?;
        let restarted = open(Some("10"))?;
        assert_eq!(restarted.loaded_checkpoint(), Some(&live));
        assert_eq!(fs::read(&safety).map_err(show)?, original);
        Ok(())
    }

    #[test]
    fn saved_players_remain_offline_until_admission() -> Result<(), String> {
        let dir = TempDir::new("offline-players")?;
        let config = RailwayConfig::from_uuid_sources(
            Some("01010101-0101-0101-0101-010101010101"),
            Some("02020202-0202-0202-0202-020202020202"),
        )
        .map_err(show)?
        .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
        .with_region_save_dir(Some(dir.0.clone()));
        let open = || {
            MultiplayerWorldCoordinator::open_with_radii(
                &config,
                SessionPolicy::Multiplayer,
                YardPolicy::Material64,
                1,
                0,
                2,
            )
            .map_err(show)
        };
        let mut original = open()?;
        for uuid in [[1; 16], [2; 16]] {
            original.admit_player(uuid).map_err(show)?;
        }
        original.mark_dirty();
        original.shutdown().map_err(show)?;

        let mut server = open()?;
        let offline = server
            .loaded_checkpoint()
            .ok_or("missing save")?
            .players
            .clone();
        assert_eq!(offline.len(), 2);
        let count_players = |s: &MultiplayerWorldCoordinator| {
            s.runtime()
                .dim_runtime(DimensionId::Overworld)
                .entities
                .entities()
                .iter()
                .filter(|e| e.type_id == ironleaf_sim::entities::EntityTypeId::PLAYER)
                .count()
        };
        assert!(server.runtime().players.is_empty());
        assert_eq!(count_players(&server), 0);
        for _ in 0..20 {
            server.step_tick(&[]).map_err(show)?;
        }
        let idle = server.capture_checkpoint_v3(2).map_err(show)?;
        assert_eq!(idle.players, offline);
        assert!(idle.dimensions.iter().all(|d| d.entities.is_empty()));

        server.admit_player([1; 16]).map_err(show)?;
        assert_eq!(server.runtime().players.len(), 1);
        assert_eq!(count_players(&server), 1);
        assert_eq!(
            server.runtime().players[&[1; 16]].position,
            offline[0].position
        );
        server.step_tick(&[]).map_err(show)?;
        let active = server.capture_checkpoint_v3(2).map_err(show)?;
        assert_eq!(active.players.len(), 2);
        assert_eq!(active.players[1], offline[1]);
        server.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn async_region_writer_autoloads_ilrg_v1_checkpoints_and_flushes_on_shutdown()
    -> Result<(), String> {
        let dir = TempDir::new("async-save")?;
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";

        // Seed an existing ILRG v1 checkpoint synchronously via RegionStore.
        let (_, bootstrap) = assembly::assemble_overworld_streaming_with_radius(
            1,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
        )?;
        let selected = bootstrap.gameplay().selected_slot();
        let rotation = bootstrap.gameplay().rotation();
        let wear = bootstrap
            .gameplay()
            .host()
            .resource_wear_totals()
            .ok_or("wear totals missing")?;
        let parts = bootstrap.into_session_parts().map_err(show)?;
        let initial_cp =
            assembly::capture_region_checkpoint(1, [1; 16], &parts, selected, rotation, wear)?;
        {
            let (mut store, loaded) = RegionStore::open_or_init(&dir.0).map_err(show)?;
            assert!(loaded.is_none());
            store.commit(&initial_cp).map_err(show)?;
        }
        let original = std::fs::read(dir.0.join("region.ilrg")).map_err(show)?;

        // Open MultiplayerWorldCoordinator on that directory: auto-loads ILRG v1 gen 1.
        let config = RailwayConfig::from_uuid_sources(Some(u1_str), Some(u2_str))
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
            .with_region_save_dir(Some(dir.0.clone()));
        let mut coord = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            8,
        )
        .map_err(show)?;
        coord.set_auto_checkpoint_interval(Some(1));
        assert_eq!(coord.loaded_checkpoint().map(|cp| cp.generation), Some(1));
        coord.admit_player([1; 16]).map_err(show)?;
        coord
            .admit_player_at([2; 16], Some(ChunkPos { x: 32, z: 0 }))
            .map_err(show)?;

        let shard0 = coord
            .shards
            .get(&RegionShardId { rx: 0, rz: 0 })
            .ok_or("shard 0 missing")?;
        let (pos0, st0) = find_surface_breakable(
            shard0.editor.as_ref().ok_or("editor")?,
            ChunkPos { x: 0, z: 0 },
        )
        .ok_or("no surface")?;

        let tick1 = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: None,
                grounded: Some(true),
                rotation: Some([30.0, 10.0]),
                selected_slot: Some(2),
                action: Some(PlayerBlockAction::Break {
                    pos: pos0,
                    expected: st0,
                }),
            }])
            .map_err(show)?;
        assert_eq!(tick1.checkpoint_enqueued_generation, Some(2));

        // Enqueue a follow-up tick and shutdown cleanly (flushing AsyncRegionWriter).
        let _ = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [2; 16],
                move_to: Some([520.5, 65.0, 8.5]),
                grounded: Some(true),
                rotation: Some([-20.0, 5.0]),
                selected_slot: Some(1),
                action: None,
            }])
            .map_err(show)?;
        let committed_gen = coord.shutdown().map_err(show)?;
        assert_eq!(committed_gen, Some(3));
        assert_eq!(
            std::fs::read(dir.0.join("region.ilrg.safety")).map_err(show)?,
            original
        );

        // Verify persisted ILRG v3 checkpoint preserves both UUIDs and upgraded V1 data.
        let (store3, loaded3) = RegionStore::load_v3_or_upgrade(
            &dir.0,
            |b| legacy_to_vanilla_block(b).0,
            |i| legacy_to_vanilla_item(LegacyItemId(i)).0,
        )
        .map_err(show)?;
        assert_eq!(store3.current_generation(), 3);
        let reloaded = loaded3.ok_or("expected saved ILRG v3 checkpoint")?;
        assert_eq!(reloaded.generation, 3);
        assert_eq!(reloaded.world_time, 2);
        assert_eq!(reloaded.players.len(), 2);
        let p1 = reloaded
            .players
            .iter()
            .find(|p| p.player_uuid == [1; 16])
            .ok_or("player 1 missing in v3")?;
        let p2 = reloaded
            .players
            .iter()
            .find(|p| p.player_uuid == [2; 16])
            .ok_or("player 2 missing in v3")?;
        assert_eq!(p1.selected_slot, 2);
        assert_eq!(p2.selected_slot, 1);
        assert!(
            reloaded
                .dimensions
                .first()
                .is_some_and(|ow| ow.block_deltas.iter().any(|&(p, s)| p == pos0 && s == 0))
        );
        drop(store3);

        // Reopen MultiplayerWorldCoordinator on the saved ILRG v2 file and verify per-UUID restore.
        let mut coord2 = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            8,
        )
        .map_err(show)?;
        assert_eq!(coord2.world_time(), 2);
        assert_eq!(coord2.admit_player([1; 16]).map_err(show)?.selected_slot, 2);
        assert_eq!(coord2.admit_player([2; 16]).map_err(show)?.selected_slot, 1);
        coord2.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn multiplayer_host_failover_rejects_corrupt_and_locked_saves() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";

        // 1. Corrupt region.ilrg fails closed without deleting file.
        let corrupt_dir = TempDir::new("failover-corrupt")?;
        let corrupt_file = corrupt_dir.0.join("region.ilrg");
        fs::write(&corrupt_file, b"corrupt-mp-save").map_err(|e| e.to_string())?;
        let corrupt_cfg = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
            .with_region_save_dir(Some(corrupt_dir.0.clone()));
        assert!(matches!(
            MultiplayerWorldCoordinator::open_with_radii(
                &corrupt_cfg,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
                1,
                0,
                4,
            ),
            Err(MultiplayerError::Storage(AsyncRegionError::Store(err)))
                if matches!(*err, RegionStoreError::Corrupt(_))
        ));
        assert_eq!(
            fs::read(&corrupt_file).map_err(|e| e.to_string())?,
            b"corrupt-mp-save"
        );

        // 2. Concurrent lock fails closed with AlreadyLocked.
        let locked_dir = TempDir::new("failover-lock")?;
        let locked_cfg = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
            .with_region_save_dir(Some(locked_dir.0.clone()));
        let first = MultiplayerWorldCoordinator::open_with_radii(
            &locked_cfg,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            4,
        )
        .map_err(show)?;
        assert!(matches!(
            MultiplayerWorldCoordinator::open_with_radii(
                &locked_cfg,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
                1,
                0,
                4,
            ),
            Err(MultiplayerError::Storage(AsyncRegionError::Store(err)))
                if matches!(*err, RegionStoreError::AlreadyLocked)
        ));
        first.shutdown().map_err(show)?;

        Ok(())
    }

    #[test]
    fn admission_reserves_a_durable_slot_without_evicting_offline_players() -> Result<(), String> {
        use ironleaf_storage::region_checkpoint::encode_region_checkpoint_v3;

        let dir = TempDir::new("saved-roster")?;
        let cfg = RailwayConfig::from_uuid_sources(
            Some("01010101-0101-0101-0101-010101010101"),
            Some("02020202-0202-0202-0202-020202020202,03030303-0303-0303-0303-030303030303"),
        )
        .map_err(show)?
        .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
        .with_region_save_dir(Some(dir.0.clone()));
        let open = || {
            MultiplayerWorldCoordinator::open_with_radii(
                &cfg,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
                1,
                0,
                4,
            )
            .map_err(show)
        };
        let mut cp = {
            let mut host = open()?;
            host.admit_player([1; 16]).map_err(show)?;
            let cp = host.capture_checkpoint_v3(8).map_err(show)?;
            host.shutdown().map_err(show)?;
            cp
        };
        // One returning account and 254 no-longer-allowlisted accounts.
        let mut stored = cp.players[0].clone();
        for n in 1..MAX_REGION_V2_PLAYERS - 1 {
            stored.player_uuid = (n as u128).to_be_bytes();
            stored.xp_total = u32::try_from(n).map_err(show)?;
            cp.players.push(stored.clone());
        }
        cp.players.sort_unstable_by_key(|p| p.player_uuid);
        fs::write(
            dir.0.join("region.ilrg"),
            encode_region_checkpoint_v3(&cp).map_err(show)?,
        )
        .map_err(show)?;

        let refused = |host: &mut MultiplayerWorldCoordinator| -> Result<(), String> {
            let before = host.capture_checkpoint_v3(9).map_err(show)?;
            assert_eq!(before.players.len(), MAX_REGION_V2_PLAYERS);
            let next = host.next_entity_id;
            assert!(matches!(
                host.admit_player([3; 16]),
                Err(MultiplayerError::Admission(
                    MultiplayerAdmissionError::WorldFull
                ))
            ));
            assert_eq!(host.next_entity_id, next);
            assert!(!host.player_shards.contains_key(&[3; 16]));
            assert!(!host.runtime().players.contains_key(&[3; 16]));
            assert_eq!(host.capture_checkpoint_v3(9).map_err(show)?, before);
            Ok(())
        };
        {
            let mut host = open()?;
            host.admit_player([1; 16]).map_err(show)?;
            // The returning UUID already has a slot. The new one takes the last slot
            // before the next save, even while its only record is live.
            host.admit_player([2; 16]).map_err(show)?;
            host.runtime_mut()
                .players
                .get_mut(&[2; 16])
                .ok_or("new player")?
                .xp_total = 57;
            refused(&mut host)?;
            host.retire_player([2; 16]).map_err(show)?;
            refused(&mut host)?;
            host.flush_persistence().map_err(show)?;
            host.shutdown().map_err(show)?;
        }
        let mut host = open()?;
        refused(&mut host)?;
        let saved = &host.loaded_checkpoint().ok_or("reopen")?.players;
        assert_eq!(saved.len(), MAX_REGION_V2_PLAYERS);
        for offline in cp.players.iter().filter(|p| p.player_uuid != [1; 16]) {
            assert_eq!(
                saved.iter().find(|p| p.player_uuid == offline.player_uuid),
                Some(offline)
            );
        }
        host.admit_player([2; 16]).map_err(show)?;
        assert_eq!(host.runtime().players[&[2; 16]].xp_total, 57);
        host.admit_player([1; 16]).map_err(show)?;
        host.shutdown().map_err(show)?;

        let server = crate::multiplayer_server::MultiplayerWorld::open_test_with_radius(
            &cfg,
            YardPolicy::Material64,
            4,
            0,
        )?;
        assert!(server.can_admit_player(&[2; 16]).is_ok());
        assert_eq!(
            server.can_admit_player(&[3; 16]),
            Err("no free player save slots")
        );
        Ok(())
    }

    #[test]
    fn revocation_preserves_offline_progress_across_a_new_checkpoint() -> Result<(), String> {
        let dir = TempDir::new("revoked")?;
        let alice = "01010101-0101-0101-0101-010101010101";
        let bob = "02020202-0202-0202-0202-020202020202";
        let open = |allowed: bool| {
            let cfg = RailwayConfig::from_uuid_sources(Some(alice), allowed.then_some(bob))
                .map_err(show)?
                .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
                .with_region_save_dir(Some(dir.0.clone()));
            MultiplayerWorldCoordinator::open_with_radii(
                &cfg,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
                1,
                0,
                4,
            )
            .map_err(show)
        };
        {
            let mut host = open(true)?;
            host.admit_player([1; 16]).map_err(show)?;
            host.admit_player([2; 16]).map_err(show)?;
            let p = host.runtime_mut().players.get_mut(&[2; 16]).ok_or("Bob")?;
            p.xp_total = 42;
            p.slots[6] = Some(RuntimeItemStack::new(
                ironleaf_model::items::item_from_name("emerald").ok_or("emerald")?,
                7,
            ));
            host.mark_dirty();
            host.shutdown().map_err(show)?;
        }
        {
            let mut host = open(false)?;
            host.admit_player([1; 16]).map_err(show)?;
            assert!(matches!(
                host.admit_player([2; 16]),
                Err(MultiplayerError::Admission(
                    MultiplayerAdmissionError::UuidNotAllowed
                ))
            ));
            assert!(!host.runtime().players.contains_key(&[2; 16]));
            host.mark_dirty();
            host.shutdown().map_err(show)?;
        }
        let mut host = open(true)?;
        host.admit_player([2; 16]).map_err(show)?;
        let p = &host.runtime().players[&[2; 16]];
        assert_eq!(p.xp_total, 42);
        let saved = p.slots[6].as_ref().ok_or("missing inventory")?;
        assert_eq!(
            ironleaf_model::items::item_name(saved.item),
            Some("emerald")
        );
        assert_eq!(saved.count, 7);
        host.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn pvp_reach_iframes_knockback_death_drops_and_respawn() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";
        let config = RailwayConfig::from_uuid_sources(Some(u1_str), Some(u2_str))
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);

        let mut coord = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            8,
        )
        .map_err(show)?;

        let p1_eid = coord
            .admit_player_with_username([1; 16], "Alice", None)
            .map_err(show)?
            .entity_id;
        let p2_eid = coord
            .admit_player_with_username([2; 16], "Bob", None)
            .map_err(show)?
            .entity_id;
        assert!(p1_eid > 0 && p2_eid > 0 && p1_eid != p2_eid);

        // Move Bob out of reach (> 4.0 blocks) -> OutOfReach.
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [2; 16],
                move_to: Some([14.0, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert!(matches!(
            coord.apply_pvp_attack([1; 16], p2_eid),
            Err(MultiplayerError::Combat(CombatRefusal::OutOfReach))
        ));

        // Move Bob within 2.0 blocks of Alice (8.5 -> 10.5) and attack with stone pickaxe (3.0 dmg).
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [2; 16],
                move_to: Some([10.5, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let hit1 = coord.apply_pvp_attack([1; 16], p2_eid).map_err(show)?;
        match hit1 {
            CombatEvent::Damage {
                damage,
                remaining_health,
                knockback,
                ..
            } => {
                assert_eq!(damage, 3.0);
                assert_eq!(remaining_health, 17.0);
                assert!(knockback[0] > 0.35 && knockback[1] > 0.35);
            }
            _ => return Err("expected CombatEvent::Damage".into()),
        }

        // Immediate follow-up hit during 10-tick i-frames is rejected.
        assert!(matches!(
            coord.apply_pvp_attack([1; 16], p2_eid),
            Err(MultiplayerError::Combat(CombatRefusal::Invulnerable))
        ));

        // Advance 10 ticks per hit until Bob dies (with 10-tick saturated natural regen).
        let mut final_event = None;
        for _ in 0..8 {
            for _ in 0..10 {
                coord.step_tick(&[]).map_err(show)?;
            }
            let event = coord.apply_pvp_attack([1; 16], p2_eid).map_err(show)?;
            let died = matches!(event, CombatEvent::Death { .. });
            final_event = Some(event);
            if died {
                break;
            }
        }
        match final_event {
            Some(CombatEvent::Death {
                victim_uuid,
                attacker_uuid,
                drops,
                ..
            }) => {
                assert_eq!(victim_uuid, [2; 16]);
                assert_eq!(attacker_uuid, Some([1; 16]));
                assert!(!drops.is_empty());
            }
            _ => return Err("expected CombatEvent::Death".into()),
        }
        assert!(
            coord
                .player(&[2; 16])
                .is_some_and(|p| p.dead && p.health == 0.0)
        );
        assert!(matches!(
            coord.apply_pvp_attack([1; 16], p2_eid),
            Err(MultiplayerError::Combat(CombatRefusal::TargetDead))
        ));

        // Respawn restores health, food, saturation, and clears dead flag.
        let respawned = coord.respawn_player([2; 16]).map_err(show)?;
        assert!(!respawned.dead);
        assert_eq!(respawned.health, DEFAULT_PLAYER_HEALTH);
        assert_eq!(respawned.food, DEFAULT_PLAYER_FOOD);
        assert_eq!(respawned.saturation, DEFAULT_PLAYER_SATURATION);

        // Verify /list and /time command handlers.
        let list_msg = coord.handle_command([1; 16], "/list").map_err(show)?;
        assert!(list_msg.contains("2 of a max of 8"));
        assert!(list_msg.contains("Alice, Bob"));
        let set_msg = coord
            .handle_command([1; 16], "/time set noon")
            .map_err(show)?;
        assert_eq!(set_msg, "Set the time to 6000");
        assert_eq!(coord.day_time(), 6000);
        let add_msg = coord
            .handle_command([1; 16], "/time add 500")
            .map_err(show)?;
        assert_eq!(add_msg, "Set the time to 6500");
        Ok(())
    }

    #[test]
    fn fall_damage_applies_above_three_blocks_and_can_kill() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let config = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);
        let mut coord = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            4,
        )
        .map_err(show)?;
        coord.admit_player([1; 16]).map_err(show)?;

        // Safe 3.0-block fall causes 0 damage.
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 67.0, 8.5]),
                grounded: Some(false),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let safe_land = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert!(safe_land.combat_events.is_empty());
        assert_eq!(coord.player(&[1; 16]).map(|p| p.health), Some(20.0));

        // 8.0-block fall causes (8 - 3) = 5.0 damage -> 15.0 HP.
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 72.0, 8.5]),
                grounded: Some(false),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let hurt_land = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert_eq!(hurt_land.combat_events.len(), 1);
        assert_eq!(coord.player(&[1; 16]).map(|p| p.health), Some(15.0));

        // 25.0-block fall causes 22.0 damage -> death.
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 89.0, 8.5]),
                grounded: Some(false),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let fatal_land = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert!(matches!(
            fatal_land.combat_events.as_slice(),
            [CombatEvent::Death {
                source: DamageKind::Fall,
                ..
            }]
        ));
        assert!(
            coord
                .player(&[1; 16])
                .is_some_and(|p| p.dead && p.health == 0.0)
        );
        Ok(())
    }

    #[test]
    fn scheduled_function_files_are_bounded_and_validated() -> Result<(), String> {
        let dir = TempDir::new("functions")?;
        let folder = dir.0.join("functions/demo/nested");
        fs::create_dir_all(&folder).map_err(show)?;
        let file = folder.join("reset.mcfunction");
        fs::write(&file, "# reset\ntime set day\nsetblock 1 65 2 stone").map_err(show)?;
        let registry = functions::Functions::load(Some(&dir.0))?;
        assert_eq!(
            registry
                .resolve("demo:nested/reset")
                .ok_or("missing function")?
                .len(),
            2
        );
        fs::write(&file, "time set 5\n".repeat(65)).map_err(show)?;
        assert!(functions::Functions::load(Some(&dir.0)).is_err());
        Ok(())
    }

    #[test]
    fn day_night_cycle_wraps_at_24000_and_time_freeze_resume_work() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let config = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);
        let mut coord = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            4,
        )
        .map_err(show)?;
        coord.admit_player([1; 16]).map_err(show)?;

        assert_eq!(
            coord
                .handle_command([1; 16], "/time set sunset")
                .map_err(show)?,
            "Set the time to 12000"
        );
        coord
            .handle_command([1; 16], "/time set 23999")
            .map_err(show)?;
        let report = coord.step_tick(&[]).map_err(show)?;
        assert_eq!(report.day_time, 0);
        assert_eq!(report.world_time, 1);

        coord
            .handle_command([1; 16], "/time freeze")
            .map_err(show)?;
        assert!(coord.daylight_frozen());
        let frozen_tick = coord.step_tick(&[]).map_err(show)?;
        assert_eq!(frozen_tick.day_time, 0);
        assert_eq!(frozen_tick.world_time, 2);

        coord
            .handle_command([1; 16], "/time resume")
            .map_err(show)?;
        assert!(!coord.daylight_frozen());
        let resumed_tick = coord.step_tick(&[]).map_err(show)?;
        assert_eq!(resumed_tick.day_time, 1);
        assert!(
            coord
                .handle_command([1; 16], "/time query")
                .map_err(show)?
                .contains("world_time=3")
        );
        coord.register_function("test:later", "time add 10")?;
        coord.register_function("test:start", "time set 40\nschedule function test:later 1t")?;
        coord.register_function_tag("test:batch", &["test:start", "test:later"])?;
        assert!(
            coord
                .register_function("test:bad", "give @a stone")
                .is_err()
        );
        coord.schedule_function("#test:batch", Some(2), true)?;
        coord.schedule_function("#test:batch", Some(1), true)?;
        assert_eq!(coord.step_tick(&[]).map_err(show)?.day_time, 50);
        assert_eq!(coord.step_tick(&[]).map_err(show)?.day_time, 61);
        assert_eq!(coord.step_tick(&[]).map_err(show)?.day_time, 62);
        Ok(())
    }

    #[test]
    fn shared_chest_multiviewer_quickmove_and_ilrg_v2_persistence() -> Result<(), String> {
        let dir = TempDir::new("chest-sync")?;
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";
        let config = RailwayConfig::from_uuid_sources(Some(u1_str), Some(u2_str))
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
            .with_region_save_dir(Some(dir.0.clone()));

        let chest_pos = BlockPos { x: 9, y: 64, z: 8 };
        let planks = StoredStack {
            item: OAK_PLANKS_ITEM.0,
            count: 20,
            wear: None,
        };
        {
            let mut coord = MultiplayerWorldCoordinator::open_with_radii(
                &config,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
                1,
                0,
                8,
            )
            .map_err(show)?;
            coord.admit_player([1; 16]).map_err(show)?;
            coord.admit_player([2; 16]).map_err(show)?;
            if let Some(p1) = coord.player_mut(&[1; 16]) {
                p1.slots[1] = Some(planks);
            }

            coord
                .place_container(chest_pos, StoredContainerKind::Chest)
                .map_err(show)?;
            assert!(matches!(
                coord.place_container(chest_pos, StoredContainerKind::Chest),
                Err(MultiplayerError::InvalidIntent(_))
            ));

            coord.open_container([1; 16], chest_pos).map_err(show)?;
            coord.open_container([2; 16], chest_pos).map_err(show)?;
            assert_eq!(coord.viewers_of(chest_pos), vec![[1; 16], [2; 16]]);

            // QuickMove from Alice's hotbar slot 1 (ChestMenu slot 27 + 27 + 1 = 55) into chest slot 0.
            let qm = coord
                .click_container_slot([1; 16], chest_pos, 55, 1, 0, 64)
                .map_err(show)?;
            assert_eq!(qm.viewers, vec![[1; 16], [2; 16]]);
            assert_eq!(qm.container_changes.len(), 1);
            assert_eq!(qm.container_changes[0].container_slot, Some(0));
            assert_eq!(qm.container_changes[0].stack, Some(planks));
            assert_eq!(qm.player_slot_changes.len(), 1);
            assert_eq!(qm.player_slot_changes[0].player_slot, 1);
            assert_eq!(qm.player_slot_changes[0].stack, None);

            // Bob right-clicks chest slot 0 (Pickup half = 10), then left-clicks chest slot 5.
            let bob_take = coord
                .click_container_slot([2; 16], chest_pos, 0, 0, 1, 64)
                .map_err(show)?;
            assert_eq!(bob_take.cursor.map(|s| s.count), Some(10));
            assert_eq!(
                bob_take.container_changes,
                vec![ContainerSlotChange {
                    menu_slot: 0,
                    container_slot: Some(0),
                    stack: Some(StoredStack {
                        item: OAK_PLANKS_ITEM.0,
                        count: 10,
                        wear: None,
                    }),
                }]
            );
            let bob_place = coord
                .click_container_slot([2; 16], chest_pos, 5, 0, 0, 64)
                .map_err(show)?;
            assert_eq!(bob_place.cursor, None);
            assert_eq!(
                coord.close_container([1; 16]),
                Some(chest_pos),
                "closing Alice updates viewer list"
            );
            assert_eq!(coord.viewers_of(chest_pos), vec![[2; 16]]);
            coord.shutdown().map_err(show)?;
        }

        // Reopen from ILRG v2 and confirm both chest slots survive reload.
        let coord2 = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            8,
        )
        .map_err(show)?;
        match coord2.container(chest_pos) {
            Some(WorldContainer::Chest { slots }) => {
                assert_eq!(slots[0].map(|s| s.count), Some(10));
                assert_eq!(slots[5].map(|s| s.count), Some(10));
            }
            other => return Err(format!("expected reloaded Chest, got {other:?}")),
        }
        coord2.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn furnace_smelting_lit_toggle_quickmove_and_persistence() -> Result<(), String> {
        let dir = TempDir::new("furnace-smelt")?;
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let config = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
            .with_region_save_dir(Some(dir.0.clone()));

        let furnace_pos = BlockPos { x: 10, y: 64, z: 8 };
        {
            let mut coord = MultiplayerWorldCoordinator::open_with_radii(
                &config,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
                1,
                0,
                4,
            )
            .map_err(show)?;
            coord.admit_player([1; 16]).map_err(show)?;
            coord
                .place_container(furnace_pos, StoredContainerKind::Furnace)
                .map_err(show)?;
            if let Some(p1) = coord.player_mut(&[1; 16]) {
                p1.slots[1] = Some(StoredStack {
                    item: RAW_IRON_ITEM.0,
                    count: 2,
                    wear: None,
                });
                p1.slots[2] = Some(StoredStack {
                    item: STICK_ITEM.0,
                    count: 1,
                    wear: None,
                });
                p1.slots[3] = Some(StoredStack {
                    item: COAL_ITEM.0,
                    count: 1,
                    wear: None,
                });
            }

            coord.open_container([1; 16], furnace_pos).map_err(show)?;
            // QuickMove raw iron from hotbar slot 1 (FurnaceMenu slot 3 + 27 + 1 = 31) -> input 0.
            let qm_in = coord
                .click_container_slot([1; 16], furnace_pos, 31, 1, 0, 64)
                .map_err(show)?;
            assert_eq!(qm_in.container_changes[0].container_slot, Some(0));

            // QuickMove stick (100 ticks fuel) from hotbar slot 2 (menu 32) -> fuel 1.
            let qm_fuel = coord
                .click_container_slot([1; 16], furnace_pos, 32, 1, 0, 64)
                .map_err(show)?;
            assert_eq!(qm_fuel.container_changes[0].container_slot, Some(1));

            // Tick 1 lights the stick (burn_time=100, cook_time=1, lit_changed=Some(true)).
            let t1 = coord.step_tick(&[]).map_err(show)?;
            assert_eq!(t1.container_events.len(), 1);
            assert_eq!(t1.container_events[0].lit_changed, Some(true));
            assert_eq!(t1.container_events[0].burn_time, FUEL_BURN_STICK_TICKS);
            assert_eq!(t1.container_events[0].burn_duration, FUEL_BURN_STICK_TICKS);
            assert_eq!(t1.container_events[0].cook_time, 1);

            // Advance 99 ticks: stick expires on tick 101 -> lit_changed=Some(false), cook_time cools.
            for _ in 0..99 {
                coord.step_tick(&[]).map_err(show)?;
            }
            let extinguish = coord.step_tick(&[]).map_err(show)?;
            assert_eq!(extinguish.container_events[0].lit_changed, Some(false));
            assert_eq!(extinguish.container_events[0].burn_time, 0);

            // Insert coal (1600 ticks) into fuel slot 1 (menu slot 1) via QuickMove from hotbar 3 (menu 33).
            coord
                .click_container_slot([1; 16], furnace_pos, 33, 1, 0, 64)
                .map_err(show)?;
            // Persist mid-cook state to ILRG v2 and reopen.
            coord.shutdown().map_err(show)?;
        }

        let mut coord2 = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            4,
        )
        .map_err(show)?;
        coord2.admit_player([1; 16]).map_err(show)?;
        let saved_cook_time = match coord2.container(furnace_pos) {
            Some(WorldContainer::Furnace {
                cook_time, slots, ..
            }) => {
                assert_eq!(
                    slots[0].map(|s| (s.item, s.count)),
                    Some((RAW_IRON_ITEM.0, 2))
                );
                assert_eq!(slots[1].map(|s| (s.item, s.count)), Some((COAL_ITEM.0, 1)));
                *cook_time
            }
            other => return Err(format!("expected reloaded Furnace, got {other:?}")),
        };
        assert!(saved_cook_time > 0 && saved_cook_time < FURNACE_COOK_TOTAL_TICKS);

        // Run enough ticks to smelt all 2 raw iron into iron ingots (<= 400 ticks).
        for _ in 0..400 {
            coord2.step_tick(&[]).map_err(show)?;
        }
        match coord2.container(furnace_pos) {
            Some(WorldContainer::Furnace {
                burn_time,
                cook_time,
                slots,
                ..
            }) => {
                assert!(*burn_time > 1000 && *burn_time <= FUEL_BURN_COAL_TICKS);
                assert_eq!(*cook_time, 0);
                assert_eq!(slots[0], None);
                assert_eq!(
                    slots[2],
                    Some(StoredStack {
                        item: IRON_INGOT_ITEM.0,
                        count: 2,
                        wear: None,
                    })
                );
            }
            other => return Err(format!("expected smelted Furnace, got {other:?}")),
        }
        // Attempting to place cursor item into output slot 2 is rejected cleanly.
        if let Some(p1) = coord2.player_mut(&[1; 16]) {
            p1.cursor = Some(StoredStack {
                item: OAK_PLANKS_ITEM.0,
                count: 4,
                wear: None,
            });
        }
        let blocked = coord2
            .click_container_slot([1; 16], furnace_pos, 2, 0, 0, 64)
            .map_err(show)?;
        assert!(blocked.container_changes.is_empty());
        assert_eq!(blocked.cursor.map(|c| c.count), Some(4));

        coord2.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn container_break_closes_viewers_and_drops_contents() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let config = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);
        let mut coord = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            4,
        )
        .map_err(show)?;
        coord.admit_player([1; 16]).map_err(show)?;
        let pos = BlockPos { x: 8, y: 64, z: 9 };
        let stick = StoredStack {
            item: STICK_ITEM.0,
            count: 12,
            wear: None,
        };
        if let Some(p1) = coord.player_mut(&[1; 16]) {
            p1.slots[1] = Some(stick);
        }
        coord
            .place_container(pos, StoredContainerKind::Chest)
            .map_err(show)?;
        coord.open_container([1; 16], pos).map_err(show)?;
        coord
            .click_container_slot([1; 16], pos, 55, 1, 0, 64)
            .map_err(show)?;

        let drops = coord.break_container(pos).map_err(show)?;
        assert_eq!(drops, vec![stick]);
        assert!(coord.container(pos).is_none());
        assert_eq!(coord.container_count(), 0);
        assert!(coord.viewers_of(pos).is_empty());
        assert_eq!(coord.open_container_of(&[1; 16]), None);
        assert_eq!(coord.base_ground.entries.len(), 1);
        assert_eq!(coord.base_ground.entries[0].stack, stick);
        Ok(())
    }

    #[test]
    fn vitals_eat_regen_starvation_drowning_and_melee_override() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";
        let config = RailwayConfig::from_uuid_sources(Some(u1_str), Some(u2_str))
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);
        let mut coord = MultiplayerWorldCoordinator::open_with_radii(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            0,
            4,
        )
        .map_err(show)?;
        coord.admit_player([1; 16]).map_err(show)?;
        let p2_eid = coord.admit_player([2; 16]).map_err(show)?.entity_id;

        // 1. Eating held apple restores +4 food, +2.4 saturation.
        if let Some(p1) = coord.player_mut(&[1; 16]) {
            p1.food = 14;
            p1.saturation = 1.0;
            p1.health = 16.0;
            p1.selected_slot = 1;
            p1.slots[1] = Some(StoredStack {
                item: APPLE_ITEM.0,
                count: 2,
                wear: None,
            });
        }
        let ate = coord.eat_held_food([1; 16]).map_err(show)?;
        assert_eq!(ate.food, 18);
        assert!((ate.saturation - 3.4).abs() < 1.0e-5);
        assert_eq!(
            coord
                .player(&[1; 16])
                .and_then(|p| p.slots[1])
                .map(|s| s.count),
            Some(1)
        );

        // 2. Natural regen at food=18 (< 20): heals 1.0 HP on tick 80.
        for _ in 0..79 {
            coord.step_tick(&[]).map_err(show)?;
        }
        assert_eq!(coord.player(&[1; 16]).map(|p| p.health), Some(16.0));
        let regen_tick = coord.step_tick(&[]).map_err(show)?;
        assert_eq!(coord.player(&[1; 16]).map(|p| p.health), Some(17.0));
        assert!(
            regen_tick
                .vitals_events
                .iter()
                .any(|e| e.player_uuid == [1; 16] && e.cause == VitalsCause::NaturalRegen)
        );

        // 3. Normal-difficulty starvation at food=0 deals 1.0 damage every 80 ticks down to 1.0 HP.
        if let Some(p1) = coord.player_mut(&[1; 16]) {
            p1.food = 0;
            p1.saturation = 0.0;
            p1.exhaustion = 0.0;
            p1.health = 2.0;
            p1.food_tick_timer = 0;
        }
        for _ in 0..80 {
            coord.step_tick(&[]).map_err(show)?;
        }
        assert_eq!(coord.player(&[1; 16]).map(|p| p.health), Some(1.0));
        for _ in 0..80 {
            coord.step_tick(&[]).map_err(show)?;
        }
        assert_eq!(coord.player(&[1; 16]).map(|p| p.health), Some(1.0));
        assert!(!coord.player(&[1; 16]).is_some_and(|p| p.dead));

        // 4. Drowning drains air_ticks from 300, deals 2.0 every 20t below 0, refills on surface, and can kill.
        if let Some(p1) = coord.player_mut(&[1; 16]) {
            p1.health = 4.0;
            p1.food = 17;
        }
        coord
            .set_player_head_in_water([1; 16], true)
            .map_err(show)?;
        // 300 ticks drains air_ticks to 0 with no damage yet; 20 more ticks hits -20 -> 2.0 dmg & resets air=0.
        for _ in 0..320 {
            coord.step_tick(&[]).map_err(show)?;
        }
        assert_eq!(coord.player(&[1; 16]).map(|p| p.health), Some(2.0));
        assert_eq!(coord.player(&[1; 16]).map(|p| p.air_ticks), Some(0));

        // Breaching air refills air_ticks (+4/tick), then submerging again kills at 0 HP.
        coord
            .step_tick_with_vitals(
                &[],
                &[PlayerVitalsIntent {
                    player_uuid: [1; 16],
                    head_in_water: Some(false),
                    exhaustion_delta: 0.0,
                }],
            )
            .map_err(show)?;
        assert_eq!(coord.player(&[1; 16]).map(|p| p.air_ticks), Some(4));
        coord
            .set_player_head_in_water([1; 16], true)
            .map_err(show)?;
        // Drain 4 + 20 = 24 ticks -> final 2.0 drown damage kills player 1.
        let mut died_event = None;
        for _ in 0..24 {
            let report = coord.step_tick(&[]).map_err(show)?;
            for ev in report.vitals_events {
                if ev.player_uuid == [1; 16] && ev.dead {
                    died_event = Some(ev);
                }
            }
        }
        assert!(died_event.is_some_and(|e| e.cause == VitalsCause::Drowning && e.health == 0.0));
        assert!(coord.player(&[1; 16]).is_some_and(|p| p.dead));

        // 5. melee_damage_override on apply_pvp_attack_with_damage & player override.
        coord.respawn_player([1; 16]).map_err(show)?;
        let hit = coord
            .apply_pvp_attack_with_damage([1; 16], p2_eid, Some(6.0))
            .map_err(show)?;
        assert!(matches!(
            hit,
            CombatEvent::Damage {
                damage,
                remaining_health,
                ..
            } if (damage - 6.0).abs() < f32::EPSILON && (remaining_health - 14.0).abs() < f32::EPSILON
        ));
        Ok(())
    }

    #[test]
    fn mobs_spawn_wander_attack_burn_despawn_and_step_across_parallel_shards() -> Result<(), String>
    {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";
        let config = RailwayConfig::from_uuid_sources(Some(u1_str), Some(u2_str))
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);
        let mut coord = MultiplayerWorldCoordinator::open_with_shard_radius(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            8,
        )
        .map_err(show)?;

        coord.admit_player([1; 16]).map_err(show)?;
        coord
            .admit_player_at([2; 16], Some(ChunkPos { x: 32, z: 0 }))
            .map_err(show)?;
        // Avoid accidental player melee/regen side effects on spawn terrain by placing players at y=68 solid or open air.
        coord
            .handle_command([1; 16], "/time set night")
            .map_err(show)?;

        // Bounded spawner spawns passive & night Zombie across populated shards within caps.
        let mut saw_passive_spawn = false;
        let mut saw_zombie_spawn = false;
        for _ in 0..14 {
            let report = coord.step_tick(&[]).map_err(show)?;
            for ev in &report.mob_events {
                if let MobTickEvent::Spawned {
                    entity_id,
                    kind,
                    position,
                    ..
                } = ev
                {
                    assert!(*entity_id >= MOB_ENTITY_ID_BASE);
                    if *kind == MobKind::Zombie {
                        saw_zombie_spawn = true;
                    } else {
                        saw_passive_spawn = true;
                    }
                    let shard_center_ok = position.iter().all(|v| v.is_finite());
                    assert!(shard_center_ok);
                }
            }
        }
        assert!(
            saw_passive_spawn,
            "expected passive mob spawn on surface grass"
        );
        assert!(
            saw_zombie_spawn,
            "expected night Zombie spawn at day_time >= 13000"
        );

        let mobs_all = coord.mobs_snapshot();
        assert!(!mobs_all.is_empty());
        assert!(
            mobs_all.iter().filter(|m| !m.kind.stats().hostile).count()
                <= MAX_PASSIVE_PER_SHARD * 2
        );
        assert!(
            mobs_all.iter().filter(|m| m.kind.stats().hostile).count() <= MAX_HOSTILE_PER_SHARD * 2
        );

        // Disable auto-spawning for deterministic combat, attack/burn, and despawn assertions.
        coord.set_mob_spawning_enabled(false);
        // Move player 2 away and clear shard (1, 0) mobs cleanly via empty-shard despawn.
        coord.retire_player([2; 16]).map_err(show)?;
        let empty_despawn = coord.step_tick(&[]).map_err(show)?;
        assert!(
            empty_despawn
                .mob_events
                .iter()
                .any(|e| matches!(e, MobTickEvent::Despawned { .. }))
        );

        // Spawn distant Zombie (> 96 blocks from player 1) -> auto-despawns next tick.
        let distant_z = coord
            .spawn_mob(MobKind::Zombie, [120.5, 64.0, 8.5])
            .map_err(show)?;
        let distant_tick = coord.step_tick(&[]).map_err(show)?;
        assert!(distant_tick.mob_events.iter().any(|e| matches!(
            e,
            MobTickEvent::Despawned { entity_id } if *entity_id == distant_z.entity_id
        )));

        // Spawn nearby Pig and test reach, 10t i-frames, knockback, kill, and ground loot drops.
        let pig = coord
            .spawn_mob(MobKind::Pig, [10.5, 64.0, 8.5])
            .map_err(show)?;
        let far_pig = coord
            .spawn_mob(MobKind::Pig, [20.5, 64.0, 8.5])
            .map_err(show)?;
        assert!(matches!(
            coord.apply_player_attack_mob([1; 16], far_pig.entity_id, None),
            Err(MultiplayerError::Combat(CombatRefusal::OutOfReach))
        ));
        let hit1 = coord
            .apply_player_attack_mob([1; 16], pig.entity_id, Some(4.0))
            .map_err(show)?;
        assert!(!hit1.died);
        assert_eq!(hit1.remaining_health, 6.0);
        assert!(matches!(
            coord.apply_player_attack_mob([1; 16], pig.entity_id, Some(6.0)),
            Err(MultiplayerError::Combat(CombatRefusal::Invulnerable))
        ));
        for _ in 0..10 {
            coord.step_tick(&[]).map_err(show)?;
        }
        // Bring player close if pig panicked away slightly.
        if let Some(p_now) = coord.mob(pig.entity_id).cloned() {
            coord
                .step_tick(&[PlayerTickIntent {
                    player_uuid: [1; 16],
                    move_to: Some([
                        p_now.position[0] - 1.5,
                        p_now.position[1],
                        p_now.position[2],
                    ]),
                    grounded: Some(true),
                    rotation: None,
                    selected_slot: None,
                    action: None,
                }])
                .map_err(show)?;
        }
        let kill = coord
            .apply_player_attack_mob([1; 16], pig.entity_id, Some(10.0))
            .map_err(show)?;
        assert!(kill.died);
        assert!(!kill.drops.is_empty());
        assert_eq!(kill.drops[0].item, RAW_PORKCHOP_ITEM.0);
        assert!(coord.mob(pig.entity_id).is_none());

        // Spawn Zombie next to player 1 at night -> chases/attacks player (`3.0` dmg, 20t cooldown),
        // then switch to daytime -> Zombie catches fire and takes `1.0` fire dmg at tick 20.
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let z_close = coord
            .spawn_mob(MobKind::Zombie, [9.5, 64.0, 8.5])
            .map_err(show)?;
        let atk_tick = coord.step_tick(&[]).map_err(show)?;
        assert!(atk_tick.mob_events.iter().any(|e| matches!(
            e,
            MobTickEvent::PlayerAttacked { mob_entity_id, damage, .. }
                if *mob_entity_id == z_close.entity_id && (*damage - 3.0).abs() < f32::EPSILON
        )));

        coord
            .handle_command([1; 16], "/time set day")
            .map_err(show)?;
        // Put Zombie in open sky above surface (e.g. y=85) so tree shade doesn't block sun burn.
        let z_sun = coord
            .spawn_mob(MobKind::Zombie, [0.5, 85.0, 0.5])
            .map_err(show)?;
        let mut saw_fire_damage = false;
        for _ in 0..25 {
            let r = coord.step_tick(&[]).map_err(show)?;
            for ev in r.mob_events {
                if let MobTickEvent::Damaged {
                    entity_id,
                    on_fire: true,
                    damage,
                    ..
                } = ev
                    && entity_id == z_sun.entity_id
                {
                    assert_eq!(damage, 1.0);
                    saw_fire_damage = true;
                }
            }
        }
        assert!(saw_fire_damage, "expected daylight Zombie fire damage");
        Ok(())
    }
}
