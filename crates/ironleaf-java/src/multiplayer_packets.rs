//! Bounded Minecraft 26.3 (protocol 777) multiplayer Play packet codecs.
//! Wire layouts and packet IDs match `Smith2912/minecraft-server-reference` at
//! commit `70d6596173e53d4191e0b815ccc6f1af45bda098` (`GameProtocols.java`).
#![forbid(unsafe_code)]

use crate::chunk_semantics::{
    self, ChunkGeometry, LIGHT_ARRAY_BYTES, LightInput, SemanticError, SemanticLimits,
};
use crate::join::CommonSpawnInfo;
use crate::packed_position;
use ironleaf_nbt::parse_prefix;
use ironleaf_nbt::{NbtError, NbtLimits, RootMode};
use ironleaf_wire::{
    WireError,
    primitive::{Reader, StringLimits, encode_varint},
};

/// `BuiltInRegistries.ENTITY_TYPE` zero-based indices (`EntityTypes.java` at
/// `70d6596173e53d4191e0b815ccc6f1af45bda098`, 161 `Registry.register` entries
/// `0..=160`; verified `ACACIA_BOAT=0`, `COW=30`, `PIG=101`, `SHEEP=114`,
/// `ZOMBIE=154`, `PLAYER=159`, `FISHING_BOBBER=160` on the same declaration list).
pub const COW_ENTITY_TYPE_ID: i32 = 30;
pub const PIG_ENTITY_TYPE_ID: i32 = 101;
pub const SHEEP_ENTITY_TYPE_ID: i32 = 114;
pub const ZOMBIE_ENTITY_TYPE_ID: i32 = 154;
pub const PLAYER_ENTITY_TYPE_ID: i32 = 159;

/// `BuiltInRegistries.MENU` zero-based indices (`MenuType.java`).
pub const MENU_TYPE_GENERIC_9X3: i32 = 2;
pub const MENU_TYPE_CRAFTING: i32 = 12;
pub const MENU_TYPE_FURNACE: i32 = 14;

/// Exact 26.3 clientbound Play packet IDs (`GameProtocols.CLIENTBOUND_TEMPLATE`).
pub const CLIENTBOUND_ADD_ENTITY_ID: i32 = 0x01;
pub const CLIENTBOUND_ANIMATE_ID: i32 = 0x02;
pub const CLIENTBOUND_BLOCK_UPDATE_ID: i32 = 0x08;
pub const CLIENTBOUND_CONTAINER_CLOSE_ID: i32 = 0x11;
pub const CLIENTBOUND_CONTAINER_SET_CONTENT_ID: i32 = 0x12;
pub const CLIENTBOUND_CONTAINER_SET_DATA_ID: i32 = 0x13;
pub const CLIENTBOUND_CONTAINER_SET_SLOT_ID: i32 = 0x14;
pub const CLIENTBOUND_DAMAGE_EVENT_ID: i32 = 0x19;
pub const CLIENTBOUND_ENTITY_POSITION_SYNC_ID: i32 = 0x23;
pub const CLIENTBOUND_HURT_ANIMATION_ID: i32 = 0x2b;
pub const CLIENTBOUND_LIGHT_UPDATE_ID: i32 = 0x31;
pub const CLIENTBOUND_MOVE_ENTITY_POS_ID: i32 = 0x36;
pub const CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID: i32 = 0x37;
pub const CLIENTBOUND_MOVE_ENTITY_ROT_ID: i32 = 0x39;
pub const CLIENTBOUND_OPEN_SCREEN_ID: i32 = 0x3c;
pub const CLIENTBOUND_PLAYER_INFO_REMOVE_ID: i32 = 0x46;
pub const CLIENTBOUND_PLAYER_INFO_UPDATE_ID: i32 = 0x47;
pub const CLIENTBOUND_REMOVE_ENTITIES_ID: i32 = 0x4e;
pub const CLIENTBOUND_RESPAWN_ID: i32 = 0x54;
pub const CLIENTBOUND_ROTATE_HEAD_ID: i32 = 0x55;
pub const CLIENTBOUND_SET_ENTITY_MOTION_ID: i32 = 0x67;
pub const CLIENTBOUND_SET_EQUIPMENT_ID: i32 = 0x68;
pub const CLIENTBOUND_SET_HEALTH_ID: i32 = 0x6a;
pub const CLIENTBOUND_SET_TIME_ID: i32 = 0x73;
pub const CLIENTBOUND_SWING_ANIMATION_ID: i32 = 0x7b;
pub const CLIENTBOUND_SYSTEM_CHAT_ID: i32 = 0x7c;

/// Exact 26.3 serverbound Play packet IDs (`GameProtocols.SERVERBOUND_TEMPLATE`).
pub const SERVERBOUND_ATTACK_ID: i32 = 0x01;
pub const SERVERBOUND_CHAT_COMMAND_ID: i32 = 0x07;
pub const SERVERBOUND_CHAT_ID: i32 = 0x09;
pub const SERVERBOUND_CLIENT_COMMAND_ID: i32 = 0x0c;
pub const SERVERBOUND_CONTAINER_CLICK_ID: i32 = 0x12;
pub const SERVERBOUND_CONTAINER_CLOSE_ID: i32 = 0x13;
pub const SERVERBOUND_INTERACT_ID: i32 = 0x1a;
/// `GamePacketTypes.SERVERBOUND_PUNCH` (arm swing / punch unit packet).
pub const SERVERBOUND_SWING_ID: i32 = 0x2e;
pub const SERVERBOUND_USE_ITEM_ID: i32 = 0x43;

pub const MAXIMUM_PAYLOAD_BYTES: usize = 16_384;
pub const MAXIMUM_LIGHT_UPDATE_PAYLOAD_BYTES: usize = chunk_semantics::MAXIMUM_SEMANTIC_BYTES;
pub const MAXIMUM_ENTRIES: usize = 128;
pub const MAXIMUM_CHAT_TEXT_BYTES: usize = 512;
pub const MAXIMUM_COMMAND_BYTES: usize = 512;

const LP_VEC3_MAX: f64 = 1.717_986_918_3e10;
const LP_VEC3_MIN: f64 = 3.051_944_088_384_301e-5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiplayerPacketError {
    PayloadLimit,
    CollectionLimit,
    TextLimit,
    InvalidUtf8,
    InvalidEnum(i32),
    InvalidBoolean(u8),
    InvalidScalar,
    InvalidIdentifier,
    NegativeValue,
    TrailingPayload,
    UnknownPacketId(i32),
    Wire(WireError),
    Nbt(NbtError),
    PackedPosition(packed_position::PackedPositionError),
    AllocationCapacity,
}

impl From<WireError> for MultiplayerPacketError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

impl From<NbtError> for MultiplayerPacketError {
    fn from(error: NbtError) -> Self {
        Self::Nbt(error)
    }
}

impl From<packed_position::PackedPositionError> for MultiplayerPacketError {
    fn from(error: packed_position::PackedPositionError) -> Self {
        Self::PackedPosition(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimateAction {
    WakeUp = 0,
    CriticalHit = 1,
    MagicCriticalHit = 2,
}

impl AnimateAction {
    fn from_u8(value: u8) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::WakeUp),
            1 => Ok(Self::CriticalHit),
            2 => Ok(Self::MagicCriticalHit),
            other => Err(MultiplayerPacketError::InvalidEnum(i32::from(other))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Main = 0,
    Off = 1,
}

impl Hand {
    fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Main),
            1 => Ok(Self::Off),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwingAnimationKind {
    None = 0,
    Whack = 1,
    Stab = 2,
}

impl SwingAnimationKind {
    fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::Whack),
            2 => Ok(Self::Stab),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentSlot {
    MainHand = 0,
    OffHand = 1,
    Feet = 2,
    Legs = 3,
    Chest = 4,
    Head = 5,
    Body = 6,
    Saddle = 7,
}

impl EquipmentSlot {
    fn from_u8(value: u8) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::MainHand),
            1 => Ok(Self::OffHand),
            2 => Ok(Self::Feet),
            3 => Ok(Self::Legs),
            4 => Ok(Self::Chest),
            5 => Ok(Self::Head),
            6 => Ok(Self::Body),
            7 => Ok(Self::Saddle),
            other => Err(MultiplayerPacketError::InvalidEnum(i32::from(other))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientCommandAction {
    PerformRespawn = 0,
    RequestStats = 1,
    RequestGameruleValues = 2,
}

impl ClientCommandAction {
    fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::PerformRespawn),
            1 => Ok(Self::RequestStats),
            2 => Ok(Self::RequestGameruleValues),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

/// Matching `net.minecraft.world.inventory.ContainerInput` ordinals (`0..=6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerClickMode {
    Pickup = 0,
    QuickMove = 1,
    Swap = 2,
    Clone = 3,
    Throw = 4,
    QuickCraft = 5,
    PickupAll = 6,
}

impl ContainerClickMode {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Pickup),
            1 => Ok(Self::QuickMove),
            2 => Ok(Self::Swap),
            3 => Ok(Self::Clone),
            4 => Ok(Self::Throw),
            5 => Ok(Self::QuickCraft),
            6 => Ok(Self::PickupAll),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

/// Wire item stack compatible with `ItemStack.OPTIONAL_STREAM_CODEC` (empty or `item_id` + `count`
/// + optional pinned `minecraft:damage` component ID `3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotItemStack {
    pub item_id: i32,
    pub count: i32,
    pub damage: Option<i32>,
}

/// Wire hashed stack claim matching `HashedStack.STREAM_CODEC` (`ServerboundContainerClickPacket`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashedItemClaim {
    pub item_id: i32,
    pub count: i32,
    pub added_components: Vec<(i32, u32)>,
    pub removed_components: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileProperty {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

/// Bitflags matching `ClientboundPlayerInfoUpdatePacket.Action` enum ordinals `0..8`.
pub const PLAYER_INFO_ADD_PLAYER: u8 = 1 << 0;
pub const PLAYER_INFO_INITIALIZE_CHAT: u8 = 1 << 1;
pub const PLAYER_INFO_UPDATE_GAME_MODE: u8 = 1 << 2;
pub const PLAYER_INFO_UPDATE_LISTED: u8 = 1 << 3;
pub const PLAYER_INFO_UPDATE_LATENCY: u8 = 1 << 4;
pub const PLAYER_INFO_UPDATE_DISPLAY_NAME: u8 = 1 << 5;
pub const PLAYER_INFO_UPDATE_LIST_ORDER: u8 = 1 << 6;
pub const PLAYER_INFO_UPDATE_HAT: u8 = 1 << 7;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerInfoEntry {
    pub uuid: [u8; 16],
    pub name: String,
    pub properties: Vec<ProfileProperty>,
    pub game_mode: u8,
    pub listed: bool,
    pub latency_ms: i32,
    pub display_name: Option<NbtTextComponent>,
    pub list_order: i32,
    pub show_hat: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentEntry {
    pub slot: EquipmentSlot,
    pub item_id: Option<i32>,
    pub count: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NbtTextComponent {
    Plain(String),
    Compound {
        text: String,
        color: Option<String>,
        bold: Option<bool>,
    },
}

impl NbtTextComponent {
    pub fn text(&self) -> &str {
        match self {
            Self::Plain(s) => s,
            Self::Compound { text, .. } => text,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RespawnInfo {
    pub dimension_type: i32,
    pub dimension_key: String,
    pub seed: i64,
    pub game_type: u8,
    pub previous_game_type: Option<u8>,
    pub is_debug: bool,
    pub is_flat: bool,
    pub last_death_location: Option<(String, i64)>,
    pub portal_cooldown: i32,
    pub sea_level: i32,
    pub data_to_keep: u8,
}

impl RespawnInfo {
    pub fn overworld_from_spawn(spawn: CommonSpawnInfo<'_>, data_to_keep: u8) -> Self {
        Self {
            dimension_type: spawn.dimension_type,
            dimension_key: spawn.dimension_key.to_owned(),
            seed: spawn.seed,
            game_type: spawn.current_mode,
            previous_game_type: spawn.previous_mode,
            is_debug: spawn.debug,
            is_flat: spawn.flat,
            last_death_location: spawn
                .last_death
                .map(|d| (d.dimension_key.to_owned(), d.packed_position)),
            portal_cooldown: spawn.portal_cooldown,
            sea_level: spawn.sea_level,
            data_to_keep,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ClientboundMultiplayer {
    /// `0x47`: `ClientboundPlayerInfoUpdatePacket`
    PlayerInfoUpdate {
        actions: u8,
        entries: Vec<PlayerInfoEntry>,
    },
    /// `0x46`: `ClientboundPlayerInfoRemovePacket`
    PlayerInfoRemove(Vec<[u8; 16]>),
    /// `0x01`: `ClientboundAddEntityPacket`
    AddEntity {
        entity_id: i32,
        uuid: [u8; 16],
        entity_type: i32,
        position: [f64; 3],
        velocity: [f64; 3],
        pitch: f32,
        yaw: f32,
        head_yaw: f32,
        data: i32,
    },
    /// `0x4e`: `ClientboundRemoveEntitiesPacket`
    RemoveEntities(Vec<i32>),
    /// `0x23`: `ClientboundEntityPositionSyncPacket` (Linear `PositionPath`)
    EntityPositionSync {
        entity_id: i32,
        position: [f64; 3],
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    /// `0x36`: `ClientboundMoveEntityPacket.Pos` (Linear `VecDelta`)
    MoveEntityPos {
        entity_id: i32,
        delta: [i16; 3],
        on_ground: bool,
    },
    /// `0x37`: `ClientboundMoveEntityPacket.PosRot` (Linear `VecDelta`)
    MoveEntityPosRot {
        entity_id: i32,
        delta: [i16; 3],
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    /// `0x39`: `ClientboundMoveEntityPacket.Rot`
    MoveEntityRot {
        entity_id: i32,
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    /// `0x55`: `ClientboundRotateHeadPacket`
    RotateHead { entity_id: i32, head_yaw: f32 },
    /// `0x02`: `ClientboundAnimatePacket`
    Animate {
        entity_id: i32,
        action: AnimateAction,
    },
    /// `0x7b`: `ClientboundSwingAnimationPacket`
    SwingAnimation {
        entity_id: i32,
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
    },
    /// `0x2b`: `ClientboundHurtAnimationPacket`
    HurtAnimation { entity_id: i32, yaw: f32 },
    /// `0x19`: `ClientboundDamageEventPacket`
    DamageEvent {
        entity_id: i32,
        source_type_id: i32,
        source_cause_id: Option<i32>,
        source_direct_id: Option<i32>,
        source_position: Option<[f64; 3]>,
    },
    /// `0x6a`: `ClientboundSetHealthPacket`
    SetHealth {
        health: f32,
        food: i32,
        saturation: f32,
    },
    /// `0x67`: `ClientboundSetEntityMotionPacket` (`LpVec3`)
    SetEntityMotion { entity_id: i32, velocity: [f64; 3] },
    /// `0x54`: `ClientboundRespawnPacket`
    Respawn(RespawnInfo),
    /// `0x08`: `ClientboundBlockUpdatePacket`
    BlockUpdate { packed_pos: i64, state_id: i32 },
    /// `0x68`: `ClientboundSetEquipmentPacket`
    SetEquipment {
        entity_id: i32,
        slots: Vec<EquipmentEntry>,
    },
    /// `0x31`: `ClientboundLightUpdatePacket`
    LightUpdate {
        chunk_x: i32,
        chunk_z: i32,
        sky_y_mask: u32,
        block_y_mask: u32,
        empty_sky_y_mask: u32,
        empty_block_y_mask: u32,
        sky_updates: Vec<Vec<u8>>,
        block_updates: Vec<Vec<u8>>,
    },
    /// `0x73`: `ClientboundSetTimePacket` (updates `minecraft:overworld` clock `id = 0`)
    SetTime {
        game_time: i64,
        overworld_ticks: i64,
        partial_tick: f32,
        rate: f32,
    },
    /// `0x3c`: `ClientboundOpenScreenPacket`
    OpenScreen {
        container_id: i32,
        menu_type: i32,
        title: NbtTextComponent,
    },
    /// `0x13`: `ClientboundContainerSetDataPacket`
    ContainerSetData {
        container_id: i32,
        property: i16,
        value: i16,
    },
    /// `0x12`: `ClientboundContainerSetContentPacket`
    ContainerSetContent {
        container_id: i32,
        state_id: i32,
        items: Vec<Option<SlotItemStack>>,
        carried: Option<SlotItemStack>,
    },
    /// `0x14`: `ClientboundContainerSetSlotPacket`
    ContainerSetSlot {
        container_id: i32,
        state_id: i32,
        slot: i16,
        item: Option<SlotItemStack>,
    },
    /// `0x11`: `ClientboundContainerClosePacket`
    ContainerClose { container_id: i32 },
    /// `0x7c`: `ClientboundSystemChatPacket` (Network NBT `Component`)
    SystemChat {
        content: NbtTextComponent,
        overlay: bool,
    },
}

impl ClientboundMultiplayer {
    pub const fn id(&self) -> i32 {
        match self {
            Self::PlayerInfoUpdate { .. } => CLIENTBOUND_PLAYER_INFO_UPDATE_ID,
            Self::PlayerInfoRemove(_) => CLIENTBOUND_PLAYER_INFO_REMOVE_ID,
            Self::AddEntity { .. } => CLIENTBOUND_ADD_ENTITY_ID,
            Self::RemoveEntities(_) => CLIENTBOUND_REMOVE_ENTITIES_ID,
            Self::EntityPositionSync { .. } => CLIENTBOUND_ENTITY_POSITION_SYNC_ID,
            Self::MoveEntityPos { .. } => CLIENTBOUND_MOVE_ENTITY_POS_ID,
            Self::MoveEntityPosRot { .. } => CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID,
            Self::MoveEntityRot { .. } => CLIENTBOUND_MOVE_ENTITY_ROT_ID,
            Self::RotateHead { .. } => CLIENTBOUND_ROTATE_HEAD_ID,
            Self::Animate { .. } => CLIENTBOUND_ANIMATE_ID,
            Self::SwingAnimation { .. } => CLIENTBOUND_SWING_ANIMATION_ID,
            Self::HurtAnimation { .. } => CLIENTBOUND_HURT_ANIMATION_ID,
            Self::DamageEvent { .. } => CLIENTBOUND_DAMAGE_EVENT_ID,
            Self::SetHealth { .. } => CLIENTBOUND_SET_HEALTH_ID,
            Self::SetEntityMotion { .. } => CLIENTBOUND_SET_ENTITY_MOTION_ID,
            Self::Respawn(_) => CLIENTBOUND_RESPAWN_ID,
            Self::BlockUpdate { .. } => CLIENTBOUND_BLOCK_UPDATE_ID,
            Self::SetEquipment { .. } => CLIENTBOUND_SET_EQUIPMENT_ID,
            Self::SetTime { .. } => CLIENTBOUND_SET_TIME_ID,
            Self::LightUpdate { .. } => CLIENTBOUND_LIGHT_UPDATE_ID,
            Self::OpenScreen { .. } => CLIENTBOUND_OPEN_SCREEN_ID,
            Self::ContainerSetData { .. } => CLIENTBOUND_CONTAINER_SET_DATA_ID,
            Self::ContainerSetContent { .. } => CLIENTBOUND_CONTAINER_SET_CONTENT_ID,
            Self::ContainerSetSlot { .. } => CLIENTBOUND_CONTAINER_SET_SLOT_ID,
            Self::ContainerClose { .. } => CLIENTBOUND_CONTAINER_CLOSE_ID,
            Self::SystemChat { .. } => CLIENTBOUND_SYSTEM_CHAT_ID,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerboundMultiplayer {
    /// `0x09`: `ServerboundChatPacket`
    Chat {
        message: String,
        timestamp_ms: i64,
        salt: i64,
        signature: Option<Box<[u8; 256]>>,
        last_seen_offset: i32,
        last_seen_acknowledged: [u8; 3],
        last_seen_checksum: u8,
    },
    /// `0x07`: `ServerboundChatCommandPacket`
    ChatCommand { command: String },
    /// `0x01`: `ServerboundAttackPacket`
    Attack { entity_id: i32 },
    /// `0x1a`: `ServerboundInteractPacket`
    Interact {
        entity_id: i32,
        hand: Hand,
        location: [f64; 3],
        using_secondary_action: bool,
    },
    /// `0x2e`: `ServerboundPunchPacket` (arm swing / punch unit packet)
    Swing,
    /// `0x0c`: `ServerboundClientCommandPacket`
    ClientCommand(ClientCommandAction),
    /// `0x43`: `ServerboundUseItemPacket`
    UseItem {
        hand: Hand,
        sequence: i32,
        y_rot: f32,
        x_rot: f32,
    },
    /// `0x13`: `ServerboundContainerClosePacket`
    ContainerClose { container_id: i32 },
    /// `0x12`: `ServerboundContainerClickPacket`
    ContainerClick {
        container_id: i32,
        state_id: i32,
        slot_num: i16,
        button_num: i8,
        mode: ContainerClickMode,
        changed_slots: Vec<(i16, Option<HashedItemClaim>)>,
        carried: Option<HashedItemClaim>,
    },
}

impl ServerboundMultiplayer {
    pub const fn id(&self) -> i32 {
        match self {
            Self::Chat { .. } => SERVERBOUND_CHAT_ID,
            Self::ChatCommand { .. } => SERVERBOUND_CHAT_COMMAND_ID,
            Self::Attack { .. } => SERVERBOUND_ATTACK_ID,
            Self::Interact { .. } => SERVERBOUND_INTERACT_ID,
            Self::Swing => SERVERBOUND_SWING_ID,
            Self::ClientCommand(_) => SERVERBOUND_CLIENT_COMMAND_ID,
            Self::UseItem { .. } => SERVERBOUND_USE_ITEM_ID,
            Self::ContainerClose { .. } => SERVERBOUND_CONTAINER_CLOSE_ID,
            Self::ContainerClick { .. } => SERVERBOUND_CONTAINER_CLICK_ID,
        }
    }
}

pub fn pack_degrees(degrees: f32) -> u8 {
    ((degrees * 256.0_f32) / 360.0_f32).floor() as i32 as u8
}

pub fn unpack_degrees(packed: u8) -> f32 {
    f32::from(packed as i8) * (360.0_f32 / 256.0_f32)
}

pub fn encode_delta_coordinate(delta: f64) -> Option<i16> {
    if !delta.is_finite() {
        return None;
    }
    let scaled = (delta * 4096.0).round();
    if scaled < f64::from(i16::MIN) || scaled > f64::from(i16::MAX) {
        return None;
    }
    Some(scaled as i16)
}

fn push_varint(out: &mut Vec<u8>, value: i32) {
    let (bytes, len) = encode_varint(value);
    out.extend_from_slice(&bytes[..len]);
}

fn push_varlong(out: &mut Vec<u8>, value: i64) {
    let mut v = value as u64;
    while (v & !0x7f) != 0 {
        out.push(((v & 0x7f) as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn read_varlong(r: &mut Reader<'_>) -> Result<i64, MultiplayerPacketError> {
    let mut out = 0_u64;
    for shift in 0..10 {
        let byte = r.take(1, 1)?[0];
        out |= u64::from(byte & 0x7f) << (shift * 7);
        if (byte & 0x80) == 0 {
            return Ok(out as i64);
        }
    }
    Err(MultiplayerPacketError::Wire(WireError::VarIntTooLong))
}

fn read_u16_be(r: &mut Reader<'_>) -> Result<u16, MultiplayerPacketError> {
    let b = r.take(2, 2)?;
    Ok(u16::from_be_bytes([b[0], b[1]]))
}

fn read_u32_be(r: &mut Reader<'_>) -> Result<u32, MultiplayerPacketError> {
    let b = r.take(4, 4)?;
    Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_i64_be(r: &mut Reader<'_>) -> Result<i64, MultiplayerPacketError> {
    let b = r.take(8, 8)?;
    Ok(i64::from_be_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

fn read_i16_be(r: &mut Reader<'_>) -> Result<i16, MultiplayerPacketError> {
    let b = r.take(2, 2)?;
    Ok(i16::from_be_bytes([b[0], b[1]]))
}

fn read_f32_be(r: &mut Reader<'_>) -> Result<f32, MultiplayerPacketError> {
    let val = f32::from_bits(read_u32_be(r)?);
    if !val.is_finite() {
        return Err(MultiplayerPacketError::InvalidScalar);
    }
    Ok(val)
}

fn read_f64_be(r: &mut Reader<'_>) -> Result<f64, MultiplayerPacketError> {
    let b = r.take(8, 8)?;
    let val = f64::from_bits(u64::from_be_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]));
    if !val.is_finite() {
        return Err(MultiplayerPacketError::InvalidScalar);
    }
    Ok(val)
}

fn read_bool(r: &mut Reader<'_>) -> Result<bool, MultiplayerPacketError> {
    match r.take(1, 1)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(MultiplayerPacketError::InvalidBoolean(other)),
    }
}

fn push_string(
    out: &mut Vec<u8>,
    value: &str,
    max_bytes: usize,
) -> Result<(), MultiplayerPacketError> {
    if value.len() > max_bytes {
        return Err(MultiplayerPacketError::TextLimit);
    }
    let len = i32::try_from(value.len()).map_err(|_| MultiplayerPacketError::TextLimit)?;
    push_varint(out, len);
    out.extend_from_slice(value.as_bytes());
    Ok(())
}

fn read_string(
    r: &mut Reader<'_>,
    max_bytes: usize,
    max_utf16: usize,
) -> Result<String, MultiplayerPacketError> {
    let s = r.string_utf8(StringLimits {
        maximum_bytes: max_bytes,
        maximum_utf16_units: max_utf16,
    })?;
    Ok(s.to_owned())
}

fn validate_identifier(value: &str) -> Result<(), MultiplayerPacketError> {
    if value.is_empty() || value.len() > 128 {
        return Err(MultiplayerPacketError::InvalidIdentifier);
    }
    let Some((ns, path)) = value.split_once(':') else {
        return Err(MultiplayerPacketError::InvalidIdentifier);
    };
    if ns.is_empty()
        || path.is_empty()
        || !ns
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
        || !path
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_./-".contains(&b))
    {
        return Err(MultiplayerPacketError::InvalidIdentifier);
    }
    Ok(())
}

fn lp_pack(unit: f64) -> u64 {
    ((unit * 0.5 + 0.5) * 32766.0).round() as u64
}

fn lp_unpack(value: u64) -> f64 {
    ((value & 32767) as f64).min(32766.0) * 2.0 / 32766.0 - 1.0
}

fn encode_lp_vec3(out: &mut Vec<u8>, value: [f64; 3]) -> Result<(), MultiplayerPacketError> {
    if value.iter().any(|v| !v.is_finite()) {
        return Err(MultiplayerPacketError::InvalidScalar);
    }
    let [x, y, z] = value.map(|v| v.clamp(-LP_VEC3_MAX, LP_VEC3_MAX));
    let chessboard = x.abs().max(y.abs()).max(z.abs());
    if chessboard < LP_VEC3_MIN {
        out.push(0);
        return Ok(());
    }
    let scale = chessboard.ceil() as u64;
    let is_partial = (scale & 3) != scale;
    let markers = if is_partial { (scale & 3) | 4 } else { scale };
    let buffer = markers
        | (lp_pack(x / (scale as f64)) << 3)
        | (lp_pack(y / (scale as f64)) << 18)
        | (lp_pack(z / (scale as f64)) << 33);
    out.push(buffer as u8);
    out.push((buffer >> 8) as u8);
    out.extend_from_slice(&((buffer >> 16) as u32).to_be_bytes());
    if is_partial {
        let rest = i32::try_from(scale >> 2).map_err(|_| MultiplayerPacketError::InvalidScalar)?;
        push_varint(out, rest);
    }
    Ok(())
}

fn decode_lp_vec3(r: &mut Reader<'_>) -> Result<[f64; 3], MultiplayerPacketError> {
    let lowest = r.take(1, 1)?[0];
    if lowest == 0 {
        return Ok([0.0, 0.0, 0.0]);
    }
    let middle = r.take(1, 1)?[0];
    let highest = u64::from(read_u32_be(r)?);
    let buffer = (highest << 16) | (u64::from(middle) << 8) | u64::from(lowest);
    let mut scale = u64::from(lowest & 3);
    if (lowest & 4) == 4 {
        let upper =
            u32::try_from(r.varint()?).map_err(|_| MultiplayerPacketError::NegativeValue)?;
        scale |= u64::from(upper) << 2;
    }
    let s = scale as f64;
    Ok([
        lp_unpack(buffer >> 3) * s,
        lp_unpack(buffer >> 18) * s,
        lp_unpack(buffer >> 33) * s,
    ])
}

fn encode_nbt_string_field(
    out: &mut Vec<u8>,
    name: &str,
    value: &str,
) -> Result<(), MultiplayerPacketError> {
    let name_len = u16::try_from(name.len()).map_err(|_| MultiplayerPacketError::TextLimit)?;
    let val_len = u16::try_from(value.len()).map_err(|_| MultiplayerPacketError::TextLimit)?;
    out.push(0x08);
    out.extend_from_slice(&name_len.to_be_bytes());
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(&val_len.to_be_bytes());
    out.extend_from_slice(value.as_bytes());
    Ok(())
}

fn encode_nbt_component(
    out: &mut Vec<u8>,
    component: &NbtTextComponent,
) -> Result<(), MultiplayerPacketError> {
    match component {
        NbtTextComponent::Plain(text) => {
            if text.len() > MAXIMUM_CHAT_TEXT_BYTES {
                return Err(MultiplayerPacketError::TextLimit);
            }
            let len = u16::try_from(text.len()).map_err(|_| MultiplayerPacketError::TextLimit)?;
            out.push(0x08);
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(text.as_bytes());
        }
        NbtTextComponent::Compound { text, color, bold } => {
            if text.len() > MAXIMUM_CHAT_TEXT_BYTES {
                return Err(MultiplayerPacketError::TextLimit);
            }
            out.push(0x0a);
            encode_nbt_string_field(out, "text", text)?;
            if let Some(color) = color {
                if color.len() > 32 {
                    return Err(MultiplayerPacketError::TextLimit);
                }
                encode_nbt_string_field(out, "color", color)?;
            }
            if let Some(bold) = bold {
                out.push(0x01);
                out.extend_from_slice(&4_u16.to_be_bytes());
                out.extend_from_slice(b"bold");
                out.push(u8::from(*bold));
            }
            out.push(0x00);
        }
    }
    Ok(())
}

fn decode_nbt_component(r: &mut Reader<'_>) -> Result<NbtTextComponent, MultiplayerPacketError> {
    let limits = NbtLimits {
        maximum_bytes: MAXIMUM_CHAT_TEXT_BYTES * 2 + 128,
        maximum_depth: 4,
        maximum_tags: 16,
        maximum_collection_length: 16,
        maximum_string_bytes: MAXIMUM_CHAT_TEXT_BYTES,
    };
    let slice = r.remaining();
    let parsed = parse_prefix(slice, RootMode::UnnamedNetwork, limits)?;
    r.take(parsed.consumed, parsed.consumed)?;
    match parsed.tag_id {
        0x08 => {
            let mut pr = Reader::new(parsed.payload);
            let len = usize::from(read_u16_be(&mut pr)?);
            let bytes = pr.take(len, len)?;
            let text =
                core::str::from_utf8(bytes).map_err(|_| MultiplayerPacketError::InvalidUtf8)?;
            if !pr.remaining().is_empty() {
                return Err(MultiplayerPacketError::TrailingPayload);
            }
            Ok(NbtTextComponent::Plain(text.to_owned()))
        }
        0x0a => {
            let mut pr = Reader::new(parsed.payload);
            let mut text: Option<String> = None;
            let mut color: Option<String> = None;
            let mut bold: Option<bool> = None;
            loop {
                let tag = pr.take(1, 1)?[0];
                if tag == 0x00 {
                    break;
                }
                let name_len = usize::from(read_u16_be(&mut pr)?);
                let name = core::str::from_utf8(pr.take(name_len, name_len)?)
                    .map_err(|_| MultiplayerPacketError::InvalidUtf8)?;
                match tag {
                    0x08 => {
                        let val_len = usize::from(read_u16_be(&mut pr)?);
                        let val = core::str::from_utf8(pr.take(val_len, val_len)?)
                            .map_err(|_| MultiplayerPacketError::InvalidUtf8)?;
                        if name == "text" {
                            text = Some(val.to_owned());
                        } else if name == "color" {
                            color = Some(val.to_owned());
                        }
                    }
                    0x01 => {
                        let v = pr.take(1, 1)?[0];
                        if name == "bold" {
                            bold = Some(v != 0);
                        }
                    }
                    _ => return Err(MultiplayerPacketError::InvalidEnum(i32::from(tag))),
                }
            }
            Ok(NbtTextComponent::Compound {
                text: text.ok_or(MultiplayerPacketError::InvalidIdentifier)?,
                color,
                bold,
            })
        }
        other => Err(MultiplayerPacketError::InvalidEnum(i32::from(other))),
    }
}

fn nonneg(value: i32) -> Result<usize, MultiplayerPacketError> {
    usize::try_from(value).map_err(|_| MultiplayerPacketError::NegativeValue)
}

fn check_f32_arr<const N: usize>(vals: &[f32; N]) -> Result<(), MultiplayerPacketError> {
    if vals.iter().any(|v| !v.is_finite()) {
        Err(MultiplayerPacketError::InvalidScalar)
    } else {
        Ok(())
    }
}

fn check_f64_arr<const N: usize>(vals: &[f64; N]) -> Result<(), MultiplayerPacketError> {
    if vals.iter().any(|v| !v.is_finite()) {
        Err(MultiplayerPacketError::InvalidScalar)
    } else {
        Ok(())
    }
}

fn map_semantic_error(err: SemanticError) -> MultiplayerPacketError {
    match err {
        SemanticError::ByteLimit | SemanticError::ArrayLength => {
            MultiplayerPacketError::PayloadLimit
        }
        SemanticError::ArrayCount => MultiplayerPacketError::CollectionLimit,
        SemanticError::AllocationCapacity => MultiplayerPacketError::AllocationCapacity,
        SemanticError::Wire(w) => MultiplayerPacketError::Wire(w),
        _ => MultiplayerPacketError::InvalidScalar,
    }
}

fn convert_light_layers(
    layers: &[Vec<u8>],
) -> Result<Vec<[u8; LIGHT_ARRAY_BYTES]>, MultiplayerPacketError> {
    if layers.len() > chunk_semantics::MAXIMUM_LIGHT_LAYERS {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(layers.len())
        .map_err(|_| MultiplayerPacketError::AllocationCapacity)?;
    for layer in layers {
        let arr: [u8; LIGHT_ARRAY_BYTES] = layer
            .as_slice()
            .try_into()
            .map_err(|_| MultiplayerPacketError::PayloadLimit)?;
        out.push(arr);
    }
    Ok(out)
}

fn encode_optional_slot_stack(
    out: &mut Vec<u8>,
    item: Option<SlotItemStack>,
) -> Result<(), MultiplayerPacketError> {
    match item {
        None => push_varint(out, 0),
        Some(stack) => {
            if stack.count <= 0 || stack.item_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, stack.count);
            push_varint(out, stack.item_id);
            match stack.damage {
                None => {
                    push_varint(out, 0);
                    push_varint(out, 0);
                }
                Some(damage) => {
                    if damage < 0 {
                        return Err(MultiplayerPacketError::NegativeValue);
                    }
                    push_varint(out, 1);
                    push_varint(out, 0);
                    push_varint(out, 3); // `DataComponents.DAMAGE` ID 3
                    push_varint(out, damage);
                }
            }
        }
    }
    Ok(())
}

fn decode_optional_slot_stack(
    r: &mut Reader<'_>,
) -> Result<Option<SlotItemStack>, MultiplayerPacketError> {
    let count = r.varint()?;
    if count < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    if count == 0 {
        return Ok(None);
    }
    let item_id = r.varint()?;
    if item_id < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let added = r.varint()?;
    let removed = r.varint()?;
    if !(0..=1).contains(&added) || removed != 0 {
        return Err(MultiplayerPacketError::InvalidEnum(added));
    }
    let damage = if added == 1 {
        let comp_id = r.varint()?;
        if comp_id != 3 {
            return Err(MultiplayerPacketError::InvalidEnum(comp_id));
        }
        let val = r.varint()?;
        if val < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        Some(val)
    } else {
        None
    };
    Ok(Some(SlotItemStack {
        item_id,
        count,
        damage,
    }))
}

fn encode_hashed_item_claim(
    out: &mut Vec<u8>,
    claim: Option<&HashedItemClaim>,
) -> Result<(), MultiplayerPacketError> {
    match claim {
        None => out.push(0),
        Some(item) => {
            if item.item_id < 0 || item.count <= 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if item.added_components.len() > 256 || item.removed_components.len() > 256 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            out.push(1);
            push_varint(out, item.item_id);
            push_varint(out, item.count);
            push_varint(out, item.added_components.len() as i32);
            for &(comp_id, hash) in &item.added_components {
                if comp_id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                push_varint(out, comp_id);
                out.extend_from_slice(&hash.to_be_bytes());
            }
            push_varint(out, item.removed_components.len() as i32);
            for &comp_id in &item.removed_components {
                if comp_id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                push_varint(out, comp_id);
            }
        }
    }
    Ok(())
}

fn decode_hashed_item_claim(
    r: &mut Reader<'_>,
) -> Result<Option<HashedItemClaim>, MultiplayerPacketError> {
    if !read_bool(r)? {
        return Ok(None);
    }
    let item_id = r.varint()?;
    let count = r.varint()?;
    if item_id < 0 || count <= 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let added_len = nonneg(r.varint()?)?;
    if added_len > 256 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut added_components = Vec::with_capacity(added_len);
    for _ in 0..added_len {
        let comp_id = r.varint()?;
        if comp_id < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        let hash = read_u32_be(r)?;
        added_components.push((comp_id, hash));
    }
    let removed_len = nonneg(r.varint()?)?;
    if removed_len > 256 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut removed_components = Vec::with_capacity(removed_len);
    for _ in 0..removed_len {
        let comp_id = r.varint()?;
        if comp_id < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        removed_components.push(comp_id);
    }
    Ok(Some(HashedItemClaim {
        item_id,
        count,
        added_components,
        removed_components,
    }))
}

fn encode_common_spawn_info(
    out: &mut Vec<u8>,
    info: &RespawnInfo,
) -> Result<(), MultiplayerPacketError> {
    if info.dimension_type < 0 || info.portal_cooldown < 0 || info.game_type > 3 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    if info.previous_game_type.is_some_and(|m| m > 3) {
        return Err(MultiplayerPacketError::InvalidEnum(255));
    }
    validate_identifier(&info.dimension_key)?;
    push_varint(out, info.dimension_type);
    push_string(out, &info.dimension_key, 128)?;
    out.extend_from_slice(&info.seed.to_be_bytes());
    push_varint(out, i32::from(info.game_type));
    push_varint(out, info.previous_game_type.map_or(0, |m| i32::from(m) + 1));
    out.push(u8::from(info.is_debug));
    out.push(u8::from(info.is_flat));
    out.push(u8::from(info.last_death_location.is_some()));
    if let Some((dim, pos)) = &info.last_death_location {
        validate_identifier(dim)?;
        push_string(out, dim, 128)?;
        out.extend_from_slice(&pos.to_be_bytes());
    }
    push_varint(out, info.portal_cooldown);
    push_varint(out, info.sea_level);
    Ok(())
}

fn decode_common_spawn_info(r: &mut Reader<'_>) -> Result<RespawnInfo, MultiplayerPacketError> {
    let dimension_type = r.varint()?;
    if dimension_type < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let dimension_key = read_string(r, 128, 128)?;
    validate_identifier(&dimension_key)?;
    let seed = read_i64_be(r)?;
    let game_type = u8::try_from(r.varint()?)
        .ok()
        .filter(|&v| v <= 3)
        .ok_or(MultiplayerPacketError::InvalidEnum(-1))?;
    let prev_raw = r.varint()?;
    let previous_game_type = match prev_raw {
        0 => None,
        1..=4 => Some((prev_raw - 1) as u8),
        other => return Err(MultiplayerPacketError::InvalidEnum(other)),
    };
    let is_debug = read_bool(r)?;
    let is_flat = read_bool(r)?;
    let has_death = read_bool(r)?;
    let last_death_location = if has_death {
        let dim = read_string(r, 128, 128)?;
        validate_identifier(&dim)?;
        let pos = read_i64_be(r)?;
        Some((dim, pos))
    } else {
        None
    };
    let portal_cooldown = r.varint()?;
    if portal_cooldown < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let sea_level = r.varint()?;
    Ok(RespawnInfo {
        dimension_type,
        dimension_key,
        seed,
        game_type,
        previous_game_type,
        is_debug,
        is_flat,
        last_death_location,
        portal_cooldown,
        sea_level,
        data_to_keep: 0,
    })
}

pub fn encode_clientbound(
    packet: &ClientboundMultiplayer,
) -> Result<Vec<u8>, MultiplayerPacketError> {
    let mut out = Vec::new();
    match packet {
        ClientboundMultiplayer::PlayerInfoUpdate { actions, entries } => {
            if entries.len() > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            out.push(*actions);
            push_varint(&mut out, entries.len() as i32);
            for entry in entries {
                out.extend_from_slice(&entry.uuid);
                if actions & PLAYER_INFO_ADD_PLAYER != 0 {
                    if entry.name.len() > 16 {
                        return Err(MultiplayerPacketError::TextLimit);
                    }
                    push_string(&mut out, &entry.name, 16)?;
                    if entry.properties.len() > 16 {
                        return Err(MultiplayerPacketError::CollectionLimit);
                    }
                    push_varint(&mut out, entry.properties.len() as i32);
                    for prop in &entry.properties {
                        push_string(&mut out, &prop.name, 64)?;
                        push_string(&mut out, &prop.value, 32_767)?;
                        out.push(u8::from(prop.signature.is_some()));
                        if let Some(sig) = &prop.signature {
                            push_string(&mut out, sig, 1024)?;
                        }
                    }
                }
                if actions & PLAYER_INFO_INITIALIZE_CHAT != 0 {
                    out.push(0); // no RemoteChatSession
                }
                if actions & PLAYER_INFO_UPDATE_GAME_MODE != 0 {
                    if entry.game_mode > 3 {
                        return Err(MultiplayerPacketError::InvalidEnum(i32::from(
                            entry.game_mode,
                        )));
                    }
                    push_varint(&mut out, i32::from(entry.game_mode));
                }
                if actions & PLAYER_INFO_UPDATE_LISTED != 0 {
                    out.push(u8::from(entry.listed));
                }
                if actions & PLAYER_INFO_UPDATE_LATENCY != 0 {
                    push_varint(&mut out, entry.latency_ms);
                }
                if actions & PLAYER_INFO_UPDATE_DISPLAY_NAME != 0 {
                    out.push(u8::from(entry.display_name.is_some()));
                    if let Some(name) = &entry.display_name {
                        encode_nbt_component(&mut out, name)?;
                    }
                }
                if actions & PLAYER_INFO_UPDATE_LIST_ORDER != 0 {
                    push_varint(&mut out, entry.list_order);
                }
                if actions & PLAYER_INFO_UPDATE_HAT != 0 {
                    out.push(u8::from(entry.show_hat));
                }
            }
        }
        ClientboundMultiplayer::PlayerInfoRemove(uuids) => {
            if uuids.len() > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, uuids.len() as i32);
            for uuid in uuids {
                out.extend_from_slice(uuid);
            }
        }
        ClientboundMultiplayer::AddEntity {
            entity_id,
            uuid,
            entity_type,
            position,
            velocity,
            pitch,
            yaw,
            head_yaw,
            data,
        } => {
            if *entity_id < 0 || *entity_type < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            check_f64_arr(position)?;
            check_f32_arr(&[*pitch, *yaw, *head_yaw])?;
            push_varint(&mut out, *entity_id);
            out.extend_from_slice(uuid);
            push_varint(&mut out, *entity_type);
            for coord in position {
                out.extend_from_slice(&coord.to_be_bytes());
            }
            encode_lp_vec3(&mut out, *velocity)?;
            out.push(pack_degrees(*pitch));
            out.push(pack_degrees(*yaw));
            out.push(pack_degrees(*head_yaw));
            push_varint(&mut out, *data);
        }
        ClientboundMultiplayer::RemoveEntities(ids) => {
            if ids.len() > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, ids.len() as i32);
            for &id in ids {
                push_varint(&mut out, id);
            }
        }
        ClientboundMultiplayer::EntityPositionSync {
            entity_id,
            position,
            yaw,
            pitch,
            on_ground,
        } => {
            check_f64_arr(position)?;
            check_f32_arr(&[*yaw, *pitch])?;
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, 0); // PositionPath::Type::LINEAR
            for coord in position {
                out.extend_from_slice(&coord.to_be_bytes());
            }
            out.extend_from_slice(&yaw.to_be_bytes());
            out.extend_from_slice(&pitch.to_be_bytes());
            out.push(u8::from(*on_ground));
        }
        ClientboundMultiplayer::MoveEntityPos {
            entity_id,
            delta,
            on_ground,
        } => {
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, i32::from(*on_ground));
            for d in delta {
                out.extend_from_slice(&d.to_be_bytes());
            }
        }
        ClientboundMultiplayer::MoveEntityPosRot {
            entity_id,
            delta,
            yaw,
            pitch,
            on_ground,
        } => {
            check_f32_arr(&[*yaw, *pitch])?;
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, i32::from(*on_ground));
            for d in delta {
                out.extend_from_slice(&d.to_be_bytes());
            }
            out.push(pack_degrees(*yaw));
            out.push(pack_degrees(*pitch));
        }
        ClientboundMultiplayer::MoveEntityRot {
            entity_id,
            yaw,
            pitch,
            on_ground,
        } => {
            check_f32_arr(&[*yaw, *pitch])?;
            push_varint(&mut out, *entity_id);
            out.push(u8::from(*on_ground));
            out.push(pack_degrees(*yaw));
            out.push(pack_degrees(*pitch));
        }
        ClientboundMultiplayer::RotateHead {
            entity_id,
            head_yaw,
        } => {
            check_f32_arr(&[*head_yaw])?;
            push_varint(&mut out, *entity_id);
            out.push(pack_degrees(*head_yaw));
        }
        ClientboundMultiplayer::Animate { entity_id, action } => {
            push_varint(&mut out, *entity_id);
            out.push(*action as u8);
        }
        ClientboundMultiplayer::SwingAnimation {
            entity_id,
            hand,
            animation,
            duration,
        } => {
            if *duration < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, *hand as i32);
            push_varint(&mut out, *animation as i32);
            push_varint(&mut out, *duration);
        }
        ClientboundMultiplayer::HurtAnimation { entity_id, yaw } => {
            check_f32_arr(&[*yaw])?;
            push_varint(&mut out, *entity_id);
            out.extend_from_slice(&yaw.to_be_bytes());
        }
        ClientboundMultiplayer::DamageEvent {
            entity_id,
            source_type_id,
            source_cause_id,
            source_direct_id,
            source_position,
        } => {
            if *source_type_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if let Some(pos) = source_position {
                check_f64_arr(pos)?;
            }
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, *source_type_id);
            push_varint(&mut out, source_cause_id.map_or(0, |id| id + 1));
            push_varint(&mut out, source_direct_id.map_or(0, |id| id + 1));
            out.push(u8::from(source_position.is_some()));
            if let Some(pos) = source_position {
                for coord in pos {
                    out.extend_from_slice(&coord.to_be_bytes());
                }
            }
        }
        ClientboundMultiplayer::SetHealth {
            health,
            food,
            saturation,
        } => {
            check_f32_arr(&[*health, *saturation])?;
            if *health < 0.0 || *saturation < 0.0 || *food < 0 {
                return Err(MultiplayerPacketError::InvalidScalar);
            }
            out.extend_from_slice(&health.to_be_bytes());
            push_varint(&mut out, *food);
            out.extend_from_slice(&saturation.to_be_bytes());
        }
        ClientboundMultiplayer::SetEntityMotion {
            entity_id,
            velocity,
        } => {
            push_varint(&mut out, *entity_id);
            encode_lp_vec3(&mut out, *velocity)?;
        }
        ClientboundMultiplayer::Respawn(info) => {
            encode_common_spawn_info(&mut out, info)?;
            out.push(info.data_to_keep);
        }
        ClientboundMultiplayer::BlockUpdate {
            packed_pos,
            state_id,
        } => {
            if *state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            out.extend_from_slice(&packed_pos.to_be_bytes());
            push_varint(&mut out, *state_id);
        }
        ClientboundMultiplayer::SetEquipment { entity_id, slots } => {
            if slots.is_empty() || slots.len() > 8 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *entity_id);
            for (idx, entry) in slots.iter().enumerate() {
                let more = idx + 1 != slots.len();
                let tag = (entry.slot as u8) | if more { 0x80 } else { 0 };
                out.push(tag);
                match entry.item_id {
                    None => push_varint(&mut out, 0),
                    Some(item_id) => {
                        if item_id < 0 || entry.count <= 0 {
                            return Err(MultiplayerPacketError::NegativeValue);
                        }
                        push_varint(&mut out, entry.count);
                        push_varint(&mut out, item_id);
                        push_varint(&mut out, 0); // positive components
                        push_varint(&mut out, 0); // negative components
                    }
                }
            }
        }
        ClientboundMultiplayer::LightUpdate {
            chunk_x,
            chunk_z,
            sky_y_mask,
            block_y_mask,
            empty_sky_y_mask,
            empty_block_y_mask,
            sky_updates,
            block_updates,
        } => {
            let geom = ChunkGeometry::new(-64, 384).map_err(map_semantic_error)?;
            let sky_arrays = convert_light_layers(sky_updates)?;
            let block_arrays = convert_light_layers(block_updates)?;
            let light_bytes = chunk_semantics::encode_light(
                LightInput {
                    masks: [
                        *sky_y_mask,
                        *block_y_mask,
                        *empty_sky_y_mask,
                        *empty_block_y_mask,
                    ],
                    sky: &sky_arrays,
                    block: &block_arrays,
                },
                geom,
                SemanticLimits {
                    maximum_bytes: MAXIMUM_LIGHT_UPDATE_PAYLOAD_BYTES,
                },
            )
            .map_err(map_semantic_error)?;
            push_varint(&mut out, *chunk_x);
            push_varint(&mut out, *chunk_z);
            out.extend_from_slice(&light_bytes);
        }
        ClientboundMultiplayer::SetTime {
            game_time,
            overworld_ticks,
            partial_tick,
            rate,
        } => {
            check_f32_arr(&[*partial_tick, *rate])?;
            out.extend_from_slice(&game_time.to_be_bytes());
            push_varint(&mut out, 1); // 1 clock update entry (`minecraft:overworld`)
            push_varint(&mut out, 0); // `WorldClock` id 0
            push_varlong(&mut out, *overworld_ticks);
            out.extend_from_slice(&partial_tick.to_be_bytes());
            out.extend_from_slice(&rate.to_be_bytes());
        }
        ClientboundMultiplayer::OpenScreen {
            container_id,
            menu_type,
            title,
        } => {
            if *container_id < 0 || *menu_type < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *container_id);
            push_varint(&mut out, *menu_type);
            encode_nbt_component(&mut out, title)?;
        }
        ClientboundMultiplayer::ContainerSetData {
            container_id,
            property,
            value,
        } => {
            if *container_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *container_id);
            out.extend_from_slice(&property.to_be_bytes());
            out.extend_from_slice(&value.to_be_bytes());
        }
        ClientboundMultiplayer::ContainerSetContent {
            container_id,
            state_id,
            items,
            carried,
        } => {
            if *container_id < 0 || *state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if items.len() > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *container_id);
            push_varint(&mut out, *state_id);
            push_varint(&mut out, items.len() as i32);
            for item in items {
                encode_optional_slot_stack(&mut out, *item)?;
            }
            encode_optional_slot_stack(&mut out, *carried)?;
        }
        ClientboundMultiplayer::ContainerSetSlot {
            container_id,
            state_id,
            slot,
            item,
        } => {
            if *state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *container_id);
            push_varint(&mut out, *state_id);
            out.extend_from_slice(&slot.to_be_bytes());
            encode_optional_slot_stack(&mut out, *item)?;
        }
        ClientboundMultiplayer::ContainerClose { container_id } => {
            if *container_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *container_id);
        }
        ClientboundMultiplayer::SystemChat { content, overlay } => {
            encode_nbt_component(&mut out, content)?;
            out.push(u8::from(*overlay));
        }
    }
    let maximum_out = if matches!(packet, ClientboundMultiplayer::LightUpdate { .. }) {
        MAXIMUM_LIGHT_UPDATE_PAYLOAD_BYTES
    } else {
        MAXIMUM_PAYLOAD_BYTES
    };
    if out.len() > maximum_out {
        return Err(MultiplayerPacketError::PayloadLimit);
    }
    Ok(out)
}

pub fn decode_clientbound(
    id: i32,
    payload: &[u8],
) -> Result<ClientboundMultiplayer, MultiplayerPacketError> {
    let maximum_in = if id == CLIENTBOUND_LIGHT_UPDATE_ID {
        MAXIMUM_LIGHT_UPDATE_PAYLOAD_BYTES
    } else {
        MAXIMUM_PAYLOAD_BYTES
    };
    if payload.len() > maximum_in {
        return Err(MultiplayerPacketError::PayloadLimit);
    }
    let mut r = Reader::new(payload);
    let packet = match id {
        CLIENTBOUND_PLAYER_INFO_UPDATE_ID => {
            let actions = r.take(1, 1)?[0];
            let count = nonneg(r.varint()?)?;
            if count > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let mut uuid = [0_u8; 16];
                uuid.copy_from_slice(r.take(16, 16)?);
                let mut name = String::new();
                let mut properties = Vec::new();
                let mut game_mode = 0_u8;
                let mut listed = false;
                let mut latency_ms = 0_i32;
                let mut display_name = None;
                let mut list_order = 0_i32;
                let mut show_hat = false;

                if actions & PLAYER_INFO_ADD_PLAYER != 0 {
                    name = read_string(&mut r, 64, 16)?;
                    let prop_count = nonneg(r.varint()?)?;
                    if prop_count > 16 {
                        return Err(MultiplayerPacketError::CollectionLimit);
                    }
                    for _ in 0..prop_count {
                        let pname = read_string(&mut r, 64, 64)?;
                        let pvalue = read_string(&mut r, 4096, 4096)?;
                        let has_sig = read_bool(&mut r)?;
                        let signature = if has_sig {
                            Some(read_string(&mut r, 1024, 1024)?)
                        } else {
                            None
                        };
                        properties.push(ProfileProperty {
                            name: pname,
                            value: pvalue,
                            signature,
                        });
                    }
                }
                if actions & PLAYER_INFO_INITIALIZE_CHAT != 0 && read_bool(&mut r)? {
                    return Err(MultiplayerPacketError::InvalidEnum(1));
                }
                if actions & PLAYER_INFO_UPDATE_GAME_MODE != 0 {
                    game_mode = u8::try_from(r.varint()?)
                        .ok()
                        .filter(|&m| m <= 3)
                        .ok_or(MultiplayerPacketError::InvalidEnum(-1))?;
                }
                if actions & PLAYER_INFO_UPDATE_LISTED != 0 {
                    listed = read_bool(&mut r)?;
                }
                if actions & PLAYER_INFO_UPDATE_LATENCY != 0 {
                    latency_ms = r.varint()?;
                }
                if actions & PLAYER_INFO_UPDATE_DISPLAY_NAME != 0 && read_bool(&mut r)? {
                    display_name = Some(decode_nbt_component(&mut r)?);
                }
                if actions & PLAYER_INFO_UPDATE_LIST_ORDER != 0 {
                    list_order = r.varint()?;
                }
                if actions & PLAYER_INFO_UPDATE_HAT != 0 {
                    show_hat = read_bool(&mut r)?;
                }
                entries.push(PlayerInfoEntry {
                    uuid,
                    name,
                    properties,
                    game_mode,
                    listed,
                    latency_ms,
                    display_name,
                    list_order,
                    show_hat,
                });
            }
            ClientboundMultiplayer::PlayerInfoUpdate { actions, entries }
        }
        CLIENTBOUND_PLAYER_INFO_REMOVE_ID => {
            let count = nonneg(r.varint()?)?;
            if count > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut uuids = Vec::with_capacity(count);
            for _ in 0..count {
                let mut uuid = [0_u8; 16];
                uuid.copy_from_slice(r.take(16, 16)?);
                uuids.push(uuid);
            }
            ClientboundMultiplayer::PlayerInfoRemove(uuids)
        }
        CLIENTBOUND_ADD_ENTITY_ID => {
            let entity_id = r.varint()?;
            let mut uuid = [0_u8; 16];
            uuid.copy_from_slice(r.take(16, 16)?);
            let entity_type = r.varint()?;
            let position = [
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
            ];
            let velocity = decode_lp_vec3(&mut r)?;
            let pitch = unpack_degrees(r.take(1, 1)?[0]);
            let yaw = unpack_degrees(r.take(1, 1)?[0]);
            let head_yaw = unpack_degrees(r.take(1, 1)?[0]);
            let data = r.varint()?;
            ClientboundMultiplayer::AddEntity {
                entity_id,
                uuid,
                entity_type,
                position,
                velocity,
                pitch,
                yaw,
                head_yaw,
                data,
            }
        }
        CLIENTBOUND_REMOVE_ENTITIES_ID => {
            let count = nonneg(r.varint()?)?;
            if count > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut ids = Vec::with_capacity(count);
            for _ in 0..count {
                ids.push(r.varint()?);
            }
            ClientboundMultiplayer::RemoveEntities(ids)
        }
        CLIENTBOUND_ENTITY_POSITION_SYNC_ID => {
            let entity_id = r.varint()?;
            let path_type = r.varint()?;
            if path_type != 0 {
                return Err(MultiplayerPacketError::InvalidEnum(path_type));
            }
            let position = [
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
            ];
            let yaw = read_f32_be(&mut r)?;
            let pitch = read_f32_be(&mut r)?;
            let on_ground = read_bool(&mut r)?;
            ClientboundMultiplayer::EntityPositionSync {
                entity_id,
                position,
                yaw,
                pitch,
                on_ground,
            }
        }
        CLIENTBOUND_MOVE_ENTITY_POS_ID => {
            let entity_id = r.varint()?;
            let props = r.varint()?;
            if (props >> 1) != 0 {
                return Err(MultiplayerPacketError::InvalidEnum(props));
            }
            let delta = [
                read_i16_be(&mut r)?,
                read_i16_be(&mut r)?,
                read_i16_be(&mut r)?,
            ];
            ClientboundMultiplayer::MoveEntityPos {
                entity_id,
                delta,
                on_ground: (props & 1) != 0,
            }
        }
        CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID => {
            let entity_id = r.varint()?;
            let props = r.varint()?;
            if (props >> 1) != 0 {
                return Err(MultiplayerPacketError::InvalidEnum(props));
            }
            let delta = [
                read_i16_be(&mut r)?,
                read_i16_be(&mut r)?,
                read_i16_be(&mut r)?,
            ];
            let yaw = unpack_degrees(r.take(1, 1)?[0]);
            let pitch = unpack_degrees(r.take(1, 1)?[0]);
            ClientboundMultiplayer::MoveEntityPosRot {
                entity_id,
                delta,
                yaw,
                pitch,
                on_ground: (props & 1) != 0,
            }
        }
        CLIENTBOUND_MOVE_ENTITY_ROT_ID => {
            let entity_id = r.varint()?;
            let on_ground = read_bool(&mut r)?;
            let yaw = unpack_degrees(r.take(1, 1)?[0]);
            let pitch = unpack_degrees(r.take(1, 1)?[0]);
            ClientboundMultiplayer::MoveEntityRot {
                entity_id,
                yaw,
                pitch,
                on_ground,
            }
        }
        CLIENTBOUND_ROTATE_HEAD_ID => {
            let entity_id = r.varint()?;
            let head_yaw = unpack_degrees(r.take(1, 1)?[0]);
            ClientboundMultiplayer::RotateHead {
                entity_id,
                head_yaw,
            }
        }
        CLIENTBOUND_ANIMATE_ID => {
            let entity_id = r.varint()?;
            let action = AnimateAction::from_u8(r.take(1, 1)?[0])?;
            ClientboundMultiplayer::Animate { entity_id, action }
        }
        CLIENTBOUND_SWING_ANIMATION_ID => {
            let entity_id = r.varint()?;
            let hand = Hand::from_i32(r.varint()?)?;
            let animation = SwingAnimationKind::from_i32(r.varint()?)?;
            let duration = r.varint()?;
            if duration < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::SwingAnimation {
                entity_id,
                hand,
                animation,
                duration,
            }
        }
        CLIENTBOUND_HURT_ANIMATION_ID => {
            let entity_id = r.varint()?;
            let yaw = read_f32_be(&mut r)?;
            ClientboundMultiplayer::HurtAnimation { entity_id, yaw }
        }
        CLIENTBOUND_DAMAGE_EVENT_ID => {
            let entity_id = r.varint()?;
            let source_type_id = r.varint()?;
            if source_type_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let cause = nonneg(r.varint()?)?;
            let direct = nonneg(r.varint()?)?;
            let source_position = if read_bool(&mut r)? {
                Some([
                    read_f64_be(&mut r)?,
                    read_f64_be(&mut r)?,
                    read_f64_be(&mut r)?,
                ])
            } else {
                None
            };
            ClientboundMultiplayer::DamageEvent {
                entity_id,
                source_type_id,
                source_cause_id: cause.checked_sub(1).and_then(|v| i32::try_from(v).ok()),
                source_direct_id: direct.checked_sub(1).and_then(|v| i32::try_from(v).ok()),
                source_position,
            }
        }
        CLIENTBOUND_SET_HEALTH_ID => {
            let health = read_f32_be(&mut r)?;
            let food = r.varint()?;
            let saturation = read_f32_be(&mut r)?;
            if health < 0.0 || saturation < 0.0 || food < 0 {
                return Err(MultiplayerPacketError::InvalidScalar);
            }
            ClientboundMultiplayer::SetHealth {
                health,
                food,
                saturation,
            }
        }
        CLIENTBOUND_SET_ENTITY_MOTION_ID => {
            let entity_id = r.varint()?;
            let velocity = decode_lp_vec3(&mut r)?;
            ClientboundMultiplayer::SetEntityMotion {
                entity_id,
                velocity,
            }
        }
        CLIENTBOUND_RESPAWN_ID => {
            let mut info = decode_common_spawn_info(&mut r)?;
            info.data_to_keep = r.take(1, 1)?[0];
            ClientboundMultiplayer::Respawn(info)
        }
        CLIENTBOUND_BLOCK_UPDATE_ID => {
            let packed_pos = read_i64_be(&mut r)?;
            let state_id = r.varint()?;
            if state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::BlockUpdate {
                packed_pos,
                state_id,
            }
        }
        CLIENTBOUND_SET_EQUIPMENT_ID => {
            let entity_id = r.varint()?;
            let mut slots = Vec::new();
            loop {
                if slots.len() >= 8 {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let raw = r.take(1, 1)?[0];
                let slot = EquipmentSlot::from_u8(raw & 0x7f)?;
                let count = r.varint()?;
                let item_id = if count == 0 {
                    None
                } else {
                    if count < 0 {
                        return Err(MultiplayerPacketError::NegativeValue);
                    }
                    let id = r.varint()?;
                    let pos = r.varint()?;
                    let neg = r.varint()?;
                    if id < 0 || pos != 0 || neg != 0 {
                        return Err(MultiplayerPacketError::InvalidEnum(pos));
                    }
                    Some(id)
                };
                slots.push(EquipmentEntry {
                    slot,
                    item_id,
                    count,
                });
                if (raw & 0x80) == 0 {
                    break;
                }
            }
            ClientboundMultiplayer::SetEquipment { entity_id, slots }
        }
        CLIENTBOUND_SET_TIME_ID => {
            let game_time = read_i64_be(&mut r)?;
            let count = nonneg(r.varint()?)?;
            if count != 1 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let clock_id = r.varint()?;
            if clock_id != 0 {
                return Err(MultiplayerPacketError::InvalidEnum(clock_id));
            }
            let overworld_ticks = read_varlong(&mut r)?;
            let partial_tick = read_f32_be(&mut r)?;
            let rate = read_f32_be(&mut r)?;
            ClientboundMultiplayer::SetTime {
                game_time,
                overworld_ticks,
                partial_tick,
                rate,
            }
        }
        CLIENTBOUND_LIGHT_UPDATE_ID => {
            let chunk_x = r.varint()?;
            let chunk_z = r.varint()?;
            let geom = ChunkGeometry::new(-64, 384).map_err(map_semantic_error)?;
            let remaining = r.remaining();
            let light = chunk_semantics::decode_light(
                remaining,
                geom,
                SemanticLimits {
                    maximum_bytes: MAXIMUM_LIGHT_UPDATE_PAYLOAD_BYTES,
                },
            )
            .map_err(map_semantic_error)?;
            let len = remaining.len();
            r.take(len, len)?;
            let [
                sky_y_mask,
                block_y_mask,
                empty_sky_y_mask,
                empty_block_y_mask,
            ] = light.masks();
            let sky_updates = light.sky_arrays().map(|a| a.to_vec()).collect();
            let block_updates = light.block_arrays().map(|a| a.to_vec()).collect();
            ClientboundMultiplayer::LightUpdate {
                chunk_x,
                chunk_z,
                sky_y_mask,
                block_y_mask,
                empty_sky_y_mask,
                empty_block_y_mask,
                sky_updates,
                block_updates,
            }
        }
        CLIENTBOUND_OPEN_SCREEN_ID => {
            let container_id = r.varint()?;
            let menu_type = r.varint()?;
            if container_id < 0 || menu_type < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let title = decode_nbt_component(&mut r)?;
            ClientboundMultiplayer::OpenScreen {
                container_id,
                menu_type,
                title,
            }
        }
        CLIENTBOUND_CONTAINER_SET_DATA_ID => {
            let container_id = r.varint()?;
            if container_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let property = read_i16_be(&mut r)?;
            let value = read_i16_be(&mut r)?;
            ClientboundMultiplayer::ContainerSetData {
                container_id,
                property,
                value,
            }
        }
        CLIENTBOUND_CONTAINER_SET_CONTENT_ID => {
            let container_id = r.varint()?;
            let state_id = r.varint()?;
            if container_id < 0 || state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let len = nonneg(r.varint()?)?;
            if len > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut items = Vec::with_capacity(len);
            for _ in 0..len {
                items.push(decode_optional_slot_stack(&mut r)?);
            }
            let carried = decode_optional_slot_stack(&mut r)?;
            ClientboundMultiplayer::ContainerSetContent {
                container_id,
                state_id,
                items,
                carried,
            }
        }
        CLIENTBOUND_CONTAINER_SET_SLOT_ID => {
            let container_id = r.varint()?;
            let state_id = r.varint()?;
            if state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let slot = read_i16_be(&mut r)?;
            let item = decode_optional_slot_stack(&mut r)?;
            ClientboundMultiplayer::ContainerSetSlot {
                container_id,
                state_id,
                slot,
                item,
            }
        }
        CLIENTBOUND_CONTAINER_CLOSE_ID => {
            let container_id = r.varint()?;
            if container_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::ContainerClose { container_id }
        }
        CLIENTBOUND_SYSTEM_CHAT_ID => {
            let content = decode_nbt_component(&mut r)?;
            let overlay = read_bool(&mut r)?;
            ClientboundMultiplayer::SystemChat { content, overlay }
        }
        other => return Err(MultiplayerPacketError::UnknownPacketId(other)),
    };
    if !r.remaining().is_empty() {
        return Err(MultiplayerPacketError::TrailingPayload);
    }
    Ok(packet)
}

pub fn encode_serverbound(
    packet: &ServerboundMultiplayer,
) -> Result<Vec<u8>, MultiplayerPacketError> {
    let mut out = Vec::new();
    match packet {
        ServerboundMultiplayer::Chat {
            message,
            timestamp_ms,
            salt,
            signature,
            last_seen_offset,
            last_seen_acknowledged,
            last_seen_checksum,
        } => {
            if message.len() > 256 {
                return Err(MultiplayerPacketError::TextLimit);
            }
            push_string(&mut out, message, 256)?;
            out.extend_from_slice(&timestamp_ms.to_be_bytes());
            out.extend_from_slice(&salt.to_be_bytes());
            out.push(u8::from(signature.is_some()));
            if let Some(sig) = signature {
                out.extend_from_slice(sig.as_slice());
            }
            push_varint(&mut out, *last_seen_offset);
            out.extend_from_slice(last_seen_acknowledged);
            out.push(*last_seen_checksum);
        }
        ServerboundMultiplayer::ChatCommand { command } => {
            push_string(&mut out, command, MAXIMUM_COMMAND_BYTES)?;
        }
        ServerboundMultiplayer::Attack { entity_id } => {
            push_varint(&mut out, *entity_id);
        }
        ServerboundMultiplayer::Interact {
            entity_id,
            hand,
            location,
            using_secondary_action,
        } => {
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, *hand as i32);
            encode_lp_vec3(&mut out, *location)?;
            out.push(u8::from(*using_secondary_action));
        }
        ServerboundMultiplayer::Swing => {}
        ServerboundMultiplayer::ClientCommand(action) => {
            push_varint(&mut out, *action as i32);
        }
        ServerboundMultiplayer::UseItem {
            hand,
            sequence,
            y_rot,
            x_rot,
        } => {
            if *sequence < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            check_f32_arr(&[*y_rot, *x_rot])?;
            push_varint(&mut out, *hand as i32);
            push_varint(&mut out, *sequence);
            out.extend_from_slice(&y_rot.to_be_bytes());
            out.extend_from_slice(&x_rot.to_be_bytes());
        }
        ServerboundMultiplayer::ContainerClose { container_id } => {
            if *container_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *container_id);
        }
        ServerboundMultiplayer::ContainerClick {
            container_id,
            state_id,
            slot_num,
            button_num,
            mode,
            changed_slots,
            carried,
        } => {
            if *container_id < 0 || *state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if changed_slots.len() > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *container_id);
            push_varint(&mut out, *state_id);
            out.extend_from_slice(&slot_num.to_be_bytes());
            out.push(*button_num as u8);
            push_varint(&mut out, *mode as i32);
            push_varint(&mut out, changed_slots.len() as i32);
            for (slot, claim) in changed_slots {
                out.extend_from_slice(&slot.to_be_bytes());
                encode_hashed_item_claim(&mut out, claim.as_ref())?;
            }
            encode_hashed_item_claim(&mut out, carried.as_ref())?;
        }
    }
    Ok(out)
}

pub fn decode_serverbound(
    id: i32,
    payload: &[u8],
) -> Result<ServerboundMultiplayer, MultiplayerPacketError> {
    if payload.len() > MAXIMUM_PAYLOAD_BYTES {
        return Err(MultiplayerPacketError::PayloadLimit);
    }
    let mut r = Reader::new(payload);
    let packet = match id {
        SERVERBOUND_CHAT_ID => {
            let message = read_string(&mut r, 256 * 4, 256)?;
            let timestamp_ms = read_i64_be(&mut r)?;
            let salt = read_i64_be(&mut r)?;
            let has_sig = read_bool(&mut r)?;
            let signature = if has_sig {
                let mut sig = Box::new([0_u8; 256]);
                sig.copy_from_slice(r.take(256, 256)?);
                Some(sig)
            } else {
                None
            };
            let last_seen_offset = r.varint()?;
            if last_seen_offset < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let ack = r.take(3, 3)?;
            let last_seen_acknowledged = [ack[0], ack[1], ack[2]];
            let last_seen_checksum = r.take(1, 1)?[0];
            ServerboundMultiplayer::Chat {
                message,
                timestamp_ms,
                salt,
                signature,
                last_seen_offset,
                last_seen_acknowledged,
                last_seen_checksum,
            }
        }
        SERVERBOUND_CHAT_COMMAND_ID => {
            let command = read_string(&mut r, MAXIMUM_COMMAND_BYTES * 3, MAXIMUM_COMMAND_BYTES)?;
            ServerboundMultiplayer::ChatCommand { command }
        }
        SERVERBOUND_ATTACK_ID => ServerboundMultiplayer::Attack {
            entity_id: r.varint()?,
        },
        SERVERBOUND_INTERACT_ID => ServerboundMultiplayer::Interact {
            entity_id: r.varint()?,
            hand: Hand::from_i32(r.varint()?)?,
            location: decode_lp_vec3(&mut r)?,
            using_secondary_action: read_bool(&mut r)?,
        },
        SERVERBOUND_SWING_ID => ServerboundMultiplayer::Swing,
        SERVERBOUND_CLIENT_COMMAND_ID => {
            ServerboundMultiplayer::ClientCommand(ClientCommandAction::from_i32(r.varint()?)?)
        }
        SERVERBOUND_USE_ITEM_ID => {
            let hand = Hand::from_i32(r.varint()?)?;
            let sequence = r.varint()?;
            if sequence < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let y_rot = read_f32_be(&mut r)?;
            let x_rot = read_f32_be(&mut r)?;
            check_f32_arr(&[y_rot, x_rot])?;
            ServerboundMultiplayer::UseItem {
                hand,
                sequence,
                y_rot,
                x_rot,
            }
        }
        SERVERBOUND_CONTAINER_CLOSE_ID => {
            let container_id = r.varint()?;
            if container_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ServerboundMultiplayer::ContainerClose { container_id }
        }
        SERVERBOUND_CONTAINER_CLICK_ID => {
            let container_id = r.varint()?;
            let state_id = r.varint()?;
            if container_id < 0 || state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let slot_num = read_i16_be(&mut r)?;
            let button_num = r.take(1, 1)?[0] as i8;
            let mode = ContainerClickMode::from_i32(r.varint()?)?;
            let changed_len = nonneg(r.varint()?)?;
            if changed_len > MAXIMUM_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut changed_slots = Vec::with_capacity(changed_len);
            for _ in 0..changed_len {
                let slot = read_i16_be(&mut r)?;
                let claim = decode_hashed_item_claim(&mut r)?;
                changed_slots.push((slot, claim));
            }
            let carried = decode_hashed_item_claim(&mut r)?;
            ServerboundMultiplayer::ContainerClick {
                container_id,
                state_id,
                slot_num,
                button_num,
                mode,
                changed_slots,
                carried,
            }
        }
        other => return Err(MultiplayerPacketError::UnknownPacketId(other)),
    };
    if !r.remaining().is_empty() {
        return Err(MultiplayerPacketError::TrailingPayload);
    }
    Ok(packet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clientbound_multiplayer_roundtrips() -> Result<(), MultiplayerPacketError> {
        let respawn = ClientboundMultiplayer::Respawn(RespawnInfo::overworld_from_spawn(
            CommonSpawnInfo {
                dimension_type: 0,
                dimension_key: "minecraft:overworld",
                seed: 0,
                current_mode: 0,
                previous_mode: None,
                debug: false,
                flat: false,
                last_death: None,
                portal_cooldown: 0,
                sea_level: 63,
            },
            0,
        ));
        let packets = [
            ClientboundMultiplayer::PlayerInfoUpdate {
                actions: PLAYER_INFO_ADD_PLAYER
                    | PLAYER_INFO_UPDATE_GAME_MODE
                    | PLAYER_INFO_UPDATE_LISTED
                    | PLAYER_INFO_UPDATE_LATENCY
                    | PLAYER_INFO_UPDATE_DISPLAY_NAME
                    | PLAYER_INFO_UPDATE_HAT,
                entries: vec![PlayerInfoEntry {
                    uuid: [7; 16],
                    name: "Alice".into(),
                    properties: vec![ProfileProperty {
                        name: "textures".into(),
                        value: "abc".into(),
                        signature: Some("sig".into()),
                    }],
                    game_mode: 0,
                    listed: true,
                    latency_ms: 24,
                    display_name: Some(NbtTextComponent::Plain("Alice".into())),
                    list_order: 0,
                    show_hat: true,
                }],
            },
            ClientboundMultiplayer::PlayerInfoRemove(vec![[7; 16], [8; 16]]),
            ClientboundMultiplayer::AddEntity {
                entity_id: 2,
                uuid: [7; 16],
                entity_type: PLAYER_ENTITY_TYPE_ID,
                position: [8.5, 64.0, 8.5],
                velocity: [0.0, 0.0, 0.0],
                pitch: 0.0,
                yaw: 90.0,
                head_yaw: 90.0,
                data: 0,
            },
            ClientboundMultiplayer::RemoveEntities(vec![2, 3]),
            ClientboundMultiplayer::EntityPositionSync {
                entity_id: 2,
                position: [10.25, 65.5, -4.75],
                yaw: 45.0,
                pitch: -15.0,
                on_ground: true,
            },
            ClientboundMultiplayer::MoveEntityPos {
                entity_id: 2,
                delta: [128, -64, 256],
                on_ground: true,
            },
            ClientboundMultiplayer::MoveEntityPosRot {
                entity_id: 2,
                delta: [512, 0, -256],
                yaw: 45.0,
                pitch: 0.0,
                on_ground: false,
            },
            ClientboundMultiplayer::MoveEntityRot {
                entity_id: 2,
                yaw: -90.0,
                pitch: 12.5,
                on_ground: true,
            },
            ClientboundMultiplayer::RotateHead {
                entity_id: 2,
                head_yaw: 180.0,
            },
            ClientboundMultiplayer::Animate {
                entity_id: 2,
                action: AnimateAction::CriticalHit,
            },
            ClientboundMultiplayer::SwingAnimation {
                entity_id: 2,
                hand: Hand::Main,
                animation: SwingAnimationKind::Whack,
                duration: 6,
            },
            ClientboundMultiplayer::HurtAnimation {
                entity_id: 2,
                yaw: 90.0,
            },
            ClientboundMultiplayer::DamageEvent {
                entity_id: 2,
                source_type_id: 15,
                source_cause_id: Some(1),
                source_direct_id: Some(1),
                source_position: Some([8.5, 64.0, 8.5]),
            },
            ClientboundMultiplayer::SetHealth {
                health: 18.0,
                food: 20,
                saturation: 5.0,
            },
            ClientboundMultiplayer::SetEntityMotion {
                entity_id: 2,
                velocity: [0.35, 0.4, -0.25],
            },
            respawn,
            ClientboundMultiplayer::BlockUpdate {
                packed_pos: packed_position::pack(8, 63, 8)?,
                state_id: 1,
            },
            ClientboundMultiplayer::SetEquipment {
                entity_id: 2,
                slots: vec![
                    EquipmentEntry {
                        slot: EquipmentSlot::MainHand,
                        item_id: Some(1037),
                        count: 1,
                    },
                    EquipmentEntry {
                        slot: EquipmentSlot::OffHand,
                        item_id: None,
                        count: 0,
                    },
                ],
            },
            ClientboundMultiplayer::SetTime {
                game_time: 1200,
                overworld_ticks: 6000,
                partial_tick: 0.0,
                rate: 1.0,
            },
            ClientboundMultiplayer::SystemChat {
                content: NbtTextComponent::Compound {
                    text: "<Alice> hello world".into(),
                    color: Some("yellow".into()),
                    bold: Some(true),
                },
                overlay: false,
            },
        ];

        for pkt in &packets {
            let bytes = encode_clientbound(pkt)?;
            let decoded = decode_clientbound(pkt.id(), &bytes)?;
            match (pkt, &decoded) {
                (
                    ClientboundMultiplayer::AddEntity { velocity: v1, .. },
                    ClientboundMultiplayer::AddEntity { velocity: v2, .. },
                ) => assert_eq!(v1, v2),
                (
                    ClientboundMultiplayer::MoveEntityPosRot {
                        entity_id: e1,
                        delta: d1,
                        on_ground: g1,
                        ..
                    },
                    ClientboundMultiplayer::MoveEntityPosRot {
                        entity_id: e2,
                        delta: d2,
                        on_ground: g2,
                        ..
                    },
                ) => {
                    assert_eq!((e1, d1, g1), (e2, d2, g2));
                }
                (
                    ClientboundMultiplayer::MoveEntityRot {
                        entity_id: e1,
                        on_ground: g1,
                        ..
                    },
                    ClientboundMultiplayer::MoveEntityRot {
                        entity_id: e2,
                        on_ground: g2,
                        ..
                    },
                ) => {
                    assert_eq!((e1, g1), (e2, g2));
                }
                (
                    ClientboundMultiplayer::RotateHead {
                        entity_id: e1,
                        head_yaw: y1,
                    },
                    ClientboundMultiplayer::RotateHead {
                        entity_id: e2,
                        head_yaw: y2,
                    },
                ) => {
                    assert_eq!(e1, e2);
                    assert_eq!(pack_degrees(*y1), pack_degrees(*y2));
                }
                (
                    ClientboundMultiplayer::SetEntityMotion {
                        entity_id: e1,
                        velocity: v1,
                    },
                    ClientboundMultiplayer::SetEntityMotion {
                        entity_id: e2,
                        velocity: v2,
                    },
                ) => {
                    assert_eq!(e1, e2);
                    for (a, b) in v1.iter().zip(v2.iter()) {
                        assert!((a - b).abs() < 1e-4, "{a} vs {b}");
                    }
                }
                _ => assert_eq!(pkt, &decoded),
            }
        }
        Ok(())
    }

    #[test]
    fn serverbound_multiplayer_roundtrips() -> Result<(), MultiplayerPacketError> {
        let packets = [
            ServerboundMultiplayer::Chat {
                message: "hi everyone".into(),
                timestamp_ms: 1_700_000_000_000,
                salt: 42,
                signature: None,
                last_seen_offset: 0,
                last_seen_acknowledged: [0, 0, 0],
                last_seen_checksum: 0,
            },
            ServerboundMultiplayer::ChatCommand {
                command: "list".into(),
            },
            ServerboundMultiplayer::Attack { entity_id: 2 },
            ServerboundMultiplayer::Interact {
                entity_id: 2,
                hand: Hand::Main,
                location: [0.25, 1.0, -0.5],
                using_secondary_action: false,
            },
            ServerboundMultiplayer::Swing,
            ServerboundMultiplayer::ClientCommand(ClientCommandAction::PerformRespawn),
        ];
        for pkt in &packets {
            let bytes = encode_serverbound(pkt)?;
            let decoded = decode_serverbound(pkt.id(), &bytes)?;
            match (pkt, &decoded) {
                (
                    ServerboundMultiplayer::Interact {
                        entity_id: e1,
                        hand: h1,
                        location: l1,
                        using_secondary_action: s1,
                    },
                    ServerboundMultiplayer::Interact {
                        entity_id: e2,
                        hand: h2,
                        location: l2,
                        using_secondary_action: s2,
                    },
                ) => {
                    assert_eq!((e1, h1, s1), (e2, h2, s2));
                    for (a, b) in l1.iter().zip(l2.iter()) {
                        assert!((a - b).abs() < 1e-4);
                    }
                }
                _ => assert_eq!(pkt, &decoded),
            }
        }
        Ok(())
    }

    #[test]
    fn light_update_roundtrip_and_validation() -> Result<(), MultiplayerPacketError> {
        let pkt = ClientboundMultiplayer::LightUpdate {
            chunk_x: -3,
            chunk_z: 14,
            sky_y_mask: 0b0101,
            block_y_mask: 0b0010,
            empty_sky_y_mask: 0b0010,
            empty_block_y_mask: 0b0101,
            sky_updates: vec![vec![0xFF; LIGHT_ARRAY_BYTES], vec![0xAA; LIGHT_ARRAY_BYTES]],
            block_updates: vec![vec![0x34; LIGHT_ARRAY_BYTES]],
        };
        let bytes = encode_clientbound(&pkt)?;
        let decoded = decode_clientbound(CLIENTBOUND_LIGHT_UPDATE_ID, &bytes)?;
        assert_eq!(pkt, decoded);

        // Wrong array length fails closed.
        let bad_len = ClientboundMultiplayer::LightUpdate {
            chunk_x: 0,
            chunk_z: 0,
            sky_y_mask: 1,
            block_y_mask: 0,
            empty_sky_y_mask: 0,
            empty_block_y_mask: 0,
            sky_updates: vec![vec![0xFF; 10]],
            block_updates: Vec::new(),
        };
        assert_eq!(
            encode_clientbound(&bad_len),
            Err(MultiplayerPacketError::PayloadLimit)
        );

        // Overlapping mask + empty mask fails closed.
        let overlap = ClientboundMultiplayer::LightUpdate {
            chunk_x: 0,
            chunk_z: 0,
            sky_y_mask: 1,
            block_y_mask: 0,
            empty_sky_y_mask: 1,
            empty_block_y_mask: 0,
            sky_updates: vec![vec![0xFF; LIGHT_ARRAY_BYTES]],
            block_updates: Vec::new(),
        };
        assert!(encode_clientbound(&overlap).is_err());
        Ok(())
    }

    #[test]
    fn container_and_use_item_roundtrips() -> Result<(), MultiplayerPacketError> {
        let cb_packets = [
            ClientboundMultiplayer::OpenScreen {
                container_id: 3,
                menu_type: MENU_TYPE_GENERIC_9X3,
                title: NbtTextComponent::Plain("Chest".into()),
            },
            ClientboundMultiplayer::OpenScreen {
                container_id: 4,
                menu_type: MENU_TYPE_FURNACE,
                title: NbtTextComponent::Compound {
                    text: "Furnace".into(),
                    color: Some("gold".into()),
                    bold: Some(true),
                },
            },
            ClientboundMultiplayer::ContainerSetData {
                container_id: 4,
                property: 0,
                value: 1600,
            },
            ClientboundMultiplayer::ContainerSetContent {
                container_id: 3,
                state_id: 7,
                items: vec![
                    Some(SlotItemStack {
                        item_id: 1037,
                        count: 1,
                        damage: Some(12),
                    }),
                    None,
                    Some(SlotItemStack {
                        item_id: 55,
                        count: 16,
                        damage: None,
                    }),
                ],
                carried: Some(SlotItemStack {
                    item_id: 63,
                    count: 4,
                    damage: None,
                }),
            },
            ClientboundMultiplayer::ContainerSetSlot {
                container_id: 3,
                state_id: 8,
                slot: 1,
                item: Some(SlotItemStack {
                    item_id: 1007,
                    count: 3,
                    damage: None,
                }),
            },
            ClientboundMultiplayer::ContainerClose { container_id: 3 },
        ];
        for pkt in &cb_packets {
            let bytes = encode_clientbound(pkt)?;
            let decoded = decode_clientbound(pkt.id(), &bytes)?;
            assert_eq!(pkt, &decoded);
        }

        let sb_packets = [
            ServerboundMultiplayer::UseItem {
                hand: Hand::Main,
                sequence: 9,
                y_rot: -45.5,
                x_rot: 12.25,
            },
            ServerboundMultiplayer::ContainerClose { container_id: 3 },
            ServerboundMultiplayer::ContainerClick {
                container_id: 3,
                state_id: 7,
                slot_num: 14,
                button_num: 0,
                mode: ContainerClickMode::QuickMove,
                changed_slots: vec![
                    (14, None),
                    (
                        36,
                        Some(HashedItemClaim {
                            item_id: 1037,
                            count: 1,
                            added_components: vec![(3, 0x1234_5678)],
                            removed_components: Vec::new(),
                        }),
                    ),
                ],
                carried: None,
            },
        ];
        for pkt in &sb_packets {
            let bytes = encode_serverbound(pkt)?;
            let decoded = decode_serverbound(pkt.id(), &bytes)?;
            assert_eq!(pkt, &decoded);
        }
        Ok(())
    }

    #[test]
    fn mob_entity_type_add_entity_roundtrips() -> Result<(), MultiplayerPacketError> {
        let mob_types = [
            (COW_ENTITY_TYPE_ID, 30_i32, 100_001_i32),
            (PIG_ENTITY_TYPE_ID, 101_i32, 100_002_i32),
            (SHEEP_ENTITY_TYPE_ID, 114_i32, 100_003_i32),
            (ZOMBIE_ENTITY_TYPE_ID, 154_i32, 100_004_i32),
        ];
        assert_eq!(PLAYER_ENTITY_TYPE_ID, 159);
        for (idx, (entity_type, expected_id, entity_id)) in mob_types.into_iter().enumerate() {
            assert_eq!(entity_type, expected_id);
            let pkt = ClientboundMultiplayer::AddEntity {
                entity_id,
                uuid: [0xA0_u8.wrapping_add(idx as u8); 16],
                entity_type,
                position: [12.5 + idx as f64, 65.0, -4.25],
                velocity: [0.05, -0.08, 0.0],
                pitch: 0.0,
                yaw: 45.0 * idx as f32,
                head_yaw: 45.0 * idx as f32,
                data: 0,
            };
            let bytes = encode_clientbound(&pkt)?;
            let decoded = decode_clientbound(pkt.id(), &bytes)?;
            match (pkt, decoded) {
                (
                    ClientboundMultiplayer::AddEntity {
                        entity_id: id1,
                        uuid: u1,
                        entity_type: t1,
                        position: p1,
                        ..
                    },
                    ClientboundMultiplayer::AddEntity {
                        entity_id: id2,
                        uuid: u2,
                        entity_type: t2,
                        position: p2,
                        ..
                    },
                ) => {
                    assert_eq!((id1, u1, t1, p1), (id2, u2, t2, p2));
                }
                other => {
                    assert_eq!(other.0.id(), other.1.id());
                    return Err(MultiplayerPacketError::PayloadLimit);
                }
            }
        }
        let mob_sync_packets = [
            ClientboundMultiplayer::EntityPositionSync {
                entity_id: 100_004,
                position: [15.5, 65.0, -4.25],
                yaw: 90.0,
                pitch: -5.0,
                on_ground: true,
            },
            ClientboundMultiplayer::RotateHead {
                entity_id: 100_004,
                head_yaw: 90.0,
            },
            ClientboundMultiplayer::HurtAnimation {
                entity_id: 100_004,
                yaw: 180.0,
            },
            ClientboundMultiplayer::DamageEvent {
                entity_id: 100_004,
                source_type_id: 15,
                source_cause_id: Some(1),
                source_direct_id: Some(1),
                source_position: Some([14.0, 65.0, -4.25]),
            },
            ClientboundMultiplayer::DamageEvent {
                entity_id: 100_004,
                source_type_id: 4,
                source_cause_id: None,
                source_direct_id: None,
                source_position: None,
            },
            ClientboundMultiplayer::RemoveEntities(vec![100_001, 100_004]),
        ];
        for pkt in &mob_sync_packets {
            let bytes = encode_clientbound(pkt)?;
            let decoded = decode_clientbound(pkt.id(), &bytes)?;
            match (pkt, decoded) {
                (
                    ClientboundMultiplayer::RotateHead {
                        entity_id: e1,
                        head_yaw: h1,
                    },
                    ClientboundMultiplayer::RotateHead {
                        entity_id: e2,
                        head_yaw: h2,
                    },
                ) => {
                    assert_eq!(e1, &e2);
                    assert!((h1 - h2).abs() < 2.0);
                }
                (left, right) => assert_eq!(left, &right),
            }
        }
        let atk = ServerboundMultiplayer::Attack { entity_id: 100_004 };
        let atk_bytes = encode_serverbound(&atk)?;
        assert_eq!(decode_serverbound(SERVERBOUND_ATTACK_ID, &atk_bytes)?, atk);
        Ok(())
    }
}
