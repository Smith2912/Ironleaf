//! Clean-room MC 26.3 entity registry (161 types), `EntityData` (`0x65` metadata),
//! shard entity management, and AABB block/fluid physics.

pub mod registry;
pub mod villager_trades;

pub use registry::{
    ENTITIES, ENTITY_TYPE_COUNT, EntityCategory, EntityTypeId, EntityTypeMeta, MAX_ENTITY_TYPE_ID,
    SpawnRestrictionLocation, entity_from_name, entity_meta,
};

use crate::combat_effects::{ActiveEffect, EffectId, EffectSet};
use ironleaf_model::{
    BlockPos, DimensionId, EntityWorldAccess, VanillaBlockState, VanillaItemId, WorldAccess,
    blocks::{
        self, block_from_name, blocks_motion, collision_shapes, fluid_at, get_property, shape_box,
        slipperiness, state_to_block, with_property,
    },
};
use std::collections::HashMap;
use villager_trades::{VillagerBiomeType, VillagerProfession};

pub const MAX_NON_PLAYER_ENTITIES_PER_SHARD: usize = 512;
pub const MAX_FALLING_BLOCKS_PER_SHARD: usize = 256;
pub const MAX_PATHFIND_NODES_PER_MOB_PER_TICK: usize = 200;

pub const BASE_GRAVITY: f64 = 0.08;
pub const PROJECTILE_GRAVITY: f64 = 0.03;
pub const VEHICLE_GRAVITY: f64 = 0.04;
pub const FALLING_BLOCK_GRAVITY: f64 = 0.04;
pub const TERMINAL_FALL_SPEED: f64 = -3.92;
pub const DEFAULT_AIR_SUPPLY: i32 = 300;
pub const DEFAULT_IFRAME_TICKS: u16 = 10;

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

/// MC 26.3 `EntityDataSerializers` typed values (`assets/meta_data_type.json`).
#[derive(Debug, Clone, PartialEq)]
pub enum EntityDataValue {
    Byte(i8),
    Int(i32),
    Long(i64),
    Float(f32),
    String(String),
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
            Self::VillagerData { .. } => 18,
            Self::OptionalUnsignedInt(_) => 19,
            Self::Pose(_) => 20,
            Self::Variant { type_id, .. } => *type_id,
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
    pub const EFFECT_AMBIENCE: u8 = 11;
    pub const ARROW_COUNT: u8 = 12;
    pub const STINGER_COUNT: u8 = 13;
    pub const SLEEPING_POS: u8 = 14;
    pub const MOB_FLAGS: u8 = 15;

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
    pub const CAT_COLLAR_COLOR: u8 = 23;
    pub const HORSE_FLAGS: u8 = 18;
    pub const HORSE_VARIANT: u8 = 19;
    pub const CHESTED_HORSE_HAS_CHEST: u8 = 19;
    pub const CAMEL_DASH: u8 = 19;
    pub const CAMEL_LAST_POSE_TICK: u8 = 20;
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
}

impl EntityData {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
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
        self.set(data_idx::HEALTH, EntityDataValue::Float(health));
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

fn encode_nbt_string_tag(out: &mut Vec<u8>, text: &str) {
    // MC 26.3 network text component NBT TAG_String (`0x08`) without root name.
    out.push(0x08);
    let bytes = text.as_bytes();
    let len = bytes.len().min(u16::MAX as usize);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(&bytes[..len]);
}

fn encode_value_payload(out: &mut Vec<u8>, value: &EntityDataValue) {
    match value {
        EntityDataValue::Byte(v) => out.push(*v as u8),
        EntityDataValue::Int(v) => push_varint(out, *v),
        EntityDataValue::Long(v) => push_varlong(out, *v),
        EntityDataValue::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        EntityDataValue::String(s) => {
            let bytes = s.as_bytes();
            push_varint(out, bytes.len() as i32);
            out.extend_from_slice(bytes);
        }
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
    pub kind: ProjectileKind,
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
            ((base as f32 * self.demand as f32 * self.price_multiplier).floor()) as i32;
        (base + demand_adj + self.special_price_diff).clamp(1, 64) as u8
    }
}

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
            Self::MinorPositive => 200,
            Self::MajorPositive => 100,
            Self::Trading => 25,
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaEffectCloudState {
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
        data.set(data_idx::POSE, EntityDataValue::Pose(EntityPose::Standing));
        if max_health > 0.0 {
            data.set(data_idx::HEALTH, EntityDataValue::Float(max_health));
        }
        if let EntityKindState::Mob(ref brain) = kind
            && let Some(ref v) = brain.villager
            && !v.is_wandering_trader
        {
            data.set_villager_data(v.biome_type, v.profession, v.level);
        }
        Self {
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
        }
    }

    #[inline]
    pub fn meta(&self) -> &'static EntityTypeMeta {
        self.type_id
            .meta()
            .unwrap_or(&ENTITIES[EntityTypeId::PIG.0 as usize])
    }

    #[inline]
    pub fn dimensions(&self) -> (f64, f64) {
        let meta = self.meta();
        match &self.kind {
            EntityKindState::Mob(b) if b.is_baby => {
                (f64::from(meta.width) * 0.5, f64::from(meta.height) * 0.5)
            }
            EntityKindState::Mob(b)
                if matches!(self.type_id, EntityTypeId::SLIME | EntityTypeId::MAGMA_CUBE) =>
            {
                let scale = f64::from(b.slime_size.max(1)) * 0.255;
                (0.51 * scale * 4.0, 0.51 * scale * 4.0)
            }
            _ => (f64::from(meta.width), f64::from(meta.height)),
        }
    }

    #[inline]
    pub fn aabb(&self) -> EntityAabb {
        let (w, h) = self.dimensions();
        EntityAabb::from_pos_size(self.pos, w, h)
    }

    #[inline]
    pub fn eye_pos(&self) -> [f64; 3] {
        let meta = self.meta();
        let eye_y = if matches!(&self.kind, EntityKindState::Mob(b) if b.is_baby) {
            f64::from(meta.eye_height) * 0.5
        } else {
            f64::from(meta.eye_height)
        };
        [self.pos[0], self.pos[1] + eye_y, self.pos[2]]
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
        if self.removed || self.max_health <= 0.0 || self.health <= 0.0 || !amount.is_finite() {
            return 0.0;
        }
        if self.invulnerable_ticks > 0 {
            return 0.0;
        }
        let applied = amount.max(0.0);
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
                kind,
                owner_id: None,
                target_id: None,
                base_damage: 2.0,
                pierce_level: 0,
                loyalty: 0,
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
            poses: [[0.0; 3]; 6],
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
    let min_x = aabb.min[0].floor() as i32 - 1;
    let max_x = aabb.max[0].floor() as i32 + 1;
    let min_y = aabb.min[1].floor() as i32 - 1;
    let max_y = aabb.max[1].floor() as i32 + 1;
    let min_z = aabb.min[2].floor() as i32 - 1;
    let max_z = aabb.max[2].floor() as i32 + 1;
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

fn move_with_collision(
    pos: [f64; 3],
    vel: [f64; 3],
    width: f64,
    height: f64,
    step_height: f64,
    world: &dyn WorldAccess,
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

    let mut cur = start_aabb;
    let dy = clip_axis(&cur, &colliders, 1, vel[1]);
    cur.min[1] += dy;
    cur.max[1] += dy;

    let dx = clip_axis(&cur, &colliders, 0, vel[0]);
    cur.min[0] += dx;
    cur.max[0] += dx;

    let dz = clip_axis(&cur, &colliders, 2, vel[2]);
    cur.min[2] += dz;
    cur.max[2] += dz;

    let horiz_blocked = (dx - vel[0]).abs() > 1.0e-6 || (dz - vel[2]).abs() > 1.0e-6;
    let mut final_dx = dx;
    let mut final_dy = dy;
    let mut final_dz = dz;
    let mut final_aabb = cur;

    // 1-block / step_height step-up when grounded or landing.
    let on_ground_after_y = vel[1] <= 0.0 && (dy - vel[1]).abs() > 1.0e-6;
    if step_height > 0.0 && horiz_blocked && on_ground_after_y {
        let mut stepped = start_aabb;
        let up = clip_axis(&stepped, &colliders, 1, step_height);
        stepped.min[1] += up;
        stepped.max[1] += up;
        let sdx = clip_axis(&stepped, &colliders, 0, vel[0]);
        stepped.min[0] += sdx;
        stepped.max[0] += sdx;
        let sdz = clip_axis(&stepped, &colliders, 2, vel[2]);
        stepped.min[2] += sdz;
        stepped.max[2] += sdz;
        let down = clip_axis(&stepped, &colliders, 1, -up + vel[1]);
        stepped.min[1] += down;
        stepped.max[1] += down;
        if sdx * sdx + sdz * sdz > dx * dx + dz * dz {
            final_aabb = stepped;
            final_dx = sdx;
            final_dy = up + down;
            final_dz = sdz;
        }
    }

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

/// Step one entity's physics, fluid buoyancy, collision, fall damage, fire, and drowning.
pub fn step_entity_physics(
    entity: &mut EntityInstance,
    world: &dyn WorldAccess,
    events: &mut dyn EntityWorldAccess,
) -> PhysicsStepOutcome {
    if entity.removed {
        return PhysicsStepOutcome {
            moved: false,
            landed: false,
            fall_damage: 0.0,
            fire_damage: 0.0,
            drown_damage: 0.0,
            died: false,
        };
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

    entity.in_water = feet_fluid.is_some_and(|(f, _, _)| f.is_water())
        || eye_fluid.is_some_and(|(f, _, _)| f.is_water());
    entity.in_lava = feet_fluid.is_some_and(|(f, _, _)| f.is_lava())
        || eye_fluid.is_some_and(|(f, _, _)| f.is_lava());

    if entity.in_water {
        entity.fire_ticks = 0;
        entity.fall_distance = 0.0;
        entity.data.set_shared_flag(SHARED_FLAG_ON_FIRE, false);
    }
    if entity.in_lava && !meta.fire_immune {
        entity.fire_ticks = entity.fire_ticks.max(300);
        entity.data.set_shared_flag(SHARED_FLAG_ON_FIRE, true);
    }

    // Gravity and buoyancy.
    if !entity.no_gravity && entity.riding_entity_id.is_none() {
        let gravity = match &entity.kind {
            EntityKindState::Projectile(_) => PROJECTILE_GRAVITY,
            EntityKindState::Boat(_) | EntityKindState::Minecart(_) => VEHICLE_GRAVITY,
            EntityKindState::FallingBlock(_) | EntityKindState::Item(_) => FALLING_BLOCK_GRAVITY,
            _ => BASE_GRAVITY,
        };
        if entity.in_water {
            match &entity.kind {
                EntityKindState::Boat(_) => {
                    // Boats float up strongly when submerged in water.
                    let water_surface_y = f64::from(feet_block.y) + 0.875;
                    let submergence = (water_surface_y - entity.pos[1]).clamp(-0.5, 1.0);
                    entity.vel[1] += submergence * 0.065;
                    entity.vel[1] *= 0.85;
                }
                EntityKindState::Item(_) | EntityKindState::XpOrb(_) => {
                    entity.vel[1] = (entity.vel[1] + 0.005).min(0.06);
                }
                EntityKindState::FallingBlock(_) | EntityKindState::PrimedTnt(_) => {
                    entity.vel[1] = (entity.vel[1] - gravity * 0.5).max(TERMINAL_FALL_SPEED);
                }
                _ if meta.is_aquatic => {
                    entity.vel[1] *= 0.8;
                }
                _ if entity.type_id != EntityTypeId::IRON_GOLEM => {
                    // Standard mobs float/tread water when submerged.
                    entity.vel[1] = (entity.vel[1] + 0.025).min(0.12);
                }
                _ => {
                    entity.vel[1] = (entity.vel[1] - gravity * 0.5).max(TERMINAL_FALL_SPEED);
                }
            }
        } else if entity.in_lava {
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
            entity.vel[1] = (entity.vel[1] - gravity).max(TERMINAL_FALL_SPEED);
        }
    }

    // Resolve movement with AABB collision.
    let (w, h) = entity.dimensions();
    let step_height = if matches!(entity.kind, EntityKindState::Mount(_))
        || entity.type_id == EntityTypeId::RAVAGER
    {
        1.0
    } else if meta.mob || entity.type_id == EntityTypeId::PLAYER {
        0.6
    } else {
        0.0
    };

    if entity.riding_entity_id.is_none() {
        let (next_pos, next_vel, on_ground, horiz_col, vert_col) =
            move_with_collision(entity.pos, entity.vel, w, h, step_height, world);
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

    PhysicsStepOutcome {
        moved,
        landed,
        fall_damage,
        fire_damage,
        drown_damage,
        died,
    }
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

#[derive(Debug, Clone)]
pub struct EntityShardManager {
    entities: Vec<EntityInstance>,
    next_entity_id: i32,
    non_player_count: usize,
    falling_block_count: usize,
    entity_effects: HashMap<i32, EffectSet>,
    cloud_victims: HashMap<i32, Vec<(i32, u32)>>,
    cloud_extra: HashMap<i32, AreaEffectCloudExtra>,
    pierced_entities: HashMap<i32, Vec<i32>>,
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
            next_entity_id: 1,
            non_player_count: 0,
            falling_block_count: 0,
            entity_effects: HashMap::new(),
            cloud_victims: HashMap::new(),
            cloud_extra: HashMap::new(),
            pierced_entities: HashMap::new(),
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

    fn cleanup_entity_side_tables(&mut self, id: i32) {
        self.entity_effects.remove(&id);
        self.cloud_victims.remove(&id);
        self.cloud_extra.remove(&id);
        self.pierced_entities.remove(&id);
        self.mob_extra.remove(&id);
    }

    pub fn tick_entity_effects(&mut self, world_tick: u64) {
        let ids: Vec<i32> = self.entity_effects.keys().copied().collect();
        for id in ids {
            let Some((health, max_health, is_undead, alive)) = self
                .entities
                .iter()
                .find(|e| e.id == id && !e.removed)
                .map(|e| (e.health, e.max_health, e.meta().is_undead, e.is_alive()))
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
                    if ent.health <= 0.0 {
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
        (id, uuid)
    }

    pub fn spawn_player(&mut self, uuid: [u8; 16], dimension: DimensionId, pos: [f64; 3]) -> i32 {
        let id = self.next_entity_id.max(1);
        self.next_entity_id = id.saturating_add(1);
        let inst = EntityInstance::new(id, uuid, EntityTypeId::PLAYER, dimension, pos);
        self.entities.push(inst);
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
        self.entities.push(inst);
        Ok(id)
    }

    pub fn get(&self, id: i32) -> Option<&EntityInstance> {
        self.entities.iter().find(|e| e.id == id && !e.removed)
    }

    pub fn get_mut(&mut self, id: i32) -> Option<&mut EntityInstance> {
        self.entities.iter_mut().find(|e| e.id == id && !e.removed)
    }

    pub fn remove_entity(&mut self, id: i32) -> Option<EntityInstance> {
        let idx = self.entities.iter().position(|e| e.id == id)?;
        let removed = self.entities.swap_remove(idx);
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
                let ent = self.entities.swap_remove(i);
                if ent.type_id != EntityTypeId::PLAYER {
                    self.non_player_count = self.non_player_count.saturating_sub(1);
                    if ent.type_id == EntityTypeId::FALLING_BLOCK {
                        self.falling_block_count = self.falling_block_count.saturating_sub(1);
                    }
                }
                self.cleanup_entity_side_tables(ent.id);
                purged.push(ent);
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

        struct DeferredProjHit {
            target_id: i32,
            damage: f32,
            src_pos: Option<[f64; 3]>,
            knockback: Option<[f64; 3]>,
            fire_ticks: i16,
            effect: Option<ActiveEffect>,
        }
        struct DeferredSplash {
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
            ) {
                continue;
            }

            // Homing steering for ShulkerBullet before physics.
            if let EntityKindState::Projectile(ref proj) = self.entities[idx].kind
                && proj.kind == ProjectileKind::ShulkerBullet
                && !proj.in_ground
                && let Some(tid) = proj.target_id
                && let Some(tpos) = self
                    .entities
                    .iter()
                    .find(|e| e.id == tid && !e.removed && e.is_alive())
                    .map(|e| e.eye_pos())
            {
                let cur = self.entities[idx].pos;
                let dx = tpos[0] - cur[0];
                let dy = tpos[1] - cur[1];
                let dz = tpos[2] - cur[2];
                let d = (dx * dx + dy * dy + dz * dz).sqrt();
                if d > 1.0e-4 {
                    self.entities[idx].vel[0] += (dx / d * 0.45 - self.entities[idx].vel[0]) * 0.25;
                    self.entities[idx].vel[1] += (dy / d * 0.45 - self.entities[idx].vel[1]) * 0.25;
                    self.entities[idx].vel[2] += (dz / d * 0.45 - self.entities[idx].vel[2]) * 0.25;
                }
            }

            let pre_pos = self.entities[idx].pos;
            let pre_vel = self.entities[idx].vel;

            if matches!(self.entities[idx].kind, EntityKindState::Minecart(_)) {
                let mc_out = step_minecart_physics(&mut self.entities[idx], world);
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

            if matches!(self.entities[idx].kind, EntityKindState::AreaEffectCloud(_)) {
                self.entities[idx].age_ticks = self.entities[idx].age_ticks.saturating_add(1);
                self.entities[idx].vel = [0.0; 3];
            } else {
                let _ = step_entity_physics(&mut self.entities[idx], world, events);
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

            // Pre-compute entity-vs-entity scans while `self.entities` is borrowed only immutably.
            let proj_hit: Option<(f64, i32, bool, bool)> =
                if let EntityKindState::Projectile(ref proj) = self.entities[idx].kind
                    && !proj.in_ground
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
                        && ((wait_time == 0 && age == 1) || (age - wait_time) % 5 == 0);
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
                                        let base = if proj_mut.kind == ProjectileKind::Trident
                                            && proj_mut.base_damage <= 2.0
                                        {
                                            8.0
                                        } else {
                                            proj_mut.base_damage
                                        };
                                        let mut dmg = (spd * base).ceil() as f32;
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
                                        }
                                        let pierce_cap = usize::from(proj_mut.pierce_level) + 1;
                                        let pierced =
                                            self.pierced_entities.entry(self_id).or_default();
                                        pierced.push(hit_id);
                                        if proj_mut.pierce_level == 0 || pierced.len() >= pierce_cap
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
                    let amp = cloud.amplifier;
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
                            (wait_time == 0 && age == 1) || (age - wait_time) % 5 == 0;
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
                                            effect: Some(ActiveEffect::new(eff_id, 100, amp)),
                                        });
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
                    let applied = target.apply_damage(hit.damage, hit.src_pos, world_tick);
                    if applied > 0.0
                        && let Some(kb) = hit.knockback
                    {
                        target.vel[0] += kb[0];
                        target.vel[1] += kb[1];
                        target.vel[2] += kb[2];
                    }
                    if target.health <= 0.0 {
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
                if eff_id == EffectId::INSTANT_DAMAGE || eff_id == EffectId::INSTANT_HEALTH {
                    let is_heal = eff_id == EffectId::INSTANT_HEALTH;
                    let heals_target = (is_heal && !is_undead) || (!is_heal && is_undead);
                    if let Some(t) = self.entities.iter_mut().find(|e| e.id == tid && !e.removed) {
                        if heals_target {
                            let heal = f32::from(4_u16 << sp.amplifier.min(4)) * scale;
                            t.health = (t.health + heal).min(t.max_health);
                            t.data.set_health(t.health);
                        } else {
                            let dmg = f32::from(6_u16 << sp.amplifier.min(4)) * scale;
                            let _ = t.apply_damage(dmg, Some(sp.center), world_tick);
                            if t.health <= 0.0 {
                                t.removed = true;
                            }
                        }
                    }
                } else {
                    let base_dur = if sp.duration > 0 { sp.duration } else { 900 };
                    let dur = ((base_dur as f32) * scale).round().max(1.0) as i32;
                    self.apply_effect(tid, ActiveEffect::new(eff_id, dur, sp.amplifier));
                }
            }
        }

        // Apply wind charge knockback bursts.
        for wb in pending_wind_bursts {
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
                if d2 <= r2 {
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
                    radius: cs.radius,
                    duration: cs.duration,
                    wait_time: cs.wait_time,
                    effect_id: cs.effect_id,
                    amplifier: cs.amplifier,
                });
                self.set_cloud_extra(cid, cs.owner_id, cs.radius_per_tick, 10);
            }
        }

        // Apply EnderPearl teleports.
        for (oid, tp_pos) in pending_pearl_tp {
            if let Some(owner) = self.entities.iter_mut().find(|e| e.id == oid && !e.removed) {
                owner.pos = tp_pos;
                owner.vel = [0.0; 3];
                owner.fall_distance = 0.0;
                let _ = owner.apply_damage(5.0, None, world_tick);
            }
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
        self.tick_entity_effects(world_tick);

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

        let _ = self.purge_removed();
    }
}

#[inline]
const fn splitmix64_local(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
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

fn rail_snap_pos(world: &dyn WorldAccess, x: f64, y: f64, z: f64) -> Option<[f64; 3]> {
    let (rpos, state, _) = find_rail_pos(world, [x, y, z])?;
    let shape = get_property(state, "shape").unwrap_or("north_south");
    let (e0, e1) = rail_exits(shape);
    let x0 = f64::from(rpos.x) + 0.5 + f64::from(e0[0]) * 0.5;
    let y0 = f64::from(rpos.y) + 0.0625 + f64::from(e0[1]) * 0.5;
    let z0 = f64::from(rpos.z) + 0.5 + f64::from(e0[2]) * 0.5;
    let x1 = f64::from(rpos.x) + 0.5 + f64::from(e1[0]) * 0.5;
    let y1 = f64::from(rpos.y) + 0.0625 + f64::from(e1[1]) * 0.5;
    let z1 = f64::from(rpos.z) + 0.5 + f64::from(e1[2]) * 0.5;
    let xd = x1 - x0;
    let yd = (y1 - y0) * 2.0;
    let zd = z1 - z0;
    let progress = if xd.abs() < 1.0e-9 {
        z - f64::from(rpos.z)
    } else if zd.abs() < 1.0e-9 {
        x - f64::from(rpos.x)
    } else {
        let xx = x - x0;
        let zz = z - z0;
        (xx * xd + zz * zd) * 2.0
    };
    let sx = x0 + xd * progress;
    let mut sy = y0 + yd * progress;
    let sz = z0 + zd * progress;
    if yd < 0.0 {
        sy += 1.0;
    } else if yd > 0.0 {
        sy += 0.5;
    }
    Some([sx, sy, sz])
}

struct MinecartStepOutcome {
    removed: bool,
    explosion: Option<([f64; 3], f32, bool, bool)>,
    eject_passengers: bool,
}

/// MC 26.3 `OldMinecartBehavior` rail snapping, ascending/descending slopes,
/// powered/detector/activator rails, and off-rail physics.
fn step_minecart_physics(
    entity: &mut EntityInstance,
    world: &mut dyn WorldAccess,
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
        if mc.tnt_fuse >= 0 {
            if mc.tnt_fuse == 0 {
                explode_tnt = true;
            } else {
                mc.tnt_fuse -= 1;
            }
        }
        if mc.fuel_ticks > 0 {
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

    let max_speed = if entity.in_water { 0.2 } else { 0.4 };
    let has_passenger = !entity.passenger_ids.is_empty();

    if let Some((rail_pos, state, rail_name)) = find_rail_pos(world, entity.pos) {
        entity.fall_distance = 0.0;
        let old_snap = rail_snap_pos(world, entity.pos[0], entity.pos[1], entity.pos[2]);
        let shape = get_property(state, "shape").unwrap_or("north_south");

        let mut power_track = false;
        let mut halt_track = false;
        if rail_name == "powered_rail" {
            if get_property(state, "powered") == Some("true") {
                power_track = true;
            } else {
                halt_track = true;
            }
        } else if rail_name == "detector_rail" {
            if get_property(state, "powered") == Some("false")
                && let Some(on_st) = with_property(state, "powered", "true")
            {
                let _ = world.set_block(rail_pos, on_st);
            }
        } else if rail_name == "activator_rail"
            && get_property(state, "powered") == Some("true")
            && let EntityKindState::Minecart(ref mut mc) = entity.kind
        {
            match mc.kind {
                MinecartKind::Tnt if mc.tnt_fuse < 0 => {
                    mc.tnt_fuse = 80;
                }
                MinecartKind::Rideable => {
                    eject_passengers = true;
                }
                _ => {}
            }
        }

        let mut y = f64::from(rail_pos.y);
        let slide_speed = if entity.in_water {
            0.007_812_5 * 0.2
        } else {
            0.007_812_5
        };
        match shape {
            "ascending_east" => {
                entity.vel[0] -= slide_speed;
                y += 1.0;
            }
            "ascending_west" => {
                entity.vel[0] += slide_speed;
                y += 1.0;
            }
            "ascending_north" => {
                entity.vel[2] += slide_speed;
                y += 1.0;
            }
            "ascending_south" => {
                entity.vel[2] -= slide_speed;
                y += 1.0;
            }
            _ => {}
        }

        let (e0, e1) = rail_exits(shape);
        let mut xd = f64::from(e1[0] - e0[0]);
        let mut zd = f64::from(e1[2] - e0[2]);
        let exit_len = (xd * xd + zd * zd).sqrt().max(1.0);
        if entity.vel[0] * xd + entity.vel[2] * zd < 0.0 {
            xd = -xd;
            zd = -zd;
        }
        let h_mag = (entity.vel[0] * entity.vel[0] + entity.vel[2] * entity.vel[2])
            .sqrt()
            .min(2.0);
        entity.vel[0] = h_mag * xd / exit_len;
        entity.vel[2] = h_mag * zd / exit_len;

        if halt_track {
            let hspd = (entity.vel[0] * entity.vel[0] + entity.vel[2] * entity.vel[2]).sqrt();
            if hspd < 0.03 {
                entity.vel = [0.0; 3];
            } else {
                entity.vel[0] *= 0.5;
                entity.vel[1] = 0.0;
                entity.vel[2] *= 0.5;
            }
        }

        // Snap onto rail centerline before horizontal step.
        let x0 = f64::from(rail_pos.x) + 0.5 + f64::from(e0[0]) * 0.5;
        let z0 = f64::from(rail_pos.z) + 0.5 + f64::from(e0[2]) * 0.5;
        let x1 = f64::from(rail_pos.x) + 0.5 + f64::from(e1[0]) * 0.5;
        let z1 = f64::from(rail_pos.z) + 0.5 + f64::from(e1[2]) * 0.5;
        let seg_dx = x1 - x0;
        let seg_dz = z1 - z0;
        let progress = if seg_dx.abs() < 1.0e-9 {
            entity.pos[2] - f64::from(rail_pos.z)
        } else if seg_dz.abs() < 1.0e-9 {
            entity.pos[0] - f64::from(rail_pos.x)
        } else {
            ((entity.pos[0] - x0) * seg_dx + (entity.pos[2] - z0) * seg_dz) * 2.0
        };
        entity.pos[0] = x0 + seg_dx * progress;
        entity.pos[1] = y;
        entity.pos[2] = z0 + seg_dz * progress;

        let pax_scale = if has_passenger { 0.75 } else { 1.0 };
        let step_vel = [
            (entity.vel[0] * pax_scale).clamp(-max_speed, max_speed),
            0.0,
            (entity.vel[2] * pax_scale).clamp(-max_speed, max_speed),
        ];
        let (w, h) = entity.dimensions();
        let (next_pos, _mv, _, horiz_col, _) =
            move_with_collision(entity.pos, step_vel, w, h, 0.0, world);
        entity.pos = next_pos;
        entity.horizontal_collision = horiz_col;
        entity.on_ground = true;

        // Ascending rail exit Y transition.
        let cx = entity.pos[0].floor() as i32;
        let cz = entity.pos[2].floor() as i32;
        if e0[1] != 0 && cx - rail_pos.x == e0[0] && cz - rail_pos.z == e0[2] {
            entity.pos[1] += f64::from(e0[1]);
        } else if e1[1] != 0 && cx - rail_pos.x == e1[0] && cz - rail_pos.z == e1[2] {
            entity.pos[1] += f64::from(e1[1]);
        }

        // Natural slowdown on rail.
        let slowdown = if has_passenger { 0.997 } else { 0.96 };
        entity.vel[0] *= slowdown;
        entity.vel[1] = 0.0;
        entity.vel[2] *= slowdown;
        if entity.in_water {
            entity.vel[0] *= 0.95;
            entity.vel[2] *= 0.95;
        }

        if let Some(new_snap) = rail_snap_pos(world, entity.pos[0], entity.pos[1], entity.pos[2]) {
            if let Some(old_s) = old_snap {
                let slope_boost = (old_s[1] - new_snap[1]) * 0.05;
                let hspd = (entity.vel[0] * entity.vel[0] + entity.vel[2] * entity.vel[2]).sqrt();
                if hspd > 0.0 {
                    let mul = (hspd + slope_boost) / hspd;
                    entity.vel[0] *= mul;
                    entity.vel[2] *= mul;
                }
            }
            entity.pos[1] = new_snap[1];
        }

        let xn = entity.pos[0].floor() as i32;
        let zn = entity.pos[2].floor() as i32;
        if xn != rail_pos.x || zn != rail_pos.z {
            let hspd = (entity.vel[0] * entity.vel[0] + entity.vel[2] * entity.vel[2]).sqrt();
            entity.vel[0] = hspd * f64::from(xn - rail_pos.x);
            entity.vel[2] = hspd * f64::from(zn - rail_pos.z);
        }

        if power_track {
            let hspd = (entity.vel[0] * entity.vel[0] + entity.vel[2] * entity.vel[2]).sqrt();
            if hspd > 0.01 {
                entity.vel[0] += entity.vel[0] / hspd * 0.06;
                entity.vel[2] += entity.vel[2] / hspd * 0.06;
            } else if shape == "east_west" {
                let west = BlockPos {
                    x: rail_pos.x - 1,
                    y: rail_pos.y,
                    z: rail_pos.z,
                };
                let east = BlockPos {
                    x: rail_pos.x + 1,
                    y: rail_pos.y,
                    z: rail_pos.z,
                };
                if world.get_block(west).is_ok_and(blocks_motion) {
                    entity.vel[0] = 0.02;
                } else if world.get_block(east).is_ok_and(blocks_motion) {
                    entity.vel[0] = -0.02;
                }
            } else if shape == "north_south" {
                let north = BlockPos {
                    x: rail_pos.x,
                    y: rail_pos.y,
                    z: rail_pos.z - 1,
                };
                let south = BlockPos {
                    x: rail_pos.x,
                    y: rail_pos.y,
                    z: rail_pos.z + 1,
                };
                if world.get_block(north).is_ok_and(blocks_motion) {
                    entity.vel[2] = 0.02;
                } else if world.get_block(south).is_ok_and(blocks_motion) {
                    entity.vel[2] = -0.02;
                }
            }
        }

        if entity.vel[0].abs() > 1.0e-5 || entity.vel[2].abs() > 1.0e-5 {
            entity.yaw = (-entity.vel[0]).atan2(entity.vel[2]).to_degrees() as f32;
        }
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
        let (next_pos, next_vel, on_ground, horiz_col, vert_col) =
            move_with_collision(entity.pos, entity.vel, w, h, 0.0, world);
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
    use ironleaf_model::{BlockEntityRecord, WorldError};
    use std::collections::HashMap;

    struct MockWorld {
        blocks: HashMap<BlockPos, VanillaBlockState>,
    }

    impl MockWorld {
        fn flat() -> Self {
            Self {
                blocks: HashMap::new(),
            }
        }
    }

    #[derive(Default)]
    struct MockEntityOps {
        explosions: Vec<([f64; 3], f32, bool, bool)>,
    }

    impl WorldAccess for MockWorld {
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
            }
        }
        for _ in 0..3 {
            mgr.tick_non_mob_entities(&mut world, &mut ops);
        }
        assert!(
            mgr.entity_effects(cid)
                .is_some_and(|s| s.has(EffectId::POISON)),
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
}
