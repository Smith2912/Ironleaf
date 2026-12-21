//! Clean-room MC 26.3 entity registry (161 types), `EntityData` (`0x65` metadata),
//! shard entity management, and AABB block/fluid physics.

mod flight;
mod metadata;
pub mod registry;
pub(crate) mod vehicles;
pub mod villager_trades;

pub use registry::{
    ENTITIES, ENTITY_TYPE_COUNT, EntityCategory, EntityTypeId, EntityTypeMeta, MAX_ENTITY_TYPE_ID,
    SpawnRestrictionLocation, entity_from_name, entity_meta,
};

use crate::combat_effects::{ActiveEffect, DamageKind, EffectId, EffectSet, JavaLcg};
use crate::fluids::{FluidFamily, FluidState};
use crate::mob_behaviors::can_see_sky;
use ironleaf_model::{
    BlockPos, DimensionId, EntityWorldAccess, VanillaBlockState, VanillaItemId, WorldAccess,
    blocks::{
        self, block_from_name, blocks_motion, collision_shapes, fluid_at, get_property, shape_box,
        slipperiness, state_to_block, with_property,
    },
    items,
};
use std::collections::HashMap;
use villager_trades::{VillagerBiomeType, VillagerProfession};

pub const MAX_NON_PLAYER_ENTITIES_PER_SHARD: usize = 512;
/// Non-simulated, FIFO overflow for earned loot. Never evict a living
/// entity to make room. The host serializes these as ordinary ILRG records.
pub const MAX_PENDING_LOOT_PER_SHARD: usize = 512;
pub const MAX_FALLING_BLOCKS_PER_SHARD: usize = 256;
pub const MAX_PATHFIND_NODES_PER_MOB_PER_TICK: usize = 200;

pub const BASE_GRAVITY: f64 = 0.08;
pub const PROJECTILE_GRAVITY: f64 = 0.03;
pub const ARROW_GRAVITY: f64 = 0.05;
pub const POTION_GRAVITY: f64 = 0.05;
pub const VEHICLE_GRAVITY: f64 = 0.04;
pub const FALLING_BLOCK_GRAVITY: f64 = 0.04;
pub const TERMINAL_FALL_SPEED: f64 = -3.92;
pub const DEFAULT_AIR_SUPPLY: i32 = 300;
pub const DEFAULT_IFRAME_TICKS: u16 = 10;
pub const DEFAULT_MAX_ENTITY_CRAMMING: usize = 24;
pub const CRAMMING_DAMAGE: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BoatStatus {
    InWater,
    UnderWater,
    UnderFlowingWater,
    OnLand,
    #[default]
    InAir,
}

// ---------------------------------------------------------------------------
// SynchedEntityData / `0x65` SetEntityData Metadata
// ---------------------------------------------------------------------------

/// MC 26.3 `Pose` enum indices matching `assets/entity_pose.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum EntityPose {
    #[default]
    Standing = 0,
    FallFlying = 1,
    Sleeping = 2,
    Swimming = 3,
    SpinAttack = 4,
    Crouching = 5,
    LongJumping = 6,
    Dying = 7,
    Croaking = 8,
    UsingTongue = 9,
    Sitting = 10,
    Roaring = 11,
    Sniffing = 12,
    Emerging = 13,
    Digging = 14,
    Sliding = 15,
    Shooting = 16,
    Inhaling = 17,
}

impl EntityPose {
    #[inline]
    pub const fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Standing),
            1 => Some(Self::FallFlying),
            2 => Some(Self::Sleeping),
            3 => Some(Self::Swimming),
            4 => Some(Self::SpinAttack),
            5 => Some(Self::Crouching),
            6 => Some(Self::LongJumping),
            7 => Some(Self::Dying),
            8 => Some(Self::Croaking),
            9 => Some(Self::UsingTongue),
            10 => Some(Self::Sitting),
            11 => Some(Self::Roaring),
            12 => Some(Self::Sniffing),
            13 => Some(Self::Emerging),
            14 => Some(Self::Digging),
            15 => Some(Self::Sliding),
            16 => Some(Self::Shooting),
            17 => Some(Self::Inhaling),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EntityParticleData {
    Simple(i32),
    Custom { particle_id: i32, payload: Vec<u8> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalBlockPos {
    pub dimension: String,
    pub pos: BlockPos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaintingVariantValue {
    Reference(i32),
    Direct {
        width: i32,
        height: i32,
        asset_id: String,
        title: Option<String>,
        author: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityProfileProperty {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EntitySkinPatch {
    pub body: Option<String>,
    pub cape: Option<String>,
    pub elytra: Option<String>,
    pub slim_model: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntityProfileContent {
    Resolved {
        id: [u8; 16],
        name: String,
        properties: Vec<EntityProfileProperty>,
    },
    Partial {
        name: Option<String>,
        id: Option<[u8; 16]>,
        properties: Vec<EntityProfileProperty>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityResolvableProfile {
    pub content: EntityProfileContent,
    pub skin_patch: EntitySkinPatch,
}

/// MC 26.3 `EntityDataSerializers` typed values (`assets/meta_data_type.json`).
#[derive(Debug, Clone, PartialEq)]
pub enum EntityDataValue {
    Byte(i8),
    Int(i32),
    Long(i64),
    Float(f32),
    String(String),
    Component(String),
    OptionalComponent(Option<String>),
    ItemStack {
        item: Option<VanillaItemId>,
        count: u8,
    },
    Boolean(bool),
    Rotations([f32; 3]),
    BlockPos(BlockPos),
    OptionalBlockPos(Option<BlockPos>),
    Direction(u8),
    OptionalLivingEntityRef(Option<[u8; 16]>),
    BlockState(VanillaBlockState),
    OptionalBlockState(Option<VanillaBlockState>),
    Particle(EntityParticleData),
    Particles(Vec<EntityParticleData>),
    VillagerData {
        biome_type: u8,
        profession: u8,
        level: u8,
    },
    OptionalUnsignedInt(Option<u32>),
    Pose(EntityPose),
    Variant {
        type_id: i32,
        id: i32,
    },
    OptionalGlobalPos(Option<GlobalBlockPos>),
    PaintingVariant(PaintingVariantValue),
    Vector3([f32; 3]),
    Quaternion([f32; 4]),
    ResolvableProfile(EntityResolvableProfile),
    DyeColor(u8),
}

impl EntityDataValue {
    #[inline]
    pub const fn serializer_type_id(&self) -> i32 {
        match self {
            Self::Byte(_) => 0,
            Self::Int(_) => 1,
            Self::Long(_) => 2,
            Self::Float(_) => 3,
            Self::String(_) => 4,
            Self::Component(_) => 5,
            Self::OptionalComponent(_) => 6,
            Self::ItemStack { .. } => 7,
            Self::Boolean(_) => 8,
            Self::Rotations(_) => 9,
            Self::BlockPos(_) => 10,
            Self::OptionalBlockPos(_) => 11,
            Self::Direction(_) => 12,
            Self::OptionalLivingEntityRef(_) => 13,
            Self::BlockState(_) => 14,
            Self::OptionalBlockState(_) => 15,
            Self::Particle(_) => 16,
            Self::Particles(_) => 17,
            Self::VillagerData { .. } => 18,
            Self::OptionalUnsignedInt(_) => 19,
            Self::Pose(_) => 20,
            Self::Variant { type_id, .. } => *type_id,
            Self::OptionalGlobalPos(_) => 33,
            Self::PaintingVariant(_) => 34,
            Self::Vector3(_) => 39,
            Self::Quaternion(_) => 40,
            Self::ResolvableProfile(_) => 41,
            Self::DyeColor(_) => 43,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EntityDataEntry {
    pub index: u8,
    pub value: EntityDataValue,
    pub dirty: bool,
}

pub mod data_idx {
    pub const SHARED_FLAGS: u8 = 0;
    pub const AIR_SUPPLY: u8 = 1;
    pub const CUSTOM_NAME: u8 = 2;
    pub const CUSTOM_NAME_VISIBLE: u8 = 3;
    pub const SILENT: u8 = 4;
    pub const NO_GRAVITY: u8 = 5;
    pub const POSE: u8 = 6;
    pub const TICKS_FROZEN: u8 = 7;

    pub const LIVING_FLAGS: u8 = 8;
    pub const HEALTH: u8 = 9;
    pub const EFFECT_PARTICLES: u8 = 10;
    pub const EFFECT_AMBIENCE: u8 = 11;
    pub const ARROW_COUNT: u8 = 12;
    pub const STINGER_COUNT: u8 = 13;
    pub const SLEEPING_POS: u8 = 14;
    pub const MOB_FLAGS: u8 = 15;

    // Avatar & Player (`15..=20`)
    pub const PLAYER_MAIN_HAND: u8 = 15;
    pub const PLAYER_MODE_CUSTOMISATION: u8 = 16;
    pub const PLAYER_ABSORPTION: u8 = 17;
    pub const PLAYER_SCORE: u8 = 18;
    pub const PLAYER_SHOULDER_LEFT: u8 = 19;
    pub const PLAYER_SHOULDER_RIGHT: u8 = 20;

    pub const AGEABLE_BABY: u8 = 16;
    pub const AGE_LOCKED: u8 = 17;

    // Boats (`8..=13`)
    pub const BOAT_HURT: u8 = 8;
    pub const BOAT_HURT_DIR: u8 = 9;
    pub const BOAT_DAMAGE: u8 = 10;
    pub const BOAT_PADDLE_LEFT: u8 = 11;
    pub const BOAT_PADDLE_RIGHT: u8 = 12;
    pub const BOAT_BUBBLE_TIME: u8 = 13;

    // Projectiles (`8..=12`)
    pub const ARROW_FLAGS: u8 = 8;
    pub const ARROW_PIERCE_LEVEL: u8 = 9;
    pub const ARROW_IN_GROUND: u8 = 10;
    pub const ARROW_EFFECT_COLOR: u8 = 11;
    pub const TRIDENT_LOYALTY: u8 = 11;
    pub const TRIDENT_FOIL: u8 = 12;

    // Item / XP / FallingBlock / TNT / EndCrystal / ItemFrame
    pub const ITEM_STACK: u8 = 8;
    pub const XP_VALUE: u8 = 8;
    pub const FALLING_BLOCK_START_POS: u8 = 8;
    pub const TNT_FUSE: u8 = 8;
    pub const TNT_BLOCK_STATE: u8 = 9;
    pub const CRYSTAL_BEAM_TARGET: u8 = 8;
    pub const CRYSTAL_SHOW_BOTTOM: u8 = 9;
    pub const ITEM_FRAME_DIRECTION: u8 = 8;
    pub const ITEM_FRAME_ITEM: u8 = 9;
    pub const ITEM_FRAME_ROTATION: u8 = 10;

    // ArmorStand
    pub const ARMOR_STAND_CLIENT_FLAGS: u8 = 15;
    pub const ARMOR_STAND_HEAD_POSE: u8 = 16;
    pub const ARMOR_STAND_BODY_POSE: u8 = 17;
    pub const ARMOR_STAND_LEFT_ARM_POSE: u8 = 18;
    pub const ARMOR_STAND_RIGHT_ARM_POSE: u8 = 19;
    pub const ARMOR_STAND_LEFT_LEG_POSE: u8 = 20;
    pub const ARMOR_STAND_RIGHT_LEG_POSE: u8 = 21;

    // Mob-specific fields
    pub const VILLAGER_UNHAPPY: u8 = 18;
    pub const VILLAGER_DATA: u8 = 19;
    pub const VILLAGER_DATA_FINALIZED: u8 = 20;
    pub const SHEEP_WOOL: u8 = 18;
    pub const CREEPER_SWELL_DIR: u8 = 16;
    pub const CREEPER_POWERED: u8 = 17;
    pub const CREEPER_IGNITED: u8 = 18;
    pub const TAMEABLE_FLAGS: u8 = 18;
    pub const TAMEABLE_OWNER: u8 = 19;
    pub const WOLF_INTERESTED: u8 = 20;
    pub const WOLF_COLLAR_COLOR: u8 = 21;
    pub const WOLF_ANGER_END_TIME: u8 = 22;
    pub const CAT_VARIANT: u8 = 20;
    pub const CAT_LYING: u8 = 21;
    pub const CAT_RELAX_STATE_ONE: u8 = 22;
    pub const CAT_COLLAR_COLOR: u8 = 23;
    pub const CAT_SOUND_VARIANT: u8 = 24;
    pub const WOLF_VARIANT: u8 = 23;
    pub const WOLF_SOUND_VARIANT: u8 = 24;
    pub const HORSE_FLAGS: u8 = 18;
    pub const HORSE_VARIANT: u8 = 19;
    pub const CHESTED_HORSE_HAS_CHEST: u8 = 19;
    pub const LLAMA_STRENGTH: u8 = 20;
    pub const LLAMA_VARIANT: u8 = 21;
    pub const CAMEL_DASH: u8 = 19;
    pub const CAMEL_LAST_POSE_TICK: u8 = 20;
    pub const SLIME_SIZE: u8 = 18;
    pub const PHANTOM_SIZE: u8 = 16;
    pub const WITHER_TARGET_A: u8 = 16;
    pub const WITHER_TARGET_B: u8 = 17;
    pub const WITHER_TARGET_C: u8 = 18;
    pub const WITHER_INVULNERABLE_TIME: u8 = 19;
    pub const BEE_FLAGS: u8 = 18;
    pub const BEE_ANGER_END_TIME: u8 = 19;
    pub const FOX_TYPE: u8 = 18;
    pub const FOX_FLAGS: u8 = 19;
    pub const FOX_TRUSTED_0: u8 = 20;
    pub const FOX_TRUSTED_1: u8 = 21;
    pub const FROG_VARIANT: u8 = 18;
    pub const FROG_TONGUE_TARGET: u8 = 19;
    pub const PIG_BOOST_TIME: u8 = 18;
    pub const PIG_VARIANT: u8 = 19;
    pub const PIG_SOUND_VARIANT: u8 = 20;
    pub const COW_VARIANT: u8 = 18;
    pub const COW_SOUND_VARIANT: u8 = 19;
    pub const CHICKEN_VARIANT: u8 = 18;
    pub const CHICKEN_SOUND_VARIANT: u8 = 19;
    pub const PANDA_UNHAPPY_COUNTER: u8 = 18;
    pub const PANDA_SNEEZE_COUNTER: u8 = 19;
    pub const PANDA_EAT_COUNTER: u8 = 20;
    pub const PANDA_MAIN_GENE: u8 = 21;
    pub const PANDA_HIDDEN_GENE: u8 = 22;
    pub const PANDA_FLAGS: u8 = 23;
    pub const RABBIT_TYPE: u8 = 18;
    pub const AXOLOTL_VARIANT: u8 = 18;
    pub const AXOLOTL_PLAYING_DEAD: u8 = 19;
    pub const AXOLOTL_FROM_BUCKET: u8 = 20;
    pub const IRON_GOLEM_FLAGS: u8 = 16;
    pub const DRAGON_PHASE: u8 = 16;
    pub const PIGLIN_IMMUNE: u8 = 16;
    pub const PIGLIN_BABY: u8 = 17;
    pub const PIGLIN_CHARGING_CROSSBOW: u8 = 18;
    pub const PIGLIN_DANCING: u8 = 19;
    pub const GHAST_CHARGING: u8 = 16;
    pub const BLAZE_FLAGS: u8 = 16;
    pub const SHULKER_ATTACH_FACE: u8 = 16;
    pub const SHULKER_PEEK: u8 = 17;
    pub const SHULKER_COLOR: u8 = 18;
    pub const WARDEN_ANGER: u8 = 16;
    pub const CREAKING_CAN_MOVE: u8 = 16;
    pub const CREAKING_IS_ACTIVE: u8 = 17;
    pub const CREAKING_TEARING_DOWN: u8 = 18;
    pub const CREAKING_HOME_POS: u8 = 19;
    pub const PUFFERFISH_FROM_BUCKET: u8 = 16;
    pub const PUFFERFISH_PUFF_STATE: u8 = 17;
    pub const GUARDIAN_MOVING: u8 = 16;
    pub const GUARDIAN_ATTACK_TARGET: u8 = 17;
    pub const DISPLAY_INTERPOLATION_START: u8 = 8;
    pub const DISPLAY_INTERPOLATION_DURATION: u8 = 9;
    pub const DISPLAY_POS_ROT_DURATION: u8 = 10;
    pub const DISPLAY_TRANSLATION: u8 = 11;
    pub const DISPLAY_SCALE: u8 = 12;
    pub const DISPLAY_LEFT_ROTATION: u8 = 13;
    pub const DISPLAY_RIGHT_ROTATION: u8 = 14;
    pub const DISPLAY_BILLBOARD: u8 = 15;
    pub const DISPLAY_BRIGHTNESS: u8 = 16;
    pub const DISPLAY_VIEW_RANGE: u8 = 17;
    pub const DISPLAY_SHADOW_RADIUS: u8 = 18;
    pub const DISPLAY_SHADOW_STRENGTH: u8 = 19;
    pub const DISPLAY_WIDTH: u8 = 20;
    pub const DISPLAY_HEIGHT: u8 = 21;
    pub const DISPLAY_GLOW_COLOR: u8 = 22;
    pub const DISPLAY_ITEM: u8 = 23;
    pub const DISPLAY_ITEM_CONTEXT: u8 = 24;
    pub const DISPLAY_BLOCK: u8 = 23;
    pub const DISPLAY_TEXT: u8 = 23;
    pub const DISPLAY_LINE_WIDTH: u8 = 24;
    pub const DISPLAY_BACKGROUND: u8 = 25;
    pub const DISPLAY_OPACITY: u8 = 26;
    pub const DISPLAY_STYLE: u8 = 27;
    pub const INTERACTION_WIDTH: u8 = 8;
    pub const INTERACTION_HEIGHT: u8 = 9;
    pub const INTERACTION_RESPONSE: u8 = 10;
    pub const HANGING_DIRECTION: u8 = 8;
    pub const PAINTING_VARIANT: u8 = 9;
    pub const CUSHION_COLOR: u8 = 8;
    pub const CLOUD_RADIUS: u8 = 8;
    pub const CLOUD_WAITING: u8 = 9;
    pub const CLOUD_PARTICLE: u8 = 10;
    pub const FISHING_TARGET: u8 = 8;
    pub const FISHING_BITING: u8 = 9;
    pub const FIREWORK_ITEM: u8 = 8;
    pub const FIREWORK_ATTACHED: u8 = 9;
    pub const FIREWORK_ANGLED: u8 = 10;
    pub const WITHER_SKULL_DANGEROUS: u8 = 8;
    pub const MINECART_BLOCK: u8 = 11;
    pub const MINECART_OFFSET: u8 = 12;
    pub const MINECART_HAS_FUEL: u8 = 13;
    pub const MINECART_COMMAND: u8 = 13;
    pub const MINECART_OUTPUT: u8 = 14;
    pub const MANNEQUIN_PROFILE: u8 = 17;
    pub const MANNEQUIN_IMMOVABLE: u8 = 18;
    pub const MANNEQUIN_DESCRIPTION: u8 = 19;
    pub const ALLAY_DANCING: u8 = 16;
    pub const ALLAY_CAN_DUPLICATE: u8 = 17;
    pub const ARMADILLO_STATE: u8 = 18;
    pub const BAT_FLAGS: u8 = 16;
    pub const BOGGED_SHEARED: u8 = 16;
    pub const SPIDER_FLAGS: u8 = 16;
    pub const COPPER_WEATHERING: u8 = 16;
    pub const COPPER_GOLEM_STATE: u8 = 17;
    pub const DOLPHIN_GOT_FISH: u8 = 18;
    pub const DOLPHIN_MOISTNESS: u8 = 19;
    pub const ENDERMAN_CARRIED_BLOCK: u8 = 16;
    pub const ENDERMAN_CREEPY: u8 = 17;
    pub const ENDERMAN_STARED_AT: u8 = 18;
    pub const RAIDER_CELEBRATING: u8 = 16;
    pub const SPELLCASTER_SPELL: u8 = 17;
    pub const GLOW_SQUID_DARK_TICKS: u8 = 18;
    pub const GOAT_SCREAMING: u8 = 18;
    pub const GOAT_LEFT_HORN: u8 = 19;
    pub const GOAT_RIGHT_HORN: u8 = 20;
    pub const HAPPY_GHAST_LEASH_HOLDER: u8 = 18;
    pub const HAPPY_GHAST_STILL: u8 = 19;
    pub const HOGLIN_IMMUNE: u8 = 18;
    pub const SULFUR_MAX_FUSE: u8 = 19;
    pub const SULFUR_FROM_BUCKET: u8 = 20;
    pub const MOOSHROOM_VARIANT: u8 = 18;
    pub const NAUTILUS_DASH: u8 = 20;
    pub const ZOMBIE_NAUTILUS_VARIANT: u8 = 21;
    pub const OCELOT_TRUSTING: u8 = 18;
    pub const PARROT_VARIANT: u8 = 20;
    pub const PILLAGER_CHARGING: u8 = 17;
    pub const POLAR_BEAR_STANDING: u8 = 18;
    pub const FISH_FROM_BUCKET: u8 = 16;
    pub const SALMON_SIZE: u8 = 17;
    pub const SKELETON_CONVERTING: u8 = 16;
    pub const SNIFFER_STATE: u8 = 18;
    pub const SNIFFER_DROP_TICK: u8 = 19;
    pub const SNOW_GOLEM_FLAGS: u8 = 16;
    pub const STRIDER_BOOST_TIME: u8 = 18;
    pub const STRIDER_SUFFOCATING: u8 = 19;
    pub const TROPICAL_FISH_VARIANT: u8 = 17;
    pub const TURTLE_HAS_EGG: u8 = 18;
    pub const TURTLE_LAYING_EGG: u8 = 19;
    pub const VEX_FLAGS: u8 = 16;
    pub const WITCH_USING_ITEM: u8 = 17;
    pub const ZOGLIN_BABY: u8 = 16;
    pub const ZOMBIE_BABY: u8 = 16;
    pub const ZOMBIE_SPECIAL_TYPE: u8 = 17;
    pub const ZOMBIE_CONVERTING: u8 = 18;
    pub const ZOMBIE_VILLAGER_CONVERTING: u8 = 19;
    pub const ZOMBIE_VILLAGER_DATA: u8 = 20;
    pub const ZOMBIE_VILLAGER_FINALIZED: u8 = 21;
}

pub const SHARED_FLAG_ON_FIRE: u8 = 0x01;
pub const SHARED_FLAG_SHIFT_KEY_DOWN: u8 = 0x02;
pub const SHARED_FLAG_SPRINTING: u8 = 0x08;
pub const SHARED_FLAG_SWIMMING: u8 = 0x10;
pub const SHARED_FLAG_INVISIBLE: u8 = 0x20;
pub const SHARED_FLAG_GLOWING: u8 = 0x40;
pub const SHARED_FLAG_FALL_FLYING: u8 = 0x80;

pub const MOB_FLAG_NO_AI: u8 = 0x01;
pub const MOB_FLAG_LEFT_HANDED: u8 = 0x02;
pub const MOB_FLAG_AGGRESSIVE: u8 = 0x04;

pub const TAMEABLE_FLAG_SITTING: u8 = 0x01;
pub const TAMEABLE_FLAG_TAMED: u8 = 0x04;

pub const HORSE_FLAG_TAME: u8 = 0x02;
pub const HORSE_FLAG_SADDLED: u8 = 0x04;
pub const HORSE_FLAG_BRED: u8 = 0x08;
pub const HORSE_FLAG_EATING: u8 = 0x10;
pub const HORSE_FLAG_STANDING: u8 = 0x20;
pub const HORSE_FLAG_MOUTH_OPEN: u8 = 0x40;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntityData {
    entries: Vec<EntityDataEntry>,
    // Set only when the entity type defines the living entity layout.
    // A saved health value (or even a float at slot 9) cannot establish this.
    living: bool,
}

impl EntityData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, index: u8, value: EntityDataValue) {
        match self.entries.binary_search_by_key(&index, |e| e.index) {
            Ok(pos) => {
                if self.entries[pos].value != value {
                    self.entries[pos].value = value;
                    self.entries[pos].dirty = true;
                }
            }
            Err(pos) => {
                self.entries.insert(
                    pos,
                    EntityDataEntry {
                        index,
                        value,
                        dirty: true,
                    },
                );
            }
        }
    }

    pub fn get(&self, index: u8) -> Option<&EntityDataValue> {
        let pos = self
            .entries
            .binary_search_by_key(&index, |e| e.index)
            .ok()?;
        Some(&self.entries[pos].value)
    }

    pub fn entries(&self) -> &[EntityDataEntry] {
        &self.entries
    }

    pub fn has_dirty(&self) -> bool {
        self.entries.iter().any(|e| e.dirty)
    }

    pub fn clear_dirty(&mut self) {
        for entry in &mut self.entries {
            entry.dirty = false;
        }
    }

    pub fn set_shared_flag(&mut self, flag: u8, enabled: bool) {
        let cur = match self.get(data_idx::SHARED_FLAGS) {
            Some(EntityDataValue::Byte(b)) => *b as u8,
            _ => 0,
        };
        let next = if enabled { cur | flag } else { cur & !flag };
        self.set(data_idx::SHARED_FLAGS, EntityDataValue::Byte(next as i8));
    }

    pub fn set_air_supply(&mut self, ticks: i32) {
        self.set(data_idx::AIR_SUPPLY, EntityDataValue::Int(ticks));
    }

    pub fn set_custom_name(&mut self, name: Option<String>, visible: bool) {
        self.set(
            data_idx::CUSTOM_NAME,
            EntityDataValue::OptionalComponent(name),
        );
        self.set(
            data_idx::CUSTOM_NAME_VISIBLE,
            EntityDataValue::Boolean(visible),
        );
    }

    pub fn set_pose(&mut self, pose: EntityPose) {
        self.set(data_idx::POSE, EntityDataValue::Pose(pose));
    }

    pub fn set_health(&mut self, health: f32) {
        // Nonliving types may end at slot 8 or use slot 9 for unrelated data.
        if self.living {
            self.set(data_idx::HEALTH, EntityDataValue::Float(health));
        }
    }

    pub fn set_baby(&mut self, baby: bool) {
        self.set(data_idx::AGEABLE_BABY, EntityDataValue::Boolean(baby));
    }

    pub fn set_villager_data(
        &mut self,
        biome_type: VillagerBiomeType,
        profession: VillagerProfession,
        level: u8,
    ) {
        self.set(
            data_idx::VILLAGER_DATA,
            EntityDataValue::VillagerData {
                biome_type: biome_type as u8,
                profession: profession as u8,
                level: level.clamp(1, 5),
            },
        );
        self.set(
            data_idx::VILLAGER_DATA_FINALIZED,
            EntityDataValue::Boolean(true),
        );
    }

    pub fn set_sheep_wool(&mut self, color: u8, sheared: bool) {
        let byte = (color & 0x0F) | if sheared { 0x10 } else { 0 };
        self.set(data_idx::SHEEP_WOOL, EntityDataValue::Byte(byte as i8));
    }

    pub fn set_creeper_state(&mut self, swell_dir: i32, powered: bool, ignited: bool) {
        self.set(data_idx::CREEPER_SWELL_DIR, EntityDataValue::Int(swell_dir));
        self.set(data_idx::CREEPER_POWERED, EntityDataValue::Boolean(powered));
        self.set(data_idx::CREEPER_IGNITED, EntityDataValue::Boolean(ignited));
    }

    pub fn set_wolf_state(
        &mut self,
        tamed: bool,
        sitting: bool,
        owner: Option<[u8; 16]>,
        collar_color: u8,
        anger_end_time: i64,
    ) {
        let mut flags = 0_u8;
        if sitting {
            flags |= TAMEABLE_FLAG_SITTING;
        }
        if tamed {
            flags |= TAMEABLE_FLAG_TAMED;
        }
        self.set(data_idx::TAMEABLE_FLAGS, EntityDataValue::Byte(flags as i8));
        self.set(
            data_idx::TAMEABLE_OWNER,
            EntityDataValue::OptionalLivingEntityRef(owner),
        );
        self.set(
            data_idx::WOLF_COLLAR_COLOR,
            EntityDataValue::Int(i32::from(collar_color & 0x0F)),
        );
        self.set(
            data_idx::WOLF_ANGER_END_TIME,
            EntityDataValue::Long(anger_end_time),
        );
    }

    pub fn set_horse_flags(&mut self, flags: u8) {
        self.set(data_idx::HORSE_FLAGS, EntityDataValue::Byte(flags as i8));
    }

    pub fn set_boat_paddles(&mut self, left: bool, right: bool) {
        self.set(data_idx::BOAT_PADDLE_LEFT, EntityDataValue::Boolean(left));
        self.set(data_idx::BOAT_PADDLE_RIGHT, EntityDataValue::Boolean(right));
    }

    pub fn set_ender_dragon_phase(&mut self, phase: i32) {
        self.set(data_idx::DRAGON_PHASE, EntityDataValue::Int(phase));
    }

    /// Encode entries into MC 26.3 `0x65` `SetEntityData` packed metadata payload
    /// (excluding entity VarInt header, terminated with `0xFF`).
    pub fn encode_wire_bytes(&self, dirty_only: bool) -> Vec<u8> {
        let mut out = Vec::new();
        for entry in &self.entries {
            if dirty_only && !entry.dirty {
                continue;
            }
            out.push(entry.index);
            push_varint(&mut out, entry.value.serializer_type_id());
            encode_value_payload(&mut out, &entry.value);
        }
        out.push(0xFF);
        out
    }
}

fn push_varint(out: &mut Vec<u8>, value: i32) {
    let mut u = value as u32;
    loop {
        if (u & !0x7F) == 0 {
            out.push(u as u8);
            break;
        }
        out.push(((u & 0x7F) as u8) | 0x80);
        u >>= 7;
    }
}

fn push_varlong(out: &mut Vec<u8>, value: i64) {
    let mut u = value as u64;
    loop {
        if (u & !0x7F) == 0 {
            out.push(u as u8);
            break;
        }
        out.push(((u & 0x7F) as u8) | 0x80);
        u >>= 7;
    }
}

fn push_packed_block_pos(out: &mut Vec<u8>, pos: BlockPos) {
    let packed = ((i64::from(pos.x) & 0x3FF_FFFF) << 38)
        | ((i64::from(pos.z) & 0x3FF_FFFF) << 12)
        | (i64::from(pos.y) & 0xFFF);
    out.extend_from_slice(&packed.to_be_bytes());
}

/// Clean-room Java Modified UTF-8 (`DataOutput.writeUTF`) encoder:
/// `U+0000` -> `0xC0 0x80`, supplementary `> U+FFFF` -> 6-byte CESU-8 UTF-16 surrogate pair.
pub fn encode_mutf8_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for unit in text.encode_utf16() {
        if (1..=0x7F).contains(&unit) {
            out.push(unit as u8);
        } else if unit <= 0x7FF {
            out.push((0xC0 | (unit >> 6)) as u8);
            out.push((0x80 | (unit & 0x3F)) as u8);
        } else {
            out.push((0xE0 | (unit >> 12)) as u8);
            out.push((0x80 | ((unit >> 6) & 0x3F)) as u8);
            out.push((0x80 | (unit & 0x3F)) as u8);
        }
    }
    out
}

fn push_utf8_string(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    push_varint(out, bytes.len() as i32);
    out.extend_from_slice(bytes);
}

fn encode_nbt_string_tag(out: &mut Vec<u8>, text: &str) {
    // MC 26.3 network text component NBT TAG_String (`0x08`) without root name, MUTF-8 encoded.
    out.push(0x08);
    let mut bytes = Vec::with_capacity(text.len());
    for unit in text.encode_utf16() {
        let w = if (1..=0x7F).contains(&unit) {
            1
        } else if unit <= 0x7FF {
            2
        } else {
            3
        };
        if bytes.len() + w > u16::MAX as usize {
            break;
        }
        match w {
            1 => bytes.push(unit as u8),
            2 => {
                bytes.push((0xC0 | (unit >> 6)) as u8);
                bytes.push((0x80 | (unit & 0x3F)) as u8);
            }
            _ => {
                bytes.push((0xE0 | (unit >> 12)) as u8);
                bytes.push((0x80 | ((unit >> 6) & 0x3F)) as u8);
                bytes.push((0x80 | (unit & 0x3F)) as u8);
            }
        }
    }
    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    out.extend_from_slice(&bytes);
}

fn encode_particle_payload(out: &mut Vec<u8>, particle: &EntityParticleData) {
    match particle {
        EntityParticleData::Simple(id) => push_varint(out, *id),
        EntityParticleData::Custom {
            particle_id,
            payload,
        } => {
            push_varint(out, *particle_id);
            out.extend_from_slice(payload);
        }
    }
}

fn encode_value_payload(out: &mut Vec<u8>, value: &EntityDataValue) {
    match value {
        EntityDataValue::Byte(v) => out.push(*v as u8),
        EntityDataValue::Int(v) => push_varint(out, *v),
        EntityDataValue::Long(v) => push_varlong(out, *v),
        EntityDataValue::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        EntityDataValue::String(s) => push_utf8_string(out, s),
        EntityDataValue::Component(s) => encode_nbt_string_tag(out, s),
        EntityDataValue::OptionalComponent(opt) => match opt {
            Some(s) => {
                out.push(1);
                encode_nbt_string_tag(out, s);
            }
            None => out.push(0),
        },
        EntityDataValue::ItemStack { item, count } => match item {
            Some(id) if *count > 0 => {
                push_varint(out, i32::from(*count));
                push_varint(out, id.0 as i32);
                push_varint(out, 0); // added components
                push_varint(out, 0); // removed components
            }
            _ => push_varint(out, 0),
        },
        EntityDataValue::Boolean(b) => out.push(u8::from(*b)),
        EntityDataValue::Rotations(r) => {
            for v in r {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        EntityDataValue::BlockPos(p) => push_packed_block_pos(out, *p),
        EntityDataValue::OptionalBlockPos(opt) => match opt {
            Some(p) => {
                out.push(1);
                push_packed_block_pos(out, *p);
            }
            None => out.push(0),
        },
        EntityDataValue::Direction(d) => push_varint(out, i32::from(*d)),
        EntityDataValue::OptionalLivingEntityRef(opt) => match opt {
            Some(uuid) => {
                out.push(1);
                out.extend_from_slice(uuid);
            }
            None => out.push(0),
        },
        EntityDataValue::BlockState(s) => push_varint(out, s.0 as i32),
        EntityDataValue::OptionalBlockState(opt) => match opt {
            Some(s) => push_varint(out, s.0 as i32),
            None => push_varint(out, 0),
        },
        EntityDataValue::Particle(p) => encode_particle_payload(out, p),
        EntityDataValue::Particles(list) => {
            push_varint(out, list.len() as i32);
            for p in list {
                encode_particle_payload(out, p);
            }
        }
        EntityDataValue::VillagerData {
            biome_type,
            profession,
            level,
        } => {
            push_varint(out, i32::from(*biome_type));
            push_varint(out, i32::from(*profession));
            push_varint(out, i32::from(*level));
        }
        EntityDataValue::OptionalUnsignedInt(opt) => match opt {
            Some(v) => push_varint(out, (*v as i32).saturating_add(1)),
            None => push_varint(out, 0),
        },
        EntityDataValue::Pose(pose) => push_varint(out, i32::from(*pose as u8)),
        EntityDataValue::Variant { id, .. } => push_varint(out, *id),
        EntityDataValue::OptionalGlobalPos(opt) => match opt {
            Some(gpos) => {
                out.push(1);
                push_utf8_string(out, &gpos.dimension);
                push_packed_block_pos(out, gpos.pos);
            }
            None => out.push(0),
        },
        EntityDataValue::PaintingVariant(variant) => match variant {
            PaintingVariantValue::Reference(id) => {
                push_varint(out, id.saturating_add(1));
            }
            PaintingVariantValue::Direct {
                width,
                height,
                asset_id,
                title,
                author,
            } => {
                push_varint(out, 0);
                push_varint(out, *width);
                push_varint(out, *height);
                push_utf8_string(out, asset_id);
                out.push(u8::from(title.is_some()));
                if let Some(t) = title {
                    encode_nbt_string_tag(out, t);
                }
                out.push(u8::from(author.is_some()));
                if let Some(a) = author {
                    encode_nbt_string_tag(out, a);
                }
            }
        },
        EntityDataValue::Vector3(v) => {
            for c in v {
                out.extend_from_slice(&c.to_be_bytes());
            }
        }
        EntityDataValue::Quaternion(q) => {
            for c in q {
                out.extend_from_slice(&c.to_be_bytes());
            }
        }
        EntityDataValue::ResolvableProfile(profile) => {
            let props = match &profile.content {
                EntityProfileContent::Resolved {
                    id,
                    name,
                    properties,
                } => {
                    out.push(1);
                    out.extend_from_slice(id);
                    push_utf8_string(out, name);
                    properties
                }
                EntityProfileContent::Partial {
                    name,
                    id,
                    properties,
                } => {
                    out.push(0);
                    out.push(u8::from(name.is_some()));
                    if let Some(n) = name {
                        push_utf8_string(out, n);
                    }
                    out.push(u8::from(id.is_some()));
                    if let Some(uuid) = id {
                        out.extend_from_slice(uuid);
                    }
                    properties
                }
            };
            push_varint(out, props.len() as i32);
            for prop in props {
                push_utf8_string(out, &prop.name);
                push_utf8_string(out, &prop.value);
                out.push(u8::from(prop.signature.is_some()));
                if let Some(sig) = &prop.signature {
                    push_utf8_string(out, sig);
                }
            }
            for tex in [
                &profile.skin_patch.body,
                &profile.skin_patch.cape,
                &profile.skin_patch.elytra,
            ] {
                out.push(u8::from(tex.is_some()));
                if let Some(loc) = tex {
                    push_utf8_string(out, loc);
                }
            }
            out.push(u8::from(profile.skin_patch.slim_model.is_some()));
            if let Some(slim) = profile.skin_patch.slim_model {
                out.push(u8::from(slim));
            }
        }
        EntityDataValue::DyeColor(c) => push_varint(out, i32::from(*c & 0x0F)),
    }
}

// ---------------------------------------------------------------------------
// Entity Kind State Structs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoatWoodType {
    Acacia,
    BambooRaft,
    Birch,
    Cherry,
    DarkOak,
    Jungle,
    Mangrove,
    Oak,
    PaleOak,
    Poplar,
    Spruce,
}

impl BoatWoodType {
    pub const ALL: [Self; 11] = [
        Self::Acacia,
        Self::BambooRaft,
        Self::Birch,
        Self::Cherry,
        Self::DarkOak,
        Self::Jungle,
        Self::Mangrove,
        Self::Oak,
        Self::PaleOak,
        Self::Poplar,
        Self::Spruce,
    ];

    #[inline]
    pub const fn entity_type(self, has_chest: bool) -> EntityTypeId {
        match (self, has_chest) {
            (Self::Acacia, false) => EntityTypeId::ACACIA_BOAT,
            (Self::Acacia, true) => EntityTypeId::ACACIA_CHEST_BOAT,
            (Self::BambooRaft, false) => EntityTypeId::BAMBOO_RAFT,
            (Self::BambooRaft, true) => EntityTypeId::BAMBOO_CHEST_RAFT,
            (Self::Birch, false) => EntityTypeId::BIRCH_BOAT,
            (Self::Birch, true) => EntityTypeId::BIRCH_CHEST_BOAT,
            (Self::Cherry, false) => EntityTypeId::CHERRY_BOAT,
            (Self::Cherry, true) => EntityTypeId::CHERRY_CHEST_BOAT,
            (Self::DarkOak, false) => EntityTypeId::DARK_OAK_BOAT,
            (Self::DarkOak, true) => EntityTypeId::DARK_OAK_CHEST_BOAT,
            (Self::Jungle, false) => EntityTypeId::JUNGLE_BOAT,
            (Self::Jungle, true) => EntityTypeId::JUNGLE_CHEST_BOAT,
            (Self::Mangrove, false) => EntityTypeId::MANGROVE_BOAT,
            (Self::Mangrove, true) => EntityTypeId::MANGROVE_CHEST_BOAT,
            (Self::Oak, false) => EntityTypeId::OAK_BOAT,
            (Self::Oak, true) => EntityTypeId::OAK_CHEST_BOAT,
            (Self::PaleOak, false) => EntityTypeId::PALE_OAK_BOAT,
            (Self::PaleOak, true) => EntityTypeId::PALE_OAK_CHEST_BOAT,
            (Self::Poplar, false) => EntityTypeId::POPLAR_BOAT,
            (Self::Poplar, true) => EntityTypeId::POPLAR_CHEST_BOAT,
            (Self::Spruce, false) => EntityTypeId::SPRUCE_BOAT,
            (Self::Spruce, true) => EntityTypeId::SPRUCE_CHEST_BOAT,
        }
    }

    #[inline]
    pub const fn from_entity_type(id: EntityTypeId) -> Option<(Self, bool)> {
        match id.0 {
            x if x == EntityTypeId::ACACIA_BOAT.0 => Some((Self::Acacia, false)),
            x if x == EntityTypeId::ACACIA_CHEST_BOAT.0 => Some((Self::Acacia, true)),
            x if x == EntityTypeId::BAMBOO_RAFT.0 => Some((Self::BambooRaft, false)),
            x if x == EntityTypeId::BAMBOO_CHEST_RAFT.0 => Some((Self::BambooRaft, true)),
            x if x == EntityTypeId::BIRCH_BOAT.0 => Some((Self::Birch, false)),
            x if x == EntityTypeId::BIRCH_CHEST_BOAT.0 => Some((Self::Birch, true)),
            x if x == EntityTypeId::CHERRY_BOAT.0 => Some((Self::Cherry, false)),
            x if x == EntityTypeId::CHERRY_CHEST_BOAT.0 => Some((Self::Cherry, true)),
            x if x == EntityTypeId::DARK_OAK_BOAT.0 => Some((Self::DarkOak, false)),
            x if x == EntityTypeId::DARK_OAK_CHEST_BOAT.0 => Some((Self::DarkOak, true)),
            x if x == EntityTypeId::JUNGLE_BOAT.0 => Some((Self::Jungle, false)),
            x if x == EntityTypeId::JUNGLE_CHEST_BOAT.0 => Some((Self::Jungle, true)),
            x if x == EntityTypeId::MANGROVE_BOAT.0 => Some((Self::Mangrove, false)),
            x if x == EntityTypeId::MANGROVE_CHEST_BOAT.0 => Some((Self::Mangrove, true)),
            x if x == EntityTypeId::OAK_BOAT.0 => Some((Self::Oak, false)),
            x if x == EntityTypeId::OAK_CHEST_BOAT.0 => Some((Self::Oak, true)),
            x if x == EntityTypeId::PALE_OAK_BOAT.0 => Some((Self::PaleOak, false)),
            x if x == EntityTypeId::PALE_OAK_CHEST_BOAT.0 => Some((Self::PaleOak, true)),
            x if x == EntityTypeId::POPLAR_BOAT.0 => Some((Self::Poplar, false)),
            x if x == EntityTypeId::POPLAR_CHEST_BOAT.0 => Some((Self::Poplar, true)),
            x if x == EntityTypeId::SPRUCE_BOAT.0 => Some((Self::Spruce, false)),
            x if x == EntityTypeId::SPRUCE_CHEST_BOAT.0 => Some((Self::Spruce, true)),
            _ => None,
        }
    }
}

pub type ChestSlots = [Option<(VanillaItemId, u8)>; 27];

#[derive(Debug, Clone, PartialEq)]
pub struct BoatState {
    pub wood: BoatWoodType,
    pub has_chest: bool,
    pub paddle_left: bool,
    pub paddle_right: bool,
    pub delta_rotation: f32,
    pub bubble_time: i32,
    pub hurt_time: i32,
    pub hurt_dir: i32,
    pub damage: f32,
    pub chest_slots: Option<Box<ChestSlots>>,
}

impl BoatState {
    pub fn new(wood: BoatWoodType, has_chest: bool) -> Self {
        Self {
            wood,
            has_chest,
            paddle_left: false,
            paddle_right: false,
            delta_rotation: 0.0,
            bubble_time: 0,
            hurt_time: 0,
            hurt_dir: 1,
            damage: 0.0,
            chest_slots: has_chest.then(|| Box::new([None; 27])),
        }
    }

    #[inline]
    pub const fn max_passengers(&self) -> usize {
        if self.has_chest { 1 } else { 2 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinecartKind {
    Rideable,
    Chest,
    Furnace,
    Tnt,
    Hopper,
    Spawner,
    CommandBlock,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MinecartState {
    pub kind: MinecartKind,
    pub custom_block: Option<VanillaBlockState>,
    pub custom_offset: i32,
    pub tnt_fuse: i32,
    pub fuel_ticks: u16,
    pub chest_slots: Option<Box<ChestSlots>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectileKind {
    Arrow,
    SpectralArrow,
    Trident,
    Snowball,
    Egg,
    EnderPearl,
    Potion,
    ExperienceBottle,
    Fireball,
    SmallFireball,
    DragonFireball,
    WitherSkull,
    ShulkerBullet,
    LlamaSpit,
    WindCharge,
    BreezeWindCharge,
    FireworkRocket,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectileState {
    pub extra_effects: Vec<ActiveEffect>,
    pub kind: ProjectileKind,
    pub owner_id: Option<i32>,
    pub target_id: Option<i32>,
    pub base_damage: f64,
    pub pierce_level: u8,
    pub loyalty: u8,
    pub impaling: u8,
    pub channeling: bool,
    pub in_ground: bool,
    pub pickup_allowed: bool,
    pub crit: bool,
    pub potion_effect_id: Option<u16>,
    pub effect_duration_ticks: u32,
    pub effect_amplifier: u8,
    pub explosion_power: f32,
    pub shake_ticks: u8,
}

impl EntityTypeId {
    /// The fourteen members of the configuration sensitive_to_impaling tag.
    pub const fn sensitive_to_impaling(self) -> bool {
        matches!(
            self,
            Self::TURTLE
                | Self::AXOLOTL
                | Self::GUARDIAN
                | Self::ELDER_GUARDIAN
                | Self::COD
                | Self::PUFFERFISH
                | Self::SALMON
                | Self::TROPICAL_FISH
                | Self::DOLPHIN
                | Self::SQUID
                | Self::GLOW_SQUID
                | Self::TADPOLE
                | Self::NAUTILUS
                | Self::ZOMBIE_NAUTILUS
        )
    }
}

pub fn exposed_to_sky(world: &dyn WorldAccess, pos: [f64; 3]) -> bool {
    if world.dimension() != DimensionId::Overworld {
        return false;
    }
    let geometry = world.geometry();
    let y = pos[1].floor() as i32;
    geometry.contains_y(y)
        && (y + 1..geometry.max_y()).all(|y| {
            world
                .get_block(BlockPos {
                    x: pos[0].floor() as i32,
                    y,
                    z: pos[2].floor() as i32,
                })
                .is_ok_and(|block| blocks::is_air(block) || blocks::propagates_skylight(block))
        })
}

#[derive(Debug, Clone, PartialEq)]
pub struct MountState {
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
    pub armor_item: Option<VanillaItemId>,
    pub chest_slots: [Option<(VanillaItemId, u8)>; 15],
    pub wander_timer: u16,
    pub wander_dir: [f64; 2],
}

impl MountState {
    pub fn for_type(type_id: EntityTypeId) -> Self {
        let (jump_strength, speed_bonus, max_temper) = match type_id {
            EntityTypeId::HORSE | EntityTypeId::SKELETON_HORSE | EntityTypeId::ZOMBIE_HORSE => {
                (0.7, 0.225, 100)
            }
            EntityTypeId::DONKEY | EntityTypeId::MULE => (0.5, 0.175, 100),
            EntityTypeId::CAMEL | EntityTypeId::CAMEL_HUSK => (0.42, 0.09, 100),
            EntityTypeId::LLAMA | EntityTypeId::TRADER_LLAMA => (0.5, 0.175, 30),
            EntityTypeId::STRIDER => (0.42, 0.175, 0),
            _ => (0.42, 0.15, 100),
        };
        Self {
            tamed: matches!(
                type_id,
                EntityTypeId::CAMEL | EntityTypeId::STRIDER | EntityTypeId::PIG
            ),
            owner_uuid: None,
            saddled: false,
            has_chest: false,
            temper: 0,
            max_temper,
            variant: 0,
            jump_strength,
            speed_bonus,
            jump_charge: 0,
            is_rearing: false,
            dash_cooldown: 0,
            is_sitting: false,
            armor_item: None,
            chest_slots: [None; 15],
            wander_timer: 0,
            wander_dir: [0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VillagerOffer {
    pub trade_index: u16,
    pub base_cost_a_item: VanillaItemId,
    pub base_cost_a_count: u8,
    pub cost_b_item: Option<VanillaItemId>,
    pub cost_b_count: u8,
    pub result_item: VanillaItemId,
    pub result_count: u8,
    pub uses: i32,
    pub max_uses: i32,
    pub xp: i32,
    pub special_price_diff: i32,
    pub price_multiplier: f32,
    pub demand: i32,
    pub enchantment_id: Option<u16>,
    pub enchantment_level: u8,
    pub potion_id: Option<&'static str>,
    pub exploration_decoration: Option<&'static str>,
}

impl VillagerOffer {
    #[inline]
    pub fn is_out_of_stock(&self) -> bool {
        self.uses >= self.max_uses
    }

    #[inline]
    pub fn effective_cost_a(&self) -> u8 {
        let base = i32::from(self.base_cost_a_count);
        let demand_adj =
            (((base as f32 * self.demand as f32 * self.price_multiplier).floor()) as i32).max(0);
        (base + demand_adj + self.special_price_diff).clamp(1, 64) as u8
    }
}

pub const GOSSIP_DISCARD_THRESHOLD: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GossipKind {
    MajorNegative,
    MinorNegative,
    MinorPositive,
    MajorPositive,
    Trading,
}

impl GossipKind {
    #[inline]
    pub const fn weight(self) -> i32 {
        match self {
            Self::MajorNegative => -5,
            Self::MinorNegative => -1,
            Self::MinorPositive => 1,
            Self::MajorPositive => 5,
            Self::Trading => 1,
        }
    }

    #[inline]
    pub const fn max_value(self) -> i32 {
        match self {
            Self::MajorNegative => 100,
            Self::MinorNegative => 200,
            Self::MinorPositive => 25,
            Self::MajorPositive => 20,
            Self::Trading => 25,
        }
    }

    #[inline]
    pub const fn decay_per_day(self) -> i32 {
        match self {
            Self::MajorNegative => 10,
            Self::MinorNegative => 20,
            Self::MinorPositive => 1,
            Self::MajorPositive => 0,
            Self::Trading => 2,
        }
    }

    #[inline]
    pub const fn decay_per_transfer(self) -> i32 {
        match self {
            Self::MajorNegative => 10,
            Self::MinorNegative => 20,
            Self::MinorPositive => 5,
            Self::MajorPositive => 20,
            Self::Trading => 20,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GossipRecord {
    pub target_uuid: [u8; 16],
    pub kind: GossipKind,
    pub value: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VillagerState {
    pub profession: VillagerProfession,
    pub biome_type: VillagerBiomeType,
    pub level: u8,
    pub xp: i32,
    pub offers: Vec<VillagerOffer>,
    pub workstation_pos: Option<BlockPos>,
    pub bed_pos: Option<BlockPos>,
    pub meeting_pos: Option<BlockPos>,
    pub restocks_today: u8,
    pub last_restock_day: u64,
    pub last_gossip_tick: u64,
    pub last_golem_detect_tick: u64,
    pub unhappy_counter: i32,
    pub gossips: Vec<GossipRecord>,
    pub is_sleeping: bool,
    pub is_wandering_trader: bool,
    pub despawn_delay: i32,
}

impl VillagerState {
    pub fn new(biome_type: VillagerBiomeType, profession: VillagerProfession) -> Self {
        Self {
            profession,
            biome_type,
            level: 1,
            xp: 0,
            offers: Vec::new(),
            workstation_pos: None,
            bed_pos: None,
            meeting_pos: None,
            restocks_today: 0,
            last_restock_day: 0,
            last_gossip_tick: 0,
            last_golem_detect_tick: 0,
            unhappy_counter: 0,
            gossips: Vec::new(),
            is_sleeping: false,
            is_wandering_trader: false,
            despawn_delay: 0,
        }
    }

    pub fn new_wandering_trader() -> Self {
        Self {
            profession: VillagerProfession::None,
            biome_type: VillagerBiomeType::Plains,
            level: 1,
            xp: 0,
            offers: Vec::new(),
            workstation_pos: None,
            bed_pos: None,
            meeting_pos: None,
            restocks_today: 0,
            last_restock_day: 0,
            last_gossip_tick: 0,
            last_golem_detect_tick: 0,
            unhappy_counter: 0,
            gossips: Vec::new(),
            is_sleeping: false,
            is_wandering_trader: true,
            despawn_delay: 48_000,
        }
    }

    pub fn player_reputation(&self, player_uuid: [u8; 16]) -> i32 {
        self.gossips
            .iter()
            .filter(|g| g.target_uuid == player_uuid)
            .map(|g| g.value * g.kind.weight())
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MobBrainState {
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
    pub cached_path: Vec<BlockPos>,
    pub path_index: usize,
    pub path_recalc_cooldown: u8,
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
    pub piglin_admiring_item: Option<VanillaItemId>,
    pub hoglin_conversion_ticks: u16,
    pub warden_anger: u8,
    pub creaking_active: bool,
    pub shulker_peek: u8,
    pub shulker_attach_face: u8,
    pub player_created: bool,
    pub persistent: bool,
    pub villager: Option<Box<VillagerState>>,
}

impl Default for MobBrainState {
    fn default() -> Self {
        Self {
            is_baby: false,
            age_ticks: 0,
            target_entity_id: None,
            anger_ticks: 0,
            anger_target_uuid: None,
            attack_cooldown: 0,
            ranged_cooldown: 0,
            panic_ticks: 0,
            wander_timer: 0,
            wander_dir: [0.0, 0.0],
            cached_path: Vec::new(),
            path_index: 0,
            path_recalc_cooldown: 0,
            home_pos: None,
            tamed_owner: None,
            sitting: false,
            collar_color: 14, // red collar default
            wool_color: 0,    // white wool default
            sheared: false,
            grass_eat_timer: 0,
            egg_lay_timer: 6000,
            creeper_swell: 0,
            creeper_max_swell: 30,
            creeper_powered: false,
            creeper_ignited: false,
            slime_size: 4,
            jump_delay: 10,
            bee_has_nectar: false,
            bee_stung: false,
            bee_hive_pos: None,
            puff_state: 0,
            guardian_beam_ticks: 0,
            piglin_barter_ticks: 0,
            piglin_admiring_item: None,
            hoglin_conversion_ticks: 0,
            warden_anger: 0,
            creaking_active: true,
            shulker_peek: 0,
            shulker_attach_face: 0,
            player_created: false,
            persistent: false,
            villager: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemEntityState {
    pub item: VanillaItemId,
    pub count: u8,
    pub pickup_delay: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XpOrbState {
    pub value: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FallingBlockState {
    pub block_state: VanillaBlockState,
    pub start_pos: BlockPos,
    pub hurt_entities: bool,
    pub fall_damage_per_distance: f32,
    pub max_fall_damage: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrimedTntState {
    pub fuse: u16,
    pub owner_id: Option<i32>,
    pub block_state: VanillaBlockState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndCrystalState {
    pub beam_target: Option<BlockPos>,
    pub show_bottom: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmorStandState {
    pub small: bool,
    pub show_arms: bool,
    pub no_base_plate: bool,
    pub marker: bool,
    pub poses: [[f32; 3]; 6],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemFrameState {
    pub facing: u8,
    pub item: Option<VanillaItemId>,
    pub count: u8,
    pub rotation: u8,
    pub glowing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AreaEffectCloudState {
    pub extra_effects: Vec<ActiveEffect>,
    pub radius: f32,
    pub duration: u32,
    pub wait_time: u32,
    pub effect_id: u16,
    pub amplifier: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightningBoltState {
    pub life_ticks: u16,
    pub flashes: u8,
    pub visual_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FishingBobberState {
    pub owner_id: i32,
    pub hooked_entity: Option<i32>,
    pub biting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FishingHookState {
    #[default]
    Flying,
    HookedInEntity,
    Bobbing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FishingLootCategory {
    Fish,
    Treasure,
    Junk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenWaterType {
    AboveWater,
    InsideWater,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FishingHookData {
    pub owner_id: i32,
    pub state: FishingHookState,
    pub hooked_entity: Option<i32>,
    pub biting: bool,
    pub open_water: bool,
    pub out_of_water_time: u8,
    pub life: u16,
    pub nibble: u16,
    pub time_until_lured: i32,
    pub time_until_hooked: i32,
    pub fish_angle: f32,
    pub luck: i32,
    pub lure_level: i32,
    pub rng: JavaLcg,
}

impl FishingHookData {
    pub fn new(owner_id: i32, luck: i32, lure_level: i32, seed: i64) -> Self {
        Self {
            owner_id,
            state: FishingHookState::Flying,
            hooked_entity: None,
            biting: false,
            open_water: true,
            out_of_water_time: 0,
            life: 0,
            nibble: 0,
            time_until_lured: 0,
            time_until_hooked: 0,
            fish_angle: 0.0,
            luck: luck.max(0),
            lure_level: lure_level.max(0),
            rng: JavaLcg::new(seed),
        }
    }

    fn next_int_range(&mut self, min: i32, max: i32) -> i32 {
        if min >= max {
            min
        } else {
            min + self.rng.next_int(max - min + 1)
        }
    }

    fn open_water_type_for_block(world: &dyn WorldAccess, pos: BlockPos) -> OpenWaterType {
        let Ok(state) = world.get_block(pos) else {
            return OpenWaterType::Invalid;
        };
        let is_lily_pad = state_to_block(state)
            .and_then(blocks::block_meta)
            .is_some_and(|m| m.name == "lily_pad");
        if blocks::is_air(state) || is_lily_pad {
            return OpenWaterType::AboveWater;
        }
        if let Some((fid, _, falling)) = fluid_at(state)
            && fid == ironleaf_model::FluidId::WATER
            && !falling
            && collision_shapes(state).is_empty()
        {
            return OpenWaterType::InsideWater;
        }
        OpenWaterType::Invalid
    }

    fn open_water_type_for_area(
        world: &dyn WorldAccess,
        center: BlockPos,
        y_offset: i32,
    ) -> OpenWaterType {
        let mut expected: Option<OpenWaterType> = None;
        for dx in -2..=2 {
            for dz in -2..=2 {
                let p = BlockPos {
                    x: center.x + dx,
                    y: center.y + y_offset,
                    z: center.z + dz,
                };
                let t = Self::open_water_type_for_block(world, p);
                match expected {
                    None => expected = Some(t),
                    Some(prev) if prev != t => return OpenWaterType::Invalid,
                    _ => {}
                }
            }
        }
        expected.unwrap_or(OpenWaterType::Invalid)
    }

    /// MC 26.3 `FishingHook.calculateOpenWater`: checks `[-2..=2, -1..=2, -2..=2]`.
    pub fn calculate_open_water(world: &dyn WorldAccess, block_pos: BlockPos) -> bool {
        let mut prev = OpenWaterType::Invalid;
        for y in -1..=2 {
            let layer = Self::open_water_type_for_area(world, block_pos, y);
            match layer {
                OpenWaterType::AboveWater => {
                    if prev == OpenWaterType::Invalid {
                        return false;
                    }
                }
                OpenWaterType::InsideWater => {
                    if prev == OpenWaterType::AboveWater {
                        return false;
                    }
                }
                OpenWaterType::Invalid => return false,
            }
            prev = layer;
        }
        true
    }

    /// Returns `(fish_weight, treasure_weight, junk_weight)` for MC 26.3 `gameplay/fishing`.
    pub fn loot_weights(open_water: bool, luck: f32) -> (u32, u32, u32) {
        let fish = (85.0_f32 - luck).floor().max(0.0) as u32;
        let treasure = if open_water {
            (5.0_f32 + 2.0_f32 * luck).floor().max(0.0) as u32
        } else {
            0
        };
        let junk = (10.0_f32 - 2.0_f32 * luck).floor().max(0.0) as u32;
        (fish, treasure, junk)
    }

    /// Deterministic fishing loot category selection with Luck of the Sea weights.
    pub fn select_loot_category_with_roll(
        open_water: bool,
        luck: f32,
        roll_unit: f32,
    ) -> FishingLootCategory {
        let (fish, treasure, junk) = Self::loot_weights(open_water, luck);
        let total = fish + treasure + junk;
        if total == 0 {
            return FishingLootCategory::Fish;
        }
        let clamped = roll_unit.clamp(0.0, 0.999_999_9);
        let pick = ((clamped * (total as f32)) as u32).min(total - 1);
        if pick < junk {
            FishingLootCategory::Junk
        } else if pick < junk + treasure {
            FishingLootCategory::Treasure
        } else {
            FishingLootCategory::Fish
        }
    }

    pub fn select_loot_category(&mut self, extra_luck: f32) -> FishingLootCategory {
        let total_luck = (self.luck as f32) + extra_luck;
        let roll = self.rng.next_float();
        Self::select_loot_category_with_roll(self.open_water, total_luck, roll)
    }

    fn tick_catching_fish(&mut self, world: &dyn WorldAccess, block_pos: BlockPos) {
        let mut fishing_speed = 1_i32;
        let sky_open = can_see_sky(world, block_pos);
        if self.rng.next_float() < 0.25 && world.is_raining() && sky_open {
            fishing_speed += 1;
        }
        if self.rng.next_float() < 0.5 && !sky_open {
            fishing_speed -= 1;
        }

        if self.nibble > 0 {
            self.nibble -= 1;
            if self.nibble == 0 {
                self.time_until_lured = 0;
                self.time_until_hooked = 0;
                self.biting = false;
            }
        } else if self.time_until_hooked > 0 {
            self.time_until_hooked -= fishing_speed;
            if self.time_until_hooked > 0 {
                let d1 = self.rng.next_float();
                let d2 = self.rng.next_float();
                self.fish_angle += (d1 - d2) * 9.188;
            } else {
                self.nibble = self.next_int_range(20, 40) as u16;
                self.biting = true;
            }
        } else if self.time_until_lured > 0 {
            self.time_until_lured -= fishing_speed;
            if self.time_until_lured <= 0 {
                self.fish_angle = self.rng.next_float() * 360.0;
                self.time_until_hooked = self.next_int_range(20, 80);
            }
        } else {
            let raw = self.next_int_range(100, 600);
            self.time_until_lured = (raw - self.lure_level * 100).max(1);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FishingHookRetrieveOutcome {
    pub pulled_entity: Option<i32>,
    pub caught_category: Option<FishingLootCategory>,
    pub rod_damage: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireworkRocketData {
    pub flight_duration: u8,
    pub star_count: u8,
    pub life: u32,
    pub lifetime: u32,
    pub attached_entity_id: Option<i32>,
    pub shot_at_angle: bool,
    pub owner_id: Option<i32>,
}

impl FireworkRocketData {
    /// MC 26.3 `FireworkRocketEntity` lifetime: `10 * (flight + 1) + rand(0..6) + rand(0..7)`.
    pub fn compute_lifetime(flight_duration: u8, rng: &mut JavaLcg) -> u32 {
        let flight_count = u32::from(flight_duration) + 1;
        10 * flight_count + (rng.next_int(6) as u32) + (rng.next_int(7) as u32)
    }

    pub fn new(flight_duration: u8, star_count: u8, seed: i64) -> Self {
        let mut rng = JavaLcg::new(seed);
        let lifetime = Self::compute_lifetime(flight_duration, &mut rng);
        Self {
            flight_duration,
            star_count,
            life: 0,
            lifetime,
            attached_entity_id: None,
            shot_at_angle: false,
            owner_id: None,
        }
    }

    pub fn new_attached(
        flight_duration: u8,
        star_count: u8,
        attached_entity_id: i32,
        seed: i64,
    ) -> Self {
        let mut d = Self::new(flight_duration, star_count, seed);
        d.attached_entity_id = Some(attached_entity_id);
        d.owner_id = Some(attached_entity_id);
        d
    }

    #[inline]
    pub fn base_explosion_damage(&self) -> f32 {
        firework_base_explosion_damage(self.star_count)
    }
}

/// MC 26.3 `Entity.calculateViewVector(pitch, yaw)` unit look vector.
#[inline]
pub fn look_vector(yaw_deg: f32, pitch_deg: f32) -> [f64; 3] {
    let f = f64::from(pitch_deg) * (std::f64::consts::PI / 180.0);
    let g = -f64::from(yaw_deg) * (std::f64::consts::PI / 180.0);
    let h = g.cos();
    let i = g.sin();
    let j = f.cos();
    let k = f.sin();
    [i * j, -k, h * j]
}

/// MC 26.3 `FireworkRocketEntity` Elytra boost: `v += look * 0.1 + (look * 1.5 - v) * 0.5`.
#[inline]
pub fn apply_elytra_firework_boost(vel: &mut [f64; 3], look: [f64; 3]) {
    vel[0] += look[0] * 0.1 + (look[0] * 1.5 - vel[0]) * 0.5;
    vel[1] += look[1] * 0.1 + (look[1] * 1.5 - vel[1]) * 0.5;
    vel[2] += look[2] * 0.1 + (look[2] * 1.5 - vel[2]) * 0.5;
}

/// MC 26.3 `FireworkRocketEntity` base explosion damage: `5.0 + 2.0 * star_count` when `star_count > 0`.
#[inline]
pub fn firework_base_explosion_damage(star_count: u8) -> f32 {
    if star_count > 0 {
        5.0 + 2.0 * f32::from(star_count)
    } else {
        0.0
    }
}

/// MC 26.3 `FireworkRocketEntity` distance-scaled explosion damage within `5.0` blocks.
#[inline]
pub fn firework_explosion_damage_at_distance(star_count: u8, distance: f64) -> f32 {
    let base = firework_base_explosion_damage(star_count);
    if base <= 0.0 || distance > 5.0 {
        return 0.0;
    }
    let scale = ((5.0 - distance).max(0.0) / 5.0).sqrt() as f32;
    base * scale
}

#[derive(Debug, Clone, PartialEq)]
pub enum EntityKindState {
    Player {
        crouching: bool,
        sprinting: bool,
        fall_flying: bool,
        held_item: Option<VanillaItemId>,
        wearing_gold_armor: bool,
    },
    Mob(Box<MobBrainState>),
    Mount(Box<MountState>),
    Boat(BoatState),
    Minecart(MinecartState),
    Projectile(ProjectileState),
    Item(ItemEntityState),
    XpOrb(XpOrbState),
    FallingBlock(FallingBlockState),
    PrimedTnt(PrimedTntState),
    EndCrystal(EndCrystalState),
    ArmorStand(Box<ArmorStandState>),
    ItemFrame(ItemFrameState),
    AreaEffectCloud(AreaEffectCloudState),
    LightningBolt(LightningBoltState),
    FishingBobber(FishingBobberState),
    GenericMisc,
}

// ---------------------------------------------------------------------------
// EntityInstance & AABB Collision / Physics
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntityAabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl EntityAabb {
    #[inline]
    pub fn from_pos_size(pos: [f64; 3], width: f64, height: f64) -> Self {
        let hw = width * 0.5;
        Self {
            min: [pos[0] - hw, pos[1], pos[2] - hw],
            max: [pos[0] + hw, pos[1] + height, pos[2] + hw],
        }
    }

    #[inline]
    pub fn intersects(&self, other: &Self) -> bool {
        self.min[0] < other.max[0]
            && self.max[0] > other.min[0]
            && self.min[1] < other.max[1]
            && self.max[1] > other.min[1]
            && self.min[2] < other.max[2]
            && self.max[2] > other.min[2]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EntityInstance {
    pub id: i32,
    pub uuid: [u8; 16],
    pub type_id: EntityTypeId,
    pub dimension: DimensionId,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
    pub in_water: bool,
    pub in_lava: bool,
    pub health: f32,
    pub max_health: f32,
    pub air_ticks: i32,
    pub fire_ticks: i16,
    pub frozen_ticks: i32,
    pub invulnerable_ticks: u16,
    /// The player host applies armor, absorption and death protection once.
    /// Keep the untruncated hit separate from health changes due to healing.
    pub pending_player_hit: Option<(f32, DamageKind)>,
    pub fall_distance: f32,
    pub age_ticks: u32,
    pub no_gravity: bool,
    pub silent: bool,
    pub removed: bool,
    pub riding_entity_id: Option<i32>,
    pub passenger_ids: Vec<i32>,
    pub pose: EntityPose,
    pub custom_name: Option<String>,
    pub data: EntityData,
    pub kind: EntityKindState,
}

impl EntityInstance {
    pub fn new(
        id: i32,
        uuid: [u8; 16],
        type_id: EntityTypeId,
        dimension: DimensionId,
        pos: [f64; 3],
    ) -> Self {
        let meta = type_id.meta();
        let max_health = meta.and_then(|m| m.max_health).unwrap_or(0.0);
        let kind = default_kind_state(type_id);
        let mut data = EntityData::new();
        data.set(data_idx::SHARED_FLAGS, EntityDataValue::Byte(0));
        data.set(
            data_idx::AIR_SUPPLY,
            EntityDataValue::Int(DEFAULT_AIR_SUPPLY),
        );
        data.set(
            data_idx::CUSTOM_NAME,
            EntityDataValue::OptionalComponent(None),
        );
        data.set(
            data_idx::CUSTOM_NAME_VISIBLE,
            EntityDataValue::Boolean(false),
        );
        data.set(data_idx::SILENT, EntityDataValue::Boolean(false));
        data.set(data_idx::NO_GRAVITY, EntityDataValue::Boolean(false));
        data.set(data_idx::POSE, EntityDataValue::Pose(EntityPose::Standing));
        data.set(data_idx::TICKS_FROZEN, EntityDataValue::Int(0));
        if max_health > 0.0 || type_id == EntityTypeId::ARMOR_STAND {
            data.living = true;
            data.set(data_idx::LIVING_FLAGS, EntityDataValue::Byte(0));
            data.set_health(if max_health > 0.0 { max_health } else { 20.0 });
            data.set(
                data_idx::EFFECT_PARTICLES,
                EntityDataValue::Particles(Vec::new()),
            );
            data.set(data_idx::EFFECT_AMBIENCE, EntityDataValue::Boolean(false));
            data.set(data_idx::ARROW_COUNT, EntityDataValue::Int(0));
            data.set(data_idx::STINGER_COUNT, EntityDataValue::Int(0));
            data.set(
                data_idx::SLEEPING_POS,
                EntityDataValue::OptionalBlockPos(None),
            );
        }
        data.define_specific(type_id, &kind);
        let mut entity = Self {
            id,
            uuid,
            type_id,
            dimension,
            pos,
            vel: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            head_yaw: 0.0,
            on_ground: false,
            horizontal_collision: false,
            vertical_collision: false,
            in_water: false,
            in_lava: false,
            health: max_health,
            max_health,
            air_ticks: DEFAULT_AIR_SUPPLY,
            fire_ticks: 0,
            frozen_ticks: 0,
            invulnerable_ticks: 0,
            pending_player_hit: None,
            fall_distance: 0.0,
            age_ticks: 0,
            no_gravity: false,
            silent: false,
            removed: false,
            riding_entity_id: None,
            passenger_ids: Vec::new(),
            pose: EntityPose::Standing,
            custom_name: None,
            data,
            kind,
        };
        entity.sync_spawn_metadata();
        entity
    }

    /// Project both new and restored entities before their first simulation tick.
    pub fn sync_spawn_metadata(&mut self) {
        // Wandering traders share trading state, but lack the profession slots.
        if self.type_id == EntityTypeId::VILLAGER
            && let EntityKindState::Mob(brain) = &self.kind
            && let Some(v) = &brain.villager
        {
            self.data
                .set_villager_data(v.biome_type, v.profession, v.level);
        }
        self.sync_kind_metadata();
    }

    #[inline]
    pub fn meta(&self) -> &'static EntityTypeMeta {
        self.type_id
            .meta()
            .unwrap_or(&ENTITIES[EntityTypeId::PIG.0 as usize])
    }

    pub(crate) fn walks_on_land(&self) -> bool {
        let meta = self.meta();
        meta.mob
            && !meta.is_aquatic
            && meta.flying_speed == 0.0
            && !self.no_gravity
            && !matches!(
                self.type_id,
                EntityTypeId::BAT
                    | EntityTypeId::ENDER_DRAGON
                    | EntityTypeId::STRIDER
                    | EntityTypeId::FROG
                    | EntityTypeId::AXOLOTL
            )
    }

    // An absent chunk is not an air column. Saved mobs can outlive the
    // loaded terrain, especially during a restart or a long-distance trip.
    pub(crate) fn can_tick(&self, world: &dyn WorldAccess) -> bool {
        if !matches!(
            self.kind,
            EntityKindState::Mob(_) | EntityKindState::Mount(_)
        ) {
            return true;
        }
        let geom = world.geometry();
        world.is_mob_ticking(BlockPos {
            x: self.pos[0].floor() as i32,
            y: (self.pos[1].floor() as i32).clamp(geom.min_y, geom.max_y() - 1),
            z: self.pos[2].floor() as i32,
        })
    }

    #[inline]
    pub fn dimensions(&self) -> (f64, f64) {
        let (width, height, _) = self.body_geometry();
        (width, height)
    }

    fn body_geometry(&self) -> (f64, f64, f64) {
        use EntityPose::*;
        let t = self.type_id;
        if self.pose == Sleeping && (self.max_health > 0.0 || t == EntityTypeId::PLAYER) {
            return (0.2, 0.2, 0.2);
        }
        if t == EntityTypeId::PLAYER {
            return match self.pose {
                Crouching => (0.6, 1.5, 1.27),
                Swimming | FallFlying | SpinAttack => (0.6, 0.6, 0.4),
                Sleeping | Dying => (0.2, 0.2, 0.2),
                _ => (0.6, 1.8, 1.62),
            };
        }
        let m = self.meta();
        let (mut w, mut h, mut eye) = (
            f64::from(m.width),
            f64::from(m.height),
            f64::from(m.eye_height),
        );
        match (t, self.pose) {
            (EntityTypeId::WARDEN, Digging | Emerging) => {
                h = 1.0;
                eye = 0.85;
            }
            (EntityTypeId::SNIFFER, Digging) => {
                h -= 0.4;
                eye -= 0.4;
            }
            (EntityTypeId::CAMEL | EntityTypeId::CAMEL_HUSK, Sitting) => {
                h -= 1.43;
                eye -= 1.43;
            }
            (EntityTypeId::GOAT, LongJumping) => {
                w *= 0.7;
                h *= 0.7;
                eye *= 0.7;
            }
            (EntityTypeId::FROG, LongJumping) => {
                w *= 0.7;
                h *= 0.7;
                eye *= 0.7;
            }
            (EntityTypeId::BREEZE, Sliding) => {
                h = 0.8;
                eye = 0.68;
            }
            _ => {}
        }
        if let EntityKindState::Mob(b) = &self.kind {
            if matches!(t, EntityTypeId::SLIME | EntityTypeId::MAGMA_CUBE) {
                let side = 0.52 * f64::from(b.slime_size.max(1));
                return (side, side, side * 0.625);
            }
            if t == EntityTypeId::PUFFERFISH {
                let scale = match b.puff_state {
                    0 => 0.5,
                    1 => 0.7,
                    _ => 1.0,
                };
                return (w * scale, h * scale, eye * scale);
            }
        }
        let baby = match &self.kind {
            EntityKindState::Mob(b) => b.is_baby,
            EntityKindState::Mount(_) => matches!(
                self.data.get(data_idx::AGEABLE_BABY),
                Some(EntityDataValue::Boolean(true))
            ),
            _ => false,
        };
        if baby {
            let scale = if t == EntityTypeId::TURTLE { 0.3 } else { 0.5 };
            eye = match t {
                EntityTypeId::ZOMBIE
                | EntityTypeId::HUSK
                | EntityTypeId::DROWNED
                | EntityTypeId::ZOMBIE_VILLAGER
                | EntityTypeId::ZOMBIFIED_PIGLIN => 0.93,
                EntityTypeId::PIGLIN => 0.97,
                EntityTypeId::VILLAGER => 0.81,
                _ => eye * scale,
            };
            return (w * scale, h * scale, eye);
        }
        (w, h, eye)
    }

    pub fn is_hard_collider(&self) -> bool {
        !self.removed
            && (self.type_id == EntityTypeId::SHULKER
                || matches!(self.kind, EntityKindState::Boat(_)))
    }

    #[inline]
    pub fn aabb(&self) -> EntityAabb {
        let (w, h) = self.dimensions();
        let mut bounds = EntityAabb::from_pos_size(self.pos, w, h);
        if self.type_id == EntityTypeId::SHULKER
            && let EntityKindState::Mob(b) = &self.kind
        {
            let extension = (1.0
                - (f64::from(b.shulker_peek.min(100)) * std::f64::consts::PI / 100.0).cos())
                * 0.5;
            let axis = [1, 1, 2, 2, 0, 0][usize::from(b.shulker_attach_face.min(5))];
            if b.shulker_attach_face % 2 == 0 {
                bounds.max[axis] += extension;
            } else {
                bounds.min[axis] -= extension;
            }
        }
        bounds
    }

    #[inline]
    pub fn eye_pos(&self) -> [f64; 3] {
        [
            self.pos[0],
            self.pos[1] + self.body_geometry().2,
            self.pos[2],
        ]
    }

    #[inline]
    pub fn is_alive(&self) -> bool {
        !self.removed && (self.max_health <= 0.0 || self.health > 0.0)
    }

    pub fn apply_damage(
        &mut self,
        amount: f32,
        attacker_pos: Option<[f64; 3]>,
        world_tick: u64,
    ) -> f32 {
        self.apply_damage_kind(amount, attacker_pos, world_tick, DamageKind::Generic)
    }

    pub(crate) fn apply_damage_kind(
        &mut self,
        amount: f32,
        attacker_pos: Option<[f64; 3]>,
        world_tick: u64,
        kind: DamageKind,
    ) -> f32 {
        if self.removed || self.max_health <= 0.0 || self.health <= 0.0 || !amount.is_finite() {
            return 0.0;
        }
        if self.invulnerable_ticks > 0 {
            return 0.0;
        }
        let applied = amount.max(0.0);
        if self.type_id == EntityTypeId::PLAYER && applied > 0.0 {
            self.pending_player_hit = Some((applied, kind));
        }
        self.health = (self.health - applied).max(0.0);
        self.invulnerable_ticks = DEFAULT_IFRAME_TICKS;
        self.data.set_health(self.health);
        if let Some(src) = attacker_pos {
            let dx = self.pos[0] - src[0];
            let dz = self.pos[2] - src[2];
            let dist_sq = dx * dx + dz * dz;
            let (nx, nz) = if dist_sq > 1.0e-8 {
                let inv = 1.0 / dist_sq.sqrt();
                (dx * inv, dz * inv)
            } else {
                (1.0, 0.0)
            };
            self.vel[0] = self.vel[0] * 0.5 + nx * 0.4;
            self.vel[1] = (self.vel[1] * 0.5 + 0.36).min(0.4);
            self.vel[2] = self.vel[2] * 0.5 + nz * 0.4;
            self.on_ground = false;
        }
        let is_non_monster = !matches!(self.meta().category, EntityCategory::Monster);
        if let EntityKindState::Mob(ref mut brain) = self.kind
            && is_non_monster
            && self.health > 0.0
        {
            brain.panic_ticks = 60;
        }
        let _ = world_tick;
        applied
    }
}

pub fn default_kind_state(type_id: EntityTypeId) -> EntityKindState {
    if type_id == EntityTypeId::PLAYER {
        return EntityKindState::Player {
            crouching: false,
            sprinting: false,
            fall_flying: false,
            held_item: None,
            wearing_gold_armor: false,
        };
    }
    if let Some((wood, has_chest)) = BoatWoodType::from_entity_type(type_id) {
        return EntityKindState::Boat(BoatState::new(wood, has_chest));
    }
    match type_id {
        EntityTypeId::HORSE
        | EntityTypeId::DONKEY
        | EntityTypeId::MULE
        | EntityTypeId::CAMEL
        | EntityTypeId::CAMEL_HUSK
        | EntityTypeId::SKELETON_HORSE
        | EntityTypeId::ZOMBIE_HORSE
        | EntityTypeId::LLAMA
        | EntityTypeId::TRADER_LLAMA
        | EntityTypeId::STRIDER => EntityKindState::Mount(Box::new(MountState::for_type(type_id))),
        EntityTypeId::MINECART => EntityKindState::Minecart(MinecartState {
            kind: MinecartKind::Rideable,
            custom_block: None,
            custom_offset: 6,
            tnt_fuse: -1,
            fuel_ticks: 0,
            chest_slots: None,
        }),
        EntityTypeId::CHEST_MINECART => EntityKindState::Minecart(MinecartState {
            kind: MinecartKind::Chest,
            custom_block: None,
            custom_offset: 6,
            tnt_fuse: -1,
            fuel_ticks: 0,
            chest_slots: Some(Box::new([None; 27])),
        }),
        EntityTypeId::FURNACE_MINECART => EntityKindState::Minecart(MinecartState {
            kind: MinecartKind::Furnace,
            custom_block: None,
            custom_offset: 6,
            tnt_fuse: -1,
            fuel_ticks: 0,
            chest_slots: None,
        }),
        EntityTypeId::TNT_MINECART => EntityKindState::Minecart(MinecartState {
            kind: MinecartKind::Tnt,
            custom_block: None,
            custom_offset: 6,
            tnt_fuse: -1,
            fuel_ticks: 0,
            chest_slots: None,
        }),
        EntityTypeId::HOPPER_MINECART => EntityKindState::Minecart(MinecartState {
            kind: MinecartKind::Hopper,
            custom_block: None,
            custom_offset: 6,
            tnt_fuse: -1,
            fuel_ticks: 0,
            chest_slots: Some(Box::new([None; 27])),
        }),
        EntityTypeId::SPAWNER_MINECART => EntityKindState::Minecart(MinecartState {
            kind: MinecartKind::Spawner,
            custom_block: None,
            custom_offset: 6,
            tnt_fuse: -1,
            fuel_ticks: 0,
            chest_slots: None,
        }),
        EntityTypeId::COMMAND_BLOCK_MINECART => EntityKindState::Minecart(MinecartState {
            kind: MinecartKind::CommandBlock,
            custom_block: None,
            custom_offset: 6,
            tnt_fuse: -1,
            fuel_ticks: 0,
            chest_slots: None,
        }),
        EntityTypeId::ARROW
        | EntityTypeId::SPECTRAL_ARROW
        | EntityTypeId::TRIDENT
        | EntityTypeId::SNOWBALL
        | EntityTypeId::EGG
        | EntityTypeId::ENDER_PEARL
        | EntityTypeId::SPLASH_POTION
        | EntityTypeId::LINGERING_POTION
        | EntityTypeId::EXPERIENCE_BOTTLE
        | EntityTypeId::FIREBALL
        | EntityTypeId::SMALL_FIREBALL
        | EntityTypeId::DRAGON_FIREBALL
        | EntityTypeId::WITHER_SKULL
        | EntityTypeId::SHULKER_BULLET
        | EntityTypeId::LLAMA_SPIT
        | EntityTypeId::WIND_CHARGE
        | EntityTypeId::BREEZE_WIND_CHARGE
        | EntityTypeId::FIREWORK_ROCKET => {
            let kind = match type_id {
                EntityTypeId::SPECTRAL_ARROW => ProjectileKind::SpectralArrow,
                EntityTypeId::TRIDENT => ProjectileKind::Trident,
                EntityTypeId::SNOWBALL => ProjectileKind::Snowball,
                EntityTypeId::EGG => ProjectileKind::Egg,
                EntityTypeId::ENDER_PEARL => ProjectileKind::EnderPearl,
                EntityTypeId::SPLASH_POTION | EntityTypeId::LINGERING_POTION => {
                    ProjectileKind::Potion
                }
                EntityTypeId::EXPERIENCE_BOTTLE => ProjectileKind::ExperienceBottle,
                EntityTypeId::FIREBALL => ProjectileKind::Fireball,
                EntityTypeId::SMALL_FIREBALL => ProjectileKind::SmallFireball,
                EntityTypeId::DRAGON_FIREBALL => ProjectileKind::DragonFireball,
                EntityTypeId::WITHER_SKULL => ProjectileKind::WitherSkull,
                EntityTypeId::SHULKER_BULLET => ProjectileKind::ShulkerBullet,
                EntityTypeId::LLAMA_SPIT => ProjectileKind::LlamaSpit,
                EntityTypeId::WIND_CHARGE => ProjectileKind::WindCharge,
                EntityTypeId::BREEZE_WIND_CHARGE => ProjectileKind::BreezeWindCharge,
                EntityTypeId::FIREWORK_ROCKET => ProjectileKind::FireworkRocket,
                _ => ProjectileKind::Arrow,
            };
            EntityKindState::Projectile(ProjectileState {
                extra_effects: Vec::new(),
                kind,
                owner_id: None,
                target_id: None,
                base_damage: 2.0,
                pierce_level: 0,
                loyalty: 0,
                impaling: 0,
                channeling: false,
                in_ground: false,
                pickup_allowed: matches!(kind, ProjectileKind::Arrow | ProjectileKind::Trident),
                crit: false,
                potion_effect_id: None,
                effect_duration_ticks: 0,
                effect_amplifier: 0,
                explosion_power: if matches!(
                    kind,
                    ProjectileKind::Fireball | ProjectileKind::WitherSkull
                ) {
                    1.0
                } else {
                    0.0
                },
                shake_ticks: 0,
            })
        }
        EntityTypeId::ITEM => EntityKindState::Item(ItemEntityState {
            item: VanillaItemId::AIR,
            count: 1,
            pickup_delay: 10,
        }),
        EntityTypeId::EXPERIENCE_ORB => EntityKindState::XpOrb(XpOrbState { value: 1 }),
        EntityTypeId::FALLING_BLOCK => EntityKindState::FallingBlock(FallingBlockState {
            block_state: VanillaBlockState::AIR,
            start_pos: BlockPos { x: 0, y: 0, z: 0 },
            hurt_entities: false,
            fall_damage_per_distance: 2.0,
            max_fall_damage: 40,
        }),
        EntityTypeId::TNT => EntityKindState::PrimedTnt(PrimedTntState {
            fuse: 80,
            owner_id: None,
            block_state: VanillaBlockState::AIR,
        }),
        EntityTypeId::END_CRYSTAL => EntityKindState::EndCrystal(EndCrystalState {
            beam_target: None,
            show_bottom: true,
        }),
        EntityTypeId::ARMOR_STAND => EntityKindState::ArmorStand(Box::new(ArmorStandState {
            small: false,
            show_arms: false,
            no_base_plate: false,
            marker: false,
            poses: metadata::stand_poses(),
        })),
        EntityTypeId::ITEM_FRAME | EntityTypeId::GLOW_ITEM_FRAME => {
            EntityKindState::ItemFrame(ItemFrameState {
                facing: 0,
                item: None,
                count: 0,
                rotation: 0,
                glowing: type_id == EntityTypeId::GLOW_ITEM_FRAME,
            })
        }
        EntityTypeId::AREA_EFFECT_CLOUD => EntityKindState::AreaEffectCloud(AreaEffectCloudState {
            extra_effects: Vec::new(),
            radius: 3.0,
            duration: 600,
            wait_time: 10,
            effect_id: 0,
            amplifier: 0,
        }),
        EntityTypeId::LIGHTNING_BOLT => EntityKindState::LightningBolt(LightningBoltState {
            life_ticks: 2,
            flashes: 3,
            visual_only: false,
        }),
        EntityTypeId::FISHING_BOBBER => EntityKindState::FishingBobber(FishingBobberState {
            owner_id: 0,
            hooked_entity: None,
            biting: false,
        }),
        EntityTypeId::VILLAGER => EntityKindState::Mob(Box::new(MobBrainState {
            villager: Some(Box::new(VillagerState::new(
                VillagerBiomeType::Plains,
                VillagerProfession::None,
            ))),
            ..MobBrainState::default()
        })),
        EntityTypeId::WANDERING_TRADER => EntityKindState::Mob(Box::new(MobBrainState {
            villager: Some(Box::new(VillagerState::new_wandering_trader())),
            ..MobBrainState::default()
        })),
        _ if type_id.meta().is_some_and(|m| m.mob) => EntityKindState::Mob(Box::default()),
        _ => EntityKindState::GenericMisc,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicsStepOutcome {
    pub moved: bool,
    pub landed: bool,
    pub fall_damage: f32,
    pub fire_damage: f32,
    pub drown_damage: f32,
    pub died: bool,
}

fn collect_block_colliders(
    world: &dyn WorldAccess,
    aabb: &EntityAabb,
    out: &mut Vec<EntityAabb>,
) -> bool {
    out.clear();
    if (0..3).any(|i| {
        !aabb.min[i].is_finite()
            || !aabb.max[i].is_finite()
            || aabb.min[i].abs() > 31_000_000.0
            || aabb.max[i].abs() > 31_000_000.0
            || aabb.max[i] - aabb.min[i] > 64.0
    }) {
        return false;
    }
    // Include protruding shapes (e.g. fences and extended pistons) without
    // scanning a full extra layer in all six directions for every entity.
    let min_x = (aabb.min[0] - 0.25).floor() as i32;
    let max_x = (aabb.max[0] + 0.25).floor() as i32;
    let min_y = (aabb.min[1] - 0.5).floor() as i32;
    let max_y = (aabb.max[1] + 0.25).floor() as i32;
    let min_z = (aabb.min[2] - 0.25).floor() as i32;
    let max_z = (aabb.max[2] + 0.25).floor() as i32;
    if (max_x - min_x + 1) * (max_y - min_y + 1) * (max_z - min_z + 1) > 32768 {
        return false;
    }
    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                let pos = BlockPos { x, y, z };
                let state = match world.get_block(pos) {
                    Ok(s) => s,
                    Err(_) => return false,
                };
                if !blocks_motion(state) {
                    continue;
                }
                let shapes = collision_shapes(state);
                for &idx in shapes {
                    if let Some(box_def) = shape_box(idx) {
                        let collider = EntityAabb {
                            min: [
                                f64::from(x) + f64::from(box_def.min[0]),
                                f64::from(y) + f64::from(box_def.min[1]),
                                f64::from(z) + f64::from(box_def.min[2]),
                            ],
                            max: [
                                f64::from(x) + f64::from(box_def.max[0]),
                                f64::from(y) + f64::from(box_def.max[1]),
                                f64::from(z) + f64::from(box_def.max[2]),
                            ],
                        };
                        if collider.intersects(aabb) {
                            out.push(collider);
                        }
                    }
                }
            }
        }
    }
    true
}

fn clip_axis(aabb: &EntityAabb, colliders: &[EntityAabb], axis: usize, mut delta: f64) -> f64 {
    if delta.abs() <= 1.0e-9 {
        return 0.0;
    }
    let other1 = (axis + 1) % 3;
    let other2 = (axis + 2) % 3;
    for c in colliders {
        if aabb.max[other1] <= c.min[other1] + 1.0e-7
            || aabb.min[other1] >= c.max[other1] - 1.0e-7
            || aabb.max[other2] <= c.min[other2] + 1.0e-7
            || aabb.min[other2] >= c.max[other2] - 1.0e-7
        {
            continue;
        }
        if delta > 0.0 && aabb.max[axis] <= c.min[axis] + 1.0e-7 {
            let gap = c.min[axis] - aabb.max[axis];
            if gap < delta {
                delta = gap.max(0.0);
            }
        } else if delta < 0.0 && aabb.min[axis] >= c.max[axis] - 1.0e-7 {
            let gap = c.max[axis] - aabb.min[axis];
            if gap > delta {
                delta = gap.min(0.0);
            }
        }
    }
    delta
}

pub(crate) fn axis_step_order(delta: [f64; 3]) -> [usize; 3] {
    if delta[0].abs() < delta[2].abs() {
        [1, 2, 0]
    } else {
        [1, 0, 2]
    }
}

fn collect_candidate_step_up_heights(
    bounds: &EntityAabb,
    colliders: &[EntityAabb],
    limit: f64,
) -> Vec<f64> {
    let mut heights: Vec<_> = colliders
        .iter()
        .flat_map(|b| [b.min[1], b.max[1]])
        .map(|y| y - bounds.min[1])
        .filter(|&y| y > 1e-7 && y <= limit + 1e-7)
        .collect();
    heights.sort_unstable_by(f64::total_cmp);
    heights.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    heights
}

#[derive(Clone, Copy)]
pub(crate) struct HardCollider {
    id: i32,
    dim: DimensionId,
    bounds: EntityAabb,
}

pub(crate) fn hard_colliders(
    shard: &EntityShardManager,
    world: &dyn WorldAccess,
) -> Vec<HardCollider> {
    shard
        .entities()
        .iter()
        .filter(|e| e.is_hard_collider() && e.can_tick(world))
        .map(|e| HardCollider {
            id: e.id,
            dim: e.dimension,
            bounds: e.aabb(),
        })
        .collect()
}

fn move_with_collision(
    pos: [f64; 3],
    vel: [f64; 3],
    width: f64,
    height: f64,
    step_height: f64,
    world: &dyn WorldAccess,
    obstacles: Option<(&EntityInstance, &[HardCollider])>,
) -> ([f64; 3], [f64; 3], bool, bool, bool) {
    let start_aabb = EntityAabb::from_pos_size(pos, width, height);
    let sweep = EntityAabb {
        min: [
            start_aabb.min[0] + vel[0].min(0.0) - 0.1,
            start_aabb.min[1] + vel[1].min(0.0) - 0.1,
            start_aabb.min[2] + vel[2].min(0.0) - 0.1,
        ],
        max: [
            start_aabb.max[0] + vel[0].max(0.0) + 0.1,
            start_aabb.max[1] + vel[1].max(0.0) + step_height + 0.1,
            start_aabb.max[2] + vel[2].max(0.0) + 0.1,
        ],
    };
    let mut colliders = Vec::new();
    if !collect_block_colliders(world, &sweep, &mut colliders) {
        return (pos, [0.0; 3], false, false, false);
    }

    if let Some((mover, hard)) = obstacles {
        colliders.extend(
            hard.iter()
                .filter(|c| {
                    c.id != mover.id
                        && c.dim == mover.dimension
                        && Some(c.id) != mover.riding_entity_id
                        && !mover.passenger_ids.contains(&c.id)
                        && c.bounds.intersects(&sweep)
                })
                .map(|c| c.bounds),
        );
    }
    let [min, max] = world.world_border();
    for (i, axis) in [0, 2].into_iter().enumerate() {
        if sweep.min[axis] < min[i] {
            let mut wall = sweep;
            wall.max[axis] = min[i];
            colliders.push(wall);
        }
        if sweep.max[axis] > max[i] {
            let mut wall = sweep;
            wall.min[axis] = max[i];
            colliders.push(wall);
        }
    }
    let resolve = |mut body: EntityAabb, delta: [f64; 3]| {
        let mut applied = [0.0; 3];
        for axis in axis_step_order(delta) {
            let d = clip_axis(&body, &colliders, axis, delta[axis]);
            body.min[axis] += d;
            body.max[axis] += d;
            applied[axis] = d;
        }
        (body, applied)
    };
    let (mut final_aabb, mut applied) = resolve(start_aabb, vel);
    let [dx, dy, dz] = applied;
    let landed = vel[1] < 0.0 && dy > vel[1] + 1e-7;
    let grounded = vel[1] == 0.0 && clip_axis(&start_aabb, &colliders, 1, -1e-5) > -1e-5;
    // A paddling animal has no ground contact. Allow it to climb a
    // shoreline only when the collision solver finds a clear step.
    let paddling = obstacles.is_some_and(|(e, _)| e.in_water && e.walks_on_land());
    if step_height > 0.0 && (landed || grounded || paddling) && (dx != vel[0] || dz != vel[2]) {
        let mut base = start_aabb;
        base.min[1] += dy;
        base.max[1] += dy;
        for rise in collect_candidate_step_up_heights(&base, &colliders, step_height) {
            let (candidate, [x, y, z]) = resolve(base, [vel[0], rise, vel[2]]);
            if y + 1e-7 >= rise && x * x + z * z > dx * dx + dz * dz + 1e-10 {
                final_aabb = candidate;
                applied = [x, dy + y, z];
                break;
            }
        }
    }
    let [final_dx, final_dy, final_dz] = applied;
    let next_pos = [
        (final_aabb.min[0] + final_aabb.max[0]) * 0.5,
        final_aabb.min[1],
        (final_aabb.min[2] + final_aabb.max[2]) * 0.5,
    ];
    let horiz_col = (final_dx - vel[0]).abs() > 1.0e-6 || (final_dz - vel[2]).abs() > 1.0e-6;
    let vert_col = (final_dy - vel[1]).abs() > 1.0e-6;
    let on_ground = vert_col && vel[1] <= 0.0;
    let mut next_vel = vel;
    if (final_dx - vel[0]).abs() > 1.0e-6 {
        next_vel[0] = 0.0;
    }
    if vert_col {
        next_vel[1] = 0.0;
    }
    if (final_dz - vel[2]).abs() > 1.0e-6 {
        next_vel[2] = 0.0;
    }
    (next_pos, next_vel, on_ground, horiz_col, vert_col)
}

/// Computes MC 26.3 `AbstractBoat.Status` (`IN_WATER`, `UNDER_WATER`, `UNDER_FLOWING_WATER`,
/// `ON_LAND`, `IN_AIR`), `water_level`, and `land_friction`.
pub fn compute_boat_status(
    entity: &EntityInstance,
    world: &dyn WorldAccess,
) -> (BoatStatus, f64, f32) {
    let aabb = entity.aabb();
    let max_y_probe = aabb.max[1] + 0.001;
    let x0 = aabb.min[0].floor() as i32;
    let x1 = aabb.max[0].ceil() as i32;
    let y0_under = aabb.max[1].floor() as i32;
    let y1_under = max_y_probe.ceil() as i32;
    let z0 = aabb.min[2].floor() as i32;
    let z1 = aabb.max[2].ceil() as i32;
    let mut under_water = false;
    for x in x0..x1 {
        for y in y0_under..y1_under {
            for z in z0..z1 {
                let st = world
                    .get_block(BlockPos { x, y, z })
                    .unwrap_or(VanillaBlockState::AIR);
                if let Some((fid, lvl, _)) = fluid_at(st)
                    && fid.is_water()
                {
                    let h = f64::from(y) + f64::from(lvl) / 9.0;
                    if max_y_probe < h {
                        if !fid.is_still() {
                            return (BoatStatus::UnderFlowingWater, h, 0.0);
                        }
                        under_water = true;
                    }
                }
            }
        }
    }
    if under_water {
        return (BoatStatus::UnderWater, aabb.max[1] + 1.0, 0.0);
    }

    let y0_in = aabb.min[1].floor() as i32;
    let y1_in = (aabb.min[1] + 0.001).ceil() as i32;
    let mut in_water = false;
    let mut water_level = f64::MIN;
    for x in x0..x1 {
        for y in y0_in..y1_in {
            for z in z0..z1 {
                let st = world
                    .get_block(BlockPos { x, y, z })
                    .unwrap_or(VanillaBlockState::AIR);
                if let Some((fid, lvl, _)) = fluid_at(st)
                    && fid.is_water()
                {
                    let h = f64::from(y) + f64::from(lvl) / 9.0;
                    water_level = water_level.max(h);
                    if aabb.min[1] < h {
                        in_water = true;
                    }
                }
            }
        }
    }
    if in_water {
        return (BoatStatus::InWater, water_level, 0.0);
    }

    let gy = (aabb.min[1] - 0.001).floor() as i32;
    let mut friction_sum = 0.0_f32;
    let mut friction_count = 0_u32;
    for x in x0..x1 {
        for z in z0..z1 {
            let st = world
                .get_block(BlockPos { x, y: gy, z })
                .unwrap_or(VanillaBlockState::AIR);
            if blocks_motion(st) {
                friction_sum += slipperiness(st);
                friction_count += 1;
            }
        }
    }
    if friction_count > 0 {
        return (
            BoatStatus::OnLand,
            0.0,
            friction_sum / (friction_count as f32),
        );
    }
    (BoatStatus::InAir, 0.0, 0.0)
}

/// Applies MC 26.3 `AbstractBoat.floatBoat()` buoyancy and friction. Returns the updated `BoatStatus`.
pub fn float_boat_with_status(
    entity: &mut EntityInstance,
    world: &dyn WorldAccess,
    old_status: BoatStatus,
) -> BoatStatus {
    let (_, bb_height) = entity.dimensions();
    let (mut status, water_level, mut land_friction) = compute_boat_status(entity, world);
    let mut vspeed = if entity.no_gravity {
        0.0
    } else {
        -VEHICLE_GRAVITY
    };
    let mut buoyancy = 0.0_f64;
    let inv_friction: f64;

    if old_status == BoatStatus::InAir
        && status != BoatStatus::InAir
        && status != BoatStatus::OnLand
    {
        let [x, y, z] = entity.pos.map(|c| c.floor() as i32);
        let mut level = water_level;
        for dy in 0..=16 {
            let cell = BlockPos {
                x,
                y: y.saturating_add(dy),
                z,
            };
            let Some((water, amount, _)) = world.get_block(cell).ok().and_then(fluid_at) else {
                break;
            };
            if !water.is_water() {
                break;
            }
            level = f64::from(cell.y) + f64::from(amount) / 9.0;
        }
        let target_y = level - bb_height + 0.101;
        entity.pos[1] = target_y;
        entity.vel[1] = 0.0;
        status = BoatStatus::InWater;
    } else {
        match status {
            BoatStatus::InWater => {
                buoyancy = (water_level - entity.pos[1]) / bb_height.max(1.0e-4);
                inv_friction = 0.9;
            }
            BoatStatus::UnderFlowingWater => {
                vspeed = -7.0e-4;
                inv_friction = 0.9;
            }
            BoatStatus::UnderWater => {
                buoyancy = 0.01;
                inv_friction = 0.45;
            }
            BoatStatus::InAir => {
                inv_friction = 0.9;
            }
            BoatStatus::OnLand => {
                if !entity.passenger_ids.is_empty() {
                    land_friction /= 2.0;
                }
                inv_friction = f64::from(land_friction);
            }
        }
        entity.vel[0] *= inv_friction;
        entity.vel[2] *= inv_friction;
        entity.vel[1] += vspeed;
        if let EntityKindState::Boat(ref mut b) = entity.kind {
            b.delta_rotation *= inv_friction as f32;
        }
        if buoyancy > 0.0 {
            entity.vel[1] = (entity.vel[1] + buoyancy * (VEHICLE_GRAVITY / 0.65)) * 0.75;
        }
    }
    status
}

/// Step one entity's physics, fluid buoyancy, collision, fall damage, fire, and drowning.
pub fn step_entity_physics(
    entity: &mut EntityInstance,
    world: &dyn WorldAccess,
    events: &mut dyn EntityWorldAccess,
) -> PhysicsStepOutcome {
    let default_old = if entity.in_water {
        BoatStatus::InWater
    } else if entity.on_ground {
        BoatStatus::OnLand
    } else {
        BoatStatus::InAir
    };
    step_entity_physics_inner(entity, world, events, default_old, &[], |_, _| {}).0
}

pub(crate) fn step_entity_physics_inner(
    entity: &mut EntityInstance,
    world: &dyn WorldAccess,
    events: &mut dyn EntityWorldAccess,
    old_boat_status: BoatStatus,
    hard: &[HardCollider],
    control: impl FnOnce(&mut EntityInstance, BoatStatus),
) -> (PhysicsStepOutcome, BoatStatus) {
    if entity.removed {
        return (
            PhysicsStepOutcome {
                moved: false,
                landed: false,
                fall_damage: 0.0,
                fire_damage: 0.0,
                drown_damage: 0.0,
                died: false,
            },
            old_boat_status,
        );
    }

    entity.age_ticks = entity.age_ticks.saturating_add(1);
    entity.invulnerable_ticks = entity.invulnerable_ticks.saturating_sub(1);

    let meta = entity.meta();
    let prev_pos = entity.pos;
    let prev_on_ground = entity.on_ground;

    // Sample fluid at feet & eyes.
    let feet_block = BlockPos {
        x: entity.pos[0].floor() as i32,
        y: entity.pos[1].floor() as i32,
        z: entity.pos[2].floor() as i32,
    };
    let eye = entity.eye_pos();
    let eye_block = BlockPos {
        x: eye[0].floor() as i32,
        y: eye[1].floor() as i32,
        z: eye[2].floor() as i32,
    };

    let feet_state = world
        .get_block(feet_block)
        .unwrap_or(VanillaBlockState::AIR);
    let eye_state = world.get_block(eye_block).unwrap_or(VanillaBlockState::AIR);
    let feet_fluid = fluid_at(feet_state);
    let eye_fluid = fluid_at(eye_state);

    let was_in_water = entity.in_water;
    entity.in_water = feet_fluid.is_some_and(|(f, _, _)| f.is_water())
        || eye_fluid.is_some_and(|(f, _, _)| f.is_water());
    entity.in_lava = feet_fluid.is_some_and(|(f, _, _)| f.is_lava())
        || eye_fluid.is_some_and(|(f, _, _)| f.is_lava());

    if entity.in_water {
        entity.fire_ticks = 0;
        entity.fall_distance = 0.0;
        entity.data.set_shared_flag(SHARED_FLAG_ON_FIRE, false);
        // A land heading can point away from the nearest shore. In
        // particular, free mounts choose that heading before their first
        // fluid sample after a reload. Let idle steering choose again once.
        if !was_in_water && entity.walks_on_land() && meta.category == EntityCategory::Creature {
            match &mut entity.kind {
                EntityKindState::Mount(m) if entity.passenger_ids.is_empty() => m.wander_timer = 0,
                EntityKindState::Mob(brain) => brain.wander_timer = 0,
                _ => {}
            }
        }
    }
    if entity.in_lava && !meta.fire_immune {
        entity.fire_ticks = entity.fire_ticks.max(300);
        entity.data.set_shared_flag(SHARED_FLAG_ON_FIRE, true);
    }

    let mut next_boat_status = old_boat_status;
    let is_boat = matches!(entity.kind, EntityKindState::Boat(_));

    // Gravity, buoyancy, and boat floatBoat().
    if is_boat && entity.riding_entity_id.is_none() {
        next_boat_status = float_boat_with_status(entity, world, old_boat_status);
        control(entity, next_boat_status);
    } else if !entity.no_gravity && entity.riding_entity_id.is_none() {
        let gravity = match &entity.kind {
            EntityKindState::Projectile(p) => match p.kind {
                ProjectileKind::Arrow | ProjectileKind::SpectralArrow | ProjectileKind::Trident => {
                    0.0 // applied after flight and inertia
                }
                ProjectileKind::Potion => POTION_GRAVITY,
                ProjectileKind::ExperienceBottle => 0.07,
                ProjectileKind::Fireball
                | ProjectileKind::SmallFireball
                | ProjectileKind::DragonFireball
                | ProjectileKind::WitherSkull
                | ProjectileKind::WindCharge
                | ProjectileKind::BreezeWindCharge
                | ProjectileKind::FireworkRocket
                | ProjectileKind::ShulkerBullet => 0.0,
                _ => PROJECTILE_GRAVITY,
            },
            EntityKindState::FishingBobber(_) => PROJECTILE_GRAVITY,
            EntityKindState::Boat(_) | EntityKindState::Minecart(_) => VEHICLE_GRAVITY,
            EntityKindState::FallingBlock(_) | EntityKindState::Item(_) => FALLING_BLOCK_GRAVITY,
            _ => BASE_GRAVITY,
        };
        if let EntityKindState::Projectile(p) = &entity.kind
            && matches!(
                p.kind,
                ProjectileKind::Fireball
                    | ProjectileKind::SmallFireball
                    | ProjectileKind::DragonFireball
                    | ProjectileKind::WitherSkull
            )
        {
            let spd = (entity.vel[0] * entity.vel[0]
                + entity.vel[1] * entity.vel[1]
                + entity.vel[2] * entity.vel[2])
                .sqrt();
            if spd > 1.0e-6 {
                entity.vel[0] += (entity.vel[0] / spd) * 0.1;
                entity.vel[1] += (entity.vel[1] / spd) * 0.1;
                entity.vel[2] += (entity.vel[2] / spd) * 0.1;
            }
        }
        if entity.in_water && !matches!(entity.kind, EntityKindState::Projectile(_)) {
            match &entity.kind {
                EntityKindState::Item(_) | EntityKindState::XpOrb(_) => {
                    entity.vel[1] = (entity.vel[1] + 0.005).min(0.06);
                }
                EntityKindState::FallingBlock(_) | EntityKindState::PrimedTnt(_) => {
                    entity.vel[1] = (entity.vel[1] - gravity * 0.5).max(TERMINAL_FALL_SPEED);
                }
                _ if meta.is_aquatic => {
                    entity.vel[1] *= 0.8;
                }
                _ if entity.walks_on_land()
                    && (meta.can_breathe_underwater
                        || entity.type_id == EntityTypeId::IRON_GOLEM) =>
                {
                    // Water-breathing walkers settle onto the bottom. Keep
                    // vertical steering for mobs that can navigate underwater.
                    entity.vel[1] = (entity.vel[1] * 0.8 - 0.02).clamp(-0.2, 0.12);
                }
                _ if entity.walks_on_land() => {
                    // Float with the body partly submerged. A constant upward
                    // impulse (plus the AI float goal) launches animals out
                    // of the surface and lets them accelerate in air.
                    let depth = if eye_block.y > feet_block.y
                        && eye_fluid.is_some_and(|(f, _, _)| f.is_water())
                    {
                        1.0
                    } else {
                        let surface = f64::from(feet_block.y)
                            + feet_fluid.map_or(0.0, |(_, level, _)| f64::from(level) / 9.0);
                        let draft = (eye[1] - entity.pos[1]) * 0.6;
                        surface - entity.pos[1] - draft.min(0.75)
                    };
                    entity.vel[1] = (entity.vel[1] * 0.65 + depth * 0.1).clamp(-0.2, 0.12);
                }
                _ if entity.type_id != EntityTypeId::IRON_GOLEM => {
                    // Standard mobs float/tread water when submerged.
                    entity.vel[1] = (entity.vel[1] + 0.025).min(0.12);
                }
                _ => {
                    entity.vel[1] = (entity.vel[1] - gravity * 0.5).max(TERMINAL_FALL_SPEED);
                }
            }
        } else if entity.in_lava && !matches!(entity.kind, EntityKindState::Projectile(_)) {
            if entity.type_id == EntityTypeId::STRIDER {
                let lava_top = f64::from(feet_block.y) + 0.9;
                if entity.pos[1] < lava_top {
                    entity.vel[1] = (lava_top - entity.pos[1]).min(0.1);
                    entity.on_ground = true;
                }
            } else {
                entity.vel[1] = (entity.vel[1] - gravity * 0.5).max(TERMINAL_FALL_SPEED);
            }
        } else {
            // Chicken slow-fall matches MC 26.3 (`Chicken.aiStep`: vy *= 0.6 when falling).
            if entity.type_id == EntityTypeId::CHICKEN && entity.vel[1] < 0.0 {
                entity.vel[1] *= 0.6;
            }
            if gravity > 0.0 {
                entity.vel[1] = (entity.vel[1] - gravity).max(TERMINAL_FALL_SPEED);
            }
        }
    }

    // Resolve movement with AABB collision.
    let (w, h) = entity.dimensions();
    let step_height = if matches!(entity.kind, EntityKindState::Mount(_))
        || entity.type_id == EntityTypeId::RAVAGER
        || (entity.in_water && entity.walks_on_land())
    {
        1.0
    } else if meta.mob || entity.type_id == EntityTypeId::PLAYER {
        0.6
    } else {
        0.0
    };

    if entity.riding_entity_id.is_none() {
        let (next_pos, next_vel, on_ground, horiz_col, vert_col) = move_with_collision(
            entity.pos,
            entity.vel,
            w,
            h,
            step_height,
            world,
            Some((entity, hard)),
        );
        if next_pos[1] < entity.pos[1] {
            entity.fall_distance += (entity.pos[1] - next_pos[1]) as f32;
        }
        entity.pos = next_pos;
        entity.vel = next_vel;
        entity.on_ground = on_ground;
        entity.horizontal_collision = horiz_col;
        entity.vertical_collision = vert_col;
    }

    // Apply fluid/ground drag.
    if let EntityKindState::Projectile(p) = &entity.kind {
        let drag = match p.kind {
            ProjectileKind::Arrow | ProjectileKind::SpectralArrow => {
                if entity.in_water {
                    0.6
                } else {
                    0.99
                }
            }
            ProjectileKind::Trident => 0.99,
            ProjectileKind::ShulkerBullet => 1.0,
            ProjectileKind::Fireball
            | ProjectileKind::SmallFireball
            | ProjectileKind::DragonFireball
            | ProjectileKind::WitherSkull => {
                if entity.in_water {
                    0.8
                } else {
                    0.95
                }
            }
            ProjectileKind::WindCharge | ProjectileKind::BreezeWindCharge => 1.0,
            _ => {
                if entity.in_water {
                    0.8
                } else {
                    0.99
                }
            }
        };
        entity.vel[0] *= drag;
        entity.vel[1] *= drag;
        entity.vel[2] *= drag;
        if !entity.no_gravity
            && matches!(
                p.kind,
                ProjectileKind::Arrow | ProjectileKind::SpectralArrow | ProjectileKind::Trident
            )
        {
            entity.vel[1] -= ARROW_GRAVITY;
        }
        update_projectile_rotation(entity);
    } else if !is_boat {
        let ground_block = BlockPos {
            x: entity.pos[0].floor() as i32,
            y: (entity.pos[1] - 0.2).floor() as i32,
            z: entity.pos[2].floor() as i32,
        };
        let ground_state = world
            .get_block(ground_block)
            .unwrap_or(VanillaBlockState::AIR);
        let drag_xz = if entity.in_water {
            0.8
        } else if entity.in_lava {
            0.5
        } else if entity.on_ground {
            f64::from(slipperiness(ground_state)) * 0.91
        } else {
            0.91
        };
        entity.vel[0] *= drag_xz;
        entity.vel[2] *= drag_xz;
        if !entity.in_water && !entity.in_lava {
            entity.vel[1] *= 0.98;
        }
    }
    for v in &mut entity.vel {
        if v.abs() < 1.0e-5 {
            *v = 0.0;
        }
    }

    // Fall damage upon landing.
    let landed = entity.on_ground && !prev_on_ground;
    let mut fall_damage = 0.0_f32;
    if entity.on_ground {
        if !meta.fall_damage_immune
            && !entity.in_water
            && !entity.in_lava
            && entity.max_health > 0.0
            && entity.fall_distance > 3.0
        {
            let dmg = (entity.fall_distance - 3.0).ceil();
            if dmg > 0.0 {
                fall_damage = entity.apply_damage(dmg, None, entity.age_ticks as u64);
                let _ = events;
            }
        }
        entity.fall_distance = 0.0;
    }

    // Fire ticks & fire damage.
    let mut fire_damage = 0.0_f32;
    if entity.fire_ticks > 0 {
        if meta.fire_immune {
            entity.fire_ticks = 0;
            entity.data.set_shared_flag(SHARED_FLAG_ON_FIRE, false);
        } else {
            entity.fire_ticks -= 1;
            if entity.fire_ticks % 20 == 0 && entity.max_health > 0.0 {
                fire_damage = entity.apply_damage(1.0, None, entity.age_ticks as u64);
            }
            if entity.fire_ticks == 0 {
                entity.data.set_shared_flag(SHARED_FLAG_ON_FIRE, false);
            }
        }
    }

    // Underwater breathing / drowning (and aquatic suffocation out of water).
    let mut drown_damage = 0.0_f32;
    if entity.max_health > 0.0 {
        let eyes_in_water = eye_fluid.is_some_and(|(f, _, _)| f.is_water());
        if meta.is_aquatic && !meta.can_breathe_underwater {
            // Pure aquatic fish/squid/dolphin suffocate out of water.
            if entity.in_water {
                entity.air_ticks = DEFAULT_AIR_SUPPLY;
            } else {
                entity.air_ticks -= 1;
                if entity.air_ticks <= -20 {
                    entity.air_ticks = 0;
                    drown_damage = entity.apply_damage(2.0, None, entity.age_ticks as u64);
                }
            }
        } else if matches!(
            entity.type_id,
            EntityTypeId::COD
                | EntityTypeId::SALMON
                | EntityTypeId::PUFFERFISH
                | EntityTypeId::TROPICAL_FISH
                | EntityTypeId::SQUID
                | EntityTypeId::GLOW_SQUID
                | EntityTypeId::TADPOLE
                | EntityTypeId::DOLPHIN
        ) {
            if entity.in_water {
                entity.air_ticks = DEFAULT_AIR_SUPPLY;
            } else {
                entity.air_ticks -= 1;
                if entity.air_ticks <= -20 {
                    entity.air_ticks = 0;
                    drown_damage = entity.apply_damage(2.0, None, entity.age_ticks as u64);
                }
            }
        } else if !meta.can_breathe_underwater {
            if eyes_in_water {
                entity.air_ticks -= 1;
                if entity.air_ticks <= -20 {
                    entity.air_ticks = 0;
                    drown_damage = entity.apply_damage(2.0, None, entity.age_ticks as u64);
                }
            } else {
                entity.air_ticks = (entity.air_ticks + 4).min(DEFAULT_AIR_SUPPLY);
            }
        }
        entity.data.set_air_supply(entity.air_ticks);
    }

    let died = entity.max_health > 0.0 && entity.health <= 0.0;
    if died {
        entity.removed = true;
    }

    let moved = (entity.pos[0] - prev_pos[0]).abs() > 1.0e-5
        || (entity.pos[1] - prev_pos[1]).abs() > 1.0e-5
        || (entity.pos[2] - prev_pos[2]).abs() > 1.0e-5;

    (
        PhysicsStepOutcome {
            moved,
            landed,
            fall_damage,
            fire_damage,
            drown_damage,
            died,
        },
        next_boat_status,
    )
}

// ---------------------------------------------------------------------------
// EntityShardManager
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityManagerError {
    ShardEntityCap,
    FallingBlockCap,
    EntityNotFound(i32),
    InvalidMount,
    PassengerCap,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct AreaEffectCloudExtra {
    pub owner_id: Option<i32>,
    pub radius_per_tick: f32,
    pub reapplication_delay: u32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MobExtraState {
    pub brain: crate::mob_behaviors::brain::Brain,
    pub cure: Option<crate::mob_behaviors::village::Cure>,
    pub love_ticks: u16,
    pub breed_cooldown: u16,
    pub love_cause_uuid: Option<[u8; 16]>,
    pub wither_invulnerable_ticks: u16,
    pub wither_head_cooldowns: [u16; 2],
    pub warden_sonic_cooldown: u16,
    pub warden_darkness_cooldown: u16,
    pub warden_sniff_ticks: u16,
    pub warden_anger_map: Vec<(i32, u8)>,
    pub evoker_spell_cooldown: u16,
    pub evoker_spell_kind: u8,
    pub phantom_circle_angle: f32,
    pub phantom_swoop_ticks: u16,
    pub elder_fatigue_cooldown: u16,
    pub shulker_teleport_cooldown: u16,
    pub no_action_ticks: u32,
    pub villager_last_restock_day_time: u64,
    pub vex_life_ticks: u16,
    pub vex_owner_id: Option<i32>,
}

// Dense network IDs usually have distinct low bits within one shard. Hints
// never own entities and are checked against the authoritative vector.
const ID_HINTS: usize = 1024;

#[derive(Debug, Clone)]
pub struct EntityShardManager {
    pub max_minecart_speed: u16,
    pub max_entity_cramming: usize,
    vehicles: HashMap<i32, vehicles::VehicleState>,
    eyes: HashMap<i32, flight::EyeFlight>,
    bullets: HashMap<i32, flight::BulletFlight>,
    returned_tridents: Vec<(i32, i32, [f64; 3])>,
    pearl_teleports: Vec<(i32, [f64; 3])>,
    mob_deaths: Vec<(i32, EntityTypeId, [f64; 3])>,
    /// Items with additional runtime components cannot enter plain cart slots.
    pub protected_items: std::collections::HashSet<i32>,
    entities: Vec<EntityInstance>,
    id_hints: Box<[u16; ID_HINTS]>,
    pending_loot: std::collections::VecDeque<EntityInstance>,
    reserved_loot: usize,
    next_entity_id: i32,
    non_player_count: usize,
    falling_block_count: usize,
    entity_effects: HashMap<i32, EffectSet>,
    cloud_victims: HashMap<i32, Vec<(i32, u32)>>,
    cloud_extra: HashMap<i32, AreaEffectCloudExtra>,
    pierced_entities: HashMap<i32, Vec<i32>>,
    boat_status: HashMap<i32, BoatStatus>,
    fishing_extra: HashMap<i32, FishingHookData>,
    firework_extra: HashMap<i32, FireworkRocketData>,
    pub(crate) mob_extra: HashMap<i32, MobExtraState>,
}

impl Default for EntityShardManager {
    fn default() -> Self {
        Self::new()
    }
}

impl EntityShardManager {
    pub fn new() -> Self {
        Self {
            entities: Vec::new(),
            id_hints: Box::new([u16::MAX; ID_HINTS]),
            pending_loot: Default::default(),
            reserved_loot: 0,
            next_entity_id: 1,
            max_minecart_speed: 8,
            max_entity_cramming: DEFAULT_MAX_ENTITY_CRAMMING,
            vehicles: HashMap::new(),
            eyes: HashMap::new(),
            bullets: HashMap::new(),
            returned_tridents: Vec::new(),
            pearl_teleports: Vec::new(),
            mob_deaths: Vec::new(),
            protected_items: Default::default(),
            non_player_count: 0,
            falling_block_count: 0,
            entity_effects: HashMap::new(),
            cloud_victims: HashMap::new(),
            cloud_extra: HashMap::new(),
            pierced_entities: HashMap::new(),
            boat_status: HashMap::new(),
            fishing_extra: HashMap::new(),
            firework_extra: HashMap::new(),
            mob_extra: HashMap::new(),
        }
    }

    pub fn apply_effect(&mut self, entity_id: i32, effect: ActiveEffect) {
        if self.get(entity_id).is_none() {
            return;
        }
        if effect.id == EffectId::GLOWING
            && let Some(ent) = self.get_mut(entity_id)
        {
            ent.data.set_shared_flag(SHARED_FLAG_GLOWING, true);
        }
        self.entity_effects
            .entry(entity_id)
            .or_default()
            .apply(effect);
    }

    pub fn entity_effects(&self, entity_id: i32) -> Option<&EffectSet> {
        self.entity_effects.get(&entity_id)
    }

    pub fn entity_effects_mut(&mut self, entity_id: i32) -> Option<&mut EffectSet> {
        self.entity_effects.get_mut(&entity_id)
    }

    pub fn set_cloud_extra(
        &mut self,
        cloud_id: i32,
        owner_id: Option<i32>,
        radius_per_tick: f32,
        reapplication_delay: u32,
    ) {
        self.cloud_extra.insert(
            cloud_id,
            AreaEffectCloudExtra {
                owner_id,
                radius_per_tick,
                reapplication_delay,
            },
        );
    }

    pub fn set_fishing_hook_data(&mut self, hook_id: i32, data: FishingHookData) {
        if let Some(ent) = self.get_mut(hook_id)
            && let EntityKindState::FishingBobber(ref mut fb) = ent.kind
        {
            fb.owner_id = data.owner_id;
            fb.hooked_entity = data.hooked_entity;
            fb.biting = data.biting;
        }
        self.fishing_extra.insert(hook_id, data);
    }

    pub fn fishing_hook_data(&self, hook_id: i32) -> Option<&FishingHookData> {
        self.fishing_extra.get(&hook_id)
    }

    pub fn fishing_hook_data_mut(&mut self, hook_id: i32) -> Option<&mut FishingHookData> {
        self.fishing_extra.get_mut(&hook_id)
    }

    pub fn cast_fishing_hook(
        &mut self,
        owner_id: i32,
        luck: i32,
        lure_level: i32,
        seed: i64,
    ) -> Result<i32, EntityManagerError> {
        let Some((dim, pos, eye_y, yaw, pitch)) = self
            .get(owner_id)
            .map(|o| (o.dimension, o.pos, o.eye_pos()[1], o.yaw, o.pitch))
        else {
            return Err(EntityManagerError::EntityNotFound(owner_id));
        };
        let rad = std::f64::consts::PI / 180.0;
        let y_cos = (-f64::from(yaw) * rad - std::f64::consts::PI).cos();
        let y_sin = (-f64::from(yaw) * rad - std::f64::consts::PI).sin();
        let x_cos = -(-f64::from(pitch) * rad).cos();
        let x_sin = (-f64::from(pitch) * rad).sin();
        let spawn_pos = [pos[0] - y_sin * 0.3, eye_y, pos[2] - y_cos * 0.3];
        let mut data = FishingHookData::new(owner_id, luck, lure_level, seed);
        let dir = [
            -y_sin,
            if x_cos.abs() < 1.0e-6 {
                0.0
            } else {
                (-(x_sin / x_cos)).clamp(-5.0, 5.0)
            },
            -y_cos,
        ];
        let dist = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2])
            .sqrt()
            .max(1.0e-6);
        let mut tri = || -> f64 {
            f64::from(data.rng.next_float() - data.rng.next_float()) * 0.0103365 + 0.5
        };
        let vel = [
            dir[0] * (0.6 / dist + tri()),
            dir[1] * (0.6 / dist + tri()),
            dir[2] * (0.6 / dist + tri()),
        ];
        let hook_id = self.spawn_entity(EntityTypeId::FISHING_BOBBER, dim, spawn_pos)?;
        if let Some(hook) = self.get_mut(hook_id) {
            hook.vel = vel;
            hook.yaw = (vel[0].atan2(vel[2]) * (180.0 / std::f64::consts::PI)) as f32;
            let h_dist = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
            hook.pitch = (vel[1].atan2(h_dist) * (180.0 / std::f64::consts::PI)) as f32;
        }
        self.set_fishing_hook_data(hook_id, data);
        Ok(hook_id)
    }

    pub fn retrieve_fishing_hook(&mut self, hook_id: i32) -> Option<FishingHookRetrieveOutcome> {
        let (hook_pos, on_ground, fb_state) = {
            let hook = self.get(hook_id)?;
            let EntityKindState::FishingBobber(fb) = hook.kind else {
                return None;
            };
            (hook.pos, hook.on_ground, fb)
        };
        let mut data = self
            .fishing_extra
            .get(&hook_id)
            .copied()
            .unwrap_or_else(|| {
                let mut d = FishingHookData::new(fb_state.owner_id, 0, 0, i64::from(hook_id));
                d.hooked_entity = fb_state.hooked_entity;
                d.biting = fb_state.biting;
                d
            });
        let owner_pos = self.get(data.owner_id).map(|o| o.pos)?;
        let mut dmg = 0_u16;
        let mut pulled_entity = None;
        let mut caught_category = None;

        if let Some(hid) = data.hooked_entity {
            if let Some(target) = self.entities.iter_mut().find(|e| e.id == hid && !e.removed) {
                let is_item = matches!(target.kind, EntityKindState::Item(_));
                target.vel[0] += (owner_pos[0] - hook_pos[0]) * 0.1;
                target.vel[1] += (owner_pos[1] - hook_pos[1]) * 0.1;
                target.vel[2] += (owner_pos[2] - hook_pos[2]) * 0.1;
                pulled_entity = Some(hid);
                dmg = if is_item { 3 } else { 5 };
            }
        } else if data.nibble > 0 {
            caught_category = Some(data.select_loot_category(0.0));
            dmg = 1;
        }
        if on_ground {
            dmg = 2;
        }
        if let Some(hook) = self.get_mut(hook_id) {
            hook.removed = true;
        }
        self.fishing_extra.remove(&hook_id);
        Some(FishingHookRetrieveOutcome {
            pulled_entity,
            caught_category,
            rod_damage: dmg,
        })
    }

    pub fn set_firework_data(&mut self, rocket_id: i32, data: FireworkRocketData) {
        if let Some(ent) = self.get_mut(rocket_id)
            && let EntityKindState::Projectile(ref mut proj) = ent.kind
        {
            proj.owner_id = data.owner_id;
            proj.target_id = data.attached_entity_id;
            ent.data.set(
                data_idx::FIREWORK_ATTACHED,
                EntityDataValue::OptionalUnsignedInt(
                    data.attached_entity_id
                        .and_then(|id| u32::try_from(id).ok()),
                ),
            );
            ent.data.set(
                data_idx::FIREWORK_ANGLED,
                EntityDataValue::Boolean(data.shot_at_angle),
            );
        }
        self.firework_extra.insert(rocket_id, data);
    }

    pub fn firework_data(&self, rocket_id: i32) -> Option<&FireworkRocketData> {
        self.firework_extra.get(&rocket_id)
    }

    pub fn firework_data_mut(&mut self, rocket_id: i32) -> Option<&mut FireworkRocketData> {
        self.firework_extra.get_mut(&rocket_id)
    }

    pub fn spawn_firework_rocket(
        &mut self,
        dim: DimensionId,
        pos: [f64; 3],
        data: FireworkRocketData,
        seed: i64,
    ) -> Result<i32, EntityManagerError> {
        let id = self.spawn_entity(EntityTypeId::FIREWORK_ROCKET, dim, pos)?;
        let mut rng = JavaLcg::new(seed);
        if let Some(ent) = self.get_mut(id) {
            if data.attached_entity_id.is_none() && !data.shot_at_angle {
                let vx = f64::from(rng.next_float() - rng.next_float()) * 0.002297;
                let vz = f64::from(rng.next_float() - rng.next_float()) * 0.002297;
                ent.vel = [vx, 0.05, vz];
            }
            ent.no_gravity = true;
        }
        self.set_firework_data(id, data);
        Ok(id)
    }

    fn cleanup_entity_side_tables(&mut self, id: i32) {
        self.entity_effects.remove(&id);
        self.cloud_victims.remove(&id);
        self.cloud_extra.remove(&id);
        self.pierced_entities.remove(&id);
        self.boat_status.remove(&id);
        self.protected_items.remove(&id);
        self.vehicles.remove(&id);
        self.bullets.remove(&id);
        self.eyes.remove(&id);
        self.fishing_extra.remove(&id);
        self.firework_extra.remove(&id);
        self.mob_extra.remove(&id);
    }

    pub fn tick_entity_effects(&mut self, world_tick: u64) {
        self.tick_effects_if(world_tick, |_| true);
    }

    fn tick_effects_if(&mut self, world_tick: u64, active: impl Fn(&EntityInstance) -> bool) {
        let ids: Vec<i32> = self.entity_effects.keys().copied().collect();
        for id in ids {
            let Some((health, max_health, is_undead, alive)) = self
                .entities
                .iter()
                .find(|e| e.id == id && !e.removed)
                .map(|e| {
                    (
                        e.health,
                        e.max_health,
                        e.meta().is_undead,
                        e.is_alive() && active(e),
                    )
                })
            else {
                self.entity_effects.remove(&id);
                continue;
            };
            if !alive || max_health <= 0.0 {
                continue;
            }
            let Some(set) = self.entity_effects.get_mut(&id) else {
                continue;
            };
            let has_levitation = set.amplifier(EffectId::LEVITATION);
            let outcome = set.tick(health, max_health, 20);
            let still_glowing = set.has(EffectId::GLOWING);
            if let Some(ent) = self.entities.iter_mut().find(|e| e.id == id && !e.removed) {
                if !still_glowing && outcome.expired.contains(&EffectId::GLOWING) {
                    ent.data.set_shared_flag(SHARED_FLAG_GLOWING, false);
                }
                if let Some(amp) = has_levitation {
                    let target_vy = 0.05 * f64::from(amp + 1);
                    ent.vel[1] += (target_vy - ent.vel[1]) * 0.2;
                    ent.fall_distance = 0.0;
                }
                if outcome.heal > 0.0 && ent.health > 0.0 {
                    ent.health = (ent.health + outcome.heal).min(ent.max_health);
                    ent.data.set_health(ent.health);
                }
                let mut dmg = outcome.damage + outcome.magic_damage;
                if is_undead && outcome.damage > 0.0 {
                    // Poison does not harm undead in MC.
                    dmg = outcome.magic_damage;
                }
                if dmg > 0.0 && ent.health > 0.0 {
                    let prev_iframes = ent.invulnerable_ticks;
                    ent.invulnerable_ticks = 0;
                    let _ = ent.apply_damage(dmg, None, world_tick);
                    ent.invulnerable_ticks = prev_iframes;
                    if ent.health <= 0.0 && ent.type_id != EntityTypeId::PLAYER {
                        ent.removed = true;
                    }
                }
            }
        }
    }

    #[inline]
    pub fn non_player_count(&self) -> usize {
        self.non_player_count
    }

    #[inline]
    pub fn falling_block_count(&self) -> usize {
        self.falling_block_count
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    #[inline]
    pub fn entities(&self) -> &[EntityInstance] {
        &self.entities
    }

    #[inline]
    pub fn entities_mut(&mut self) -> &mut [EntityInstance] {
        &mut self.entities
    }

    fn alloc_id_and_uuid(&mut self) -> (i32, [u8; 16]) {
        let id = self.next_entity_id.max(1);
        self.next_entity_id = id.saturating_add(1);
        let mut uuid = [0_u8; 16];
        let id_bytes = (id as u64).to_be_bytes();
        uuid[0..8].copy_from_slice(&id_bytes);
        uuid[8..16].copy_from_slice(
            &(id as u64)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .to_be_bytes(),
        );
        uuid[6] = (uuid[6] & 0x0F) | 0x40;
        uuid[8] = (uuid[8] & 0x3F) | 0x80;
        // Checkpoints retain UUIDs but reassign dense runtime IDs. A newly
        // allocated ID can therefore reproduce a surviving animal's UUID.
        // Vary only the high prefix on a collision, preserving version and
        // variant bits, network IDs and deterministic allocation.
        if self.persisted_entities().any(|e| e.uuid == uuid) {
            let used: std::collections::BTreeSet<_> = self
                .persisted_entities()
                .filter(|e| e.uuid[4..] == uuid[4..])
                .map(|e| [e.uuid[0], e.uuid[1], e.uuid[2], e.uuid[3]])
                .collect();
            // Zero is occupied, so at least one of 1..=len is free.
            for prefix in 1..=used.len() {
                let bytes = (prefix as u32).to_be_bytes();
                if !used.contains(&bytes) {
                    uuid[..4].copy_from_slice(&bytes);
                    break;
                }
            }
        }
        (id, uuid)
    }

    fn insert_live(&mut self, entity: EntityInstance) {
        let index = self.entities.len();
        self.entities.push(entity);
        self.remember_index(index);
    }

    fn remember_index(&mut self, index: usize) {
        if let Some(entity) = self.entities.get(index)
            && let Ok(slot) = u16::try_from(index)
        {
            self.id_hints[entity.id as usize % ID_HINTS] = slot;
        }
    }

    #[inline]
    fn live_index(&self, id: i32) -> Option<usize> {
        let index = usize::from(self.id_hints[id as usize % ID_HINTS]);
        // Collisions, external reordering and slots moved by removal must
        // never alias another player or mob. Saturating IDs keep scan order.
        if id != i32::MAX
            && self
                .entities
                .get(index)
                .is_some_and(|e| e.id == id && !e.removed)
        {
            return Some(index);
        }
        self.entities.iter().position(|e| e.id == id && !e.removed)
    }

    pub fn spawn_player(&mut self, uuid: [u8; 16], dimension: DimensionId, pos: [f64; 3]) -> i32 {
        let id = self.next_entity_id.max(1);
        self.next_entity_id = id.saturating_add(1);
        let inst = EntityInstance::new(id, uuid, EntityTypeId::PLAYER, dimension, pos);
        self.insert_live(inst);
        id
    }

    pub fn spawn_entity(
        &mut self,
        type_id: EntityTypeId,
        dimension: DimensionId,
        pos: [f64; 3],
    ) -> Result<i32, EntityManagerError> {
        if type_id != EntityTypeId::PLAYER {
            if self.non_player_count >= MAX_NON_PLAYER_ENTITIES_PER_SHARD {
                return Err(EntityManagerError::ShardEntityCap);
            }
            if type_id == EntityTypeId::FALLING_BLOCK
                && self.falling_block_count >= MAX_FALLING_BLOCKS_PER_SHARD
            {
                return Err(EntityManagerError::FallingBlockCap);
            }
        }
        let (id, uuid) = self.alloc_id_and_uuid();
        let inst = EntityInstance::new(id, uuid, type_id, dimension, pos);
        if type_id != EntityTypeId::PLAYER {
            self.non_player_count += 1;
            if type_id == EntityTypeId::FALLING_BLOCK {
                self.falling_block_count += 1;
            }
        }
        self.insert_live(inst);
        Ok(id)
    }

    /// Enumerate durable records without exposing queued items to AI,
    /// physics, pickup, tracking or despawn timers.
    pub fn persisted_entities(&self) -> impl Iterator<Item = &EntityInstance> {
        self.entities.iter().chain(&self.pending_loot)
    }

    /// Earned drops and XP already queued, excluding unspent reservations.
    pub fn pending_loot_count(&self) -> usize {
        self.pending_loot.len()
    }

    pub fn loot_capacity(&self) -> usize {
        MAX_NON_PLAYER_ENTITIES_PER_SHARD.saturating_sub(self.non_player_count)
            + MAX_PENDING_LOOT_PER_SHARD
                .saturating_sub(self.pending_loot.len() + self.reserved_loot)
    }

    /// Hold spill space across a mutation, including automatic menu close.
    /// Only the pending queue can guarantee space if mobs fill active slots.
    pub fn reserve_loot(&mut self, count: usize) -> Result<(), EntityManagerError> {
        if count
            > MAX_PENDING_LOOT_PER_SHARD
                .saturating_sub(self.pending_loot.len() + self.reserved_loot)
        {
            return Err(EntityManagerError::ShardEntityCap);
        }
        self.reserved_loot += count;
        Ok(())
    }

    pub fn release_loot(&mut self, count: usize) {
        debug_assert!(self.reserved_loot >= count);
        self.reserved_loot = self.reserved_loot.saturating_sub(count);
    }

    /// Use only for earned items and XP. Voluntary actions must check the
    /// active cap before taking anything from the player.
    pub fn spawn_loot(
        &mut self,
        kind: EntityTypeId,
        dim: DimensionId,
        pos: [f64; 3],
    ) -> Result<i32, EntityManagerError> {
        if !matches!(kind, EntityTypeId::ITEM | EntityTypeId::EXPERIENCE_ORB)
            || self.non_player_count < MAX_NON_PLAYER_ENTITIES_PER_SHARD
        {
            return self.spawn_entity(kind, dim, pos);
        }
        if self.pending_loot.len() + self.reserved_loot >= MAX_PENDING_LOOT_PER_SHARD {
            return Err(EntityManagerError::ShardEntityCap);
        }
        let (id, uuid) = self.alloc_id_and_uuid();
        self.pending_loot
            .push_back(EntityInstance::new(id, uuid, kind, dim, pos));
        Ok(id)
    }

    /// Only construction and deserialization may initialize a queued entity.
    pub fn initializing_entity(&mut self, id: i32) -> Option<&mut EntityInstance> {
        self.entities
            .iter_mut()
            .chain(&mut self.pending_loot)
            .find(|e| e.id == id && !e.removed)
    }

    pub fn activate_next_loot(&mut self) -> Option<i32> {
        if self.non_player_count >= MAX_NON_PLAYER_ENTITIES_PER_SHARD {
            return None;
        }
        let next = self.pending_loot.pop_front()?;
        let id = next.id;
        self.non_player_count += 1;
        self.insert_live(next);
        Some(id)
    }

    #[inline]
    pub fn get(&self, id: i32) -> Option<&EntityInstance> {
        self.entities.get(self.live_index(id)?)
    }

    #[inline]
    pub fn get_mut(&mut self, id: i32) -> Option<&mut EntityInstance> {
        let index = self.live_index(id)?;
        self.entities.get_mut(index)
    }

    pub fn remove_entity(&mut self, id: i32) -> Option<EntityInstance> {
        let idx = self.entities.iter().position(|e| e.id == id)?;
        let removed = self.entities.swap_remove(idx);
        self.remember_index(idx);
        if removed.type_id != EntityTypeId::PLAYER {
            self.non_player_count = self.non_player_count.saturating_sub(1);
            if removed.type_id == EntityTypeId::FALLING_BLOCK {
                self.falling_block_count = self.falling_block_count.saturating_sub(1);
            }
        }
        if let Some(vehicle_id) = removed.riding_entity_id
            && let Some(vehicle) = self.entities.iter_mut().find(|e| e.id == vehicle_id)
        {
            vehicle.passenger_ids.retain(|&p| p != id);
        }
        for pid in &removed.passenger_ids {
            if let Some(p) = self.entities.iter_mut().find(|e| e.id == *pid) {
                p.riding_entity_id = None;
            }
        }
        self.cleanup_entity_side_tables(id);
        Some(removed)
    }

    pub fn purge_removed(&mut self) -> Vec<EntityInstance> {
        let mut purged = Vec::new();
        let mut i = 0;
        while i < self.entities.len() {
            if self.entities[i].removed {
                // Removal also clears both ends of any vehicle/passenger link.
                if let Some(ent) = self.remove_entity(self.entities[i].id) {
                    purged.push(ent);
                }
            } else {
                i += 1;
            }
        }
        purged
    }

    pub fn entities_in_radius(&self, center: [f64; 3], radius: f64) -> Vec<i32> {
        let r2 = radius * radius;
        self.entities
            .iter()
            .filter(|e| !e.removed)
            .filter(|e| {
                let dx = e.pos[0] - center[0];
                let dy = e.pos[1] - center[1];
                let dz = e.pos[2] - center[2];
                dx * dx + dy * dy + dz * dz <= r2
            })
            .map(|e| e.id)
            .collect()
    }

    pub fn mount_entity(
        &mut self,
        passenger_id: i32,
        vehicle_id: i32,
    ) -> Result<(), EntityManagerError> {
        if passenger_id == vehicle_id {
            return Err(EntityManagerError::InvalidMount);
        }
        let max_passengers = match self.get(vehicle_id) {
            Some(v) => match &v.kind {
                EntityKindState::Boat(b) => b.max_passengers(),
                EntityKindState::Mount(_) if v.type_id == EntityTypeId::CAMEL => 2,
                EntityKindState::Mount(_) | EntityKindState::Minecart(_) => 1,
                _ => return Err(EntityManagerError::InvalidMount),
            },
            None => return Err(EntityManagerError::EntityNotFound(vehicle_id)),
        };
        let cur_len = self.get(vehicle_id).map_or(0, |v| v.passenger_ids.len());
        if cur_len >= max_passengers {
            return Err(EntityManagerError::PassengerCap);
        }
        if self.get(passenger_id).is_none() {
            return Err(EntityManagerError::EntityNotFound(passenger_id));
        }
        let _ = self.dismount_entity(passenger_id);
        if let Some(p) = self.get_mut(passenger_id) {
            p.riding_entity_id = Some(vehicle_id);
        }
        if let Some(v) = self.get_mut(vehicle_id) {
            v.passenger_ids.push(passenger_id);
        }
        Ok(())
    }

    pub fn dismount_entity(
        &mut self,
        passenger_id: i32,
    ) -> Result<Option<i32>, EntityManagerError> {
        let prev_vehicle = match self.get_mut(passenger_id) {
            Some(p) => p.riding_entity_id.take(),
            None => return Err(EntityManagerError::EntityNotFound(passenger_id)),
        };
        if let Some(vid) = prev_vehicle
            && let Some(v) = self.entities.iter_mut().find(|e| e.id == vid)
        {
            v.passenger_ids.retain(|&id| id != passenger_id);
        }
        Ok(prev_vehicle)
    }

    /// Audible deaths from the last tick only, bounded by the shard limit.
    /// Despawns and ordinary removal must never produce a death cue.
    pub fn mob_deaths(&self) -> &[(i32, EntityTypeId, [f64; 3])] {
        &self.mob_deaths
    }

    /// Tick non-mob entities: items (despawn/pickup delay), XP orbs, primed TNT,
    /// falling blocks, projectiles (with swept entity AABB hits), area effect clouds,
    /// minecarts (rail physics), lightning bolts, and passenger syncing.
    pub fn tick_non_mob_entities(
        &mut self,
        world: &mut dyn WorldAccess,
        events: &mut dyn EntityWorldAccess,
    ) {
        let world_tick = world.world_tick();
        let len = self.entities.len();
        let hard = hard_colliders(self, world);
        self.returned_tridents.clear();
        self.pearl_teleports.clear();

        struct DeferredProjHit {
            target_id: i32,
            damage: f32,
            src_pos: Option<[f64; 3]>,
            knockback: Option<[f64; 3]>,
            fire_ticks: i16,
            effect: Option<ActiveEffect>,
        }
        struct DeferredSplash {
            extra_effects: Vec<ActiveEffect>,
            center: [f64; 3],
            dim: DimensionId,
            radius: f64,
            effect_id: Option<u16>,
            duration: u32,
            amplifier: u8,
            lingering: bool,
        }
        struct DeferredWindBurst {
            center: [f64; 3],
            dim: DimensionId,
            radius: f64,
            strength: f64,
            exclude_id: i32,
        }
        struct DeferredCloudSpawn {
            dim: DimensionId,
            pos: [f64; 3],
            radius: f32,
            duration: u32,
            wait_time: u32,
            effect_id: u16,
            amplifier: u8,
            owner_id: Option<i32>,
            radius_per_tick: f32,
        }

        let mut lightning = Vec::new();
        let mut pending_hits: Vec<DeferredProjHit> = Vec::new();
        let mut pending_splashes: Vec<DeferredSplash> = Vec::new();
        let mut pending_wind_bursts: Vec<DeferredWindBurst> = Vec::new();
        let mut pending_clouds: Vec<DeferredCloudSpawn> = Vec::new();
        let mut pending_pearl_tp: Vec<(i32, [f64; 3])> = Vec::new();
        let mut pending_xp_orbs: Vec<([f64; 3], u32)> = Vec::new();
        let mut pending_eject_vehicle: Vec<i32> = Vec::new();
        let mut pending_crystal_breaks: Vec<(i32, [f64; 3])> = Vec::new();

        for idx in 0..len {
            if self.entities[idx].removed {
                continue;
            }
            let type_id = self.entities[idx].type_id;
            if matches!(
                self.entities[idx].kind,
                EntityKindState::Mob(_) | EntityKindState::Player { .. }
            ) || !self.entities[idx].can_tick(world)
            {
                continue;
            }

            // Crystals stay anchored even after their support block is removed.
            if type_id == EntityTypeId::END_CRYSTAL {
                self.entities[idx].age_ticks = self.entities[idx].age_ticks.saturating_add(1);
                continue;
            }
            if type_id == EntityTypeId::EYE_OF_ENDER {
                self.step_eye(idx, events);
                continue;
            }
            if self.tick_embedded_or_returning(idx) {
                continue;
            }
            if let EntityKindState::Projectile(p) = &self.entities[idx].kind
                && p.kind == ProjectileKind::ShulkerBullet
            {
                self.steer_bullet(idx, world, p.target_id);
            }

            let pre_pos = self.entities[idx].pos;
            let pre_vel = self.entities[idx].vel;

            if matches!(self.entities[idx].kind, EntityKindState::Minecart(_)) {
                self.tick_cart_variant(idx, world, events);
                let mc_out = step_minecart_physics(
                    &mut self.entities[idx],
                    world,
                    &hard,
                    self.max_minecart_speed,
                );
                if mc_out.eject_passengers {
                    pending_eject_vehicle.push(self.entities[idx].id);
                }
                if mc_out.removed {
                    self.entities[idx].removed = true;
                }
                if let Some((epos, power, fire, brk)) = mc_out.explosion {
                    let _ = events.trigger_explosion(epos, power, fire, brk);
                }
                continue;
            }

            if matches!(self.entities[idx].kind, EntityKindState::FishingBobber(_)) {
                self.step_fishing_hook_at(idx, world, world_tick);
                continue;
            }

            if matches!(
                self.entities[idx].kind,
                EntityKindState::Projectile(ref p) if p.kind == ProjectileKind::FireworkRocket
            ) {
                let fw_hits = self.step_firework_rocket_at(idx, world);
                for (tid, dmg, src) in fw_hits {
                    pending_hits.push(DeferredProjHit {
                        target_id: tid,
                        damage: dmg,
                        src_pos: Some(src),
                        knockback: None,
                        fire_ticks: 0,
                        effect: None,
                    });
                }
                continue;
            }

            if matches!(self.entities[idx].kind, EntityKindState::AreaEffectCloud(_)) {
                self.entities[idx].age_ticks = self.entities[idx].age_ticks.saturating_add(1);
                self.entities[idx].vel = [0.0; 3];
            } else {
                let eid = self.entities[idx].id;
                let old_bs = self
                    .boat_status
                    .get(&eid)
                    .copied()
                    .unwrap_or(BoatStatus::InAir);
                let (_, new_bs) = step_entity_physics_inner(
                    &mut self.entities[idx],
                    world,
                    events,
                    old_bs,
                    &hard,
                    |boat, status| {
                        if Self::boat_control(boat, self.vehicles.entry(eid).or_default(), status) {
                            pending_eject_vehicle.push(eid);
                        }
                    },
                );
                if matches!(self.entities[idx].kind, EntityKindState::Boat(_)) {
                    self.boat_status.insert(eid, new_bs);
                }
            }

            let self_id = self.entities[idx].id;
            let dim = self.entities[idx].dimension;
            let age = self.entities[idx].age_ticks;
            let on_ground = self.entities[idx].on_ground;
            let pos = self.entities[idx].pos;
            let horiz = self.entities[idx].horizontal_collision;
            let vert = self.entities[idx].vertical_collision;
            let self_fire_ticks = self.entities[idx].fire_ticks;
            let mut mark_removed = false;
            let mut clear_vel = false;
            let mut pending_explosion: Option<([f64; 3], f32, bool, bool)> = None;
            let mut pending_place_block: Option<(BlockPos, VanillaBlockState)> = None;

            // Tridents spend their single hit even if they are still airborne.
            let spent_trident =
                type_id == EntityTypeId::TRIDENT && self.pierced_entities.contains_key(&self_id);
            // Pre-compute entity-vs-entity scans while `self.entities` is borrowed only immutably.
            let proj_hit: Option<(f64, i32, bool, bool)> =
                if let EntityKindState::Projectile(ref proj) = self.entities[idx].kind
                    && !proj.in_ground
                    && !spent_trident
                {
                    let proj_half_w = f64::from(type_id.meta().map_or(0.25, |m| m.width)) * 0.5;
                    let margin = proj_half_w + 0.3;
                    let proj_owner = proj.owner_id;
                    let proj_kind = proj.kind;
                    let already_pierced = self.pierced_entities.get(&self_id);
                    let mut best_hit: Option<(f64, i32, bool, bool)> = None;
                    for cand in &self.entities {
                        if cand.removed || cand.id == self_id || cand.dimension != dim {
                            continue;
                        }
                        if proj_owner == Some(cand.id) && age < 5 {
                            continue;
                        }
                        if matches!(
                            cand.kind,
                            EntityKindState::Projectile(_)
                                | EntityKindState::Item(_)
                                | EntityKindState::XpOrb(_)
                                | EntityKindState::AreaEffectCloud(_)
                                | EntityKindState::FallingBlock(_)
                                | EntityKindState::LightningBolt(_)
                        ) {
                            continue;
                        }
                        let is_crystal = matches!(cand.kind, EntityKindState::EndCrystal(_));
                        if !is_crystal && (!cand.is_alive() || cand.max_health <= 0.0) {
                            continue;
                        }
                        if cand.type_id == EntityTypeId::WITHER
                            && cand.health <= cand.max_health * 0.5
                            && matches!(
                                proj_kind,
                                ProjectileKind::Arrow
                                    | ProjectileKind::SpectralArrow
                                    | ProjectileKind::Trident
                            )
                        {
                            continue;
                        }
                        if already_pierced.is_some_and(|list| list.contains(&cand.id)) {
                            continue;
                        }
                        let mut box_cand = cand.aabb();
                        box_cand.min[0] -= margin;
                        box_cand.min[1] -= margin;
                        box_cand.min[2] -= margin;
                        box_cand.max[0] += margin;
                        box_cand.max[1] += margin;
                        box_cand.max[2] += margin;
                        if let Some(t) = ray_intersect_aabb(pre_pos, pos, &box_cand)
                            && best_hit.is_none_or(|(bt, _, _, _)| t < bt)
                        {
                            best_hit =
                                Some((t, cand.id, is_crystal, cand.type_id == EntityTypeId::BLAZE));
                        }
                    }
                    best_hit
                } else {
                    None
                };

            let trident_target = if type_id == EntityTypeId::TRIDENT {
                proj_hit
                    .and_then(|(_, id, _, _)| self.get(id))
                    .map(|e| (e.type_id, e.pos))
            } else {
                None
            };

            let cloud_hits: Vec<(i32, bool)> =
                if let EntityKindState::AreaEffectCloud(ref cloud) = self.entities[idx].kind {
                    let extra = self.cloud_extra.get(&self_id).cloned().unwrap_or_default();
                    let wait_time = cloud.wait_time;
                    let next_r = cloud.radius
                        + if age >= wait_time && age < wait_time + cloud.duration {
                            extra.radius_per_tick
                        } else {
                            0.0
                        };
                    let ready_pulse = age >= wait_time
                        && age < wait_time + cloud.duration
                        && next_r >= 0.5
                        && ((wait_time == 0 && age == 1) || (age - wait_time).is_multiple_of(5));
                    if ready_pulse {
                        let r2 = f64::from(next_r) * f64::from(next_r);
                        let mut newly_hit = Vec::new();
                        for cand in &self.entities {
                            if cand.removed
                                || cand.id == self_id
                                || (extra.owner_id == Some(cand.id)
                                    && cloud.effect_id == u16::from(EffectId::INSTANT_DAMAGE.0))
                                || cand.dimension != dim
                                || !cand.is_alive()
                                || cand.max_health <= 0.0
                                || cand.type_id == EntityTypeId::ENDER_DRAGON
                            {
                                continue;
                            }
                            if !matches!(
                                cand.kind,
                                EntityKindState::Player { .. }
                                    | EntityKindState::Mob(_)
                                    | EntityKindState::Mount(_)
                            ) {
                                continue;
                            }
                            let dx = cand.pos[0] - pos[0];
                            let dz = cand.pos[2] - pos[2];
                            let (_, ch) = cand.dimensions();
                            if dx * dx + dz * dz <= r2
                                && cand.pos[1] <= pos[1] + 1.5
                                && cand.pos[1] + ch >= pos[1] - 0.5
                            {
                                newly_hit.push((cand.id, cand.meta().is_undead));
                            }
                        }
                        newly_hit
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                };

            let fang_hits: Vec<i32> =
                if matches!(self.entities[idx].kind, EntityKindState::GenericMisc)
                    && type_id == EntityTypeId::EVOKER_FANGS
                    && age == 14
                {
                    let owner = self.mob_extra.get(&self_id).and_then(|ex| ex.vex_owner_id);
                    self.entities
                        .iter()
                        .filter(|cand| {
                            !cand.removed
                                && cand.id != self_id
                                && Some(cand.id) != owner
                                && cand.dimension == dim
                                && cand.is_alive()
                                && cand.max_health > 0.0
                                && !matches!(
                                    cand.type_id,
                                    EntityTypeId::EVOKER
                                        | EntityTypeId::VINDICATOR
                                        | EntityTypeId::PILLAGER
                                        | EntityTypeId::ILLUSIONER
                                        | EntityTypeId::RAVAGER
                                        | EntityTypeId::VEX
                                )
                                && (cand.pos[0] - pos[0]).powi(2) + (cand.pos[2] - pos[2]).powi(2)
                                    <= 1.44
                                && (cand.pos[1] - pos[1]).abs() <= 2.0
                        })
                        .map(|cand| cand.id)
                        .collect()
                } else {
                    Vec::new()
                };

            match &mut self.entities[idx].kind {
                EntityKindState::Item(item_state) => {
                    item_state.pickup_delay = item_state.pickup_delay.saturating_sub(1);
                    if age >= 6000 {
                        mark_removed = true;
                    }
                }
                EntityKindState::XpOrb(_) => {
                    if age >= 6000 {
                        mark_removed = true;
                    }
                }
                EntityKindState::PrimedTnt(tnt) => {
                    if tnt.fuse == 0 {
                        mark_removed = true;
                        pending_explosion = Some((pos, 4.0, false, true));
                    } else {
                        tnt.fuse -= 1;
                    }
                }
                EntityKindState::FallingBlock(fb) => {
                    if on_ground {
                        let land_pos = BlockPos {
                            x: pos[0].floor() as i32,
                            y: pos[1].floor() as i32,
                            z: pos[2].floor() as i32,
                        };
                        let state = fb.block_state;
                        if !blocks::is_air(state) {
                            pending_place_block = Some((land_pos, state));
                        }
                        mark_removed = true;
                    } else if age > 600 {
                        mark_removed = true;
                    }
                }
                EntityKindState::Projectile(proj) => {
                    proj.shake_ticks = proj.shake_ticks.saturating_sub(1);
                    if !proj.in_ground {
                        if let Some((t, hit_id, is_crystal, is_blaze)) = proj_hit {
                            let hit_pos = [
                                pre_pos[0] + (pos[0] - pre_pos[0]) * t,
                                pre_pos[1] + (pos[1] - pre_pos[1]) * t,
                                pre_pos[2] + (pos[2] - pre_pos[2]) * t,
                            ];
                            events.projectile_landed(hit_pos, proj.owner_id);
                            self.entities[idx].pos = hit_pos;

                            if is_crystal {
                                pending_crystal_breaks.push((hit_id, hit_pos));
                            }

                            let horiz_spd =
                                (pre_vel[0] * pre_vel[0] + pre_vel[2] * pre_vel[2]).sqrt();
                            let kb_dir = if horiz_spd > 1.0e-5 {
                                Some([
                                    pre_vel[0] / horiz_spd * 0.6,
                                    0.1,
                                    pre_vel[2] / horiz_spd * 0.6,
                                ])
                            } else {
                                None
                            };

                            if let EntityKindState::Projectile(ref mut proj_mut) =
                                self.entities[idx].kind
                            {
                                match proj_mut.kind {
                                    ProjectileKind::Arrow
                                    | ProjectileKind::SpectralArrow
                                    | ProjectileKind::Trident => {
                                        let spd = (pre_vel[0] * pre_vel[0]
                                            + pre_vel[1] * pre_vel[1]
                                            + pre_vel[2] * pre_vel[2])
                                            .sqrt();
                                        let mut dmg =
                                            if let Some((target, target_pos)) = trident_target {
                                                if proj_mut.channeling
                                                    && world.is_thundering()
                                                    && exposed_to_sky(world, target_pos)
                                                {
                                                    lightning.push((dim, target_pos));
                                                }
                                                let bonus = if target.sensitive_to_impaling() {
                                                    2.5 * f32::from(proj_mut.impaling)
                                                } else {
                                                    0.0
                                                };
                                                let base = if proj_mut.base_damage <= 2.0 {
                                                    8.0
                                                } else {
                                                    proj_mut.base_damage as f32
                                                };
                                                base + bonus
                                            } else {
                                                (spd * proj_mut.base_damage).ceil() as f32
                                            };
                                        if proj_mut.crit && dmg > 0.0 {
                                            let bonus = (splitmix64_local(
                                                u64::from(age) ^ (self_id as u64),
                                            ) % ((dmg as u64 / 2) + 2))
                                                as f32;
                                            dmg += bonus;
                                        }
                                        let effect = if proj_mut.kind
                                            == ProjectileKind::SpectralArrow
                                        {
                                            Some(ActiveEffect::new(EffectId::GLOWING, 200, 0))
                                        } else if let Some(eid) = proj_mut.potion_effect_id
                                            && let Some(eff_id) = u8::try_from(eid)
                                                .ok()
                                                .map(EffectId)
                                                .filter(|e| e.is_valid())
                                        {
                                            let dur = proj_mut.effect_duration_ticks.max(1) as i32;
                                            Some(ActiveEffect::new(
                                                eff_id,
                                                dur,
                                                proj_mut.effect_amplifier,
                                            ))
                                        } else {
                                            None
                                        };
                                        if !is_crystal {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: hit_id,
                                                damage: dmg,
                                                src_pos: Some(pre_pos),
                                                knockback: kb_dir,
                                                fire_ticks: if self_fire_ticks > 0 {
                                                    100
                                                } else {
                                                    0
                                                },
                                                effect,
                                            });
                                            for &extra in &proj_mut.extra_effects {
                                                pending_hits.push(DeferredProjHit {
                                                    target_id: hit_id,
                                                    damage: 0.,
                                                    src_pos: None,
                                                    knockback: None,
                                                    fire_ticks: 0,
                                                    effect: Some(extra),
                                                });
                                            }
                                        }
                                        let pierce_cap = usize::from(proj_mut.pierce_level) + 1;
                                        let pierced =
                                            self.pierced_entities.entry(self_id).or_default();
                                        pierced.push(hit_id);
                                        if proj_mut.kind == ProjectileKind::Trident {
                                            // Only block contact embeds the trident. Leave a small
                                            // rebound so gravity or Loyalty can take over next tick.
                                            self.entities[idx].vel = [
                                                -pre_vel[0] * 0.01,
                                                -pre_vel[1] * 0.1,
                                                -pre_vel[2] * 0.01,
                                            ];
                                        } else if proj_mut.pierce_level == 0
                                            || pierced.len() >= pierce_cap
                                        {
                                            mark_removed = true;
                                        } else {
                                            // Keep flying with pre-collision velocity.
                                            self.entities[idx].vel = pre_vel;
                                        }
                                    }
                                    ProjectileKind::Fireball => {
                                        if !is_crystal {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: hit_id,
                                                damage: 6.0,
                                                src_pos: Some(pre_pos),
                                                knockback: kb_dir,
                                                fire_ticks: 0,
                                                effect: None,
                                            });
                                        }
                                        let pwr = proj_mut.explosion_power.max(1.0);
                                        pending_explosion = Some((hit_pos, pwr, true, true));
                                        mark_removed = true;
                                    }
                                    ProjectileKind::SmallFireball => {
                                        if !is_crystal {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: hit_id,
                                                damage: 5.0,
                                                src_pos: Some(pre_pos),
                                                knockback: kb_dir,
                                                fire_ticks: 100,
                                                effect: None,
                                            });
                                        }
                                        mark_removed = true;
                                    }
                                    ProjectileKind::WitherSkull => {
                                        if !is_crystal {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: hit_id,
                                                damage: 8.0,
                                                src_pos: Some(pre_pos),
                                                knockback: kb_dir,
                                                fire_ticks: 0,
                                                effect: Some(ActiveEffect::new(
                                                    EffectId::WITHER,
                                                    200,
                                                    1,
                                                )),
                                            });
                                        }
                                        let pwr = proj_mut.explosion_power.max(1.0);
                                        pending_explosion = Some((hit_pos, pwr, false, true));
                                        mark_removed = true;
                                    }
                                    ProjectileKind::DragonFireball => {
                                        pending_clouds.push(DeferredCloudSpawn {
                                            dim,
                                            pos: hit_pos,
                                            radius: 3.0,
                                            duration: 600,
                                            wait_time: 0,
                                            effect_id: u16::from(EffectId::INSTANT_DAMAGE.0),
                                            amplifier: 1,
                                            owner_id: proj_mut.owner_id,
                                            radius_per_tick: (7.0 - 3.0) / 600.0,
                                        });
                                        mark_removed = true;
                                    }
                                    ProjectileKind::Potion => {
                                        pending_splashes.push(DeferredSplash {
                                            extra_effects: std::mem::take(
                                                &mut proj_mut.extra_effects,
                                            ),
                                            center: hit_pos,
                                            dim,
                                            radius: 4.0,
                                            effect_id: proj_mut.potion_effect_id,
                                            duration: proj_mut.effect_duration_ticks,
                                            amplifier: proj_mut.effect_amplifier,
                                            lingering: type_id == EntityTypeId::LINGERING_POTION,
                                        });
                                        mark_removed = true;
                                    }
                                    ProjectileKind::WindCharge
                                    | ProjectileKind::BreezeWindCharge => {
                                        let is_player_wc =
                                            proj_mut.kind == ProjectileKind::WindCharge;
                                        if !is_crystal && is_player_wc {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: hit_id,
                                                damage: 1.0,
                                                src_pos: Some(hit_pos),
                                                knockback: None,
                                                fire_ticks: 0,
                                                effect: None,
                                            });
                                        }
                                        pending_wind_bursts.push(DeferredWindBurst {
                                            center: hit_pos,
                                            dim,
                                            radius: if is_player_wc { 1.2 } else { 3.0 },
                                            strength: if is_player_wc { 0.6 } else { 0.7 },
                                            exclude_id: self_id,
                                        });
                                        mark_removed = true;
                                    }
                                    ProjectileKind::ShulkerBullet => {
                                        if !is_crystal {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: hit_id,
                                                damage: 4.0,
                                                src_pos: Some(pre_pos),
                                                knockback: kb_dir,
                                                fire_ticks: 0,
                                                effect: Some(ActiveEffect::new(
                                                    EffectId::LEVITATION,
                                                    200,
                                                    0,
                                                )),
                                            });
                                        }
                                        mark_removed = true;
                                    }
                                    ProjectileKind::Snowball => {
                                        if !is_crystal {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: hit_id,
                                                damage: if is_blaze { 3.0 } else { 0.0 },
                                                src_pos: Some(pre_pos),
                                                knockback: kb_dir,
                                                fire_ticks: 0,
                                                effect: None,
                                            });
                                        }
                                        mark_removed = true;
                                    }
                                    ProjectileKind::Egg => {
                                        if !is_crystal {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: hit_id,
                                                damage: 0.0,
                                                src_pos: Some(pre_pos),
                                                knockback: kb_dir,
                                                fire_ticks: 0,
                                                effect: None,
                                            });
                                        }
                                        mark_removed = true;
                                    }
                                    ProjectileKind::LlamaSpit => {
                                        if !is_crystal {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: hit_id,
                                                damage: 1.0,
                                                src_pos: Some(pre_pos),
                                                knockback: kb_dir,
                                                fire_ticks: 0,
                                                effect: None,
                                            });
                                        }
                                        mark_removed = true;
                                    }
                                    ProjectileKind::EnderPearl => {
                                        if let Some(oid) = proj_mut.owner_id {
                                            pending_pearl_tp.push((oid, hit_pos));
                                        }
                                        mark_removed = true;
                                    }
                                    ProjectileKind::ExperienceBottle => {
                                        let xp = 3
                                            + (splitmix64_local(u64::from(age) ^ (self_id as u64))
                                                % 9)
                                                as u32;
                                        pending_xp_orbs.push((hit_pos, xp));
                                        mark_removed = true;
                                    }
                                    ProjectileKind::FireworkRocket => {
                                        mark_removed = true;
                                    }
                                }
                            }
                        } else if horiz || vert {
                            events.projectile_landed(pos, proj.owner_id);
                            if let EntityKindState::Projectile(ref mut proj_mut) =
                                self.entities[idx].kind
                            {
                                match proj_mut.kind {
                                    ProjectileKind::Snowball
                                    | ProjectileKind::Egg
                                    | ProjectileKind::LlamaSpit => {
                                        mark_removed = true;
                                    }
                                    ProjectileKind::EnderPearl => {
                                        if let Some(oid) = proj_mut.owner_id {
                                            pending_pearl_tp.push((oid, pos));
                                        }
                                        mark_removed = true;
                                    }
                                    ProjectileKind::ExperienceBottle => {
                                        let xp = 3
                                            + (splitmix64_local(u64::from(age) ^ (self_id as u64))
                                                % 9)
                                                as u32;
                                        pending_xp_orbs.push((pos, xp));
                                        mark_removed = true;
                                    }
                                    ProjectileKind::Potion => {
                                        pending_splashes.push(DeferredSplash {
                                            extra_effects: std::mem::take(
                                                &mut proj_mut.extra_effects,
                                            ),
                                            center: pos,
                                            dim,
                                            radius: 4.0,
                                            effect_id: proj_mut.potion_effect_id,
                                            duration: proj_mut.effect_duration_ticks,
                                            amplifier: proj_mut.effect_amplifier,
                                            lingering: type_id == EntityTypeId::LINGERING_POTION,
                                        });
                                        mark_removed = true;
                                    }
                                    ProjectileKind::WindCharge
                                    | ProjectileKind::BreezeWindCharge => {
                                        let is_player_wc =
                                            proj_mut.kind == ProjectileKind::WindCharge;
                                        pending_wind_bursts.push(DeferredWindBurst {
                                            center: pos,
                                            dim,
                                            radius: if is_player_wc { 1.2 } else { 3.0 },
                                            strength: if is_player_wc { 0.6 } else { 0.7 },
                                            exclude_id: self_id,
                                        });
                                        mark_removed = true;
                                    }
                                    ProjectileKind::Fireball | ProjectileKind::WitherSkull => {
                                        let power = proj_mut.explosion_power.max(1.0);
                                        let fire = proj_mut.kind == ProjectileKind::Fireball;
                                        mark_removed = true;
                                        pending_explosion = Some((pos, power, fire, true));
                                    }
                                    ProjectileKind::SmallFireball => {
                                        let bp = BlockPos {
                                            x: pos[0].floor() as i32,
                                            y: pos[1].floor() as i32,
                                            z: pos[2].floor() as i32,
                                        };
                                        if world.get_block(bp).is_ok_and(blocks::is_air)
                                            && let Some(fire_id) = block_from_name("fire")
                                            && let Some(fire_st) = blocks::default_state(fire_id)
                                        {
                                            pending_place_block = Some((bp, fire_st));
                                        }
                                        mark_removed = true;
                                    }
                                    ProjectileKind::DragonFireball => {
                                        pending_clouds.push(DeferredCloudSpawn {
                                            dim,
                                            pos,
                                            radius: 3.0,
                                            duration: 600,
                                            wait_time: 0,
                                            effect_id: u16::from(EffectId::INSTANT_DAMAGE.0),
                                            amplifier: 1,
                                            owner_id: proj_mut.owner_id,
                                            radius_per_tick: (7.0 - 3.0) / 600.0,
                                        });
                                        mark_removed = true;
                                    }
                                    ProjectileKind::ShulkerBullet
                                    | ProjectileKind::FireworkRocket => {
                                        mark_removed = true;
                                    }
                                    ProjectileKind::Arrow
                                    | ProjectileKind::SpectralArrow
                                    | ProjectileKind::Trident => {
                                        proj_mut.in_ground = true;
                                        proj_mut.shake_ticks = 7;
                                        clear_vel = true;
                                    }
                                }
                            }
                        }
                    }
                    if age >= 1200 {
                        mark_removed = true;
                    }
                }
                EntityKindState::AreaEffectCloud(cloud) => {
                    let extra = self.cloud_extra.get(&self_id).cloned().unwrap_or_default();
                    let wait_time = cloud.wait_time;
                    let duration = cloud.duration;
                    let eff_raw = cloud.effect_id;
                    if age >= wait_time + duration {
                        mark_removed = true;
                    } else if age >= wait_time {
                        if extra.radius_per_tick != 0.0 {
                            cloud.radius += extra.radius_per_tick;
                            if cloud.radius < 0.5 {
                                mark_removed = true;
                            }
                        }
                        let ready_pulse =
                            (wait_time == 0 && age == 1) || (age - wait_time).is_multiple_of(5);
                        if !mark_removed && ready_pulse {
                            let reapp = if extra.reapplication_delay > 0 {
                                extra.reapplication_delay
                            } else {
                                10
                            };
                            let victims = self.cloud_victims.entry(self_id).or_default();
                            victims.retain(|&(_, exp)| exp > age);
                            if let Some(eff_id) = u8::try_from(eff_raw)
                                .ok()
                                .map(EffectId)
                                .filter(|e| e.is_valid())
                            {
                                for (tid, is_undead) in cloud_hits {
                                    if victims.iter().any(|&(vid, _)| vid == tid) {
                                        continue;
                                    }
                                    victims.push((tid, age + reapp));
                                    for effect in std::iter::once(ActiveEffect::new(
                                        eff_id,
                                        100,
                                        cloud.amplifier,
                                    ))
                                    .chain(cloud.extra_effects.iter().copied())
                                    {
                                        let eff_id = effect.id;
                                        let amp = effect.amplifier;
                                        if eff_id == EffectId::INSTANT_DAMAGE
                                            || eff_id == EffectId::INSTANT_HEALTH
                                        {
                                            let is_heal = eff_id == EffectId::INSTANT_HEALTH;
                                            let heals_target =
                                                (is_heal && !is_undead) || (!is_heal && is_undead);
                                            if heals_target {
                                                let heal_amt = f32::from(2_u16 << amp.min(3));
                                                pending_hits.push(DeferredProjHit {
                                                    target_id: tid,
                                                    damage: -heal_amt,
                                                    src_pos: None,
                                                    knockback: None,
                                                    fire_ticks: 0,
                                                    effect: None,
                                                });
                                            } else {
                                                let dmg = f32::from(3_u16 << amp.min(3));
                                                pending_hits.push(DeferredProjHit {
                                                    target_id: tid,
                                                    damage: dmg,
                                                    src_pos: Some(pos),
                                                    knockback: None,
                                                    fire_ticks: 0,
                                                    effect: None,
                                                });
                                            }
                                        } else {
                                            pending_hits.push(DeferredProjHit {
                                                target_id: tid,
                                                damage: 0.0,
                                                src_pos: None,
                                                knockback: None,
                                                fire_ticks: 0,
                                                effect: Some(effect),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                EntityKindState::LightningBolt(bolt) => {
                    if bolt.life_ticks == 0 {
                        mark_removed = true;
                    } else {
                        bolt.life_ticks -= 1;
                    }
                }
                EntityKindState::GenericMisc if type_id == EntityTypeId::EVOKER_FANGS => {
                    if age == 14 {
                        for fid in fang_hits {
                            pending_hits.push(DeferredProjHit {
                                target_id: fid,
                                damage: 6.0,
                                src_pos: Some(pos),
                                knockback: None,
                                fire_ticks: 0,
                                effect: None,
                            });
                        }
                    } else if age >= 22 {
                        mark_removed = true;
                    }
                }
                _ => {
                    let _ = type_id;
                }
            }

            if clear_vel {
                self.entities[idx].vel = [0.0; 3];
            }
            if mark_removed {
                self.entities[idx].removed = true;
            }
            if let Some((land_pos, state)) = pending_place_block {
                let _ = world.set_block(land_pos, state);
            }
            if let Some((epos, power, fire, break_blocks)) = pending_explosion {
                let _ = events.trigger_explosion(epos, power, fire, break_blocks);
            }
        }

        // Apply EndCrystal destruction from projectile hits.
        for (cid, cpos) in pending_crystal_breaks {
            if let Some(c) = self.entities.iter_mut().find(|e| e.id == cid && !e.removed) {
                c.removed = true;
                let _ = events.trigger_explosion(cpos, 6.0, false, true);
            }
        }

        for (dim, pos) in lightning {
            if self
                .spawn_entity(EntityTypeId::LIGHTNING_BOLT, dim, pos)
                .is_ok()
            {
                for e in &mut self.entities {
                    if e.dimension == dim
                        && matches!(
                            e.kind,
                            EntityKindState::Mob(_)
                                | EntityKindState::Mount(_)
                                | EntityKindState::Player { .. }
                        )
                        && e.is_alive()
                        && !e.meta().fire_immune
                        && (e.pos[0] - pos[0]).abs() <= 3.0
                        && (e.pos[2] - pos[2]).abs() <= 3.0
                        && (-3.0..=9.0).contains(&(e.pos[1] - pos[1]))
                    {
                        e.fire_ticks = e.fire_ticks.max(160);
                        if let Some(hit) = pending_hits.iter_mut().find(|hit| hit.target_id == e.id)
                        {
                            hit.damage += 5.0;
                        } else {
                            pending_hits.push(DeferredProjHit {
                                target_id: e.id,
                                damage: 5.0,
                                src_pos: Some(pos),
                                knockback: None,
                                fire_ticks: 160,
                                effect: None,
                            });
                        }
                    }
                }
            }
        }

        // Apply deferred projectile & cloud hits/effects.
        for hit in pending_hits {
            if let Some(target) = self
                .entities
                .iter_mut()
                .find(|e| e.id == hit.target_id && !e.removed)
            {
                if hit.damage < 0.0 {
                    if target.health > 0.0 {
                        target.health = (target.health - hit.damage).min(target.max_health);
                        target.data.set_health(target.health);
                    }
                } else if hit.damage > 0.0 {
                    let applied = target.apply_damage_kind(
                        hit.damage,
                        hit.src_pos,
                        world_tick,
                        DamageKind::Projectile,
                    );
                    if applied > 0.0
                        && let Some(kb) = hit.knockback
                    {
                        target.vel[0] += kb[0];
                        target.vel[1] += kb[1];
                        target.vel[2] += kb[2];
                    }
                    // The player host still has to resolve defensive effects
                    // and the death or respawn flow on this same entity.
                    if target.health <= 0.0 && target.type_id != EntityTypeId::PLAYER {
                        target.removed = true;
                    }
                } else if let Some(kb) = hit.knockback {
                    target.vel[0] += kb[0];
                    target.vel[1] += kb[1];
                    target.vel[2] += kb[2];
                }
                if hit.fire_ticks > 0 && !target.meta().fire_immune {
                    target.fire_ticks = target.fire_ticks.max(hit.fire_ticks);
                    target.data.set_shared_flag(SHARED_FLAG_ON_FIRE, true);
                }
            }
            if let Some(eff) = hit.effect {
                self.apply_effect(hit.target_id, eff);
            }
        }

        // Apply splash potion area hits.
        for sp in pending_splashes {
            if sp.lingering {
                if let Ok(cid) =
                    self.spawn_entity(EntityTypeId::AREA_EFFECT_CLOUD, sp.dim, sp.center)
                    && let Some(c) = self.get_mut(cid)
                {
                    c.no_gravity = true;
                    c.kind = EntityKindState::AreaEffectCloud(AreaEffectCloudState {
                        extra_effects: sp.extra_effects,
                        radius: 3.0,
                        duration: 600,
                        wait_time: 10,
                        effect_id: sp.effect_id.unwrap_or(0),
                        amplifier: sp.amplifier,
                    });
                    self.set_cloud_extra(cid, None, -3.0 / 600.0, 10);
                }
                continue;
            }
            let Some(eff_raw) = sp.effect_id else {
                continue;
            };
            let Some(eff_id) = u8::try_from(eff_raw)
                .ok()
                .map(EffectId)
                .filter(|e| e.is_valid())
            else {
                continue;
            };
            let r2 = sp.radius * sp.radius;
            let targets: Vec<(i32, f64, bool)> = self
                .entities
                .iter()
                .filter(|e| {
                    !e.removed
                        && e.dimension == sp.dim
                        && e.is_alive()
                        && e.max_health > 0.0
                        && matches!(
                            e.kind,
                            EntityKindState::Player { .. }
                                | EntityKindState::Mob(_)
                                | EntityKindState::Mount(_)
                        )
                })
                .filter_map(|e| {
                    let dx = e.pos[0] - sp.center[0];
                    let dy = (e.pos[1] + 0.5) - sp.center[1];
                    let dz = e.pos[2] - sp.center[2];
                    let d2 = dx * dx + dy * dy + dz * dz;
                    if d2 <= r2 {
                        Some((e.id, d2.sqrt(), e.meta().is_undead))
                    } else {
                        None
                    }
                })
                .collect();
            for (tid, dist, is_undead) in targets {
                let scale = ((1.0 - dist / sp.radius) as f32).clamp(0.25, 1.0);
                let primary = ActiveEffect::new(
                    eff_id,
                    if sp.duration == 0 {
                        900
                    } else {
                        sp.duration.min(i32::MAX as u32) as i32
                    },
                    sp.amplifier,
                );
                for mut effect in std::iter::once(primary).chain(sp.extra_effects.iter().copied()) {
                    let eff_id = effect.id;
                    if eff_id == EffectId::INSTANT_DAMAGE || eff_id == EffectId::INSTANT_HEALTH {
                        let is_heal = eff_id == EffectId::INSTANT_HEALTH;
                        let heals_target = (is_heal && !is_undead) || (!is_heal && is_undead);
                        if let Some(t) =
                            self.entities.iter_mut().find(|e| e.id == tid && !e.removed)
                        {
                            if heals_target {
                                let heal = f32::from(4_u16 << effect.amplifier.min(4)) * scale;
                                t.health = (t.health + heal).min(t.max_health);
                                t.data.set_health(t.health);
                            } else {
                                let dmg = f32::from(6_u16 << effect.amplifier.min(4)) * scale;
                                let _ = t.apply_damage(dmg, Some(sp.center), world_tick);
                                if t.health <= 0.0 && t.type_id != EntityTypeId::PLAYER {
                                    t.removed = true;
                                }
                            }
                        }
                    } else {
                        if effect.duration >= 0 {
                            effect.duration =
                                ((effect.duration as f32) * scale).round().max(1.) as i32;
                        }
                        self.apply_effect(tid, effect);
                    }
                }
            }
        }

        // Apply wind charge knockback bursts.
        for wb in pending_wind_bursts {
            let _ = events.trigger_explosion(wb.center, wb.radius as f32, false, false);
            let r2 = wb.radius * wb.radius;
            for ent in &mut self.entities {
                if ent.removed
                    || ent.id == wb.exclude_id
                    || ent.dimension != wb.dim
                    || matches!(
                        ent.kind,
                        EntityKindState::AreaEffectCloud(_)
                            | EntityKindState::ItemFrame(_)
                            | EntityKindState::EndCrystal(_)
                    )
                {
                    continue;
                }
                let dx = ent.pos[0] - wb.center[0];
                let dy = (ent.pos[1] + 0.5) - wb.center[1];
                let dz = ent.pos[2] - wb.center[2];
                let d2 = dx * dx + dy * dy + dz * dz;
                if d2 <= r2 && has_block_los(world, wb.center, ent.eye_pos()) {
                    let d = d2.sqrt().max(0.1);
                    let falloff = (1.0 - d / wb.radius).max(0.25);
                    ent.vel[0] += (dx / d) * wb.strength * falloff;
                    ent.vel[1] += wb.strength * 0.9 * falloff;
                    ent.vel[2] += (dz / d) * wb.strength * falloff;
                    ent.on_ground = false;
                    ent.fall_distance = 0.0;
                }
            }
        }

        // Spawn lingering clouds from DragonFireball.
        for cs in pending_clouds {
            if let Ok(cid) = self.spawn_entity(EntityTypeId::AREA_EFFECT_CLOUD, cs.dim, cs.pos)
                && let Some(c) = self.get_mut(cid)
            {
                c.no_gravity = true;
                c.kind = EntityKindState::AreaEffectCloud(AreaEffectCloudState {
                    extra_effects: Vec::new(),
                    radius: cs.radius,
                    duration: cs.duration,
                    wait_time: cs.wait_time,
                    effect_id: cs.effect_id,
                    amplifier: cs.amplifier,
                });
                self.set_cloud_extra(cid, cs.owner_id, cs.radius_per_tick, 10);
            }
        }

        // Apply EnderPearl teleports + 5% Endermite spawn chance at owner's pre-TP position.
        let mut pearl_endermite_spawns: Vec<(DimensionId, [f64; 3])> = Vec::new();
        for (oid, tp_pos) in pending_pearl_tp {
            if let Some(owner) = self.entities.iter_mut().find(|e| e.id == oid && !e.removed) {
                if owner.pose == EntityPose::Sleeping {
                    continue;
                }
                let pre_tp = owner.pos;
                let odim = owner.dimension;
                if !owner.is_alive() || owner.dimension != world.dimension() {
                    continue;
                }
                self.pearl_teleports.push((oid, tp_pos));
                owner.pos = tp_pos;
                owner.vel = [0.0; 3];
                owner.fall_distance = 0.0;
                let _ = owner.apply_damage(5.0, None, world_tick);
                let roll = splitmix64_local(world_tick ^ (oid as u64) ^ tp_pos[0].to_bits());
                if enderpearl_should_spawn_endermite(((roll & 0xFFFF) as f32) / 65536.0) {
                    pearl_endermite_spawns.push((odim, pre_tp));
                }
            }
        }
        for (edim, epos) in pearl_endermite_spawns {
            let _ = self.spawn_entity(EntityTypeId::ENDERMITE, edim, epos);
        }

        // Spawn XP orbs from ExperienceBottle.
        for (xpos, amount) in pending_xp_orbs {
            let _ = events.spawn_xp_orb(xpos, amount);
        }

        // Eject passengers from activator rail.
        for vid in pending_eject_vehicle {
            if let Some(v) = self.entities.iter_mut().find(|e| e.id == vid) {
                let pax = core::mem::take(&mut v.passenger_ids);
                for pid in pax {
                    if let Some(p) = self.entities.iter_mut().find(|e| e.id == pid) {
                        p.riding_entity_id = None;
                    }
                }
            }
        }

        // Tick active status effects on living entities.
        self.tick_effects_if(world_tick, |e| e.can_tick(world));

        // Sync passenger positions to vehicles.
        let vehicle_positions: Vec<(i32, [f64; 3], f32)> = self
            .entities
            .iter()
            .filter(|e| !e.removed && !e.passenger_ids.is_empty())
            .map(|e| (e.id, e.pos, e.yaw))
            .collect();
        for (vid, vpos, vyaw) in vehicle_positions {
            for ent in &mut self.entities {
                if !ent.removed && ent.riding_entity_id == Some(vid) {
                    ent.pos = [vpos[0], vpos[1] + 0.5, vpos[2]];
                    ent.yaw = vyaw;
                    ent.vel = [0.0; 3];
                    ent.fall_distance = 0.0;
                }
            }
        }

        // Entity soft pushing + maxEntityCramming (`24` -> `6.0F` damage at `1/4` chance).
        // Paused mobs must be absent on both sides of a contact. Otherwise
        // they build up impulse every tick without moving apart or applying
        // drag, then shoot across the chunk when terrain becomes available.
        self.push_entities_if(self.max_entity_cramming, world_tick, |e| e.can_tick(world));

        self.mob_deaths.clear();
        for ent in self.purge_removed() {
            if ent.health <= 0.0 && ent.max_health > 0.0 && ent.meta().mob {
                events.mob_died(ent.id);
                if !ent.silent {
                    self.mob_deaths.push((ent.id, ent.type_id, ent.pos));
                }
            }
        }
    }

    /// Vanilla `LivingEntity.pushEntities` + `Entity.push` (`maxEntityCramming = 24` -> `6.0F` at `1/4` chance).
    pub fn push_entities_and_cramming(&mut self, max_entity_cramming: usize, world_tick: u64) {
        self.push_entities_if(max_entity_cramming, world_tick, |_| true);
    }

    fn push_entities_if(
        &mut self,
        max_entity_cramming: usize,
        world_tick: u64,
        active: impl Fn(&EntityInstance) -> bool,
    ) {
        let len = self.entities.len();
        let mut vel_deltas: Vec<[f64; 3]> = vec![[0.0; 3]; len];
        let mut cram_damages: Vec<usize> = Vec::new();

        // Cache each hitbox once. A sweep along X rules out distant pairs
        // before touching the much larger entity records. Prefix maxima
        // include wide and asymmetric hitboxes that start far to the left.
        let mut pushers = Vec::with_capacity(len);
        let mut bodies = vec![(0., 0., false); len];
        let mut candidates: Vec<_> = self
            .entities
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.is_alive()
                    && e.riding_entity_id.is_none()
                    && (e.max_health > 0.0
                        || matches!(
                            e.kind,
                            EntityKindState::Boat(_) | EntityKindState::Minecart(_)
                        ))
                    && active(e)
            })
            .map(|(i, e)| {
                let bounds = e.aabb();
                let vehicle = !e.passenger_ids.is_empty()
                    || matches!(
                        e.kind,
                        EntityKindState::Boat(_) | EntityKindState::Minecart(_)
                    );
                bodies[i] = (e.pos[0], e.pos[2], vehicle);
                if e.max_health > 0.0 {
                    pushers.push((i, bounds));
                }
                (i, e.dimension, bounds, f64::NEG_INFINITY)
            })
            .collect();
        candidates.sort_unstable_by(|a, b| a.2.min[0].total_cmp(&b.2.min[0]));
        let mut right = f64::NEG_INFINITY;
        for (_, _, bounds, end) in &mut candidates {
            right = right.max(bounds.max[0]);
            *end = right;
        }
        // The sweep sees neighbors in spatial order. Record one bit per
        // intersecting entity and consume low bits first to retain vector
        // order without sorting the same crowd once per pusher.
        let mut contacts = vec![0_u64; len.div_ceil(64)];
        for (i, aabb_i) in pushers {
            let ent_i = &self.entities[i];
            let first = candidates.partition_point(|entry| entry.3 <= aabb_i.min[0]);
            let mut count = 0;
            for &(j, dim, bounds, _) in &candidates[first..] {
                if bounds.min[0] >= aabb_i.max[0] {
                    break;
                }
                if i != j && dim == ent_i.dimension && bounds.intersects(&aabb_i) {
                    contacts[j / 64] |= 1 << (j % 64);
                    count += 1;
                }
            }
            if max_entity_cramming > 0
                && count >= max_entity_cramming
                && splitmix64_local(world_tick ^ (ent_i.id as u64)) & 3 == 0
            {
                cram_damages.push(i);
            }

            let (x, z, vehicle) = bodies[i];
            for (word, occupied) in contacts.iter_mut().enumerate() {
                let mut bits = std::mem::take(occupied);
                while bits != 0 {
                    let j = word * 64 + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    let (ox, oz, other_vehicle) = bodies[j];
                    let xa = ox - x;
                    let za = oz - z;
                    let mut dd = xa.abs().max(za.abs());
                    if dd >= 0.01 {
                        dd = dd.sqrt();
                        let pow = (1.0 / dd).min(1.0);
                        let px = (xa / dd) * pow * 0.05;
                        let pz = (za / dd) * pow * 0.05;
                        if !vehicle {
                            vel_deltas[i][0] -= px;
                            vel_deltas[i][2] -= pz;
                        }
                        if !other_vehicle {
                            vel_deltas[j][0] += px;
                            vel_deltas[j][2] += pz;
                        }
                    }
                }
            }
        }

        for (i, d) in vel_deltas.iter().enumerate() {
            if !self.entities[i].removed {
                self.entities[i].vel[0] += d[0];
                self.entities[i].vel[2] += d[2];
            }
        }
        for i in cram_damages {
            if !self.entities[i].removed {
                let _ = self.entities[i].apply_damage(CRAMMING_DAMAGE, None, world_tick);
                if self.entities[i].health <= 0.0
                    && self.entities[i].type_id != EntityTypeId::PLAYER
                {
                    self.entities[i].removed = true;
                }
            }
        }
    }
}

/// Vanilla `ThrownEnderpearl`: 5% chance (`roll_unit < 0.05`) to spawn an Endermite.
#[inline]
pub fn enderpearl_should_spawn_endermite(roll_unit: f32) -> bool {
    roll_unit < 0.05
}

#[inline]
const fn splitmix64_local(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline]
fn update_projectile_rotation(ent: &mut EntityInstance) {
    let h_dist = (ent.vel[0] * ent.vel[0] + ent.vel[2] * ent.vel[2]).sqrt();
    if h_dist > 1.0e-6 || ent.vel[1].abs() > 1.0e-6 {
        ent.yaw = (ent.vel[0].atan2(ent.vel[2]) * (180.0 / std::f64::consts::PI)) as f32;
        ent.pitch = (ent.vel[1].atan2(h_dist) * (180.0 / std::f64::consts::PI)) as f32;
    }
}

fn has_block_los(world: &dyn WorldAccess, from: [f64; 3], to: [f64; 3]) -> bool {
    let min_x = from[0].min(to[0]).floor() as i32;
    let max_x = from[0].max(to[0]).floor() as i32;
    let min_y = from[1].min(to[1]).floor() as i32;
    let max_y = from[1].max(to[1]).floor() as i32;
    let min_z = from[2].min(to[2]).floor() as i32;
    let max_z = from[2].max(to[2]).floor() as i32;
    let mut boxes = Vec::new();
    for bx in min_x..=max_x {
        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                let bp = BlockPos {
                    x: bx,
                    y: by,
                    z: bz,
                };
                if let Ok(state) = world.get_block(bp)
                    && blocks_motion(state)
                {
                    boxes.clear();
                    for &sid in collision_shapes(state) {
                        if let Some(box_def) = shape_box(sid) {
                            boxes.push(EntityAabb {
                                min: [
                                    f64::from(bx) + f64::from(box_def.min[0]),
                                    f64::from(by) + f64::from(box_def.min[1]),
                                    f64::from(bz) + f64::from(box_def.min[2]),
                                ],
                                max: [
                                    f64::from(bx) + f64::from(box_def.max[0]),
                                    f64::from(by) + f64::from(box_def.max[1]),
                                    f64::from(bz) + f64::from(box_def.max[2]),
                                ],
                            });
                        }
                    }
                    for b in &boxes {
                        if ray_intersect_aabb(from, to, b).is_some() {
                            return false;
                        }
                    }
                }
            }
        }
    }
    true
}

impl EntityShardManager {
    fn step_fishing_hook_at(&mut self, idx: usize, world: &dyn WorldAccess, world_tick: u64) {
        let self_id = self.entities[idx].id;
        let dim = self.entities[idx].dimension;
        let fb_state = match self.entities[idx].kind {
            EntityKindState::FishingBobber(fb) => fb,
            _ => return,
        };
        let mut data = self
            .fishing_extra
            .get(&self_id)
            .copied()
            .unwrap_or_else(|| {
                let mut d = FishingHookData::new(fb_state.owner_id, 0, 0, i64::from(self_id));
                d.hooked_entity = fb_state.hooked_entity;
                d.biting = fb_state.biting;
                d
            });

        // Owner & 32-block tether check (`shouldStopFishing`).
        let owner_ok = self
            .entities
            .iter()
            .find(|e| e.id == data.owner_id && !e.removed)
            .is_some_and(|owner| {
                if !owner.is_alive() || owner.dimension != dim {
                    return false;
                }
                if let EntityKindState::Player {
                    held_item: Some(item),
                    ..
                } = owner.kind
                    && items::item_name(item) != Some("fishing_rod")
                {
                    return false;
                }
                let hpos = self.entities[idx].pos;
                let dx = hpos[0] - owner.pos[0];
                let dy = hpos[1] - owner.pos[1];
                let dz = hpos[2] - owner.pos[2];
                dx * dx + dy * dy + dz * dz <= 1024.0
            });
        if !owner_ok {
            self.entities[idx].removed = true;
            return;
        }

        self.entities[idx].age_ticks = self.entities[idx].age_ticks.saturating_add(1);
        let age = self.entities[idx].age_ticks;
        if self.entities[idx].on_ground {
            data.life = data.life.saturating_add(1);
            if data.life >= 1200 {
                self.entities[idx].removed = true;
                self.fishing_extra.insert(self_id, data);
                return;
            }
        } else {
            data.life = 0;
        }

        let pos = self.entities[idx].pos;
        let block_pos = BlockPos {
            x: pos[0].floor() as i32,
            y: pos[1].floor() as i32,
            z: pos[2].floor() as i32,
        };
        let liquid_height = world
            .get_block(block_pos)
            .ok()
            .and_then(|st| {
                let fs = FluidState::from_block_state(st);
                (fs.family() == Some(FluidFamily::Water)).then(|| fs.height_at(world, block_pos))
            })
            .unwrap_or(0.0);
        let is_in_water = liquid_height > 0.0;
        self.entities[idx].in_water = is_in_water;

        let mut early_return = false;
        match data.state {
            FishingHookState::Flying => {
                if data.hooked_entity.is_some() {
                    self.entities[idx].vel = [0.0; 3];
                    data.state = FishingHookState::HookedInEntity;
                    early_return = true;
                } else if is_in_water {
                    self.entities[idx].vel[0] *= 0.3;
                    self.entities[idx].vel[1] *= 0.2;
                    self.entities[idx].vel[2] *= 0.3;
                    data.state = FishingHookState::Bobbing;
                    early_return = true;
                } else {
                    let end = [
                        pos[0] + self.entities[idx].vel[0],
                        pos[1] + self.entities[idx].vel[1],
                        pos[2] + self.entities[idx].vel[2],
                    ];
                    let mut best: Option<(f64, i32)> = None;
                    for cand in &self.entities {
                        if cand.removed || cand.id == self_id || cand.dimension != dim {
                            continue;
                        }
                        if cand.id == data.owner_id && age < 5 {
                            continue;
                        }
                        let is_item = matches!(cand.kind, EntityKindState::Item(_));
                        let can_hit = is_item
                            || (cand.is_alive()
                                && cand.max_health > 0.0
                                && !matches!(
                                    cand.kind,
                                    EntityKindState::Projectile(_)
                                        | EntityKindState::FishingBobber(_)
                                        | EntityKindState::AreaEffectCloud(_)
                                        | EntityKindState::LightningBolt(_)
                                        | EntityKindState::FallingBlock(_)
                                ));
                        if !can_hit {
                            continue;
                        }
                        let mut box_c = cand.aabb();
                        let margin = 0.425;
                        box_c.min[0] -= margin;
                        box_c.min[1] -= margin;
                        box_c.min[2] -= margin;
                        box_c.max[0] += margin;
                        box_c.max[1] += margin;
                        box_c.max[2] += margin;
                        if let Some(t) = ray_intersect_aabb(pos, end, &box_c)
                            && best.is_none_or(|(bt, _)| t < bt)
                        {
                            best = Some((t, cand.id));
                        }
                    }
                    if let Some((_, hid)) = best {
                        data.hooked_entity = Some(hid);
                    }
                }
            }
            FishingHookState::HookedInEntity => {
                if let Some(hid) = data.hooked_entity {
                    if let Some(target_pos) = self
                        .entities
                        .iter()
                        .find(|e| e.id == hid && !e.removed && e.dimension == dim)
                        .map(|t| {
                            let (_, th) = t.dimensions();
                            [t.pos[0], t.pos[1] + th * 0.8, t.pos[2]]
                        })
                    {
                        self.entities[idx].pos = target_pos;
                    } else {
                        data.hooked_entity = None;
                        data.state = FishingHookState::Flying;
                    }
                }
                early_return = true;
            }
            FishingHookState::Bobbing => {
                let vel = self.entities[idx].vel;
                let mut force = pos[1] + vel[1] - f64::from(block_pos.y) - f64::from(liquid_height);
                if force.abs() < 0.01 && force != 0.0 {
                    force += force.signum() * 0.1;
                }
                let rf = f64::from(data.rng.next_float());
                self.entities[idx].vel = [vel[0] * 0.9, vel[1] - force * rf * 0.2, vel[2] * 0.9];
                if data.nibble == 0 && data.time_until_hooked <= 0 {
                    data.open_water = true;
                } else {
                    data.open_water = data.open_water
                        && data.out_of_water_time < 10
                        && FishingHookData::calculate_open_water(world, block_pos);
                }
                if is_in_water {
                    data.out_of_water_time = data.out_of_water_time.saturating_sub(1);
                    if data.biting {
                        let mut sync_rng = JavaLcg::new(i64::from(self_id) ^ (world_tick as i64));
                        let r1 = f64::from(sync_rng.next_float());
                        let r2 = f64::from(sync_rng.next_float());
                        self.entities[idx].vel[1] += -0.1 * r1 * r2;
                    }
                    data.tick_catching_fish(world, block_pos);
                } else {
                    data.out_of_water_time = (data.out_of_water_time + 1).min(10);
                }
            }
        }

        if !early_return {
            if !is_in_water && !self.entities[idx].on_ground && data.hooked_entity.is_none() {
                self.entities[idx].vel[1] -= PROJECTILE_GRAVITY;
            }
            let (w, h) = self.entities[idx].dimensions();
            let (next_pos, next_vel, on_ground, horiz, vert) = move_with_collision(
                self.entities[idx].pos,
                self.entities[idx].vel,
                w,
                h,
                0.0,
                world,
                None,
            );
            self.entities[idx].pos = next_pos;
            self.entities[idx].vel = next_vel;
            self.entities[idx].on_ground = on_ground;
            self.entities[idx].horizontal_collision = horiz;
            self.entities[idx].vertical_collision = vert;
            update_projectile_rotation(&mut self.entities[idx]);
            if data.state == FishingHookState::Flying && (on_ground || horiz) {
                self.entities[idx].vel = [0.0; 3];
            }
            self.entities[idx].vel[0] *= 0.92;
            self.entities[idx].vel[1] *= 0.92;
            self.entities[idx].vel[2] *= 0.92;
        }

        if let EntityKindState::FishingBobber(ref mut fb) = self.entities[idx].kind {
            fb.owner_id = data.owner_id;
            fb.hooked_entity = data.hooked_entity;
            fb.biting = data.biting;
        }
        self.entities[idx].data.set(
            8,
            EntityDataValue::Int(data.hooked_entity.map_or(0, |id| id + 1)),
        );
        self.entities[idx]
            .data
            .set(9, EntityDataValue::Boolean(data.biting));
        self.fishing_extra.insert(self_id, data);
    }

    fn step_firework_rocket_at(
        &mut self,
        idx: usize,
        world: &dyn WorldAccess,
    ) -> Vec<(i32, f32, [f64; 3])> {
        let self_id = self.entities[idx].id;
        let dim = self.entities[idx].dimension;
        let mut data = self
            .firework_extra
            .get(&self_id)
            .copied()
            .unwrap_or_else(|| FireworkRocketData::new(1, 0, i64::from(self_id)));

        let mut entity_hit = false;
        let pre_pos = self.entities[idx].pos;
        if let Some(aid) = data.attached_entity_id {
            let attached_state = self
                .entities
                .iter_mut()
                .find(|e| e.id == aid && !e.removed && e.dimension == dim)
                .map(|target| {
                    let is_fall_flying = matches!(
                        target.kind,
                        EntityKindState::Player {
                            fall_flying: true,
                            ..
                        }
                    ) || target.pose == EntityPose::FallFlying;
                    if is_fall_flying {
                        let look = look_vector(target.yaw, target.pitch);
                        apply_elytra_firework_boost(&mut target.vel, look);
                    }
                    (target.pos, target.vel)
                });
            if let Some((tpos, tvel)) = attached_state {
                self.entities[idx].pos = tpos;
                self.entities[idx].vel = tvel;
            }
            let cur_pos = self.entities[idx].pos;
            let end_pos = [
                cur_pos[0] + self.entities[idx].vel[0],
                cur_pos[1] + self.entities[idx].vel[1],
                cur_pos[2] + self.entities[idx].vel[2],
            ];
            for cand in &self.entities {
                if cand.removed
                    || cand.id == self_id
                    || cand.id == aid
                    || Some(cand.id) == data.owner_id
                    || cand.dimension != dim
                    || !cand.is_alive()
                    || cand.max_health <= 0.0
                    || matches!(
                        cand.kind,
                        EntityKindState::Projectile(_)
                            | EntityKindState::Item(_)
                            | EntityKindState::XpOrb(_)
                            | EntityKindState::AreaEffectCloud(_)
                            | EntityKindState::FallingBlock(_)
                            | EntityKindState::LightningBolt(_)
                            | EntityKindState::FishingBobber(_)
                    )
                {
                    continue;
                }
                let mut box_c = cand.aabb();
                let margin = 0.425;
                box_c.min[0] -= margin;
                box_c.min[1] -= margin;
                box_c.min[2] -= margin;
                box_c.max[0] += margin;
                box_c.max[1] += margin;
                box_c.max[2] += margin;
                if ray_intersect_aabb(cur_pos, end_pos, &box_c).is_some() {
                    entity_hit = true;
                    break;
                }
            }
        } else {
            if !data.shot_at_angle {
                let horiz_accel = if self.entities[idx].horizontal_collision {
                    1.0
                } else {
                    1.15
                };
                self.entities[idx].vel[0] *= horiz_accel;
                self.entities[idx].vel[1] += 0.04;
                self.entities[idx].vel[2] *= horiz_accel;
            }
            let hand_vel = self.entities[idx].vel;
            let (w, h) = self.entities[idx].dimensions();
            let (next_pos, _, on_ground, horiz, vert) =
                move_with_collision(pre_pos, hand_vel, w, h, 0.0, world, None);
            self.entities[idx].pos = next_pos;
            self.entities[idx].on_ground = on_ground;
            self.entities[idx].horizontal_collision = horiz;
            self.entities[idx].vertical_collision = vert;
            self.entities[idx].vel = hand_vel;

            let age = self.entities[idx].age_ticks;
            for cand in &self.entities {
                if cand.removed || cand.id == self_id || cand.dimension != dim {
                    continue;
                }
                if data.owner_id == Some(cand.id) && age < 5 {
                    continue;
                }
                if !cand.is_alive()
                    || cand.max_health <= 0.0
                    || matches!(
                        cand.kind,
                        EntityKindState::Projectile(_)
                            | EntityKindState::Item(_)
                            | EntityKindState::XpOrb(_)
                            | EntityKindState::AreaEffectCloud(_)
                            | EntityKindState::FallingBlock(_)
                            | EntityKindState::LightningBolt(_)
                            | EntityKindState::FishingBobber(_)
                    )
                {
                    continue;
                }
                let mut box_c = cand.aabb();
                let margin = 0.425;
                box_c.min[0] -= margin;
                box_c.min[1] -= margin;
                box_c.min[2] -= margin;
                box_c.max[0] += margin;
                box_c.max[1] += margin;
                box_c.max[2] += margin;
                if ray_intersect_aabb(pre_pos, next_pos, &box_c).is_some() {
                    entity_hit = true;
                    break;
                }
            }
        }

        update_projectile_rotation(&mut self.entities[idx]);
        data.life = data.life.saturating_add(1);
        self.entities[idx].age_ticks = self.entities[idx].age_ticks.saturating_add(1);

        let block_hit =
            self.entities[idx].horizontal_collision || self.entities[idx].vertical_collision;
        let should_explode =
            entity_hit || (block_hit && data.star_count > 0) || data.life > data.lifetime;

        let mut hits = Vec::new();
        if should_explode {
            let rocket_pos = self.entities[idx].pos;
            self.entities[idx].removed = true;
            let base_damage = data.base_explosion_damage();
            if base_damage > 0.0 {
                if let Some(aid) = data.attached_entity_id {
                    hits.push((aid, base_damage, rocket_pos));
                }
                for cand in &self.entities {
                    if cand.removed
                        || cand.id == self_id
                        || Some(cand.id) == data.attached_entity_id
                        || cand.dimension != dim
                        || !cand.is_alive()
                        || cand.max_health <= 0.0
                        || !matches!(
                            cand.kind,
                            EntityKindState::Player { .. }
                                | EntityKindState::Mob(_)
                                | EntityKindState::Mount(_)
                        )
                    {
                        continue;
                    }
                    let dx = cand.pos[0] - rocket_pos[0];
                    let dy = cand.pos[1] - rocket_pos[1];
                    let dz = cand.pos[2] - rocket_pos[2];
                    let d2 = dx * dx + dy * dy + dz * dz;
                    if d2 <= 25.0 {
                        let (_, ch) = cand.dimensions();
                        let visible = has_block_los(world, rocket_pos, cand.pos)
                            || has_block_los(
                                world,
                                rocket_pos,
                                [cand.pos[0], cand.pos[1] + ch * 0.5, cand.pos[2]],
                            );
                        if visible {
                            let dmg =
                                firework_explosion_damage_at_distance(data.star_count, d2.sqrt());
                            if dmg > 0.0 {
                                hits.push((cand.id, dmg, rocket_pos));
                            }
                        }
                    }
                }
            }
        }

        self.firework_extra.insert(self_id, data);
        hits
    }
}

/// Swept segment `[start, end]` vs `aabb` slab intersection returning earliest `t in [0.0, 1.0]`.
pub fn ray_intersect_aabb(start: [f64; 3], end: [f64; 3], aabb: &EntityAabb) -> Option<f64> {
    let mut tmin = 0.0_f64;
    let mut tmax = 1.0_f64;
    for axis in 0..3 {
        let d = end[axis] - start[axis];
        if d.abs() < 1.0e-12 {
            if start[axis] < aabb.min[axis] || start[axis] > aabb.max[axis] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (aabb.min[axis] - start[axis]) * inv;
            let mut t2 = (aabb.max[axis] - start[axis]) * inv;
            if t1 > t2 {
                core::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

#[inline]
fn is_rail_block(state: VanillaBlockState) -> Option<&'static str> {
    let bid = state_to_block(state)?;
    let meta = blocks::block_meta(bid)?;
    match meta.name {
        "rail" | "powered_rail" | "detector_rail" | "activator_rail" => Some(meta.name),
        _ => None,
    }
}

#[inline]
fn rail_exits(shape: &str) -> ([i32; 3], [i32; 3]) {
    match shape {
        "north_south" => ([0, 0, -1], [0, 0, 1]),
        "east_west" => ([-1, 0, 0], [1, 0, 0]),
        "ascending_east" => ([-1, -1, 0], [1, 0, 0]),
        "ascending_west" => ([-1, 0, 0], [1, -1, 0]),
        "ascending_north" => ([0, 0, -1], [0, -1, 0]),
        "ascending_south" => ([0, -1, 0], [0, 0, 1]),
        "south_east" => ([0, 0, 1], [1, 0, 0]),
        "south_west" => ([0, 0, 1], [-1, 0, 0]),
        "north_west" => ([0, 0, -1], [-1, 0, 0]),
        "north_east" => ([0, 0, -1], [1, 0, 0]),
        _ => ([0, 0, -1], [0, 0, 1]),
    }
}

fn find_rail_pos(
    world: &dyn WorldAccess,
    pos: [f64; 3],
) -> Option<(BlockPos, VanillaBlockState, &'static str)> {
    let xt = pos[0].floor() as i32;
    let yt = pos[1].floor() as i32;
    let zt = pos[2].floor() as i32;
    let p_cur = BlockPos {
        x: xt,
        y: yt,
        z: zt,
    };
    if let Ok(st) = world.get_block(p_cur)
        && let Some(name) = is_rail_block(st)
    {
        return Some((p_cur, st, name));
    }
    let p_below = BlockPos {
        x: xt,
        y: yt - 1,
        z: zt,
    };
    if let Ok(st) = world.get_block(p_below)
        && let Some(name) = is_rail_block(st)
    {
        return Some((p_below, st, name));
    }
    None
}

struct MinecartStepOutcome {
    removed: bool,
    explosion: Option<([f64; 3], f32, bool, bool)>,
    eject_passengers: bool,
}

fn step_minecart_physics(
    entity: &mut EntityInstance,
    world: &mut dyn WorldAccess,
    hard: &[HardCollider],
    speed_limit: u16,
) -> MinecartStepOutcome {
    entity.age_ticks = entity.age_ticks.saturating_add(1);
    entity.invulnerable_ticks = entity.invulnerable_ticks.saturating_sub(1);

    let feet_block = BlockPos {
        x: entity.pos[0].floor() as i32,
        y: entity.pos[1].floor() as i32,
        z: entity.pos[2].floor() as i32,
    };
    let feet_state = world
        .get_block(feet_block)
        .unwrap_or(VanillaBlockState::AIR);
    entity.in_water = fluid_at(feet_state).is_some_and(|(f, _, _)| f.is_water());
    entity.in_lava = fluid_at(feet_state).is_some_and(|(f, _, _)| f.is_lava());

    let mut eject_passengers = false;
    let mut explode_tnt = false;
    if let EntityKindState::Minecart(ref mut mc) = entity.kind {
        if mc.kind == MinecartKind::Tnt && mc.tnt_fuse >= 0 {
            if mc.tnt_fuse == 0 {
                explode_tnt = true;
            } else {
                mc.tnt_fuse -= 1;
            }
        }
        if mc.kind == MinecartKind::Furnace && mc.fuel_ticks > 0 {
            mc.fuel_ticks -= 1;
            let hspd = (entity.vel[0] * entity.vel[0] + entity.vel[2] * entity.vel[2]).sqrt();
            if hspd > 1.0e-4 {
                entity.vel[0] += (entity.vel[0] / hspd) * 0.04;
                entity.vel[2] += (entity.vel[2] / hspd) * 0.04;
            } else {
                let rad = f64::from(entity.yaw).to_radians();
                entity.vel[0] += -rad.sin() * 0.04;
                entity.vel[2] += rad.cos() * 0.04;
            }
        }
    }
    if explode_tnt {
        return MinecartStepOutcome {
            removed: true,
            explosion: Some((entity.pos, 4.0, false, true)),
            eject_passengers: false,
        };
    }

    let max_speed =
        f64::from(speed_limit.clamp(1, 1000)) / if entity.in_water { 40.0 } else { 20.0 };
    if find_rail_pos(world, entity.pos).is_some() {
        eject_passengers = vehicles::NewMinecartBehavior::travel(entity, world, hard, max_speed);
    } else {
        // Off-rail physics: gravity, clamped speed, 0.5 ground drag / 0.95 air drag.
        if !entity.no_gravity {
            let g = if entity.in_water {
                0.005
            } else {
                VEHICLE_GRAVITY
            };
            entity.vel[1] = (entity.vel[1] - g).max(TERMINAL_FALL_SPEED);
        }
        entity.vel[0] = entity.vel[0].clamp(-max_speed, max_speed);
        entity.vel[2] = entity.vel[2].clamp(-max_speed, max_speed);
        if entity.on_ground {
            entity.vel[0] *= 0.5;
            entity.vel[2] *= 0.5;
        }
        let (w, h) = entity.dimensions();
        let (next_pos, next_vel, on_ground, horiz_col, vert_col) = move_with_collision(
            entity.pos,
            entity.vel,
            w,
            h,
            0.0,
            world,
            Some((entity, hard)),
        );
        if next_pos[1] < entity.pos[1] {
            entity.fall_distance += (entity.pos[1] - next_pos[1]) as f32;
        }
        entity.pos = next_pos;
        entity.vel = next_vel;
        entity.on_ground = on_ground;
        entity.horizontal_collision = horiz_col;
        entity.vertical_collision = vert_col;
        if on_ground {
            entity.fall_distance = 0.0;
        } else {
            entity.vel[0] *= 0.95;
            entity.vel[1] *= 0.95;
            entity.vel[2] *= 0.95;
        }
    }

    MinecartStepOutcome {
        removed: false,
        explosion: None,
        eject_passengers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shard_index_validates_collisions_removal_and_external_reordering() -> Result<(), String> {
        let mut shard = EntityShardManager::new();
        let spawn = |shard: &mut EntityShardManager, label| {
            shard.spawn_player([label; 16], DimensionId::Overworld, [0.; 3])
        };
        let first = spawn(&mut shard, 1);
        let second = spawn(&mut shard, 2);
        shard.next_entity_id = first + ID_HINTS as i32;
        let last = spawn(&mut shard, 3);
        assert_eq!(shard.get(first).ok_or("first")?.uuid, [1; 16]);
        assert_eq!(shard.get(last).ok_or("last")?.uuid, [3; 16]);
        shard.entities_mut().swap(0, 1);
        shard.get_mut(second).ok_or("second")?.removed = true;
        assert!(shard.get(second).is_none());
        assert_eq!(shard.purge_removed().len(), 1);
        assert_eq!(shard.get_mut(last).ok_or("moved")?.uuid, [3; 16]);
        assert!(shard.get_mut(second).is_none());
        assert_eq!(shard.get(first).ok_or("untouched")?.uuid, [1; 16]);
        assert!(shard.get(-1).is_none());
        Ok(())
    }

    #[test]
    fn dense_contacts_preserve_pair_order_across_words() {
        let mut shard = EntityShardManager::new();
        for i in 0..157 {
            let x = f64::from(i * 17 % 71) * 0.012;
            let z = f64::from(i * 23 % 13) * 0.008;
            let dim = if i % 7 == 0 {
                DimensionId::Nether
            } else {
                DimensionId::Overworld
            };
            shard.spawn_player([i as u8; 16], dim, [x, 64., z]);
        }
        shard.entities[9].riding_entity_id = Some(1);
        shard.entities[0].passenger_ids.push(10);
        shard.entities[63].removed = true;
        let mut expected = vec![[0.0; 3]; shard.len()];
        for (i, a) in shard.entities.iter().enumerate() {
            for (j, b) in shard.entities.iter().enumerate() {
                if i == j
                    || !a.is_alive()
                    || !b.is_alive()
                    || a.dimension != b.dimension
                    || a.riding_entity_id.is_some()
                    || b.riding_entity_id.is_some()
                    || !a.aabb().intersects(&b.aabb())
                {
                    continue;
                }
                let dx = b.pos[0] - a.pos[0];
                let dz = b.pos[2] - a.pos[2];
                let distance = dx.abs().max(dz.abs());
                if distance >= 0.01 {
                    let d = distance.sqrt();
                    for (axis, offset) in [(0, dx), (2, dz)] {
                        let force = (offset / d) * (1.0 / d).min(1.0) * 0.05;
                        if a.passenger_ids.is_empty() {
                            expected[i][axis] -= force;
                        }
                        if b.passenger_ids.is_empty() {
                            expected[j][axis] += force;
                        }
                    }
                }
            }
        }
        shard.push_entities_and_cramming(0, 50);
        for (entity, velocity) in shard.entities.iter().zip(expected) {
            assert_eq!(entity.vel.map(f64::to_bits), velocity.map(f64::to_bits));
        }
    }

    #[test]
    fn collision_scan_covers_the_full_shape_registry() {
        for shape in &blocks::SHAPES {
            for axis in 0..3 {
                assert!(shape.min[axis] >= -0.25);
                assert!(shape.max[axis] <= if axis == 1 { 1.5 } else { 1.25 });
            }
        }
    }
    use ironleaf_model::{BlockEntityRecord, WorldError};
    use std::collections::HashMap;

    struct MockWorld {
        thunder: bool,
        blocks: HashMap<BlockPos, VanillaBlockState>,
    }

    impl MockWorld {
        fn flat() -> Self {
            Self {
                thunder: false,
                blocks: HashMap::new(),
            }
        }
    }

    #[derive(Default)]
    struct MockEntityOps {
        commands: Vec<i32>,
        explosions: Vec<([f64; 3], f32, bool, bool)>,
    }

    impl WorldAccess for MockWorld {
        fn is_thundering(&self) -> bool {
            self.thunder
        }
        fn dimension(&self) -> DimensionId {
            DimensionId::Overworld
        }

        fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
            if let Some(&s) = self.blocks.get(&pos) {
                return Ok(s);
            }
            if pos.y <= 63 {
                Ok(VanillaBlockState(1)) // stone
            } else {
                Ok(VanillaBlockState::AIR)
            }
        }

        fn set_block(
            &mut self,
            pos: BlockPos,
            state: VanillaBlockState,
        ) -> Result<VanillaBlockState, WorldError> {
            let prev = self.get_block(pos)?;
            self.blocks.insert(pos, state);
            Ok(prev)
        }

        fn get_block_entity(&self, _pos: BlockPos) -> Option<&BlockEntityRecord> {
            None
        }

        fn set_block_entity(&mut self, _record: BlockEntityRecord) -> Result<(), WorldError> {
            Ok(())
        }

        fn remove_block_entity(&mut self, _pos: BlockPos) -> Option<BlockEntityRecord> {
            None
        }
    }

    impl EntityWorldAccess for MockEntityOps {
        fn activate_command_minecart(&mut self, id: i32, _: BlockPos) {
            self.commands.push(id);
        }
        fn spawn_item(
            &mut self,
            _pos: [f64; 3],
            _item: VanillaItemId,
            _count: u8,
        ) -> Result<u64, WorldError> {
            Ok(1)
        }

        fn spawn_xp_orb(&mut self, _pos: [f64; 3], _amount: u32) -> Result<u64, WorldError> {
            Ok(1)
        }

        fn spawn_falling_block(
            &mut self,
            _pos: BlockPos,
            _state: VanillaBlockState,
        ) -> Result<u64, WorldError> {
            Ok(1)
        }

        fn trigger_explosion(
            &mut self,
            pos: [f64; 3],
            power: f32,
            fire: bool,
            break_blocks: bool,
        ) -> Result<(), WorldError> {
            self.explosions.push((pos, power, fire, break_blocks));
            Ok(())
        }

        fn emit_block_event(&mut self, _pos: BlockPos, _event_id: u8, _param: u8) {}
        fn emit_sound(&mut self, _pos: [f64; 3], _sound_id: u16, _volume: f32, _pitch: f32) {}
        fn emit_level_event(&mut self, _pos: BlockPos, _event_id: u32, _data: i32) {}
    }

    #[test]
    fn survival_trident_impaling_and_channeling_at_impact() -> Result<(), String> {
        assert_eq!(
            (0..ENTITY_TYPE_COUNT)
                .filter(|&id| EntityTypeId(id as u16).sensitive_to_impaling())
                .count(),
            14
        );
        assert!(EntityTypeId::ZOMBIE_NAUTILUS.sensitive_to_impaling());
        assert!(!EntityTypeId::DROWNED.sensitive_to_impaling());
        for (target, thunder, roof, expected) in [
            (EntityTypeId::ZOMBIE, false, false, 8.0),
            (EntityTypeId::GUARDIAN, false, false, 13.0),
            (EntityTypeId::GUARDIAN, true, true, 13.0),
            (EntityTypeId::GUARDIAN, true, false, 18.0),
        ] {
            let mut world = MockWorld::flat();
            world.thunder = thunder;
            if roof {
                world
                    .blocks
                    .insert(BlockPos { x: 3, y: 69, z: 0 }, VanillaBlockState(1));
            }
            let mut mgr = EntityShardManager::new();
            let id = mgr
                .spawn_entity(target, DimensionId::Overworld, [3.0, 64.0, 0.5])
                .map_err(|e| format!("{e:?}"))?;
            let tr = mgr
                .spawn_entity(
                    EntityTypeId::TRIDENT,
                    DimensionId::Overworld,
                    [1.0, 64.5, 0.5],
                )
                .map_err(|e| format!("{e:?}"))?;
            let ent = mgr.get_mut(tr).ok_or("projectile")?;
            ent.vel = [2.5, 0.0, 0.0];
            if let EntityKindState::Projectile(proj) = &mut ent.kind {
                proj.impaling = 2;
                proj.channeling = true;
            }
            mgr.tick_non_mob_entities(&mut world, &mut MockEntityOps::default());
            let victim = mgr.get(id).ok_or("victim")?;
            assert_eq!(victim.max_health - victim.health, expected);
            assert_eq!(
                mgr.entities()
                    .iter()
                    .any(|e| e.type_id == EntityTypeId::LIGHTNING_BOLT),
                thunder && !roof
            );
        }
        Ok(())
    }

    #[test]
    fn registry_has_all_161_entities_and_tags() -> Result<(), String> {
        if ENTITIES.len() != 161 {
            return Err(format!("expected 161 entities, got {}", ENTITIES.len()));
        }
        for (idx, meta) in ENTITIES.iter().enumerate() {
            if usize::from(meta.id.0) != idx {
                return Err(format!("entity index mismatch at {idx}"));
            }
            let by_name = entity_from_name(meta.name)
                .ok_or_else(|| format!("missing name lookup for {}", meta.name))?;
            if by_name != meta.id {
                return Err(format!("name lookup mismatch for {}", meta.name));
            }
        }
        assert_eq!(
            entity_from_name("minecraft:player"),
            Some(EntityTypeId::PLAYER)
        );
        assert_eq!(
            entity_from_name("fishing_bobber"),
            Some(EntityTypeId::FISHING_BOBBER)
        );
        assert!(entity_meta(EntityTypeId::ZOMBIE).is_some_and(|m| m.is_undead));
        assert!(entity_meta(EntityTypeId::SPIDER).is_some_and(|m| m.is_arthropod));
        assert!(entity_meta(EntityTypeId::GUARDIAN).is_some_and(|m| m.is_aquatic));
        assert!(entity_meta(EntityTypeId::WARDEN).is_some_and(|m| m.max_health == Some(500.0)));
        Ok(())
    }

    #[test]
    fn entity_data_wire_encoding_and_dirty_tracking() -> Result<(), String> {
        let mut data = EntityData::new();
        data.set_shared_flag(SHARED_FLAG_ON_FIRE, true);
        data.set_villager_data(VillagerBiomeType::Taiga, VillagerProfession::Librarian, 3);
        data.set_sheep_wool(14, true);
        assert!(data.has_dirty());
        let bytes = data.encode_wire_bytes(true);
        if *bytes.last().ok_or("empty wire bytes")? != 0xFF {
            return Err("missing 0xFF terminator".to_string());
        }
        data.clear_dirty();
        assert!(!data.has_dirty());
        assert_eq!(data.encode_wire_bytes(true), vec![0xFF]);
        Ok(())
    }

    #[test]
    fn a_dense_restart_cannot_reuse_a_saved_animals_uuid() -> Result<(), String> {
        let dim = DimensionId::Overworld;
        let mut old = EntityShardManager::new();
        for _ in 0..3 {
            old.spawn_entity(EntityTypeId::COW, dim, [0.0; 3])
                .map_err(|e| format!("{e:?}"))?;
        }
        let survivor = old.get(3).ok_or("old cow")?.uuid;
        let mut second = survivor;
        second[..4].copy_from_slice(&1u32.to_be_bytes());
        let mut restored = EntityShardManager::new();
        for uuid in [survivor, second] {
            let id = restored
                .spawn_entity(EntityTypeId::COW, dim, [0.0; 3])
                .map_err(|e| format!("{e:?}"))?;
            restored.get_mut(id).ok_or("restored cow")?.uuid = uuid;
        }
        let item = restored
            .spawn_entity(EntityTypeId::ITEM, dim, [0.0; 3])
            .map_err(|e| format!("{e:?}"))?;
        let id = restored.get(item).ok_or("drop")?.uuid;
        assert_eq!(item, 3);
        assert_eq!(&id[..4], &2u32.to_be_bytes());
        assert_eq!(&id[4..], &survivor[4..]);
        Ok(())
    }

    #[test]
    fn shard_manager_enforces_512_non_player_cap_and_physics() -> Result<(), String> {
        let mut mgr = EntityShardManager::new();
        let pid = mgr.spawn_player([7; 16], DimensionId::Overworld, [0.5, 64.0, 0.5]);
        assert_eq!(mgr.non_player_count(), 0);
        for i in 0..MAX_NON_PLAYER_ENTITIES_PER_SHARD {
            let _ = mgr
                .spawn_entity(
                    EntityTypeId::PIG,
                    DimensionId::Overworld,
                    [f64::from(i as i32), 64.0, 0.5],
                )
                .map_err(|e| format!("failed spawning pig {i}: {e:?}"))?;
        }
        assert_eq!(mgr.non_player_count(), MAX_NON_PLAYER_ENTITIES_PER_SHARD);
        let overflow =
            mgr.spawn_entity(EntityTypeId::COW, DimensionId::Overworld, [0.5, 64.0, 0.5]);
        assert_eq!(overflow, Err(EntityManagerError::ShardEntityCap));
        assert!(mgr.get(pid).is_some());

        // Physics landing test in a fresh manager.
        let world = MockWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut mgr2 = EntityShardManager::new();
        let sheep_id = mgr2
            .spawn_entity(
                EntityTypeId::SHEEP,
                DimensionId::Overworld,
                [0.5, 70.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..40 {
            let ent = mgr2.get_mut(sheep_id).ok_or("missing sheep")?;
            let out = step_entity_physics(ent, &world, &mut ops);
            if out.landed {
                break;
            }
        }
        let sheep = mgr2.get(sheep_id).ok_or("missing sheep after fall")?;
        if !sheep.on_ground || (sheep.pos[1] - 64.0).abs() > 1.0e-5 {
            return Err(format!(
                "expected sheep landed at y=64.0, got on_ground={}, y={}",
                sheep.on_ground, sheep.pos[1]
            ));
        }
        Ok(())
    }

    #[test]
    fn projectile_swept_aabb_hits_and_area_effect_cloud() -> Result<(), String> {
        let mut world = MockWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut mgr = EntityShardManager::new();

        // Critical flame arrow hitting zombie.
        let zid = mgr
            .spawn_entity(
                EntityTypeId::ZOMBIE,
                DimensionId::Overworld,
                [5.0, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let aid = mgr
            .spawn_entity(
                EntityTypeId::ARROW,
                DimensionId::Overworld,
                [1.5, 64.8, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        if let Some(a) = mgr.get_mut(aid) {
            a.vel = [2.5, 0.0, 0.0];
            a.no_gravity = true;
            a.fire_ticks = 100;
            if let EntityKindState::Projectile(ref mut ps) = a.kind {
                ps.base_damage = 2.0;
                ps.crit = true;
            }
        }
        for _ in 0..3 {
            mgr.tick_non_mob_entities(&mut world, &mut ops);
        }
        let z = mgr.get(zid).ok_or("zombie missing after arrow")?;
        assert!(
            z.health < z.max_health,
            "arrow should deal damage to zombie"
        );
        assert!(z.fire_ticks > 0, "flame arrow should ignite zombie");
        assert!(mgr.get(aid).is_none(), "arrow should despawn after hitting");

        // Splash potion of poison hitting cow.
        let cid = mgr
            .spawn_entity(EntityTypeId::COW, DimensionId::Overworld, [20.0, 64.0, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        let pid = mgr
            .spawn_entity(
                EntityTypeId::SPLASH_POTION,
                DimensionId::Overworld,
                [18.5, 65.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = mgr.get_mut(pid) {
            p.vel = [1.5, -0.4, 0.0];
            if let EntityKindState::Projectile(ref mut ps) = p.kind {
                ps.potion_effect_id = Some(u16::from(EffectId::POISON.0));
                ps.effect_duration_ticks = 200;
                ps.extra_effects
                    .push(ActiveEffect::new(EffectId::SLOWNESS, 120, 1));
            }
        }
        for _ in 0..3 {
            mgr.tick_non_mob_entities(&mut world, &mut ops);
        }
        assert!(
            mgr.entity_effects(cid)
                .is_some_and(|s| s.has(EffectId::POISON) && s.has(EffectId::SLOWNESS)),
            "splash potion should apply poison to nearby cow"
        );

        // Dragon breath AreaEffectCloud damaging player.
        let pl_id = mgr.spawn_player([2_u8; 16], DimensionId::Overworld, [40.0, 64.0, 0.5]);
        let cl_id = mgr
            .spawn_entity(
                EntityTypeId::AREA_EFFECT_CLOUD,
                DimensionId::Overworld,
                [40.0, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        if let Some(c) = mgr.get_mut(cl_id) {
            c.no_gravity = true;
            c.kind = EntityKindState::AreaEffectCloud(AreaEffectCloudState {
                extra_effects: Vec::new(),
                radius: 3.0,
                duration: 100,
                wait_time: 0,
                effect_id: u16::from(EffectId::INSTANT_DAMAGE.0),
                amplifier: 1,
            });
        }
        mgr.tick_non_mob_entities(&mut world, &mut ops);
        let pl = mgr.get(pl_id).ok_or("player missing")?;
        assert!(
            pl.health < 20.0,
            "dragon breath cloud should deal instant damage to player"
        );

        // Wind charge knockback.
        let sh_id = mgr
            .spawn_entity(
                EntityTypeId::SHEEP,
                DimensionId::Overworld,
                [60.0, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let wc_id = mgr
            .spawn_entity(
                EntityTypeId::WIND_CHARGE,
                DimensionId::Overworld,
                [59.0, 64.5, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        if let Some(wc) = mgr.get_mut(wc_id) {
            wc.vel = [1.0, 0.0, 0.0];
            wc.no_gravity = true;
        }
        mgr.tick_non_mob_entities(&mut world, &mut ops);
        let sh = mgr.get(sh_id).ok_or("sheep missing")?;
        assert!(
            sh.vel[1] > 0.1 || sh.pos[1] > 64.0,
            "wind charge should launch nearby entity upward"
        );
        Ok(())
    }

    #[test]
    fn minecart_snaps_and_accelerates_on_powered_rails() -> Result<(), String> {
        let mut world = MockWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut mgr = EntityShardManager::new();

        let rail_id = block_from_name("rail").ok_or("missing rail")?;
        let prail_id = block_from_name("powered_rail").ok_or("missing powered_rail")?;
        let drail_id = block_from_name("detector_rail").ok_or("missing detector_rail")?;
        let stone_id = block_from_name("stone").ok_or("missing stone")?;

        let rail_ew = with_property(
            blocks::default_state(rail_id).ok_or("rail st")?,
            "shape",
            "east_west",
        )
        .ok_or("rail ew")?;
        let prail_on = with_property(
            with_property(
                blocks::default_state(prail_id).ok_or("prail st")?,
                "shape",
                "east_west",
            )
            .ok_or("prail ew")?,
            "powered",
            "true",
        )
        .ok_or("prail on")?;
        let drail_ew = with_property(
            blocks::default_state(drail_id).ok_or("drail st")?,
            "shape",
            "east_west",
        )
        .ok_or("drail ew")?;
        let stone_st = blocks::default_state(stone_id).ok_or("stone")?;

        // Solid block behind x=0 to push stopped minecart east along powered rail.
        world
            .blocks
            .insert(BlockPos { x: -1, y: 64, z: 0 }, stone_st);
        world
            .blocks
            .insert(BlockPos { x: 0, y: 64, z: 0 }, prail_on);
        world
            .blocks
            .insert(BlockPos { x: 1, y: 64, z: 0 }, prail_on);
        world
            .blocks
            .insert(BlockPos { x: 2, y: 64, z: 0 }, drail_ew);
        for x in 3..=10 {
            world.blocks.insert(BlockPos { x, y: 64, z: 0 }, rail_ew);
        }

        let mc_id = mgr
            .spawn_entity(
                EntityTypeId::MINECART,
                DimensionId::Overworld,
                [0.5, 64.3, 0.2],
            )
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..25 {
            mgr.tick_non_mob_entities(&mut world, &mut ops);
        }
        let mc = mgr.get(mc_id).ok_or("minecart missing")?;
        assert!(
            mc.pos[0] > 2.5,
            "minecart should accelerate east along rails, got x={}",
            mc.pos[0]
        );
        assert!(
            (mc.pos[2] - 0.5).abs() < 1.0e-4,
            "minecart should snap onto rail centerline z=0.5, got z={}",
            mc.pos[2]
        );
        Ok(())
    }

    #[test]
    fn mutf8_metadata_variants_poses_pushing_and_boat_status() -> Result<(), String> {
        // 1. MUTF-8 encoding: U+0000 -> 0xC0 0x80, astral 😀 (U+1F600) -> 6-byte CESU-8 surrogate pair
        assert_eq!(encode_mutf8_bytes("\0"), vec![0xC0, 0x80]);
        assert_eq!(
            encode_mutf8_bytes("😀"),
            vec![0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]
        );
        let mut data = EntityData::new();
        data.set(
            data_idx::CUSTOM_NAME,
            EntityDataValue::OptionalComponent(Some("a\0😀".to_owned())),
        );
        let wire = data.encode_wire_bytes(false);
        // idx=2, serializer=6, present=1, tag=0x08, u16 len = 1 + 2 + 6 = 9
        assert_eq!(
            &wire[..15],
            &[
                2, 6, 1, 0x08, 0x00, 0x09, b'a', 0xC0, 0x80, 0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80
            ]
        );

        // 2. All 8 newly added EntityDataValue serializer IDs
        assert_eq!(
            EntityDataValue::Component("x".to_owned()).serializer_type_id(),
            5
        );
        assert_eq!(
            EntityDataValue::Particle(EntityParticleData::Simple(0)).serializer_type_id(),
            16
        );
        assert_eq!(EntityDataValue::Particles(vec![]).serializer_type_id(), 17);
        assert_eq!(
            EntityDataValue::OptionalGlobalPos(None).serializer_type_id(),
            33
        );
        assert_eq!(
            EntityDataValue::PaintingVariant(PaintingVariantValue::Reference(1))
                .serializer_type_id(),
            34
        );
        assert_eq!(
            EntityDataValue::Vector3([1.0, 2.0, 3.0]).serializer_type_id(),
            39
        );
        assert_eq!(
            EntityDataValue::Quaternion([0.0, 0.0, 0.0, 1.0]).serializer_type_id(),
            40
        );
        assert_eq!(
            EntityDataValue::ResolvableProfile(EntityResolvableProfile {
                content: EntityProfileContent::Partial {
                    name: Some("Steve".to_owned()),
                    id: None,
                    properties: vec![],
                },
                skin_patch: EntitySkinPatch::default(),
            })
            .serializer_type_id(),
            41
        );

        // 3. Subclass defaults in EntityInstance::new
        let mut mgr = EntityShardManager::new();
        let pid = mgr.spawn_player([1; 16], DimensionId::Overworld, [0.5, 64.0, 0.5]);
        let player = mgr.get_mut(pid).ok_or("player")?;
        assert!(player.data.get(data_idx::PLAYER_MAIN_HAND).is_some());
        assert!(player.data.get(data_idx::PLAYER_SHOULDER_RIGHT).is_some());

        // Pose hitbox/eye scaling
        assert_eq!(player.dimensions(), (0.6, 1.8));
        assert!((player.eye_pos()[1] - 65.62).abs() < 1e-6);
        player.pose = EntityPose::Crouching;
        assert_eq!(player.dimensions(), (0.6, 1.5));
        assert!((player.eye_pos()[1] - 65.27).abs() < 1e-6);
        player.pose = EntityPose::Swimming;
        assert_eq!(player.dimensions(), (0.6, 0.6));
        assert!((player.eye_pos()[1] - 64.4).abs() < 1e-6);
        player.pose = EntityPose::FallFlying;
        assert_eq!(player.dimensions(), (0.6, 0.6));
        player.pose = EntityPose::Sleeping;
        assert_eq!(player.dimensions(), (0.2, 0.2));
        assert!((player.eye_pos()[1] - 64.2).abs() < 1e-6);

        let slime = mgr
            .spawn_entity(
                EntityTypeId::SLIME,
                DimensionId::Overworld,
                [0.0, 64.0, 0.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            mgr.get(slime)
                .is_some_and(|e| e.data.get(data_idx::SLIME_SIZE).is_some())
        );

        // 4. Entity pushing & maxEntityCramming
        let mut cram_mgr = EntityShardManager::new();
        for _ in 0..25 {
            let _ = cram_mgr.spawn_entity(
                EntityTypeId::PIG,
                DimensionId::Overworld,
                [10.5, 64.0, 10.5],
            );
        }
        for tick in 0..16_u64 {
            cram_mgr.push_entities_and_cramming(DEFAULT_MAX_ENTITY_CRAMMING, tick);
        }
        assert!(
            cram_mgr.entities().iter().any(|e| e.health < e.max_health),
            "25 stacked pigs should trigger cramming damage"
        );

        // 5. Projectile gravity/drag & EnderPearl 5% Endermite helper
        assert!(enderpearl_should_spawn_endermite(0.04));
        assert!(!enderpearl_should_spawn_endermite(0.05));
        let world = MockWorld::flat();
        let mut ops = MockEntityOps::default();
        let arrow_id = mgr
            .spawn_entity(
                EntityTypeId::ARROW,
                DimensionId::Overworld,
                [0.5, 70.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let arrow = mgr.get_mut(arrow_id).ok_or("arrow")?;
        arrow.vel = [1.0, 0.0, 0.0];
        let _ = step_entity_physics(arrow, &world, &mut ops);
        assert_eq!(arrow.pos, [1.5, 70.0, 0.5]);
        assert!((arrow.vel[1] + ARROW_GRAVITY).abs() < 1e-6);
        assert!((arrow.vel[0] - 0.99).abs() < 1e-6);

        let fb_id = mgr
            .spawn_entity(
                EntityTypeId::FIREBALL,
                DimensionId::Overworld,
                [0.5, 75.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let fb = mgr.get_mut(fb_id).ok_or("fireball")?;
        fb.vel = [1.0, 0.0, 0.0];
        let _ = step_entity_physics(fb, &world, &mut ops);
        // (1.0 + 0.1) * 0.95 = 1.045
        assert!((fb.vel[0] - 1.045).abs() < 1e-6);
        Ok(())
    }

    #[test]
    fn fishing_hook_open_water_physics_bite_tether_and_loot() -> Result<(), String> {
        let mut world = MockWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut mgr = EntityShardManager::new();

        let water_st = blocks::fluid_to_block_state(ironleaf_model::FluidId::WATER, 8, false);
        let stone_st = VanillaBlockState(1);
        let lily_id = block_from_name("lily_pad").ok_or("lily_pad")?;
        let lily_st = blocks::default_state(lily_id).ok_or("lily_pad default")?;

        // Build a 5x5x2 source water pool at y=62..=63 (x=-2..=2, z=-2..=2) with air above (y=64..=65).
        for x in -2..=2 {
            for z in -2..=2 {
                world.blocks.insert(BlockPos { x, y: 62, z }, water_st);
                world.blocks.insert(BlockPos { x, y: 63, z }, water_st);
            }
        }
        let bobber_block = BlockPos { x: 0, y: 63, z: 0 };
        assert!(
            FishingHookData::calculate_open_water(&world, bobber_block),
            "5x5x2 source water with 2 air layers above should be open water"
        );

        // Placing a lily pad inside the 5x5 water surface layer (y=63) breaks open water.
        world.blocks.insert(BlockPos { x: 1, y: 63, z: 1 }, lily_st);
        assert!(
            !FishingHookData::calculate_open_water(&world, bobber_block),
            "lily pad inside y=0 water layer must break open_water"
        );
        // Lily pad above water (y=64) still fails because y=64 has mixed water/air? No, y=64 is all air+lily_pad -> ABOVE_WATER!
        world
            .blocks
            .insert(BlockPos { x: 1, y: 63, z: 1 }, water_st);
        world.blocks.insert(BlockPos { x: 1, y: 64, z: 1 }, lily_st);
        assert!(
            FishingHookData::calculate_open_water(&world, bobber_block),
            "lily pad in ABOVE_WATER layer y=+1 counts as ABOVE_WATER"
        );
        world
            .blocks
            .insert(BlockPos { x: 1, y: 64, z: 1 }, VanillaBlockState::AIR);

        // Solid block at y=65 within [-2..=2] breaks open water.
        world
            .blocks
            .insert(BlockPos { x: -2, y: 65, z: 2 }, stone_st);
        assert!(
            !FishingHookData::calculate_open_water(&world, bobber_block),
            "solid block at y=+2 within 5x5 must break open_water"
        );
        world
            .blocks
            .insert(BlockPos { x: -2, y: 65, z: 2 }, VanillaBlockState::AIR);

        // 1. Flying physics: gravity 0.03 and inertia 0.92, then water entry drag (0.3, 0.2, 0.3).
        let owner_id = mgr.spawn_player([9; 16], DimensionId::Overworld, [0.5, 65.0, 0.5]);
        let hook_id = mgr
            .spawn_entity(
                EntityTypeId::FISHING_BOBBER,
                DimensionId::Overworld,
                [0.5, 66.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        mgr.set_fishing_hook_data(hook_id, FishingHookData::new(owner_id, 2, 2, 12345));
        if let Some(h) = mgr.get_mut(hook_id) {
            h.vel = [1.0, 0.0, 0.0];
        }
        mgr.tick_non_mob_entities(&mut world, &mut ops);
        let h_air = mgr.get(hook_id).ok_or("hook after 1 air tick")?;
        assert!((h_air.vel[0] - 0.92).abs() < 1e-6);
        assert!((h_air.vel[1] - (-PROJECTILE_GRAVITY * 0.92)).abs() < 1e-6);

        // Move hook into water and verify (0.3, 0.2, 0.3) drag and Bobbing transition.
        if let Some(h) = mgr.get_mut(hook_id) {
            h.pos = [0.5, 63.5, 0.5];
            h.vel = [1.0, -0.5, 0.5];
        }
        mgr.tick_non_mob_entities(&mut world, &mut ops);
        let h_water = mgr.get(hook_id).ok_or("hook in water")?;
        assert!((h_water.vel[0] - 0.3).abs() < 1e-6);
        assert!((h_water.vel[1] - (-0.1)).abs() < 1e-6);
        assert!((h_water.vel[2] - 0.15).abs() < 1e-6);
        assert_eq!(
            mgr.fishing_hook_data(hook_id).map(|d| d.state),
            Some(FishingHookState::Bobbing)
        );

        // 2. Bite loop: Lure 2 reduces time_until_lured below 400 and reaches biting + nibble 20..=40.
        let mut bite_seen = false;
        let mut lured_seen = false;
        for _ in 0..800 {
            mgr.tick_non_mob_entities(&mut world, &mut ops);
            if let Some(d) = mgr.fishing_hook_data(hook_id) {
                if d.time_until_lured > 0 && !lured_seen {
                    assert!(d.time_until_lured <= 400, "lure=2 should cap <= 400");
                    lured_seen = true;
                }
                if d.biting {
                    assert!((20..=40).contains(&d.nibble));
                    bite_seen = true;
                    break;
                }
            }
        }
        assert!(lured_seen && bite_seen, "hook should reach biting state");

        // Retrieve while biting returns Fish/Treasure/Junk and damages rod by 1.
        let ret = mgr
            .retrieve_fishing_hook(hook_id)
            .ok_or("retrieve outcome")?;
        assert!(ret.caught_category.is_some());
        assert_eq!(ret.rod_damage, 1);
        assert!(mgr.get(hook_id).is_none());

        // 3. Tether break beyond 32 blocks.
        let far_hook = mgr
            .spawn_entity(
                EntityTypeId::FISHING_BOBBER,
                DimensionId::Overworld,
                [40.0, 65.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        mgr.set_fishing_hook_data(far_hook, FishingHookData::new(owner_id, 0, 0, 1));
        mgr.tick_non_mob_entities(&mut world, &mut ops);
        assert!(
            mgr.get(far_hook).is_none(),
            "hook > 32 blocks from owner must break"
        );

        // 4. Deterministic loot category selection & Luck of the Sea weights.
        assert_eq!(FishingHookData::loot_weights(false, 3.0), (82, 0, 4));
        assert_eq!(FishingHookData::loot_weights(true, 3.0), (82, 11, 4));
        for step in 0..100 {
            let roll = (step as f32) / 100.0;
            assert_ne!(
                FishingHookData::select_loot_category_with_roll(false, 3.0, roll),
                FishingLootCategory::Treasure,
                "treasure must never be selected outside open water"
            );
        }
        assert_eq!(
            FishingHookData::select_loot_category_with_roll(true, 3.0, 0.0),
            FishingLootCategory::Junk
        );
        assert_eq!(
            FishingHookData::select_loot_category_with_roll(true, 3.0, 0.1),
            FishingLootCategory::Treasure
        );
        assert_eq!(
            FishingHookData::select_loot_category_with_roll(true, 3.0, 0.5),
            FishingLootCategory::Fish
        );
        Ok(())
    }

    #[test]
    fn firework_rocket_fuse_elytra_boost_and_explosion_damage() -> Result<(), String> {
        let mut world = MockWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut mgr = EntityShardManager::new();

        // 1. Fuse lifetime range: 10*(flight+1) + rand(0..6) + rand(0..7)
        for flight in 1_u8..=3 {
            for seed in 0_i64..25 {
                let d = FireworkRocketData::new(flight, 1, seed);
                let base = 10 * (u32::from(flight) + 1);
                assert!(
                    (base..=base + 11).contains(&d.lifetime),
                    "flight {flight} lifetime {} out of range",
                    d.lifetime
                );
            }
        }

        // 2. Attached-player Elytra boost along look vector: v += look * 0.1 + (look * 1.5 - v) * 0.5
        let pid = mgr.spawn_player([5; 16], DimensionId::Overworld, [0.5, 80.0, 0.5]);
        if let Some(p) = mgr.get_mut(pid) {
            p.yaw = -90.0; // +X
            p.pitch = 0.0;
            p.vel = [0.5, 0.0, 0.0];
            p.pose = EntityPose::FallFlying;
            if let EntityKindState::Player {
                ref mut fall_flying,
                ..
            } = p.kind
            {
                *fall_flying = true;
            }
        }
        let mut boost_data = FireworkRocketData::new_attached(1, 0, pid, 77);
        boost_data.lifetime = 5;
        let boost_id = mgr
            .spawn_firework_rocket(DimensionId::Overworld, [0.5, 80.0, 0.5], boost_data, 77)
            .map_err(|e| format!("{e:?}"))?;
        mgr.tick_non_mob_entities(&mut world, &mut ops);
        let p_after = mgr.get(pid).ok_or("player after boost")?;
        // expected vx = 0.5 + 1.0 * 0.1 + (1.5 - 0.5) * 0.5 = 1.1
        assert!(
            (p_after.vel[0] - 1.1).abs() < 1e-6,
            "expected Elytra boosted vx=1.1, got {}",
            p_after.vel[0]
        );
        assert!(p_after.vel[1].abs() < 1e-6);
        assert!(p_after.vel[2].abs() < 1e-6);

        // Let rocket expire; star_count=0 deals 0 damage to player.
        for _ in 0..10 {
            mgr.tick_non_mob_entities(&mut world, &mut ops);
        }
        assert!(mgr.get(boost_id).is_none());
        assert_eq!(mgr.get(pid).ok_or("player")?.health, 20.0);

        // 3. Explosion damage: 5.0 + 2.0 * star_count scaled by distance within 5.0 blocks
        assert_eq!(firework_base_explosion_damage(0), 0.0);
        assert_eq!(firework_base_explosion_damage(3), 11.0);
        assert!((firework_explosion_damage_at_distance(3, 0.0) - 11.0).abs() < 1e-5);
        assert!(
            (firework_explosion_damage_at_distance(3, 2.5) - 11.0 * (0.5_f32).sqrt()).abs() < 1e-4
        );
        assert_eq!(firework_explosion_damage_at_distance(3, 5.1), 0.0);

        let cow_near = mgr
            .spawn_entity(EntityTypeId::COW, DimensionId::Overworld, [12.5, 70.0, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        let cow_far = mgr
            .spawn_entity(EntityTypeId::COW, DimensionId::Overworld, [16.5, 70.0, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        let mut exp_data = FireworkRocketData::new(1, 2, 99);
        exp_data.lifetime = 0; // explode on first tick
        exp_data.shot_at_angle = true;
        let _ = mgr
            .spawn_firework_rocket(DimensionId::Overworld, [10.0, 70.0, 0.5], exp_data, 99)
            .map_err(|e| format!("{e:?}"))?;
        mgr.tick_non_mob_entities(&mut world, &mut ops);
        let c_near = mgr.get(cow_near).ok_or("cow_near")?;
        let c_far = mgr.get(cow_far).ok_or("cow_far")?;
        // base = 5 + 2*2 = 9.0; near dist=2.5 -> 9 * sqrt(0.5) ~= 6.36396
        let expected_near = 9.0 * (0.5_f32).sqrt();
        assert!(
            ((c_near.max_health - c_near.health) - expected_near).abs() < 0.02,
            "expected near cow damage ~{expected_near}, got {}",
            c_near.max_health - c_near.health
        );
        assert_eq!(
            c_far.health, c_far.max_health,
            "cow at 6.5 blocks (>5.0) must take no firework damage"
        );
        Ok(())
    }

    #[test]
    fn babies_and_special_poses_share_collision_and_eye_geometry() -> Result<(), String> {
        let mut shard = EntityShardManager::new();
        for (ty, scale, eye_height) in [
            (EntityTypeId::ZOMBIE, 0.5, Some(0.93)),
            (EntityTypeId::VILLAGER, 0.5, Some(0.81)),
            (EntityTypeId::TURTLE, 0.3, None),
            (EntityTypeId::HORSE, 0.5, None),
        ] {
            let id = shard
                .spawn_entity(ty, DimensionId::Overworld, [0.0, 64.0, 0.0])
                .map_err(|e| format!("{e:?}"))?;
            let e = shard.get_mut(id).ok_or("entity")?;
            let (width, height, eye) = e.body_geometry();
            if let EntityKindState::Mob(b) = &mut e.kind {
                b.is_baby = true;
            }
            e.data.set_baby(true);
            assert_eq!(e.dimensions(), (width * scale, height * scale));
            assert!((e.eye_pos()[1] - 64.0 - eye_height.unwrap_or(eye * scale)).abs() < 1e-6);
            assert!((e.aabb().max[1] - 64.0 - height * scale).abs() < 1e-6);
        }
        let id = shard
            .spawn_entity(EntityTypeId::WARDEN, DimensionId::Overworld, [0.0; 3])
            .map_err(|e| format!("{e:?}"))?;
        let e = shard.get_mut(id).ok_or("warden")?;
        e.pose = EntityPose::Emerging;
        assert_eq!(e.dimensions().1, 1.0);
        assert_eq!(e.eye_pos()[1], 0.85);
        Ok(())
    }

    #[test]
    fn step_heights_dominant_axis_and_hard_colliders() -> Result<(), String> {
        let world = MockWorld::flat();
        let body = EntityAabb::from_pos_size([0.5, 64.0, 0.5], 0.6, 1.8);
        assert_eq!(axis_step_order([0.1, -0.1, 0.2]), [1, 2, 0]);
        let surfaces =
            [0.5, 0.25, 0.5, 0.75].map(|h| EntityAabb::from_pos_size([1.5, 64.0, 0.5], 1.0, h));
        assert_eq!(
            collect_candidate_step_up_heights(&body, &surfaces, 0.6),
            vec![0.25, 0.5]
        );
        let mut shard = EntityShardManager::new();
        let dim = DimensionId::Overworld;
        let mover = shard.spawn_player([1; 16], dim, [0.5, 64.0, 0.5]);
        for ty in [EntityTypeId::OAK_BOAT, EntityTypeId::SHULKER] {
            let id = shard
                .spawn_entity(ty, dim, [2.0, 64.0, 0.5])
                .map_err(|e| format!("{e:?}"))?;
            let e = shard.get(mover).ok_or("player")?;
            let (pos, _, _, blocked, _) = move_with_collision(
                e.pos,
                [2.0, -0.1, 0.0],
                0.6,
                1.8,
                0.0,
                &world,
                Some((e, &hard_colliders(&shard, &world))),
            );
            assert!(blocked);
            assert!((pos[0] + 0.3 - shard.get(id).ok_or("collider")?.aabb().min[0]).abs() < 1e-6);
            shard.remove_entity(id);
        }
        let (pos, _, _, blocked, _) = move_with_collision(
            [29_999_983.0, 64.0, 0.0],
            [3.0, 0.0, 0.0],
            0.6,
            1.8,
            0.0,
            &world,
            None,
        );
        assert!(blocked && (pos[0] - 29_999_983.7).abs() < 1e-6);
        let mut stairs = MockWorld::flat();
        let slab = block_from_name("stone_slab")
            .and_then(blocks::default_state)
            .ok_or("slab")?;
        stairs.blocks.insert(BlockPos { x: 1, y: 64, z: 0 }, slab);
        let (pos, _, ground, blocked, _) = move_with_collision(
            [0.5, 64.0, 0.5],
            [0.8, 0.0, 0.0],
            0.6,
            1.8,
            0.6,
            &stairs,
            None,
        );
        assert!(
            ground && !blocked && (pos[1] - 64.5).abs() < 1e-6,
            "{pos:?}"
        );
        Ok(())
    }

    #[test]
    fn trident_entity_hit_spends_damage_but_only_blocks_embed() -> Result<(), String> {
        let dim = DimensionId::Overworld;
        for loyalty in [0, 3] {
            let mut world = MockWorld::flat();
            let mut events = MockEntityOps::default();
            let mut shard = EntityShardManager::new();
            let owner = shard.spawn_player([1; 16], dim, [-3.0, 70.0, 0.5]);
            let cow = shard
                .spawn_entity(EntityTypeId::COW, dim, [3.0, 70.0, 0.5])
                .map_err(|e| format!("{e:?}"))?;
            let id = shard
                .spawn_entity(EntityTypeId::TRIDENT, dim, [0.0, 70.5, 0.5])
                .map_err(|e| format!("{e:?}"))?;
            let spear = shard.get_mut(id).ok_or("trident")?;
            spear.vel = [3.0, 0.0, 0.0];
            if let EntityKindState::Projectile(p) = &mut spear.kind {
                p.loyalty = loyalty;
                p.owner_id = Some(owner);
            }
            shard.tick_non_mob_entities(&mut world, &mut events);
            let target = shard.get(cow).ok_or("target")?;
            assert!(target.health < target.max_health);
            let impact = shard.get(id).ok_or("impact")?;
            assert!(matches!(&impact.kind, EntityKindState::Projectile(p) if !p.in_ground));
            let impact_pos = impact.pos;
            let below = shard
                .spawn_entity(EntityTypeId::COW, dim, [impact_pos[0], 67.0, 0.5])
                .map_err(|e| format!("{e:?}"))?;
            let mut returns = Vec::new();
            for _ in 0..20 {
                shard.tick_non_mob_entities(&mut world, &mut events);
                returns.extend(shard.take_returned_tridents());
            }
            let second = shard.get(below).ok_or("second target")?;
            assert_eq!(second.health, second.max_health);
            if loyalty == 0 {
                let landed = shard.get(id).ok_or("landed trident")?;
                assert!((landed.pos[1] - 64.0).abs() < 1e-6);
                assert!(matches!(&landed.kind, EntityKindState::Projectile(p) if p.in_ground));
                assert!(returns.is_empty());
            } else {
                assert!(shard.get(id).is_none());
                assert!(
                    matches!(returns.as_slice(), [(projectile, recipient, _)] if *projectile == id && *recipient == owner)
                );
            }
        }
        Ok(())
    }

    #[test]
    fn projectile_flight_return_and_impact() -> Result<(), String> {
        let mut world = MockWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let dim = DimensionId::Overworld;
        let owner = shard.spawn_player([1; 16], dim, [0.5, 64.0, 0.5]);
        let mut spawn = |ty, pos| {
            shard
                .spawn_entity(ty, dim, pos)
                .map_err(|e| format!("{e:?}"))
        };
        let eye = spawn(EntityTypeId::EYE_OF_ENDER, [0.5, 66.0, 0.5])?;
        let charge = spawn(EntityTypeId::WIND_CHARGE, [10.5, 64.25, 0.5])?;
        let trident = spawn(EntityTypeId::TRIDENT, [8.5, 65.0, 0.5])?;
        let bullet = spawn(EntityTypeId::SHULKER_BULLET, [6.5, 68.0, 5.5])?;
        assert!(shard.signal_eye(
            eye,
            BlockPos {
                x: 100,
                y: 32,
                z: 0
            },
            123
        ));
        shard.get_mut(charge).ok_or("charge")?.vel = [0.0, -1.0, 0.0];
        if let EntityKindState::Projectile(p) = &mut shard.get_mut(trident).ok_or("trident")?.kind {
            p.owner_id = Some(owner);
            p.loyalty = 3;
            p.in_ground = true;
        }
        if let EntityKindState::Projectile(p) = &mut shard.get_mut(bullet).ok_or("bullet")?.kind {
            p.target_id = Some(owner);
        }
        shard.tick_non_mob_entities(&mut world, &mut ops);
        assert!(
            ops.explosions
                .iter()
                .any(|(_, power, fire, breaks)| *power > 0.0 && !fire && !breaks)
        );
        assert_eq!(
            shard
                .get(bullet)
                .ok_or("bullet")?
                .vel
                .iter()
                .filter(|v| v.abs() > 1e-5)
                .count(),
            1
        );
        let mut returned = false;
        for _ in 0..79 {
            shard.tick_non_mob_entities(&mut world, &mut ops);
            returned |= shard
                .take_returned_tridents()
                .iter()
                .any(|&(e, o, _)| e == trident && o == owner);
        }
        assert!(returned && shard.get(trident).is_none());
        assert!(shard.get(eye).is_some_and(|e| e.pos[0] > 5.0));
        shard.tick_non_mob_entities(&mut world, &mut ops);
        assert!(shard.get(eye).is_none());
        Ok(())
    }

    #[test]
    fn rider_control_and_high_speed_cart_travel() -> Result<(), String> {
        let mut world = MockWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let dim = DimensionId::Overworld;
        let boat = shard
            .spawn_entity(EntityTypeId::OAK_BOAT, dim, [0.5, 64.0, 3.5])
            .map_err(|e| format!("{e:?}"))?;
        let player = shard.spawn_player([1; 16], dim, [0.5, 64.0, 3.5]);
        shard
            .mount_entity(player, boat)
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..5 {
            assert!(shard.boat_input(boat, player, Default::default(), Some((true, true))));
        }
        assert_eq!(shard.get(boat).ok_or("boat")?.vel, [0.0; 3]);
        let rail = block_from_name("rail")
            .and_then(blocks::default_state)
            .and_then(|r| with_property(r, "shape", "east_west"))
            .ok_or("rail")?;
        for x in 0..8 {
            world.blocks.insert(BlockPos { x, y: 64, z: 0 }, rail);
        }
        let cart = shard
            .spawn_entity(EntityTypeId::MINECART, dim, [0.5, 64.1, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        shard.max_minecart_speed = 60;
        shard.get_mut(cart).ok_or("cart")?.vel = [4.0, 0.0, 0.0];
        shard.tick_non_mob_entities(&mut world, &mut ops);
        assert!((shard.get(cart).ok_or("cart")?.pos[0] - 3.5).abs() < 1e-4);
        assert!((shard.get(boat).ok_or("boat")?.pos[2] - 3.54).abs() < 1e-6);
        assert!((shard.get(boat).ok_or("boat")?.vel[2] - 0.04).abs() < 1e-6);
        Ok(())
    }

    #[test]
    fn cart_activators_storage_fuel_and_spawning() -> Result<(), String> {
        let mut world = MockWorld::flat();
        let mut events = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let dim = DimensionId::Overworld;
        let powered = block_from_name("activator_rail")
            .and_then(blocks::default_state)
            .and_then(|r| with_property(r, "powered", "true"))
            .ok_or("rail")?;
        let mut spawn = |ty, x: i32| {
            world.blocks.insert(BlockPos { x, y: 64, z: 0 }, powered);
            shard
                .spawn_entity(ty, dim, [f64::from(x) + 0.5, 64.1, 0.5])
                .map_err(|e| format!("{e:?}"))
        };
        let command = spawn(EntityTypeId::COMMAND_BLOCK_MINECART, 0)?;
        let tnt = spawn(EntityTypeId::TNT_MINECART, 3)?;
        let hopper = spawn(EntityTypeId::HOPPER_MINECART, 6)?;
        let furnace = spawn(EntityTypeId::FURNACE_MINECART, 9)?;
        let spawner = spawn(EntityTypeId::SPAWNER_MINECART, 14)?;
        assert!(!shard.configure_command_cart(hopper, "say test".into(), true));
        assert!(shard.configure_command_cart(command, "say test".into(), true));
        assert_eq!(shard.cart_command(command), Some(("say test", true)));
        let apple = items::item_from_name("apple").ok_or("apple")?;
        let item = shard
            .spawn_entity(EntityTypeId::ITEM, dim, [6.5, 64.5, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        shard.get_mut(item).ok_or("drop")?.kind = EntityKindState::Item(ItemEntityState {
            item: apple,
            count: 3,
            pickup_delay: 10,
        });
        if let EntityKindState::Minecart(mc) = &mut shard.get_mut(furnace).ok_or("cart")?.kind {
            mc.fuel_ticks = 4;
        }
        shard.spawn_player([1; 16], dim, [16.5, 64.0, 0.5]);
        shard.tick_non_mob_entities(&mut world, &mut events);
        assert!(shard.get(item).is_some());
        assert!(
            matches!(&shard.get(tnt).ok_or("tnt")?.kind,EntityKindState::Minecart(mc) if mc.tnt_fuse==80)
        );
        assert!(
            matches!(&shard.get(furnace).ok_or("fuel")?.kind,EntityKindState::Minecart(mc) if mc.fuel_ticks==3)
        );
        assert!(shard.get(furnace).ok_or("fuel")?.pos[2] > 0.5);
        assert!(
            shard
                .entities()
                .iter()
                .any(|e| e.type_id == EntityTypeId::PIG)
        );
        assert!(shard.get(spawner).is_some());
        world.blocks.insert(
            BlockPos { x: 6, y: 64, z: 0 },
            with_property(powered, "powered", "false").ok_or("rail")?,
        );
        for _ in 0..4 {
            shard.tick_non_mob_entities(&mut world, &mut events);
        }
        assert_eq!(events.commands, vec![command, command]);
        assert!(shard.get(item).is_none());
        assert!(
            matches!(&shard.get(hopper).ok_or("hopper")?.kind,EntityKindState::Minecart(mc) if mc.chest_slots.as_ref().is_some_and(|s|s[0]==Some((apple,3))))
        );
        Ok(())
    }
}
