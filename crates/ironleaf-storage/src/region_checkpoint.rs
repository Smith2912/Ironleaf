//! Pure-POD V1 region checkpoint codec with IEEE CRC32 framing.
//! No network, protocol, or integration dependencies.

use crate::actors::{StoredStack, StoredToolWear};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_nbt::{
    NbtLimits, RootMode,
    views::{ValueView, view_exact},
};
use ironleaf_sim::redstone::MAX_PENDING_REDSTONE_TICKS;
use ironleaf_wire::{WireError, primitive::Reader};

mod gameplay;
pub use gameplay::{StoredPlayerGameplay, StoredWorldSettings};

pub const REGION_CHECKPOINT_MAGIC: &[u8; 5] = b"ILRG\x01";
pub const REGION_CHECKPOINT_V2_MAGIC: &[u8; 5] = b"ILRG\x02";
pub const REGION_CHECKPOINT_V3_MAGIC: &[u8; 5] = b"ILRG\x03";
pub const MAX_REGION_CHECKPOINT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_REGION_DELTAS: usize = 262_144;
/// Three signed coordinates and one unsigned state in an ILRG v3 delta.
pub const REGION_V3_DELTA_BYTES: usize = 4 * 4;
pub const MAX_REGION_GROUND_ITEMS: usize = 256;
pub const MAX_REGION_V2_PLAYERS: usize = 256;
pub const MAX_REGION_V2_CONTAINERS: usize = 4096;
pub const MAX_REGION_V3_DIMENSIONS: usize = 16;
pub const MAX_REGION_V3_BLOCK_ENTITIES: usize = 16_384;
pub const MAX_REGION_V3_ENTITIES: usize = 8_192;
pub const MAX_REGION_V3_EFFECTS: usize = 64;
pub const MAX_REGION_V3_GATEWAYS: usize = 32;
pub const MAX_REGION_V3_STRING_BYTES: usize = 256;
pub const MAX_REGION_V3_BLOB_BYTES: usize = 65_536;
pub const MAX_REGION_V3_TICKS: usize = 65_536;
pub const MAX_REGION_V3_PASSENGERS: usize = 32;
pub const MAX_REGION_V3_VILLAGER_OFFERS: usize = 64;
pub const MAX_REGION_V3_VILLAGER_GOSSIPS: usize = 256;
pub const MAX_VANILLA_STACK_COUNT_V3: u32 = 99;
pub const MAX_CONTAINER_SLOTS: usize = 54;
pub const REGION_INVENTORY_SLOTS: usize = 41;
pub const REGION_ENDER_CHEST_SLOTS: usize = 27;
pub const REGION_CHEST_SLOTS: usize = 27;
pub const REGION_BREWING_BOTTLES: usize = 3;
pub const REGION_MOUNT_CHEST_SLOTS: usize = 15;
pub const BLOCK_ENTITY_TYPE_FURNACE: u16 = 0;
pub const BLOCK_ENTITY_TYPE_CHEST: u16 = 1;
pub const BLOCK_ENTITY_TYPE_TRAPPED_CHEST: u16 = 2;
pub const BLOCK_ENTITY_TYPE_BREWING_STAND: u16 = 12;
pub const BLOCK_ENTITY_TYPE_END_GATEWAY: u16 = 22;
pub const BLOCK_ENTITY_TYPE_SHULKER_BOX: u16 = 24;
pub const BLOCK_ENTITY_TYPE_BARREL: u16 = 26;
pub const BLOCK_ENTITY_TYPE_SMOKER: u16 = 27;
pub const BLOCK_ENTITY_TYPE_BLAST_FURNACE: u16 = 28;
pub const DEFAULT_PLAYER_HEALTH: f32 = 20.0;
pub const DEFAULT_PLAYER_FOOD: i32 = 20;
pub const DEFAULT_PLAYER_SATURATION: f32 = 5.0;
pub const DEFAULT_PLAYER_AIR_TICKS: i16 = 300;

const HEADER_BYTES: usize = 21;
const REGION_CHECKPOINT_V3_EXT_MAGIC: &[u8; 4] = b"IL3X";
const REGION_CHECKPOINT_V3_EXT_VERSION: u16 = 1;
const CRC32_POLY_REVERSED: u32 = 0xEDB8_8320;

const MOTION_FLAG_GROUNDED: u8 = 1 << 0;
const MOTION_FLAG_JUMP_HELD: u8 = 1 << 1;
const MOTION_FLAG_CROUCHING: u8 = 1 << 2;
const MOTION_FLAG_SPRINTING: u8 = 1 << 3;
const MOTION_FLAG_JUMP_REQUESTED: u8 = 1 << 4;
const ALL_MOTION_FLAGS: u8 = MOTION_FLAG_GROUNDED
    | MOTION_FLAG_JUMP_HELD
    | MOTION_FLAG_CROUCHING
    | MOTION_FLAG_SPRINTING
    | MOTION_FLAG_JUMP_REQUESTED;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StoredRegionLedger {
    pub material_state: u32,
    pub resource_item: u32,
    pub resource_stack_limit: u32,
    pub tool_item: u32,
    pub tool_durability: u32,
    pub revision: u64,
    pub material_budget: u64,
    pub destroyed_material: u64,
    pub tool_budget: u64,
    pub spent_wear: u64,
    pub broken_tools: u64,
    pub issued_wear: u64,
    pub broken_wear: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoredRegionMotion {
    pub position: [f64; 3],
    pub vertical_velocity: f64,
    pub grounded: bool,
    pub jump_held: bool,
    pub jump_delay: u8,
    pub crouching: bool,
    pub sprinting: bool,
    pub jump_requested: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredRegionGroundItem {
    pub id: u64,
    pub position: BlockPos,
    pub stack: StoredStack,
    pub available_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRegionGround {
    pub revision: u64,
    pub tick: u64,
    pub next_id: u64,
    pub entries: Vec<StoredRegionGroundItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionCheckpointV1 {
    pub generation: u64,
    pub seed: i64,
    pub center: ChunkPos,
    pub world_revision: u64,
    pub player_uuid: [u8; 16],
    pub actor_position: BlockPos,
    pub selected_slot: u8,
    pub rotation: [f32; 2],
    pub motion: Option<StoredRegionMotion>,
    pub inventory_max_count: u32,
    pub slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    pub cursor: Option<StoredStack>,
    pub ground: StoredRegionGround,
    pub ledger: StoredRegionLedger,
    pub block_deltas: Vec<(BlockPos, BlockState)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredPlayerRecord {
    pub player_uuid: [u8; 16],
    pub actor_position: BlockPos,
    pub selected_slot: u8,
    pub rotation: [f32; 2],
    pub motion: Option<StoredRegionMotion>,
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
    pub inventory_max_count: u32,
    pub slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    pub cursor: Option<StoredStack>,
    pub ledger: StoredRegionLedger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredContainerKind {
    Chest = 1,
    Furnace = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredContainerRecord {
    pub position: BlockPos,
    pub kind: StoredContainerKind,
    pub burn_time: u16,
    pub cook_time: u16,
    pub slots: Vec<Option<StoredStack>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionCheckpointV2 {
    pub generation: u64,
    pub seed: i64,
    pub center: ChunkPos,
    pub world_revision: u64,
    pub world_time: i64,
    pub day_time: i64,
    pub players: Vec<StoredPlayerRecord>,
    pub containers: Vec<StoredContainerRecord>,
    pub ground: StoredRegionGround,
    pub block_deltas: Vec<(BlockPos, BlockState)>,
}

impl RegionCheckpointV2 {
    /// Losslessly upgrade a V1 single-player region checkpoint into `ILRG v2`,
    /// preserving exact `generation`, `seed`, `center`, `world_revision`,
    /// player inventory/ledger, `ground`, and sorted `block_deltas`.
    pub fn from_v1(v1: &RegionCheckpointV1) -> Self {
        Self {
            generation: v1.generation,
            seed: v1.seed,
            center: v1.center,
            world_revision: v1.world_revision,
            world_time: 0,
            day_time: 0,
            players: vec![StoredPlayerRecord {
                player_uuid: v1.player_uuid,
                actor_position: v1.actor_position,
                selected_slot: v1.selected_slot,
                rotation: v1.rotation,
                motion: v1.motion,
                health: DEFAULT_PLAYER_HEALTH,
                food: DEFAULT_PLAYER_FOOD,
                saturation: DEFAULT_PLAYER_SATURATION,
                inventory_max_count: v1.inventory_max_count,
                slots: v1.slots,
                cursor: v1.cursor,
                ledger: v1.ledger,
            }],
            containers: Vec::new(),
            ground: v1.ground.clone(),
            block_deltas: v1.block_deltas.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StoredWeatherV3 {
    pub clear_weather_time: u32,
    pub rain_time: u32,
    pub thunder_time: u32,
    pub raining: bool,
    pub thundering: bool,
    pub rain_level: f32,
    pub thunder_level: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredDragonStateV3 {
    pub entity_id: i32,
    pub dragon_uuid: Option<[u8; 16]>,
    pub phase: u8,
    pub phase_ticks: u32,
    pub sitting_damage_received: f32,
    pub flame_cycles: u8,
    pub death_ticks: u32,
    pub xp_dropped: u32,
    pub nearest_crystal_id: Option<i32>,
    pub target_player_id: Option<i32>,
    pub target_pos: [f64; 3],
    pub patrol_node_index: u32,
    pub fireball_cooldown: u32,
    pub flap_time: f32,
    pub rng_state: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredDragonRespawnV3 {
    pub stage: u8,
    pub stage_ticks: u32,
    pub pillar_index: u32,
    pub crystal_ids: [i32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredDragonFightV3 {
    pub dragon_killed: bool,
    pub previously_killed: bool,
    pub exit_portal: BlockPos,
    pub gateways: Vec<u8>,
    pub remaining_gateways: Vec<u8>,
    pub arena_initialized: bool,
    pub crystals_alive: u32,
    pub dragon: Option<StoredDragonStateV3>,
    pub respawn: Option<StoredDragonRespawnV3>,
    pub boss_uuid: [u8; 16],
    pub boss_progress: f32,
    pub boss_visible: bool,
    pub ticks_since_crystal_scan: u32,
    pub ticks_since_dragon_seen: u32,
}

impl Default for StoredDragonFightV3 {
    fn default() -> Self {
        Self {
            dragon_killed: false,
            previously_killed: false,
            exit_portal: BlockPos { x: 0, y: 64, z: 0 },
            gateways: Vec::new(),
            remaining_gateways: Vec::new(),
            arena_initialized: false,
            crystals_alive: 0,
            dragon: None,
            respawn: None,
            boss_uuid: [0; 16],
            boss_progress: 1.0,
            boss_visible: false,
            ticks_since_crystal_scan: 0,
            ticks_since_dragon_seen: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredStackV3 {
    pub item: u32,
    pub count: u32,
    pub wear: Option<StoredToolWear>,
    pub components_payload: Vec<u8>,
}

impl StoredStackV3 {
    pub fn plain(item: u32, count: u32) -> Self {
        Self {
            item,
            count,
            wear: None,
            components_payload: Vec::new(),
        }
    }

    pub fn from_legacy(stack: StoredStack, remap_item: impl Fn(u32) -> u32) -> Self {
        Self {
            item: remap_item(stack.item),
            count: stack.count,
            wear: stack.wear,
            components_payload: Vec::new(),
        }
    }

    pub fn to_legacy(&self) -> StoredStack {
        StoredStack {
            item: self.item,
            count: self.count,
            wear: self.wear,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBlockEntityRecord {
    pub pos: BlockPos,
    pub be_type: u16,
    pub nbt_payload: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockEntityDisambiguationV3 {
    Furnace,
    Chest,
    TrappedChest,
    BrewingStand,
    EndGateway,
    Other(u16),
}

/// Disambiguates a [`StoredBlockEntityRecord`], separating legacy `ILC2\x01`
/// furnace payloads (which wrote `be_type = 2`) from canonical `trapped_chest` (`2`).
pub fn disambiguate_block_entity_v3(be: &StoredBlockEntityRecord) -> BlockEntityDisambiguationV3 {
    if be.nbt_payload.starts_with(b"ILC2") && be.nbt_payload.len() >= 5 {
        return match be.nbt_payload[4] {
            0 => BlockEntityDisambiguationV3::Chest,
            1 => BlockEntityDisambiguationV3::Furnace,
            _ => BlockEntityDisambiguationV3::Other(be.be_type),
        };
    }
    match be.be_type {
        BLOCK_ENTITY_TYPE_FURNACE | BLOCK_ENTITY_TYPE_SMOKER | BLOCK_ENTITY_TYPE_BLAST_FURNACE => {
            BlockEntityDisambiguationV3::Furnace
        }
        BLOCK_ENTITY_TYPE_CHEST => BlockEntityDisambiguationV3::Chest,
        BLOCK_ENTITY_TYPE_TRAPPED_CHEST => BlockEntityDisambiguationV3::TrappedChest,
        BLOCK_ENTITY_TYPE_BREWING_STAND => BlockEntityDisambiguationV3::BrewingStand,
        BLOCK_ENTITY_TYPE_END_GATEWAY => BlockEntityDisambiguationV3::EndGateway,
        other => BlockEntityDisambiguationV3::Other(other),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFurnaceV3 {
    pub pos: BlockPos,
    pub input: Option<StoredStackV3>,
    pub fuel: Option<StoredStackV3>,
    pub output: Option<StoredStackV3>,
    pub burn_time: u16,
    pub burn_duration: u16,
    pub cook_progress: u16,
    pub cook_total: u16,
    pub blast_or_smoker: u8,
}

impl Default for StoredFurnaceV3 {
    fn default() -> Self {
        Self {
            pos: BlockPos { x: 0, y: 0, z: 0 },
            input: None,
            fuel: None,
            output: None,
            burn_time: 0,
            burn_duration: 0,
            cook_progress: 0,
            cook_total: 200,
            blast_or_smoker: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredBrewingBottleV3 {
    pub item: u32,
    pub potion: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBrewingStandV3 {
    pub pos: BlockPos,
    pub bottles: [Option<StoredBrewingBottleV3>; REGION_BREWING_BOTTLES],
    pub reagent: Option<u32>,
    pub fuel_points: u8,
    pub brew_time: u16,
    pub last_reagent: Option<u32>,
}

impl Default for StoredBrewingStandV3 {
    fn default() -> Self {
        Self {
            pos: BlockPos { x: 0, y: 0, z: 0 },
            bottles: [None; REGION_BREWING_BOTTLES],
            reagent: None,
            fuel_points: 0,
            brew_time: 0,
            last_reagent: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredChestV3 {
    pub pos: BlockPos,
    pub be_type: u16,
    pub slots: [Option<StoredStackV3>; REGION_CHEST_SLOTS],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredEndGatewayV3 {
    pub pos: BlockPos,
    pub exit_portal: Option<BlockPos>,
    pub exact_teleport: bool,
    pub age: u64,
    pub teleport_cooldown: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredTickKindV3 {
    Block,
    Fluid(u8),
    FallingBlock,
    Redstone,
    Fire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredScheduledTickV3 {
    pub trigger_tick: u64,
    pub priority: i8,
    pub sequence: u64,
    pub pos: BlockPos,
    pub kind: StoredTickKindV3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredFluidTickV3 {
    pub trigger_tick: u64,
    pub pos: BlockPos,
    pub fluid_id: u8,
    pub priority: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredRedstoneTickV3 {
    pub target_tick: u64,
    pub priority: i8,
    pub seq: u64,
    pub pos: BlockPos,
    pub block_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredRedstoneBlockEventV3 {
    pub pos: BlockPos,
    pub block_id: u32,
    pub event_id: u8,
    pub param: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredTorchToggleV3 {
    pub pos: BlockPos,
    pub when: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoredMovingPistonV3 {
    pub pos: BlockPos,
    pub moved_state: u32,
    pub direction: u8,
    pub extending: bool,
    pub is_source_piston: bool,
    pub progress: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StoredRedstoneStateV3 {
    pub current_tick: u64,
    pub pending_ticks: Vec<StoredRedstoneTickV3>,
    pub pending_block_events: Vec<StoredRedstoneBlockEventV3>,
    pub torch_toggles: Vec<StoredTorchToggleV3>,
    pub comparator_outputs: Vec<(BlockPos, u8)>,
    pub hopper_cooldowns: Vec<(BlockPos, u8)>,
    pub moving_pistons: Vec<StoredMovingPistonV3>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredItemSlotV3 {
    pub item: u32,
    pub count: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredVillagerGossipV3 {
    pub target_uuid: [u8; 16],
    pub kind: u8,
    pub value: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredVillagerOfferV3 {
    pub trade_index: u16,
    pub base_cost_a_item: u32,
    pub base_cost_a_count: u8,
    pub cost_b_item: Option<u32>,
    pub cost_b_count: u8,
    pub result_item: u32,
    pub result_count: u8,
    pub uses: i32,
    pub max_uses: i32,
    pub xp: i32,
    pub special_price_diff: i32,
    pub price_multiplier: f32,
    pub demand: i32,
    pub enchantment_id: Option<u16>,
    pub enchantment_level: u8,
    pub potion_id: Option<String>,
    pub exploration_decoration: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredVillagerV3 {
    pub profession: u8,
    pub biome_type: u8,
    pub level: u8,
    pub xp: i32,
    pub offers: Vec<StoredVillagerOfferV3>,
    pub workstation_pos: Option<BlockPos>,
    pub bed_pos: Option<BlockPos>,
    pub restocks_today: u8,
    pub last_restock_day: u64,
    pub last_gossip_tick: u64,
    pub last_golem_detect_tick: u64,
    pub unhappy_counter: i32,
    pub gossips: Vec<StoredVillagerGossipV3>,
    pub is_sleeping: bool,
    pub is_wandering_trader: bool,
    pub despawn_delay: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredMobBrainV3 {
    pub is_baby: bool,
    pub age_ticks: i32,
    pub target_entity_id: Option<i32>,
    pub anger_ticks: u32,
    pub anger_target_uuid: Option<[u8; 16]>,
    pub attack_cooldown: u8,
    pub ranged_cooldown: u16,
    pub panic_ticks: u16,
    pub wander_timer: u16,
    pub wander_dir: [f64; 2],
    pub home_pos: Option<BlockPos>,
    pub tamed_owner: Option<[u8; 16]>,
    pub sitting: bool,
    pub collar_color: u8,
    pub wool_color: u8,
    pub sheared: bool,
    pub grass_eat_timer: u8,
    pub egg_lay_timer: u16,
    pub creeper_swell: i8,
    pub creeper_max_swell: i8,
    pub creeper_powered: bool,
    pub creeper_ignited: bool,
    pub slime_size: u8,
    pub jump_delay: u8,
    pub bee_has_nectar: bool,
    pub bee_stung: bool,
    pub bee_hive_pos: Option<BlockPos>,
    pub puff_state: u8,
    pub guardian_beam_ticks: u8,
    pub piglin_barter_ticks: u16,
    pub piglin_admiring_item: Option<u32>,
    pub hoglin_conversion_ticks: u16,
    pub warden_anger: u8,
    pub creaking_active: bool,
    pub shulker_peek: u8,
    pub shulker_attach_face: u8,
    pub player_created: bool,
    pub persistent: bool,
    pub villager: Option<Box<StoredVillagerV3>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredMountV3 {
    pub tamed: bool,
    pub owner_uuid: Option<[u8; 16]>,
    pub saddled: bool,
    pub has_chest: bool,
    pub temper: u8,
    pub max_temper: u8,
    pub variant: i32,
    pub jump_strength: f64,
    pub speed_bonus: f64,
    pub jump_charge: u8,
    pub is_rearing: bool,
    pub dash_cooldown: u16,
    pub is_sitting: bool,
    pub armor_item: Option<u32>,
    pub chest_slots: [Option<StoredItemSlotV3>; REGION_MOUNT_CHEST_SLOTS],
    pub wander_timer: u16,
    pub wander_dir: [f64; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredBoatV3 {
    pub wood: u8,
    pub has_chest: bool,
    pub paddle_left: bool,
    pub paddle_right: bool,
    pub delta_rotation: f32,
    pub bubble_time: i32,
    pub hurt_time: i32,
    pub hurt_dir: i32,
    pub damage: f32,
    pub chest_slots: Option<Box<[Option<StoredItemSlotV3>; REGION_CHEST_SLOTS]>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMinecartV3 {
    pub kind: u8,
    pub custom_block: Option<u32>,
    pub custom_offset: i32,
    pub tnt_fuse: i32,
    pub fuel_ticks: u16,
    pub chest_slots: Option<Box<[Option<StoredItemSlotV3>; REGION_CHEST_SLOTS]>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredProjectileV3 {
    pub kind: u8,
    pub owner_id: Option<i32>,
    pub target_id: Option<i32>,
    pub base_damage: f64,
    pub pierce_level: u8,
    pub loyalty: u8,
    pub in_ground: bool,
    pub pickup_allowed: bool,
    pub crit: bool,
    pub potion_effect_id: Option<u16>,
    pub effect_duration_ticks: u32,
    pub effect_amplifier: u8,
    pub explosion_power: f32,
    pub shake_ticks: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StoredEntityKindV3 {
    Player {
        crouching: bool,
        sprinting: bool,
        fall_flying: bool,
        held_item: Option<u32>,
        wearing_gold_armor: bool,
    },
    Mob(Box<StoredMobBrainV3>),
    Mount(Box<StoredMountV3>),
    Boat(StoredBoatV3),
    Minecart(StoredMinecartV3),
    Projectile(StoredProjectileV3),
    Item {
        item: u32,
        count: u8,
        pickup_delay: u16,
    },
    XpOrb {
        value: u32,
    },
    FallingBlock {
        block_state: u32,
        start_pos: BlockPos,
        hurt_entities: bool,
        fall_damage_per_distance: f32,
        max_fall_damage: i32,
    },
    PrimedTnt {
        fuse: u16,
        owner_id: Option<i32>,
        block_state: u32,
    },
    EndCrystal {
        beam_target: Option<BlockPos>,
        show_bottom: bool,
    },
    ArmorStand {
        small: bool,
        show_arms: bool,
        no_base_plate: bool,
        marker: bool,
        poses: [[f32; 3]; 6],
    },
    ItemFrame {
        facing: u8,
        item: Option<u32>,
        count: u8,
        rotation: u8,
        glowing: bool,
    },
    AreaEffectCloud {
        radius: f32,
        duration: u32,
        wait_time: u32,
        effect_id: u16,
        amplifier: u8,
    },
    LightningBolt {
        life_ticks: u16,
        flashes: u8,
        visual_only: bool,
    },
    FishingBobber {
        owner_id: i32,
        hooked_entity: Option<i32>,
        biting: bool,
    },
    GenericMisc,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredEntityInstanceV3 {
    pub entity_id: i32,
    pub head_yaw: f32,
    pub max_health: f32,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
    pub in_water: bool,
    pub in_lava: bool,
    pub air_ticks: i32,
    pub fire_ticks: i16,
    pub frozen_ticks: i32,
    pub invulnerable_ticks: u16,
    pub fall_distance: f32,
    pub age_ticks: u32,
    pub no_gravity: bool,
    pub silent: bool,
    pub riding_entity_id: Option<i32>,
    pub passenger_ids: Vec<i32>,
    pub pose: u8,
    pub custom_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StoredEntityRecord {
    pub type_id: u16,
    pub uuid: [u8; 16],
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub rotation: [f32; 2],
    pub health: f32,
    pub payload: Vec<u8>,
    pub instance: Option<StoredEntityInstanceV3>,
    pub kind: Option<StoredEntityKindV3>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredDimensionData {
    pub dimension_key: String,
    pub center: ChunkPos,
    pub block_deltas: Vec<(BlockPos, u32)>,
    pub block_entities: Vec<StoredBlockEntityRecord>,
    pub furnaces: Vec<StoredFurnaceV3>,
    pub brewing_stands: Vec<StoredBrewingStandV3>,
    pub chest_slots: Vec<StoredChestV3>,
    pub end_gateways: Vec<StoredEndGatewayV3>,
    pub entities: Vec<StoredEntityRecord>,
    pub scheduled_ticks: Vec<StoredScheduledTickV3>,
    pub fluid_ticks: Vec<StoredFluidTickV3>,
    pub redstone: StoredRedstoneStateV3,
    pub ground: StoredRegionGround,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredEffectV3 {
    pub effect_id: u8,
    pub amplifier: u8,
    pub duration_ticks: i32,
    pub ambient: bool,
    pub show_particles: bool,
    pub show_icon: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredPlayerV3 {
    /// Absent on old checkpoints. In particular Some(0) absorption is spent.
    pub gameplay: Option<StoredPlayerGameplay>,
    pub player_uuid: [u8; 16],
    pub dimension_key: String,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub rotation: [f32; 2],
    pub motion: Option<StoredRegionMotion>,
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    pub air_ticks: i16,
    pub xp_level: u32,
    pub xp_progress: f32,
    pub xp_total: u32,
    pub selected_slot: u8,
    pub respawn: Option<(String, BlockPos, bool)>,
    pub effects: Vec<StoredEffectV3>,
    pub inventory_max_count: u32,
    pub slots: [Option<StoredStackV3>; REGION_INVENTORY_SLOTS],
    pub ender_chest: [Option<StoredStackV3>; REGION_ENDER_CHEST_SLOTS],
    pub cursor: Option<StoredStackV3>,
    pub ledger: StoredRegionLedger,
}

/// The weather stream is followed by Overworld, Nether and End tick streams.
/// The three vibration queues use the same dimension order.
#[derive(Debug, Clone, PartialEq)]
pub struct TickSnapshot {
    pub warnings: std::collections::BTreeMap<[u8; 16], (u64, u8)>,
    pub streams: [[u64; 2]; 4],
    pub sculk: [ironleaf_sim::redstone::sculk::SculkSnapshot; 3],
}

/// Old servers only allocated 0..256, with no persistent survey data.
/// Reserve that entire range even for maps in offline or nested inventory.
/// New IDs are append-only, FIRST_SURVEY_ID plus the vector index.
pub const FIRST_SURVEY_ID: i32 = 256;
pub const MAX_SURVEYS: usize = 256;
pub const SURVEY_PIXELS: usize = 128 * 128;
pub const SURVEY_BYTES: usize = 9 + SURVEY_PIXELS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSurvey {
    pub dim: ironleaf_model::DimensionId,
    pub origin: ChunkPos,
    pub colors: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionCheckpointV3 {
    pub settings: Option<StoredWorldSettings>,
    pub surveys: Vec<StoredSurvey>,
    pub tick_snapshot: Option<Box<TickSnapshot>>,
    pub timers: Vec<(u64, String)>,
    pub generation: u64,
    pub seed: i64,
    pub world_revision: u64,
    pub world_time: i64,
    pub day_time: i64,
    pub weather: StoredWeatherV3,
    pub spawn_dimension: String,
    pub spawn_pos: BlockPos,
    pub dragon_fight: StoredDragonFightV3,
    pub dimensions: Vec<StoredDimensionData>,
    pub players: Vec<StoredPlayerV3>,
}

fn push_nbt_str(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes[..usize::from(len)]);
}

fn push_nbt_byte(out: &mut Vec<u8>, name: &str, val: i8) {
    out.push(1);
    push_nbt_str(out, name);
    out.push(val as u8);
}

#[cfg(test)]
fn push_nbt_short(out: &mut Vec<u8>, name: &str, val: i16) {
    out.push(2);
    push_nbt_str(out, name);
    out.extend_from_slice(&val.to_be_bytes());
}

fn push_nbt_int(out: &mut Vec<u8>, name: &str, val: i32) {
    out.push(3);
    push_nbt_str(out, name);
    out.extend_from_slice(&val.to_be_bytes());
}

fn push_nbt_float(out: &mut Vec<u8>, name: &str, val: f32) {
    out.push(5);
    push_nbt_str(out, name);
    out.extend_from_slice(&val.to_be_bytes());
}

fn push_nbt_string(out: &mut Vec<u8>, name: &str, val: &str) {
    out.push(8);
    push_nbt_str(out, name);
    push_nbt_str(out, val);
}

/// Parsed MC 26.3 (or legacy 1.20 Short-key) furnace timing/recipe metadata from an
/// unnamed-network `TAG_Compound` block-entity NBT payload.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParsedFurnaceNbtV3 {
    pub lit_time_remaining: i32,
    pub lit_total_time: i32,
    pub cooking_time_spent: i32,
    pub cooking_total_time: i32,
    pub speed_multiplier: f32,
    pub has_recipes_used: bool,
}

fn nbt_int_or_short(value: ValueView<'_>) -> Option<i32> {
    match value {
        ValueView::Int(v) => Some(v),
        ValueView::Short(v) => Some(i32::from(v)),
        _ => None,
    }
}

/// Parses furnace block-entity NBT (`TAG_Compound` in `UnnamedNetwork` mode),
/// preferring MC 26.3 keys (`lit_time_remaining`, `lit_total_time`,
/// `cooking_time_spent`, `cooking_total_time`, `speed_multiplier`, `RecipesUsed`)
/// while falling back to legacy 1.20 Short keys (`BurnTime`, `CookTime`,
/// `CookTimeTotal`) when older V2/V3 payloads are read.
pub fn parse_furnace_block_entity_nbt(nbt_payload: &[u8]) -> Option<ParsedFurnaceNbtV3> {
    let limits = NbtLimits {
        maximum_bytes: MAX_REGION_V3_BLOB_BYTES,
        maximum_depth: 16,
        maximum_tags: 4096,
        maximum_collection_length: 1024,
        maximum_string_bytes: 512,
    };
    let root = view_exact(nbt_payload, RootMode::UnnamedNetwork, limits).ok()?;
    let ValueView::Compound(compound) = root.value else {
        return None;
    };

    let mut lit_time_remaining: Option<i32> = None;
    let mut lit_total_time: Option<i32> = None;
    let mut cooking_time_spent: Option<i32> = None;
    let mut cooking_total_time: Option<i32> = None;
    let mut legacy_burn_time: Option<i32> = None;
    let mut legacy_cook_time: Option<i32> = None;
    let mut legacy_cook_total: Option<i32> = None;
    let mut speed_multiplier: f32 = 1.0;
    let mut has_recipes_used = false;

    for entry in compound.entries() {
        let entry = entry.ok()?;
        match entry.name {
            b"lit_time_remaining" => {
                if let Some(v) = nbt_int_or_short(entry.value) {
                    lit_time_remaining = Some(v);
                }
            }
            b"lit_total_time" => {
                if let Some(v) = nbt_int_or_short(entry.value) {
                    lit_total_time = Some(v);
                }
            }
            b"cooking_time_spent" => {
                if let Some(v) = nbt_int_or_short(entry.value) {
                    cooking_time_spent = Some(v);
                }
            }
            b"cooking_total_time" => {
                if let Some(v) = nbt_int_or_short(entry.value) {
                    cooking_total_time = Some(v);
                }
            }
            b"speed_multiplier" => {
                if let ValueView::FloatBits(bits) = entry.value {
                    let v = f32::from_bits(bits);
                    if v.is_finite() {
                        speed_multiplier = v;
                    }
                }
            }
            b"RecipesUsed" => {
                if matches!(entry.value, ValueView::Compound(_)) {
                    has_recipes_used = true;
                }
            }
            b"BurnTime" => {
                if let Some(v) = nbt_int_or_short(entry.value) {
                    legacy_burn_time = Some(v);
                }
            }
            b"CookTime" => {
                if let Some(v) = nbt_int_or_short(entry.value) {
                    legacy_cook_time = Some(v);
                }
            }
            b"CookTimeTotal" => {
                if let Some(v) = nbt_int_or_short(entry.value) {
                    legacy_cook_total = Some(v);
                }
            }
            _ => {}
        }
    }

    Some(ParsedFurnaceNbtV3 {
        lit_time_remaining: lit_time_remaining.or(legacy_burn_time).unwrap_or(0),
        lit_total_time: lit_total_time.or(legacy_burn_time).unwrap_or(0),
        cooking_time_spent: cooking_time_spent.or(legacy_cook_time).unwrap_or(0),
        cooking_total_time: cooking_total_time.or(legacy_cook_total).unwrap_or(0),
        speed_multiplier,
        has_recipes_used,
    })
}

/// Append 26.3 furnace fields to an open compound for a new or legacy furnace.
pub fn append_furnace_fields(nbt: &mut Vec<u8>, burn_time: u16, cook_time: u16) {
    push_nbt_int(nbt, "lit_time_remaining", i32::from(burn_time));
    push_nbt_int(nbt, "lit_total_time", i32::from(burn_time));
    push_nbt_int(nbt, "cooking_time_spent", i32::from(cook_time));
    push_nbt_int(nbt, "cooking_total_time", 200);
    push_nbt_float(nbt, "speed_multiplier", 1.0);
    nbt.push(10); // TAG_Compound "RecipesUsed"
    push_nbt_str(nbt, "RecipesUsed");
    nbt.push(0); // end RecipesUsed
}

/// Converts a legacy V2 [`StoredContainerRecord`] (`Chest`/`Furnace`) into a canonical
/// MC 26.3 [`StoredBlockEntityRecord`] with an unnamed-network `TAG_Compound` payload.
pub fn upgrade_v2_container_to_block_entity(
    container: &StoredContainerRecord,
    remap_item: impl Fn(u32) -> u32,
) -> StoredBlockEntityRecord {
    let (be_type, type_name) = match container.kind {
        StoredContainerKind::Furnace => (
            ironleaf_model::blocks::block_entity_type_from_name("furnace").map_or(0, |id| id.0),
            "minecraft:furnace",
        ),
        StoredContainerKind::Chest => (
            ironleaf_model::blocks::block_entity_type_from_name("chest").map_or(1, |id| id.0),
            "minecraft:chest",
        ),
    };
    let mut nbt = Vec::with_capacity(128);
    nbt.push(0x0a); // TAG_Compound (unnamed network root)
    push_nbt_string(&mut nbt, "id", type_name);
    push_nbt_int(&mut nbt, "x", container.position.x);
    push_nbt_int(&mut nbt, "y", container.position.y);
    push_nbt_int(&mut nbt, "z", container.position.z);
    push_nbt_byte(&mut nbt, "keepPacked", 0);
    if container.kind == StoredContainerKind::Furnace {
        append_furnace_fields(&mut nbt, container.burn_time, container.cook_time);
    }

    let populated: Vec<(u8, u32, u32, Option<StoredToolWear>)> = container
        .slots
        .iter()
        .enumerate()
        .filter_map(|(idx, slot)| {
            let st = (*slot)?;
            let slot_byte = u8::try_from(idx).ok()?;
            Some((slot_byte, remap_item(st.item), st.count, st.wear))
        })
        .collect();
    nbt.push(9); // TAG_List
    push_nbt_str(&mut nbt, "Items");
    if populated.is_empty() {
        nbt.push(0); // TAG_End
        nbt.extend_from_slice(&0_i32.to_be_bytes());
    } else {
        nbt.push(10); // TAG_Compound
        nbt.extend_from_slice(&(populated.len() as i32).to_be_bytes());
        for (slot_byte, item_id, count, wear) in populated {
            push_nbt_byte(&mut nbt, "Slot", slot_byte as i8);
            let item_name = ironleaf_model::VanillaItemId::from_raw(item_id)
                .and_then(ironleaf_model::items::item_name)
                .unwrap_or("stone");
            let full_item = format!("minecraft:{item_name}");
            push_nbt_string(&mut nbt, "id", &full_item);
            push_nbt_int(&mut nbt, "count", count.min(i32::MAX as u32) as i32);
            if let Some(w) = wear {
                nbt.push(10); // TAG_Compound "components"
                push_nbt_str(&mut nbt, "components");
                push_nbt_int(
                    &mut nbt,
                    "minecraft:damage",
                    w.damage.min(i32::MAX as u32) as i32,
                );
                nbt.push(0); // end components
            }
            nbt.push(0); // end item compound
        }
    }
    nbt.push(0); // end root compound

    StoredBlockEntityRecord {
        pos: container.position,
        be_type,
        nbt_payload: nbt,
    }
}

impl RegionCheckpointV3 {
    /// Losslessly upgrade an `ILRG v2` checkpoint into `ILRG v3`, remapping legacy
    /// `normal_region` block-state and item IDs into canonical MC 26.3 IDs under
    /// `minecraft:overworld`, and upgrading containers into `StoredBlockEntityRecord`s.
    pub fn from_v2(
        v2: &RegionCheckpointV2,
        remap_block: impl Fn(BlockState) -> u32,
        remap_item: impl Fn(u32) -> u32,
    ) -> Self {
        let mut block_deltas: Vec<(BlockPos, u32)> = v2
            .block_deltas
            .iter()
            .map(|&(pos, st)| (pos, remap_block(st)))
            .collect();
        block_deltas.sort_unstable_by_key(|&(pos, _)| block_pos_key(pos));
        block_deltas.dedup_by_key(|(pos, _)| *pos);

        let mut block_entities: Vec<StoredBlockEntityRecord> = v2
            .containers
            .iter()
            .map(|c| upgrade_v2_container_to_block_entity(c, &remap_item))
            .collect();
        block_entities.sort_unstable_by_key(|be| block_pos_key(be.pos));

        let mut ground = v2.ground.clone();
        for entry in &mut ground.entries {
            entry.stack.item = remap_item(entry.stack.item);
        }

        let players = v2
            .players
            .iter()
            .map(|p| {
                let slots: [Option<StoredStackV3>; REGION_INVENTORY_SLOTS] =
                    core::array::from_fn(|i| {
                        p.slots[i].map(|s| StoredStackV3::from_legacy(s, &remap_item))
                    });
                let ender_chest: [Option<StoredStackV3>; REGION_ENDER_CHEST_SLOTS] =
                    core::array::from_fn(|_| None);
                let position = p.motion.map_or(
                    [
                        f64::from(p.actor_position.x) + 0.5,
                        f64::from(p.actor_position.y),
                        f64::from(p.actor_position.z) + 0.5,
                    ],
                    |m| m.position,
                );
                let mut ledger = p.ledger;
                ledger.material_state = remap_block(BlockState(ledger.material_state));
                ledger.resource_item = remap_item(ledger.resource_item);
                ledger.tool_item = remap_item(ledger.tool_item);

                StoredPlayerV3 {
                    gameplay: None,
                    player_uuid: p.player_uuid,
                    dimension_key: "minecraft:overworld".to_owned(),
                    position,
                    velocity: [0.0, p.motion.map_or(0.0, |m| m.vertical_velocity), 0.0],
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
                    ender_chest,
                    cursor: p.cursor.map(|s| StoredStackV3::from_legacy(s, &remap_item)),
                    ledger,
                }
            })
            .collect();

        let spawn_pos = v2
            .players
            .first()
            .map_or(BlockPos { x: 8, y: 65, z: 8 }, |p| p.actor_position);

        let mut furnaces = Vec::new();
        let mut chest_slots = Vec::new();
        for c in &v2.containers {
            match c.kind {
                StoredContainerKind::Chest => {
                    let slots = core::array::from_fn(|i| {
                        c.slots
                            .get(i)
                            .and_then(|s| *s)
                            .map(|s| StoredStackV3::from_legacy(s, &remap_item))
                    });
                    chest_slots.push(StoredChestV3 {
                        pos: c.position,
                        be_type: BLOCK_ENTITY_TYPE_CHEST,
                        slots,
                    });
                }
                StoredContainerKind::Furnace => {
                    let map_slot = |idx: usize| {
                        c.slots
                            .get(idx)
                            .and_then(|s| *s)
                            .map(|s| StoredStackV3::from_legacy(s, &remap_item))
                    };
                    furnaces.push(StoredFurnaceV3 {
                        pos: c.position,
                        input: map_slot(0),
                        fuel: map_slot(1),
                        output: map_slot(2),
                        burn_time: c.burn_time,
                        burn_duration: c.burn_time,
                        cook_progress: c.cook_time,
                        cook_total: 200,
                        blast_or_smoker: 0,
                    });
                }
            }
        }
        furnaces.sort_unstable_by_key(|f| block_pos_key(f.pos));
        chest_slots.sort_unstable_by_key(|c| block_pos_key(c.pos));

        Self {
            settings: None,
            surveys: Vec::new(),
            tick_snapshot: None,
            timers: Vec::new(),
            generation: v2.generation,
            seed: v2.seed,
            world_revision: v2.world_revision,
            world_time: v2.world_time,
            day_time: v2.day_time,
            weather: StoredWeatherV3::default(),
            spawn_dimension: "minecraft:overworld".to_owned(),
            spawn_pos,
            dragon_fight: StoredDragonFightV3::default(),
            dimensions: vec![StoredDimensionData {
                dimension_key: "minecraft:overworld".to_owned(),
                center: v2.center,
                block_deltas,
                block_entities,
                furnaces,
                brewing_stands: Vec::new(),
                chest_slots,
                end_gateways: Vec::new(),
                entities: Vec::new(),
                scheduled_ticks: Vec::new(),
                fluid_ticks: Vec::new(),
                redstone: StoredRedstoneStateV3::default(),
                ground,
            }],
            players,
        }
    }

    /// Losslessly upgrade an `ILRG v1` checkpoint into `ILRG v3`.
    pub fn from_v1(
        v1: &RegionCheckpointV1,
        remap_block: impl Fn(BlockState) -> u32,
        remap_item: impl Fn(u32) -> u32,
    ) -> Self {
        let v2 = RegionCheckpointV2::from_v1(v1);
        Self::from_v2(&v2, remap_block, remap_item)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionCheckpointError {
    Truncated,
    InvalidMagic,
    PayloadLengthMismatch,
    CrcMismatch { expected: u32, actual: u32 },
    ByteLimit,
    TrailingBytes,
    InvalidGeneration,
    InvalidSelectedSlot,
    InvalidRotation,
    InvalidMotion,
    InvalidMotionFlags,
    InvalidInventoryMaxCount,
    InvalidStack,
    InvalidPlayerHealth,
    InvalidPlayerFood,
    InvalidPlayerSaturation,
    PlayerLimit,
    DuplicatePlayer,
    ContainerLimit,
    DuplicateContainer,
    ContainerSlotLimit,
    InvalidContainerKind,
    GroundItemLimit,
    BlockDeltaLimit,
    UnsortedBlockDeltas,
    DuplicateBlockDelta,
    InvalidTag,
    SizeOverflow,
    AllocationCapacity,
    DimensionLimit,
    DuplicateDimension,
    InvalidDimensionKey,
    BlockEntityLimit,
    DuplicateBlockEntity,
    EntityLimit,
    EffectLimit,
    GatewayLimit,
    BlobLimit,
    InvalidPlayerPosition,
    InvalidPlayerExhaustion,
    InvalidPlayerXp,
    InvalidRespawn,
    InvalidEntity,
    InvalidDragonFight,
    TickLimit,
    InvalidUtf8,
    Wire(WireError),
}

impl From<WireError> for RegionCheckpointError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

/// Standard IEEE CRC32 (reflected polynomial `0xEDB88320`).
pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    crc32_update(0, bytes)
}

fn crc32_update(initial: u32, bytes: &[u8]) -> u32 {
    let mut crc = !initial;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (CRC32_POLY_REVERSED & mask);
        }
    }
    !crc
}

fn header_and_payload_crc32(header_prefix: &[u8], payload: &[u8]) -> u32 {
    let partial = crc32_update(0, header_prefix);
    crc32_update(partial, payload)
}

fn validate_stack(stack: StoredStack, max_count: Option<u32>) -> Result<(), RegionCheckpointError> {
    if stack.count == 0 {
        return Err(RegionCheckpointError::InvalidStack);
    }
    if let Some(limit) = max_count
        && stack.count > limit
    {
        return Err(RegionCheckpointError::InvalidStack);
    }
    if let Some(wear) = stack.wear
        && (wear.maximum == 0 || wear.damage >= wear.maximum || stack.count != 1)
    {
        return Err(RegionCheckpointError::InvalidStack);
    }
    Ok(())
}

fn block_pos_key(pos: BlockPos) -> (i32, i32, i32) {
    (pos.x, pos.y, pos.z)
}

fn validate_player_fields(
    selected_slot: u8,
    rotation: [f32; 2],
    motion: Option<StoredRegionMotion>,
    inventory_max_count: u32,
    slots: &[Option<StoredStack>; REGION_INVENTORY_SLOTS],
    cursor: Option<StoredStack>,
) -> Result<(), RegionCheckpointError> {
    if selected_slot >= 9 {
        return Err(RegionCheckpointError::InvalidSelectedSlot);
    }
    let [yaw, pitch] = rotation;
    if !yaw.is_finite() || !pitch.is_finite() || !(-90.0..=90.0).contains(&pitch) {
        return Err(RegionCheckpointError::InvalidRotation);
    }
    if let Some(motion) = motion
        && (!motion.position.iter().all(|v| v.is_finite()) || !motion.vertical_velocity.is_finite())
    {
        return Err(RegionCheckpointError::InvalidMotion);
    }
    if inventory_max_count == 0 {
        return Err(RegionCheckpointError::InvalidInventoryMaxCount);
    }
    for stack in slots.iter().flatten() {
        validate_stack(*stack, Some(inventory_max_count))?;
    }
    if let Some(cursor) = cursor {
        validate_stack(cursor, Some(inventory_max_count))?;
    }
    Ok(())
}

fn validate_ground_and_deltas(
    ground: &StoredRegionGround,
    block_deltas: &[(BlockPos, BlockState)],
) -> Result<(), RegionCheckpointError> {
    if ground.entries.len() > MAX_REGION_GROUND_ITEMS {
        return Err(RegionCheckpointError::GroundItemLimit);
    }
    for entry in &ground.entries {
        validate_stack(entry.stack, None)?;
    }
    if block_deltas.len() > MAX_REGION_DELTAS {
        return Err(RegionCheckpointError::BlockDeltaLimit);
    }
    let mut previous: Option<(i32, i32, i32)> = None;
    for &(pos, _) in block_deltas {
        let key = block_pos_key(pos);
        if let Some(prev) = previous {
            if key == prev {
                return Err(RegionCheckpointError::DuplicateBlockDelta);
            }
            if key < prev {
                return Err(RegionCheckpointError::UnsortedBlockDeltas);
            }
        }
        previous = Some(key);
    }
    Ok(())
}

fn validate_checkpoint(checkpoint: &RegionCheckpointV1) -> Result<(), RegionCheckpointError> {
    if checkpoint.generation < 1 {
        return Err(RegionCheckpointError::InvalidGeneration);
    }
    validate_player_fields(
        checkpoint.selected_slot,
        checkpoint.rotation,
        checkpoint.motion,
        checkpoint.inventory_max_count,
        &checkpoint.slots,
        checkpoint.cursor,
    )?;
    validate_ground_and_deltas(&checkpoint.ground, &checkpoint.block_deltas)
}

fn validate_checkpoint_v2(checkpoint: &RegionCheckpointV2) -> Result<(), RegionCheckpointError> {
    if checkpoint.generation < 1 {
        return Err(RegionCheckpointError::InvalidGeneration);
    }
    if checkpoint.players.len() > MAX_REGION_V2_PLAYERS {
        return Err(RegionCheckpointError::PlayerLimit);
    }
    for (idx, player) in checkpoint.players.iter().enumerate() {
        if checkpoint.players[..idx]
            .iter()
            .any(|other| other.player_uuid == player.player_uuid)
        {
            return Err(RegionCheckpointError::DuplicatePlayer);
        }
        if !player.health.is_finite() || player.health < 0.0 {
            return Err(RegionCheckpointError::InvalidPlayerHealth);
        }
        if player.food < 0 || player.food > 20 {
            return Err(RegionCheckpointError::InvalidPlayerFood);
        }
        if !player.saturation.is_finite() || player.saturation < 0.0 {
            return Err(RegionCheckpointError::InvalidPlayerSaturation);
        }
        validate_player_fields(
            player.selected_slot,
            player.rotation,
            player.motion,
            player.inventory_max_count,
            &player.slots,
            player.cursor,
        )?;
    }
    if checkpoint.containers.len() > MAX_REGION_V2_CONTAINERS {
        return Err(RegionCheckpointError::ContainerLimit);
    }
    for (idx, container) in checkpoint.containers.iter().enumerate() {
        if checkpoint.containers[..idx]
            .iter()
            .any(|other| other.position == container.position)
        {
            return Err(RegionCheckpointError::DuplicateContainer);
        }
        if container.slots.len() > MAX_CONTAINER_SLOTS {
            return Err(RegionCheckpointError::ContainerSlotLimit);
        }
        for stack in container.slots.iter().flatten() {
            validate_stack(*stack, None)?;
        }
    }
    validate_ground_and_deltas(&checkpoint.ground, &checkpoint.block_deltas)
}

fn validate_string_v3(s: &str) -> Result<(), RegionCheckpointError> {
    if s.is_empty() || s.len() > MAX_REGION_V3_STRING_BYTES {
        return Err(RegionCheckpointError::InvalidDimensionKey);
    }
    Ok(())
}

fn validate_stack_v3(
    stack: &StoredStackV3,
    max_count: Option<u32>,
) -> Result<(), RegionCheckpointError> {
    if stack.count == 0 {
        return Err(RegionCheckpointError::InvalidStack);
    }
    if let Some(limit) = max_count {
        let effective_limit = limit.max(MAX_VANILLA_STACK_COUNT_V3);
        if stack.count > effective_limit {
            return Err(RegionCheckpointError::InvalidStack);
        }
    }
    if stack.components_payload.len() > MAX_REGION_V3_BLOB_BYTES {
        return Err(RegionCheckpointError::BlobLimit);
    }
    Ok(())
}

fn validate_opt_string_v3(s: Option<&String>) -> Result<(), RegionCheckpointError> {
    if let Some(text) = s
        && text.len() > MAX_REGION_V3_STRING_BYTES
    {
        return Err(RegionCheckpointError::InvalidEntity);
    }
    Ok(())
}

pub(crate) fn validate_entity_instance_v3(
    inst: &StoredEntityInstanceV3,
) -> Result<(), RegionCheckpointError> {
    if !inst.head_yaw.is_finite()
        || !inst.max_health.is_finite()
        || inst.max_health < 0.0
        || !inst.fall_distance.is_finite()
    {
        return Err(RegionCheckpointError::InvalidEntity);
    }
    if inst.passenger_ids.len() > MAX_REGION_V3_PASSENGERS {
        return Err(RegionCheckpointError::EntityLimit);
    }
    validate_opt_string_v3(inst.custom_name.as_ref())?;
    Ok(())
}

pub(crate) fn validate_entity_kind_v3(
    kind: &StoredEntityKindV3,
) -> Result<(), RegionCheckpointError> {
    match kind {
        StoredEntityKindV3::Mob(brain) => {
            if !brain.wander_dir.iter().all(|v| v.is_finite()) {
                return Err(RegionCheckpointError::InvalidEntity);
            }
            if let Some(villager) = &brain.villager {
                if villager.offers.len() > MAX_REGION_V3_VILLAGER_OFFERS
                    || villager.gossips.len() > MAX_REGION_V3_VILLAGER_GOSSIPS
                {
                    return Err(RegionCheckpointError::EntityLimit);
                }
                for offer in &villager.offers {
                    if !offer.price_multiplier.is_finite() {
                        return Err(RegionCheckpointError::InvalidEntity);
                    }
                    validate_opt_string_v3(offer.potion_id.as_ref())?;
                    validate_opt_string_v3(offer.exploration_decoration.as_ref())?;
                }
            }
        }
        StoredEntityKindV3::Mount(mount) => {
            if !mount.jump_strength.is_finite()
                || !mount.speed_bonus.is_finite()
                || !mount.wander_dir.iter().all(|v| v.is_finite())
            {
                return Err(RegionCheckpointError::InvalidEntity);
            }
        }
        StoredEntityKindV3::Boat(boat) => {
            if !boat.delta_rotation.is_finite() || !boat.damage.is_finite() {
                return Err(RegionCheckpointError::InvalidEntity);
            }
        }
        StoredEntityKindV3::Projectile(proj) => {
            if !proj.base_damage.is_finite() || !proj.explosion_power.is_finite() {
                return Err(RegionCheckpointError::InvalidEntity);
            }
        }
        StoredEntityKindV3::FallingBlock {
            fall_damage_per_distance,
            ..
        } => {
            if !fall_damage_per_distance.is_finite() {
                return Err(RegionCheckpointError::InvalidEntity);
            }
        }
        StoredEntityKindV3::ArmorStand { poses, .. } => {
            if !poses.iter().flatten().all(|v| v.is_finite()) {
                return Err(RegionCheckpointError::InvalidEntity);
            }
        }
        StoredEntityKindV3::AreaEffectCloud { radius, .. } => {
            if !radius.is_finite() {
                return Err(RegionCheckpointError::InvalidEntity);
            }
        }
        StoredEntityKindV3::Player { .. }
        | StoredEntityKindV3::Minecart(_)
        | StoredEntityKindV3::Item { .. }
        | StoredEntityKindV3::XpOrb { .. }
        | StoredEntityKindV3::PrimedTnt { .. }
        | StoredEntityKindV3::EndCrystal { .. }
        | StoredEntityKindV3::ItemFrame { .. }
        | StoredEntityKindV3::LightningBolt { .. }
        | StoredEntityKindV3::FishingBobber { .. }
        | StoredEntityKindV3::GenericMisc => {}
    }
    Ok(())
}

fn validate_checkpoint_v3(checkpoint: &RegionCheckpointV3) -> Result<(), RegionCheckpointError> {
    if checkpoint
        .settings
        .as_ref()
        .is_some_and(|v| v.difficulty > 3)
    {
        return Err(RegionCheckpointError::InvalidTag);
    }
    if checkpoint.surveys.len() > MAX_SURVEYS
        || checkpoint.surveys.iter().any(|map| {
            map.colors.len() != SURVEY_PIXELS
                || [map.origin.x, map.origin.z]
                    .iter()
                    .any(|&v| v.unsigned_abs() > 1_875_004 || v.rem_euclid(8) != 4)
        })
    {
        return Err(RegionCheckpointError::InvalidTag);
    }
    if let Some(snapshot) = &checkpoint.tick_snapshot
        && (snapshot.warnings.len() > MAX_REGION_V2_PLAYERS
            || snapshot
                .warnings
                .values()
                .any(|&(_, level)| !(1..=4).contains(&level))
            || snapshot.streams.contains(&[0, 0])
            || snapshot.sculk.iter().any(|s| !s.valid()))
    {
        return Err(RegionCheckpointError::InvalidTag);
    }
    if checkpoint.timers.len() > 4096 {
        return Err(RegionCheckpointError::TickLimit);
    }
    let mut seen_timers = std::collections::BTreeSet::new();
    for (tick, name) in &checkpoint.timers {
        if name.is_empty() || name.len() > 256 || !seen_timers.insert((*tick, name)) {
            return Err(RegionCheckpointError::InvalidTag);
        }
    }

    if checkpoint.generation < 1 {
        return Err(RegionCheckpointError::InvalidGeneration);
    }
    if !checkpoint.weather.rain_level.is_finite()
        || !(0.0..=1.0).contains(&checkpoint.weather.rain_level)
        || !checkpoint.weather.thunder_level.is_finite()
        || !(0.0..=1.0).contains(&checkpoint.weather.thunder_level)
    {
        return Err(RegionCheckpointError::InvalidGeneration);
    }
    validate_string_v3(&checkpoint.spawn_dimension)?;
    if checkpoint.dragon_fight.gateways.len() > MAX_REGION_V3_GATEWAYS
        || checkpoint.dragon_fight.remaining_gateways.len() > MAX_REGION_V3_GATEWAYS
    {
        return Err(RegionCheckpointError::GatewayLimit);
    }
    if !checkpoint.dragon_fight.boss_progress.is_finite()
        || !(0.0..=1.0).contains(&checkpoint.dragon_fight.boss_progress)
    {
        return Err(RegionCheckpointError::InvalidDragonFight);
    }
    if let Some(ref dragon) = checkpoint.dragon_fight.dragon
        && (dragon.phase > 10
            || !dragon.sitting_damage_received.is_finite()
            || !dragon.flap_time.is_finite()
            || !dragon.target_pos.iter().all(|v| v.is_finite()))
    {
        return Err(RegionCheckpointError::InvalidDragonFight);
    }
    if let Some(ref respawn) = checkpoint.dragon_fight.respawn
        && respawn.stage > 4
    {
        return Err(RegionCheckpointError::InvalidDragonFight);
    }
    if checkpoint.dimensions.len() > MAX_REGION_V3_DIMENSIONS {
        return Err(RegionCheckpointError::DimensionLimit);
    }
    for (idx, dim) in checkpoint.dimensions.iter().enumerate() {
        validate_string_v3(&dim.dimension_key)?;
        if checkpoint.dimensions[..idx]
            .iter()
            .any(|other| other.dimension_key == dim.dimension_key)
        {
            return Err(RegionCheckpointError::DuplicateDimension);
        }
        if dim.ground.entries.len() > MAX_REGION_GROUND_ITEMS {
            return Err(RegionCheckpointError::GroundItemLimit);
        }
        for entry in &dim.ground.entries {
            validate_stack(entry.stack, None)?;
        }
        if dim.block_deltas.len() > MAX_REGION_DELTAS {
            return Err(RegionCheckpointError::BlockDeltaLimit);
        }
        let mut prev_pos: Option<(i32, i32, i32)> = None;
        for &(pos, _) in &dim.block_deltas {
            let key = block_pos_key(pos);
            if let Some(prev) = prev_pos {
                if key == prev {
                    return Err(RegionCheckpointError::DuplicateBlockDelta);
                }
                if key < prev {
                    return Err(RegionCheckpointError::UnsortedBlockDeltas);
                }
            }
            prev_pos = Some(key);
        }
        if dim.block_entities.len() > MAX_REGION_V3_BLOCK_ENTITIES {
            return Err(RegionCheckpointError::BlockEntityLimit);
        }
        for (be_idx, be) in dim.block_entities.iter().enumerate() {
            if dim.block_entities[..be_idx]
                .iter()
                .any(|other| other.pos == be.pos)
            {
                return Err(RegionCheckpointError::DuplicateBlockEntity);
            }
            if be.nbt_payload.len() > MAX_REGION_V3_BLOB_BYTES {
                return Err(RegionCheckpointError::BlobLimit);
            }
        }
        if dim.furnaces.len() > MAX_REGION_V3_BLOCK_ENTITIES {
            return Err(RegionCheckpointError::BlockEntityLimit);
        }
        for (f_idx, furnace) in dim.furnaces.iter().enumerate() {
            if dim.furnaces[..f_idx]
                .iter()
                .any(|other| other.pos == furnace.pos)
            {
                return Err(RegionCheckpointError::DuplicateBlockEntity);
            }
            for slot in [&furnace.input, &furnace.fuel, &furnace.output]
                .into_iter()
                .flatten()
            {
                validate_stack_v3(slot, None)?;
            }
        }
        if dim.brewing_stands.len() > MAX_REGION_V3_BLOCK_ENTITIES {
            return Err(RegionCheckpointError::BlockEntityLimit);
        }
        for (b_idx, stand) in dim.brewing_stands.iter().enumerate() {
            if dim.brewing_stands[..b_idx]
                .iter()
                .any(|other| other.pos == stand.pos)
            {
                return Err(RegionCheckpointError::DuplicateBlockEntity);
            }
        }
        if dim.chest_slots.len() > MAX_REGION_V3_BLOCK_ENTITIES {
            return Err(RegionCheckpointError::BlockEntityLimit);
        }
        for (c_idx, chest) in dim.chest_slots.iter().enumerate() {
            if dim.chest_slots[..c_idx]
                .iter()
                .any(|other| other.pos == chest.pos)
            {
                return Err(RegionCheckpointError::DuplicateBlockEntity);
            }
            for stack in chest.slots.iter().flatten() {
                validate_stack_v3(stack, None)?;
            }
        }
        if dim.end_gateways.len() > MAX_REGION_V3_BLOCK_ENTITIES {
            return Err(RegionCheckpointError::BlockEntityLimit);
        }
        for (g_idx, gw) in dim.end_gateways.iter().enumerate() {
            if dim.end_gateways[..g_idx]
                .iter()
                .any(|other| other.pos == gw.pos)
            {
                return Err(RegionCheckpointError::DuplicateBlockEntity);
            }
        }
        if dim.scheduled_ticks.len() > MAX_REGION_V3_TICKS
            || dim.fluid_ticks.len() > MAX_REGION_V3_TICKS
            || dim.redstone.pending_ticks.len() > MAX_PENDING_REDSTONE_TICKS
            || dim.redstone.pending_block_events.len() > MAX_REGION_V3_TICKS
            || dim.redstone.torch_toggles.len() > MAX_REGION_V3_TICKS
        {
            return Err(RegionCheckpointError::TickLimit);
        }
        if dim.redstone.comparator_outputs.len() > MAX_REGION_V3_BLOCK_ENTITIES
            || dim.redstone.hopper_cooldowns.len() > MAX_REGION_V3_BLOCK_ENTITIES
            || dim.redstone.moving_pistons.len() > MAX_REGION_V3_BLOCK_ENTITIES
        {
            return Err(RegionCheckpointError::BlockEntityLimit);
        }
        for piston in &dim.redstone.moving_pistons {
            if !piston.progress.is_finite() {
                return Err(RegionCheckpointError::InvalidEntity);
            }
        }
        if dim.entities.len() > MAX_REGION_V3_ENTITIES {
            return Err(RegionCheckpointError::EntityLimit);
        }
        for ent in &dim.entities {
            if !ent.position.iter().all(|v| v.is_finite())
                || !ent.velocity.iter().all(|v| v.is_finite())
                || !ent.rotation.iter().all(|v| v.is_finite())
                || !ent.health.is_finite()
                || ent.health < 0.0
            {
                return Err(RegionCheckpointError::InvalidEntity);
            }
            if ent.payload.len() > MAX_REGION_V3_BLOB_BYTES {
                return Err(RegionCheckpointError::BlobLimit);
            }
            if let Some(ref inst) = ent.instance {
                validate_entity_instance_v3(inst)?;
            }
            if let Some(ref kind) = ent.kind {
                validate_entity_kind_v3(kind)?;
            }
        }
    }
    if checkpoint.players.len() > MAX_REGION_V2_PLAYERS {
        return Err(RegionCheckpointError::PlayerLimit);
    }
    for (idx, player) in checkpoint.players.iter().enumerate() {
        if checkpoint.players[..idx]
            .iter()
            .any(|other| other.player_uuid == player.player_uuid)
        {
            return Err(RegionCheckpointError::DuplicatePlayer);
        }
        validate_player_v3(player)?;
    }
    Ok(())
}

pub(crate) fn validate_player_v3(player: &StoredPlayerV3) -> Result<(), RegionCheckpointError> {
    gameplay::validate_player(player)?;
    validate_string_v3(&player.dimension_key)?;
    if !player.position.iter().all(|v| v.is_finite())
        || !player.velocity.iter().all(|v| v.is_finite())
    {
        return Err(RegionCheckpointError::InvalidPlayerPosition);
    }
    if player.selected_slot >= 9 {
        return Err(RegionCheckpointError::InvalidSelectedSlot);
    }
    let [yaw, pitch] = player.rotation;
    if !yaw.is_finite() || !pitch.is_finite() || !(-90.0..=90.0).contains(&pitch) {
        return Err(RegionCheckpointError::InvalidRotation);
    }
    if let Some(motion) = player.motion
        && (!motion.position.iter().all(|v| v.is_finite()) || !motion.vertical_velocity.is_finite())
    {
        return Err(RegionCheckpointError::InvalidMotion);
    }
    if !player.health.is_finite() || player.health < 0.0 {
        return Err(RegionCheckpointError::InvalidPlayerHealth);
    }
    if player.food < 0 || player.food > 20 {
        return Err(RegionCheckpointError::InvalidPlayerFood);
    }
    if !player.saturation.is_finite() || player.saturation < 0.0 {
        return Err(RegionCheckpointError::InvalidPlayerSaturation);
    }
    if !player.exhaustion.is_finite() || player.exhaustion < 0.0 {
        return Err(RegionCheckpointError::InvalidPlayerExhaustion);
    }
    if !player.xp_progress.is_finite() || !(0.0..=1.0).contains(&player.xp_progress) {
        return Err(RegionCheckpointError::InvalidPlayerXp);
    }
    if let Some((ref rdim, _, _)) = player.respawn {
        validate_string_v3(rdim)?;
    }
    if player.effects.len() > MAX_REGION_V3_EFFECTS {
        return Err(RegionCheckpointError::EffectLimit);
    }
    if player.inventory_max_count == 0 {
        return Err(RegionCheckpointError::InvalidInventoryMaxCount);
    }
    for stack in player.slots.iter().flatten() {
        validate_stack_v3(stack, Some(player.inventory_max_count))?;
    }
    for stack in player.ender_chest.iter().flatten() {
        validate_stack_v3(stack, Some(player.inventory_max_count))?;
    }
    if let Some(ref cursor) = player.cursor {
        validate_stack_v3(cursor, Some(player.inventory_max_count))?;
    }
    Ok(())
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_i64(out: &mut Vec<u8>, value: i64) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_block_pos(out: &mut Vec<u8>, pos: BlockPos) {
    push_i32(out, pos.x);
    push_i32(out, pos.y);
    push_i32(out, pos.z);
}

fn push_stack(out: &mut Vec<u8>, stack: StoredStack) {
    push_u32(out, stack.item);
    push_u32(out, stack.count);
    match stack.wear {
        None => out.push(0),
        Some(wear) => {
            out.push(1);
            push_u32(out, wear.damage);
            push_u32(out, wear.maximum);
        }
    }
}

fn push_opt_stack(out: &mut Vec<u8>, stack: Option<StoredStack>) {
    match stack {
        None => out.push(0),
        Some(stack) => {
            out.push(1);
            push_stack(out, stack);
        }
    }
}

fn push_motion(out: &mut Vec<u8>, motion: Option<StoredRegionMotion>) {
    match motion {
        None => out.push(0),
        Some(m) => {
            out.push(1);
            for coord in m.position {
                push_u64(out, coord.to_bits());
            }
            push_u64(out, m.vertical_velocity.to_bits());
            let mut flags = 0u8;
            if m.grounded {
                flags |= MOTION_FLAG_GROUNDED;
            }
            if m.jump_held {
                flags |= MOTION_FLAG_JUMP_HELD;
            }
            if m.crouching {
                flags |= MOTION_FLAG_CROUCHING;
            }
            if m.sprinting {
                flags |= MOTION_FLAG_SPRINTING;
            }
            if m.jump_requested {
                flags |= MOTION_FLAG_JUMP_REQUESTED;
            }
            out.push(flags);
            out.push(m.jump_delay);
        }
    }
}

fn push_ground(
    out: &mut Vec<u8>,
    ground: &StoredRegionGround,
) -> Result<(), RegionCheckpointError> {
    push_u64(out, ground.revision);
    push_u64(out, ground.tick);
    push_u64(out, ground.next_id);
    let ground_len =
        u32::try_from(ground.entries.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(out, ground_len);
    for entry in &ground.entries {
        push_u64(out, entry.id);
        push_block_pos(out, entry.position);
        push_stack(out, entry.stack);
        push_u64(out, entry.available_at);
    }
    Ok(())
}

fn push_ledger(out: &mut Vec<u8>, ledger: StoredRegionLedger) {
    push_u32(out, ledger.material_state);
    push_u32(out, ledger.resource_item);
    push_u32(out, ledger.resource_stack_limit);
    push_u32(out, ledger.tool_item);
    push_u32(out, ledger.tool_durability);
    push_u64(out, ledger.revision);
    push_u64(out, ledger.material_budget);
    push_u64(out, ledger.destroyed_material);
    push_u64(out, ledger.tool_budget);
    push_u64(out, ledger.spent_wear);
    push_u64(out, ledger.broken_tools);
    push_u64(out, ledger.issued_wear);
    push_u64(out, ledger.broken_wear);
}

fn push_block_deltas(
    out: &mut Vec<u8>,
    block_deltas: &[(BlockPos, BlockState)],
) -> Result<(), RegionCheckpointError> {
    let deltas_len =
        u32::try_from(block_deltas.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(out, deltas_len);
    for &(pos, state) in block_deltas {
        push_block_pos(out, pos);
        push_u32(out, state.0);
    }
    Ok(())
}

fn frame_checkpoint(
    magic: &[u8; 5],
    generation: u64,
    payload: &[u8],
) -> Result<Vec<u8>, RegionCheckpointError> {
    if payload.len() > MAX_REGION_CHECKPOINT_BYTES {
        return Err(RegionCheckpointError::ByteLimit);
    }
    let payload_len =
        u32::try_from(payload.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;

    let total_len = HEADER_BYTES
        .checked_add(payload.len())
        .ok_or(RegionCheckpointError::SizeOverflow)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(total_len)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    output.extend_from_slice(magic);
    output.extend_from_slice(&generation.to_be_bytes());
    output.extend_from_slice(&payload_len.to_be_bytes());
    let crc = header_and_payload_crc32(&output[..17], payload);
    output.extend_from_slice(&crc.to_be_bytes());
    output.extend_from_slice(payload);
    Ok(output)
}

pub fn encode_region_checkpoint(
    checkpoint: &RegionCheckpointV1,
) -> Result<Vec<u8>, RegionCheckpointError> {
    validate_checkpoint(checkpoint)?;

    let mut payload = Vec::new();
    push_i64(&mut payload, checkpoint.seed);
    push_i32(&mut payload, checkpoint.center.x);
    push_i32(&mut payload, checkpoint.center.z);
    push_u64(&mut payload, checkpoint.world_revision);
    payload.extend_from_slice(&checkpoint.player_uuid);
    push_block_pos(&mut payload, checkpoint.actor_position);
    payload.push(checkpoint.selected_slot);
    push_u32(&mut payload, checkpoint.rotation[0].to_bits());
    push_u32(&mut payload, checkpoint.rotation[1].to_bits());
    push_motion(&mut payload, checkpoint.motion);
    push_u32(&mut payload, checkpoint.inventory_max_count);
    for slot in checkpoint.slots {
        push_opt_stack(&mut payload, slot);
    }
    push_opt_stack(&mut payload, checkpoint.cursor);
    push_ground(&mut payload, &checkpoint.ground)?;
    push_ledger(&mut payload, checkpoint.ledger);
    push_block_deltas(&mut payload, &checkpoint.block_deltas)?;

    frame_checkpoint(REGION_CHECKPOINT_MAGIC, checkpoint.generation, &payload)
}

pub fn encode_region_checkpoint_v2(
    checkpoint: &RegionCheckpointV2,
) -> Result<Vec<u8>, RegionCheckpointError> {
    validate_checkpoint_v2(checkpoint)?;

    let mut payload = Vec::new();
    push_i64(&mut payload, checkpoint.seed);
    push_i32(&mut payload, checkpoint.center.x);
    push_i32(&mut payload, checkpoint.center.z);
    push_u64(&mut payload, checkpoint.world_revision);
    push_i64(&mut payload, checkpoint.world_time);
    push_i64(&mut payload, checkpoint.day_time);

    let player_len =
        u32::try_from(checkpoint.players.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(&mut payload, player_len);
    for player in &checkpoint.players {
        payload.extend_from_slice(&player.player_uuid);
        push_block_pos(&mut payload, player.actor_position);
        payload.push(player.selected_slot);
        push_u32(&mut payload, player.rotation[0].to_bits());
        push_u32(&mut payload, player.rotation[1].to_bits());
        push_motion(&mut payload, player.motion);
        push_u32(&mut payload, player.health.to_bits());
        push_i32(&mut payload, player.food);
        push_u32(&mut payload, player.saturation.to_bits());
        push_u32(&mut payload, player.inventory_max_count);
        for slot in player.slots {
            push_opt_stack(&mut payload, slot);
        }
        push_opt_stack(&mut payload, player.cursor);
        push_ledger(&mut payload, player.ledger);
    }

    let container_len = u32::try_from(checkpoint.containers.len())
        .map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(&mut payload, container_len);
    for container in &checkpoint.containers {
        push_block_pos(&mut payload, container.position);
        payload.push(match container.kind {
            StoredContainerKind::Chest => 1,
            StoredContainerKind::Furnace => 2,
        });
        push_u16(&mut payload, container.burn_time);
        push_u16(&mut payload, container.cook_time);
        let slot_len = u32::try_from(container.slots.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(&mut payload, slot_len);
        for &slot in &container.slots {
            push_opt_stack(&mut payload, slot);
        }
    }

    push_ground(&mut payload, &checkpoint.ground)?;
    push_block_deltas(&mut payload, &checkpoint.block_deltas)?;

    frame_checkpoint(REGION_CHECKPOINT_V2_MAGIC, checkpoint.generation, &payload)
}

fn push_str_v3(out: &mut Vec<u8>, s: &str) -> Result<(), RegionCheckpointError> {
    let len = u16::try_from(s.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u16(out, len);
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

fn push_blob_v3(out: &mut Vec<u8>, blob: &[u8]) -> Result<(), RegionCheckpointError> {
    let len = u32::try_from(blob.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(out, len);
    out.extend_from_slice(blob);
    Ok(())
}

fn push_stack_v3(out: &mut Vec<u8>, stack: &StoredStackV3) -> Result<(), RegionCheckpointError> {
    push_u32(out, stack.item);
    push_u32(out, stack.count);
    match stack.wear {
        None => out.push(0),
        Some(wear) => {
            out.push(1);
            push_u32(out, wear.damage);
            push_u32(out, wear.maximum);
        }
    }
    push_blob_v3(out, &stack.components_payload)
}

fn push_opt_stack_v3(
    out: &mut Vec<u8>,
    stack: Option<&StoredStackV3>,
) -> Result<(), RegionCheckpointError> {
    match stack {
        None => {
            out.push(0);
            Ok(())
        }
        Some(s) => {
            out.push(1);
            push_stack_v3(out, s)
        }
    }
}

fn push_opt_str_v3(out: &mut Vec<u8>, s: Option<&str>) -> Result<(), RegionCheckpointError> {
    match s {
        None => {
            out.push(0);
            Ok(())
        }
        Some(text) => {
            out.push(1);
            push_str_v3(out, text)
        }
    }
}

fn push_opt_u16(out: &mut Vec<u8>, v: Option<u16>) {
    match v {
        None => out.push(0),
        Some(val) => {
            out.push(1);
            push_u16(out, val);
        }
    }
}

fn push_opt_u32(out: &mut Vec<u8>, v: Option<u32>) {
    match v {
        None => out.push(0),
        Some(val) => {
            out.push(1);
            push_u32(out, val);
        }
    }
}

fn push_opt_i32(out: &mut Vec<u8>, v: Option<i32>) {
    match v {
        None => out.push(0),
        Some(val) => {
            out.push(1);
            push_i32(out, val);
        }
    }
}

fn push_opt_block_pos(out: &mut Vec<u8>, pos: Option<BlockPos>) {
    match pos {
        None => out.push(0),
        Some(p) => {
            out.push(1);
            push_block_pos(out, p);
        }
    }
}

fn push_opt_uuid(out: &mut Vec<u8>, uuid: Option<[u8; 16]>) {
    match uuid {
        None => out.push(0),
        Some(bytes) => {
            out.push(1);
            out.extend_from_slice(&bytes);
        }
    }
}

fn push_opt_item_slot_v3(out: &mut Vec<u8>, slot: Option<StoredItemSlotV3>) {
    match slot {
        None => out.push(0),
        Some(s) => {
            out.push(1);
            push_u32(out, s.item);
            out.push(s.count);
        }
    }
}

fn push_entity_instance_v3(
    out: &mut Vec<u8>,
    inst: &StoredEntityInstanceV3,
) -> Result<(), RegionCheckpointError> {
    push_i32(out, inst.entity_id);
    push_u32(out, inst.head_yaw.to_bits());
    push_u32(out, inst.max_health.to_bits());
    out.push(u8::from(inst.on_ground));
    out.push(u8::from(inst.horizontal_collision));
    out.push(u8::from(inst.vertical_collision));
    out.push(u8::from(inst.in_water));
    out.push(u8::from(inst.in_lava));
    push_i32(out, inst.air_ticks);
    push_u16(out, inst.fire_ticks as u16);
    push_i32(out, inst.frozen_ticks);
    push_u16(out, inst.invulnerable_ticks);
    push_u32(out, inst.fall_distance.to_bits());
    push_u32(out, inst.age_ticks);
    out.push(u8::from(inst.no_gravity));
    out.push(u8::from(inst.silent));
    push_opt_i32(out, inst.riding_entity_id);
    let p_len =
        u32::try_from(inst.passenger_ids.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(out, p_len);
    for &pid in &inst.passenger_ids {
        push_i32(out, pid);
    }
    out.push(inst.pose);
    push_opt_str_v3(out, inst.custom_name.as_deref())
}

fn push_entity_kind_v3(
    out: &mut Vec<u8>,
    kind: &StoredEntityKindV3,
) -> Result<(), RegionCheckpointError> {
    match kind {
        StoredEntityKindV3::Player {
            crouching,
            sprinting,
            fall_flying,
            held_item,
            wearing_gold_armor,
        } => {
            out.push(1);
            out.push(u8::from(*crouching));
            out.push(u8::from(*sprinting));
            out.push(u8::from(*fall_flying));
            push_opt_u32(out, *held_item);
            out.push(u8::from(*wearing_gold_armor));
        }
        StoredEntityKindV3::Mob(brain) => {
            out.push(2);
            out.push(u8::from(brain.is_baby));
            push_i32(out, brain.age_ticks);
            push_opt_i32(out, brain.target_entity_id);
            push_u32(out, brain.anger_ticks);
            push_opt_uuid(out, brain.anger_target_uuid);
            out.push(brain.attack_cooldown);
            push_u16(out, brain.ranged_cooldown);
            push_u16(out, brain.panic_ticks);
            push_u16(out, brain.wander_timer);
            push_u64(out, brain.wander_dir[0].to_bits());
            push_u64(out, brain.wander_dir[1].to_bits());
            push_opt_block_pos(out, brain.home_pos);
            push_opt_uuid(out, brain.tamed_owner);
            out.push(u8::from(brain.sitting));
            out.push(brain.collar_color);
            out.push(brain.wool_color);
            out.push(u8::from(brain.sheared));
            out.push(brain.grass_eat_timer);
            push_u16(out, brain.egg_lay_timer);
            out.push(brain.creeper_swell as u8);
            out.push(brain.creeper_max_swell as u8);
            out.push(u8::from(brain.creeper_powered));
            out.push(u8::from(brain.creeper_ignited));
            out.push(brain.slime_size);
            out.push(brain.jump_delay);
            out.push(u8::from(brain.bee_has_nectar));
            out.push(u8::from(brain.bee_stung));
            push_opt_block_pos(out, brain.bee_hive_pos);
            out.push(brain.puff_state);
            out.push(brain.guardian_beam_ticks);
            push_u16(out, brain.piglin_barter_ticks);
            push_opt_u32(out, brain.piglin_admiring_item);
            push_u16(out, brain.hoglin_conversion_ticks);
            out.push(brain.warden_anger);
            out.push(u8::from(brain.creaking_active));
            out.push(brain.shulker_peek);
            out.push(brain.shulker_attach_face);
            out.push(u8::from(brain.player_created));
            out.push(u8::from(brain.persistent));
            match &brain.villager {
                None => out.push(0),
                Some(v) => {
                    out.push(1);
                    out.push(v.profession);
                    out.push(v.biome_type);
                    out.push(v.level);
                    push_i32(out, v.xp);
                    let offer_len = u32::try_from(v.offers.len())
                        .map_err(|_| RegionCheckpointError::SizeOverflow)?;
                    push_u32(out, offer_len);
                    for off in &v.offers {
                        push_u16(out, off.trade_index);
                        push_u32(out, off.base_cost_a_item);
                        out.push(off.base_cost_a_count);
                        push_opt_u32(out, off.cost_b_item);
                        out.push(off.cost_b_count);
                        push_u32(out, off.result_item);
                        out.push(off.result_count);
                        push_i32(out, off.uses);
                        push_i32(out, off.max_uses);
                        push_i32(out, off.xp);
                        push_i32(out, off.special_price_diff);
                        push_u32(out, off.price_multiplier.to_bits());
                        push_i32(out, off.demand);
                        push_opt_u16(out, off.enchantment_id);
                        out.push(off.enchantment_level);
                        push_opt_str_v3(out, off.potion_id.as_deref())?;
                        push_opt_str_v3(out, off.exploration_decoration.as_deref())?;
                    }
                    push_opt_block_pos(out, v.workstation_pos);
                    push_opt_block_pos(out, v.bed_pos);
                    out.push(v.restocks_today);
                    push_u64(out, v.last_restock_day);
                    push_u64(out, v.last_gossip_tick);
                    push_u64(out, v.last_golem_detect_tick);
                    push_i32(out, v.unhappy_counter);
                    let gossip_len = u32::try_from(v.gossips.len())
                        .map_err(|_| RegionCheckpointError::SizeOverflow)?;
                    push_u32(out, gossip_len);
                    for g in &v.gossips {
                        out.extend_from_slice(&g.target_uuid);
                        out.push(g.kind);
                        push_i32(out, g.value);
                    }
                    out.push(u8::from(v.is_sleeping));
                    out.push(u8::from(v.is_wandering_trader));
                    push_i32(out, v.despawn_delay);
                }
            }
        }
        StoredEntityKindV3::Mount(m) => {
            out.push(3);
            out.push(u8::from(m.tamed));
            push_opt_uuid(out, m.owner_uuid);
            out.push(u8::from(m.saddled));
            out.push(u8::from(m.has_chest));
            out.push(m.temper);
            out.push(m.max_temper);
            push_i32(out, m.variant);
            push_u64(out, m.jump_strength.to_bits());
            push_u64(out, m.speed_bonus.to_bits());
            out.push(m.jump_charge);
            out.push(u8::from(m.is_rearing));
            push_u16(out, m.dash_cooldown);
            out.push(u8::from(m.is_sitting));
            push_opt_u32(out, m.armor_item);
            for slot in m.chest_slots {
                push_opt_item_slot_v3(out, slot);
            }
            push_u16(out, m.wander_timer);
            push_u64(out, m.wander_dir[0].to_bits());
            push_u64(out, m.wander_dir[1].to_bits());
        }
        StoredEntityKindV3::Boat(b) => {
            out.push(4);
            out.push(b.wood);
            out.push(u8::from(b.has_chest));
            out.push(u8::from(b.paddle_left));
            out.push(u8::from(b.paddle_right));
            push_u32(out, b.delta_rotation.to_bits());
            push_i32(out, b.bubble_time);
            push_i32(out, b.hurt_time);
            push_i32(out, b.hurt_dir);
            push_u32(out, b.damage.to_bits());
            match &b.chest_slots {
                None => out.push(0),
                Some(slots) => {
                    out.push(1);
                    for &slot in slots.iter() {
                        push_opt_item_slot_v3(out, slot);
                    }
                }
            }
        }
        StoredEntityKindV3::Minecart(mc) => {
            out.push(5);
            out.push(mc.kind);
            push_opt_u32(out, mc.custom_block);
            push_i32(out, mc.custom_offset);
            push_i32(out, mc.tnt_fuse);
            push_u16(out, mc.fuel_ticks);
            match &mc.chest_slots {
                None => out.push(0),
                Some(slots) => {
                    out.push(1);
                    for &slot in slots.iter() {
                        push_opt_item_slot_v3(out, slot);
                    }
                }
            }
        }
        StoredEntityKindV3::Projectile(p) => {
            out.push(6);
            out.push(p.kind);
            push_opt_i32(out, p.owner_id);
            push_opt_i32(out, p.target_id);
            push_u64(out, p.base_damage.to_bits());
            out.push(p.pierce_level);
            out.push(p.loyalty);
            out.push(u8::from(p.in_ground));
            out.push(u8::from(p.pickup_allowed));
            out.push(u8::from(p.crit));
            push_opt_u16(out, p.potion_effect_id);
            push_u32(out, p.effect_duration_ticks);
            out.push(p.effect_amplifier);
            push_u32(out, p.explosion_power.to_bits());
            out.push(p.shake_ticks);
        }
        StoredEntityKindV3::Item {
            item,
            count,
            pickup_delay,
        } => {
            out.push(7);
            push_u32(out, *item);
            out.push(*count);
            push_u16(out, *pickup_delay);
        }
        StoredEntityKindV3::XpOrb { value } => {
            out.push(8);
            push_u32(out, *value);
        }
        StoredEntityKindV3::FallingBlock {
            block_state,
            start_pos,
            hurt_entities,
            fall_damage_per_distance,
            max_fall_damage,
        } => {
            out.push(9);
            push_u32(out, *block_state);
            push_block_pos(out, *start_pos);
            out.push(u8::from(*hurt_entities));
            push_u32(out, fall_damage_per_distance.to_bits());
            push_i32(out, *max_fall_damage);
        }
        StoredEntityKindV3::PrimedTnt {
            fuse,
            owner_id,
            block_state,
        } => {
            out.push(10);
            push_u16(out, *fuse);
            push_opt_i32(out, *owner_id);
            push_u32(out, *block_state);
        }
        StoredEntityKindV3::EndCrystal {
            beam_target,
            show_bottom,
        } => {
            out.push(11);
            push_opt_block_pos(out, *beam_target);
            out.push(u8::from(*show_bottom));
        }
        StoredEntityKindV3::ArmorStand {
            small,
            show_arms,
            no_base_plate,
            marker,
            poses,
        } => {
            out.push(12);
            out.push(u8::from(*small));
            out.push(u8::from(*show_arms));
            out.push(u8::from(*no_base_plate));
            out.push(u8::from(*marker));
            for pose in poses {
                for v in pose {
                    push_u32(out, v.to_bits());
                }
            }
        }
        StoredEntityKindV3::ItemFrame {
            facing,
            item,
            count,
            rotation,
            glowing,
        } => {
            out.push(13);
            out.push(*facing);
            push_opt_u32(out, *item);
            out.push(*count);
            out.push(*rotation);
            out.push(u8::from(*glowing));
        }
        StoredEntityKindV3::AreaEffectCloud {
            radius,
            duration,
            wait_time,
            effect_id,
            amplifier,
        } => {
            out.push(14);
            push_u32(out, radius.to_bits());
            push_u32(out, *duration);
            push_u32(out, *wait_time);
            push_u16(out, *effect_id);
            out.push(*amplifier);
        }
        StoredEntityKindV3::LightningBolt {
            life_ticks,
            flashes,
            visual_only,
        } => {
            out.push(15);
            push_u16(out, *life_ticks);
            out.push(*flashes);
            out.push(u8::from(*visual_only));
        }
        StoredEntityKindV3::FishingBobber {
            owner_id,
            hooked_entity,
            biting,
        } => {
            out.push(16);
            push_i32(out, *owner_id);
            push_opt_i32(out, *hooked_entity);
            out.push(u8::from(*biting));
        }
        StoredEntityKindV3::GenericMisc => {
            out.push(17);
        }
    }
    Ok(())
}

fn push_v3_extension(
    out: &mut Vec<u8>,
    checkpoint: &RegionCheckpointV3,
) -> Result<(), RegionCheckpointError> {
    out.extend_from_slice(REGION_CHECKPOINT_V3_EXT_MAGIC);
    push_u16(out, REGION_CHECKPOINT_V3_EXT_VERSION);

    // Extended weather
    push_u32(out, checkpoint.weather.rain_level.to_bits());
    push_u32(out, checkpoint.weather.thunder_level.to_bits());

    // Extended dragon fight
    out.push(u8::from(checkpoint.dragon_fight.arena_initialized));
    push_u32(out, checkpoint.dragon_fight.crystals_alive);
    let rem_len = u32::try_from(checkpoint.dragon_fight.remaining_gateways.len())
        .map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(out, rem_len);
    out.extend_from_slice(&checkpoint.dragon_fight.remaining_gateways);
    match &checkpoint.dragon_fight.dragon {
        None => out.push(0),
        Some(d) => {
            out.push(1);
            push_i32(out, d.entity_id);
            push_opt_uuid(out, d.dragon_uuid);
            out.push(d.phase);
            push_u32(out, d.phase_ticks);
            push_u32(out, d.sitting_damage_received.to_bits());
            out.push(d.flame_cycles);
            push_u32(out, d.death_ticks);
            push_u32(out, d.xp_dropped);
            push_opt_i32(out, d.nearest_crystal_id);
            push_opt_i32(out, d.target_player_id);
            for coord in d.target_pos {
                push_u64(out, coord.to_bits());
            }
            push_u32(out, d.patrol_node_index);
            push_u32(out, d.fireball_cooldown);
            push_u32(out, d.flap_time.to_bits());
            push_u64(out, d.rng_state);
        }
    }
    match &checkpoint.dragon_fight.respawn {
        None => out.push(0),
        Some(r) => {
            out.push(1);
            out.push(r.stage);
            push_u32(out, r.stage_ticks);
            push_u32(out, r.pillar_index);
            for cid in r.crystal_ids {
                push_i32(out, cid);
            }
        }
    }
    out.extend_from_slice(&checkpoint.dragon_fight.boss_uuid);
    push_u32(out, checkpoint.dragon_fight.boss_progress.to_bits());
    out.push(u8::from(checkpoint.dragon_fight.boss_visible));
    push_u32(out, checkpoint.dragon_fight.ticks_since_crystal_scan);
    push_u32(out, checkpoint.dragon_fight.ticks_since_dragon_seen);

    // Extended per-dimension data
    for dim in &checkpoint.dimensions {
        let f_len =
            u32::try_from(dim.furnaces.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, f_len);
        for furnace in &dim.furnaces {
            push_block_pos(out, furnace.pos);
            push_opt_stack_v3(out, furnace.input.as_ref())?;
            push_opt_stack_v3(out, furnace.fuel.as_ref())?;
            push_opt_stack_v3(out, furnace.output.as_ref())?;
            push_u16(out, furnace.burn_time);
            push_u16(out, furnace.burn_duration);
            push_u16(out, furnace.cook_progress);
            push_u16(out, furnace.cook_total);
            out.push(furnace.blast_or_smoker);
        }

        let b_len = u32::try_from(dim.brewing_stands.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, b_len);
        for stand in &dim.brewing_stands {
            push_block_pos(out, stand.pos);
            for bottle in stand.bottles {
                match bottle {
                    None => out.push(0),
                    Some(b) => {
                        out.push(1);
                        push_u32(out, b.item);
                        out.push(b.potion);
                    }
                }
            }
            push_opt_u32(out, stand.reagent);
            out.push(stand.fuel_points);
            push_u16(out, stand.brew_time);
            push_opt_u32(out, stand.last_reagent);
        }

        let c_len = u32::try_from(dim.chest_slots.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, c_len);
        for chest in &dim.chest_slots {
            push_block_pos(out, chest.pos);
            push_u16(out, chest.be_type);
            for slot in &chest.slots {
                push_opt_stack_v3(out, slot.as_ref())?;
            }
        }

        let gw_len = u32::try_from(dim.end_gateways.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, gw_len);
        for gw in &dim.end_gateways {
            push_block_pos(out, gw.pos);
            push_opt_block_pos(out, gw.exit_portal);
            out.push(u8::from(gw.exact_teleport));
            push_u64(out, gw.age);
            push_u32(out, gw.teleport_cooldown);
        }

        let st_len = u32::try_from(dim.scheduled_ticks.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, st_len);
        for tick in &dim.scheduled_ticks {
            push_u64(out, tick.trigger_tick);
            out.push(tick.priority as u8);
            push_u64(out, tick.sequence);
            push_block_pos(out, tick.pos);
            match tick.kind {
                StoredTickKindV3::Block => out.push(0),
                StoredTickKindV3::Fluid(fid) => {
                    out.push(1);
                    out.push(fid);
                }
                StoredTickKindV3::FallingBlock => out.push(2),
                StoredTickKindV3::Redstone => out.push(3),
                StoredTickKindV3::Fire => out.push(4),
            }
        }

        let ft_len = u32::try_from(dim.fluid_ticks.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, ft_len);
        for ft in &dim.fluid_ticks {
            push_u64(out, ft.trigger_tick);
            push_block_pos(out, ft.pos);
            out.push(ft.fluid_id);
            out.push(ft.priority as u8);
        }

        push_u64(out, dim.redstone.current_tick);
        let rs_ticks_len = u32::try_from(dim.redstone.pending_ticks.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, rs_ticks_len);
        for rt in &dim.redstone.pending_ticks {
            push_u64(out, rt.target_tick);
            out.push(rt.priority as u8);
            push_u64(out, rt.seq);
            push_block_pos(out, rt.pos);
            push_u32(out, rt.block_id);
        }
        let rs_ev_len = u32::try_from(dim.redstone.pending_block_events.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, rs_ev_len);
        for ev in &dim.redstone.pending_block_events {
            push_block_pos(out, ev.pos);
            push_u32(out, ev.block_id);
            out.push(ev.event_id);
            out.push(ev.param);
        }
        let rs_tt_len = u32::try_from(dim.redstone.torch_toggles.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, rs_tt_len);
        for tt in &dim.redstone.torch_toggles {
            push_block_pos(out, tt.pos);
            push_u64(out, tt.when);
        }
        let rs_cmp_len = u32::try_from(dim.redstone.comparator_outputs.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, rs_cmp_len);
        for &(pos, sig) in &dim.redstone.comparator_outputs {
            push_block_pos(out, pos);
            out.push(sig);
        }
        let rs_hop_len = u32::try_from(dim.redstone.hopper_cooldowns.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, rs_hop_len);
        for &(pos, cd) in &dim.redstone.hopper_cooldowns {
            push_block_pos(out, pos);
            out.push(cd);
        }
        let rs_mp_len = u32::try_from(dim.redstone.moving_pistons.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(out, rs_mp_len);
        for mp in &dim.redstone.moving_pistons {
            push_block_pos(out, mp.pos);
            push_u32(out, mp.moved_state);
            out.push(mp.direction);
            out.push(u8::from(mp.extending));
            out.push(u8::from(mp.is_source_piston));
            push_u32(out, mp.progress.to_bits());
        }

        for ent in &dim.entities {
            match &ent.instance {
                None => out.push(0),
                Some(inst) => {
                    out.push(1);
                    push_entity_instance_v3(out, inst)?;
                }
            }
            match &ent.kind {
                None => out.push(0),
                Some(kind) => {
                    out.push(1);
                    push_entity_kind_v3(out, kind)?;
                }
            }
        }
    }

    Ok(())
}

pub fn encode_region_checkpoint_v3(
    checkpoint: &RegionCheckpointV3,
) -> Result<Vec<u8>, RegionCheckpointError> {
    validate_checkpoint_v3(checkpoint)?;

    let mut payload = Vec::new();
    push_i64(&mut payload, checkpoint.seed);
    push_u64(&mut payload, checkpoint.world_revision);
    push_i64(&mut payload, checkpoint.world_time);
    push_i64(&mut payload, checkpoint.day_time);

    // Weather
    push_u32(&mut payload, checkpoint.weather.clear_weather_time);
    push_u32(&mut payload, checkpoint.weather.rain_time);
    push_u32(&mut payload, checkpoint.weather.thunder_time);
    payload.push(u8::from(checkpoint.weather.raining));
    payload.push(u8::from(checkpoint.weather.thundering));

    // Default spawn
    push_str_v3(&mut payload, &checkpoint.spawn_dimension)?;
    push_block_pos(&mut payload, checkpoint.spawn_pos);

    // Dragon fight
    payload.push(u8::from(checkpoint.dragon_fight.dragon_killed));
    payload.push(u8::from(checkpoint.dragon_fight.previously_killed));
    push_block_pos(&mut payload, checkpoint.dragon_fight.exit_portal);
    let gw_len = u32::try_from(checkpoint.dragon_fight.gateways.len())
        .map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(&mut payload, gw_len);
    payload.extend_from_slice(&checkpoint.dragon_fight.gateways);

    // Dimensions
    let dim_len = u32::try_from(checkpoint.dimensions.len())
        .map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(&mut payload, dim_len);
    for dim in &checkpoint.dimensions {
        push_str_v3(&mut payload, &dim.dimension_key)?;
        push_i32(&mut payload, dim.center.x);
        push_i32(&mut payload, dim.center.z);

        let delta_len = u32::try_from(dim.block_deltas.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(&mut payload, delta_len);
        for &(pos, state) in &dim.block_deltas {
            push_block_pos(&mut payload, pos);
            push_u32(&mut payload, state);
        }

        let be_len = u32::try_from(dim.block_entities.len())
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(&mut payload, be_len);
        for be in &dim.block_entities {
            push_block_pos(&mut payload, be.pos);
            push_u16(&mut payload, be.be_type);
            push_blob_v3(&mut payload, &be.nbt_payload)?;
        }

        let ent_len =
            u32::try_from(dim.entities.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(&mut payload, ent_len);
        for ent in &dim.entities {
            push_u16(&mut payload, ent.type_id);
            payload.extend_from_slice(&ent.uuid);
            for coord in ent.position {
                push_u64(&mut payload, coord.to_bits());
            }
            for vel in ent.velocity {
                push_u64(&mut payload, vel.to_bits());
            }
            push_u32(&mut payload, ent.rotation[0].to_bits());
            push_u32(&mut payload, ent.rotation[1].to_bits());
            push_u32(&mut payload, ent.health.to_bits());
            push_blob_v3(&mut payload, &ent.payload)?;
        }

        push_ground(&mut payload, &dim.ground)?;
    }

    // Players
    let player_len =
        u32::try_from(checkpoint.players.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(&mut payload, player_len);
    for player in &checkpoint.players {
        payload.extend_from_slice(&player.player_uuid);
        push_str_v3(&mut payload, &player.dimension_key)?;
        for coord in player.position {
            push_u64(&mut payload, coord.to_bits());
        }
        for vel in player.velocity {
            push_u64(&mut payload, vel.to_bits());
        }
        push_u32(&mut payload, player.rotation[0].to_bits());
        push_u32(&mut payload, player.rotation[1].to_bits());
        push_motion(&mut payload, player.motion);
        push_u32(&mut payload, player.health.to_bits());
        push_i32(&mut payload, player.food);
        push_u32(&mut payload, player.saturation.to_bits());
        push_u32(&mut payload, player.exhaustion.to_bits());
        push_i32(&mut payload, i32::from(player.air_ticks));
        push_u32(&mut payload, player.xp_level);
        push_u32(&mut payload, player.xp_progress.to_bits());
        push_u32(&mut payload, player.xp_total);
        payload.push(player.selected_slot);
        match &player.respawn {
            None => payload.push(0),
            Some((rdim, rpos, forced)) => {
                payload.push(1);
                push_str_v3(&mut payload, rdim)?;
                push_block_pos(&mut payload, *rpos);
                payload.push(u8::from(*forced));
            }
        }
        let eff_len =
            u32::try_from(player.effects.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;
        push_u32(&mut payload, eff_len);
        for eff in &player.effects {
            payload.push(eff.effect_id);
            payload.push(eff.amplifier);
            push_i32(&mut payload, eff.duration_ticks);
            payload.push(u8::from(eff.ambient));
            payload.push(u8::from(eff.show_particles));
            payload.push(u8::from(eff.show_icon));
        }
        push_u32(&mut payload, player.inventory_max_count);
        for slot in &player.slots {
            push_opt_stack_v3(&mut payload, slot.as_ref())?;
        }
        for slot in &player.ender_chest {
            push_opt_stack_v3(&mut payload, slot.as_ref())?;
        }
        push_opt_stack_v3(&mut payload, player.cursor.as_ref())?;
        push_ledger(&mut payload, player.ledger);
    }

    push_v3_extension(&mut payload, checkpoint)?;
    if !checkpoint.timers.is_empty() {
        payload.extend_from_slice(b"ILTM");
        push_u32(&mut payload, checkpoint.timers.len() as u32);
        for (tick, name) in &checkpoint.timers {
            push_u64(&mut payload, *tick);
            push_str_v3(&mut payload, name)?;
        }
    }

    if let Some(snapshot) = &checkpoint.tick_snapshot {
        payload.extend_from_slice(b"ILT2");
        push_u32(&mut payload, snapshot.warnings.len() as u32);
        for (id, &(tick, level)) in &snapshot.warnings {
            payload.extend_from_slice(id);
            push_u64(&mut payload, tick);
            payload.push(level);
        }
        for [a, b] in snapshot.streams {
            push_u64(&mut payload, a);
            push_u64(&mut payload, b);
        }
        for queue in &snapshot.sculk {
            push_u64(&mut payload, queue.random_state);
            push_u32(&mut payload, queue.active.len() as u32);
            for (&pos, id) in &queue.active {
                push_block_pos(&mut payload, pos);
                payload.extend_from_slice(id);
            }
            push_u32(&mut payload, queue.pending.len() as u32);
            for (&p, w) in &queue.pending {
                push_block_pos(&mut payload, p);
                push_u64(&mut payload, w.sent);
                push_u64(&mut payload, w.distance.to_bits());
                payload.extend_from_slice(&[
                    w.frequency,
                    u8::from(w.player),
                    u8::from(w.owner.is_some()),
                ]);
                if let Some(id) = w.owner {
                    payload.extend_from_slice(&id);
                }
            }
            push_u32(&mut payload, queue.events.len() as u32);
            for v in &queue.events {
                push_block_pos(&mut payload, v.source);
                payload.extend_from_slice(&[
                    v.frequency,
                    u8::from(v.player),
                    u8::from(v.step),
                    u8::from(v.owner.is_some()),
                ]);
                if let Some(id) = v.owner {
                    payload.extend_from_slice(&id);
                }
            }
            push_u32(&mut payload, queue.charges.len() as u32);
            for c in &queue.charges {
                push_block_pos(&mut payload, c.catalyst);
                push_block_pos(&mut payload, c.cursor);
                push_u16(&mut payload, c.remaining);
                payload.push(u8::from(c.first));
            }
        }
    }
    if !checkpoint.surveys.is_empty() {
        use ironleaf_model::DimensionId;
        let growth = 8 + SURVEY_BYTES * checkpoint.surveys.len();
        if payload.len().saturating_add(growth) > MAX_REGION_CHECKPOINT_BYTES {
            return Err(RegionCheckpointError::ByteLimit);
        }
        payload.extend_from_slice(b"ILM1");
        push_u32(&mut payload, checkpoint.surveys.len() as u32);
        for map in &checkpoint.surveys {
            payload.push(match map.dim {
                DimensionId::Overworld => 0,
                DimensionId::Nether => 1,
                DimensionId::End => 2,
            });
            push_i32(&mut payload, map.origin.x);
            push_i32(&mut payload, map.origin.z);
            payload.extend_from_slice(&map.colors);
        }
    }
    gameplay::write(&mut payload, checkpoint)?;
    frame_checkpoint(REGION_CHECKPOINT_V3_MAGIC, checkpoint.generation, &payload)
}

fn read_u8(reader: &mut Reader<'_>) -> Result<u8, RegionCheckpointError> {
    Ok(reader.take(1, 1)?[0])
}

fn read_u16(reader: &mut Reader<'_>) -> Result<u16, RegionCheckpointError> {
    let bytes = reader.take(2, 2)?;
    Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn read_u32(reader: &mut Reader<'_>) -> Result<u32, RegionCheckpointError> {
    let bytes = reader.take(4, 4)?;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64(reader: &mut Reader<'_>) -> Result<u64, RegionCheckpointError> {
    Ok(reader.i64_be()? as u64)
}

fn read_f32(reader: &mut Reader<'_>) -> Result<f32, RegionCheckpointError> {
    Ok(f32::from_bits(read_u32(reader)?))
}

fn read_f64(reader: &mut Reader<'_>) -> Result<f64, RegionCheckpointError> {
    Ok(f64::from_bits(read_u64(reader)?))
}

fn read_block_pos(reader: &mut Reader<'_>) -> Result<BlockPos, RegionCheckpointError> {
    let x = reader.i32_be()?;
    let y = reader.i32_be()?;
    let z = reader.i32_be()?;
    Ok(BlockPos { x, y, z })
}

fn read_stack(reader: &mut Reader<'_>) -> Result<StoredStack, RegionCheckpointError> {
    let item = read_u32(reader)?;
    let count = read_u32(reader)?;
    let wear = match read_u8(reader)? {
        0 => None,
        1 => {
            let damage = read_u32(reader)?;
            let maximum = read_u32(reader)?;
            Some(StoredToolWear { damage, maximum })
        }
        _ => return Err(RegionCheckpointError::InvalidTag),
    };
    Ok(StoredStack { item, count, wear })
}

fn read_opt_stack(reader: &mut Reader<'_>) -> Result<Option<StoredStack>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => Ok(Some(read_stack(reader)?)),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_motion(
    reader: &mut Reader<'_>,
) -> Result<Option<StoredRegionMotion>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => {
            let position = [read_f64(reader)?, read_f64(reader)?, read_f64(reader)?];
            let vertical_velocity = read_f64(reader)?;
            let flags = read_u8(reader)?;
            if flags & !ALL_MOTION_FLAGS != 0 {
                return Err(RegionCheckpointError::InvalidMotionFlags);
            }
            let jump_delay = read_u8(reader)?;
            Ok(Some(StoredRegionMotion {
                position,
                vertical_velocity,
                grounded: (flags & MOTION_FLAG_GROUNDED) != 0,
                jump_held: (flags & MOTION_FLAG_JUMP_HELD) != 0,
                jump_delay,
                crouching: (flags & MOTION_FLAG_CROUCHING) != 0,
                sprinting: (flags & MOTION_FLAG_SPRINTING) != 0,
                jump_requested: (flags & MOTION_FLAG_JUMP_REQUESTED) != 0,
            }))
        }
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn verify_and_extract_payload<'a>(
    bytes: &'a [u8],
    expected_magic: &[u8; 5],
) -> Result<(u64, &'a [u8]), RegionCheckpointError> {
    if bytes.len() < HEADER_BYTES {
        return Err(RegionCheckpointError::Truncated);
    }
    if &bytes[..5] != expected_magic {
        return Err(RegionCheckpointError::InvalidMagic);
    }
    let generation = u64::from_be_bytes([
        bytes[5], bytes[6], bytes[7], bytes[8], bytes[9], bytes[10], bytes[11], bytes[12],
    ]);
    let payload_len = usize::try_from(u32::from_be_bytes([
        bytes[13], bytes[14], bytes[15], bytes[16],
    ]))
    .map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if payload_len > MAX_REGION_CHECKPOINT_BYTES {
        return Err(RegionCheckpointError::ByteLimit);
    }
    let expected_crc = u32::from_be_bytes([bytes[17], bytes[18], bytes[19], bytes[20]]);
    let payload = &bytes[HEADER_BYTES..];
    if payload.len() < payload_len {
        return Err(RegionCheckpointError::Truncated);
    }
    if payload.len() != payload_len {
        return Err(RegionCheckpointError::PayloadLengthMismatch);
    }
    let actual_crc = header_and_payload_crc32(&bytes[..17], payload);
    if actual_crc != expected_crc {
        return Err(RegionCheckpointError::CrcMismatch {
            expected: expected_crc,
            actual: actual_crc,
        });
    }
    Ok((generation, payload))
}

/// Verify the bounded ILRG envelope and CRC without upgrading or rewriting its payload.
pub(crate) fn verified_generation(bytes: &[u8]) -> Result<u64, RegionCheckpointError> {
    for magic in [
        REGION_CHECKPOINT_MAGIC,
        REGION_CHECKPOINT_V2_MAGIC,
        REGION_CHECKPOINT_V3_MAGIC,
    ] {
        if bytes.starts_with(magic) {
            return verify_and_extract_payload(bytes, magic).map(|(generation, _)| generation);
        }
    }
    Err(RegionCheckpointError::InvalidMagic)
}

fn read_ground(reader: &mut Reader<'_>) -> Result<StoredRegionGround, RegionCheckpointError> {
    let ground_revision = read_u64(reader)?;
    let ground_tick = read_u64(reader)?;
    let ground_next_id = read_u64(reader)?;
    let ground_count =
        usize::try_from(read_u32(reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if ground_count > MAX_REGION_GROUND_ITEMS {
        return Err(RegionCheckpointError::GroundItemLimit);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(ground_count)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    for _ in 0..ground_count {
        let id = read_u64(reader)?;
        let position = read_block_pos(reader)?;
        let stack = read_stack(reader)?;
        let available_at = read_u64(reader)?;
        entries.push(StoredRegionGroundItem {
            id,
            position,
            stack,
            available_at,
        });
    }
    Ok(StoredRegionGround {
        revision: ground_revision,
        tick: ground_tick,
        next_id: ground_next_id,
        entries,
    })
}

fn read_ledger(reader: &mut Reader<'_>) -> Result<StoredRegionLedger, RegionCheckpointError> {
    Ok(StoredRegionLedger {
        material_state: read_u32(reader)?,
        resource_item: read_u32(reader)?,
        resource_stack_limit: read_u32(reader)?,
        tool_item: read_u32(reader)?,
        tool_durability: read_u32(reader)?,
        revision: read_u64(reader)?,
        material_budget: read_u64(reader)?,
        destroyed_material: read_u64(reader)?,
        tool_budget: read_u64(reader)?,
        spent_wear: read_u64(reader)?,
        broken_tools: read_u64(reader)?,
        issued_wear: read_u64(reader)?,
        broken_wear: read_u64(reader)?,
    })
}

fn read_block_deltas(
    reader: &mut Reader<'_>,
) -> Result<Vec<(BlockPos, BlockState)>, RegionCheckpointError> {
    let delta_count =
        usize::try_from(read_u32(reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if delta_count > MAX_REGION_DELTAS {
        return Err(RegionCheckpointError::BlockDeltaLimit);
    }
    let minimum_delta_bytes = delta_count
        .checked_mul(16)
        .ok_or(RegionCheckpointError::SizeOverflow)?;
    if minimum_delta_bytes > reader.remaining().len() {
        return Err(RegionCheckpointError::Truncated);
    }
    let mut block_deltas = Vec::new();
    block_deltas
        .try_reserve_exact(delta_count)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    for _ in 0..delta_count {
        let pos = read_block_pos(reader)?;
        let state = BlockState(read_u32(reader)?);
        block_deltas.push((pos, state));
    }
    Ok(block_deltas)
}

pub fn decode_region_checkpoint(bytes: &[u8]) -> Result<RegionCheckpointV1, RegionCheckpointError> {
    let (generation, payload) = verify_and_extract_payload(bytes, REGION_CHECKPOINT_MAGIC)?;

    let mut reader = Reader::new(payload);
    let seed = reader.i64_be()?;
    let center = ChunkPos {
        x: reader.i32_be()?,
        z: reader.i32_be()?,
    };
    let world_revision = read_u64(&mut reader)?;
    let uuid_slice = reader.take(16, 16)?;
    let mut player_uuid = [0u8; 16];
    player_uuid.copy_from_slice(uuid_slice);
    let actor_position = read_block_pos(&mut reader)?;
    let selected_slot = read_u8(&mut reader)?;
    let rotation = [read_f32(&mut reader)?, read_f32(&mut reader)?];
    let motion = read_motion(&mut reader)?;
    let inventory_max_count = read_u32(&mut reader)?;
    let mut slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS] = [None; REGION_INVENTORY_SLOTS];
    for slot in &mut slots {
        *slot = read_opt_stack(&mut reader)?;
    }
    let cursor = read_opt_stack(&mut reader)?;
    let ground = read_ground(&mut reader)?;
    let ledger = read_ledger(&mut reader)?;
    let block_deltas = read_block_deltas(&mut reader)?;
    if !reader.remaining().is_empty() {
        return Err(RegionCheckpointError::TrailingBytes);
    }

    let checkpoint = RegionCheckpointV1 {
        generation,
        seed,
        center,
        world_revision,
        player_uuid,
        actor_position,
        selected_slot,
        rotation,
        motion,
        inventory_max_count,
        slots,
        cursor,
        ground,
        ledger,
        block_deltas,
    };
    validate_checkpoint(&checkpoint)?;
    Ok(checkpoint)
}

pub fn decode_region_checkpoint_v2(
    bytes: &[u8],
) -> Result<RegionCheckpointV2, RegionCheckpointError> {
    let (generation, payload) = verify_and_extract_payload(bytes, REGION_CHECKPOINT_V2_MAGIC)?;

    let mut reader = Reader::new(payload);
    let seed = reader.i64_be()?;
    let center = ChunkPos {
        x: reader.i32_be()?,
        z: reader.i32_be()?,
    };
    let world_revision = read_u64(&mut reader)?;
    let world_time = reader.i64_be()?;
    let day_time = reader.i64_be()?;

    let player_count =
        usize::try_from(read_u32(&mut reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if player_count > MAX_REGION_V2_PLAYERS {
        return Err(RegionCheckpointError::PlayerLimit);
    }
    let mut players = Vec::new();
    players
        .try_reserve_exact(player_count)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    for _ in 0..player_count {
        let uuid_slice = reader.take(16, 16)?;
        let mut player_uuid = [0u8; 16];
        player_uuid.copy_from_slice(uuid_slice);
        let actor_position = read_block_pos(&mut reader)?;
        let selected_slot = read_u8(&mut reader)?;
        let rotation = [read_f32(&mut reader)?, read_f32(&mut reader)?];
        let motion = read_motion(&mut reader)?;
        let health = read_f32(&mut reader)?;
        let food = reader.i32_be()?;
        let saturation = read_f32(&mut reader)?;
        let inventory_max_count = read_u32(&mut reader)?;
        let mut slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS] =
            [None; REGION_INVENTORY_SLOTS];
        for slot in &mut slots {
            *slot = read_opt_stack(&mut reader)?;
        }
        let cursor = read_opt_stack(&mut reader)?;
        let ledger = read_ledger(&mut reader)?;
        players.push(StoredPlayerRecord {
            player_uuid,
            actor_position,
            selected_slot,
            rotation,
            motion,
            health,
            food,
            saturation,
            inventory_max_count,
            slots,
            cursor,
            ledger,
        });
    }

    let container_count =
        usize::try_from(read_u32(&mut reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if container_count > MAX_REGION_V2_CONTAINERS {
        return Err(RegionCheckpointError::ContainerLimit);
    }
    let mut containers = Vec::new();
    containers
        .try_reserve_exact(container_count)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    for _ in 0..container_count {
        let position = read_block_pos(&mut reader)?;
        let kind = match read_u8(&mut reader)? {
            1 => StoredContainerKind::Chest,
            2 => StoredContainerKind::Furnace,
            _ => return Err(RegionCheckpointError::InvalidContainerKind),
        };
        let burn_time = read_u16(&mut reader)?;
        let cook_time = read_u16(&mut reader)?;
        let slot_count = usize::try_from(read_u32(&mut reader)?)
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        if slot_count > MAX_CONTAINER_SLOTS {
            return Err(RegionCheckpointError::ContainerSlotLimit);
        }
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(slot_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..slot_count {
            slots.push(read_opt_stack(&mut reader)?);
        }
        containers.push(StoredContainerRecord {
            position,
            kind,
            burn_time,
            cook_time,
            slots,
        });
    }

    let ground = read_ground(&mut reader)?;
    let block_deltas = read_block_deltas(&mut reader)?;
    if !reader.remaining().is_empty() {
        return Err(RegionCheckpointError::TrailingBytes);
    }

    let checkpoint = RegionCheckpointV2 {
        generation,
        seed,
        center,
        world_revision,
        world_time,
        day_time,
        players,
        containers,
        ground,
        block_deltas,
    };
    validate_checkpoint_v2(&checkpoint)?;
    Ok(checkpoint)
}

/// Decode `ILRG\x02` directly, or losslessly upgrade `ILRG\x01` into [`RegionCheckpointV2`].
pub fn decode_region_checkpoint_v2_or_upgrade(
    bytes: &[u8],
) -> Result<RegionCheckpointV2, RegionCheckpointError> {
    if bytes.len() < HEADER_BYTES {
        return Err(RegionCheckpointError::Truncated);
    }
    if &bytes[..5] == REGION_CHECKPOINT_V2_MAGIC {
        decode_region_checkpoint_v2(bytes)
    } else if &bytes[..5] == REGION_CHECKPOINT_MAGIC {
        let v1 = decode_region_checkpoint(bytes)?;
        Ok(RegionCheckpointV2::from_v1(&v1))
    } else {
        Err(RegionCheckpointError::InvalidMagic)
    }
}

fn read_bool_v3(reader: &mut Reader<'_>) -> Result<bool, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_str_v3(reader: &mut Reader<'_>) -> Result<String, RegionCheckpointError> {
    let len = usize::from(read_u16(reader)?);
    if len == 0 || len > MAX_REGION_V3_STRING_BYTES {
        return Err(RegionCheckpointError::InvalidDimensionKey);
    }
    let slice = reader.take(len, len)?;
    let s = core::str::from_utf8(slice).map_err(|_| RegionCheckpointError::InvalidUtf8)?;
    Ok(s.to_owned())
}

fn read_blob_v3(reader: &mut Reader<'_>) -> Result<Vec<u8>, RegionCheckpointError> {
    let len =
        usize::try_from(read_u32(reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if len > MAX_REGION_V3_BLOB_BYTES {
        return Err(RegionCheckpointError::BlobLimit);
    }
    if len > reader.remaining().len() {
        return Err(RegionCheckpointError::Truncated);
    }
    let slice = reader.take(len, len)?;
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    out.extend_from_slice(slice);
    Ok(out)
}

fn read_stack_v3(reader: &mut Reader<'_>) -> Result<StoredStackV3, RegionCheckpointError> {
    let item = read_u32(reader)?;
    let count = read_u32(reader)?;
    let wear = match read_u8(reader)? {
        0 => None,
        1 => {
            let damage = read_u32(reader)?;
            let maximum = read_u32(reader)?;
            Some(StoredToolWear { damage, maximum })
        }
        _ => return Err(RegionCheckpointError::InvalidTag),
    };
    let components_payload = read_blob_v3(reader)?;
    Ok(StoredStackV3 {
        item,
        count,
        wear,
        components_payload,
    })
}

fn read_opt_stack_v3(
    reader: &mut Reader<'_>,
) -> Result<Option<StoredStackV3>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => Ok(Some(read_stack_v3(reader)?)),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_opt_str_v3(reader: &mut Reader<'_>) -> Result<Option<String>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => {
            let len = usize::from(read_u16(reader)?);
            if len > MAX_REGION_V3_STRING_BYTES {
                return Err(RegionCheckpointError::InvalidEntity);
            }
            let slice = reader.take(len, len)?;
            let s = core::str::from_utf8(slice).map_err(|_| RegionCheckpointError::InvalidUtf8)?;
            Ok(Some(s.to_owned()))
        }
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_opt_u16(reader: &mut Reader<'_>) -> Result<Option<u16>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => Ok(Some(read_u16(reader)?)),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_opt_u32(reader: &mut Reader<'_>) -> Result<Option<u32>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => Ok(Some(read_u32(reader)?)),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_opt_i32(reader: &mut Reader<'_>) -> Result<Option<i32>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => Ok(Some(reader.i32_be()?)),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_opt_block_pos(reader: &mut Reader<'_>) -> Result<Option<BlockPos>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => Ok(Some(read_block_pos(reader)?)),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_uuid(reader: &mut Reader<'_>) -> Result<[u8; 16], RegionCheckpointError> {
    let slice = reader.take(16, 16)?;
    let mut uuid = [0_u8; 16];
    uuid.copy_from_slice(slice);
    Ok(uuid)
}

fn read_opt_uuid(reader: &mut Reader<'_>) -> Result<Option<[u8; 16]>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => Ok(Some(read_uuid(reader)?)),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_opt_item_slot_v3(
    reader: &mut Reader<'_>,
) -> Result<Option<StoredItemSlotV3>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => Ok(Some(StoredItemSlotV3 {
            item: read_u32(reader)?,
            count: read_u8(reader)?,
        })),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_checked_count(
    reader: &mut Reader<'_>,
    max_count: usize,
    min_entry_bytes: usize,
    limit_err: RegionCheckpointError,
) -> Result<usize, RegionCheckpointError> {
    let count =
        usize::try_from(read_u32(reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if count > max_count {
        return Err(limit_err);
    }
    let min_bytes = count
        .checked_mul(min_entry_bytes)
        .ok_or(RegionCheckpointError::SizeOverflow)?;
    if min_bytes > reader.remaining().len() {
        return Err(RegionCheckpointError::Truncated);
    }
    Ok(count)
}

fn read_entity_instance_v3(
    reader: &mut Reader<'_>,
) -> Result<StoredEntityInstanceV3, RegionCheckpointError> {
    let entity_id = reader.i32_be()?;
    let head_yaw = read_f32(reader)?;
    let max_health = read_f32(reader)?;
    let on_ground = read_bool_v3(reader)?;
    let horizontal_collision = read_bool_v3(reader)?;
    let vertical_collision = read_bool_v3(reader)?;
    let in_water = read_bool_v3(reader)?;
    let in_lava = read_bool_v3(reader)?;
    let air_ticks = reader.i32_be()?;
    let fire_ticks = read_u16(reader)? as i16;
    let frozen_ticks = reader.i32_be()?;
    let invulnerable_ticks = read_u16(reader)?;
    let fall_distance = read_f32(reader)?;
    let age_ticks = read_u32(reader)?;
    let no_gravity = read_bool_v3(reader)?;
    let silent = read_bool_v3(reader)?;
    let riding_entity_id = read_opt_i32(reader)?;
    let p_count = read_checked_count(
        reader,
        MAX_REGION_V3_PASSENGERS,
        4,
        RegionCheckpointError::EntityLimit,
    )?;
    let mut passenger_ids = Vec::new();
    passenger_ids
        .try_reserve_exact(p_count)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    for _ in 0..p_count {
        passenger_ids.push(reader.i32_be()?);
    }
    let pose = read_u8(reader)?;
    let custom_name = read_opt_str_v3(reader)?;
    Ok(StoredEntityInstanceV3 {
        entity_id,
        head_yaw,
        max_health,
        on_ground,
        horizontal_collision,
        vertical_collision,
        in_water,
        in_lava,
        air_ticks,
        fire_ticks,
        frozen_ticks,
        invulnerable_ticks,
        fall_distance,
        age_ticks,
        no_gravity,
        silent,
        riding_entity_id,
        passenger_ids,
        pose,
        custom_name,
    })
}

fn read_entity_kind_v3(
    reader: &mut Reader<'_>,
) -> Result<StoredEntityKindV3, RegionCheckpointError> {
    match read_u8(reader)? {
        1 => Ok(StoredEntityKindV3::Player {
            crouching: read_bool_v3(reader)?,
            sprinting: read_bool_v3(reader)?,
            fall_flying: read_bool_v3(reader)?,
            held_item: read_opt_u32(reader)?,
            wearing_gold_armor: read_bool_v3(reader)?,
        }),
        2 => {
            let is_baby = read_bool_v3(reader)?;
            let age_ticks = reader.i32_be()?;
            let target_entity_id = read_opt_i32(reader)?;
            let anger_ticks = read_u32(reader)?;
            let anger_target_uuid = read_opt_uuid(reader)?;
            let attack_cooldown = read_u8(reader)?;
            let ranged_cooldown = read_u16(reader)?;
            let panic_ticks = read_u16(reader)?;
            let wander_timer = read_u16(reader)?;
            let wander_dir = [read_f64(reader)?, read_f64(reader)?];
            let home_pos = read_opt_block_pos(reader)?;
            let tamed_owner = read_opt_uuid(reader)?;
            let sitting = read_bool_v3(reader)?;
            let collar_color = read_u8(reader)?;
            let wool_color = read_u8(reader)?;
            let sheared = read_bool_v3(reader)?;
            let grass_eat_timer = read_u8(reader)?;
            let egg_lay_timer = read_u16(reader)?;
            let creeper_swell = read_u8(reader)? as i8;
            let creeper_max_swell = read_u8(reader)? as i8;
            let creeper_powered = read_bool_v3(reader)?;
            let creeper_ignited = read_bool_v3(reader)?;
            let slime_size = read_u8(reader)?;
            let jump_delay = read_u8(reader)?;
            let bee_has_nectar = read_bool_v3(reader)?;
            let bee_stung = read_bool_v3(reader)?;
            let bee_hive_pos = read_opt_block_pos(reader)?;
            let puff_state = read_u8(reader)?;
            let guardian_beam_ticks = read_u8(reader)?;
            let piglin_barter_ticks = read_u16(reader)?;
            let piglin_admiring_item = read_opt_u32(reader)?;
            let hoglin_conversion_ticks = read_u16(reader)?;
            let warden_anger = read_u8(reader)?;
            let creaking_active = read_bool_v3(reader)?;
            let shulker_peek = read_u8(reader)?;
            let shulker_attach_face = read_u8(reader)?;
            let player_created = read_bool_v3(reader)?;
            let persistent = read_bool_v3(reader)?;
            let villager = match read_u8(reader)? {
                0 => None,
                1 => {
                    let profession = read_u8(reader)?;
                    let biome_type = read_u8(reader)?;
                    let level = read_u8(reader)?;
                    let xp = reader.i32_be()?;
                    let offer_count = read_checked_count(
                        reader,
                        MAX_REGION_V3_VILLAGER_OFFERS,
                        34,
                        RegionCheckpointError::EntityLimit,
                    )?;
                    let mut offers = Vec::new();
                    offers
                        .try_reserve_exact(offer_count)
                        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
                    for _ in 0..offer_count {
                        offers.push(StoredVillagerOfferV3 {
                            trade_index: read_u16(reader)?,
                            base_cost_a_item: read_u32(reader)?,
                            base_cost_a_count: read_u8(reader)?,
                            cost_b_item: read_opt_u32(reader)?,
                            cost_b_count: read_u8(reader)?,
                            result_item: read_u32(reader)?,
                            result_count: read_u8(reader)?,
                            uses: reader.i32_be()?,
                            max_uses: reader.i32_be()?,
                            xp: reader.i32_be()?,
                            special_price_diff: reader.i32_be()?,
                            price_multiplier: read_f32(reader)?,
                            demand: reader.i32_be()?,
                            enchantment_id: read_opt_u16(reader)?,
                            enchantment_level: read_u8(reader)?,
                            potion_id: read_opt_str_v3(reader)?,
                            exploration_decoration: read_opt_str_v3(reader)?,
                        });
                    }
                    let workstation_pos = read_opt_block_pos(reader)?;
                    let bed_pos = read_opt_block_pos(reader)?;
                    let restocks_today = read_u8(reader)?;
                    let last_restock_day = read_u64(reader)?;
                    let last_gossip_tick = read_u64(reader)?;
                    let last_golem_detect_tick = read_u64(reader)?;
                    let unhappy_counter = reader.i32_be()?;
                    let gossip_count = read_checked_count(
                        reader,
                        MAX_REGION_V3_VILLAGER_GOSSIPS,
                        21,
                        RegionCheckpointError::EntityLimit,
                    )?;
                    let mut gossips = Vec::new();
                    gossips
                        .try_reserve_exact(gossip_count)
                        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
                    for _ in 0..gossip_count {
                        gossips.push(StoredVillagerGossipV3 {
                            target_uuid: read_uuid(reader)?,
                            kind: read_u8(reader)?,
                            value: reader.i32_be()?,
                        });
                    }
                    let is_sleeping = read_bool_v3(reader)?;
                    let is_wandering_trader = read_bool_v3(reader)?;
                    let despawn_delay = reader.i32_be()?;
                    Some(Box::new(StoredVillagerV3 {
                        profession,
                        biome_type,
                        level,
                        xp,
                        offers,
                        workstation_pos,
                        bed_pos,
                        restocks_today,
                        last_restock_day,
                        last_gossip_tick,
                        last_golem_detect_tick,
                        unhappy_counter,
                        gossips,
                        is_sleeping,
                        is_wandering_trader,
                        despawn_delay,
                    }))
                }
                _ => return Err(RegionCheckpointError::InvalidTag),
            };
            Ok(StoredEntityKindV3::Mob(Box::new(StoredMobBrainV3 {
                is_baby,
                age_ticks,
                target_entity_id,
                anger_ticks,
                anger_target_uuid,
                attack_cooldown,
                ranged_cooldown,
                panic_ticks,
                wander_timer,
                wander_dir,
                home_pos,
                tamed_owner,
                sitting,
                collar_color,
                wool_color,
                sheared,
                grass_eat_timer,
                egg_lay_timer,
                creeper_swell,
                creeper_max_swell,
                creeper_powered,
                creeper_ignited,
                slime_size,
                jump_delay,
                bee_has_nectar,
                bee_stung,
                bee_hive_pos,
                puff_state,
                guardian_beam_ticks,
                piglin_barter_ticks,
                piglin_admiring_item,
                hoglin_conversion_ticks,
                warden_anger,
                creaking_active,
                shulker_peek,
                shulker_attach_face,
                player_created,
                persistent,
                villager,
            })))
        }
        3 => {
            let tamed = read_bool_v3(reader)?;
            let owner_uuid = read_opt_uuid(reader)?;
            let saddled = read_bool_v3(reader)?;
            let has_chest = read_bool_v3(reader)?;
            let temper = read_u8(reader)?;
            let max_temper = read_u8(reader)?;
            let variant = reader.i32_be()?;
            let jump_strength = read_f64(reader)?;
            let speed_bonus = read_f64(reader)?;
            let jump_charge = read_u8(reader)?;
            let is_rearing = read_bool_v3(reader)?;
            let dash_cooldown = read_u16(reader)?;
            let is_sitting = read_bool_v3(reader)?;
            let armor_item = read_opt_u32(reader)?;
            let mut chest_slots = [None; REGION_MOUNT_CHEST_SLOTS];
            for slot in &mut chest_slots {
                *slot = read_opt_item_slot_v3(reader)?;
            }
            let wander_timer = read_u16(reader)?;
            let wander_dir = [read_f64(reader)?, read_f64(reader)?];
            Ok(StoredEntityKindV3::Mount(Box::new(StoredMountV3 {
                tamed,
                owner_uuid,
                saddled,
                has_chest,
                temper,
                max_temper,
                variant,
                jump_strength,
                speed_bonus,
                jump_charge,
                is_rearing,
                dash_cooldown,
                is_sitting,
                armor_item,
                chest_slots,
                wander_timer,
                wander_dir,
            })))
        }
        4 => {
            let wood = read_u8(reader)?;
            let has_chest = read_bool_v3(reader)?;
            let paddle_left = read_bool_v3(reader)?;
            let paddle_right = read_bool_v3(reader)?;
            let delta_rotation = read_f32(reader)?;
            let bubble_time = reader.i32_be()?;
            let hurt_time = reader.i32_be()?;
            let hurt_dir = reader.i32_be()?;
            let damage = read_f32(reader)?;
            let chest_slots = match read_u8(reader)? {
                0 => None,
                1 => {
                    let mut slots = Box::new([None; REGION_CHEST_SLOTS]);
                    for slot in slots.iter_mut() {
                        *slot = read_opt_item_slot_v3(reader)?;
                    }
                    Some(slots)
                }
                _ => return Err(RegionCheckpointError::InvalidTag),
            };
            Ok(StoredEntityKindV3::Boat(StoredBoatV3 {
                wood,
                has_chest,
                paddle_left,
                paddle_right,
                delta_rotation,
                bubble_time,
                hurt_time,
                hurt_dir,
                damage,
                chest_slots,
            }))
        }
        5 => {
            let kind = read_u8(reader)?;
            let custom_block = read_opt_u32(reader)?;
            let custom_offset = reader.i32_be()?;
            let tnt_fuse = reader.i32_be()?;
            let fuel_ticks = read_u16(reader)?;
            let chest_slots = match read_u8(reader)? {
                0 => None,
                1 => {
                    let mut slots = Box::new([None; REGION_CHEST_SLOTS]);
                    for slot in slots.iter_mut() {
                        *slot = read_opt_item_slot_v3(reader)?;
                    }
                    Some(slots)
                }
                _ => return Err(RegionCheckpointError::InvalidTag),
            };
            Ok(StoredEntityKindV3::Minecart(StoredMinecartV3 {
                kind,
                custom_block,
                custom_offset,
                tnt_fuse,
                fuel_ticks,
                chest_slots,
            }))
        }
        6 => Ok(StoredEntityKindV3::Projectile(StoredProjectileV3 {
            kind: read_u8(reader)?,
            owner_id: read_opt_i32(reader)?,
            target_id: read_opt_i32(reader)?,
            base_damage: read_f64(reader)?,
            pierce_level: read_u8(reader)?,
            loyalty: read_u8(reader)?,
            in_ground: read_bool_v3(reader)?,
            pickup_allowed: read_bool_v3(reader)?,
            crit: read_bool_v3(reader)?,
            potion_effect_id: read_opt_u16(reader)?,
            effect_duration_ticks: read_u32(reader)?,
            effect_amplifier: read_u8(reader)?,
            explosion_power: read_f32(reader)?,
            shake_ticks: read_u8(reader)?,
        })),
        7 => Ok(StoredEntityKindV3::Item {
            item: read_u32(reader)?,
            count: read_u8(reader)?,
            pickup_delay: read_u16(reader)?,
        }),
        8 => Ok(StoredEntityKindV3::XpOrb {
            value: read_u32(reader)?,
        }),
        9 => Ok(StoredEntityKindV3::FallingBlock {
            block_state: read_u32(reader)?,
            start_pos: read_block_pos(reader)?,
            hurt_entities: read_bool_v3(reader)?,
            fall_damage_per_distance: read_f32(reader)?,
            max_fall_damage: reader.i32_be()?,
        }),
        10 => Ok(StoredEntityKindV3::PrimedTnt {
            fuse: read_u16(reader)?,
            owner_id: read_opt_i32(reader)?,
            block_state: read_u32(reader)?,
        }),
        11 => Ok(StoredEntityKindV3::EndCrystal {
            beam_target: read_opt_block_pos(reader)?,
            show_bottom: read_bool_v3(reader)?,
        }),
        12 => {
            let small = read_bool_v3(reader)?;
            let show_arms = read_bool_v3(reader)?;
            let no_base_plate = read_bool_v3(reader)?;
            let marker = read_bool_v3(reader)?;
            let mut poses = [[0.0_f32; 3]; 6];
            for pose in &mut poses {
                *pose = [read_f32(reader)?, read_f32(reader)?, read_f32(reader)?];
            }
            Ok(StoredEntityKindV3::ArmorStand {
                small,
                show_arms,
                no_base_plate,
                marker,
                poses,
            })
        }
        13 => Ok(StoredEntityKindV3::ItemFrame {
            facing: read_u8(reader)?,
            item: read_opt_u32(reader)?,
            count: read_u8(reader)?,
            rotation: read_u8(reader)?,
            glowing: read_bool_v3(reader)?,
        }),
        14 => Ok(StoredEntityKindV3::AreaEffectCloud {
            radius: read_f32(reader)?,
            duration: read_u32(reader)?,
            wait_time: read_u32(reader)?,
            effect_id: read_u16(reader)?,
            amplifier: read_u8(reader)?,
        }),
        15 => Ok(StoredEntityKindV3::LightningBolt {
            life_ticks: read_u16(reader)?,
            flashes: read_u8(reader)?,
            visual_only: read_bool_v3(reader)?,
        }),
        16 => Ok(StoredEntityKindV3::FishingBobber {
            owner_id: reader.i32_be()?,
            hooked_entity: read_opt_i32(reader)?,
            biting: read_bool_v3(reader)?,
        }),
        17 => Ok(StoredEntityKindV3::GenericMisc),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_v3_extension(
    reader: &mut Reader<'_>,
    weather: &mut StoredWeatherV3,
    dragon_fight: &mut StoredDragonFightV3,
    dimensions: &mut [StoredDimensionData],
) -> Result<(), RegionCheckpointError> {
    if reader.remaining().len() < 4 || &reader.remaining()[..4] != REGION_CHECKPOINT_V3_EXT_MAGIC {
        return Err(RegionCheckpointError::TrailingBytes);
    }
    let _magic = reader.take(4, 4)?;
    let ext_version = read_u16(reader)?;
    if ext_version != REGION_CHECKPOINT_V3_EXT_VERSION {
        return Err(RegionCheckpointError::InvalidTag);
    }

    weather.rain_level = read_f32(reader)?;
    weather.thunder_level = read_f32(reader)?;

    dragon_fight.arena_initialized = read_bool_v3(reader)?;
    dragon_fight.crystals_alive = read_u32(reader)?;
    let rem_count = read_checked_count(
        reader,
        MAX_REGION_V3_GATEWAYS,
        1,
        RegionCheckpointError::GatewayLimit,
    )?;
    dragon_fight.remaining_gateways = reader.take(rem_count, rem_count)?.to_vec();
    dragon_fight.dragon = match read_u8(reader)? {
        0 => None,
        1 => Some(StoredDragonStateV3 {
            entity_id: reader.i32_be()?,
            dragon_uuid: read_opt_uuid(reader)?,
            phase: read_u8(reader)?,
            phase_ticks: read_u32(reader)?,
            sitting_damage_received: read_f32(reader)?,
            flame_cycles: read_u8(reader)?,
            death_ticks: read_u32(reader)?,
            xp_dropped: read_u32(reader)?,
            nearest_crystal_id: read_opt_i32(reader)?,
            target_player_id: read_opt_i32(reader)?,
            target_pos: [read_f64(reader)?, read_f64(reader)?, read_f64(reader)?],
            patrol_node_index: read_u32(reader)?,
            fireball_cooldown: read_u32(reader)?,
            flap_time: read_f32(reader)?,
            rng_state: read_u64(reader)?,
        }),
        _ => return Err(RegionCheckpointError::InvalidTag),
    };
    dragon_fight.respawn = match read_u8(reader)? {
        0 => None,
        1 => Some(StoredDragonRespawnV3 {
            stage: read_u8(reader)?,
            stage_ticks: read_u32(reader)?,
            pillar_index: read_u32(reader)?,
            crystal_ids: [
                reader.i32_be()?,
                reader.i32_be()?,
                reader.i32_be()?,
                reader.i32_be()?,
            ],
        }),
        _ => return Err(RegionCheckpointError::InvalidTag),
    };
    dragon_fight.boss_uuid = read_uuid(reader)?;
    dragon_fight.boss_progress = read_f32(reader)?;
    dragon_fight.boss_visible = read_bool_v3(reader)?;
    dragon_fight.ticks_since_crystal_scan = read_u32(reader)?;
    dragon_fight.ticks_since_dragon_seen = read_u32(reader)?;

    for dim in dimensions.iter_mut() {
        let f_count = read_checked_count(
            reader,
            MAX_REGION_V3_BLOCK_ENTITIES,
            24,
            RegionCheckpointError::BlockEntityLimit,
        )?;
        let mut furnaces = Vec::new();
        furnaces
            .try_reserve_exact(f_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..f_count {
            furnaces.push(StoredFurnaceV3 {
                pos: read_block_pos(reader)?,
                input: read_opt_stack_v3(reader)?,
                fuel: read_opt_stack_v3(reader)?,
                output: read_opt_stack_v3(reader)?,
                burn_time: read_u16(reader)?,
                burn_duration: read_u16(reader)?,
                cook_progress: read_u16(reader)?,
                cook_total: read_u16(reader)?,
                blast_or_smoker: read_u8(reader)?,
            });
        }
        dim.furnaces = furnaces;

        let b_count = read_checked_count(
            reader,
            MAX_REGION_V3_BLOCK_ENTITIES,
            20,
            RegionCheckpointError::BlockEntityLimit,
        )?;
        let mut brewing_stands = Vec::new();
        brewing_stands
            .try_reserve_exact(b_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..b_count {
            let pos = read_block_pos(reader)?;
            let mut bottles = [None; REGION_BREWING_BOTTLES];
            for bottle in &mut bottles {
                *bottle = match read_u8(reader)? {
                    0 => None,
                    1 => Some(StoredBrewingBottleV3 {
                        item: read_u32(reader)?,
                        potion: read_u8(reader)?,
                    }),
                    _ => return Err(RegionCheckpointError::InvalidTag),
                };
            }
            brewing_stands.push(StoredBrewingStandV3 {
                pos,
                bottles,
                reagent: read_opt_u32(reader)?,
                fuel_points: read_u8(reader)?,
                brew_time: read_u16(reader)?,
                last_reagent: read_opt_u32(reader)?,
            });
        }
        dim.brewing_stands = brewing_stands;

        let c_count = read_checked_count(
            reader,
            MAX_REGION_V3_BLOCK_ENTITIES,
            14 + REGION_CHEST_SLOTS,
            RegionCheckpointError::BlockEntityLimit,
        )?;
        let mut chest_slots = Vec::new();
        chest_slots
            .try_reserve_exact(c_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..c_count {
            let pos = read_block_pos(reader)?;
            let be_type = read_u16(reader)?;
            let mut slots: [Option<StoredStackV3>; REGION_CHEST_SLOTS] =
                core::array::from_fn(|_| None);
            for slot in &mut slots {
                *slot = read_opt_stack_v3(reader)?;
            }
            chest_slots.push(StoredChestV3 {
                pos,
                be_type,
                slots,
            });
        }
        dim.chest_slots = chest_slots;

        let gw_count = read_checked_count(
            reader,
            MAX_REGION_V3_BLOCK_ENTITIES,
            26,
            RegionCheckpointError::BlockEntityLimit,
        )?;
        let mut end_gateways = Vec::new();
        end_gateways
            .try_reserve_exact(gw_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..gw_count {
            end_gateways.push(StoredEndGatewayV3 {
                pos: read_block_pos(reader)?,
                exit_portal: read_opt_block_pos(reader)?,
                exact_teleport: read_bool_v3(reader)?,
                age: read_u64(reader)?,
                teleport_cooldown: read_u32(reader)?,
            });
        }
        dim.end_gateways = end_gateways;

        let st_count = read_checked_count(
            reader,
            MAX_REGION_V3_TICKS,
            30,
            RegionCheckpointError::TickLimit,
        )?;
        let mut scheduled_ticks = Vec::new();
        scheduled_ticks
            .try_reserve_exact(st_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..st_count {
            let trigger_tick = read_u64(reader)?;
            let priority = read_u8(reader)? as i8;
            let sequence = read_u64(reader)?;
            let pos = read_block_pos(reader)?;
            let kind = match read_u8(reader)? {
                0 => StoredTickKindV3::Block,
                1 => StoredTickKindV3::Fluid(read_u8(reader)?),
                2 => StoredTickKindV3::FallingBlock,
                3 => StoredTickKindV3::Redstone,
                4 => StoredTickKindV3::Fire,
                _ => return Err(RegionCheckpointError::InvalidTag),
            };
            scheduled_ticks.push(StoredScheduledTickV3 {
                trigger_tick,
                priority,
                sequence,
                pos,
                kind,
            });
        }
        dim.scheduled_ticks = scheduled_ticks;

        let ft_count = read_checked_count(
            reader,
            MAX_REGION_V3_TICKS,
            22,
            RegionCheckpointError::TickLimit,
        )?;
        let mut fluid_ticks = Vec::new();
        fluid_ticks
            .try_reserve_exact(ft_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..ft_count {
            fluid_ticks.push(StoredFluidTickV3 {
                trigger_tick: read_u64(reader)?,
                pos: read_block_pos(reader)?,
                fluid_id: read_u8(reader)?,
                priority: read_u8(reader)? as i8,
            });
        }
        dim.fluid_ticks = fluid_ticks;

        let rs_current_tick = read_u64(reader)?;
        let rs_tick_count = read_checked_count(
            reader,
            MAX_PENDING_REDSTONE_TICKS,
            33,
            RegionCheckpointError::TickLimit,
        )?;
        let mut rs_pending_ticks = Vec::new();
        rs_pending_ticks
            .try_reserve_exact(rs_tick_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..rs_tick_count {
            rs_pending_ticks.push(StoredRedstoneTickV3 {
                target_tick: read_u64(reader)?,
                priority: read_u8(reader)? as i8,
                seq: read_u64(reader)?,
                pos: read_block_pos(reader)?,
                block_id: read_u32(reader)?,
            });
        }
        let rs_ev_count = read_checked_count(
            reader,
            MAX_REGION_V3_TICKS,
            18,
            RegionCheckpointError::TickLimit,
        )?;
        let mut rs_block_events = Vec::new();
        rs_block_events
            .try_reserve_exact(rs_ev_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..rs_ev_count {
            rs_block_events.push(StoredRedstoneBlockEventV3 {
                pos: read_block_pos(reader)?,
                block_id: read_u32(reader)?,
                event_id: read_u8(reader)?,
                param: read_u8(reader)?,
            });
        }
        let rs_tt_count = read_checked_count(
            reader,
            MAX_REGION_V3_TICKS,
            20,
            RegionCheckpointError::TickLimit,
        )?;
        let mut rs_torch_toggles = Vec::new();
        rs_torch_toggles
            .try_reserve_exact(rs_tt_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..rs_tt_count {
            rs_torch_toggles.push(StoredTorchToggleV3 {
                pos: read_block_pos(reader)?,
                when: read_u64(reader)?,
            });
        }
        let rs_cmp_count = read_checked_count(
            reader,
            MAX_REGION_V3_BLOCK_ENTITIES,
            13,
            RegionCheckpointError::BlockEntityLimit,
        )?;
        let mut rs_comparators = Vec::new();
        rs_comparators
            .try_reserve_exact(rs_cmp_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..rs_cmp_count {
            rs_comparators.push((read_block_pos(reader)?, read_u8(reader)?));
        }
        let rs_hop_count = read_checked_count(
            reader,
            MAX_REGION_V3_BLOCK_ENTITIES,
            13,
            RegionCheckpointError::BlockEntityLimit,
        )?;
        let mut rs_hoppers = Vec::new();
        rs_hoppers
            .try_reserve_exact(rs_hop_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..rs_hop_count {
            rs_hoppers.push((read_block_pos(reader)?, read_u8(reader)?));
        }
        let rs_mp_count = read_checked_count(
            reader,
            MAX_REGION_V3_BLOCK_ENTITIES,
            23,
            RegionCheckpointError::BlockEntityLimit,
        )?;
        let mut rs_moving_pistons = Vec::new();
        rs_moving_pistons
            .try_reserve_exact(rs_mp_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..rs_mp_count {
            rs_moving_pistons.push(StoredMovingPistonV3 {
                pos: read_block_pos(reader)?,
                moved_state: read_u32(reader)?,
                direction: read_u8(reader)?,
                extending: read_bool_v3(reader)?,
                is_source_piston: read_bool_v3(reader)?,
                progress: read_f32(reader)?,
            });
        }
        dim.redstone = StoredRedstoneStateV3 {
            current_tick: rs_current_tick,
            pending_ticks: rs_pending_ticks,
            pending_block_events: rs_block_events,
            torch_toggles: rs_torch_toggles,
            comparator_outputs: rs_comparators,
            hopper_cooldowns: rs_hoppers,
            moving_pistons: rs_moving_pistons,
        };

        for ent in &mut dim.entities {
            ent.instance = match read_u8(reader)? {
                0 => None,
                1 => Some(read_entity_instance_v3(reader)?),
                _ => return Err(RegionCheckpointError::InvalidTag),
            };
            ent.kind = match read_u8(reader)? {
                0 => None,
                1 => Some(read_entity_kind_v3(reader)?),
                _ => return Err(RegionCheckpointError::InvalidTag),
            };
        }
    }
    Ok(())
}

pub fn decode_region_checkpoint_v3(
    bytes: &[u8],
) -> Result<RegionCheckpointV3, RegionCheckpointError> {
    let (generation, payload) = verify_and_extract_payload(bytes, REGION_CHECKPOINT_V3_MAGIC)?;

    let mut reader = Reader::new(payload);
    let seed = reader.i64_be()?;
    let world_revision = read_u64(&mut reader)?;
    let world_time = reader.i64_be()?;
    let day_time = reader.i64_be()?;

    let clear_weather_time = read_u32(&mut reader)?;
    let rain_time = read_u32(&mut reader)?;
    let thunder_time = read_u32(&mut reader)?;
    let raining = read_bool_v3(&mut reader)?;
    let thundering = read_bool_v3(&mut reader)?;
    let mut weather = StoredWeatherV3 {
        clear_weather_time,
        rain_time,
        thunder_time,
        raining,
        thundering,
        rain_level: if raining { 1.0 } else { 0.0 },
        thunder_level: if thundering { 1.0 } else { 0.0 },
    };

    let spawn_dimension = read_str_v3(&mut reader)?;
    let spawn_pos = read_block_pos(&mut reader)?;

    let dragon_killed = read_bool_v3(&mut reader)?;
    let previously_killed = read_bool_v3(&mut reader)?;
    let exit_portal = read_block_pos(&mut reader)?;
    let gw_count =
        usize::try_from(read_u32(&mut reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if gw_count > MAX_REGION_V3_GATEWAYS {
        return Err(RegionCheckpointError::GatewayLimit);
    }
    let gw_slice = reader.take(gw_count, gw_count)?;
    let gateways = gw_slice.to_vec();
    let mut dragon_fight = StoredDragonFightV3 {
        dragon_killed,
        previously_killed,
        exit_portal,
        gateways,
        remaining_gateways: Vec::new(),
        arena_initialized: false,
        crystals_alive: 0,
        dragon: None,
        respawn: None,
        boss_uuid: [0; 16],
        boss_progress: if dragon_killed { 0.0 } else { 1.0 },
        boss_visible: false,
        ticks_since_crystal_scan: 0,
        ticks_since_dragon_seen: 0,
    };

    let dim_count =
        usize::try_from(read_u32(&mut reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if dim_count > MAX_REGION_V3_DIMENSIONS {
        return Err(RegionCheckpointError::DimensionLimit);
    }
    let mut dimensions = Vec::new();
    dimensions
        .try_reserve_exact(dim_count)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    for _ in 0..dim_count {
        let dimension_key = read_str_v3(&mut reader)?;
        let center = ChunkPos {
            x: reader.i32_be()?,
            z: reader.i32_be()?,
        };

        let delta_count = usize::try_from(read_u32(&mut reader)?)
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        if delta_count > MAX_REGION_DELTAS {
            return Err(RegionCheckpointError::BlockDeltaLimit);
        }
        let min_delta_bytes = delta_count
            .checked_mul(16)
            .ok_or(RegionCheckpointError::SizeOverflow)?;
        if min_delta_bytes > reader.remaining().len() {
            return Err(RegionCheckpointError::Truncated);
        }
        let mut block_deltas = Vec::new();
        block_deltas
            .try_reserve_exact(delta_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..delta_count {
            let pos = read_block_pos(&mut reader)?;
            let state = read_u32(&mut reader)?;
            block_deltas.push((pos, state));
        }

        let be_count = usize::try_from(read_u32(&mut reader)?)
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        if be_count > MAX_REGION_V3_BLOCK_ENTITIES {
            return Err(RegionCheckpointError::BlockEntityLimit);
        }
        let min_be_bytes = be_count
            .checked_mul(18)
            .ok_or(RegionCheckpointError::SizeOverflow)?;
        if min_be_bytes > reader.remaining().len() {
            return Err(RegionCheckpointError::Truncated);
        }
        let mut block_entities = Vec::new();
        block_entities
            .try_reserve_exact(be_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..be_count {
            let pos = read_block_pos(&mut reader)?;
            let be_type = read_u16(&mut reader)?;
            let nbt_payload = read_blob_v3(&mut reader)?;
            block_entities.push(StoredBlockEntityRecord {
                pos,
                be_type,
                nbt_payload,
            });
        }

        let ent_count = usize::try_from(read_u32(&mut reader)?)
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        if ent_count > MAX_REGION_V3_ENTITIES {
            return Err(RegionCheckpointError::EntityLimit);
        }
        let min_ent_bytes = ent_count
            .checked_mul(82)
            .ok_or(RegionCheckpointError::SizeOverflow)?;
        if min_ent_bytes > reader.remaining().len() {
            return Err(RegionCheckpointError::Truncated);
        }
        let mut entities = Vec::new();
        entities
            .try_reserve_exact(ent_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..ent_count {
            let type_id = read_u16(&mut reader)?;
            let uuid_slice = reader.take(16, 16)?;
            let mut uuid = [0_u8; 16];
            uuid.copy_from_slice(uuid_slice);
            let position = [
                read_f64(&mut reader)?,
                read_f64(&mut reader)?,
                read_f64(&mut reader)?,
            ];
            let velocity = [
                read_f64(&mut reader)?,
                read_f64(&mut reader)?,
                read_f64(&mut reader)?,
            ];
            let rotation = [read_f32(&mut reader)?, read_f32(&mut reader)?];
            let health = read_f32(&mut reader)?;
            let ent_payload = read_blob_v3(&mut reader)?;
            entities.push(StoredEntityRecord {
                type_id,
                uuid,
                position,
                velocity,
                rotation,
                health,
                payload: ent_payload,
                instance: None,
                kind: None,
            });
        }

        let ground = read_ground(&mut reader)?;
        dimensions.push(StoredDimensionData {
            dimension_key,
            center,
            block_deltas,
            block_entities,
            furnaces: Vec::new(),
            brewing_stands: Vec::new(),
            chest_slots: Vec::new(),
            end_gateways: Vec::new(),
            entities,
            scheduled_ticks: Vec::new(),
            fluid_ticks: Vec::new(),
            redstone: StoredRedstoneStateV3::default(),
            ground,
        });
    }

    let player_count =
        usize::try_from(read_u32(&mut reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if player_count > MAX_REGION_V2_PLAYERS {
        return Err(RegionCheckpointError::PlayerLimit);
    }
    let mut players = Vec::new();
    players
        .try_reserve_exact(player_count)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    for _ in 0..player_count {
        let uuid_slice = reader.take(16, 16)?;
        let mut player_uuid = [0_u8; 16];
        player_uuid.copy_from_slice(uuid_slice);
        let dimension_key = read_str_v3(&mut reader)?;
        let position = [
            read_f64(&mut reader)?,
            read_f64(&mut reader)?,
            read_f64(&mut reader)?,
        ];
        let velocity = [
            read_f64(&mut reader)?,
            read_f64(&mut reader)?,
            read_f64(&mut reader)?,
        ];
        let rotation = [read_f32(&mut reader)?, read_f32(&mut reader)?];
        let motion = read_motion(&mut reader)?;
        let health = read_f32(&mut reader)?;
        let food = reader.i32_be()?;
        let saturation = read_f32(&mut reader)?;
        let exhaustion = read_f32(&mut reader)?;
        let air_raw = reader.i32_be()?;
        let air_ticks =
            i16::try_from(air_raw).map_err(|_| RegionCheckpointError::InvalidPlayerPosition)?;
        let xp_level = read_u32(&mut reader)?;
        let xp_progress = read_f32(&mut reader)?;
        let xp_total = read_u32(&mut reader)?;
        let selected_slot = read_u8(&mut reader)?;
        let respawn = match read_u8(&mut reader)? {
            0 => None,
            1 => {
                let rdim = read_str_v3(&mut reader)?;
                let rpos = read_block_pos(&mut reader)?;
                let forced = read_bool_v3(&mut reader)?;
                Some((rdim, rpos, forced))
            }
            _ => return Err(RegionCheckpointError::InvalidTag),
        };
        let eff_count = usize::try_from(read_u32(&mut reader)?)
            .map_err(|_| RegionCheckpointError::SizeOverflow)?;
        if eff_count > MAX_REGION_V3_EFFECTS {
            return Err(RegionCheckpointError::EffectLimit);
        }
        let mut effects = Vec::new();
        effects
            .try_reserve_exact(eff_count)
            .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
        for _ in 0..eff_count {
            let effect_id = read_u8(&mut reader)?;
            let amplifier = read_u8(&mut reader)?;
            let duration_ticks = reader.i32_be()?;
            let ambient = read_bool_v3(&mut reader)?;
            let show_particles = read_bool_v3(&mut reader)?;
            let show_icon = read_bool_v3(&mut reader)?;
            effects.push(StoredEffectV3 {
                effect_id,
                amplifier,
                duration_ticks,
                ambient,
                show_particles,
                show_icon,
            });
        }
        let inventory_max_count = read_u32(&mut reader)?;
        let mut slots: [Option<StoredStackV3>; REGION_INVENTORY_SLOTS] =
            core::array::from_fn(|_| None);
        for slot in &mut slots {
            *slot = read_opt_stack_v3(&mut reader)?;
        }
        let mut ender_chest: [Option<StoredStackV3>; REGION_ENDER_CHEST_SLOTS] =
            core::array::from_fn(|_| None);
        for slot in &mut ender_chest {
            *slot = read_opt_stack_v3(&mut reader)?;
        }
        let cursor = read_opt_stack_v3(&mut reader)?;
        let ledger = read_ledger(&mut reader)?;
        players.push(StoredPlayerV3 {
            gameplay: None,
            player_uuid,
            dimension_key,
            position,
            velocity,
            rotation,
            motion,
            health,
            food,
            saturation,
            exhaustion,
            air_ticks,
            xp_level,
            xp_progress,
            xp_total,
            selected_slot,
            respawn,
            effects,
            inventory_max_count,
            slots,
            ender_chest,
            cursor,
            ledger,
        });
    }

    let mut settings = None;
    let mut surveys = Vec::new();
    let mut tick_snapshot = None;
    let mut timers = Vec::new();
    if !reader.remaining().is_empty() {
        read_v3_extension(
            &mut reader,
            &mut weather,
            &mut dragon_fight,
            &mut dimensions,
        )?;
        if reader.remaining().starts_with(b"ILTM") {
            reader.take(4, 4)?;
            let count =
                read_checked_count(&mut reader, 4096, 11, RegionCheckpointError::TickLimit)?;
            for _ in 0..count {
                let tick = read_u64(&mut reader)?;
                let name = read_str_v3(&mut reader)?;
                if name.len() > 256 {
                    return Err(RegionCheckpointError::InvalidTag);
                }
                timers.push((tick, name));
            }
        }
        let attributed = reader.remaining().starts_with(b"ILT2");
        if attributed || reader.remaining().starts_with(b"ILTS") {
            let read_id = |reader: &mut Reader<'_>| -> Result<[u8; 16], RegionCheckpointError> {
                let mut id = [0; 16];
                id.copy_from_slice(reader.take(16, 16)?);
                Ok(id)
            };
            use ironleaf_sim::redstone::sculk::{Charge, Wave};
            reader.take(4, 4)?;
            let mut snapshot = Box::new(TickSnapshot {
                warnings: Default::default(),
                streams: [[0; 2]; 4],
                sculk: Default::default(),
            });
            if attributed {
                for _ in 0..read_checked_count(
                    &mut reader,
                    MAX_REGION_V2_PLAYERS,
                    25,
                    RegionCheckpointError::TickLimit,
                )? {
                    let id = read_id(&mut reader)?;
                    let warning = (read_u64(&mut reader)?, read_u8(&mut reader)?);
                    if snapshot.warnings.insert(id, warning).is_some() {
                        return Err(RegionCheckpointError::InvalidTag);
                    }
                }
            }
            for stream in &mut snapshot.streams {
                *stream = [read_u64(&mut reader)?, read_u64(&mut reader)?];
            }
            for queue in &mut snapshot.sculk {
                if attributed {
                    queue.random_state = read_u64(&mut reader)?;
                    for _ in 0..read_checked_count(
                        &mut reader,
                        4096,
                        28,
                        RegionCheckpointError::TickLimit,
                    )? {
                        if queue
                            .active
                            .insert(read_block_pos(&mut reader)?, read_id(&mut reader)?)
                            .is_some()
                        {
                            return Err(RegionCheckpointError::InvalidTag);
                        }
                    }
                }
                for _ in
                    0..read_checked_count(&mut reader, 4096, 30, RegionCheckpointError::TickLimit)?
                {
                    let p = read_block_pos(&mut reader)?;
                    let wave = Wave {
                        sent: read_u64(&mut reader)?,
                        distance: read_f64(&mut reader)?,
                        frequency: read_u8(&mut reader)?,
                        player: read_bool_v3(&mut reader)?,
                        owner: if attributed && read_bool_v3(&mut reader)? {
                            Some(read_id(&mut reader)?)
                        } else {
                            None
                        },
                    };
                    if queue.pending.insert(p, wave).is_some() {
                        return Err(RegionCheckpointError::InvalidTag);
                    }
                }
                for _ in
                    0..read_checked_count(&mut reader, 256, 14, RegionCheckpointError::TickLimit)?
                {
                    let source = read_block_pos(&mut reader)?;
                    let frequency = read_u8(&mut reader)?;
                    let player = read_bool_v3(&mut reader)?;
                    let step = if attributed {
                        read_bool_v3(&mut reader)?
                    } else {
                        frequency == 1
                    };
                    let owner = if attributed && read_bool_v3(&mut reader)? {
                        Some(read_id(&mut reader)?)
                    } else {
                        None
                    };
                    queue.events.push(ironleaf_sim::redstone::sculk::Vibration {
                        source,
                        frequency,
                        player,
                        owner,
                        step,
                    });
                }
                for _ in
                    0..read_checked_count(&mut reader, 256, 27, RegionCheckpointError::TickLimit)?
                {
                    queue.charges.push_back(Charge {
                        catalyst: read_block_pos(&mut reader)?,
                        cursor: read_block_pos(&mut reader)?,
                        remaining: read_u16(&mut reader)?,
                        first: read_bool_v3(&mut reader)?,
                    });
                }
            }
            tick_snapshot = Some(snapshot);
        }
        if reader.remaining().starts_with(b"ILM1") {
            use ironleaf_model::DimensionId;
            reader.take(4, 4)?;
            let count = read_checked_count(
                &mut reader,
                MAX_SURVEYS,
                SURVEY_BYTES,
                RegionCheckpointError::InvalidTag,
            )?;
            for _ in 0..count {
                let dim = match read_u8(&mut reader)? {
                    0 => DimensionId::Overworld,
                    1 => DimensionId::Nether,
                    2 => DimensionId::End,
                    _ => return Err(RegionCheckpointError::InvalidTag),
                };
                let origin = ChunkPos {
                    x: reader.i32_be()?,
                    z: reader.i32_be()?,
                };
                let colors = reader.take(SURVEY_PIXELS, SURVEY_PIXELS)?.to_vec();
                surveys.push(StoredSurvey {
                    dim,
                    origin,
                    colors,
                });
            }
        }
        if reader.remaining().starts_with(gameplay::MAGIC) {
            settings = gameplay::read(&mut reader, &mut players)?;
        }
        if !reader.remaining().is_empty() {
            return Err(RegionCheckpointError::TrailingBytes);
        }
    }

    let checkpoint = RegionCheckpointV3 {
        settings,
        surveys,
        tick_snapshot,
        timers,
        generation,
        seed,
        world_revision,
        world_time,
        day_time,
        weather,
        spawn_dimension,
        spawn_pos,
        dragon_fight,
        dimensions,
        players,
    };
    validate_checkpoint_v3(&checkpoint)?;
    Ok(checkpoint)
}

/// Decode `ILRG\x03` directly, or losslessly upgrade `ILRG\x02` / `ILRG\x01` into
/// [`RegionCheckpointV3`] using caller-supplied legacy block-state and item remappers.
pub fn decode_region_checkpoint_v3_or_upgrade(
    bytes: &[u8],
    remap_block: impl Fn(BlockState) -> u32,
    remap_item: impl Fn(u32) -> u32,
) -> Result<RegionCheckpointV3, RegionCheckpointError> {
    if bytes.len() < HEADER_BYTES {
        return Err(RegionCheckpointError::Truncated);
    }
    if &bytes[..5] == REGION_CHECKPOINT_V3_MAGIC {
        decode_region_checkpoint_v3(bytes)
    } else if &bytes[..5] == REGION_CHECKPOINT_V2_MAGIC {
        let v2 = decode_region_checkpoint_v2(bytes)?;
        Ok(RegionCheckpointV3::from_v2(&v2, remap_block, remap_item))
    } else if &bytes[..5] == REGION_CHECKPOINT_MAGIC {
        let v1 = decode_region_checkpoint(bytes)?;
        Ok(RegionCheckpointV3::from_v1(&v1, remap_block, remap_item))
    } else {
        Err(RegionCheckpointError::InvalidMagic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_checkpoint() -> RegionCheckpointV1 {
        let mut slots = [None; REGION_INVENTORY_SLOTS];
        slots[0] = Some(StoredStack {
            item: 42,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 7,
                maximum: 59,
            }),
        });
        slots[3] = Some(StoredStack {
            item: 17,
            count: 64,
            wear: None,
        });
        RegionCheckpointV1 {
            generation: 1,
            seed: -123_456_789,
            center: ChunkPos { x: -2, z: 5 },
            world_revision: 99,
            player_uuid: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
            actor_position: BlockPos { x: 8, y: 65, z: -3 },
            selected_slot: 3,
            rotation: [-135.5, 22.25],
            motion: Some(StoredRegionMotion {
                position: [8.5, 65.0, -2.5],
                vertical_velocity: -0.0784,
                grounded: true,
                jump_held: false,
                jump_delay: 4,
                crouching: true,
                sprinting: false,
                jump_requested: true,
            }),
            inventory_max_count: 64,
            slots,
            cursor: Some(StoredStack {
                item: 99,
                count: 3,
                wear: None,
            }),
            ground: StoredRegionGround {
                revision: 12,
                tick: 400,
                next_id: 2,
                entries: vec![StoredRegionGroundItem {
                    id: 1,
                    position: BlockPos { x: 9, y: 65, z: -3 },
                    stack: StoredStack {
                        item: 17,
                        count: 2,
                        wear: None,
                    },
                    available_at: 420,
                }],
            },
            ledger: StoredRegionLedger {
                material_state: 10,
                resource_item: 17,
                resource_stack_limit: 64,
                tool_item: 42,
                tool_durability: 59,
                revision: 15,
                material_budget: 100,
                destroyed_material: 12,
                tool_budget: 200,
                spent_wear: 7,
                broken_tools: 1,
                issued_wear: 59,
                broken_wear: 59,
            },
            block_deltas: vec![
                (BlockPos { x: -1, y: 64, z: 0 }, BlockState(0)),
                (BlockPos { x: -1, y: 65, z: 0 }, BlockState(9)),
                (BlockPos { x: 2, y: 63, z: -4 }, BlockState(12)),
            ],
        }
    }

    #[test]
    fn crc32_matches_ieee_check_vector() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn encode_decode_roundtrip() -> Result<(), String> {
        let checkpoint = sample_checkpoint();
        let encoded = encode_region_checkpoint(&checkpoint).map_err(|e| format!("{e:?}"))?;
        let decoded = decode_region_checkpoint(&encoded).map_err(|e| format!("{e:?}"))?;
        if decoded != checkpoint {
            return Err("decoded checkpoint mismatch".into());
        }
        Ok(())
    }

    #[test]
    fn bit_flip_fails_crc_check() -> Result<(), String> {
        let checkpoint = sample_checkpoint();
        let mut encoded = encode_region_checkpoint(&checkpoint).map_err(|e| format!("{e:?}"))?;
        let last = encoded.len() - 1;
        encoded[last] ^= 0x01;
        assert!(matches!(
            decode_region_checkpoint(&encoded),
            Err(RegionCheckpointError::CrcMismatch { .. })
        ));
        let mut header_corrupt =
            encode_region_checkpoint(&checkpoint).map_err(|e| format!("{e:?}"))?;
        header_corrupt[6] ^= 0x01;
        assert!(matches!(
            decode_region_checkpoint(&header_corrupt),
            Err(RegionCheckpointError::CrcMismatch { .. })
        ));
        Ok(())
    }

    #[test]
    fn truncation_and_trailing_bytes_fail_closed() -> Result<(), String> {
        let checkpoint = sample_checkpoint();
        let encoded = encode_region_checkpoint(&checkpoint).map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            decode_region_checkpoint(&encoded[..encoded.len() - 1]),
            Err(RegionCheckpointError::Truncated)
        ));
        let mut with_trailing = encoded.clone();
        with_trailing.push(0);
        assert!(matches!(
            decode_region_checkpoint(&with_trailing),
            Err(RegionCheckpointError::PayloadLengthMismatch)
        ));
        Ok(())
    }

    #[test]
    fn rejects_unsorted_and_duplicate_block_deltas() {
        let mut unsorted = sample_checkpoint();
        unsorted.block_deltas.swap(0, 1);
        assert_eq!(
            encode_region_checkpoint(&unsorted),
            Err(RegionCheckpointError::UnsortedBlockDeltas)
        );

        let mut duplicate = sample_checkpoint();
        duplicate.block_deltas[1].0 = duplicate.block_deltas[0].0;
        assert_eq!(
            encode_region_checkpoint(&duplicate),
            Err(RegionCheckpointError::DuplicateBlockDelta)
        );
    }

    #[test]
    fn rejects_invalid_fields_on_encode_and_decode() -> Result<(), String> {
        let mut zero_gen = sample_checkpoint();
        zero_gen.generation = 0;
        assert_eq!(
            encode_region_checkpoint(&zero_gen),
            Err(RegionCheckpointError::InvalidGeneration)
        );

        let mut bad_slot = sample_checkpoint();
        bad_slot.selected_slot = 9;
        assert_eq!(
            encode_region_checkpoint(&bad_slot),
            Err(RegionCheckpointError::InvalidSelectedSlot)
        );

        let mut bad_pitch = sample_checkpoint();
        bad_pitch.rotation = [0.0, 90.5];
        assert_eq!(
            encode_region_checkpoint(&bad_pitch),
            Err(RegionCheckpointError::InvalidRotation)
        );

        let mut nan_motion = sample_checkpoint();
        if let Some(motion) = &mut nan_motion.motion {
            motion.position[1] = f64::NAN;
        }
        assert_eq!(
            encode_region_checkpoint(&nan_motion),
            Err(RegionCheckpointError::InvalidMotion)
        );

        let mut bad_stack = sample_checkpoint();
        bad_stack.slots[1] = Some(StoredStack {
            item: 1,
            count: 2,
            wear: Some(StoredToolWear {
                damage: 0,
                maximum: 10,
            }),
        });
        assert_eq!(
            encode_region_checkpoint(&bad_stack),
            Err(RegionCheckpointError::InvalidStack)
        );
        Ok(())
    }

    #[test]
    fn v2_encode_decode_roundtrip_and_v1_lossless_upgrade() -> Result<(), String> {
        let v1 = sample_checkpoint();
        let v1_bytes = encode_region_checkpoint(&v1).map_err(|e| format!("{e:?}"))?;
        let upgraded =
            decode_region_checkpoint_v2_or_upgrade(&v1_bytes).map_err(|e| format!("{e:?}"))?;
        assert_eq!(upgraded.generation, v1.generation);
        assert_eq!(upgraded.seed, v1.seed);
        assert_eq!(upgraded.center, v1.center);
        assert_eq!(upgraded.world_revision, v1.world_revision);
        assert_eq!(upgraded.world_time, 0);
        assert_eq!(upgraded.day_time, 0);
        assert_eq!(upgraded.ground, v1.ground);
        assert_eq!(upgraded.block_deltas, v1.block_deltas);
        assert_eq!(upgraded.players.len(), 1);
        assert_eq!(upgraded.players[0].player_uuid, v1.player_uuid);
        assert_eq!(upgraded.players[0].health, DEFAULT_PLAYER_HEALTH);
        assert_eq!(upgraded.players[0].food, DEFAULT_PLAYER_FOOD);
        assert_eq!(upgraded.players[0].saturation, DEFAULT_PLAYER_SATURATION);
        assert_eq!(upgraded.players[0].slots, v1.slots);
        assert_eq!(upgraded.players[0].ledger, v1.ledger);
        assert!(upgraded.containers.is_empty());

        let mut p2 = upgraded.players[0].clone();
        p2.player_uuid = [0x99; 16];
        p2.health = 13.5;
        p2.food = 17;
        p2.saturation = 2.5;
        p2.actor_position = BlockPos {
            x: 40,
            y: 70,
            z: -12,
        };
        let v2 = RegionCheckpointV2 {
            generation: 7,
            seed: 42,
            center: ChunkPos { x: 0, z: 0 },
            world_revision: 99,
            world_time: 12_345,
            day_time: 6_000,
            players: vec![upgraded.players[0].clone(), p2],
            containers: vec![
                StoredContainerRecord {
                    position: BlockPos { x: 2, y: 64, z: 3 },
                    kind: StoredContainerKind::Chest,
                    burn_time: 0,
                    cook_time: 0,
                    slots: vec![
                        Some(StoredStack {
                            item: 23,
                            count: 16,
                            wear: None,
                        }),
                        None,
                    ],
                },
                StoredContainerRecord {
                    position: BlockPos { x: 3, y: 64, z: 3 },
                    kind: StoredContainerKind::Furnace,
                    burn_time: 120,
                    cook_time: 45,
                    slots: vec![None; 3],
                },
            ],
            ground: v1.ground.clone(),
            block_deltas: v1.block_deltas.clone(),
        };
        let encoded_v2 = encode_region_checkpoint_v2(&v2).map_err(|e| format!("{e:?}"))?;
        assert_eq!(&encoded_v2[..5], REGION_CHECKPOINT_V2_MAGIC);
        let decoded_v2 =
            decode_region_checkpoint_v2_or_upgrade(&encoded_v2).map_err(|e| format!("{e:?}"))?;
        assert_eq!(decoded_v2, v2);
        Ok(())
    }

    #[test]
    fn v2_rejects_corrupt_crc_invalid_players_and_containers() -> Result<(), String> {
        let mut base = RegionCheckpointV2::from_v1(&sample_checkpoint());
        let mut encoded = encode_region_checkpoint_v2(&base).map_err(|e| format!("{e:?}"))?;
        let last = encoded.len() - 1;
        encoded[last] ^= 0x01;
        assert!(matches!(
            decode_region_checkpoint_v2(&encoded),
            Err(RegionCheckpointError::CrcMismatch { .. })
        ));

        let mut dup_player = base.clone();
        dup_player.players.push(base.players[0].clone());
        assert_eq!(
            encode_region_checkpoint_v2(&dup_player),
            Err(RegionCheckpointError::DuplicatePlayer)
        );

        let mut bad_health = base.clone();
        bad_health.players[0].health = -1.0;
        assert_eq!(
            encode_region_checkpoint_v2(&bad_health),
            Err(RegionCheckpointError::InvalidPlayerHealth)
        );

        let mut bad_food = base.clone();
        bad_food.players[0].food = 25;
        assert_eq!(
            encode_region_checkpoint_v2(&bad_food),
            Err(RegionCheckpointError::InvalidPlayerFood)
        );

        base.containers.push(StoredContainerRecord {
            position: BlockPos { x: 1, y: 64, z: 1 },
            kind: StoredContainerKind::Chest,
            burn_time: 0,
            cook_time: 0,
            slots: vec![None; MAX_CONTAINER_SLOTS + 1],
        });
        assert_eq!(
            encode_region_checkpoint_v2(&base),
            Err(RegionCheckpointError::ContainerSlotLimit)
        );
        Ok(())
    }

    #[test]
    fn v3_roundtrip_and_v1_v2_lossless_upgrade() -> Result<(), String> {
        let v1 = sample_checkpoint();
        let v1_bytes = encode_region_checkpoint(&v1).map_err(|e| format!("{e:?}"))?;
        let remap_block = |st: BlockState| match st.0 {
            2 => 0,
            9 => 14,
            10 => 1,
            11 => 9,
            12 => 10,
            other => other,
        };
        let remap_item = |id: u32| match id {
            23 => 62,
            other => other,
        };
        let upgraded_v1 =
            decode_region_checkpoint_v3_or_upgrade(&v1_bytes, remap_block, remap_item)
                .map_err(|e| format!("{e:?}"))?;
        assert_eq!(upgraded_v1.generation, v1.generation);
        assert_eq!(upgraded_v1.dimensions.len(), 1);
        assert_eq!(
            upgraded_v1.dimensions[0].dimension_key,
            "minecraft:overworld"
        );
        assert_eq!(upgraded_v1.players.len(), 1);
        assert_eq!(upgraded_v1.players[0].player_uuid, v1.player_uuid);
        assert_eq!(upgraded_v1.players[0].air_ticks, DEFAULT_PLAYER_AIR_TICKS);
        assert_eq!(
            upgraded_v1.players[0].ender_chest.len(),
            REGION_ENDER_CHEST_SLOTS
        );
        assert!(
            upgraded_v1.dimensions[0]
                .block_deltas
                .contains(&(BlockPos { x: -1, y: 65, z: 0 }, 14))
        );

        let mut v2 = RegionCheckpointV2::from_v1(&v1);
        v2.generation = 4;
        v2.world_time = 500;
        v2.day_time = 2500;
        v2.containers.push(StoredContainerRecord {
            position: BlockPos { x: 2, y: 64, z: 3 },
            kind: StoredContainerKind::Chest,
            burn_time: 0,
            cook_time: 0,
            slots: vec![Some(StoredStack {
                item: 23,
                count: 16,
                wear: None,
            })],
        });
        v2.containers.push(StoredContainerRecord {
            position: BlockPos { x: 3, y: 64, z: 3 },
            kind: StoredContainerKind::Furnace,
            burn_time: 120,
            cook_time: 45,
            slots: vec![None; 3],
        });
        let v2_bytes = encode_region_checkpoint_v2(&v2).map_err(|e| format!("{e:?}"))?;
        let mut v3 = decode_region_checkpoint_v3_or_upgrade(&v2_bytes, remap_block, remap_item)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(v3.dimensions[0].block_entities.len(), 2);
        assert_eq!(v3.dimensions[0].block_entities[0].nbt_payload[0], 0x0a);

        // Mutate full v3 fields (multi-dimension, weather, dragon fight, effects, XP, ender chest, entities).
        v3.generation = 9;
        v3.weather = StoredWeatherV3 {
            clear_weather_time: 0,
            rain_time: 4000,
            thunder_time: 1200,
            raining: true,
            thundering: true,
            rain_level: 0.85,
            thunder_level: 0.65,
        };
        v3.spawn_dimension = "minecraft:overworld".to_owned();
        v3.spawn_pos = BlockPos {
            x: 12,
            y: 70,
            z: -4,
        };
        v3.dragon_fight = StoredDragonFightV3 {
            dragon_killed: true,
            previously_killed: true,
            exit_portal: BlockPos { x: 0, y: 64, z: 0 },
            gateways: vec![0, 5, 19],
            remaining_gateways: vec![1, 2, 3],
            arena_initialized: true,
            crystals_alive: 4,
            dragon: None,
            respawn: None,
            boss_uuid: [0x55; 16],
            boss_progress: 0.0,
            boss_visible: false,
            ticks_since_crystal_scan: 12,
            ticks_since_dragon_seen: 34,
        };
        v3.dimensions.push(StoredDimensionData {
            dimension_key: "minecraft:the_nether".to_owned(),
            center: ChunkPos { x: 0, z: 0 },
            block_deltas: vec![(BlockPos { x: 4, y: 64, z: 4 }, 49)],
            block_entities: Vec::new(),
            furnaces: Vec::new(),
            brewing_stands: Vec::new(),
            chest_slots: Vec::new(),
            end_gateways: Vec::new(),
            entities: vec![StoredEntityRecord {
                type_id: 148,
                uuid: [0xAB; 16],
                position: [1.5, 65.0, 2.5],
                velocity: [0.0, 0.0, 0.0],
                rotation: [45.0, 0.0],
                health: 20.0,
                payload: vec![1, 2, 3, 4],
                instance: None,
                kind: None,
            }],
            scheduled_ticks: Vec::new(),
            fluid_ticks: Vec::new(),
            redstone: StoredRedstoneStateV3::default(),
            ground: StoredRegionGround {
                revision: 1,
                tick: 500,
                next_id: 1,
                entries: Vec::new(),
            },
        });
        v3.players[0].xp_level = 12;
        v3.players[0].xp_progress = 0.5;
        v3.players[0].xp_total = 250;
        v3.players[0].exhaustion = 1.25;
        v3.players[0].respawn = Some((
            "minecraft:overworld".to_owned(),
            BlockPos {
                x: 12,
                y: 70,
                z: -4,
            },
            true,
        ));
        v3.players[0].effects.push(StoredEffectV3 {
            effect_id: 0,
            amplifier: 1,
            duration_ticks: 600,
            ambient: false,
            show_particles: true,
            show_icon: true,
        });
        v3.players[0].ender_chest[0] = Some(StoredStackV3 {
            item: 62,
            count: 32,
            wear: None,
            components_payload: vec![0x01, 0x02],
        });

        let mut encoded_v3 = encode_region_checkpoint_v3(&v3).map_err(|e| format!("{e:?}"))?;
        assert_eq!(&encoded_v3[..5], REGION_CHECKPOINT_V3_MAGIC);
        let decoded_v3 =
            decode_region_checkpoint_v3_or_upgrade(&encoded_v3, remap_block, remap_item)
                .map_err(|e| format!("{e:?}"))?;
        assert_eq!(decoded_v3, v3);

        let last = encoded_v3.len() - 1;
        encoded_v3[last] ^= 0x01;
        assert!(matches!(
            decode_region_checkpoint_v3(&encoded_v3),
            Err(RegionCheckpointError::CrcMismatch { .. })
        ));
        Ok(())
    }

    #[test]
    fn v3_accepts_worn_items_and_valid_runtime_stack_counts() -> Result<(), String> {
        let v1 = sample_checkpoint();
        let mut v3 = RegionCheckpointV3::from_v1(&v1, |b| b.0, |i| i);
        v3.players[0].inventory_max_count = 64;
        v3.players[0].slots[0] = Some(StoredStackV3 {
            item: 777,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 59,
                maximum: 59,
            }),
            components_payload: Vec::new(),
        });
        v3.players[0].slots[1] = Some(StoredStackV3 {
            item: 778,
            count: 2,
            wear: Some(StoredToolWear {
                damage: 120,
                maximum: 1,
            }),
            components_payload: Vec::new(),
        });
        v3.players[0].slots[2] = Some(StoredStackV3 {
            item: 779,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 0,
                maximum: 0,
            }),
            components_payload: Vec::new(),
        });
        v3.players[0].slots[3] = Some(StoredStackV3::plain(17, 99));
        v3.players[0].ender_chest[0] = Some(StoredStackV3 {
            item: 780,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 250,
                maximum: 100,
            }),
            components_payload: Vec::new(),
        });
        let encoded = encode_region_checkpoint_v3(&v3).map_err(|e| format!("{e:?}"))?;
        let decoded = decode_region_checkpoint_v3(&encoded).map_err(|e| format!("{e:?}"))?;
        assert_eq!(decoded, v3);
        Ok(())
    }

    #[test]
    fn v3_disambiguates_be_type_2_legacy_ilc2_furnace_vs_trapped_chest() {
        let ilc2_furnace = StoredBlockEntityRecord {
            pos: BlockPos { x: 1, y: 64, z: 1 },
            be_type: 2,
            nbt_payload: vec![b'I', b'L', b'C', b'2', 1, 0, 0, 0, 0, 0, 0],
        };
        let ilc2_chest = StoredBlockEntityRecord {
            pos: BlockPos { x: 2, y: 64, z: 1 },
            be_type: 1,
            nbt_payload: vec![b'I', b'L', b'C', b'2', 0],
        };
        let trapped_chest = StoredBlockEntityRecord {
            pos: BlockPos { x: 3, y: 64, z: 1 },
            be_type: BLOCK_ENTITY_TYPE_TRAPPED_CHEST,
            nbt_payload: vec![0x0a, 0x00],
        };
        assert_eq!(
            disambiguate_block_entity_v3(&ilc2_furnace),
            BlockEntityDisambiguationV3::Furnace
        );
        assert_eq!(
            disambiguate_block_entity_v3(&ilc2_chest),
            BlockEntityDisambiguationV3::Chest
        );
        assert_eq!(
            disambiguate_block_entity_v3(&trapped_chest),
            BlockEntityDisambiguationV3::TrappedChest
        );
    }

    #[test]
    fn v3_decodes_legacy_v3_without_il3x_extension() -> Result<(), String> {
        let mut v3 = RegionCheckpointV3::from_v1(&sample_checkpoint(), |b| b.0, |i| i);
        v3.weather.raining = true;
        v3.weather.thundering = false;
        let full_encoded = encode_region_checkpoint_v3(&v3).map_err(|e| format!("{e:?}"))?;
        let (_, full_payload) =
            verify_and_extract_payload(&full_encoded, REGION_CHECKPOINT_V3_MAGIC)
                .map_err(|e| format!("{e:?}"))?;
        let ext_offset = full_payload
            .windows(4)
            .position(|w| w == REGION_CHECKPOINT_V3_EXT_MAGIC)
            .ok_or("missing IL3X marker")?;
        let legacy_framed = frame_checkpoint(
            REGION_CHECKPOINT_V3_MAGIC,
            v3.generation,
            &full_payload[..ext_offset],
        )
        .map_err(|e| format!("{e:?}"))?;
        let decoded = decode_region_checkpoint_v3(&legacy_framed).map_err(|e| format!("{e:?}"))?;
        assert!(decoded.weather.raining);
        assert!(!decoded.weather.thundering);
        assert_eq!(decoded.weather.rain_level, 1.0);
        assert_eq!(decoded.weather.thunder_level, 0.0);
        assert!(!decoded.dragon_fight.arena_initialized);
        assert!(decoded.dimensions[0].furnaces.is_empty());
        assert!(decoded.dimensions[0].chest_slots.is_empty());
        Ok(())
    }

    #[test]
    fn v3_roundtrips_extended_containers_dragon_ticks_and_all_entity_kinds() -> Result<(), String> {
        let mut v3 = RegionCheckpointV3::from_v1(&sample_checkpoint(), |b| b.0, |i| i);
        v3.generation = 12;
        v3.weather = StoredWeatherV3 {
            clear_weather_time: 100,
            rain_time: 200,
            thunder_time: 300,
            raining: true,
            thundering: false,
            rain_level: 0.42,
            thunder_level: 0.15,
        };
        v3.dragon_fight = StoredDragonFightV3 {
            dragon_killed: false,
            previously_killed: true,
            exit_portal: BlockPos { x: 0, y: 63, z: 0 },
            gateways: vec![0, 4],
            remaining_gateways: vec![1, 2, 3, 5],
            arena_initialized: true,
            crystals_alive: 8,
            dragon: Some(StoredDragonStateV3 {
                entity_id: 77,
                dragon_uuid: Some([0xDD; 16]),
                phase: 4,
                phase_ticks: 90,
                sitting_damage_received: 12.5,
                flame_cycles: 2,
                death_ticks: 0,
                xp_dropped: 0,
                nearest_crystal_id: Some(78),
                target_player_id: Some(1),
                target_pos: [10.5, 72.0, -4.5],
                patrol_node_index: 6,
                fireball_cooldown: 15,
                flap_time: 0.75,
                rng_state: 999_999,
            }),
            respawn: Some(StoredDragonRespawnV3 {
                stage: 2,
                stage_ticks: 40,
                pillar_index: 5,
                crystal_ids: [10, 11, 12, 13],
            }),
            boss_uuid: [0xEE; 16],
            boss_progress: 0.68,
            boss_visible: true,
            ticks_since_crystal_scan: 18,
            ticks_since_dragon_seen: 4,
        };

        let dim = &mut v3.dimensions[0];
        dim.furnaces.push(StoredFurnaceV3 {
            pos: BlockPos { x: 5, y: 64, z: 5 },
            input: Some(StoredStackV3::plain(10, 16)),
            fuel: Some(StoredStackV3::plain(20, 8)),
            output: Some(StoredStackV3::plain(30, 4)),
            burn_time: 120,
            burn_duration: 1600,
            cook_progress: 55,
            cook_total: 100,
            blast_or_smoker: 1,
        });
        dim.brewing_stands.push(StoredBrewingStandV3 {
            pos: BlockPos { x: 6, y: 64, z: 5 },
            bottles: [
                Some(StoredBrewingBottleV3 {
                    item: 500,
                    potion: 5,
                }),
                None,
                Some(StoredBrewingBottleV3 {
                    item: 501,
                    potion: 9,
                }),
            ],
            reagent: Some(600),
            fuel_points: 17,
            brew_time: 240,
            last_reagent: Some(600),
        });
        let mut chest_arr: [Option<StoredStackV3>; REGION_CHEST_SLOTS] =
            core::array::from_fn(|_| None);
        chest_arr[0] = Some(StoredStackV3::plain(700, 64));
        chest_arr[26] = Some(StoredStackV3 {
            item: 701,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 50,
                maximum: 50,
            }),
            components_payload: vec![1, 2, 3],
        });
        dim.chest_slots.push(StoredChestV3 {
            pos: BlockPos { x: 7, y: 64, z: 5 },
            be_type: BLOCK_ENTITY_TYPE_TRAPPED_CHEST,
            slots: chest_arr,
        });
        dim.end_gateways.push(StoredEndGatewayV3 {
            pos: BlockPos { x: 96, y: 75, z: 0 },
            exit_portal: Some(BlockPos {
                x: 1024,
                y: 75,
                z: 0,
            }),
            exact_teleport: true,
            age: 5000,
            teleport_cooldown: 25,
        });
        dim.scheduled_ticks.push(StoredScheduledTickV3 {
            trigger_tick: 420,
            priority: -1,
            sequence: 88,
            pos: BlockPos { x: 1, y: 64, z: 2 },
            kind: StoredTickKindV3::Fluid(1),
        });
        dim.fluid_ticks.push(StoredFluidTickV3 {
            trigger_tick: 425,
            pos: BlockPos { x: 2, y: 64, z: 2 },
            fluid_id: 2,
            priority: 0,
        });
        dim.redstone = StoredRedstoneStateV3 {
            current_tick: 410,
            pending_ticks: vec![StoredRedstoneTickV3 {
                target_tick: 412,
                priority: -2,
                seq: 7,
                pos: BlockPos { x: 3, y: 64, z: 2 },
                block_id: 99,
            }],
            pending_block_events: vec![StoredRedstoneBlockEventV3 {
                pos: BlockPos { x: 3, y: 65, z: 2 },
                block_id: 100,
                event_id: 1,
                param: 2,
            }],
            torch_toggles: vec![StoredTorchToggleV3 {
                pos: BlockPos { x: 4, y: 64, z: 2 },
                when: 400,
            }],
            comparator_outputs: vec![(BlockPos { x: 4, y: 64, z: 3 }, 11)],
            hopper_cooldowns: vec![(BlockPos { x: 5, y: 64, z: 3 }, 6)],
            moving_pistons: vec![StoredMovingPistonV3 {
                pos: BlockPos { x: 6, y: 64, z: 3 },
                moved_state: 42,
                direction: 3,
                extending: true,
                is_source_piston: false,
                progress: 0.5,
            }],
        };

        let sample_kinds = vec![
            StoredEntityKindV3::Player {
                crouching: true,
                sprinting: false,
                fall_flying: true,
                held_item: Some(12),
                wearing_gold_armor: true,
            },
            StoredEntityKindV3::Mob(Box::new(StoredMobBrainV3 {
                is_baby: true,
                age_ticks: -12000,
                target_entity_id: Some(9),
                anger_ticks: 400,
                anger_target_uuid: Some([0x11; 16]),
                attack_cooldown: 5,
                ranged_cooldown: 20,
                panic_ticks: 60,
                wander_timer: 15,
                wander_dir: [0.6, -0.8],
                home_pos: Some(BlockPos { x: 0, y: 64, z: 0 }),
                tamed_owner: Some([0x22; 16]),
                sitting: true,
                collar_color: 4,
                wool_color: 11,
                sheared: true,
                grass_eat_timer: 12,
                egg_lay_timer: 3000,
                creeper_swell: 10,
                creeper_max_swell: 30,
                creeper_powered: true,
                creeper_ignited: true,
                slime_size: 2,
                jump_delay: 7,
                bee_has_nectar: true,
                bee_stung: false,
                bee_hive_pos: Some(BlockPos { x: 2, y: 70, z: 2 }),
                puff_state: 2,
                guardian_beam_ticks: 14,
                piglin_barter_ticks: 80,
                piglin_admiring_item: Some(50),
                hoglin_conversion_ticks: 150,
                warden_anger: 95,
                creaking_active: false,
                shulker_peek: 30,
                shulker_attach_face: 1,
                player_created: true,
                persistent: true,
                villager: Some(Box::new(StoredVillagerV3 {
                    profession: 9,
                    biome_type: 4,
                    level: 3,
                    xp: 175,
                    offers: vec![StoredVillagerOfferV3 {
                        trade_index: 2,
                        base_cost_a_item: 800,
                        base_cost_a_count: 14,
                        cost_b_item: Some(801),
                        cost_b_count: 1,
                        result_item: 802,
                        result_count: 1,
                        uses: 3,
                        max_uses: 12,
                        xp: 10,
                        special_price_diff: -2,
                        price_multiplier: 0.2,
                        demand: 4,
                        enchantment_id: Some(16),
                        enchantment_level: 3,
                        potion_id: Some("healing".to_owned()),
                        exploration_decoration: Some("monument".to_owned()),
                    }],
                    workstation_pos: Some(BlockPos { x: 8, y: 64, z: 8 }),
                    bed_pos: Some(BlockPos { x: 9, y: 64, z: 8 }),
                    restocks_today: 1,
                    last_restock_day: 24000,
                    last_gossip_tick: 1234,
                    last_golem_detect_tick: 2345,
                    unhappy_counter: 2,
                    gossips: vec![StoredVillagerGossipV3 {
                        target_uuid: [0x33; 16],
                        kind: 3,
                        value: 20,
                    }],
                    is_sleeping: true,
                    is_wandering_trader: false,
                    despawn_delay: 0,
                })),
            })),
            StoredEntityKindV3::Mount(Box::new(StoredMountV3 {
                tamed: true,
                owner_uuid: Some([0x44; 16]),
                saddled: true,
                has_chest: true,
                temper: 50,
                max_temper: 100,
                variant: 258,
                jump_strength: 0.85,
                speed_bonus: 0.25,
                jump_charge: 4,
                is_rearing: false,
                dash_cooldown: 12,
                is_sitting: false,
                armor_item: Some(900),
                chest_slots: core::array::from_fn(|i| {
                    (i == 0).then_some(StoredItemSlotV3 { item: 55, count: 8 })
                }),
                wander_timer: 22,
                wander_dir: [1.0, 0.0],
            })),
            StoredEntityKindV3::Boat(StoredBoatV3 {
                wood: 2,
                has_chest: true,
                paddle_left: true,
                paddle_right: false,
                delta_rotation: 0.25,
                bubble_time: 10,
                hurt_time: 2,
                hurt_dir: -1,
                damage: 3.5,
                chest_slots: Some(Box::new(core::array::from_fn(|i| {
                    (i == 2).then_some(StoredItemSlotV3 { item: 66, count: 4 })
                }))),
            }),
            StoredEntityKindV3::Minecart(StoredMinecartV3 {
                kind: 1,
                custom_block: Some(45),
                custom_offset: 6,
                tnt_fuse: -1,
                fuel_ticks: 100,
                chest_slots: None,
            }),
            StoredEntityKindV3::Projectile(StoredProjectileV3 {
                kind: 2,
                owner_id: Some(1),
                target_id: Some(2),
                base_damage: 6.5,
                pierce_level: 2,
                loyalty: 3,
                in_ground: false,
                pickup_allowed: true,
                crit: true,
                potion_effect_id: Some(19),
                effect_duration_ticks: 200,
                effect_amplifier: 1,
                explosion_power: 1.5,
                shake_ticks: 3,
            }),
            StoredEntityKindV3::Item {
                item: 123,
                count: 16,
                pickup_delay: 10,
            },
            StoredEntityKindV3::XpOrb { value: 42 },
            StoredEntityKindV3::FallingBlock {
                block_state: 88,
                start_pos: BlockPos { x: 0, y: 70, z: 0 },
                hurt_entities: true,
                fall_damage_per_distance: 2.0,
                max_fall_damage: 40,
            },
            StoredEntityKindV3::PrimedTnt {
                fuse: 75,
                owner_id: Some(1),
                block_state: 111,
            },
            StoredEntityKindV3::EndCrystal {
                beam_target: Some(BlockPos { x: 0, y: 128, z: 0 }),
                show_bottom: true,
            },
            StoredEntityKindV3::ArmorStand {
                small: true,
                show_arms: true,
                no_base_plate: true,
                marker: false,
                poses: [[1.0, 2.0, 3.0]; 6],
            },
            StoredEntityKindV3::ItemFrame {
                facing: 3,
                item: Some(404),
                count: 1,
                rotation: 5,
                glowing: true,
            },
            StoredEntityKindV3::AreaEffectCloud {
                radius: 3.0,
                duration: 600,
                wait_time: 10,
                effect_id: 20,
                amplifier: 1,
            },
            StoredEntityKindV3::LightningBolt {
                life_ticks: 2,
                flashes: 3,
                visual_only: true,
            },
            StoredEntityKindV3::FishingBobber {
                owner_id: 1,
                hooked_entity: Some(8),
                biting: true,
            },
            StoredEntityKindV3::GenericMisc,
        ];
        for (idx, kind) in sample_kinds.into_iter().enumerate() {
            let eid = 100 + idx as i32;
            dim.entities.push(StoredEntityRecord {
                type_id: 30,
                uuid: [u8::try_from(idx + 1).unwrap_or(1); 16],
                position: [f64::from(idx as i32), 64.0, 0.0],
                velocity: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0],
                health: 20.0,
                payload: Vec::new(),
                instance: Some(StoredEntityInstanceV3 {
                    entity_id: eid,
                    head_yaw: 15.0,
                    max_health: 20.0,
                    on_ground: true,
                    horizontal_collision: false,
                    vertical_collision: true,
                    in_water: false,
                    in_lava: false,
                    air_ticks: 300,
                    fire_ticks: -1,
                    frozen_ticks: 0,
                    invulnerable_ticks: 10,
                    fall_distance: 1.5,
                    age_ticks: 250,
                    no_gravity: false,
                    silent: true,
                    riding_entity_id: (idx > 0).then_some(100),
                    passenger_ids: if idx == 0 { vec![101, 102] } else { Vec::new() },
                    pose: 5,
                    custom_name: (idx % 2 == 0).then(|| format!("Entity#{idx}")),
                }),
                kind: Some(kind),
            });
        }

        for entity in &dim.entities {
            use crate::anvil::{
                actors::{entity_nbt, parse_entity},
                nbt,
            };
            let root = entity_nbt(entity).map_err(|e| format!("{e:?}"))?;
            let disk = nbt::encode(&root, RootMode::NamedFile).map_err(|e| format!("{e:?}"))?;
            let decoded = nbt::decode(&disk, RootMode::NamedFile).map_err(|e| format!("{e:?}"))?;
            assert_eq!(
                parse_entity(&decoded).map_err(|e| format!("{e:?}"))?,
                *entity
            );
        }

        let encoded = encode_region_checkpoint_v3(&v3).map_err(|e| format!("{e:?}"))?;
        let decoded = decode_region_checkpoint_v3(&encoded).map_err(|e| format!("{e:?}"))?;
        assert_eq!(decoded, v3);
        Ok(())
    }

    #[test]
    fn v2_furnace_upgrade_writes_mc263_nbt_and_reads_legacy_short_keys() -> Result<(), String> {
        let furnace = StoredContainerRecord {
            position: BlockPos { x: 4, y: 64, z: -2 },
            kind: StoredContainerKind::Furnace,
            burn_time: 1600,
            cook_time: 75,
            slots: vec![
                Some(StoredStack {
                    item: 15,
                    count: 3,
                    wear: None,
                }),
                None,
                None,
            ],
        };
        let upgraded = upgrade_v2_container_to_block_entity(&furnace, |id| id);
        assert_eq!(upgraded.be_type, BLOCK_ENTITY_TYPE_FURNACE);
        assert_eq!(upgraded.pos, furnace.position);

        let limits = NbtLimits {
            maximum_bytes: MAX_REGION_V3_BLOB_BYTES,
            maximum_depth: 16,
            maximum_tags: 4096,
            maximum_collection_length: 1024,
            maximum_string_bytes: 512,
        };
        let root = view_exact(&upgraded.nbt_payload, RootMode::UnnamedNetwork, limits)
            .map_err(|e| format!("{e:?}"))?;
        let ValueView::Compound(compound) = root.value else {
            return Err("expected root TAG_Compound".to_owned());
        };
        let mut keys = Vec::new();
        for entry in compound.entries() {
            let entry = entry.map_err(|e| format!("{e:?}"))?;
            let name = core::str::from_utf8(entry.name).map_err(|e| format!("{e:?}"))?;
            keys.push(name.to_owned());
            match name {
                "lit_time_remaining" => assert_eq!(entry.value, ValueView::Int(1600)),
                "lit_total_time" => assert_eq!(entry.value, ValueView::Int(1600)),
                "cooking_time_spent" => assert_eq!(entry.value, ValueView::Int(75)),
                "cooking_total_time" => assert_eq!(entry.value, ValueView::Int(200)),
                "speed_multiplier" => {
                    assert_eq!(entry.value, ValueView::FloatBits(1.0_f32.to_bits()))
                }
                "RecipesUsed" => assert!(matches!(entry.value, ValueView::Compound(_))),
                "BurnTime" | "CookTime" | "CookTimeTotal" => {
                    return Err(format!("unexpected legacy furnace key: {name}"));
                }
                _ => {}
            }
        }
        for required in [
            "lit_time_remaining",
            "lit_total_time",
            "cooking_time_spent",
            "cooking_total_time",
            "speed_multiplier",
            "RecipesUsed",
            "Items",
        ] {
            assert!(
                keys.iter().any(|k| k == required),
                "missing MC 26.3 key {required}"
            );
        }

        let parsed = parse_furnace_block_entity_nbt(&upgraded.nbt_payload)
            .ok_or("failed to parse MC 26.3 furnace NBT")?;
        assert_eq!(
            parsed,
            ParsedFurnaceNbtV3 {
                lit_time_remaining: 1600,
                lit_total_time: 1600,
                cooking_time_spent: 75,
                cooking_total_time: 200,
                speed_multiplier: 1.0,
                has_recipes_used: true,
            }
        );

        // Verify backward-compatible parsing & V3 checkpoint round-trip when legacy 1.20 Short keys appear.
        let mut legacy_nbt = Vec::new();
        legacy_nbt.push(0x0a);
        push_nbt_string(&mut legacy_nbt, "id", "minecraft:furnace");
        push_nbt_int(&mut legacy_nbt, "x", 9);
        push_nbt_int(&mut legacy_nbt, "y", 64);
        push_nbt_int(&mut legacy_nbt, "z", 9);
        push_nbt_short(&mut legacy_nbt, "BurnTime", 320);
        push_nbt_short(&mut legacy_nbt, "CookTime", 45);
        push_nbt_short(&mut legacy_nbt, "CookTimeTotal", 200);
        legacy_nbt.push(0);

        let mut v3 = RegionCheckpointV3::from_v1(&sample_checkpoint(), |b| b.0, |i| i);
        v3.dimensions[0]
            .block_entities
            .push(StoredBlockEntityRecord {
                pos: BlockPos { x: 9, y: 64, z: 9 },
                be_type: BLOCK_ENTITY_TYPE_FURNACE,
                nbt_payload: legacy_nbt,
            });
        let encoded = encode_region_checkpoint_v3(&v3).map_err(|e| format!("{e:?}"))?;
        let decoded = decode_region_checkpoint_v3(&encoded).map_err(|e| format!("{e:?}"))?;
        assert_eq!(decoded, v3);

        let parsed_legacy =
            parse_furnace_block_entity_nbt(&decoded.dimensions[0].block_entities[0].nbt_payload)
                .ok_or("failed to parse legacy Short furnace NBT")?;
        assert_eq!(
            parsed_legacy,
            ParsedFurnaceNbtV3 {
                lit_time_remaining: 320,
                lit_total_time: 320,
                cooking_time_spent: 45,
                cooking_total_time: 200,
                speed_multiplier: 1.0,
                has_recipes_used: false,
            }
        );
        Ok(())
    }

    #[test]
    fn v3_il3x_roundtrips_nonempty_ticks_redstone_and_ground() -> Result<(), String> {
        let mut v3 = RegionCheckpointV3::from_v1(&sample_checkpoint(), |b| b.0, |i| i);
        let dim = &mut v3.dimensions[0];

        dim.ground = StoredRegionGround {
            revision: 42,
            tick: 1234,
            next_id: 99,
            entries: vec![
                StoredRegionGroundItem {
                    id: 10,
                    position: BlockPos { x: 1, y: 65, z: 2 },
                    stack: StoredStack {
                        item: 42,
                        count: 16,
                        wear: None,
                    },
                    available_at: 1244,
                },
                StoredRegionGroundItem {
                    id: 11,
                    position: BlockPos { x: -3, y: 64, z: 5 },
                    stack: StoredStack {
                        item: 276,
                        count: 1,
                        wear: Some(StoredToolWear {
                            damage: 12,
                            maximum: 1561,
                        }),
                    },
                    available_at: 1250,
                },
            ],
        };

        dim.scheduled_ticks = vec![
            StoredScheduledTickV3 {
                trigger_tick: 1240,
                priority: -3,
                sequence: 1,
                pos: BlockPos { x: 0, y: 64, z: 0 },
                kind: StoredTickKindV3::Block,
            },
            StoredScheduledTickV3 {
                trigger_tick: 1241,
                priority: -2,
                sequence: 2,
                pos: BlockPos { x: 1, y: 64, z: 0 },
                kind: StoredTickKindV3::Fluid(1),
            },
            StoredScheduledTickV3 {
                trigger_tick: 1242,
                priority: 0,
                sequence: 3,
                pos: BlockPos { x: 2, y: 64, z: 0 },
                kind: StoredTickKindV3::FallingBlock,
            },
            StoredScheduledTickV3 {
                trigger_tick: 1243,
                priority: 1,
                sequence: 4,
                pos: BlockPos { x: 3, y: 64, z: 0 },
                kind: StoredTickKindV3::Redstone,
            },
            StoredScheduledTickV3 {
                trigger_tick: 1244,
                priority: 2,
                sequence: 5,
                pos: BlockPos { x: 4, y: 64, z: 0 },
                kind: StoredTickKindV3::Fire,
            },
        ];

        dim.fluid_ticks = vec![
            StoredFluidTickV3 {
                trigger_tick: 1245,
                pos: BlockPos { x: 5, y: 64, z: 1 },
                fluid_id: 1,
                priority: -1,
            },
            StoredFluidTickV3 {
                trigger_tick: 1250,
                pos: BlockPos { x: 6, y: 64, z: 1 },
                fluid_id: 2,
                priority: 3,
            },
        ];

        dim.redstone = StoredRedstoneStateV3 {
            current_tick: 1234,
            pending_ticks: vec![
                StoredRedstoneTickV3 {
                    target_tick: 1236,
                    priority: -1,
                    seq: 10,
                    pos: BlockPos { x: 7, y: 64, z: 2 },
                    block_id: 55,
                },
                StoredRedstoneTickV3 {
                    target_tick: 1238,
                    priority: 2,
                    seq: 11,
                    pos: BlockPos { x: 8, y: 64, z: 2 },
                    block_id: 93,
                },
            ],
            pending_block_events: vec![StoredRedstoneBlockEventV3 {
                pos: BlockPos { x: 9, y: 64, z: 2 },
                block_id: 33,
                event_id: 1,
                param: 4,
            }],
            torch_toggles: vec![StoredTorchToggleV3 {
                pos: BlockPos { x: 10, y: 64, z: 2 },
                when: 1230,
            }],
            comparator_outputs: vec![(BlockPos { x: 11, y: 64, z: 2 }, 15)],
            hopper_cooldowns: vec![(BlockPos { x: 12, y: 64, z: 2 }, 8)],
            moving_pistons: vec![StoredMovingPistonV3 {
                pos: BlockPos { x: 13, y: 64, z: 2 },
                moved_state: 42,
                direction: 5,
                extending: false,
                is_source_piston: true,
                progress: 0.75,
            }],
        };

        let encoded = encode_region_checkpoint_v3(&v3).map_err(|e| format!("{e:?}"))?;
        let decoded = decode_region_checkpoint_v3(&encoded).map_err(|e| format!("{e:?}"))?;
        assert_eq!(decoded, v3);
        Ok(())
    }

    #[test]
    fn redstone_backlog_survives_checkpoint_and_remains_bounded() -> Result<(), String> {
        let mut cp = RegionCheckpointV3::from_v1(&sample_checkpoint(), |b| b.0, |i| i);
        cp.dimensions[0].redstone.pending_ticks = (0..MAX_PENDING_REDSTONE_TICKS)
            .map(|n| StoredRedstoneTickV3 {
                target_tick: 1,
                priority: 0,
                seq: n as u64,
                pos: BlockPos {
                    x: n as i32,
                    y: 64,
                    z: 0,
                },
                block_id: 1,
            })
            .collect();
        let encoded = encode_region_checkpoint_v3(&cp).map_err(|e| format!("{e:?}"))?;
        let decoded = decode_region_checkpoint_v3(&encoded).map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            decoded.dimensions[0].redstone.pending_ticks,
            cp.dimensions[0].redstone.pending_ticks
        );
        let ticks = &mut cp.dimensions[0].redstone.pending_ticks;
        ticks.push(ticks[0]);
        assert_eq!(
            encode_region_checkpoint_v3(&cp),
            Err(RegionCheckpointError::TickLimit)
        );
        Ok(())
    }

    #[test]
    fn gameplay_section_accepts_old_records_and_rejects_invalid_state()
    -> Result<(), RegionCheckpointError> {
        let mut cp = RegionCheckpointV3::from_v1(&sample_checkpoint(), |b| b.0, |i| i);
        let old = encode_region_checkpoint_v3(&cp)?;
        let decoded = decode_region_checkpoint_v3(&old)?;
        assert!(decoded.settings.is_none());
        assert!(decoded.players[0].gameplay.is_none());
        assert_eq!(encode_region_checkpoint_v3(&decoded)?, old);
        let mut rules = ironleaf_sim::game_rules::GameRuleMap::new();
        rules
            .set("keepInventory", "true")
            .map_err(|_| RegionCheckpointError::InvalidTag)?;
        rules
            .set("random_tick_speed", "43")
            .map_err(|_| RegionCheckpointError::InvalidTag)?;
        cp.settings = Some(StoredWorldSettings {
            difficulty: 3,
            difficulty_locked: true,
            rules,
        });
        cp.players[0].effects.push(StoredEffectV3 {
            effect_id: ironleaf_sim::combat_effects::EffectId::ABSORPTION.0,
            amplifier: 0,
            duration_ticks: 50,
            ambient: false,
            show_particles: true,
            show_icon: true,
        });
        cp.players[0].gameplay = Some(StoredPlayerGameplay {
            mode: 3,
            absorption: 0.,
        });
        cp.surveys.push(StoredSurvey {
            dim: ironleaf_model::DimensionId::Overworld,
            origin: ChunkPos { x: 4, z: 4 },
            colors: vec![42; SURVEY_PIXELS],
        });
        let bytes = encode_region_checkpoint_v3(&cp)?;
        let restored = decode_region_checkpoint_v3(&bytes)?;
        assert_eq!(restored.settings, cp.settings);
        assert_eq!(restored.surveys, cp.surveys);
        assert_eq!(restored.players, cp.players);
        assert_eq!(encode_region_checkpoint_v3(&restored)?, bytes);
        let (_, payload) = verify_and_extract_payload(&bytes, REGION_CHECKPOINT_V3_MAGIC)?;
        let start = payload
            .windows(4)
            .rposition(|b| b == gameplay::MAGIC)
            .ok_or(RegionCheckpointError::InvalidTag)?;
        let rev = ironleaf_world::vanilla_generator::DECORATION_VERSION;
        let last = payload.len() - rev.len();
        assert_eq!(&payload[last..], rev);
        let old = frame_checkpoint(REGION_CHECKPOINT_V3_MAGIC, cp.generation, &payload[..last])?;
        assert_eq!(decode_region_checkpoint_v3(&old)?, restored);
        // Recompute the checksum to cover the actual decoder.
        for (at, invalid) in [
            (start + 4, 2),
            (start + 5, 4),
            (start + 6, 3),
            (start + 7, 255),
            (start + 11, b'?'),
            (last - 7, 22),
            (last - 6, 2),
            (last - 5, 4),
            (last - 4, 127),
            (last + 3, b'2'),
        ] {
            let mut bad = payload.to_vec();
            bad[at] = invalid;
            let framed = frame_checkpoint(REGION_CHECKPOINT_V3_MAGIC, cp.generation, &bad)?;
            assert!(decode_region_checkpoint_v3(&framed).is_err(), "offset {at}");
        }
        for bad in [f32::NAN, f32::INFINITY, -1., 4.5] {
            cp.players[0].gameplay = Some(StoredPlayerGameplay {
                mode: 0,
                absorption: bad,
            });
            assert!(encode_region_checkpoint_v3(&cp).is_err());
        }
        Ok(())
    }

    #[test]
    fn survey_extension_is_optional_fixed_size_and_bounded() -> Result<(), RegionCheckpointError> {
        let mut cp = RegionCheckpointV3::from_v1(&sample_checkpoint(), |b| b.0, |i| i);
        let old = encode_region_checkpoint_v3(&cp)?;
        assert!(decode_region_checkpoint_v3(&old)?.surveys.is_empty());
        let sample = StoredSurvey {
            dim: ironleaf_model::DimensionId::Nether,
            origin: ChunkPos { x: -12, z: 4 },
            colors: vec![17; SURVEY_PIXELS],
        };
        cp.surveys = vec![sample.clone(); MAX_SURVEYS];
        let bytes = encode_region_checkpoint_v3(&cp)?;
        assert_eq!(bytes.len(), old.len() + 8 + SURVEY_BYTES * MAX_SURVEYS);
        assert_eq!(decode_region_checkpoint_v3(&bytes)?.surveys, cp.surveys);
        cp.surveys.push(sample);
        assert!(encode_region_checkpoint_v3(&cp).is_err());
        cp.surveys.truncate(1);
        cp.surveys[0].origin.x = i32::MAX;
        assert!(encode_region_checkpoint_v3(&cp).is_err());
        cp.surveys[0].origin.x = 4;
        cp.surveys[0].colors.pop();
        assert!(encode_region_checkpoint_v3(&cp).is_err());
        let (_, payload) = verify_and_extract_payload(&bytes, REGION_CHECKPOINT_V3_MAGIC)?;
        for (index, byte) in [(4, 255), (8, 99)] {
            let mut invalid = payload.to_vec();
            let start = invalid.len() - 8 - SURVEY_BYTES * MAX_SURVEYS;
            invalid[start + index] = byte;
            let framed = frame_checkpoint(REGION_CHECKPOINT_V3_MAGIC, cp.generation, &invalid)?;
            assert!(decode_region_checkpoint_v3(&framed).is_err());
        }
        Ok(())
    }

    #[test]
    fn timer_trailer_preserves_ties_and_rejects_invalid_callbacks() -> Result<(), String> {
        let mut cp = RegionCheckpointV3::from_v1(&sample_checkpoint(), |b| b.0, |i| i);
        cp.timers = vec![(9, "test:z".to_owned()), (9, "#test:a".to_owned())];
        let mut snapshot = Box::new(TickSnapshot {
            warnings: [([4; 16], (50, 3))].into_iter().collect(),
            streams: [[1, 2]; 4],
            sculk: Default::default(),
        });
        let pos = BlockPos { x: 5, y: 70, z: 2 };
        snapshot.sculk[1]
            .events
            .push(ironleaf_sim::redstone::sculk::Vibration {
                source: pos,
                frequency: 7,
                player: true,
                owner: Some([7; 16]),
                step: false,
            });
        snapshot.sculk[1].active.insert(pos, [8; 16]);
        snapshot.sculk[2].pending.insert(
            pos,
            ironleaf_sim::redstone::sculk::Wave {
                sent: 10,
                distance: 3.5,
                frequency: 8,
                player: true,
                owner: Some([9; 16]),
            },
        );
        snapshot.sculk[0]
            .charges
            .push_back(ironleaf_sim::redstone::sculk::Charge {
                catalyst: pos,
                cursor: pos,
                remaining: 3,
                first: true,
            });
        cp.tick_snapshot = Some(snapshot);
        let encoded = encode_region_checkpoint_v3(&cp).map_err(|e| format!("{e:?}"))?;
        let decoded = decode_region_checkpoint_v3(&encoded).map_err(|e| format!("{e:?}"))?;
        assert_eq!(decoded.timers, cp.timers);
        assert_eq!(decoded.tick_snapshot, cp.tick_snapshot);
        cp.timers.push((9, "test:z".to_owned()));
        assert!(encode_region_checkpoint_v3(&cp).is_err());
        cp.timers = vec![(1, "x".repeat(257))];
        assert!(encode_region_checkpoint_v3(&cp).is_err());
        Ok(())
    }
}
