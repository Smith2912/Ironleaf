//! Bounded Minecraft 26.3 (protocol 777) multiplayer Play packet codecs.
//! Wire layouts and packet IDs match `Smith2912/minecraft-server-reference` at
//! commit `70d6596173e53d4191e0b815ccc6f1af45bda098` (`GameProtocols.java`).
#![forbid(unsafe_code)]

use crate::chunk_semantics::{
    self, ChunkGeometry, LIGHT_ARRAY_BYTES, LightInput, SemanticError, SemanticLimits,
};
use crate::gameplay_inventory::{
    DATA_COMPONENT_DAMAGE, InventoryCodecError, ItemDataComponent, VANILLA_MAXIMUM_STACK_COUNT,
    VanillaItemStack, append_vanilla_exact_predicate_to, append_vanilla_optional_stack_to,
    append_vanilla_template_to, read_vanilla_exact_predicate_from,
    read_vanilla_optional_stack_from, read_vanilla_template_from,
};
use crate::join::CommonSpawnInfo;
use crate::packed_position;
use ironleaf_nbt::parse_prefix;
use ironleaf_nbt::text::{Mutf8Error, Mutf8Limits, ValidationMode, read_prefixed_mutf8};
use ironleaf_nbt::text_write;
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

/// Exact 26.3 clientbound Play packet IDs (`GameProtocols.CLIENTBOUND_TEMPLATE`, 144 entries `0x00..=0x8f`).
pub const CLIENTBOUND_BUNDLE_ID: i32 = 0x00;
pub const CLIENTBOUND_ADD_ENTITY_ID: i32 = 0x01;
pub const CLIENTBOUND_ANIMATE_ID: i32 = 0x02;
pub const CLIENTBOUND_AWARD_STATS_ID: i32 = 0x03;
pub const CLIENTBOUND_BLOCK_CHANGED_ACK_ID: i32 = 0x04;
pub const CLIENTBOUND_BLOCK_DESTRUCTION_ID: i32 = 0x05;
pub const CLIENTBOUND_BLOCK_ENTITY_DATA_ID: i32 = 0x06;
pub const CLIENTBOUND_BLOCK_EVENT_ID: i32 = 0x07;
pub const CLIENTBOUND_BLOCK_UPDATE_ID: i32 = 0x08;
pub const CLIENTBOUND_BOSS_EVENT_ID: i32 = 0x09;
pub const CLIENTBOUND_CHANGE_DIFFICULTY_ID: i32 = 0x0a;
pub const CLIENTBOUND_CHUNK_BATCH_FINISHED_ID: i32 = 0x0b;
pub const CLIENTBOUND_CHUNK_BATCH_START_ID: i32 = 0x0c;
pub const CLIENTBOUND_CHUNKS_BIOMES_ID: i32 = 0x0d;
pub const CLIENTBOUND_CLEAR_TITLES_ID: i32 = 0x0e;
pub const CLIENTBOUND_COMMAND_SUGGESTIONS_ID: i32 = 0x0f;
pub const CLIENTBOUND_COMMANDS_ID: i32 = 0x10;
pub const CLIENTBOUND_CONTAINER_CLOSE_ID: i32 = 0x11;
pub const CLIENTBOUND_CONTAINER_SET_CONTENT_ID: i32 = 0x12;
pub const CLIENTBOUND_CONTAINER_SET_DATA_ID: i32 = 0x13;
pub const CLIENTBOUND_CONTAINER_SET_SLOT_ID: i32 = 0x14;
pub const CLIENTBOUND_COOKIE_REQUEST_ID: i32 = 0x15;
pub const CLIENTBOUND_COOLDOWN_ID: i32 = 0x16;
pub const CLIENTBOUND_CUSTOM_CHAT_COMPLETIONS_ID: i32 = 0x17;
pub const CLIENTBOUND_CUSTOM_PAYLOAD_ID: i32 = 0x18;
pub const CLIENTBOUND_DAMAGE_EVENT_ID: i32 = 0x19;
pub const CLIENTBOUND_DEBUG_BLOCK_VALUE_ID: i32 = 0x1a;
pub const CLIENTBOUND_DEBUG_CHUNK_VALUE_ID: i32 = 0x1b;
pub const CLIENTBOUND_DEBUG_ENTITY_VALUE_ID: i32 = 0x1c;
pub const CLIENTBOUND_DEBUG_EVENT_ID: i32 = 0x1d;
pub const CLIENTBOUND_DEBUG_SAMPLE_ID: i32 = 0x1e;
pub const CLIENTBOUND_DELETE_CHAT_ID: i32 = 0x1f;
pub const CLIENTBOUND_DISCONNECT_ID: i32 = 0x20;
pub const CLIENTBOUND_DISGUISED_CHAT_ID: i32 = 0x21;
pub const CLIENTBOUND_ENTITY_EVENT_ID: i32 = 0x22;
pub const CLIENTBOUND_ENTITY_POSITION_SYNC_ID: i32 = 0x23;
pub const CLIENTBOUND_EXPLODE_ID: i32 = 0x24;
pub const CLIENTBOUND_ADD_TRANSIENT_BLOCK_ID: i32 = 0x25;
pub const CLIENTBOUND_FORGET_LEVEL_CHUNK_ID: i32 = 0x26;
pub const CLIENTBOUND_GAME_EVENT_ID: i32 = 0x27;
pub const CLIENTBOUND_GAME_RULE_VALUES_ID: i32 = 0x28;
pub const CLIENTBOUND_GAME_TEST_HIGHLIGHT_POS_ID: i32 = 0x29;
pub const CLIENTBOUND_MOUNT_SCREEN_OPEN_ID: i32 = 0x2a;
pub const CLIENTBOUND_HURT_ANIMATION_ID: i32 = 0x2b;
pub const CLIENTBOUND_INITIALIZE_BORDER_ID: i32 = 0x2c;
pub const CLIENTBOUND_KEEP_ALIVE_ID: i32 = 0x2d;
pub const CLIENTBOUND_LEVEL_CHUNK_WITH_LIGHT_ID: i32 = 0x2e;
pub const CLIENTBOUND_LEVEL_EVENT_ID: i32 = 0x2f;
pub const CLIENTBOUND_LEVEL_PARTICLES_ID: i32 = 0x30;
pub const CLIENTBOUND_LIGHT_UPDATE_ID: i32 = 0x31;
pub const CLIENTBOUND_LOGIN_ID: i32 = 0x32;
pub const CLIENTBOUND_LOW_DISK_SPACE_WARNING_ID: i32 = 0x33;
pub const CLIENTBOUND_MAP_ITEM_DATA_ID: i32 = 0x34;
pub const CLIENTBOUND_MERCHANT_OFFERS_ID: i32 = 0x35;
pub const CLIENTBOUND_MOVE_ENTITY_POS_ID: i32 = 0x36;
pub const CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID: i32 = 0x37;
pub const CLIENTBOUND_MOVE_MINECART_ALONG_TRACK_ID: i32 = 0x38;
pub const CLIENTBOUND_MOVE_ENTITY_ROT_ID: i32 = 0x39;
pub const CLIENTBOUND_MOVE_VEHICLE_ID: i32 = 0x3a;
pub const CLIENTBOUND_OPEN_BOOK_ID: i32 = 0x3b;
pub const CLIENTBOUND_OPEN_SCREEN_ID: i32 = 0x3c;
pub const CLIENTBOUND_OPEN_SIGN_EDITOR_ID: i32 = 0x3d;
pub const CLIENTBOUND_PING_ID: i32 = 0x3e;
pub const CLIENTBOUND_PONG_RESPONSE_ID: i32 = 0x3f;
pub const CLIENTBOUND_PLACE_GHOST_RECIPE_ID: i32 = 0x40;
pub const CLIENTBOUND_PLAYER_ABILITIES_ID: i32 = 0x41;
pub const CLIENTBOUND_PLAYER_CHAT_ID: i32 = 0x42;
pub const CLIENTBOUND_PLAYER_COMBAT_END_ID: i32 = 0x43;
pub const CLIENTBOUND_PLAYER_COMBAT_ENTER_ID: i32 = 0x44;
pub const CLIENTBOUND_PLAYER_COMBAT_KILL_ID: i32 = 0x45;
pub const CLIENTBOUND_PLAYER_INFO_REMOVE_ID: i32 = 0x46;
pub const CLIENTBOUND_PLAYER_INFO_UPDATE_ID: i32 = 0x47;
pub const CLIENTBOUND_PLAYER_LOOK_AT_ID: i32 = 0x48;
pub const CLIENTBOUND_PLAYER_POSITION_ID: i32 = 0x49;
pub const CLIENTBOUND_PLAYER_ROTATION_ID: i32 = 0x4a;
pub const CLIENTBOUND_RECIPE_BOOK_ADD_ID: i32 = 0x4b;
pub const CLIENTBOUND_RECIPE_BOOK_REMOVE_ID: i32 = 0x4c;
pub const CLIENTBOUND_RECIPE_BOOK_SETTINGS_ID: i32 = 0x4d;
pub const CLIENTBOUND_REMOVE_ENTITIES_ID: i32 = 0x4e;
pub const CLIENTBOUND_REMOVE_MOB_EFFECT_ID: i32 = 0x4f;
pub const CLIENTBOUND_RESET_SCORE_ID: i32 = 0x50;
pub const CLIENTBOUND_RESOURCE_PACK_POP_ID: i32 = 0x51;
pub const CLIENTBOUND_RESOURCE_PACK_PUSH_ID: i32 = 0x52;
pub const CLIENTBOUND_POST_EFFECTS_ID: i32 = 0x53;
pub const CLIENTBOUND_RESPAWN_ID: i32 = 0x54;
pub const CLIENTBOUND_ROTATE_HEAD_ID: i32 = 0x55;
pub const CLIENTBOUND_SECTION_BLOCKS_UPDATE_ID: i32 = 0x56;
pub const CLIENTBOUND_SELECT_ADVANCEMENTS_TAB_ID: i32 = 0x57;
pub const CLIENTBOUND_SERVER_DATA_ID: i32 = 0x58;
pub const CLIENTBOUND_SET_ACTION_BAR_TEXT_ID: i32 = 0x59;
pub const CLIENTBOUND_SET_BORDER_CENTER_ID: i32 = 0x5a;
pub const CLIENTBOUND_SET_BORDER_LERP_SIZE_ID: i32 = 0x5b;
pub const CLIENTBOUND_SET_BORDER_SIZE_ID: i32 = 0x5c;
pub const CLIENTBOUND_SET_BORDER_WARNING_DELAY_ID: i32 = 0x5d;
pub const CLIENTBOUND_SET_BORDER_WARNING_DISTANCE_ID: i32 = 0x5e;
pub const CLIENTBOUND_SET_CAMERA_ID: i32 = 0x5f;
pub const CLIENTBOUND_SET_CHUNK_CACHE_CENTER_ID: i32 = 0x60;
pub const CLIENTBOUND_SET_CHUNK_CACHE_RADIUS_ID: i32 = 0x61;
pub const CLIENTBOUND_SET_CURSOR_ITEM_ID: i32 = 0x62;
pub const CLIENTBOUND_SET_DEFAULT_SPAWN_POSITION_ID: i32 = 0x63;
pub const CLIENTBOUND_SET_DISPLAY_OBJECTIVE_ID: i32 = 0x64;
pub const CLIENTBOUND_SET_ENTITY_DATA_ID: i32 = 0x65;
pub const CLIENTBOUND_SET_ENTITY_LINK_ID: i32 = 0x66;
pub const CLIENTBOUND_SET_ENTITY_MOTION_ID: i32 = 0x67;
pub const CLIENTBOUND_SET_EQUIPMENT_ID: i32 = 0x68;
pub const CLIENTBOUND_SET_EXPERIENCE_ID: i32 = 0x69;
pub const CLIENTBOUND_SET_HEALTH_ID: i32 = 0x6a;
pub const CLIENTBOUND_SET_HELD_SLOT_ID: i32 = 0x6b;
pub const CLIENTBOUND_SET_OBJECTIVE_ID: i32 = 0x6c;
pub const CLIENTBOUND_SET_PASSENGERS_ID: i32 = 0x6d;
pub const CLIENTBOUND_SET_PLAYER_INVENTORY_ID: i32 = 0x6e;
pub const CLIENTBOUND_SET_PLAYER_TEAM_ID: i32 = 0x6f;
pub const CLIENTBOUND_SET_SCORE_ID: i32 = 0x70;
pub const CLIENTBOUND_SET_SIMULATION_DISTANCE_ID: i32 = 0x71;
pub const CLIENTBOUND_SET_SUBTITLE_TEXT_ID: i32 = 0x72;
pub const CLIENTBOUND_SET_TIME_ID: i32 = 0x73;
pub const CLIENTBOUND_SET_TITLE_TEXT_ID: i32 = 0x74;
pub const CLIENTBOUND_SET_TITLES_ANIMATION_ID: i32 = 0x75;
pub const CLIENTBOUND_SOUND_ENTITY_ID: i32 = 0x76;
pub const CLIENTBOUND_SOUND_ID: i32 = 0x77;
pub const CLIENTBOUND_START_CONFIGURATION_ID: i32 = 0x78;
pub const CLIENTBOUND_STOP_SOUND_ID: i32 = 0x79;
pub const CLIENTBOUND_STORE_COOKIE_ID: i32 = 0x7a;
pub const CLIENTBOUND_SWING_ANIMATION_ID: i32 = 0x7b;
pub const CLIENTBOUND_SYSTEM_CHAT_ID: i32 = 0x7c;
pub const CLIENTBOUND_TAB_LIST_ID: i32 = 0x7d;
pub const CLIENTBOUND_TAG_QUERY_ID: i32 = 0x7e;
pub const CLIENTBOUND_TAKE_ITEM_ENTITY_ID: i32 = 0x7f;
pub const CLIENTBOUND_TELEPORT_ENTITY_ID: i32 = 0x80;
pub const CLIENTBOUND_TEST_INSTANCE_BLOCK_STATUS_ID: i32 = 0x81;
pub const CLIENTBOUND_TICKING_STATE_ID: i32 = 0x82;
pub const CLIENTBOUND_TICKING_STEP_ID: i32 = 0x83;
pub const CLIENTBOUND_TRANSFER_ID: i32 = 0x84;
pub const CLIENTBOUND_UPDATE_ADVANCEMENTS_ID: i32 = 0x85;
pub const CLIENTBOUND_UPDATE_ATTRIBUTES_ID: i32 = 0x86;
pub const CLIENTBOUND_UPDATE_MOB_EFFECT_ID: i32 = 0x87;
pub const CLIENTBOUND_UPDATE_RECIPES_ID: i32 = 0x88;
pub const CLIENTBOUND_UPDATE_TAGS_ID: i32 = 0x89;
pub const CLIENTBOUND_PROJECTILE_POWER_ID: i32 = 0x8a;
pub const CLIENTBOUND_CUSTOM_REPORT_DETAILS_ID: i32 = 0x8b;
pub const CLIENTBOUND_SERVER_LINKS_ID: i32 = 0x8c;
pub const CLIENTBOUND_WAYPOINT_ID: i32 = 0x8d;
pub const CLIENTBOUND_CLEAR_DIALOG_ID: i32 = 0x8e;
pub const CLIENTBOUND_SHOW_DIALOG_ID: i32 = 0x8f;

/// Exact 26.3 serverbound Play packet IDs (`GameProtocols.SERVERBOUND_TEMPLATE`, 69 entries `0x00..=0x44`).
pub const SERVERBOUND_ACCEPT_TELEPORTATION_ID: i32 = 0x00;
pub const SERVERBOUND_ATTACK_ID: i32 = 0x01;
pub const SERVERBOUND_BLOCK_ENTITY_TAG_QUERY_ID: i32 = 0x02;
pub const SERVERBOUND_BUNDLE_ITEM_SELECTED_ID: i32 = 0x03;
pub const SERVERBOUND_CHANGE_DIFFICULTY_ID: i32 = 0x04;
pub const SERVERBOUND_CHANGE_GAME_MODE_ID: i32 = 0x05;
pub const SERVERBOUND_CHAT_ACK_ID: i32 = 0x06;
pub const SERVERBOUND_CHAT_COMMAND_ID: i32 = 0x07;
pub const SERVERBOUND_CHAT_COMMAND_SIGNED_ID: i32 = 0x08;
pub const SERVERBOUND_CHAT_ID: i32 = 0x09;
pub const SERVERBOUND_CHAT_SESSION_UPDATE_ID: i32 = 0x0a;
pub const SERVERBOUND_CHUNK_BATCH_RECEIVED_ID: i32 = 0x0b;
pub const SERVERBOUND_CLIENT_COMMAND_ID: i32 = 0x0c;
pub const SERVERBOUND_CLIENT_TICK_END_ID: i32 = 0x0d;
pub const SERVERBOUND_CLIENT_INFORMATION_ID: i32 = 0x0e;
pub const SERVERBOUND_COMMAND_SUGGESTION_ID: i32 = 0x0f;
pub const SERVERBOUND_CONFIGURATION_ACKNOWLEDGED_ID: i32 = 0x10;
pub const SERVERBOUND_CONTAINER_BUTTON_CLICK_ID: i32 = 0x11;
pub const SERVERBOUND_CONTAINER_CLICK_ID: i32 = 0x12;
pub const SERVERBOUND_CONTAINER_CLOSE_ID: i32 = 0x13;
pub const SERVERBOUND_CONTAINER_SLOT_STATE_CHANGED_ID: i32 = 0x14;
pub const SERVERBOUND_COOKIE_RESPONSE_ID: i32 = 0x15;
pub const SERVERBOUND_CUSTOM_PAYLOAD_ID: i32 = 0x16;
pub const SERVERBOUND_DEBUG_SUBSCRIPTION_REQUEST_ID: i32 = 0x17;
pub const SERVERBOUND_EDIT_BOOK_ID: i32 = 0x18;
pub const SERVERBOUND_ENTITY_TAG_QUERY_ID: i32 = 0x19;
pub const SERVERBOUND_INTERACT_ID: i32 = 0x1a;
pub const SERVERBOUND_JIGSAW_GENERATE_ID: i32 = 0x1b;
pub const SERVERBOUND_KEEP_ALIVE_ID: i32 = 0x1c;
pub const SERVERBOUND_LOCK_DIFFICULTY_ID: i32 = 0x1d;
pub const SERVERBOUND_MOVE_PLAYER_POS_ID: i32 = 0x1e;
pub const SERVERBOUND_MOVE_PLAYER_POS_ROT_ID: i32 = 0x1f;
pub const SERVERBOUND_MOVE_PLAYER_ROT_ID: i32 = 0x20;
pub const SERVERBOUND_MOVE_PLAYER_STATUS_ONLY_ID: i32 = 0x21;
pub const SERVERBOUND_MOVE_VEHICLE_ID: i32 = 0x22;
pub const SERVERBOUND_PADDLE_BOAT_ID: i32 = 0x23;
pub const SERVERBOUND_PICK_ITEM_FROM_BLOCK_ID: i32 = 0x24;
pub const SERVERBOUND_PICK_ITEM_FROM_ENTITY_ID: i32 = 0x25;
pub const SERVERBOUND_PING_REQUEST_ID: i32 = 0x26;
pub const SERVERBOUND_PLACE_RECIPE_ID: i32 = 0x27;
pub const SERVERBOUND_PLAYER_ABILITIES_ID: i32 = 0x28;
pub const SERVERBOUND_PLAYER_ACTION_ID: i32 = 0x29;
pub const SERVERBOUND_PLAYER_COMMAND_ID: i32 = 0x2a;
pub const SERVERBOUND_PLAYER_INPUT_ID: i32 = 0x2b;
pub const SERVERBOUND_PLAYER_LOADED_ID: i32 = 0x2c;
pub const SERVERBOUND_PONG_ID: i32 = 0x2d;
/// `GamePacketTypes.SERVERBOUND_PUNCH` (arm swing / punch unit packet).
pub const SERVERBOUND_SWING_ID: i32 = 0x2e;
pub const SERVERBOUND_RECIPE_BOOK_CHANGE_SETTINGS_ID: i32 = 0x2f;
pub const SERVERBOUND_RECIPE_BOOK_SEEN_RECIPE_ID: i32 = 0x30;
pub const SERVERBOUND_RENAME_ITEM_ID: i32 = 0x31;
pub const SERVERBOUND_RESOURCE_PACK_ID: i32 = 0x32;
pub const SERVERBOUND_SEEN_ADVANCEMENTS_ID: i32 = 0x33;
pub const SERVERBOUND_SELECT_TRADE_ID: i32 = 0x34;
pub const SERVERBOUND_SET_BEACON_ID: i32 = 0x35;
pub const SERVERBOUND_SET_CARRIED_ITEM_ID: i32 = 0x36;
pub const SERVERBOUND_SET_COMMAND_BLOCK_ID: i32 = 0x37;
pub const SERVERBOUND_SET_COMMAND_MINECART_ID: i32 = 0x38;
pub const SERVERBOUND_SET_CREATIVE_MODE_SLOT_ID: i32 = 0x39;
pub const SERVERBOUND_SET_GAME_RULE_ID: i32 = 0x3a;
pub const SERVERBOUND_SET_JIGSAW_BLOCK_ID: i32 = 0x3b;
pub const SERVERBOUND_SET_STRUCTURE_BLOCK_ID: i32 = 0x3c;
pub const SERVERBOUND_SET_TEST_BLOCK_ID: i32 = 0x3d;
pub const SERVERBOUND_SIGN_UPDATE_ID: i32 = 0x3e;
pub const SERVERBOUND_SPECTATOR_ACTION_ID: i32 = 0x3f;
pub const SERVERBOUND_TELEPORT_TO_ENTITY_ID: i32 = 0x40;
pub const SERVERBOUND_TEST_INSTANCE_BLOCK_ACTION_ID: i32 = 0x41;
pub const SERVERBOUND_USE_ITEM_ON_ID: i32 = 0x42;
pub const SERVERBOUND_USE_ITEM_ID: i32 = 0x43;
pub const SERVERBOUND_CUSTOM_CLICK_ACTION_ID: i32 = 0x44;

pub const MAXIMUM_PAYLOAD_BYTES: usize = 65_536;
pub const MAXIMUM_LIGHT_UPDATE_PAYLOAD_BYTES: usize = chunk_semantics::MAXIMUM_SEMANTIC_BYTES;
pub const MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES: usize = 4_194_304;
/// Conservative bound for untrusted serverbound claims and text subtrees.
/// Clientbound lists use their packet budget, except for explicit protocol caps.
pub const MAXIMUM_ENTRIES: usize = 128;
const MAXIMUM_TEXT_LIST_ENTRIES: usize = MAXIMUM_ENTRIES * 2;

fn check_frame_size(bytes: usize, limit: usize) -> Result<(), MultiplayerPacketError> {
    if bytes > limit {
        return Err(MultiplayerPacketError::PayloadLimit);
    }
    Ok(())
}

/// Reserve only a small prefix even after checking the minimum wire width.
/// In particular a nested list must not reserve the entire remaining frame
/// at every level before its first child has been decoded.
fn frame_list<T>(count: usize) -> Vec<T> {
    Vec::with_capacity(count.min(256))
}

pub const MAXIMUM_CHAT_TEXT_BYTES: usize = 32_767;
pub const MAXIMUM_COMMAND_BYTES: usize = 512;

pub const ENTITY_DATA_EOF_MARKER: u8 = 0xff;

/// MC 26.3 `EntityDataSerializers` IDs (`0..=43`, `EntityDataSerializers.java` / `meta_data_type.json`).
pub mod entity_data_serializer {
    pub const BYTE: i32 = 0;
    pub const INT: i32 = 1;
    pub const LONG: i32 = 2;
    pub const FLOAT: i32 = 3;
    pub const STRING: i32 = 4;
    pub const COMPONENT: i32 = 5;
    pub const OPTIONAL_COMPONENT: i32 = 6;
    pub const ITEM_STACK: i32 = 7;
    pub const BOOLEAN: i32 = 8;
    pub const ROTATIONS: i32 = 9;
    pub const BLOCK_POS: i32 = 10;
    pub const OPTIONAL_BLOCK_POS: i32 = 11;
    pub const DIRECTION: i32 = 12;
    pub const OPTIONAL_LIVING_ENTITY_REFERENCE: i32 = 13;
    pub const BLOCK_STATE: i32 = 14;
    pub const OPTIONAL_BLOCK_STATE: i32 = 15;
    pub const PARTICLE: i32 = 16;
    pub const PARTICLES: i32 = 17;
    pub const VILLAGER_DATA: i32 = 18;
    pub const OPTIONAL_UNSIGNED_INT: i32 = 19;
    pub const POSE: i32 = 20;
    pub const CAT_VARIANT: i32 = 21;
    pub const CAT_SOUND_VARIANT: i32 = 22;
    pub const COW_VARIANT: i32 = 23;
    pub const COW_SOUND_VARIANT: i32 = 24;
    pub const WOLF_VARIANT: i32 = 25;
    pub const WOLF_SOUND_VARIANT: i32 = 26;
    pub const FROG_VARIANT: i32 = 27;
    pub const PIG_VARIANT: i32 = 28;
    pub const PIG_SOUND_VARIANT: i32 = 29;
    pub const CHICKEN_VARIANT: i32 = 30;
    pub const CHICKEN_SOUND_VARIANT: i32 = 31;
    pub const ZOMBIE_NAUTILUS_VARIANT: i32 = 32;
    pub const OPTIONAL_GLOBAL_POS: i32 = 33;
    pub const PAINTING_VARIANT: i32 = 34;
    pub const SNIFFER_STATE: i32 = 35;
    pub const ARMADILLO_STATE: i32 = 36;
    pub const COPPER_GOLEM_STATE: i32 = 37;
    pub const WEATHERING_COPPER_STATE: i32 = 38;
    pub const VECTOR3: i32 = 39;
    pub const QUATERNION: i32 = 40;
    pub const RESOLVABLE_PROFILE: i32 = 41;
    pub const HUMANOID_ARM: i32 = 42;
    pub const DYE_COLOR: i32 = 43;
    pub const COUNT: i32 = 44;
}

/// MC 26.3 `SynchedEntityData` field indices for base `Entity`, `LivingEntity`, `Mob`,
/// and common concrete entities (`tracked_data.json` / `Entity.java`).
pub mod entity_data_idx {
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

    pub const AGEABLE_BABY: u8 = 16;
    pub const AGE_LOCKED: u8 = 17;

    pub const ITEM_STACK: u8 = 8;
    pub const FALLING_BLOCK_START_POS: u8 = 8;

    pub const ARMOR_STAND_CLIENT_FLAGS: u8 = 15;
    pub const ARMOR_STAND_HEAD_POSE: u8 = 16;
    pub const ARMOR_STAND_BODY_POSE: u8 = 17;
    pub const ARMOR_STAND_LEFT_ARM_POSE: u8 = 18;
    pub const ARMOR_STAND_RIGHT_ARM_POSE: u8 = 19;
    pub const ARMOR_STAND_LEFT_LEG_POSE: u8 = 20;
    pub const ARMOR_STAND_RIGHT_LEG_POSE: u8 = 21;

    pub const CREEPER_SWELL_DIR: u8 = 16;
    pub const CREEPER_POWERED: u8 = 17;
    pub const CREEPER_IGNITED: u8 = 18;

    pub const SHEEP_WOOL: u8 = 18;
    pub const SLIME_SIZE: u8 = 18;
    pub const VILLAGER_UNHAPPY: u8 = 18;
    pub const VILLAGER_DATA: u8 = 19;
    pub const VILLAGER_DATA_FINALIZED: u8 = 20;

    pub const ENDERMAN_CARRY_STATE: u8 = 16;
    pub const DISPLAY_BLOCK_STATE: u8 = 23;
}

/// Bitflags for `Entity.DATA_SHARED_FLAGS_ID` (`index = 0`).
pub mod entity_shared_flags {
    pub const ON_FIRE: u8 = 0x01;
    pub const CROUCHING: u8 = 0x02;
    pub const SPRINTING: u8 = 0x08;
    pub const SWIMMING: u8 = 0x10;
    pub const INVISIBLE: u8 = 0x20;
    pub const GLOWING: u8 = 0x40;
    pub const FALL_FLYING: u8 = 0x80;
}

/// Bitflags for `ArmorStand.DATA_CLIENT_FLAGS` (`index = 15`).
pub mod armor_stand_flags {
    pub const SMALL: u8 = 0x01;
    pub const SHOW_ARMS: u8 = 0x04;
    pub const NO_BASEPLATE: u8 = 0x08;
    pub const MARKER: u8 = 0x10;
}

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
    Inventory(InventoryCodecError),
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

impl From<InventoryCodecError> for MultiplayerPacketError {
    fn from(error: InventoryCodecError) -> Self {
        Self::Inventory(error)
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
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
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
/// + full MC 26.3 `DataComponentPatch`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotItemStack {
    pub item_id: i32,
    pub count: i32,
    pub damage: Option<i32>,
    pub added_components: Vec<ItemDataComponent>,
    pub removed_components: Vec<i32>,
}

impl SlotItemStack {
    pub const fn plain(item_id: i32, count: i32) -> Self {
        Self {
            item_id,
            count,
            damage: None,
            added_components: Vec::new(),
            removed_components: Vec::new(),
        }
    }

    pub fn with_damage(item_id: i32, count: i32, damage: Option<i32>) -> Self {
        let added_components = match damage.and_then(|d| u32::try_from(d).ok()) {
            Some(d) => vec![ItemDataComponent::Damage(d)],
            None => Vec::new(),
        };
        Self {
            item_id,
            count,
            damage,
            added_components,
            removed_components: Vec::new(),
        }
    }

    pub fn from_vanilla(stack: &VanillaItemStack) -> Self {
        let damage = stack.added_components.iter().find_map(|comp| match comp {
            ItemDataComponent::Damage(d) => i32::try_from(*d).ok(),
            _ => None,
        });
        Self {
            item_id: stack.item_id,
            count: i32::from(stack.count),
            damage,
            added_components: stack.added_components.clone(),
            removed_components: stack.removed_components.clone(),
        }
    }

    pub fn to_vanilla(&self) -> Result<VanillaItemStack, MultiplayerPacketError> {
        if self.count <= 0 || self.item_id < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        let count = u8::try_from(self.count)
            .ok()
            .filter(|&c| c <= VANILLA_MAXIMUM_STACK_COUNT)
            .ok_or(MultiplayerPacketError::InvalidScalar)?;
        let mut added_components = self.added_components.clone();
        if let Some(damage) = self.damage {
            if damage < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if !added_components
                .iter()
                .any(|c| c.component_id() == DATA_COMPONENT_DAMAGE)
            {
                added_components.push(ItemDataComponent::Damage(damage as u32));
            }
        }
        Ok(VanillaItemStack {
            count,
            item_id: self.item_id,
            added_components,
            removed_components: self.removed_components.clone(),
        })
    }
}

impl From<VanillaItemStack> for SlotItemStack {
    fn from(stack: VanillaItemStack) -> Self {
        Self::from_vanilla(&stack)
    }
}

impl From<&VanillaItemStack> for SlotItemStack {
    fn from(stack: &VanillaItemStack) -> Self {
        Self::from_vanilla(stack)
    }
}

/// Wire hashed stack claim matching `HashedStack.STREAM_CODEC` (`ServerboundContainerClickPacket`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashedItemClaim {
    pub item_id: i32,
    pub count: i32,
    pub added_components: Vec<(i32, u32)>,
    pub removed_components: Vec<i32>,
}

impl HashedItemClaim {
    /// Predictions are advisory. Only accept a patch if every key and typed
    /// hash can be verified. Unknown component codecs require a full resync.
    pub fn matches_stack(&self, stack: &VanillaItemStack) -> bool {
        use crate::gameplay_inventory as inv;
        if self.item_id != stack.item_id
            || self.item_id <= 0
            || self.count != i32::from(stack.count)
            || self.added_components.len() != stack.added_components.len()
            || self.removed_components.len() != stack.removed_components.len()
        {
            return false;
        }
        let mut seen = [false; inv::VANILLA_DATA_COMPONENT_COUNT as usize];
        for &id in self
            .removed_components
            .iter()
            .chain(self.added_components.iter().map(|(id, _)| id))
        {
            let Some(key) = seen.get_mut(id as usize) else {
                return false;
            };
            if std::mem::replace(key, true) {
                return false;
            }
        }
        self.removed_components
            .iter()
            .all(|id| stack.removed_components.contains(id))
            && stack.added_components.iter().all(|c| {
                // HashOps encodes integer values as tag 8 followed by little-endian i32.
                let value = match c {
                    ItemDataComponent::Damage(d) | ItemDataComponent::RepairCost(d) => *d,
                    ItemDataComponent::DyedColor(rgb) => *rgb as u32,
                    ItemDataComponent::MapId(n)
                    | ItemDataComponent::MaxDamage(n)
                    | ItemDataComponent::MaxStackSize(n)
                    | ItemDataComponent::OminousBottleAmplifier(n) => *n as u32,
                    _ => return false,
                };
                self.added_components.contains(&(
                    c.component_id(),
                    crate::play_inventory_request::damage_hash(value),
                ))
            })
    }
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
pub struct RemoteChatSession {
    pub session_id: [u8; 16],
    pub expires_at_ms: i64,
    pub public_key: Vec<u8>,
    pub key_signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerInfoEntry {
    pub chat_session: Option<RemoteChatSession>,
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
    pub added_components: Vec<ItemDataComponent>,
    pub removed_components: Vec<i32>,
}

impl EquipmentEntry {
    pub const fn empty(slot: EquipmentSlot) -> Self {
        Self {
            slot,
            item_id: None,
            count: 0,
            added_components: Vec::new(),
            removed_components: Vec::new(),
        }
    }

    pub const fn plain(slot: EquipmentSlot, item_id: i32, count: i32) -> Self {
        Self {
            slot,
            item_id: Some(item_id),
            count,
            added_components: Vec::new(),
            removed_components: Vec::new(),
        }
    }

    pub fn from_vanilla(slot: EquipmentSlot, stack: Option<&VanillaItemStack>) -> Self {
        match stack {
            None => Self::empty(slot),
            Some(s) => Self {
                slot,
                item_id: Some(s.item_id),
                count: i32::from(s.count),
                added_components: s.added_components.clone(),
                removed_components: s.removed_components.clone(),
            },
        }
    }

    pub fn to_vanilla(&self) -> Result<Option<VanillaItemStack>, MultiplayerPacketError> {
        match self.item_id {
            None => Ok(None),
            Some(item_id) => {
                if item_id < 0 || self.count <= 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                let count = u8::try_from(self.count)
                    .ok()
                    .filter(|&c| c <= VANILLA_MAXIMUM_STACK_COUNT)
                    .ok_or(MultiplayerPacketError::InvalidScalar)?;
                Ok(Some(VanillaItemStack {
                    count,
                    item_id,
                    added_components: self.added_components.clone(),
                    removed_components: self.removed_components.clone(),
                }))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextTranslationArg {
    String(String),
    Bool(bool),
    Int(i32),
    Long(i64),
    FloatBits(u32),
    DoubleBits(u64),
    Component(NbtTextComponent),
}

impl TextTranslationArg {
    pub fn float(value: f32) -> Result<Self, MultiplayerPacketError> {
        if !value.is_finite() {
            return Err(MultiplayerPacketError::InvalidScalar);
        }
        Ok(Self::FloatBits(value.to_bits()))
    }

    pub fn double(value: f64) -> Result<Self, MultiplayerPacketError> {
        if !value.is_finite() {
            return Err(MultiplayerPacketError::InvalidScalar);
        }
        Ok(Self::DoubleBits(value.to_bits()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextClickEvent {
    OpenUrl(String),
    RunCommand(String),
    SuggestCommand(String),
    ChangePage(i32),
    CopyToClipboard(String),
    Custom {
        id: String,
        payload: Option<Vec<u8>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextHoverEvent {
    ShowText(Box<NbtTextComponent>),
    ShowItem {
        id: String,
        count: Option<i32>,
        components: Option<Vec<u8>>,
    },
    ShowEntity {
        id: String,
        uuid: String,
        name: Option<Box<NbtTextComponent>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextScoreContents {
    pub name: String,
    pub objective: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSelectorContents {
    pub selector: String,
    pub separator: Option<Box<NbtTextComponent>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextNbtSource {
    Block(String),
    Entity(String),
    Storage(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextNbtContents {
    pub path: String,
    pub interpret: bool,
    pub plain: bool,
    pub separator: Option<Box<NbtTextComponent>>,
    pub source: TextNbtSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextObjectProperty {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextObjectPlayer {
    Name(String),
    Profile {
        name: Option<String>,
        id: Option<[u8; 16]>,
        properties: Vec<TextObjectProperty>,
        texture: Option<String>,
        cape: Option<String>,
        elytra: Option<String>,
        model: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextObjectInfo {
    Atlas {
        atlas: Option<String>,
        sprite: String,
    },
    Player {
        player: TextObjectPlayer,
        hat: Option<bool>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextObjectContents {
    pub info: TextObjectInfo,
    pub fallback: Option<Box<NbtTextComponent>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextComponentNode {
    pub text: Option<String>,
    pub translate: Option<String>,
    pub fallback: Option<String>,
    pub with: Vec<TextTranslationArg>,
    pub keybind: Option<String>,
    pub score: Option<TextScoreContents>,
    pub selector: Option<TextSelectorContents>,
    pub nbt: Option<TextNbtContents>,
    pub object: Option<TextObjectContents>,
    pub extra: Vec<NbtTextComponent>,
    pub color: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underlined: Option<bool>,
    pub strikethrough: Option<bool>,
    pub obfuscated: Option<bool>,
    pub shadow_color: Option<i32>,
    pub insertion: Option<String>,
    pub font: Option<String>,
    pub click_event: Option<TextClickEvent>,
    pub hover_event: Option<TextHoverEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NbtTextComponent {
    Plain(String),
    Compound {
        text: String,
        color: Option<String>,
        bold: Option<bool>,
    },
    Rich(Box<TextComponentNode>),
}

impl NbtTextComponent {
    pub fn text(&self) -> &str {
        match self {
            Self::Plain(s) => s,
            Self::Compound { text, .. } => text,
            Self::Rich(node) => node
                .text
                .as_deref()
                .or(node.translate.as_deref())
                .or(node.keybind.as_deref())
                .or(node.selector.as_ref().map(|s| s.selector.as_str()))
                .or(node.score.as_ref().map(|s| s.name.as_str()))
                .or(node.nbt.as_ref().map(|n| n.path.as_str()))
                .unwrap_or(""),
        }
    }

    pub fn literal(text: impl Into<String>) -> Self {
        Self::Plain(text.into())
    }

    pub fn translate(key: impl Into<String>) -> Self {
        Self::Rich(Box::new(TextComponentNode {
            translate: Some(key.into()),
            ..TextComponentNode::default()
        }))
    }

    pub fn translate_with(key: impl Into<String>, with: Vec<TextTranslationArg>) -> Self {
        Self::Rich(Box::new(TextComponentNode {
            translate: Some(key.into()),
            with,
            ..TextComponentNode::default()
        }))
    }

    pub fn keybind(key: impl Into<String>) -> Self {
        Self::Rich(Box::new(TextComponentNode {
            keybind: Some(key.into()),
            ..TextComponentNode::default()
        }))
    }

    pub fn score(name: impl Into<String>, objective: impl Into<String>) -> Self {
        Self::Rich(Box::new(TextComponentNode {
            score: Some(TextScoreContents {
                name: name.into(),
                objective: objective.into(),
            }),
            ..TextComponentNode::default()
        }))
    }

    pub fn selector(selector: impl Into<String>, separator: Option<NbtTextComponent>) -> Self {
        Self::Rich(Box::new(TextComponentNode {
            selector: Some(TextSelectorContents {
                selector: selector.into(),
                separator: separator.map(Box::new),
            }),
            ..TextComponentNode::default()
        }))
    }

    pub fn nbt(contents: TextNbtContents) -> Self {
        Self::Rich(Box::new(TextComponentNode {
            nbt: Some(contents),
            ..TextComponentNode::default()
        }))
    }

    pub fn object(info: TextObjectInfo, fallback: Option<NbtTextComponent>) -> Self {
        Self::Rich(Box::new(TextComponentNode {
            object: Some(TextObjectContents {
                info,
                fallback: fallback.map(Box::new),
            }),
            ..TextComponentNode::default()
        }))
    }

    pub fn rich(node: TextComponentNode) -> Self {
        Self::Rich(Box::new(node))
    }

    pub fn into_node(self) -> TextComponentNode {
        match self {
            Self::Plain(s) => TextComponentNode {
                text: Some(s),
                ..TextComponentNode::default()
            },
            Self::Compound { text, color, bold } => TextComponentNode {
                text: Some(text),
                color,
                bold,
                ..TextComponentNode::default()
            },
            Self::Rich(node) => *node,
        }
    }

    pub fn with_extra(self, extra: Vec<NbtTextComponent>) -> Self {
        let mut node = self.into_node();
        node.extra = extra;
        Self::Rich(Box::new(node))
    }

    pub fn with_click_event(self, click_event: TextClickEvent) -> Self {
        let mut node = self.into_node();
        node.click_event = Some(click_event);
        Self::Rich(Box::new(node))
    }

    pub fn with_hover_event(self, hover_event: TextHoverEvent) -> Self {
        let mut node = self.into_node();
        node.hover_event = Some(hover_event);
        Self::Rich(Box::new(node))
    }

    pub fn with_color(self, color: impl Into<String>) -> Self {
        let mut node = self.into_node();
        node.color = Some(color.into());
        Self::Rich(Box::new(node))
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

impl Direction {
    fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Down),
            1 => Ok(Self::Up),
            2 => Ok(Self::North),
            3 => Ok(Self::South),
            4 => Ok(Self::West),
            5 => Ok(Self::East),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockHitResult {
    pub block_pos: [i32; 3],
    pub direction: Direction,
    pub location: [f32; 3],
    pub inside: bool,
    pub world_border: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerCommandAction {
    StopSleeping = 0,
    StartSprinting = 1,
    StopSprinting = 2,
    StartRidingJump = 3,
    StopRidingJump = 4,
    OpenInventory = 5,
    StartFallFlying = 6,
}

impl PlayerCommandAction {
    fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::StopSleeping),
            1 => Ok(Self::StartSprinting),
            2 => Ok(Self::StopSprinting),
            3 => Ok(Self::StartRidingJump),
            4 => Ok(Self::StopRidingJump),
            5 => Ok(Self::OpenInventory),
            6 => Ok(Self::StartFallFlying),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerInputFlags {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub shift: bool,
    pub sprint: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundSource {
    Master = 0,
    Music = 1,
    Records = 2,
    Weather = 3,
    Blocks = 4,
    Hostile = 5,
    Neutral = 6,
    Players = 7,
    Ambient = 8,
    Voice = 9,
    Ui = 10,
}

impl SoundSource {
    fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Master),
            1 => Ok(Self::Music),
            2 => Ok(Self::Records),
            3 => Ok(Self::Weather),
            4 => Ok(Self::Blocks),
            5 => Ok(Self::Hostile),
            6 => Ok(Self::Neutral),
            7 => Ok(Self::Players),
            8 => Ok(Self::Ambient),
            9 => Ok(Self::Voice),
            10 => Ok(Self::Ui),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SoundHolder {
    Reference(i32),
    Direct {
        location: String,
        fixed_range: Option<f32>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum BossEventOperation {
    Add {
        name: NbtTextComponent,
        progress: f32,
        color: u8,
        overlay: u8,
        darken_screen: bool,
        play_music: bool,
        create_world_fog: bool,
    },
    Remove,
    UpdateProgress(f32),
    UpdateName(NbtTextComponent),
    UpdateStyle {
        color: u8,
        overlay: u8,
    },
    UpdateProperties {
        darken_screen: bool,
        play_music: bool,
        create_world_fog: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PositionSource {
    Block([i32; 3]),
    Entity { entity_id: i32, y_offset: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleRandomization {
    Default = 0,
    Alternative = 1,
    AlternativeWithSpeed = 2,
}

impl ParticleRandomization {
    fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Default),
            1 => Ok(Self::Alternative),
            2 => Ok(Self::AlternativeWithSpeed),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParticleData {
    Simple(i32),
    Block {
        particle_id: i32,
        block_state_id: i32,
    },
    Dust {
        color: i32,
        scale: f32,
    },
    DustColorTransition {
        from_color: i32,
        to_color: i32,
        scale: f32,
    },
    Spell {
        particle_id: i32,
        color: i32,
        power: f32,
    },
    Color {
        particle_id: i32,
        color: i32,
    },
    Power {
        particle_id: i32,
        power: f32,
    },
    SculkCharge {
        roll: f32,
    },
    Item {
        item: VanillaItemStack,
    },
    Vibration {
        destination: PositionSource,
        arrival_in_ticks: i32,
    },
    Trail {
        target: [f64; 3],
        color: i32,
        duration: i32,
    },
    Shriek {
        delay: i32,
    },
    Geyser {
        particle_id: i32,
        water_blocks: i32,
    },
    GeyserBase {
        particle_id: i32,
        water_blocks: i32,
        burst_impulse_base: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExplosionParticleEntry {
    pub particle: ParticleData,
    pub scaling: f32,
    pub speed: f32,
    pub weight: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MerchantItemCost {
    pub item_id: i32,
    pub count: i32,
    pub components: Vec<ItemDataComponent>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MerchantOfferWire {
    pub base_cost_a: MerchantItemCost,
    pub result: VanillaItemStack,
    pub cost_b: Option<MerchantItemCost>,
    pub out_of_stock: bool,
    pub uses: i32,
    pub max_uses: i32,
    pub xp: i32,
    pub special_price_diff: i32,
    pub price_multiplier: f32,
    pub demand: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HolderSetWire {
    Tag(String),
    Direct(Vec<i32>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrimPatternHolder {
    Reference(i32),
    Direct {
        asset_id: String,
        description: NbtTextComponent,
        decal: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum SlotDisplayWire {
    Empty,
    AnyFuel,
    WithAnyPotion(Box<SlotDisplayWire>),
    OnlyWithComponent {
        source: Box<SlotDisplayWire>,
        component_type_id: i32,
    },
    Item(i32),
    ItemStack(VanillaItemStack),
    Tag(HolderSetWire),
    Dyed {
        dye: Box<SlotDisplayWire>,
        target: Box<SlotDisplayWire>,
    },
    SmithingTrim {
        base: Box<SlotDisplayWire>,
        material: Box<SlotDisplayWire>,
        trim_pattern: TrimPatternHolder,
    },
    WithRemainder {
        input: Box<SlotDisplayWire>,
        remainder: Box<SlotDisplayWire>,
    },
    Composite(Vec<SlotDisplayWire>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EntityPose {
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
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Standing),
            1 => Ok(Self::FallFlying),
            2 => Ok(Self::Sleeping),
            3 => Ok(Self::Swimming),
            4 => Ok(Self::SpinAttack),
            5 => Ok(Self::Crouching),
            6 => Ok(Self::LongJumping),
            7 => Ok(Self::Dying),
            8 => Ok(Self::Croaking),
            9 => Ok(Self::UsingTongue),
            10 => Ok(Self::Sitting),
            11 => Ok(Self::Roaring),
            12 => Ok(Self::Sniffing),
            13 => Ok(Self::Emerging),
            14 => Ok(Self::Digging),
            15 => Ok(Self::Sliding),
            16 => Ok(Self::Shooting),
            17 => Ok(Self::Inhaling),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum HumanoidArm {
    Left = 0,
    Right = 1,
}

impl HumanoidArm {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Left),
            1 => Ok(Self::Right),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SnifferState {
    Idling = 0,
    FeelingHappy = 1,
    Scenting = 2,
    Sniffing = 3,
    Searching = 4,
    Digging = 5,
    Rising = 6,
}

impl SnifferState {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Idling),
            1 => Ok(Self::FeelingHappy),
            2 => Ok(Self::Scenting),
            3 => Ok(Self::Sniffing),
            4 => Ok(Self::Searching),
            5 => Ok(Self::Digging),
            6 => Ok(Self::Rising),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ArmadilloState {
    Idle = 0,
    Rolling = 1,
    Scared = 2,
    Unrolling = 3,
}

impl ArmadilloState {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Idle),
            1 => Ok(Self::Rolling),
            2 => Ok(Self::Scared),
            3 => Ok(Self::Unrolling),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CopperGolemState {
    Idle = 0,
    GettingItem = 1,
    GettingNoItem = 2,
    DroppingItem = 3,
    DroppingNoItem = 4,
}

impl CopperGolemState {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Idle),
            1 => Ok(Self::GettingItem),
            2 => Ok(Self::GettingNoItem),
            3 => Ok(Self::DroppingItem),
            4 => Ok(Self::DroppingNoItem),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WeatheringCopperState {
    Unaffected = 0,
    Exposed = 1,
    Weathered = 2,
    Oxidized = 3,
}

impl WeatheringCopperState {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Unaffected),
            1 => Ok(Self::Exposed),
            2 => Ok(Self::Weathered),
            3 => Ok(Self::Oxidized),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VillagerDataWire {
    pub villager_type: i32,
    pub profession: i32,
    pub level: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalPosWire {
    pub dimension: String,
    pub pos: [i32; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaintingVariantDirect {
    pub width: i32,
    pub height: i32,
    pub asset_id: String,
    pub title: Option<NbtTextComponent>,
    pub author: Option<NbtTextComponent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaintingVariantHolder {
    Reference(i32),
    Direct(PaintingVariantDirect),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerModelKind {
    Wide = 0,
    Slim = 1,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlayerSkinPatchWire {
    pub body: Option<String>,
    pub cape: Option<String>,
    pub elytra: Option<String>,
    pub model: Option<PlayerModelKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvableProfileContent {
    Resolved {
        id: [u8; 16],
        name: String,
        properties: Vec<ProfileProperty>,
    },
    Partial {
        name: Option<String>,
        id: Option<[u8; 16]>,
        properties: Vec<ProfileProperty>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvableProfileWire {
    pub content: ResolvableProfileContent,
    pub skin_patch: PlayerSkinPatchWire,
}

/// All 44 MC 26.3 `EntityDataSerializers` (`0..=43`).
#[derive(Debug, Clone, PartialEq)]
pub enum EntityDataValue {
    Byte(i8),
    Int(i32),
    Long(i64),
    Float(f32),
    String(String),
    Component(NbtTextComponent),
    OptionalComponent(Option<NbtTextComponent>),
    ItemStack(Option<VanillaItemStack>),
    Boolean(bool),
    Rotations([f32; 3]),
    BlockPos([i32; 3]),
    OptionalBlockPos(Option<[i32; 3]>),
    Direction(Direction),
    OptionalLivingEntityReference(Option<[u8; 16]>),
    BlockState(i32),
    OptionalBlockState(Option<i32>),
    Particle(ParticleData),
    Particles(Vec<ParticleData>),
    VillagerData(VillagerDataWire),
    OptionalUnsignedInt(Option<u32>),
    Pose(EntityPose),
    CatVariant(i32),
    CatSoundVariant(i32),
    CowVariant(i32),
    CowSoundVariant(i32),
    WolfVariant(i32),
    WolfSoundVariant(i32),
    FrogVariant(i32),
    PigVariant(i32),
    PigSoundVariant(i32),
    ChickenVariant(i32),
    ChickenSoundVariant(i32),
    ZombieNautilusVariant(i32),
    OptionalGlobalPos(Option<GlobalPosWire>),
    PaintingVariant(PaintingVariantHolder),
    SnifferState(SnifferState),
    ArmadilloState(ArmadilloState),
    CopperGolemState(CopperGolemState),
    WeatheringCopperState(WeatheringCopperState),
    Vector3([f32; 3]),
    Quaternion([f32; 4]),
    ResolvableProfile(ResolvableProfileWire),
    HumanoidArm(HumanoidArm),
    DyeColor(u8),
}

impl EntityDataValue {
    pub const fn serializer_id(&self) -> i32 {
        match self {
            Self::Byte(_) => entity_data_serializer::BYTE,
            Self::Int(_) => entity_data_serializer::INT,
            Self::Long(_) => entity_data_serializer::LONG,
            Self::Float(_) => entity_data_serializer::FLOAT,
            Self::String(_) => entity_data_serializer::STRING,
            Self::Component(_) => entity_data_serializer::COMPONENT,
            Self::OptionalComponent(_) => entity_data_serializer::OPTIONAL_COMPONENT,
            Self::ItemStack(_) => entity_data_serializer::ITEM_STACK,
            Self::Boolean(_) => entity_data_serializer::BOOLEAN,
            Self::Rotations(_) => entity_data_serializer::ROTATIONS,
            Self::BlockPos(_) => entity_data_serializer::BLOCK_POS,
            Self::OptionalBlockPos(_) => entity_data_serializer::OPTIONAL_BLOCK_POS,
            Self::Direction(_) => entity_data_serializer::DIRECTION,
            Self::OptionalLivingEntityReference(_) => {
                entity_data_serializer::OPTIONAL_LIVING_ENTITY_REFERENCE
            }
            Self::BlockState(_) => entity_data_serializer::BLOCK_STATE,
            Self::OptionalBlockState(_) => entity_data_serializer::OPTIONAL_BLOCK_STATE,
            Self::Particle(_) => entity_data_serializer::PARTICLE,
            Self::Particles(_) => entity_data_serializer::PARTICLES,
            Self::VillagerData(_) => entity_data_serializer::VILLAGER_DATA,
            Self::OptionalUnsignedInt(_) => entity_data_serializer::OPTIONAL_UNSIGNED_INT,
            Self::Pose(_) => entity_data_serializer::POSE,
            Self::CatVariant(_) => entity_data_serializer::CAT_VARIANT,
            Self::CatSoundVariant(_) => entity_data_serializer::CAT_SOUND_VARIANT,
            Self::CowVariant(_) => entity_data_serializer::COW_VARIANT,
            Self::CowSoundVariant(_) => entity_data_serializer::COW_SOUND_VARIANT,
            Self::WolfVariant(_) => entity_data_serializer::WOLF_VARIANT,
            Self::WolfSoundVariant(_) => entity_data_serializer::WOLF_SOUND_VARIANT,
            Self::FrogVariant(_) => entity_data_serializer::FROG_VARIANT,
            Self::PigVariant(_) => entity_data_serializer::PIG_VARIANT,
            Self::PigSoundVariant(_) => entity_data_serializer::PIG_SOUND_VARIANT,
            Self::ChickenVariant(_) => entity_data_serializer::CHICKEN_VARIANT,
            Self::ChickenSoundVariant(_) => entity_data_serializer::CHICKEN_SOUND_VARIANT,
            Self::ZombieNautilusVariant(_) => entity_data_serializer::ZOMBIE_NAUTILUS_VARIANT,
            Self::OptionalGlobalPos(_) => entity_data_serializer::OPTIONAL_GLOBAL_POS,
            Self::PaintingVariant(_) => entity_data_serializer::PAINTING_VARIANT,
            Self::SnifferState(_) => entity_data_serializer::SNIFFER_STATE,
            Self::ArmadilloState(_) => entity_data_serializer::ARMADILLO_STATE,
            Self::CopperGolemState(_) => entity_data_serializer::COPPER_GOLEM_STATE,
            Self::WeatheringCopperState(_) => entity_data_serializer::WEATHERING_COPPER_STATE,
            Self::Vector3(_) => entity_data_serializer::VECTOR3,
            Self::Quaternion(_) => entity_data_serializer::QUATERNION,
            Self::ResolvableProfile(_) => entity_data_serializer::RESOLVABLE_PROFILE,
            Self::HumanoidArm(_) => entity_data_serializer::HUMANOID_ARM,
            Self::DyeColor(_) => entity_data_serializer::DYE_COLOR,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EntityDataEntry {
    pub id: u8,
    pub value: EntityDataValue,
}

impl EntityDataEntry {
    pub const fn new(id: u8, value: EntityDataValue) -> Self {
        Self { id, value }
    }

    pub const fn entity_flags_byte(
        on_fire: bool,
        crouch: bool,
        sprint: bool,
        swim: bool,
        invisible: bool,
        glowing: bool,
        fall_flying: bool,
    ) -> u8 {
        (if on_fire {
            entity_shared_flags::ON_FIRE
        } else {
            0
        }) | (if crouch {
            entity_shared_flags::CROUCHING
        } else {
            0
        }) | (if sprint {
            entity_shared_flags::SPRINTING
        } else {
            0
        }) | (if swim {
            entity_shared_flags::SWIMMING
        } else {
            0
        }) | (if invisible {
            entity_shared_flags::INVISIBLE
        } else {
            0
        }) | (if glowing {
            entity_shared_flags::GLOWING
        } else {
            0
        }) | (if fall_flying {
            entity_shared_flags::FALL_FLYING
        } else {
            0
        })
    }

    pub const fn shared_flags(flags: u8) -> Self {
        Self::new(
            entity_data_idx::SHARED_FLAGS,
            EntityDataValue::Byte(flags as i8),
        )
    }

    pub const fn entity_flags(
        on_fire: bool,
        crouch: bool,
        sprint: bool,
        swim: bool,
        invisible: bool,
        glowing: bool,
        fall_flying: bool,
    ) -> Self {
        Self::shared_flags(Self::entity_flags_byte(
            on_fire,
            crouch,
            sprint,
            swim,
            invisible,
            glowing,
            fall_flying,
        ))
    }

    pub const fn air_supply(ticks: i32) -> Self {
        Self::new(entity_data_idx::AIR_SUPPLY, EntityDataValue::Int(ticks))
    }

    pub const fn custom_name(name: Option<NbtTextComponent>) -> Self {
        Self::new(
            entity_data_idx::CUSTOM_NAME,
            EntityDataValue::OptionalComponent(name),
        )
    }

    pub const fn custom_name_visible(visible: bool) -> Self {
        Self::new(
            entity_data_idx::CUSTOM_NAME_VISIBLE,
            EntityDataValue::Boolean(visible),
        )
    }

    pub const fn silent(silent: bool) -> Self {
        Self::new(entity_data_idx::SILENT, EntityDataValue::Boolean(silent))
    }

    pub const fn no_gravity(no_gravity: bool) -> Self {
        Self::new(
            entity_data_idx::NO_GRAVITY,
            EntityDataValue::Boolean(no_gravity),
        )
    }

    pub const fn pose(pose: EntityPose) -> Self {
        Self::new(entity_data_idx::POSE, EntityDataValue::Pose(pose))
    }

    pub const fn ticks_frozen(ticks: i32) -> Self {
        Self::new(entity_data_idx::TICKS_FROZEN, EntityDataValue::Int(ticks))
    }

    pub const fn living_flags(flags: u8) -> Self {
        Self::new(
            entity_data_idx::LIVING_FLAGS,
            EntityDataValue::Byte(flags as i8),
        )
    }

    pub const fn health(health: f32) -> Self {
        Self::new(entity_data_idx::HEALTH, EntityDataValue::Float(health))
    }

    pub const fn mob_flags(flags: u8) -> Self {
        Self::new(
            entity_data_idx::MOB_FLAGS,
            EntityDataValue::Byte(flags as i8),
        )
    }

    pub const fn baby(is_baby: bool) -> Self {
        Self::new(
            entity_data_idx::AGEABLE_BABY,
            EntityDataValue::Boolean(is_baby),
        )
    }

    pub const fn sheep_wool_byte(color: u8, sheared: bool) -> u8 {
        (color & 0x0f) | if sheared { 0x10 } else { 0 }
    }

    pub const fn sheep_wool(color: u8, sheared: bool) -> Self {
        Self::new(
            entity_data_idx::SHEEP_WOOL,
            EntityDataValue::Byte(Self::sheep_wool_byte(color, sheared) as i8),
        )
    }

    pub const fn creeper_state(swell_dir: i32) -> Self {
        Self::new(
            entity_data_idx::CREEPER_SWELL_DIR,
            EntityDataValue::Int(swell_dir),
        )
    }

    pub const fn creeper_charged(charged: bool) -> Self {
        Self::new(
            entity_data_idx::CREEPER_POWERED,
            EntityDataValue::Boolean(charged),
        )
    }

    pub const fn creeper_ignited(ignited: bool) -> Self {
        Self::new(
            entity_data_idx::CREEPER_IGNITED,
            EntityDataValue::Boolean(ignited),
        )
    }

    pub const fn villager_data(villager_type: i32, profession: i32, level: i32) -> Self {
        Self::new(
            entity_data_idx::VILLAGER_DATA,
            EntityDataValue::VillagerData(VillagerDataWire {
                villager_type,
                profession,
                level,
            }),
        )
    }

    pub const fn villager_data_finalized(finalized: bool) -> Self {
        Self::new(
            entity_data_idx::VILLAGER_DATA_FINALIZED,
            EntityDataValue::Boolean(finalized),
        )
    }

    pub const fn slime_size(size: i32) -> Self {
        Self::new(entity_data_idx::SLIME_SIZE, EntityDataValue::Int(size))
    }

    pub const fn falling_block_start_pos(pos: [i32; 3]) -> Self {
        Self::new(
            entity_data_idx::FALLING_BLOCK_START_POS,
            EntityDataValue::BlockPos(pos),
        )
    }

    pub const fn block_state(id: u8, block_state_id: i32) -> Self {
        Self::new(id, EntityDataValue::BlockState(block_state_id))
    }

    pub const fn enderman_carry_state(block_state_id: Option<i32>) -> Self {
        Self::new(
            entity_data_idx::ENDERMAN_CARRY_STATE,
            EntityDataValue::OptionalBlockState(block_state_id),
        )
    }

    pub const fn display_block_state(block_state_id: i32) -> Self {
        Self::new(
            entity_data_idx::DISPLAY_BLOCK_STATE,
            EntityDataValue::BlockState(block_state_id),
        )
    }

    pub const fn item_stack(stack: Option<VanillaItemStack>) -> Self {
        Self::new(
            entity_data_idx::ITEM_STACK,
            EntityDataValue::ItemStack(stack),
        )
    }

    pub const fn armor_stand_client_flags(
        small: bool,
        show_arms: bool,
        no_baseplate: bool,
        marker: bool,
    ) -> Self {
        let flags = (if small { armor_stand_flags::SMALL } else { 0 })
            | (if show_arms {
                armor_stand_flags::SHOW_ARMS
            } else {
                0
            })
            | (if no_baseplate {
                armor_stand_flags::NO_BASEPLATE
            } else {
                0
            })
            | (if marker { armor_stand_flags::MARKER } else { 0 });
        Self::new(
            entity_data_idx::ARMOR_STAND_CLIENT_FLAGS,
            EntityDataValue::Byte(flags as i8),
        )
    }

    pub const fn armor_stand_head_pose(rot: [f32; 3]) -> Self {
        Self::new(
            entity_data_idx::ARMOR_STAND_HEAD_POSE,
            EntityDataValue::Rotations(rot),
        )
    }

    pub const fn armor_stand_body_pose(rot: [f32; 3]) -> Self {
        Self::new(
            entity_data_idx::ARMOR_STAND_BODY_POSE,
            EntityDataValue::Rotations(rot),
        )
    }

    pub const fn armor_stand_left_arm_pose(rot: [f32; 3]) -> Self {
        Self::new(
            entity_data_idx::ARMOR_STAND_LEFT_ARM_POSE,
            EntityDataValue::Rotations(rot),
        )
    }

    pub const fn armor_stand_right_arm_pose(rot: [f32; 3]) -> Self {
        Self::new(
            entity_data_idx::ARMOR_STAND_RIGHT_ARM_POSE,
            EntityDataValue::Rotations(rot),
        )
    }

    pub const fn armor_stand_left_leg_pose(rot: [f32; 3]) -> Self {
        Self::new(
            entity_data_idx::ARMOR_STAND_LEFT_LEG_POSE,
            EntityDataValue::Rotations(rot),
        )
    }

    pub const fn armor_stand_right_leg_pose(rot: [f32; 3]) -> Self {
        Self::new(
            entity_data_idx::ARMOR_STAND_RIGHT_LEG_POSE,
            EntityDataValue::Rotations(rot),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionBlockChange {
    pub local_x: u8,
    pub local_y: u8,
    pub local_z: u8,
    pub block_state_id: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DifficultyWire {
    Peaceful = 0,
    Easy = 1,
    Normal = 2,
    Hard = 3,
}

impl DifficultyWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Peaceful),
            1 => Ok(Self::Easy),
            2 => Ok(Self::Normal),
            3 => Ok(Self::Hard),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum GameModeWire {
    Survival = 0,
    Creative = 1,
    Adventure = 2,
    Spectator = 3,
}

impl GameModeWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Survival),
            1 => Ok(Self::Creative),
            2 => Ok(Self::Adventure),
            3 => Ok(Self::Spectator),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CustomChatCompletionAction {
    Add = 0,
    Remove = 1,
    Set = 2,
}

impl CustomChatCompletionAction {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Add),
            1 => Ok(Self::Remove),
            2 => Ok(Self::Set),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum LookAnchor {
    Feet = 0,
    Eyes = 1,
}

impl LookAnchor {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Feet),
            1 => Ok(Self::Eyes),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SignTextSlotWire {
    Back = 0,
    Front = 1,
}

impl SignTextSlotWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Back),
            1 => Ok(Self::Front),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ChatVisibilityWire {
    Full = 0,
    System = 1,
    Hidden = 2,
}

impl ChatVisibilityWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Full),
            1 => Ok(Self::System),
            2 => Ok(Self::Hidden),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ParticleStatusWire {
    All = 0,
    Decreased = 1,
    Minimal = 2,
}

impl ParticleStatusWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::All),
            1 => Ok(Self::Decreased),
            2 => Ok(Self::Minimal),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CommandBlockModeWire {
    Sequence = 0,
    Auto = 1,
    Redstone = 2,
}

impl CommandBlockModeWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Sequence),
            1 => Ok(Self::Auto),
            2 => Ok(Self::Redstone),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StructureUpdateTypeWire {
    UpdateData = 0,
    SaveArea = 1,
    LoadArea = 2,
    ScanArea = 3,
}

impl StructureUpdateTypeWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::UpdateData),
            1 => Ok(Self::SaveArea),
            2 => Ok(Self::LoadArea),
            3 => Ok(Self::ScanArea),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StructureModeWire {
    Save = 0,
    Load = 1,
    Corner = 2,
    Data = 3,
}

impl StructureModeWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Save),
            1 => Ok(Self::Load),
            2 => Ok(Self::Corner),
            3 => Ok(Self::Data),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StructureMirrorWire {
    None = 0,
    LeftRight = 1,
    FrontBack = 2,
}

impl StructureMirrorWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::LeftRight),
            2 => Ok(Self::FrontBack),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StructureRotationWire {
    None = 0,
    Clockwise90 = 1,
    Clockwise180 = 2,
    Counterclockwise90 = 3,
}

impl StructureRotationWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::Clockwise90),
            2 => Ok(Self::Clockwise180),
            3 => Ok(Self::Counterclockwise90),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JigsawJointTypeWire {
    Rollable,
    Aligned,
}

impl JigsawJointTypeWire {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rollable => "rollable",
            Self::Aligned => "aligned",
        }
    }

    pub fn from_name(name: &str) -> Result<Self, MultiplayerPacketError> {
        match name {
            "rollable" => Ok(Self::Rollable),
            "aligned" => Ok(Self::Aligned),
            _ => Err(MultiplayerPacketError::InvalidEnum(-1)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TestBlockModeWire {
    Start = 0,
    Log = 1,
    Fail = 2,
    Accept = 3,
}

impl TestBlockModeWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Start),
            1 => Ok(Self::Log),
            2 => Ok(Self::Fail),
            3 => Ok(Self::Accept),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TestInstanceStatusWire {
    Cleared = 0,
    Running = 1,
    Finished = 2,
}

impl TestInstanceStatusWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Cleared),
            1 => Ok(Self::Running),
            2 => Ok(Self::Finished),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TestInstanceBlockActionWire {
    Init = 0,
    Query = 1,
    Set = 2,
    Reset = 3,
    Save = 4,
    Export = 5,
    Run = 6,
}

impl TestInstanceBlockActionWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Init),
            1 => Ok(Self::Query),
            2 => Ok(Self::Set),
            3 => Ok(Self::Reset),
            4 => Ok(Self::Save),
            5 => Ok(Self::Export),
            6 => Ok(Self::Run),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestInstanceDataWire {
    pub test: Option<String>,
    pub size: [i32; 3],
    pub rotation: StructureRotationWire,
    pub ignore_entities: bool,
    pub status: TestInstanceStatusWire,
    pub error_message: Option<NbtTextComponent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ResourcePackResultWire {
    SuccessfullyLoaded = 0,
    Declined = 1,
    FailedDownload = 2,
    Accepted = 3,
    Downloaded = 4,
    InvalidUrl = 5,
    FailedReload = 6,
    Discarded = 7,
}

impl ResourcePackResultWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::SuccessfullyLoaded),
            1 => Ok(Self::Declined),
            2 => Ok(Self::FailedDownload),
            3 => Ok(Self::Accepted),
            4 => Ok(Self::Downloaded),
            5 => Ok(Self::InvalidUrl),
            6 => Ok(Self::FailedReload),
            7 => Ok(Self::Discarded),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RecipeBookTypeWire {
    Crafting = 0,
    Furnace = 1,
    BlastFurnace = 2,
    Smoker = 3,
}

impl RecipeBookTypeWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Crafting),
            1 => Ok(Self::Furnace),
            2 => Ok(Self::BlastFurnace),
            3 => Ok(Self::Smoker),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeBookTypeSettingsWire {
    pub open: bool,
    pub filtering: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeBookSettingsWire {
    pub crafting: RecipeBookTypeSettingsWire,
    pub furnace: RecipeBookTypeSettingsWire,
    pub blast_furnace: RecipeBookTypeSettingsWire,
    pub smoker: RecipeBookTypeSettingsWire,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RecipeDisplayWire {
    CraftingShapeless {
        ingredients: Vec<SlotDisplayWire>,
        result: SlotDisplayWire,
        crafting_station: SlotDisplayWire,
    },
    CraftingShaped {
        width: i32,
        height: i32,
        ingredients: Vec<SlotDisplayWire>,
        result: SlotDisplayWire,
        crafting_station: SlotDisplayWire,
    },
    Furnace {
        ingredient: SlotDisplayWire,
        fuel: SlotDisplayWire,
        result: SlotDisplayWire,
        crafting_station: SlotDisplayWire,
        duration: i32,
        experience: f32,
    },
    Stonecutter {
        input: SlotDisplayWire,
        result: SlotDisplayWire,
        crafting_station: SlotDisplayWire,
    },
    Smithing {
        template: SlotDisplayWire,
        base: SlotDisplayWire,
        addition: SlotDisplayWire,
        result: SlotDisplayWire,
        crafting_station: SlotDisplayWire,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecipeDisplayEntryWire {
    pub id: i32,
    pub display: RecipeDisplayWire,
    pub group: Option<i32>,
    pub category_id: i32,
    pub crafting_requirements: Option<Vec<HolderSetWire>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecipeBookAddEntryWire {
    pub contents: RecipeDisplayEntryWire,
    pub flags: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AdvancementTypeWire {
    Task = 0,
    Challenge = 1,
    Goal = 2,
}

impl AdvancementTypeWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Task),
            1 => Ok(Self::Challenge),
            2 => Ok(Self::Goal),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AdvancementDisplayInfoWire {
    pub title: NbtTextComponent,
    pub description: NbtTextComponent,
    pub icon: VanillaItemStack,
    pub frame: AdvancementTypeWire,
    pub flags: i32,
    pub background: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AdvancementWire {
    pub parent: Option<String>,
    pub display: Option<AdvancementDisplayInfoWire>,
    pub requirements: Vec<Vec<String>>,
    pub sends_telemetry_event: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PositionedAdvancementWire {
    pub id: String,
    pub value: AdvancementWire,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSuggestionEntryWire {
    pub text: String,
    pub tooltip: Option<NbtTextComponent>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CommandArgumentParserWire {
    /// Parameterless `SingletonArgumentInfo` (`type_id` in `0..=61` excluding parameterized types).
    Singleton(i32),
    /// `1`: `brigadier:float`
    Float { min: Option<f32>, max: Option<f32> },
    /// `2`: `brigadier:double`
    Double { min: Option<f64>, max: Option<f64> },
    /// `3`: `brigadier:integer`
    Integer { min: Option<i32>, max: Option<i32> },
    /// `4`: `brigadier:long`
    Long { min: Option<i64>, max: Option<i64> },
    /// `5`: `brigadier:string` (`0=single_word, 1=quotable_phrase, 2=greedy_phrase`)
    String { mode: i32 },
    /// `6`: `minecraft:entity` (`bit 0 = single, bit 1 = players_only`)
    Entity { flags: u8 },
    /// `31`: `minecraft:score_holder` (`bit 0 = multiple`)
    ScoreHolder { flags: u8 },
    /// `43`: `minecraft:time`
    Time { min: i32 },
    /// `44..=48`: `resource_or_tag`, `resource_or_tag_key`, `resource`, `resource_key`, `resource_selector`
    Registry { type_id: i32, registry_key: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum CommandNodeStubWire {
    Root,
    Literal {
        name: String,
    },
    Argument {
        name: String,
        parser: CommandArgumentParserWire,
        suggestion_id: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommandNodeEntryWire {
    pub flags: u8,
    pub children: Vec<i32>,
    pub redirect: Option<i32>,
    pub stub: CommandNodeStubWire,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterMaskWire {
    PassThrough,
    FullyFiltered,
    PartiallyFiltered(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageSignaturePackedWire {
    Indexed(i32),
    Full(Box<[u8; 256]>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedMessageBodyPackedWire {
    pub content: String,
    pub timestamp_millis: i64,
    pub salt: i64,
    pub last_seen: Vec<MessageSignaturePackedWire>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ChatTypeParameterWire {
    Sender = 0,
    Target = 1,
    Content = 2,
}

impl ChatTypeParameterWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Sender),
            1 => Ok(Self::Target),
            2 => Ok(Self::Content),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTypeDecorationWire {
    pub translation_key: String,
    pub parameters: Vec<ChatTypeParameterWire>,
    pub style_nbt: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTypeWire {
    pub chat: ChatTypeDecorationWire,
    pub narration: ChatTypeDecorationWire,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatTypeHolderWire {
    Reference(i32),
    Direct(ChatTypeWire),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTypeBoundWire {
    pub chat_type: ChatTypeHolderWire,
    pub name: NbtTextComponent,
    pub target_name: Option<NbtTextComponent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NumberFormatWire {
    Blank,
    Styled { style_nbt: Vec<u8> },
    Fixed(NbtTextComponent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ObjectiveRenderTypeWire {
    Integer = 0,
    Hearts = 1,
}

impl ObjectiveRenderTypeWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Integer),
            1 => Ok(Self::Hearts),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectiveOperationWire {
    Add {
        display_name: NbtTextComponent,
        render_type: ObjectiveRenderTypeWire,
        number_format: Option<NumberFormatWire>,
    },
    Remove,
    Change {
        display_name: NbtTextComponent,
        render_type: ObjectiveRenderTypeWire,
        number_format: Option<NumberFormatWire>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TeamVisibilityWire {
    Always = 0,
    Never = 1,
    HideForOtherTeams = 2,
    HideForOwnTeam = 3,
}

impl TeamVisibilityWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Always),
            1 => Ok(Self::Never),
            2 => Ok(Self::HideForOtherTeams),
            3 => Ok(Self::HideForOwnTeam),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TeamCollisionRuleWire {
    Always = 0,
    Never = 1,
    PushOtherTeams = 2,
    PushOwnTeam = 3,
}

impl TeamCollisionRuleWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Always),
            1 => Ok(Self::Never),
            2 => Ok(Self::PushOtherTeams),
            3 => Ok(Self::PushOwnTeam),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamParametersWire {
    pub display_name: NbtTextComponent,
    pub player_prefix: NbtTextComponent,
    pub player_suffix: NbtTextComponent,
    pub name_tag_visibility: TeamVisibilityWire,
    pub collision_rule: TeamCollisionRuleWire,
    pub color: Option<u8>,
    pub options: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamOperationWire {
    Add {
        parameters: TeamParametersWire,
        players: Vec<String>,
    },
    Remove,
    Change {
        parameters: TeamParametersWire,
    },
    Join {
        players: Vec<String>,
    },
    Leave {
        players: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapDecorationWire {
    pub decoration_type_id: i32,
    pub x: i8,
    pub y: i8,
    pub rot: i8,
    pub name: Option<NbtTextComponent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPatchWire {
    pub start_x: u8,
    pub start_y: u8,
    pub width: u8,
    pub height: u8,
    pub map_colors: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MinecartStepWire {
    pub position: [f64; 3],
    pub movement: [f64; 3],
    pub y_rot: f32,
    pub x_rot: f32,
    pub weight: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionMoveRotationWire {
    pub position: [f64; 3],
    pub delta_movement: [f64; 3],
    pub y_rot: f32,
    pub x_rot: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TrackedWaypointOperationWire {
    Track = 0,
    Untrack = 1,
    Update = 2,
}

impl TrackedWaypointOperationWire {
    pub fn from_i32(value: i32) -> Result<Self, MultiplayerPacketError> {
        match value {
            0 => Ok(Self::Track),
            1 => Ok(Self::Untrack),
            2 => Ok(Self::Update),
            other => Err(MultiplayerPacketError::InvalidEnum(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackedWaypointIdWire {
    Uuid([u8; 16]),
    Name(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaypointIconWire {
    pub style: String,
    pub color: Option<[u8; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrackedWaypointKindWire {
    Empty,
    Vec3i([i32; 3]),
    Chunk { x: i32, z: i32 },
    Azimuth(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackedWaypointWire {
    pub identifier: TrackedWaypointIdWire,
    pub icon: WaypointIconWire,
    pub kind: TrackedWaypointKindWire,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerLinkKindWire {
    BuiltIn(i32),
    Custom(NbtTextComponent),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerLinkEntryWire {
    pub kind: ServerLinkKindWire,
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogHolderWire {
    Reference(i32),
    DirectNbt(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AttributeModifierWire {
    pub id: String,
    pub amount: f64,
    pub operation: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AttributeSnapshotWire {
    pub attribute_id: i32,
    pub base: f64,
    pub modifiers: Vec<AttributeModifierWire>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UntrustedSlotStackWire {
    pub item_id: i32,
    pub count: i32,
    pub added_components: Vec<(i32, Vec<u8>)>,
    pub removed_components: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeightmapEntryWire {
    pub heightmap_type: u8,
    pub data: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockEntityInfoWire {
    pub packed_xz: u8,
    pub y: i16,
    pub block_entity_type: i32,
    pub tag: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkBiomeDataWire {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub buffer: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebugPathNodeWire {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub walked_distance: f32,
    pub cost_malus: f32,
    pub closed: bool,
    pub path_type: i32,
    pub f: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebugPathWire {
    pub reached: bool,
    pub next_node_index: i32,
    pub target: [i32; 3],
    pub nodes: Vec<DebugPathNodeWire>,
    pub open_set: Vec<DebugPathNodeWire>,
    pub closed_set: Vec<DebugPathNodeWire>,
    pub target_nodes: Vec<DebugPathNodeWire>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugBoundingBoxWire {
    pub min: [i32; 3],
    pub max: [i32; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugStructurePieceWire {
    pub bounding_box: DebugBoundingBoxWire,
    pub is_start: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugStructureInfoWire {
    pub bounding_box: DebugBoundingBoxWire,
    pub pieces: Vec<DebugStructurePieceWire>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugGoalWire {
    pub priority: i32,
    pub is_running: bool,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DebugSubscriptionPayloadWire {
    Bees {
        hive_pos: Option<[i32; 3]>,
        flower_pos: Option<[i32; 3]>,
        travel_ticks: i32,
        blacklisted_hives: Vec<[i32; 3]>,
    },
    Brains {
        name: String,
        profession: String,
        xp: i32,
        health: f32,
        max_health: f32,
        inventory: String,
        wants_golem: bool,
        anger_level: i32,
        activities: Vec<String>,
        behaviors: Vec<String>,
        memories: Vec<String>,
        gossips: Vec<String>,
        pois: Vec<[i32; 3]>,
        potential_pois: Vec<[i32; 3]>,
    },
    Breezes {
        attack_target: Option<i32>,
        jump_target: Option<[i32; 3]>,
    },
    GoalSelectors(Vec<DebugGoalWire>),
    EntityPaths {
        path: DebugPathWire,
        max_node_distance: f32,
    },
    EntityBlockIntersections(u8),
    BeeHives {
        block_id: i32,
        occupant_count: i32,
        honey_level: i32,
        sedated: bool,
    },
    Pois {
        pos: [i32; 3],
        poi_type_id: i32,
        free_ticket_count: i32,
    },
    RedstoneWireOrientations(u8),
    VillageSections,
    Raids(Vec<[i32; 3]>),
    Structures(Vec<DebugStructureInfoWire>),
    GameEventListeners(i32),
    NeighborUpdates([i32; 3]),
    GameEvents {
        event_id: i32,
        pos: [f64; 3],
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebugSubscriptionUpdateWire {
    /// Subscription registry ID (`1..=15` in `DebugSubscriptions`).
    pub subscription_id: i32,
    pub value: Option<DebugSubscriptionPayloadWire>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebugSubscriptionEventWire {
    /// Subscription registry ID (`1..=15` in `DebugSubscriptions`).
    pub subscription_id: i32,
    pub value: DebugSubscriptionPayloadWire,
}

pub type AdvancementCriterionProgressWire = (String, Option<i64>);
pub type AdvancementProgressEntryWire = (String, Vec<AdvancementCriterionProgressWire>);
pub type RegistryTagEntryWire = (String, Vec<i32>);
pub type RegistryTagSetWire = (String, Vec<RegistryTagEntryWire>);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionStepWire {
    pub position: [f64; 3],
    pub tick_offset: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VecDeltaStepWire {
    pub delta: [i16; 3],
    pub ticks: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldClockUpdate {
    pub clock_id: i32,
    pub total_ticks: i64,
    pub partial_tick: f32,
    pub rate: f32,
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
    /// `0x23`: `ClientboundEntityPositionSyncPacket` (Stepped `PositionPath`)
    EntityPositionSyncStepped {
        entity_id: i32,
        steps: Vec<PositionStepWire>,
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
    /// `0x36`: `ClientboundMoveEntityPacket.Pos` (Stepped `VecDelta`)
    MoveEntityPosStepped {
        entity_id: i32,
        steps: Vec<VecDeltaStepWire>,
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
    /// `0x37`: `ClientboundMoveEntityPacket.PosRot` (Stepped `VecDelta`)
    MoveEntityPosRotStepped {
        entity_id: i32,
        steps: Vec<VecDeltaStepWire>,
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
    /// `0x73`: `ClientboundSetTimePacket` (convenience single `minecraft:overworld` clock `id = 0`)
    SetTime {
        game_time: i64,
        overworld_ticks: i64,
        partial_tick: f32,
        rate: f32,
    },
    /// `0x73`: `ClientboundSetTimePacket` (arbitrary `WorldClock` entries map)
    SetTimeClocks {
        game_time: i64,
        clock_updates: Vec<WorldClockUpdate>,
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
    /// `0x05`: `ClientboundBlockDestructionPacket`
    BlockDestruction {
        breaker_id: i32,
        pos: [i32; 3],
        progress: u8,
    },
    /// `0x06`: `ClientboundBlockEntityDataPacket`
    BlockEntityData {
        pos: [i32; 3],
        block_entity_type: i32,
        nbt: Vec<u8>,
    },
    /// `0x07`: `ClientboundBlockEventPacket`
    BlockEvent {
        pos: [i32; 3],
        action_id: u8,
        action_param: u8,
        block_id: i32,
    },
    /// `0x09`: `ClientboundBossEventPacket`
    BossEvent {
        uuid: [u8; 16],
        operation: BossEventOperation,
    },
    /// `0x22`: `ClientboundEntityEventPacket`
    EntityEvent { entity_id: i32, event_id: i8 },
    /// `0x24`: `ClientboundExplodePacket`
    Explode {
        center: [f64; 3],
        radius: f32,
        block_count: i32,
        player_knockback: Option<[f64; 3]>,
        explosion_particle: ParticleData,
        explosion_sound: SoundHolder,
        block_particles: Vec<ExplosionParticleEntry>,
        play_sound: bool,
    },
    /// `0x27`: `ClientboundGameEventPacket`
    GameEvent { event_id: u8, param: f32 },
    /// `0x2f`: `ClientboundLevelEventPacket`
    LevelEvent {
        event_id: i32,
        pos: [i32; 3],
        data: i32,
        global_event: bool,
    },
    /// `0x30`: `ClientboundLevelParticlesPacket`
    LevelParticles {
        particle: ParticleData,
        override_limiter: bool,
        always_show: bool,
        position: [f64; 3],
        offset: [f32; 3],
        max_speed: [f32; 3],
        count: i32,
        randomization: ParticleRandomization,
    },
    /// `0x35`: `ClientboundMerchantOffersPacket`
    MerchantOffers {
        container_id: i32,
        offers: Vec<MerchantOfferWire>,
        villager_level: i32,
        villager_xp: i32,
        show_progress: bool,
        can_restock: bool,
    },
    /// `0x3a`: `ClientboundMoveVehiclePacket`
    MoveVehicle {
        position: [f64; 3],
        y_rot: f32,
        x_rot: f32,
    },
    /// `0x4f`: `ClientboundRemoveMobEffectPacket`
    RemoveMobEffect { entity_id: i32, effect_id: i32 },
    /// `0x56`: `ClientboundSectionBlocksUpdatePacket`
    SectionBlocksUpdate {
        section: [i32; 3],
        changes: Vec<SectionBlockChange>,
    },
    /// `0x63`: `ClientboundSetDefaultSpawnPositionPacket`
    SetDefaultSpawnPosition {
        dimension_key: String,
        pos: [i32; 3],
        yaw: f32,
        pitch: f32,
    },
    /// `0x65`: `ClientboundSetEntityDataPacket`
    SetEntityData {
        entity_id: i32,
        entries: Vec<EntityDataEntry>,
    },
    /// `0x69`: `ClientboundSetExperiencePacket`
    SetExperience {
        progress: f32,
        level: i32,
        total_experience: i32,
    },
    /// `0x6d`: `ClientboundSetPassengersPacket`
    SetPassengers {
        vehicle_id: i32,
        passengers: Vec<i32>,
    },
    /// `0x77`: `ClientboundSoundPacket`
    Sound {
        sound: SoundHolder,
        source: SoundSource,
        x_scaled_8: i32,
        y_scaled_8: i32,
        z_scaled_8: i32,
        volume: f32,
        pitch: f32,
        seed: i64,
    },
    /// `0x7f`: `ClientboundTakeItemEntityPacket`
    TakeItemEntity {
        item_entity_id: i32,
        collector_id: i32,
        amount: i32,
    },
    /// `0x87`: `ClientboundUpdateMobEffectPacket`
    UpdateMobEffect {
        entity_id: i32,
        effect_id: i32,
        amplifier: i32,
        duration_ticks: i32,
        flags: u8,
    },
    /// `0x88`: `ClientboundUpdateRecipesPacket`
    UpdateRecipes {
        item_sets: Vec<(String, Vec<i32>)>,
        stonecutter_recipes: Vec<(HolderSetWire, SlotDisplayWire)>,
    },
    /// `0x00`: `ClientboundBundlePacket` (delimiter marker)
    BundleDelimiter,
    /// `0x03`: `ClientboundAwardStatsPacket` (`(stat_type, stat_value, count)`)
    AwardStats { stats: Vec<(i32, i32, i32)> },
    /// `0x04`: `ClientboundBlockChangedAckPacket`
    BlockChangedAck { sequence: i32 },
    /// `0x0a`: `ClientboundChangeDifficultyPacket`
    ChangeDifficulty {
        difficulty: DifficultyWire,
        locked: bool,
    },
    /// `0x0b`: `ClientboundChunkBatchFinishedPacket`
    ChunkBatchFinished { batch_size: i32 },
    /// `0x0c`: `ClientboundChunkBatchStartPacket`
    ChunkBatchStart,
    /// `0x0d`: `ClientboundChunksBiomesPacket`
    ChunksBiomes { chunks: Vec<ChunkBiomeDataWire> },
    /// `0x0e`: `ClientboundClearTitlesPacket`
    ClearTitles { reset_times: bool },
    /// `0x0f`: `ClientboundCommandSuggestionsPacket`
    CommandSuggestions {
        id: i32,
        start: i32,
        length: i32,
        suggestions: Vec<CommandSuggestionEntryWire>,
    },
    /// `0x10`: `ClientboundCommandsPacket`
    Commands {
        entries: Vec<CommandNodeEntryWire>,
        root_index: i32,
    },
    /// `0x15`: `ClientboundCookieRequestPacket`
    CookieRequest { key: String },
    /// `0x16`: `ClientboundCooldownPacket`
    Cooldown {
        cooldown_group: String,
        duration: i32,
    },
    /// `0x17`: `ClientboundCustomChatCompletionsPacket`
    CustomChatCompletions {
        action: CustomChatCompletionAction,
        entries: Vec<String>,
    },
    /// `0x18`: `ClientboundCustomPayloadPacket`
    CustomPayload { channel: String, data: Vec<u8> },
    /// `0x1a`: `ClientboundDebugBlockValuePacket`
    DebugBlockValue {
        pos: [i32; 3],
        update: DebugSubscriptionUpdateWire,
    },
    /// `0x1b`: `ClientboundDebugChunkValuePacket`
    DebugChunkValue {
        chunk_x: i32,
        chunk_z: i32,
        update: DebugSubscriptionUpdateWire,
    },
    /// `0x1c`: `ClientboundDebugEntityValuePacket`
    DebugEntityValue {
        entity_id: i32,
        update: DebugSubscriptionUpdateWire,
    },
    /// `0x1d`: `ClientboundDebugEventPacket`
    DebugEvent { event: DebugSubscriptionEventWire },
    /// `0x1e`: `ClientboundDebugSamplePacket`
    DebugSample { sample: Vec<i64>, sample_type: i32 },
    /// `0x1f`: `ClientboundDeleteChatPacket`
    DeleteChat {
        signature: MessageSignaturePackedWire,
    },
    /// `0x20`: `ClientboundDisconnectPacket`
    Disconnect { reason: NbtTextComponent },
    /// `0x21`: `ClientboundDisguisedChatPacket`
    DisguisedChat {
        message: NbtTextComponent,
        chat_type: ChatTypeBoundWire,
    },
    /// `0x25`: `ClientboundAddTransientBlockPacket`
    AddTransientBlock { pos: [i32; 3], block_state_id: i32 },
    /// `0x26`: `ClientboundForgetLevelChunkPacket`
    ForgetLevelChunk { chunk_x: i32, chunk_z: i32 },
    /// `0x28`: `ClientboundGameRuleValuesPacket`
    GameRuleValues { values: Vec<(String, String)> },
    /// `0x29`: `ClientboundGameTestHighlightPosPacket`
    GameTestHighlightPos {
        absolute_pos: [i32; 3],
        relative_pos: [i32; 3],
    },
    /// `0x2a`: `ClientboundMountScreenOpenPacket`
    MountScreenOpen {
        container_id: i32,
        inventory_columns: i32,
        entity_id: i32,
    },
    /// `0x2c`: `ClientboundInitializeBorderPacket`
    InitializeBorder {
        center_x: f64,
        center_z: f64,
        old_size: f64,
        new_size: f64,
        lerp_time: i64,
        new_absolute_max_size: i32,
        warning_blocks: i32,
        warning_time: i32,
    },
    /// `0x2d`: `ClientboundKeepAlivePacket`
    KeepAlive { id: i64 },
    /// `0x2e`: `ClientboundLevelChunkWithLightPacket`
    LevelChunkWithLight {
        chunk_x: i32,
        chunk_z: i32,
        heightmaps: Vec<HeightmapEntryWire>,
        chunk_buffer: Vec<u8>,
        block_entities: Vec<BlockEntityInfoWire>,
        sky_y_mask: u32,
        block_y_mask: u32,
        empty_sky_y_mask: u32,
        empty_block_y_mask: u32,
        sky_updates: Vec<Vec<u8>>,
        block_updates: Vec<Vec<u8>>,
    },
    /// `0x32`: `ClientboundLoginPacket`
    Login {
        player_id: i32,
        hardcore: bool,
        levels: Vec<String>,
        max_players: i32,
        chunk_radius: i32,
        simulation_distance: i32,
        reduced_debug_info: bool,
        show_death_screen: bool,
        do_limited_crafting: bool,
        common_spawn_info: RespawnInfo,
        online_mode: bool,
        enforces_secure_chat: bool,
    },
    /// `0x33`: `ClientboundLowDiskSpaceWarningPacket`
    LowDiskSpaceWarning,
    /// `0x34`: `ClientboundMapItemDataPacket`
    MapItemData {
        map_id: i32,
        scale: i8,
        locked: bool,
        decorations: Option<Vec<MapDecorationWire>>,
        color_patch: Option<MapPatchWire>,
    },
    /// `0x38`: `ClientboundMoveMinecartPacket`
    MoveMinecartAlongTrack {
        entity_id: i32,
        lerp_steps: Vec<MinecartStepWire>,
    },
    /// `0x3b`: `ClientboundOpenBookPacket`
    OpenBook { hand: Hand },
    /// `0x3d`: `ClientboundOpenSignEditorPacket`
    OpenSignEditor {
        pos: [i32; 3],
        slot: SignTextSlotWire,
    },
    /// `0x3e`: `ClientboundPingPacket`
    Ping { id: i32 },
    /// `0x3f`: `ClientboundPongResponsePacket`
    PongResponse { time: i64 },
    /// `0x40`: `ClientboundPlaceGhostRecipePacket`
    PlaceGhostRecipe {
        container_id: i32,
        recipe_display: RecipeDisplayWire,
    },
    /// `0x41`: `ClientboundPlayerAbilitiesPacket`
    PlayerAbilities {
        invulnerable: bool,
        flying: bool,
        can_fly: bool,
        instabuild: bool,
        flying_speed: f32,
        walking_speed: f32,
    },
    /// `0x42`: `ClientboundPlayerChatPacket`
    PlayerChat {
        global_index: i32,
        sender: [u8; 16],
        index: i32,
        signature: Option<Box<[u8; 256]>>,
        body: SignedMessageBodyPackedWire,
        unsigned_content: Option<NbtTextComponent>,
        filter_mask: FilterMaskWire,
        chat_type: ChatTypeBoundWire,
    },
    /// `0x43`: `ClientboundPlayerCombatEndPacket`
    PlayerCombatEnd { duration: i32 },
    /// `0x44`: `ClientboundPlayerCombatEnterPacket`
    PlayerCombatEnter,
    /// `0x45`: `ClientboundPlayerCombatKillPacket`
    PlayerCombatKill {
        player_id: i32,
        message: NbtTextComponent,
    },
    /// `0x48`: `ClientboundPlayerLookAtPacket`
    PlayerLookAt {
        from_anchor: LookAnchor,
        target: [f64; 3],
        at_entity: Option<(i32, LookAnchor)>,
    },
    /// `0x49`: `ClientboundPlayerPositionPacket`
    PlayerPosition {
        id: i32,
        change: PositionMoveRotationWire,
        relatives: u32,
    },
    /// `0x4a`: `ClientboundPlayerRotationPacket`
    PlayerRotation {
        y_rot: f32,
        relative_y: bool,
        x_rot: f32,
        relative_x: bool,
    },
    /// `0x4b`: `ClientboundRecipeBookAddPacket`
    RecipeBookAdd {
        entries: Vec<RecipeBookAddEntryWire>,
        replace: bool,
    },
    /// `0x4c`: `ClientboundRecipeBookRemovePacket`
    RecipeBookRemove { recipes: Vec<i32> },
    /// `0x4d`: `ClientboundRecipeBookSettingsPacket`
    RecipeBookSettings(RecipeBookSettingsWire),
    /// `0x50`: `ClientboundResetScorePacket`
    ResetScore {
        owner: String,
        objective_name: Option<String>,
    },
    /// `0x51`: `ClientboundResourcePackPopPacket`
    ResourcePackPop { id: Option<[u8; 16]> },
    /// `0x52`: `ClientboundResourcePackPushPacket`
    ResourcePackPush {
        id: [u8; 16],
        url: String,
        hash: String,
        required: bool,
        prompt: Option<NbtTextComponent>,
    },
    /// `0x53`: `ClientboundPostEffectsPacket`
    PostEffects { post_effects: Vec<String> },
    /// `0x57`: `ClientboundSelectAdvancementsTabPacket`
    SelectAdvancementsTab { tab: Option<String> },
    /// `0x58`: `ClientboundServerDataPacket`
    ServerData {
        motd: NbtTextComponent,
        icon_bytes: Option<Vec<u8>>,
    },
    /// `0x59`: `ClientboundSetActionBarTextPacket`
    SetActionBarText { text: NbtTextComponent },
    /// `0x5a`: `ClientboundSetBorderCenterPacket`
    SetBorderCenter {
        new_center_x: f64,
        new_center_z: f64,
    },
    /// `0x5b`: `ClientboundSetBorderLerpSizePacket`
    SetBorderLerpSize {
        old_size: f64,
        new_size: f64,
        lerp_time: i64,
    },
    /// `0x5c`: `ClientboundSetBorderSizePacket`
    SetBorderSize { size: f64 },
    /// `0x5d`: `ClientboundSetBorderWarningDelayPacket`
    SetBorderWarningDelay { warning_delay: i32 },
    /// `0x5e`: `ClientboundSetBorderWarningDistancePacket`
    SetBorderWarningDistance { warning_blocks: i32 },
    /// `0x5f`: `ClientboundSetCameraPacket`
    SetCamera { camera_id: i32 },
    /// `0x60`: `ClientboundSetChunkCacheCenterPacket`
    SetChunkCacheCenter { x: i32, z: i32 },
    /// `0x61`: `ClientboundSetChunkCacheRadiusPacket`
    SetChunkCacheRadius { radius: i32 },
    /// `0x62`: `ClientboundSetCursorItemPacket`
    SetCursorItem { contents: Option<SlotItemStack> },
    /// `0x64`: `ClientboundSetDisplayObjectivePacket`
    SetDisplayObjective { slot: i32, objective_name: String },
    /// `0x66`: `ClientboundSetEntityLinkPacket`
    SetEntityLink { source_id: i32, dest_id: i32 },
    /// `0x6b`: `ClientboundSetHeldSlotPacket`
    SetHeldSlot { slot: i32 },
    /// `0x6c`: `ClientboundSetObjectivePacket`
    SetObjective {
        objective_name: String,
        operation: ObjectiveOperationWire,
    },
    /// `0x6e`: `ClientboundSetPlayerInventoryPacket`
    SetPlayerInventory {
        slot: i32,
        contents: Option<SlotItemStack>,
    },
    /// `0x6f`: `ClientboundSetPlayerTeamPacket`
    SetPlayerTeam {
        name: String,
        operation: TeamOperationWire,
    },
    /// `0x70`: `ClientboundSetScorePacket`
    SetScore {
        owner: String,
        objective_name: String,
        score: i32,
        display: Option<NbtTextComponent>,
        number_format: Option<NumberFormatWire>,
    },
    /// `0x71`: `ClientboundSetSimulationDistancePacket`
    SetSimulationDistance { simulation_distance: i32 },
    /// `0x72`: `ClientboundSetSubtitleTextPacket`
    SetSubtitleText { text: NbtTextComponent },
    /// `0x74`: `ClientboundSetTitleTextPacket`
    SetTitleText { text: NbtTextComponent },
    /// `0x75`: `ClientboundSetTitlesAnimationPacket`
    SetTitlesAnimation {
        fade_in: i32,
        stay: i32,
        fade_out: i32,
    },
    /// `0x76`: `ClientboundSoundEntityPacket`
    SoundEntity {
        sound: SoundHolder,
        source: SoundSource,
        entity_id: i32,
        volume: f32,
        pitch: f32,
        seed: i64,
    },
    /// `0x78`: `ClientboundStartConfigurationPacket`
    StartConfiguration,
    /// `0x79`: `ClientboundStopSoundPacket`
    StopSound {
        source: Option<SoundSource>,
        name: Option<String>,
    },
    /// `0x7a`: `ClientboundStoreCookiePacket`
    StoreCookie { key: String, payload: Vec<u8> },
    /// `0x7d`: `ClientboundTabListPacket`
    TabList {
        header: NbtTextComponent,
        footer: NbtTextComponent,
    },
    /// `0x7e`: `ClientboundTagQueryPacket`
    TagQuery {
        transaction_id: i32,
        tag: Option<Vec<u8>>,
    },
    /// `0x80`: `ClientboundTeleportEntityPacket`
    TeleportEntity {
        entity_id: i32,
        change: PositionMoveRotationWire,
        relatives: u32,
        on_ground: bool,
    },
    /// `0x81`: `ClientboundTestInstanceBlockStatus`
    TestInstanceBlockStatus {
        status: NbtTextComponent,
        size: Option<[i32; 3]>,
    },
    /// `0x82`: `ClientboundTickingStatePacket`
    TickingState { tick_rate: f32, is_frozen: bool },
    /// `0x83`: `ClientboundTickingStepPacket`
    TickingStep { tick_steps: i32 },
    /// `0x84`: `ClientboundTransferPacket`
    Transfer { host: String, port: i32 },
    /// `0x85`: `ClientboundUpdateAdvancementsPacket`
    UpdateAdvancements {
        should_reset: bool,
        added: Vec<PositionedAdvancementWire>,
        removed: Vec<String>,
        progress: Vec<AdvancementProgressEntryWire>,
        show_advancements: bool,
    },
    /// `0x86`: `ClientboundUpdateAttributesPacket`
    UpdateAttributes {
        entity_id: i32,
        attributes: Vec<AttributeSnapshotWire>,
    },
    /// `0x89`: `ClientboundUpdateTagsPacket`
    UpdateTags { registries: Vec<RegistryTagSetWire> },
    /// `0x8a`: `ClientboundProjectilePowerPacket`
    ProjectilePower {
        entity_id: i32,
        acceleration_power: f64,
    },
    /// `0x8b`: `ClientboundCustomReportDetailsPacket`
    CustomReportDetails { details: Vec<(String, String)> },
    /// `0x8c`: `ClientboundServerLinksPacket`
    ServerLinks { links: Vec<ServerLinkEntryWire> },
    /// `0x8d`: `ClientboundTrackedWaypointPacket`
    Waypoint {
        operation: TrackedWaypointOperationWire,
        waypoint: TrackedWaypointWire,
    },
    /// `0x8e`: `ClientboundClearDialogPacket`
    ClearDialog,
    /// `0x8f`: `ClientboundShowDialogPacket`
    ShowDialog { dialog: DialogHolderWire },
}

impl ClientboundMultiplayer {
    pub const fn id(&self) -> i32 {
        match self {
            Self::PlayerInfoUpdate { .. } => CLIENTBOUND_PLAYER_INFO_UPDATE_ID,
            Self::PlayerInfoRemove(_) => CLIENTBOUND_PLAYER_INFO_REMOVE_ID,
            Self::AddEntity { .. } => CLIENTBOUND_ADD_ENTITY_ID,
            Self::RemoveEntities(_) => CLIENTBOUND_REMOVE_ENTITIES_ID,
            Self::EntityPositionSync { .. } | Self::EntityPositionSyncStepped { .. } => {
                CLIENTBOUND_ENTITY_POSITION_SYNC_ID
            }
            Self::MoveEntityPos { .. } | Self::MoveEntityPosStepped { .. } => {
                CLIENTBOUND_MOVE_ENTITY_POS_ID
            }
            Self::MoveEntityPosRot { .. } | Self::MoveEntityPosRotStepped { .. } => {
                CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID
            }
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
            Self::SetTime { .. } | Self::SetTimeClocks { .. } => CLIENTBOUND_SET_TIME_ID,
            Self::LightUpdate { .. } => CLIENTBOUND_LIGHT_UPDATE_ID,
            Self::OpenScreen { .. } => CLIENTBOUND_OPEN_SCREEN_ID,
            Self::ContainerSetData { .. } => CLIENTBOUND_CONTAINER_SET_DATA_ID,
            Self::ContainerSetContent { .. } => CLIENTBOUND_CONTAINER_SET_CONTENT_ID,
            Self::ContainerSetSlot { .. } => CLIENTBOUND_CONTAINER_SET_SLOT_ID,
            Self::ContainerClose { .. } => CLIENTBOUND_CONTAINER_CLOSE_ID,
            Self::SystemChat { .. } => CLIENTBOUND_SYSTEM_CHAT_ID,
            Self::BlockDestruction { .. } => CLIENTBOUND_BLOCK_DESTRUCTION_ID,
            Self::BlockEntityData { .. } => CLIENTBOUND_BLOCK_ENTITY_DATA_ID,
            Self::BlockEvent { .. } => CLIENTBOUND_BLOCK_EVENT_ID,
            Self::BossEvent { .. } => CLIENTBOUND_BOSS_EVENT_ID,
            Self::EntityEvent { .. } => CLIENTBOUND_ENTITY_EVENT_ID,
            Self::Explode { .. } => CLIENTBOUND_EXPLODE_ID,
            Self::GameEvent { .. } => CLIENTBOUND_GAME_EVENT_ID,
            Self::LevelEvent { .. } => CLIENTBOUND_LEVEL_EVENT_ID,
            Self::LevelParticles { .. } => CLIENTBOUND_LEVEL_PARTICLES_ID,
            Self::MerchantOffers { .. } => CLIENTBOUND_MERCHANT_OFFERS_ID,
            Self::MoveVehicle { .. } => CLIENTBOUND_MOVE_VEHICLE_ID,
            Self::RemoveMobEffect { .. } => CLIENTBOUND_REMOVE_MOB_EFFECT_ID,
            Self::SectionBlocksUpdate { .. } => CLIENTBOUND_SECTION_BLOCKS_UPDATE_ID,
            Self::SetDefaultSpawnPosition { .. } => CLIENTBOUND_SET_DEFAULT_SPAWN_POSITION_ID,
            Self::SetEntityData { .. } => CLIENTBOUND_SET_ENTITY_DATA_ID,
            Self::SetExperience { .. } => CLIENTBOUND_SET_EXPERIENCE_ID,
            Self::SetPassengers { .. } => CLIENTBOUND_SET_PASSENGERS_ID,
            Self::Sound { .. } => CLIENTBOUND_SOUND_ID,
            Self::TakeItemEntity { .. } => CLIENTBOUND_TAKE_ITEM_ENTITY_ID,
            Self::UpdateMobEffect { .. } => CLIENTBOUND_UPDATE_MOB_EFFECT_ID,
            Self::UpdateRecipes { .. } => CLIENTBOUND_UPDATE_RECIPES_ID,
            Self::BundleDelimiter => CLIENTBOUND_BUNDLE_ID,
            Self::AwardStats { .. } => CLIENTBOUND_AWARD_STATS_ID,
            Self::BlockChangedAck { .. } => CLIENTBOUND_BLOCK_CHANGED_ACK_ID,
            Self::ChangeDifficulty { .. } => CLIENTBOUND_CHANGE_DIFFICULTY_ID,
            Self::ChunkBatchFinished { .. } => CLIENTBOUND_CHUNK_BATCH_FINISHED_ID,
            Self::ChunkBatchStart => CLIENTBOUND_CHUNK_BATCH_START_ID,
            Self::ChunksBiomes { .. } => CLIENTBOUND_CHUNKS_BIOMES_ID,
            Self::ClearTitles { .. } => CLIENTBOUND_CLEAR_TITLES_ID,
            Self::CommandSuggestions { .. } => CLIENTBOUND_COMMAND_SUGGESTIONS_ID,
            Self::Commands { .. } => CLIENTBOUND_COMMANDS_ID,
            Self::CookieRequest { .. } => CLIENTBOUND_COOKIE_REQUEST_ID,
            Self::Cooldown { .. } => CLIENTBOUND_COOLDOWN_ID,
            Self::CustomChatCompletions { .. } => CLIENTBOUND_CUSTOM_CHAT_COMPLETIONS_ID,
            Self::CustomPayload { .. } => CLIENTBOUND_CUSTOM_PAYLOAD_ID,
            Self::DebugBlockValue { .. } => CLIENTBOUND_DEBUG_BLOCK_VALUE_ID,
            Self::DebugChunkValue { .. } => CLIENTBOUND_DEBUG_CHUNK_VALUE_ID,
            Self::DebugEntityValue { .. } => CLIENTBOUND_DEBUG_ENTITY_VALUE_ID,
            Self::DebugEvent { .. } => CLIENTBOUND_DEBUG_EVENT_ID,
            Self::DebugSample { .. } => CLIENTBOUND_DEBUG_SAMPLE_ID,
            Self::DeleteChat { .. } => CLIENTBOUND_DELETE_CHAT_ID,
            Self::Disconnect { .. } => CLIENTBOUND_DISCONNECT_ID,
            Self::DisguisedChat { .. } => CLIENTBOUND_DISGUISED_CHAT_ID,
            Self::AddTransientBlock { .. } => CLIENTBOUND_ADD_TRANSIENT_BLOCK_ID,
            Self::ForgetLevelChunk { .. } => CLIENTBOUND_FORGET_LEVEL_CHUNK_ID,
            Self::GameRuleValues { .. } => CLIENTBOUND_GAME_RULE_VALUES_ID,
            Self::GameTestHighlightPos { .. } => CLIENTBOUND_GAME_TEST_HIGHLIGHT_POS_ID,
            Self::MountScreenOpen { .. } => CLIENTBOUND_MOUNT_SCREEN_OPEN_ID,
            Self::InitializeBorder { .. } => CLIENTBOUND_INITIALIZE_BORDER_ID,
            Self::KeepAlive { .. } => CLIENTBOUND_KEEP_ALIVE_ID,
            Self::LevelChunkWithLight { .. } => CLIENTBOUND_LEVEL_CHUNK_WITH_LIGHT_ID,
            Self::Login { .. } => CLIENTBOUND_LOGIN_ID,
            Self::LowDiskSpaceWarning => CLIENTBOUND_LOW_DISK_SPACE_WARNING_ID,
            Self::MapItemData { .. } => CLIENTBOUND_MAP_ITEM_DATA_ID,
            Self::MoveMinecartAlongTrack { .. } => CLIENTBOUND_MOVE_MINECART_ALONG_TRACK_ID,
            Self::OpenBook { .. } => CLIENTBOUND_OPEN_BOOK_ID,
            Self::OpenSignEditor { .. } => CLIENTBOUND_OPEN_SIGN_EDITOR_ID,
            Self::Ping { .. } => CLIENTBOUND_PING_ID,
            Self::PongResponse { .. } => CLIENTBOUND_PONG_RESPONSE_ID,
            Self::PlaceGhostRecipe { .. } => CLIENTBOUND_PLACE_GHOST_RECIPE_ID,
            Self::PlayerAbilities { .. } => CLIENTBOUND_PLAYER_ABILITIES_ID,
            Self::PlayerChat { .. } => CLIENTBOUND_PLAYER_CHAT_ID,
            Self::PlayerCombatEnd { .. } => CLIENTBOUND_PLAYER_COMBAT_END_ID,
            Self::PlayerCombatEnter => CLIENTBOUND_PLAYER_COMBAT_ENTER_ID,
            Self::PlayerCombatKill { .. } => CLIENTBOUND_PLAYER_COMBAT_KILL_ID,
            Self::PlayerLookAt { .. } => CLIENTBOUND_PLAYER_LOOK_AT_ID,
            Self::PlayerPosition { .. } => CLIENTBOUND_PLAYER_POSITION_ID,
            Self::PlayerRotation { .. } => CLIENTBOUND_PLAYER_ROTATION_ID,
            Self::RecipeBookAdd { .. } => CLIENTBOUND_RECIPE_BOOK_ADD_ID,
            Self::RecipeBookRemove { .. } => CLIENTBOUND_RECIPE_BOOK_REMOVE_ID,
            Self::RecipeBookSettings(_) => CLIENTBOUND_RECIPE_BOOK_SETTINGS_ID,
            Self::ResetScore { .. } => CLIENTBOUND_RESET_SCORE_ID,
            Self::ResourcePackPop { .. } => CLIENTBOUND_RESOURCE_PACK_POP_ID,
            Self::ResourcePackPush { .. } => CLIENTBOUND_RESOURCE_PACK_PUSH_ID,
            Self::PostEffects { .. } => CLIENTBOUND_POST_EFFECTS_ID,
            Self::SelectAdvancementsTab { .. } => CLIENTBOUND_SELECT_ADVANCEMENTS_TAB_ID,
            Self::ServerData { .. } => CLIENTBOUND_SERVER_DATA_ID,
            Self::SetActionBarText { .. } => CLIENTBOUND_SET_ACTION_BAR_TEXT_ID,
            Self::SetBorderCenter { .. } => CLIENTBOUND_SET_BORDER_CENTER_ID,
            Self::SetBorderLerpSize { .. } => CLIENTBOUND_SET_BORDER_LERP_SIZE_ID,
            Self::SetBorderSize { .. } => CLIENTBOUND_SET_BORDER_SIZE_ID,
            Self::SetBorderWarningDelay { .. } => CLIENTBOUND_SET_BORDER_WARNING_DELAY_ID,
            Self::SetBorderWarningDistance { .. } => CLIENTBOUND_SET_BORDER_WARNING_DISTANCE_ID,
            Self::SetCamera { .. } => CLIENTBOUND_SET_CAMERA_ID,
            Self::SetChunkCacheCenter { .. } => CLIENTBOUND_SET_CHUNK_CACHE_CENTER_ID,
            Self::SetChunkCacheRadius { .. } => CLIENTBOUND_SET_CHUNK_CACHE_RADIUS_ID,
            Self::SetCursorItem { .. } => CLIENTBOUND_SET_CURSOR_ITEM_ID,
            Self::SetDisplayObjective { .. } => CLIENTBOUND_SET_DISPLAY_OBJECTIVE_ID,
            Self::SetEntityLink { .. } => CLIENTBOUND_SET_ENTITY_LINK_ID,
            Self::SetHeldSlot { .. } => CLIENTBOUND_SET_HELD_SLOT_ID,
            Self::SetObjective { .. } => CLIENTBOUND_SET_OBJECTIVE_ID,
            Self::SetPlayerInventory { .. } => CLIENTBOUND_SET_PLAYER_INVENTORY_ID,
            Self::SetPlayerTeam { .. } => CLIENTBOUND_SET_PLAYER_TEAM_ID,
            Self::SetScore { .. } => CLIENTBOUND_SET_SCORE_ID,
            Self::SetSimulationDistance { .. } => CLIENTBOUND_SET_SIMULATION_DISTANCE_ID,
            Self::SetSubtitleText { .. } => CLIENTBOUND_SET_SUBTITLE_TEXT_ID,
            Self::SetTitleText { .. } => CLIENTBOUND_SET_TITLE_TEXT_ID,
            Self::SetTitlesAnimation { .. } => CLIENTBOUND_SET_TITLES_ANIMATION_ID,
            Self::SoundEntity { .. } => CLIENTBOUND_SOUND_ENTITY_ID,
            Self::StartConfiguration => CLIENTBOUND_START_CONFIGURATION_ID,
            Self::StopSound { .. } => CLIENTBOUND_STOP_SOUND_ID,
            Self::StoreCookie { .. } => CLIENTBOUND_STORE_COOKIE_ID,
            Self::TabList { .. } => CLIENTBOUND_TAB_LIST_ID,
            Self::TagQuery { .. } => CLIENTBOUND_TAG_QUERY_ID,
            Self::TeleportEntity { .. } => CLIENTBOUND_TELEPORT_ENTITY_ID,
            Self::TestInstanceBlockStatus { .. } => CLIENTBOUND_TEST_INSTANCE_BLOCK_STATUS_ID,
            Self::TickingState { .. } => CLIENTBOUND_TICKING_STATE_ID,
            Self::TickingStep { .. } => CLIENTBOUND_TICKING_STEP_ID,
            Self::Transfer { .. } => CLIENTBOUND_TRANSFER_ID,
            Self::UpdateAdvancements { .. } => CLIENTBOUND_UPDATE_ADVANCEMENTS_ID,
            Self::UpdateAttributes { .. } => CLIENTBOUND_UPDATE_ATTRIBUTES_ID,
            Self::UpdateTags { .. } => CLIENTBOUND_UPDATE_TAGS_ID,
            Self::ProjectilePower { .. } => CLIENTBOUND_PROJECTILE_POWER_ID,
            Self::CustomReportDetails { .. } => CLIENTBOUND_CUSTOM_REPORT_DETAILS_ID,
            Self::ServerLinks { .. } => CLIENTBOUND_SERVER_LINKS_ID,
            Self::Waypoint { .. } => CLIENTBOUND_WAYPOINT_ID,
            Self::ClearDialog => CLIENTBOUND_CLEAR_DIALOG_ID,
            Self::ShowDialog { .. } => CLIENTBOUND_SHOW_DIALOG_ID,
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
    /// `0x11`: `ServerboundContainerButtonClickPacket`
    ContainerButtonClick { container_id: i32, button_id: i32 },
    /// `0x22`: `ServerboundMoveVehiclePacket`
    MoveVehicle {
        position: [f64; 3],
        y_rot: f32,
        x_rot: f32,
        on_ground: bool,
    },
    /// `0x23`: `ServerboundPaddleBoatPacket`
    PaddleBoat { left: bool, right: bool },
    /// `0x27`: `ServerboundPlaceRecipePacket`
    PlaceRecipe {
        container_id: i32,
        recipe_display_id: i32,
        use_max_items: bool,
    },
    /// `0x2a`: `ServerboundPlayerCommandPacket`
    PlayerCommand {
        entity_id: i32,
        action: PlayerCommandAction,
        data: i32,
    },
    /// `0x2b`: `ServerboundPlayerInputPacket`
    PlayerInput(PlayerInputFlags),
    /// `0x31`: `ServerboundRenameItemPacket`
    RenameItem { name: String },
    /// `0x34`: `ServerboundSelectTradePacket`
    SelectTrade { slot: i32 },
    /// `0x36`: `ServerboundSetCarriedItemPacket`
    SetCarriedItem { slot: i16 },
    /// `0x42`: `ServerboundUseItemOnPacket`
    UseItemOn {
        hand: Hand,
        hit: BlockHitResult,
        sequence: i32,
    },
    /// `0x00`: `ServerboundAcceptTeleportationPacket`
    AcceptTeleportation {
        id: i32,
        x: f64,
        y: f64,
        z: f64,
        y_rot: f32,
        x_rot: f32,
    },
    /// `0x02`: `ServerboundBlockEntityTagQueryPacket`
    BlockEntityTagQuery { transaction_id: i32, pos: [i32; 3] },
    /// `0x03`: `ServerboundSelectBundleItemPacket`
    BundleItemSelected {
        slot_id: i32,
        selected_item_index: i32,
    },
    /// `0x04`: `ServerboundChangeDifficultyPacket`
    ChangeDifficulty { difficulty: DifficultyWire },
    /// `0x05`: `ServerboundChangeGameModePacket`
    ChangeGameMode { mode: GameModeWire },
    /// `0x06`: `ServerboundChatAckPacket`
    ChatAck { offset: i32 },
    /// `0x08`: `ServerboundChatCommandSignedPacket`
    ChatCommandSigned {
        command: String,
        timestamp_ms: i64,
        salt: i64,
        argument_signatures: Vec<(String, Box<[u8; 256]>)>,
        last_seen_offset: i32,
        last_seen_acknowledged: [u8; 3],
        last_seen_checksum: u8,
    },
    /// `0x0a`: `ServerboundChatSessionUpdatePacket`
    ChatSessionUpdate {
        session_id: [u8; 16],
        expires_at_ms: i64,
        public_key: Vec<u8>,
        key_signature: Vec<u8>,
    },
    /// `0x0b`: `ServerboundChunkBatchReceivedPacket`
    ChunkBatchReceived { desired_chunks_per_tick: f32 },
    /// `0x0d`: `ServerboundClientTickEndPacket`
    ClientTickEnd,
    /// `0x0e`: `ServerboundClientInformationPacket`
    ClientInformation {
        language: String,
        view_distance: i8,
        chat_visibility: ChatVisibilityWire,
        chat_colors: bool,
        model_customisation: u8,
        main_hand: HumanoidArm,
        text_filtering: bool,
        allows_listing: bool,
        particle_status: ParticleStatusWire,
    },
    /// `0x0f`: `ServerboundCommandSuggestionPacket`
    CommandSuggestion { id: i32, command: String },
    /// `0x10`: `ServerboundConfigurationAcknowledgedPacket`
    ConfigurationAcknowledged,
    /// `0x14`: `ServerboundContainerSlotStateChangedPacket`
    ContainerSlotStateChanged {
        slot_id: i32,
        container_id: i32,
        new_state: bool,
    },
    /// `0x15`: `ServerboundCookieResponsePacket`
    CookieResponse {
        key: String,
        payload: Option<Vec<u8>>,
    },
    /// `0x16`: `ServerboundCustomPayloadPacket`
    CustomPayload { channel: String, data: Vec<u8> },
    /// `0x17`: `ServerboundDebugSubscriptionRequestPacket`
    DebugSubscriptionRequest { subscription_ids: Vec<i32> },
    /// `0x18`: `ServerboundEditBookPacket`
    EditBook {
        slot: i32,
        pages: Vec<String>,
        title: Option<String>,
    },
    /// `0x19`: `ServerboundEntityTagQueryPacket`
    EntityTagQuery { transaction_id: i32, entity_id: i32 },
    /// `0x1b`: `ServerboundJigsawGeneratePacket`
    JigsawGenerate {
        pos: [i32; 3],
        levels: i32,
        keep_jigsaws: bool,
    },
    /// `0x1c`: `ServerboundKeepAlivePacket`
    KeepAlive { id: i64 },
    /// `0x1d`: `ServerboundLockDifficultyPacket`
    LockDifficulty { locked: bool },
    /// `0x1e`: `ServerboundMovePlayerPacket.Pos`
    MovePlayerPos {
        x: f64,
        y: f64,
        z: f64,
        on_ground: bool,
        horizontal_collision: bool,
    },
    /// `0x1f`: `ServerboundMovePlayerPacket.PosRot`
    MovePlayerPosRot {
        x: f64,
        y: f64,
        z: f64,
        y_rot: f32,
        x_rot: f32,
        on_ground: bool,
        horizontal_collision: bool,
    },
    /// `0x20`: `ServerboundMovePlayerPacket.Rot`
    MovePlayerRot {
        y_rot: f32,
        x_rot: f32,
        on_ground: bool,
        horizontal_collision: bool,
    },
    /// `0x21`: `ServerboundMovePlayerPacket.StatusOnly`
    MovePlayerStatusOnly {
        on_ground: bool,
        horizontal_collision: bool,
    },
    /// `0x24`: `ServerboundPickItemFromBlockPacket`
    PickItemFromBlock { pos: [i32; 3], include_data: bool },
    /// `0x25`: `ServerboundPickItemFromEntityPacket`
    PickItemFromEntity { entity_id: i32, include_data: bool },
    /// `0x26`: `ServerboundPingRequestPacket`
    PingRequest { time: i64 },
    /// `0x28`: `ServerboundPlayerAbilitiesPacket`
    PlayerAbilities { flying: bool },
    /// `0x29`: `ServerboundPlayerActionPacket`
    PlayerAction {
        action: i32,
        pos: [i32; 3],
        direction: Direction,
        sequence: i32,
    },
    /// `0x2c`: `ServerboundPlayerLoadedPacket`
    PlayerLoaded,
    /// `0x2d`: `ServerboundPongPacket`
    Pong { id: i32 },
    /// `0x2f`: `ServerboundRecipeBookChangeSettingsPacket`
    RecipeBookChangeSettings {
        book_type: RecipeBookTypeWire,
        open: bool,
        filtering: bool,
    },
    /// `0x30`: `ServerboundRecipeBookSeenRecipePacket`
    RecipeBookSeenRecipe { recipe_id: i32 },
    /// `0x32`: `ServerboundResourcePackPacket`
    ResourcePack {
        id: [u8; 16],
        action: ResourcePackResultWire,
    },
    /// `0x33`: `ServerboundSeenAdvancementsPacket`
    SeenAdvancements { tab: Option<String> },
    /// `0x35`: `ServerboundSetBeaconPacket`
    SetBeacon {
        primary_effect_id: Option<i32>,
        secondary_effect_id: Option<i32>,
    },
    /// `0x37`: `ServerboundSetCommandBlockPacket`
    SetCommandBlock {
        pos: [i32; 3],
        command: String,
        mode: CommandBlockModeWire,
        track_output: bool,
        conditional: bool,
        automatic: bool,
    },
    /// `0x38`: `ServerboundSetCommandMinecartPacket`
    SetCommandMinecart {
        entity_id: i32,
        command: String,
        track_output: bool,
    },
    /// `0x39`: `ServerboundSetCreativeModeSlotPacket`
    SetCreativeModeSlot {
        slot: i16,
        item: Option<UntrustedSlotStackWire>,
    },
    /// `0x3a`: `ServerboundSetGameRulePacket`
    SetGameRule { entries: Vec<(String, String)> },
    /// `0x3b`: `ServerboundSetJigsawBlockPacket`
    SetJigsawBlock {
        pos: [i32; 3],
        name: String,
        target: String,
        pool: String,
        final_state: String,
        joint: JigsawJointTypeWire,
        selection_priority: i32,
        placement_priority: i32,
    },
    /// `0x3c`: `ServerboundSetStructureBlockPacket`
    SetStructureBlock {
        pos: [i32; 3],
        update_type: StructureUpdateTypeWire,
        mode: StructureModeWire,
        name: String,
        offset: [i8; 3],
        size: [u8; 3],
        mirror: StructureMirrorWire,
        rotation: StructureRotationWire,
        data: String,
        integrity: f32,
        seed: i64,
        ignore_entities: bool,
        show_air: bool,
        show_bounding_box: bool,
        strict: bool,
    },
    /// `0x3d`: `ServerboundSetTestBlockPacket`
    SetTestBlock {
        pos: [i32; 3],
        mode: TestBlockModeWire,
        message: String,
    },
    /// `0x3e`: `ServerboundSignUpdatePacket`
    SignUpdate {
        pos: [i32; 3],
        lines: [String; 4],
        slot: SignTextSlotWire,
    },
    /// `0x3f`: `ServerboundSpectatorActionPacket`
    SpectatorAction { spectate_entity_id: Option<i32> },
    /// `0x40`: `ServerboundTeleportToEntityPacket`
    TeleportToEntity { uuid: [u8; 16] },
    /// `0x41`: `ServerboundTestInstanceBlockActionPacket`
    TestInstanceBlockAction {
        pos: [i32; 3],
        action: TestInstanceBlockActionWire,
        data: TestInstanceDataWire,
    },
    /// `0x44`: `ServerboundCustomClickActionPacket`
    CustomClickAction {
        id: String,
        payload: Option<Vec<u8>>,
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
            Self::ContainerButtonClick { .. } => SERVERBOUND_CONTAINER_BUTTON_CLICK_ID,
            Self::MoveVehicle { .. } => SERVERBOUND_MOVE_VEHICLE_ID,
            Self::PaddleBoat { .. } => SERVERBOUND_PADDLE_BOAT_ID,
            Self::PlaceRecipe { .. } => SERVERBOUND_PLACE_RECIPE_ID,
            Self::PlayerCommand { .. } => SERVERBOUND_PLAYER_COMMAND_ID,
            Self::PlayerInput(_) => SERVERBOUND_PLAYER_INPUT_ID,
            Self::RenameItem { .. } => SERVERBOUND_RENAME_ITEM_ID,
            Self::SelectTrade { .. } => SERVERBOUND_SELECT_TRADE_ID,
            Self::SetCarriedItem { .. } => SERVERBOUND_SET_CARRIED_ITEM_ID,
            Self::UseItemOn { .. } => SERVERBOUND_USE_ITEM_ON_ID,
            Self::AcceptTeleportation { .. } => SERVERBOUND_ACCEPT_TELEPORTATION_ID,
            Self::BlockEntityTagQuery { .. } => SERVERBOUND_BLOCK_ENTITY_TAG_QUERY_ID,
            Self::BundleItemSelected { .. } => SERVERBOUND_BUNDLE_ITEM_SELECTED_ID,
            Self::ChangeDifficulty { .. } => SERVERBOUND_CHANGE_DIFFICULTY_ID,
            Self::ChangeGameMode { .. } => SERVERBOUND_CHANGE_GAME_MODE_ID,
            Self::ChatAck { .. } => SERVERBOUND_CHAT_ACK_ID,
            Self::ChatCommandSigned { .. } => SERVERBOUND_CHAT_COMMAND_SIGNED_ID,
            Self::ChatSessionUpdate { .. } => SERVERBOUND_CHAT_SESSION_UPDATE_ID,
            Self::ChunkBatchReceived { .. } => SERVERBOUND_CHUNK_BATCH_RECEIVED_ID,
            Self::ClientTickEnd => SERVERBOUND_CLIENT_TICK_END_ID,
            Self::ClientInformation { .. } => SERVERBOUND_CLIENT_INFORMATION_ID,
            Self::CommandSuggestion { .. } => SERVERBOUND_COMMAND_SUGGESTION_ID,
            Self::ConfigurationAcknowledged => SERVERBOUND_CONFIGURATION_ACKNOWLEDGED_ID,
            Self::ContainerSlotStateChanged { .. } => SERVERBOUND_CONTAINER_SLOT_STATE_CHANGED_ID,
            Self::CookieResponse { .. } => SERVERBOUND_COOKIE_RESPONSE_ID,
            Self::CustomPayload { .. } => SERVERBOUND_CUSTOM_PAYLOAD_ID,
            Self::DebugSubscriptionRequest { .. } => SERVERBOUND_DEBUG_SUBSCRIPTION_REQUEST_ID,
            Self::EditBook { .. } => SERVERBOUND_EDIT_BOOK_ID,
            Self::EntityTagQuery { .. } => SERVERBOUND_ENTITY_TAG_QUERY_ID,
            Self::JigsawGenerate { .. } => SERVERBOUND_JIGSAW_GENERATE_ID,
            Self::KeepAlive { .. } => SERVERBOUND_KEEP_ALIVE_ID,
            Self::LockDifficulty { .. } => SERVERBOUND_LOCK_DIFFICULTY_ID,
            Self::MovePlayerPos { .. } => SERVERBOUND_MOVE_PLAYER_POS_ID,
            Self::MovePlayerPosRot { .. } => SERVERBOUND_MOVE_PLAYER_POS_ROT_ID,
            Self::MovePlayerRot { .. } => SERVERBOUND_MOVE_PLAYER_ROT_ID,
            Self::MovePlayerStatusOnly { .. } => SERVERBOUND_MOVE_PLAYER_STATUS_ONLY_ID,
            Self::PickItemFromBlock { .. } => SERVERBOUND_PICK_ITEM_FROM_BLOCK_ID,
            Self::PickItemFromEntity { .. } => SERVERBOUND_PICK_ITEM_FROM_ENTITY_ID,
            Self::PingRequest { .. } => SERVERBOUND_PING_REQUEST_ID,
            Self::PlayerAbilities { .. } => SERVERBOUND_PLAYER_ABILITIES_ID,
            Self::PlayerAction { .. } => SERVERBOUND_PLAYER_ACTION_ID,
            Self::PlayerLoaded => SERVERBOUND_PLAYER_LOADED_ID,
            Self::Pong { .. } => SERVERBOUND_PONG_ID,
            Self::RecipeBookChangeSettings { .. } => SERVERBOUND_RECIPE_BOOK_CHANGE_SETTINGS_ID,
            Self::RecipeBookSeenRecipe { .. } => SERVERBOUND_RECIPE_BOOK_SEEN_RECIPE_ID,
            Self::ResourcePack { .. } => SERVERBOUND_RESOURCE_PACK_ID,
            Self::SeenAdvancements { .. } => SERVERBOUND_SEEN_ADVANCEMENTS_ID,
            Self::SetBeacon { .. } => SERVERBOUND_SET_BEACON_ID,
            Self::SetCommandBlock { .. } => SERVERBOUND_SET_COMMAND_BLOCK_ID,
            Self::SetCommandMinecart { .. } => SERVERBOUND_SET_COMMAND_MINECART_ID,
            Self::SetCreativeModeSlot { .. } => SERVERBOUND_SET_CREATIVE_MODE_SLOT_ID,
            Self::SetGameRule { .. } => SERVERBOUND_SET_GAME_RULE_ID,
            Self::SetJigsawBlock { .. } => SERVERBOUND_SET_JIGSAW_BLOCK_ID,
            Self::SetStructureBlock { .. } => SERVERBOUND_SET_STRUCTURE_BLOCK_ID,
            Self::SetTestBlock { .. } => SERVERBOUND_SET_TEST_BLOCK_ID,
            Self::SignUpdate { .. } => SERVERBOUND_SIGN_UPDATE_ID,
            Self::SpectatorAction { .. } => SERVERBOUND_SPECTATOR_ACTION_ID,
            Self::TeleportToEntity { .. } => SERVERBOUND_TELEPORT_TO_ENTITY_ID,
            Self::TestInstanceBlockAction { .. } => SERVERBOUND_TEST_INSTANCE_BLOCK_ACTION_ID,
            Self::CustomClickAction { .. } => SERVERBOUND_CUSTOM_CLICK_ACTION_ID,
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

fn mutf8_limits(max_bytes: usize) -> Mutf8Limits {
    let cap = max_bytes.min(u16::MAX as usize);
    Mutf8Limits {
        maximum_bytes: cap,
        maximum_utf16_units: cap,
    }
}

fn check_utf16_limit(value: &str, max_units: usize) -> Result<(), MultiplayerPacketError> {
    let units = value.chars().map(char::len_utf16).sum::<usize>();
    if units > max_units {
        Err(MultiplayerPacketError::TextLimit)
    } else {
        Ok(())
    }
}

fn encode_nbt_string_payload(out: &mut Vec<u8>, value: &str) -> Result<(), MultiplayerPacketError> {
    if value.len() > MAXIMUM_CHAT_TEXT_BYTES {
        return Err(MultiplayerPacketError::TextLimit);
    }
    let units: Vec<u16> = value.encode_utf16().collect();
    let limits = mutf8_limits(MAXIMUM_CHAT_TEXT_BYTES);
    let body_len = text_write::encoded_length(&units, limits)
        .map_err(|_| MultiplayerPacketError::TextLimit)?;
    let total = body_len
        .checked_add(2)
        .ok_or(MultiplayerPacketError::TextLimit)?;
    let start = out.len();
    out.resize(start + total, 0);
    text_write::encode_prefixed_mutf8(&units, limits, &mut out[start..])
        .map_err(|_| MultiplayerPacketError::TextLimit)?;
    Ok(())
}

pub(crate) fn encode_nbt_field_header(
    out: &mut Vec<u8>,
    tag_id: u8,
    name: &str,
) -> Result<(), MultiplayerPacketError> {
    out.push(tag_id);
    encode_nbt_string_payload(out, name)
}

pub(crate) fn encode_nbt_string_field(
    out: &mut Vec<u8>,
    name: &str,
    value: &str,
) -> Result<(), MultiplayerPacketError> {
    encode_nbt_field_header(out, 0x08, name)?;
    encode_nbt_string_payload(out, value)
}

fn encode_nbt_bool_field(
    out: &mut Vec<u8>,
    name: &str,
    value: bool,
) -> Result<(), MultiplayerPacketError> {
    encode_nbt_field_header(out, 0x01, name)?;
    out.push(u8::from(value));
    Ok(())
}

fn encode_nbt_int_field(
    out: &mut Vec<u8>,
    name: &str,
    value: i32,
) -> Result<(), MultiplayerPacketError> {
    encode_nbt_field_header(out, 0x03, name)?;
    out.extend_from_slice(&value.to_be_bytes());
    Ok(())
}

fn encode_nbt_translation_arg_payload(
    out: &mut Vec<u8>,
    arg: &TextTranslationArg,
    depth: usize,
) -> Result<(u8, Vec<u8>), MultiplayerPacketError> {
    let mut buf = Vec::new();
    let tag_id = match arg {
        TextTranslationArg::String(s) => {
            encode_nbt_string_payload(&mut buf, s)?;
            0x08
        }
        TextTranslationArg::Bool(b) => {
            buf.push(u8::from(*b));
            0x01
        }
        TextTranslationArg::Int(v) => {
            buf.extend_from_slice(&v.to_be_bytes());
            0x03
        }
        TextTranslationArg::Long(v) => {
            buf.extend_from_slice(&v.to_be_bytes());
            0x04
        }
        TextTranslationArg::FloatBits(bits) => {
            if !f32::from_bits(*bits).is_finite() {
                return Err(MultiplayerPacketError::InvalidScalar);
            }
            buf.extend_from_slice(&bits.to_be_bytes());
            0x05
        }
        TextTranslationArg::DoubleBits(bits) => {
            if !f64::from_bits(*bits).is_finite() {
                return Err(MultiplayerPacketError::InvalidScalar);
            }
            buf.extend_from_slice(&bits.to_be_bytes());
            0x06
        }
        TextTranslationArg::Component(comp) => {
            let mut inner = Vec::new();
            encode_nbt_component_inner(&mut inner, comp, depth + 1)?;
            let Some((&first, rest)) = inner.split_first() else {
                return Err(MultiplayerPacketError::InvalidScalar);
            };
            buf.extend_from_slice(rest);
            let _ = out;
            return Ok((first, buf));
        }
    };
    Ok((tag_id, buf))
}

fn encode_nbt_component_list_field(
    out: &mut Vec<u8>,
    name: &str,
    items: &[NbtTextComponent],
    depth: usize,
) -> Result<(), MultiplayerPacketError> {
    if items.len() > MAXIMUM_TEXT_LIST_ENTRIES {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut encoded = Vec::with_capacity(items.len());
    let mut size = 0;
    let mut all_strings = true;
    for item in items {
        let mut raw = Vec::new();
        encode_nbt_component_inner(&mut raw, item, depth + 1)?;
        let Some((&tag_id, payload)) = raw.split_first() else {
            return Err(MultiplayerPacketError::InvalidScalar);
        };
        size += raw.len();
        if size > MAXIMUM_PAYLOAD_BYTES {
            return Err(MultiplayerPacketError::TextLimit);
        }
        all_strings &= tag_id == 0x08;
        encoded.push((tag_id, payload.to_vec()));
    }
    encode_nbt_field_header(out, 0x09, name)?;
    let list_tag = if all_strings { 0x08 } else { 0x0a };
    out.push(list_tag);
    out.extend_from_slice(&(encoded.len() as i32).to_be_bytes());
    for (tag_id, payload) in encoded {
        if list_tag == tag_id {
            out.extend_from_slice(&payload);
        } else {
            out.push(tag_id);
            out.extend_from_slice(&0_u16.to_be_bytes());
            out.extend_from_slice(&payload);
            out.push(0x00);
        }
    }
    Ok(())
}

fn encode_nbt_click_event(
    out: &mut Vec<u8>,
    click: &TextClickEvent,
) -> Result<(), MultiplayerPacketError> {
    encode_nbt_field_header(out, 0x0a, "click_event")?;
    match click {
        TextClickEvent::OpenUrl(url) => {
            encode_nbt_string_field(out, "action", "open_url")?;
            encode_nbt_string_field(out, "url", url)?;
        }
        TextClickEvent::RunCommand(command) => {
            encode_nbt_string_field(out, "action", "run_command")?;
            encode_nbt_string_field(out, "command", command)?;
        }
        TextClickEvent::SuggestCommand(command) => {
            encode_nbt_string_field(out, "action", "suggest_command")?;
            encode_nbt_string_field(out, "command", command)?;
        }
        TextClickEvent::ChangePage(page) => {
            if *page <= 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            encode_nbt_string_field(out, "action", "change_page")?;
            encode_nbt_int_field(out, "page", *page)?;
        }
        TextClickEvent::CopyToClipboard(value) => {
            encode_nbt_string_field(out, "action", "copy_to_clipboard")?;
            encode_nbt_string_field(out, "value", value)?;
        }
        TextClickEvent::Custom { id, payload } => {
            validate_identifier(id)?;
            encode_nbt_string_field(out, "action", "custom")?;
            encode_nbt_string_field(out, "id", id)?;
            if let Some(raw) = payload {
                let limits = NbtLimits {
                    maximum_bytes: MAXIMUM_PAYLOAD_BYTES,
                    maximum_depth: 16,
                    maximum_tags: 1024,
                    maximum_collection_length: 256,
                    maximum_string_bytes: MAXIMUM_CHAT_TEXT_BYTES,
                };
                let parsed = parse_prefix(raw, RootMode::UnnamedNetwork, limits)?;
                if parsed.consumed != raw.len() {
                    return Err(MultiplayerPacketError::TrailingPayload);
                }
                encode_nbt_field_header(out, parsed.tag_id, "payload")?;
                out.extend_from_slice(parsed.payload);
            }
        }
    }
    out.push(0x00);
    Ok(())
}

fn encode_nbt_hover_event(
    out: &mut Vec<u8>,
    hover: &TextHoverEvent,
    depth: usize,
) -> Result<(), MultiplayerPacketError> {
    encode_nbt_field_header(out, 0x0a, "hover_event")?;
    match hover {
        TextHoverEvent::ShowText(value) => {
            encode_nbt_string_field(out, "action", "show_text")?;
            let mut comp_bytes = Vec::new();
            encode_nbt_component_inner(&mut comp_bytes, value, depth + 1)?;
            let Some((&tag_id, payload)) = comp_bytes.split_first() else {
                return Err(MultiplayerPacketError::InvalidScalar);
            };
            encode_nbt_field_header(out, tag_id, "value")?;
            out.extend_from_slice(payload);
        }
        TextHoverEvent::ShowItem {
            id,
            count,
            components,
        } => {
            validate_identifier(id)?;
            encode_nbt_string_field(out, "action", "show_item")?;
            encode_nbt_string_field(out, "id", id)?;
            if let Some(c) = count {
                if !(1..=99).contains(c) {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                encode_nbt_int_field(out, "count", *c)?;
            }
            if let Some(raw) = components {
                let limits = NbtLimits {
                    maximum_bytes: MAXIMUM_PAYLOAD_BYTES,
                    maximum_depth: 16,
                    maximum_tags: 1024,
                    maximum_collection_length: 256,
                    maximum_string_bytes: MAXIMUM_CHAT_TEXT_BYTES,
                };
                let parsed = parse_prefix(raw, RootMode::UnnamedNetwork, limits)?;
                if parsed.consumed != raw.len() || parsed.tag_id != 0x0a {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                encode_nbt_field_header(out, 0x0a, "components")?;
                out.extend_from_slice(parsed.payload);
            }
        }
        TextHoverEvent::ShowEntity { id, uuid, name } => {
            validate_identifier(id)?;
            encode_nbt_string_field(out, "action", "show_entity")?;
            encode_nbt_string_field(out, "id", id)?;
            encode_nbt_string_field(out, "uuid", uuid)?;
            if let Some(n) = name {
                let mut comp_bytes = Vec::new();
                encode_nbt_component_inner(&mut comp_bytes, n, depth + 1)?;
                let Some((&tag_id, payload)) = comp_bytes.split_first() else {
                    return Err(MultiplayerPacketError::InvalidScalar);
                };
                encode_nbt_field_header(out, tag_id, "name")?;
                out.extend_from_slice(payload);
            }
        }
    }
    out.push(0x00);
    Ok(())
}

fn encode_nbt_named_component(
    out: &mut Vec<u8>,
    field_name: &str,
    component: &NbtTextComponent,
    depth: usize,
) -> Result<(), MultiplayerPacketError> {
    let mut comp_bytes = Vec::new();
    encode_nbt_component_inner(&mut comp_bytes, component, depth)?;
    let Some((&tag_id, payload)) = comp_bytes.split_first() else {
        return Err(MultiplayerPacketError::InvalidScalar);
    };
    encode_nbt_field_header(out, tag_id, field_name)?;
    out.extend_from_slice(payload);
    Ok(())
}

fn encode_nbt_object_player(
    out: &mut Vec<u8>,
    player: &TextObjectPlayer,
) -> Result<(), MultiplayerPacketError> {
    match player {
        TextObjectPlayer::Name(name) => {
            check_utf16_limit(name, 16)?;
            encode_nbt_string_field(out, "player", name)
        }
        TextObjectPlayer::Profile {
            name,
            id,
            properties,
            texture,
            cape,
            elytra,
            model,
        } => {
            if properties.len() > 16 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            encode_nbt_field_header(out, 0x0a, "player")?;
            if let Some(n) = name {
                check_utf16_limit(n, 16)?;
                encode_nbt_string_field(out, "name", n)?;
            }
            if let Some(uuid) = id {
                encode_nbt_field_header(out, 0x0b, "id")?;
                out.extend_from_slice(&4_i32.to_be_bytes());
                out.extend_from_slice(uuid);
            }
            if !properties.is_empty() {
                encode_nbt_field_header(out, 0x09, "properties")?;
                out.push(0x0a);
                out.extend_from_slice(&(properties.len() as i32).to_be_bytes());
                for prop in properties {
                    check_utf16_limit(&prop.name, 64)?;
                    check_utf16_limit(&prop.value, 32_767)?;
                    if let Some(sig) = &prop.signature {
                        check_utf16_limit(sig, 1024)?;
                    }
                    encode_nbt_string_field(out, "name", &prop.name)?;
                    encode_nbt_string_field(out, "value", &prop.value)?;
                    if let Some(sig) = &prop.signature {
                        encode_nbt_string_field(out, "signature", sig)?;
                    }
                    out.push(0x00);
                }
            }
            if let Some(t) = texture {
                validate_identifier(t)?;
                encode_nbt_string_field(out, "texture", t)?;
            }
            if let Some(c) = cape {
                validate_identifier(c)?;
                encode_nbt_string_field(out, "cape", c)?;
            }
            if let Some(e) = elytra {
                validate_identifier(e)?;
                encode_nbt_string_field(out, "elytra", e)?;
            }
            if let Some(m) = model {
                if m != "wide" && m != "slim" {
                    return Err(MultiplayerPacketError::InvalidIdentifier);
                }
                encode_nbt_string_field(out, "model", m)?;
            }
            out.push(0x00);
            Ok(())
        }
    }
}

fn encode_nbt_component_inner(
    out: &mut Vec<u8>,
    component: &NbtTextComponent,
    depth: usize,
) -> Result<(), MultiplayerPacketError> {
    let component = match component {
        NbtTextComponent::Plain(text) => TextComponentRef::Plain(text),
        NbtTextComponent::Compound { text, color, bold } => TextComponentRef::Compound {
            text,
            color: color.as_deref(),
            bold: *bold,
        },
        NbtTextComponent::Rich(node) => TextComponentRef::Rich(node),
    };
    encode_component_ref(out, component, depth)
}

/// Borrow the two public text representations without cloning recursive nodes.
pub(crate) enum TextComponentRef<'a> {
    Plain(&'a str),
    Compound {
        text: &'a str,
        color: Option<&'a str>,
        bold: Option<bool>,
    },
    Rich(&'a TextComponentNode),
}

pub(crate) fn encode_component_ref(
    out: &mut Vec<u8>,
    component: TextComponentRef<'_>,
    depth: usize,
) -> Result<(), MultiplayerPacketError> {
    let start = out.len();
    if depth > 16 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    match component {
        TextComponentRef::Plain(text) => {
            out.push(0x08);
            encode_nbt_string_payload(out, text)?;
        }
        TextComponentRef::Compound { text, color, bold } => {
            out.push(0x0a);
            encode_nbt_string_field(out, "text", text)?;
            if let Some(color) = color {
                if color.len() > 64 {
                    return Err(MultiplayerPacketError::TextLimit);
                }
                encode_nbt_string_field(out, "color", color)?;
            }
            if let Some(bold) = bold {
                encode_nbt_bool_field(out, "bold", bold)?;
            }
            out.push(0x00);
        }
        TextComponentRef::Rich(node) => {
            let content_count = usize::from(node.text.is_some())
                + usize::from(node.translate.is_some())
                + usize::from(node.keybind.is_some())
                + usize::from(node.score.is_some())
                + usize::from(node.selector.is_some())
                + usize::from(node.nbt.is_some())
                + usize::from(node.object.is_some());
            if content_count != 1 {
                return Err(MultiplayerPacketError::InvalidIdentifier);
            }
            out.push(0x0a);
            if let Some(translate) = &node.translate {
                encode_nbt_string_field(out, "translate", translate)?;
                if let Some(fallback) = &node.fallback {
                    encode_nbt_string_field(out, "fallback", fallback)?;
                }
                if !node.with.is_empty() {
                    if node.with.len() > MAXIMUM_TEXT_LIST_ENTRIES {
                        return Err(MultiplayerPacketError::CollectionLimit);
                    }
                    let mut args = Vec::with_capacity(node.with.len());
                    let mut size = 0;
                    for arg in &node.with {
                        let encoded = encode_nbt_translation_arg_payload(out, arg, depth)?;
                        size += encoded.1.len();
                        if size > MAXIMUM_PAYLOAD_BYTES {
                            return Err(MultiplayerPacketError::TextLimit);
                        }
                        args.push(encoded);
                    }
                    let first_tag = args.first().map_or(0x08, |(t, _)| *t);
                    let uniform = args.iter().all(|(t, _)| *t == first_tag);
                    let list_tag = if uniform { first_tag } else { 0x0a };
                    encode_nbt_field_header(out, 0x09, "with")?;
                    out.push(list_tag);
                    out.extend_from_slice(&(args.len() as i32).to_be_bytes());
                    for (tag_id, payload) in args {
                        if tag_id == list_tag {
                            out.extend_from_slice(&payload);
                        } else {
                            out.push(tag_id);
                            out.extend_from_slice(&0_u16.to_be_bytes());
                            out.extend_from_slice(&payload);
                            out.push(0x00);
                        }
                    }
                }
            } else if let Some(text) = &node.text {
                encode_nbt_string_field(out, "text", text)?;
            } else if let Some(keybind) = &node.keybind {
                encode_nbt_string_field(out, "keybind", keybind)?;
            } else if let Some(score) = &node.score {
                encode_nbt_field_header(out, 0x0a, "score")?;
                encode_nbt_string_field(out, "name", &score.name)?;
                encode_nbt_string_field(out, "objective", &score.objective)?;
                out.push(0x00);
            } else if let Some(sel) = &node.selector {
                encode_nbt_string_field(out, "selector", &sel.selector)?;
                if let Some(sep) = &sel.separator {
                    encode_nbt_named_component(out, "separator", sep, depth + 1)?;
                }
            } else if let Some(nbt_c) = &node.nbt {
                if nbt_c.interpret && nbt_c.plain {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                encode_nbt_string_field(out, "nbt", &nbt_c.path)?;
                if nbt_c.interpret {
                    encode_nbt_bool_field(out, "interpret", true)?;
                }
                if nbt_c.plain {
                    encode_nbt_bool_field(out, "plain", true)?;
                }
                if let Some(sep) = &nbt_c.separator {
                    encode_nbt_named_component(out, "separator", sep, depth + 1)?;
                }
                match &nbt_c.source {
                    TextNbtSource::Block(coords) => {
                        encode_nbt_string_field(out, "block", coords)?;
                    }
                    TextNbtSource::Entity(selector) => {
                        encode_nbt_string_field(out, "entity", selector)?;
                    }
                    TextNbtSource::Storage(id) => {
                        validate_identifier(id)?;
                        encode_nbt_string_field(out, "storage", id)?;
                    }
                }
            } else if let Some(obj) = &node.object {
                match &obj.info {
                    TextObjectInfo::Atlas { atlas, sprite } => {
                        validate_identifier(sprite)?;
                        encode_nbt_string_field(out, "sprite", sprite)?;
                        if let Some(a) = atlas {
                            validate_identifier(a)?;
                            encode_nbt_string_field(out, "atlas", a)?;
                        }
                    }
                    TextObjectInfo::Player { player, hat } => {
                        encode_nbt_object_player(out, player)?;
                        if let Some(h) = hat {
                            encode_nbt_bool_field(out, "hat", *h)?;
                        }
                    }
                }
                if let Some(fb) = &obj.fallback {
                    encode_nbt_named_component(out, "fallback", fb, depth + 1)?;
                }
            }
            if !node.extra.is_empty() {
                encode_nbt_component_list_field(out, "extra", &node.extra, depth)?;
            }
            if let Some(color) = &node.color {
                if color.len() > 64 {
                    return Err(MultiplayerPacketError::TextLimit);
                }
                encode_nbt_string_field(out, "color", color)?;
            }
            if let Some(shadow) = node.shadow_color {
                encode_nbt_int_field(out, "shadow_color", shadow)?;
            }
            if let Some(bold) = node.bold {
                encode_nbt_bool_field(out, "bold", bold)?;
            }
            if let Some(italic) = node.italic {
                encode_nbt_bool_field(out, "italic", italic)?;
            }
            if let Some(underlined) = node.underlined {
                encode_nbt_bool_field(out, "underlined", underlined)?;
            }
            if let Some(strikethrough) = node.strikethrough {
                encode_nbt_bool_field(out, "strikethrough", strikethrough)?;
            }
            if let Some(obfuscated) = node.obfuscated {
                encode_nbt_bool_field(out, "obfuscated", obfuscated)?;
            }
            if let Some(insertion) = &node.insertion {
                encode_nbt_string_field(out, "insertion", insertion)?;
            }
            if let Some(font) = &node.font {
                encode_nbt_string_field(out, "font", font)?;
            }
            if let Some(click) = &node.click_event {
                encode_nbt_click_event(out, click)?;
            }
            if let Some(hover) = &node.hover_event {
                encode_nbt_hover_event(out, hover, depth)?;
            }
            out.push(0x00);
        }
    }
    if out.len() - start > MAXIMUM_PAYLOAD_BYTES {
        return Err(MultiplayerPacketError::TextLimit);
    }
    Ok(())
}

fn encode_nbt_component(
    out: &mut Vec<u8>,
    component: &NbtTextComponent,
) -> Result<(), MultiplayerPacketError> {
    encode_nbt_component_inner(out, component, 0)
}

fn read_nbt_string_payload(r: &mut Reader<'_>) -> Result<String, MultiplayerPacketError> {
    let limits = mutf8_limits(MAXIMUM_CHAT_TEXT_BYTES);
    let view = read_prefixed_mutf8(r, limits, ValidationMode::DataInputCompatible).map_err(
        |err| match err {
            Mutf8Error::Wire(wire) => MultiplayerPacketError::Wire(wire),
            Mutf8Error::InputLimit | Mutf8Error::UnitLimit { .. } => {
                MultiplayerPacketError::TextLimit
            }
            Mutf8Error::InvalidLead { .. }
            | Mutf8Error::InvalidContinuation { .. }
            | Mutf8Error::Truncated { .. }
            | Mutf8Error::NonCanonical { .. } => MultiplayerPacketError::InvalidUtf8,
        },
    )?;
    view.scalars()
        .collect::<Result<String, _>>()
        .map_err(|_| MultiplayerPacketError::InvalidUtf8)
}

fn skip_nbt_tag_payload(
    tag_id: u8,
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<usize, MultiplayerPacketError> {
    if depth > 16 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let start_len = r.remaining().len();
    match tag_id {
        0x01 => {
            let _ = r.take(1, 1)?;
        }
        0x02 => {
            let _ = r.take(2, 2)?;
        }
        0x03 | 0x05 => {
            let _ = r.take(4, 4)?;
        }
        0x04 | 0x06 => {
            let _ = r.take(8, 8)?;
        }
        0x07 => {
            let len = nonneg(read_i32_be(r)?)?;
            if len > MAXIMUM_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::PayloadLimit);
            }
            let _ = r.take(len, len)?;
        }
        0x08 => {
            let len = usize::from(read_u16_be(r)?);
            let _ = r.take(len, len)?;
        }
        0x09 => {
            let elem_tag = r.take(1, 1)?[0];
            let count = nonneg(read_i32_be(r)?)?;
            if count > MAXIMUM_ENTRIES * 4 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            for _ in 0..count {
                skip_nbt_tag_payload(elem_tag, r, depth + 1)?;
            }
        }
        0x0a => loop {
            let child_tag = r.take(1, 1)?[0];
            if child_tag == 0x00 {
                break;
            }
            let name_len = usize::from(read_u16_be(r)?);
            let _ = r.take(name_len, name_len)?;
            skip_nbt_tag_payload(child_tag, r, depth + 1)?;
        },
        0x0b => {
            let count = nonneg(read_i32_be(r)?)?;
            let bytes = count
                .checked_mul(4)
                .ok_or(MultiplayerPacketError::PayloadLimit)?;
            let _ = r.take(bytes, bytes)?;
        }
        0x0c => {
            let count = nonneg(read_i32_be(r)?)?;
            let bytes = count
                .checked_mul(8)
                .ok_or(MultiplayerPacketError::PayloadLimit)?;
            let _ = r.take(bytes, bytes)?;
        }
        other => return Err(MultiplayerPacketError::InvalidEnum(i32::from(other))),
    }
    Ok(start_len - r.remaining().len())
}

fn decode_nbt_click_event(
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<TextClickEvent, MultiplayerPacketError> {
    let mut action: Option<String> = None;
    let mut url: Option<String> = None;
    let mut command: Option<String> = None;
    let mut value: Option<String> = None;
    let mut page: Option<i32> = None;
    let mut id: Option<String> = None;
    let mut payload: Option<Vec<u8>> = None;
    loop {
        let tag = r.take(1, 1)?[0];
        if tag == 0x00 {
            break;
        }
        let name = read_nbt_string_payload(r)?;
        match (tag, name.as_str()) {
            (0x08, "action") => action = Some(read_nbt_string_payload(r)?),
            (0x08, "url") => url = Some(read_nbt_string_payload(r)?),
            (0x08, "command") => command = Some(read_nbt_string_payload(r)?),
            (0x08, "value") => value = Some(read_nbt_string_payload(r)?),
            (0x03, "page") => page = Some(read_i32_be(r)?),
            (0x08, "id") => id = Some(read_nbt_string_payload(r)?),
            (_, "payload") => {
                let start = r.remaining();
                let len = skip_nbt_tag_payload(tag, r, depth + 1)?;
                let mut raw = Vec::with_capacity(1 + len);
                raw.push(tag);
                raw.extend_from_slice(&start[..len]);
                payload = Some(raw);
            }
            _ => {
                let _ = skip_nbt_tag_payload(tag, r, depth + 1)?;
            }
        }
    }
    match action.as_deref() {
        Some("open_url") => Ok(TextClickEvent::OpenUrl(
            url.or(value)
                .ok_or(MultiplayerPacketError::InvalidIdentifier)?,
        )),
        Some("run_command") => Ok(TextClickEvent::RunCommand(
            command
                .or(value)
                .ok_or(MultiplayerPacketError::InvalidIdentifier)?,
        )),
        Some("suggest_command") => Ok(TextClickEvent::SuggestCommand(
            command
                .or(value)
                .ok_or(MultiplayerPacketError::InvalidIdentifier)?,
        )),
        Some("change_page") => {
            let p = page.ok_or(MultiplayerPacketError::InvalidScalar)?;
            if p <= 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(TextClickEvent::ChangePage(p))
        }
        Some("copy_to_clipboard") => Ok(TextClickEvent::CopyToClipboard(
            value.ok_or(MultiplayerPacketError::InvalidIdentifier)?,
        )),
        Some("custom") => {
            let cid = id.ok_or(MultiplayerPacketError::InvalidIdentifier)?;
            validate_identifier(&cid)?;
            Ok(TextClickEvent::Custom { id: cid, payload })
        }
        _ => Err(MultiplayerPacketError::InvalidIdentifier),
    }
}

fn decode_nbt_hover_event(
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<TextHoverEvent, MultiplayerPacketError> {
    let mut action: Option<String> = None;
    let mut value_comp: Option<NbtTextComponent> = None;
    let mut id: Option<String> = None;
    let mut count: Option<i32> = None;
    let mut components: Option<Vec<u8>> = None;
    let mut uuid: Option<String> = None;
    let mut name_comp: Option<NbtTextComponent> = None;
    loop {
        let tag = r.take(1, 1)?[0];
        if tag == 0x00 {
            break;
        }
        let field = read_nbt_string_payload(r)?;
        match (tag, field.as_str()) {
            (0x08, "action") => action = Some(read_nbt_string_payload(r)?),
            (0x08..=0x0a, "value") => {
                value_comp = Some(decode_nbt_component_tag(tag, r, depth + 1)?);
            }
            (0x08, "id") => id = Some(read_nbt_string_payload(r)?),
            (0x03, "count") => count = Some(read_i32_be(r)?),
            (0x0a, "components") => {
                let start = r.remaining();
                let len = skip_nbt_tag_payload(0x0a, r, depth + 1)?;
                let mut raw = Vec::with_capacity(1 + len);
                raw.push(0x0a);
                raw.extend_from_slice(&start[..len]);
                components = Some(raw);
            }
            (0x08, "uuid") => uuid = Some(read_nbt_string_payload(r)?),
            (0x0b, "uuid") => {
                let n = read_i32_be(r)?;
                if n != 4 {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                let a = read_u32_be(r)?;
                let b = read_u32_be(r)?;
                let c = read_u32_be(r)?;
                let d = read_u32_be(r)?;
                uuid = Some(format!(
                    "{:08x}-{:04x}-{:04x}-{:04x}-{:04x}{:08x}",
                    a,
                    (b >> 16) as u16,
                    b as u16,
                    (c >> 16) as u16,
                    c as u16,
                    d
                ));
            }
            (0x08..=0x0a, "name") => {
                name_comp = Some(decode_nbt_component_tag(tag, r, depth + 1)?);
            }
            _ => {
                let _ = skip_nbt_tag_payload(tag, r, depth + 1)?;
            }
        }
    }
    match action.as_deref() {
        Some("show_text") => Ok(TextHoverEvent::ShowText(Box::new(
            value_comp.ok_or(MultiplayerPacketError::InvalidIdentifier)?,
        ))),
        Some("show_item") => {
            let item_id = id.ok_or(MultiplayerPacketError::InvalidIdentifier)?;
            validate_identifier(&item_id)?;
            if let Some(c) = count
                && !(1..=99).contains(&c)
            {
                return Err(MultiplayerPacketError::InvalidScalar);
            }
            Ok(TextHoverEvent::ShowItem {
                id: item_id,
                count,
                components,
            })
        }
        Some("show_entity") => {
            let entity_id = id.ok_or(MultiplayerPacketError::InvalidIdentifier)?;
            validate_identifier(&entity_id)?;
            Ok(TextHoverEvent::ShowEntity {
                id: entity_id,
                uuid: uuid.ok_or(MultiplayerPacketError::InvalidIdentifier)?,
                name: name_comp.map(Box::new),
            })
        }
        _ => Err(MultiplayerPacketError::InvalidIdentifier),
    }
}

fn decode_nbt_translation_arg_from_tag(
    tag_id: u8,
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<TextTranslationArg, MultiplayerPacketError> {
    match tag_id {
        0x08 => Ok(TextTranslationArg::String(read_nbt_string_payload(r)?)),
        0x01 => Ok(TextTranslationArg::Bool(r.take(1, 1)?[0] != 0)),
        0x03 => Ok(TextTranslationArg::Int(read_i32_be(r)?)),
        0x04 => Ok(TextTranslationArg::Long(read_i64_be(r)?)),
        0x05 => Ok(TextTranslationArg::float(read_f32_be(r)?)?),
        0x06 => Ok(TextTranslationArg::double(read_f64_be(r)?)?),
        0x09 => Ok(TextTranslationArg::Component(decode_nbt_component_tag(
            0x09,
            r,
            depth + 1,
        )?)),
        0x0a => {
            // Check if this compound is a single-entry `{"": primitive}` wrapper from mixed lists.
            let mut probe = r.clone();
            let first_tag = probe.take(1, 1)?[0];
            if first_tag != 0x00 {
                let first_name = read_nbt_string_payload(&mut probe)?;
                if first_name.is_empty() && !matches!(first_tag, 0x0a | 0x09) {
                    let arg = decode_nbt_translation_arg_from_tag(first_tag, &mut probe, depth)?;
                    if probe.take(1, 1)?[0] == 0x00 {
                        *r = probe;
                        return Ok(arg);
                    }
                }
            }
            Ok(TextTranslationArg::Component(decode_nbt_component_tag(
                0x0a,
                r,
                depth + 1,
            )?))
        }
        other => Err(MultiplayerPacketError::InvalidEnum(i32::from(other))),
    }
}

fn decode_nbt_score_contents(
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<TextScoreContents, MultiplayerPacketError> {
    let mut name: Option<String> = None;
    let mut objective: Option<String> = None;
    loop {
        let tag = r.take(1, 1)?[0];
        if tag == 0x00 {
            break;
        }
        let field = read_nbt_string_payload(r)?;
        match (tag, field.as_str()) {
            (0x08, "name") => name = Some(read_nbt_string_payload(r)?),
            (0x08, "objective") => objective = Some(read_nbt_string_payload(r)?),
            _ => {
                let _ = skip_nbt_tag_payload(tag, r, depth + 1)?;
            }
        }
    }
    Ok(TextScoreContents {
        name: name.ok_or(MultiplayerPacketError::InvalidIdentifier)?,
        objective: objective.ok_or(MultiplayerPacketError::InvalidIdentifier)?,
    })
}

fn decode_nbt_property_compound(
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<TextObjectProperty, MultiplayerPacketError> {
    let mut name: Option<String> = None;
    let mut value: Option<String> = None;
    let mut signature: Option<String> = None;
    loop {
        let tag = r.take(1, 1)?[0];
        if tag == 0x00 {
            break;
        }
        let field = read_nbt_string_payload(r)?;
        match (tag, field.as_str()) {
            (0x08, "name") => name = Some(read_nbt_string_payload(r)?),
            (0x08, "value") => value = Some(read_nbt_string_payload(r)?),
            (0x08, "signature") => signature = Some(read_nbt_string_payload(r)?),
            _ => {
                let _ = skip_nbt_tag_payload(tag, r, depth + 1)?;
            }
        }
    }
    let name = name.ok_or(MultiplayerPacketError::InvalidIdentifier)?;
    let value = value.ok_or(MultiplayerPacketError::InvalidIdentifier)?;
    check_utf16_limit(&name, 64)?;
    check_utf16_limit(&value, 32_767)?;
    if let Some(sig) = &signature {
        check_utf16_limit(sig, 1024)?;
    }
    Ok(TextObjectProperty {
        name,
        value,
        signature,
    })
}

fn decode_nbt_object_player_compound(
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<TextObjectPlayer, MultiplayerPacketError> {
    let mut name: Option<String> = None;
    let mut id: Option<[u8; 16]> = None;
    let mut properties: Vec<TextObjectProperty> = Vec::new();
    let mut texture: Option<String> = None;
    let mut cape: Option<String> = None;
    let mut elytra: Option<String> = None;
    let mut model: Option<String> = None;
    loop {
        let tag = r.take(1, 1)?[0];
        if tag == 0x00 {
            break;
        }
        let field = read_nbt_string_payload(r)?;
        match (tag, field.as_str()) {
            (0x08, "name") => {
                let s = read_nbt_string_payload(r)?;
                check_utf16_limit(&s, 16)?;
                name = Some(s);
            }
            (0x0b, "id") => {
                let len = read_i32_be(r)?;
                if len != 4 {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                let mut uuid = [0_u8; 16];
                uuid.copy_from_slice(r.take(16, 16)?);
                id = Some(uuid);
            }
            (0x09, "properties") => {
                let elem_tag = r.take(1, 1)?[0];
                let count = nonneg(read_i32_be(r)?)?;
                if count > 16 {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                if count > 0 && elem_tag != 0x0a {
                    return Err(MultiplayerPacketError::InvalidEnum(i32::from(elem_tag)));
                }
                for _ in 0..count {
                    properties.push(decode_nbt_property_compound(r, depth + 1)?);
                }
            }
            (0x0a, "properties") => loop {
                let child_tag = r.take(1, 1)?[0];
                if child_tag == 0x00 {
                    break;
                }
                let key = read_nbt_string_payload(r)?;
                check_utf16_limit(&key, 64)?;
                if child_tag != 0x09 {
                    return Err(MultiplayerPacketError::InvalidEnum(i32::from(child_tag)));
                }
                let elem_tag = r.take(1, 1)?[0];
                let count = nonneg(read_i32_be(r)?)?;
                if properties.len().saturating_add(count) > 16 {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                if count > 0 && elem_tag != 0x08 {
                    return Err(MultiplayerPacketError::InvalidEnum(i32::from(elem_tag)));
                }
                for _ in 0..count {
                    let val = read_nbt_string_payload(r)?;
                    check_utf16_limit(&val, 32_767)?;
                    properties.push(TextObjectProperty {
                        name: key.clone(),
                        value: val,
                        signature: None,
                    });
                }
            },
            (0x08, "texture") => {
                let s = read_nbt_string_payload(r)?;
                validate_identifier(&s)?;
                texture = Some(s);
            }
            (0x08, "cape") => {
                let s = read_nbt_string_payload(r)?;
                validate_identifier(&s)?;
                cape = Some(s);
            }
            (0x08, "elytra") => {
                let s = read_nbt_string_payload(r)?;
                validate_identifier(&s)?;
                elytra = Some(s);
            }
            (0x08, "model") => {
                let s = read_nbt_string_payload(r)?;
                if s != "wide" && s != "slim" {
                    return Err(MultiplayerPacketError::InvalidIdentifier);
                }
                model = Some(s);
            }
            _ => {
                let _ = skip_nbt_tag_payload(tag, r, depth + 1)?;
            }
        }
    }
    Ok(TextObjectPlayer::Profile {
        name,
        id,
        properties,
        texture,
        cape,
        elytra,
        model,
    })
}

fn decode_nbt_component_tag(
    tag_id: u8,
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<NbtTextComponent, MultiplayerPacketError> {
    if depth > 16 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    match tag_id {
        0x08 => Ok(NbtTextComponent::Plain(read_nbt_string_payload(r)?)),
        0x09 => {
            let elem_tag = r.take(1, 1)?[0];
            let count = nonneg(read_i32_be(r)?)?;
            if count == 0 || count > MAXIMUM_TEXT_LIST_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut items = Vec::with_capacity(count);
            for _ in 0..count {
                items.push(decode_nbt_component_tag(elem_tag, r, depth + 1)?);
            }
            let mut iter = items.into_iter();
            let first = iter.next().ok_or(MultiplayerPacketError::CollectionLimit)?;
            if count == 1 {
                return Ok(first);
            }
            let mut node = first.into_node();
            // Two bounded lists can overflow when combined. Let inventory preserve
            // the validated root as raw NBT if the flattened node cannot be encoded.
            if node.extra.len() + iter.len() > MAXIMUM_TEXT_LIST_ENTRIES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            node.extra.extend(iter);
            Ok(NbtTextComponent::Rich(Box::new(node)))
        }
        0x0a => {
            let mut node = TextComponentNode::default();
            let mut has_rich = false;
            let mut type_hint: Option<String> = None;
            let mut keybind: Option<String> = None;
            let mut score: Option<TextScoreContents> = None;
            let mut selector: Option<String> = None;
            let mut nbt_path: Option<String> = None;
            let mut nbt_interpret: Option<bool> = None;
            let mut nbt_plain: Option<bool> = None;
            let mut nbt_source_hint: Option<String> = None;
            let mut nbt_block: Option<String> = None;
            let mut nbt_entity: Option<String> = None;
            let mut nbt_storage: Option<String> = None;
            let mut separator: Option<NbtTextComponent> = None;
            let mut object_hint: Option<String> = None;
            let mut object_atlas: Option<String> = None;
            let mut object_sprite: Option<String> = None;
            let mut object_player: Option<TextObjectPlayer> = None;
            let mut object_hat: Option<bool> = None;
            let mut fallback_comp: Option<NbtTextComponent> = None;
            let mut fields = std::collections::BTreeSet::new();
            loop {
                let tag = r.take(1, 1)?[0];
                if tag == 0x00 {
                    break;
                }
                let name = read_nbt_string_payload(r)?;
                if !fields.insert(name.clone()) {
                    return Err(MultiplayerPacketError::InvalidIdentifier);
                }
                match (tag, name.as_str()) {
                    // NBT mixed lists wrap a literal as a single unnamed field.
                    (0x08, "") if fields.len() == 1 => {
                        let text = read_nbt_string_payload(r)?;
                        if r.take(1, 1)?[0] != 0 {
                            return Err(MultiplayerPacketError::InvalidIdentifier);
                        }
                        return Ok(NbtTextComponent::Plain(text));
                    }
                    (0x08, "text") => node.text = Some(read_nbt_string_payload(r)?),
                    (0x08, "translate") => {
                        node.translate = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08..=0x0a, "fallback") => {
                        fallback_comp = Some(decode_nbt_component_tag(tag, r, depth + 1)?);
                        has_rich = true;
                    }
                    (0x09, "with") => {
                        let elem_tag = r.take(1, 1)?[0];
                        let count = nonneg(read_i32_be(r)?)?;
                        if count > MAXIMUM_TEXT_LIST_ENTRIES {
                            return Err(MultiplayerPacketError::CollectionLimit);
                        }
                        let mut args = Vec::with_capacity(count);
                        for _ in 0..count {
                            args.push(decode_nbt_translation_arg_from_tag(elem_tag, r, depth + 1)?);
                        }
                        node.with = args;
                        has_rich = true;
                    }
                    (0x08, "keybind") => {
                        keybind = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x0a, "score") => {
                        score = Some(decode_nbt_score_contents(r, depth + 1)?);
                        has_rich = true;
                    }
                    (0x08, "selector") => {
                        selector = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08..=0x0a, "separator") => {
                        separator = Some(decode_nbt_component_tag(tag, r, depth + 1)?);
                        has_rich = true;
                    }
                    (0x08, "nbt") => {
                        nbt_path = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x01, "interpret") => {
                        nbt_interpret = Some(r.take(1, 1)?[0] != 0);
                        has_rich = true;
                    }
                    (0x01, "plain") => {
                        nbt_plain = Some(r.take(1, 1)?[0] != 0);
                        has_rich = true;
                    }
                    (0x08, "source") => {
                        nbt_source_hint = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08, "block") => {
                        nbt_block = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08, "entity") => {
                        nbt_entity = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08, "storage") => {
                        nbt_storage = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08, "object") => {
                        object_hint = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08, "atlas") => {
                        object_atlas = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08, "sprite") => {
                        object_sprite = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08, "player") => {
                        let s = read_nbt_string_payload(r)?;
                        check_utf16_limit(&s, 16)?;
                        object_player = Some(TextObjectPlayer::Name(s));
                        has_rich = true;
                    }
                    (0x0a, "player") => {
                        object_player = Some(decode_nbt_object_player_compound(r, depth + 1)?);
                        has_rich = true;
                    }
                    (0x01, "hat") => {
                        object_hat = Some(r.take(1, 1)?[0] != 0);
                        has_rich = true;
                    }
                    (0x09, "extra") => {
                        let elem_tag = r.take(1, 1)?[0];
                        let count = nonneg(read_i32_be(r)?)?;
                        if count > MAXIMUM_TEXT_LIST_ENTRIES {
                            return Err(MultiplayerPacketError::CollectionLimit);
                        }
                        let mut extras = Vec::with_capacity(count);
                        for _ in 0..count {
                            extras.push(decode_nbt_component_tag(elem_tag, r, depth + 1)?);
                        }
                        node.extra = extras;
                        has_rich = true;
                    }
                    (0x08, "color") => {
                        let color = read_nbt_string_payload(r)?;
                        if color.len() > 64 {
                            return Err(MultiplayerPacketError::TextLimit);
                        }
                        node.color = Some(color);
                    }
                    (0x03, "shadow_color") => {
                        node.shadow_color = Some(read_i32_be(r)?);
                        has_rich = true;
                    }
                    (0x01, "bold") => node.bold = Some(r.take(1, 1)?[0] != 0),
                    (0x01, "italic") => {
                        node.italic = Some(r.take(1, 1)?[0] != 0);
                        has_rich = true;
                    }
                    (0x01, "underlined") => {
                        node.underlined = Some(r.take(1, 1)?[0] != 0);
                        has_rich = true;
                    }
                    (0x01, "strikethrough") => {
                        node.strikethrough = Some(r.take(1, 1)?[0] != 0);
                        has_rich = true;
                    }
                    (0x01, "obfuscated") => {
                        node.obfuscated = Some(r.take(1, 1)?[0] != 0);
                        has_rich = true;
                    }
                    (0x08, "insertion") => {
                        node.insertion = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x08, "font") => {
                        node.font = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    (0x0a, "click_event" | "clickEvent") => {
                        node.click_event = Some(decode_nbt_click_event(r, depth + 1)?);
                        has_rich = true;
                    }
                    (0x0a, "hover_event" | "hoverEvent") => {
                        node.hover_event = Some(decode_nbt_hover_event(r, depth + 1)?);
                        has_rich = true;
                    }
                    (0x08, "type") => {
                        type_hint = Some(read_nbt_string_payload(r)?);
                        has_rich = true;
                    }
                    _ => return Err(MultiplayerPacketError::InvalidEnum(i32::from(tag))),
                }
            }
            if !has_rich {
                if let Some(text) = node.text {
                    return Ok(NbtTextComponent::Compound {
                        text,
                        color: node.color,
                        bold: node.bold,
                    });
                }
                return Err(MultiplayerPacketError::InvalidIdentifier);
            }

            let is_object = object_sprite.is_some() || object_player.is_some();
            if let Some(k) = keybind {
                node.keybind = Some(k);
            }
            if let Some(sc) = score {
                node.score = Some(sc);
            }
            if let Some(sel) = selector {
                node.selector = Some(TextSelectorContents {
                    selector: sel,
                    separator: separator.take().map(Box::new),
                });
            }
            if let Some(path) = nbt_path {
                let interpret = nbt_interpret.unwrap_or(false);
                let plain = nbt_plain.unwrap_or(false);
                if interpret && plain {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                let src_count = usize::from(nbt_block.is_some())
                    + usize::from(nbt_entity.is_some())
                    + usize::from(nbt_storage.is_some());
                if src_count != 1 {
                    return Err(MultiplayerPacketError::InvalidIdentifier);
                }
                let source = match (
                    nbt_source_hint.as_deref(),
                    nbt_block,
                    nbt_entity,
                    nbt_storage,
                ) {
                    (None | Some("block"), Some(b), None, None) => TextNbtSource::Block(b),
                    (None | Some("entity"), None, Some(e), None) => TextNbtSource::Entity(e),
                    (None | Some("storage"), None, None, Some(s)) => {
                        validate_identifier(&s)?;
                        TextNbtSource::Storage(s)
                    }
                    _ => return Err(MultiplayerPacketError::InvalidIdentifier),
                };
                node.nbt = Some(TextNbtContents {
                    path,
                    interpret,
                    plain,
                    separator: separator.take().map(Box::new),
                    source,
                });
            }
            if is_object {
                let info = match (
                    object_hint.as_deref(),
                    object_sprite,
                    object_atlas,
                    object_player,
                ) {
                    (None | Some("atlas"), Some(sprite), atlas, None) => {
                        validate_identifier(&sprite)?;
                        if let Some(a) = &atlas {
                            validate_identifier(a)?;
                        }
                        TextObjectInfo::Atlas { atlas, sprite }
                    }
                    (None | Some("player"), None, None, Some(player)) => TextObjectInfo::Player {
                        player,
                        hat: object_hat,
                    },
                    _ => return Err(MultiplayerPacketError::InvalidIdentifier),
                };
                node.object = Some(TextObjectContents {
                    info,
                    fallback: fallback_comp.take().map(Box::new),
                });
            } else if node.translate.is_some()
                && let Some(fb) = fallback_comp
            {
                match fb {
                    NbtTextComponent::Plain(s) => node.fallback = Some(s),
                    _ => return Err(MultiplayerPacketError::InvalidIdentifier),
                }
            }

            let content_count = usize::from(node.text.is_some())
                + usize::from(node.translate.is_some())
                + usize::from(node.keybind.is_some())
                + usize::from(node.score.is_some())
                + usize::from(node.selector.is_some())
                + usize::from(node.nbt.is_some())
                + usize::from(node.object.is_some());
            if content_count != 1 {
                return Err(MultiplayerPacketError::InvalidIdentifier);
            }
            if let Some(hint) = type_hint.as_deref() {
                let expected = if node.text.is_some() {
                    "text"
                } else if node.translate.is_some() {
                    "translatable"
                } else if node.keybind.is_some() {
                    "keybind"
                } else if node.score.is_some() {
                    "score"
                } else if node.selector.is_some() {
                    "selector"
                } else if node.nbt.is_some() {
                    "nbt"
                } else {
                    "object"
                };
                if hint != expected {
                    return Err(MultiplayerPacketError::InvalidIdentifier);
                }
            }
            Ok(NbtTextComponent::Rich(Box::new(node)))
        }
        other => Err(MultiplayerPacketError::InvalidEnum(i32::from(other))),
    }
}

fn decode_nbt_component(r: &mut Reader<'_>) -> Result<NbtTextComponent, MultiplayerPacketError> {
    let limits = NbtLimits {
        maximum_bytes: MAXIMUM_PAYLOAD_BYTES,
        maximum_depth: 16,
        maximum_tags: 1024,
        maximum_collection_length: MAXIMUM_TEXT_LIST_ENTRIES,
        maximum_string_bytes: MAXIMUM_CHAT_TEXT_BYTES,
    };
    let slice = r.remaining();
    let parsed = parse_prefix(slice, RootMode::UnnamedNetwork, limits)?;
    r.take(parsed.consumed, parsed.consumed)?;
    decode_component_root(parsed)
}

pub(crate) fn decode_component_root(
    parsed: ironleaf_nbt::ParsedRoot<'_>,
) -> Result<NbtTextComponent, MultiplayerPacketError> {
    let mut pr = Reader::new(parsed.payload);
    let comp = decode_nbt_component_tag(parsed.tag_id, &mut pr, 0)?;
    if !pr.remaining().is_empty() {
        return Err(MultiplayerPacketError::TrailingPayload);
    }
    Ok(comp)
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

fn read_i32_be(r: &mut Reader<'_>) -> Result<i32, MultiplayerPacketError> {
    Ok(read_u32_be(r)? as i32)
}

fn read_via_slice<T, F>(r: &mut Reader<'_>, f: F) -> Result<T, MultiplayerPacketError>
where
    F: FnOnce(&mut &[u8]) -> Result<T, InventoryCodecError>,
{
    let start = r.remaining();
    let start_len = start.len();
    let mut cursor = start;
    let val = f(&mut cursor)?;
    let consumed = start_len - cursor.len();
    r.take(consumed, consumed)?;
    Ok(val)
}

fn pack_section_pos(x: i32, y: i32, z: i32) -> Result<i64, MultiplayerPacketError> {
    if !(-2_097_152..=2_097_151).contains(&x)
        || !(-2_097_152..=2_097_151).contains(&z)
        || !(-524_288..=524_287).contains(&y)
    {
        return Err(MultiplayerPacketError::InvalidScalar);
    }
    let ux = u64::from(x as u32 & 0x3f_ffff);
    let uz = u64::from(z as u32 & 0x3f_ffff);
    let uy = u64::from(y as u32 & 0x0f_ffff);
    Ok(((ux << 42) | (uz << 20) | uy) as i64)
}

fn unpack_section_pos(raw: i64) -> [i32; 3] {
    let x = ((raw >> 42) << 42 >> 42) as i32;
    let z = ((((raw >> 20) & 0x3f_ffff) << 42) >> 42) as i32;
    let y = (((raw & 0x0f_ffff) << 44) >> 44) as i32;
    [x, y, z]
}

fn encode_sound_holder(
    out: &mut Vec<u8>,
    sound: &SoundHolder,
) -> Result<(), MultiplayerPacketError> {
    match sound {
        SoundHolder::Reference(id) => {
            if *id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let wire_id = id
                .checked_add(1)
                .ok_or(MultiplayerPacketError::InvalidScalar)?;
            push_varint(out, wire_id);
        }
        SoundHolder::Direct {
            location,
            fixed_range,
        } => {
            validate_identifier(location)?;
            push_varint(out, 0);
            push_string(out, location, 128)?;
            out.push(u8::from(fixed_range.is_some()));
            if let Some(range) = fixed_range {
                check_f32_arr(&[*range])?;
                out.extend_from_slice(&range.to_be_bytes());
            }
        }
    }
    Ok(())
}

fn decode_sound_holder(r: &mut Reader<'_>) -> Result<SoundHolder, MultiplayerPacketError> {
    let raw = r.varint()?;
    if raw < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    if raw == 0 {
        let location = read_string(r, 128, 128)?;
        validate_identifier(&location)?;
        let fixed_range = if read_bool(r)? {
            Some(read_f32_be(r)?)
        } else {
            None
        };
        Ok(SoundHolder::Direct {
            location,
            fixed_range,
        })
    } else {
        Ok(SoundHolder::Reference(raw - 1))
    }
}

fn encode_particle_data(
    out: &mut Vec<u8>,
    particle: &ParticleData,
) -> Result<(), MultiplayerPacketError> {
    match particle {
        ParticleData::Simple(id) => {
            if !(0..=127).contains(id) {
                return Err(MultiplayerPacketError::InvalidEnum(*id));
            }
            push_varint(out, *id);
        }
        ParticleData::Block {
            particle_id,
            block_state_id,
        } => {
            if !matches!(*particle_id, 1 | 2 | 36 | 121 | 125) {
                return Err(MultiplayerPacketError::InvalidEnum(*particle_id));
            }
            if *block_state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, *particle_id);
            push_varint(out, *block_state_id);
        }
        ParticleData::Dust { color, scale } => {
            check_f32_arr(&[*scale])?;
            push_varint(out, 21);
            out.extend_from_slice(&color.to_be_bytes());
            out.extend_from_slice(&scale.to_be_bytes());
        }
        ParticleData::DustColorTransition {
            from_color,
            to_color,
            scale,
        } => {
            check_f32_arr(&[*scale])?;
            push_varint(out, 22);
            out.extend_from_slice(&from_color.to_be_bytes());
            out.extend_from_slice(&to_color.to_be_bytes());
            out.extend_from_slice(&scale.to_be_bytes());
        }
        ParticleData::Spell {
            particle_id,
            color,
            power,
        } => {
            if !matches!(*particle_id, 23 | 56) {
                return Err(MultiplayerPacketError::InvalidEnum(*particle_id));
            }
            check_f32_arr(&[*power])?;
            push_varint(out, *particle_id);
            out.extend_from_slice(&color.to_be_bytes());
            out.extend_from_slice(&power.to_be_bytes());
        }
        ParticleData::Color { particle_id, color } => {
            if !matches!(*particle_id, 28 | 46 | 52) {
                return Err(MultiplayerPacketError::InvalidEnum(*particle_id));
            }
            push_varint(out, *particle_id);
            out.extend_from_slice(&color.to_be_bytes());
        }
        ParticleData::Power { particle_id, power } => {
            if *particle_id != 15 {
                return Err(MultiplayerPacketError::InvalidEnum(*particle_id));
            }
            check_f32_arr(&[*power])?;
            push_varint(out, *particle_id);
            out.extend_from_slice(&power.to_be_bytes());
        }
        ParticleData::SculkCharge { roll } => {
            check_f32_arr(&[*roll])?;
            push_varint(out, 48);
            out.extend_from_slice(&roll.to_be_bytes());
        }
        ParticleData::Item { item } => {
            push_varint(out, 57);
            append_vanilla_template_to(out, item)?;
        }
        ParticleData::Vibration {
            destination,
            arrival_in_ticks,
        } => {
            if *arrival_in_ticks < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, 58);
            match destination {
                PositionSource::Block([x, y, z]) => {
                    push_varint(out, 0);
                    let packed = packed_position::pack(*x, *y, *z)?;
                    out.extend_from_slice(&packed.to_be_bytes());
                }
                PositionSource::Entity {
                    entity_id,
                    y_offset,
                } => {
                    check_f32_arr(&[*y_offset])?;
                    push_varint(out, 1);
                    push_varint(out, *entity_id);
                    out.extend_from_slice(&y_offset.to_be_bytes());
                }
            }
            push_varint(out, *arrival_in_ticks);
        }
        ParticleData::Trail {
            target,
            color,
            duration,
        } => {
            check_f64_arr(target)?;
            if *duration < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, 59);
            for coord in target {
                out.extend_from_slice(&coord.to_be_bytes());
            }
            out.extend_from_slice(&color.to_be_bytes());
            push_varint(out, *duration);
        }
        ParticleData::Shriek { delay } => {
            if *delay < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, 115);
            push_varint(out, *delay);
        }
        ParticleData::Geyser {
            particle_id,
            water_blocks,
        } => {
            if !matches!(*particle_id, 7 | 10) {
                return Err(MultiplayerPacketError::InvalidEnum(*particle_id));
            }
            push_varint(out, *particle_id);
            out.extend_from_slice(&water_blocks.to_be_bytes());
        }
        ParticleData::GeyserBase {
            particle_id,
            water_blocks,
            burst_impulse_base,
        } => {
            if !matches!(*particle_id, 8 | 9) {
                return Err(MultiplayerPacketError::InvalidEnum(*particle_id));
            }
            check_f32_arr(&[*burst_impulse_base])?;
            push_varint(out, *particle_id);
            out.extend_from_slice(&water_blocks.to_be_bytes());
            out.extend_from_slice(&burst_impulse_base.to_be_bytes());
        }
    }
    Ok(())
}

fn decode_particle_data(r: &mut Reader<'_>) -> Result<ParticleData, MultiplayerPacketError> {
    let id = r.varint()?;
    if !(0..=127).contains(&id) {
        return Err(MultiplayerPacketError::InvalidEnum(id));
    }
    match id {
        1 | 2 | 36 | 121 | 125 => {
            let block_state_id = r.varint()?;
            if block_state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(ParticleData::Block {
                particle_id: id,
                block_state_id,
            })
        }
        21 => Ok(ParticleData::Dust {
            color: read_i32_be(r)?,
            scale: read_f32_be(r)?,
        }),
        22 => Ok(ParticleData::DustColorTransition {
            from_color: read_i32_be(r)?,
            to_color: read_i32_be(r)?,
            scale: read_f32_be(r)?,
        }),
        23 | 56 => Ok(ParticleData::Spell {
            particle_id: id,
            color: read_i32_be(r)?,
            power: read_f32_be(r)?,
        }),
        28 | 46 | 52 => Ok(ParticleData::Color {
            particle_id: id,
            color: read_i32_be(r)?,
        }),
        15 => Ok(ParticleData::Power {
            particle_id: id,
            power: read_f32_be(r)?,
        }),
        48 => Ok(ParticleData::SculkCharge {
            roll: read_f32_be(r)?,
        }),
        57 => {
            let item = read_via_slice(r, read_vanilla_template_from)?;
            Ok(ParticleData::Item { item })
        }
        58 => {
            let source_type = r.varint()?;
            let destination = match source_type {
                0 => {
                    let p = packed_position::unpack(read_i64_be(r)?);
                    PositionSource::Block([p.x, p.y, p.z])
                }
                1 => PositionSource::Entity {
                    entity_id: r.varint()?,
                    y_offset: read_f32_be(r)?,
                },
                other => return Err(MultiplayerPacketError::InvalidEnum(other)),
            };
            let arrival_in_ticks = r.varint()?;
            if arrival_in_ticks < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(ParticleData::Vibration {
                destination,
                arrival_in_ticks,
            })
        }
        59 => {
            let target = [read_f64_be(r)?, read_f64_be(r)?, read_f64_be(r)?];
            let color = read_i32_be(r)?;
            let duration = r.varint()?;
            if duration < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(ParticleData::Trail {
                target,
                color,
                duration,
            })
        }
        115 => {
            let delay = r.varint()?;
            if delay < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(ParticleData::Shriek { delay })
        }
        7 | 10 => Ok(ParticleData::Geyser {
            particle_id: id,
            water_blocks: read_i32_be(r)?,
        }),
        8 | 9 => Ok(ParticleData::GeyserBase {
            particle_id: id,
            water_blocks: read_i32_be(r)?,
            burst_impulse_base: read_f32_be(r)?,
        }),
        simple_id => Ok(ParticleData::Simple(simple_id)),
    }
}

fn encode_merchant_cost(
    out: &mut Vec<u8>,
    cost: &MerchantItemCost,
) -> Result<(), MultiplayerPacketError> {
    if cost.item_id < 0 || cost.count <= 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    push_varint(out, cost.item_id);
    push_varint(out, cost.count);
    append_vanilla_exact_predicate_to(out, &cost.components)?;
    Ok(())
}

fn decode_merchant_cost(r: &mut Reader<'_>) -> Result<MerchantItemCost, MultiplayerPacketError> {
    let item_id = r.varint()?;
    let count = r.varint()?;
    if item_id < 0 || count <= 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let components = read_via_slice(r, read_vanilla_exact_predicate_from)?;
    Ok(MerchantItemCost {
        item_id,
        count,
        components,
    })
}

fn encode_holder_set(out: &mut Vec<u8>, set: &HolderSetWire) -> Result<(), MultiplayerPacketError> {
    match set {
        HolderSetWire::Tag(tag) => {
            validate_identifier(tag)?;
            push_varint(out, 0);
            push_string(out, tag, 128)?;
        }
        HolderSetWire::Direct(ids) => {
            if ids.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let len_plus_one = i32::try_from(ids.len() + 1)
                .map_err(|_| MultiplayerPacketError::CollectionLimit)?;
            push_varint(out, len_plus_one);
            for id in ids {
                if *id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                push_varint(out, *id);
            }
        }
    }
    Ok(())
}

fn decode_holder_set(r: &mut Reader<'_>) -> Result<HolderSetWire, MultiplayerPacketError> {
    let raw = r.varint()?;
    if raw < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    if raw == 0 {
        let tag = read_string(r, 128, 128)?;
        validate_identifier(&tag)?;
        Ok(HolderSetWire::Tag(tag))
    } else {
        let len = (raw - 1) as usize;
        if len > r.remaining().len() {
            return Err(MultiplayerPacketError::CollectionLimit);
        }
        let mut ids = frame_list(len);
        for _ in 0..len {
            let id = r.varint()?;
            if id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ids.push(id);
        }
        Ok(HolderSetWire::Direct(ids))
    }
}

fn encode_slot_display(
    out: &mut Vec<u8>,
    display: &SlotDisplayWire,
    depth: usize,
) -> Result<(), MultiplayerPacketError> {
    if depth >= 8 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    match display {
        SlotDisplayWire::Empty => push_varint(out, 0),
        SlotDisplayWire::AnyFuel => push_varint(out, 1),
        SlotDisplayWire::WithAnyPotion(inner) => {
            push_varint(out, 2);
            encode_slot_display(out, inner, depth + 1)?;
        }
        SlotDisplayWire::OnlyWithComponent {
            source,
            component_type_id,
        } => {
            if *component_type_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, 3);
            encode_slot_display(out, source, depth + 1)?;
            push_varint(out, *component_type_id);
        }
        SlotDisplayWire::Item(item_id) => {
            if *item_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, 4);
            push_varint(out, *item_id);
        }
        SlotDisplayWire::ItemStack(stack) => {
            push_varint(out, 5);
            append_vanilla_template_to(out, stack)?;
        }
        SlotDisplayWire::Tag(set) => {
            push_varint(out, 6);
            encode_holder_set(out, set)?;
        }
        SlotDisplayWire::Dyed { dye, target } => {
            push_varint(out, 7);
            encode_slot_display(out, dye, depth + 1)?;
            encode_slot_display(out, target, depth + 1)?;
        }
        SlotDisplayWire::SmithingTrim {
            base,
            material,
            trim_pattern,
        } => {
            push_varint(out, 8);
            encode_slot_display(out, base, depth + 1)?;
            encode_slot_display(out, material, depth + 1)?;
            match trim_pattern {
                TrimPatternHolder::Reference(id) => {
                    if *id < 0 {
                        return Err(MultiplayerPacketError::NegativeValue);
                    }
                    push_varint(out, id + 1);
                }
                TrimPatternHolder::Direct {
                    asset_id,
                    description,
                    decal,
                } => {
                    validate_identifier(asset_id)?;
                    push_varint(out, 0);
                    push_string(out, asset_id, 128)?;
                    encode_nbt_component(out, description)?;
                    out.push(u8::from(*decal));
                }
            }
        }
        SlotDisplayWire::WithRemainder { input, remainder } => {
            push_varint(out, 9);
            encode_slot_display(out, input, depth + 1)?;
            encode_slot_display(out, remainder, depth + 1)?;
        }
        SlotDisplayWire::Composite(items) => {
            if items.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(out, 10);
            push_varint(out, items.len() as i32);
            for item in items {
                check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                encode_slot_display(out, item, depth + 1)?;
            }
        }
    }
    Ok(())
}

fn decode_slot_display(
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<SlotDisplayWire, MultiplayerPacketError> {
    if depth >= 8 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    match r.varint()? {
        0 => Ok(SlotDisplayWire::Empty),
        1 => Ok(SlotDisplayWire::AnyFuel),
        2 => Ok(SlotDisplayWire::WithAnyPotion(Box::new(
            decode_slot_display(r, depth + 1)?,
        ))),
        3 => {
            let source = Box::new(decode_slot_display(r, depth + 1)?);
            let component_type_id = r.varint()?;
            if component_type_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(SlotDisplayWire::OnlyWithComponent {
                source,
                component_type_id,
            })
        }
        4 => {
            let item_id = r.varint()?;
            if item_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(SlotDisplayWire::Item(item_id))
        }
        5 => {
            let stack = read_via_slice(r, read_vanilla_template_from)?;
            Ok(SlotDisplayWire::ItemStack(stack))
        }
        6 => Ok(SlotDisplayWire::Tag(decode_holder_set(r)?)),
        7 => Ok(SlotDisplayWire::Dyed {
            dye: Box::new(decode_slot_display(r, depth + 1)?),
            target: Box::new(decode_slot_display(r, depth + 1)?),
        }),
        8 => {
            let base = Box::new(decode_slot_display(r, depth + 1)?);
            let material = Box::new(decode_slot_display(r, depth + 1)?);
            let raw_pat = r.varint()?;
            if raw_pat < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let trim_pattern = if raw_pat == 0 {
                let asset_id = read_string(r, 128, 128)?;
                validate_identifier(&asset_id)?;
                let description = decode_nbt_component(r)?;
                let decal = read_bool(r)?;
                TrimPatternHolder::Direct {
                    asset_id,
                    description,
                    decal,
                }
            } else {
                TrimPatternHolder::Reference(raw_pat - 1)
            };
            Ok(SlotDisplayWire::SmithingTrim {
                base,
                material,
                trim_pattern,
            })
        }
        9 => Ok(SlotDisplayWire::WithRemainder {
            input: Box::new(decode_slot_display(r, depth + 1)?),
            remainder: Box::new(decode_slot_display(r, depth + 1)?),
        }),
        10 => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut items = frame_list(len);
            for _ in 0..len {
                items.push(decode_slot_display(r, depth + 1)?);
            }
            Ok(SlotDisplayWire::Composite(items))
        }
        other => Err(MultiplayerPacketError::InvalidEnum(other)),
    }
}

pub fn encode_vanilla_container_set_content(
    container_id: i32,
    state_id: i32,
    items: &[Option<VanillaItemStack>],
    carried: Option<&VanillaItemStack>,
) -> Result<Vec<u8>, MultiplayerPacketError> {
    if container_id < 0 || state_id < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    if items.len() > MAXIMUM_PAYLOAD_BYTES {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut out = Vec::new();
    push_varint(&mut out, container_id);
    push_varint(&mut out, state_id);
    push_varint(&mut out, items.len() as i32);
    for item in items {
        check_frame_size(out.len(), MAXIMUM_PAYLOAD_BYTES)?;
        append_vanilla_optional_stack_to(&mut out, item.as_ref())?;
    }
    append_vanilla_optional_stack_to(&mut out, carried)?;
    if out.len() > MAXIMUM_PAYLOAD_BYTES {
        return Err(MultiplayerPacketError::PayloadLimit);
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
pub struct VanillaContainerSetContent {
    pub container_id: i32,
    pub state_id: i32,
    pub items: Vec<Option<VanillaItemStack>>,
    pub carried: Option<VanillaItemStack>,
}

pub fn decode_vanilla_container_set_content(
    payload: &[u8],
) -> Result<VanillaContainerSetContent, MultiplayerPacketError> {
    if payload.len() > MAXIMUM_PAYLOAD_BYTES {
        return Err(MultiplayerPacketError::PayloadLimit);
    }
    let mut r = Reader::new(payload);
    let container_id = r.varint()?;
    let state_id = r.varint()?;
    if container_id < 0 || state_id < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let len = nonneg(r.varint()?)?;
    if len > r.remaining().len() {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut items = frame_list(len);
    for _ in 0..len {
        items.push(read_via_slice(&mut r, read_vanilla_optional_stack_from)?);
    }
    let carried = read_via_slice(&mut r, read_vanilla_optional_stack_from)?;
    if !r.remaining().is_empty() {
        return Err(MultiplayerPacketError::TrailingPayload);
    }
    Ok(VanillaContainerSetContent {
        container_id,
        state_id,
        items,
        carried,
    })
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
    item: Option<&SlotItemStack>,
) -> Result<(), MultiplayerPacketError> {
    match item {
        None => push_varint(out, 0),
        Some(stack) => {
            let vanilla = stack.to_vanilla()?;
            append_vanilla_optional_stack_to(out, Some(&vanilla))?;
        }
    }
    Ok(())
}

fn decode_optional_slot_stack(
    r: &mut Reader<'_>,
) -> Result<Option<SlotItemStack>, MultiplayerPacketError> {
    Ok(read_via_slice(r, read_vanilla_optional_stack_from)?
        .map(|v| SlotItemStack::from_vanilla(&v)))
}

fn encode_profile_properties(
    out: &mut Vec<u8>,
    properties: &[ProfileProperty],
) -> Result<(), MultiplayerPacketError> {
    if properties.len() > 16 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    push_varint(out, properties.len() as i32);
    for prop in properties {
        push_string(out, &prop.name, 64)?;
        push_string(out, &prop.value, 32_767)?;
        out.push(u8::from(prop.signature.is_some()));
        if let Some(sig) = &prop.signature {
            push_string(out, sig, 1024)?;
        }
    }
    Ok(())
}

fn decode_profile_properties(
    r: &mut Reader<'_>,
) -> Result<Vec<ProfileProperty>, MultiplayerPacketError> {
    let count = nonneg(r.varint()?)?;
    if count > 16 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut props = Vec::with_capacity(count);
    for _ in 0..count {
        let name = read_string(r, 64, 64)?;
        let value = read_string(r, 32_767, 32_767)?;
        let sig = if read_bool(r)? {
            Some(read_string(r, 1024, 1024)?)
        } else {
            None
        };
        props.push(ProfileProperty {
            name,
            value,
            signature: sig,
        });
    }
    Ok(props)
}

fn encode_entity_data_value(
    out: &mut Vec<u8>,
    value: &EntityDataValue,
) -> Result<(), MultiplayerPacketError> {
    match value {
        EntityDataValue::Byte(v) => out.push(*v as u8),
        EntityDataValue::Int(v) => push_varint(out, *v),
        EntityDataValue::Long(v) => push_varlong(out, *v),
        EntityDataValue::Float(v) => {
            check_f32_arr(&[*v])?;
            out.extend_from_slice(&v.to_be_bytes());
        }
        EntityDataValue::String(s) => push_string(out, s, 32_767)?,
        EntityDataValue::Component(comp) => encode_nbt_component(out, comp)?,
        EntityDataValue::OptionalComponent(opt) => {
            out.push(u8::from(opt.is_some()));
            if let Some(comp) = opt {
                encode_nbt_component(out, comp)?;
            }
        }
        EntityDataValue::ItemStack(opt) => {
            append_vanilla_optional_stack_to(out, opt.as_ref())?;
        }
        EntityDataValue::Boolean(b) => out.push(u8::from(*b)),
        EntityDataValue::Rotations(rot) => {
            check_f32_arr(rot)?;
            for v in rot {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        EntityDataValue::BlockPos([x, y, z]) => {
            let packed = packed_position::pack(*x, *y, *z)?;
            out.extend_from_slice(&packed.to_be_bytes());
        }
        EntityDataValue::OptionalBlockPos(opt) => {
            out.push(u8::from(opt.is_some()));
            if let Some([x, y, z]) = opt {
                let packed = packed_position::pack(*x, *y, *z)?;
                out.extend_from_slice(&packed.to_be_bytes());
            }
        }
        EntityDataValue::Direction(dir) => push_varint(out, *dir as i32),
        EntityDataValue::OptionalLivingEntityReference(opt) => {
            out.push(u8::from(opt.is_some()));
            if let Some(uuid) = opt {
                out.extend_from_slice(uuid);
            }
        }
        EntityDataValue::BlockState(id) => {
            if *id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, *id);
        }
        EntityDataValue::OptionalBlockState(opt) => match opt {
            None => push_varint(out, 0),
            Some(id) => {
                if *id <= 0 {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                push_varint(out, *id);
            }
        },
        EntityDataValue::Particle(p) => encode_particle_data(out, p)?,
        EntityDataValue::Particles(list) => {
            if list.len() > MAXIMUM_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(out, list.len() as i32);
            for p in list {
                encode_particle_data(out, p)?;
            }
        }
        EntityDataValue::VillagerData(data) => {
            if data.villager_type < 0 || data.profession < 0 || data.level < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, data.villager_type);
            push_varint(out, data.profession);
            push_varint(out, data.level);
        }
        EntityDataValue::OptionalUnsignedInt(opt) => match opt {
            None => push_varint(out, 0),
            Some(val) => {
                let wire = i32::try_from(*val)
                    .ok()
                    .and_then(|v| v.checked_add(1))
                    .ok_or(MultiplayerPacketError::InvalidScalar)?;
                push_varint(out, wire);
            }
        },
        EntityDataValue::Pose(pose) => push_varint(out, i32::from(*pose as u8)),
        EntityDataValue::CatVariant(id)
        | EntityDataValue::CatSoundVariant(id)
        | EntityDataValue::CowVariant(id)
        | EntityDataValue::CowSoundVariant(id)
        | EntityDataValue::WolfVariant(id)
        | EntityDataValue::WolfSoundVariant(id)
        | EntityDataValue::FrogVariant(id)
        | EntityDataValue::PigVariant(id)
        | EntityDataValue::PigSoundVariant(id)
        | EntityDataValue::ChickenVariant(id)
        | EntityDataValue::ChickenSoundVariant(id)
        | EntityDataValue::ZombieNautilusVariant(id) => {
            if *id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, *id);
        }
        EntityDataValue::OptionalGlobalPos(opt) => {
            out.push(u8::from(opt.is_some()));
            if let Some(gpos) = opt {
                validate_identifier(&gpos.dimension)?;
                push_string(out, &gpos.dimension, 128)?;
                let packed = packed_position::pack(gpos.pos[0], gpos.pos[1], gpos.pos[2])?;
                out.extend_from_slice(&packed.to_be_bytes());
            }
        }
        EntityDataValue::PaintingVariant(holder) => match holder {
            PaintingVariantHolder::Reference(id) => {
                if *id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                let wire_id = id
                    .checked_add(1)
                    .ok_or(MultiplayerPacketError::InvalidScalar)?;
                push_varint(out, wire_id);
            }
            PaintingVariantHolder::Direct(direct) => {
                if direct.width <= 0 || direct.height <= 0 {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                validate_identifier(&direct.asset_id)?;
                push_varint(out, 0);
                push_varint(out, direct.width);
                push_varint(out, direct.height);
                push_string(out, &direct.asset_id, 128)?;
                out.push(u8::from(direct.title.is_some()));
                if let Some(title) = &direct.title {
                    encode_nbt_component(out, title)?;
                }
                out.push(u8::from(direct.author.is_some()));
                if let Some(author) = &direct.author {
                    encode_nbt_component(out, author)?;
                }
            }
        },
        EntityDataValue::SnifferState(s) => push_varint(out, i32::from(*s as u8)),
        EntityDataValue::ArmadilloState(s) => push_varint(out, i32::from(*s as u8)),
        EntityDataValue::CopperGolemState(s) => push_varint(out, i32::from(*s as u8)),
        EntityDataValue::WeatheringCopperState(s) => push_varint(out, i32::from(*s as u8)),
        EntityDataValue::Vector3(vec) => {
            check_f32_arr(vec)?;
            for v in vec {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        EntityDataValue::Quaternion(quat) => {
            check_f32_arr(quat)?;
            for v in quat {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        EntityDataValue::ResolvableProfile(profile) => {
            match &profile.content {
                ResolvableProfileContent::Resolved {
                    id,
                    name,
                    properties,
                } => {
                    out.push(1);
                    out.extend_from_slice(id);
                    push_string(out, name, 16)?;
                    encode_profile_properties(out, properties)?;
                }
                ResolvableProfileContent::Partial {
                    name,
                    id,
                    properties,
                } => {
                    out.push(0);
                    out.push(u8::from(name.is_some()));
                    if let Some(name) = name {
                        push_string(out, name, 16)?;
                    }
                    out.push(u8::from(id.is_some()));
                    if let Some(id) = id {
                        out.extend_from_slice(id);
                    }
                    encode_profile_properties(out, properties)?;
                }
            }
            for tex in [
                &profile.skin_patch.body,
                &profile.skin_patch.cape,
                &profile.skin_patch.elytra,
            ] {
                out.push(u8::from(tex.is_some()));
                if let Some(loc) = tex {
                    validate_identifier(loc)?;
                    push_string(out, loc, 128)?;
                }
            }
            out.push(u8::from(profile.skin_patch.model.is_some()));
            if let Some(model) = profile.skin_patch.model {
                out.push(u8::from(model == PlayerModelKind::Slim));
            }
        }
        EntityDataValue::HumanoidArm(arm) => push_varint(out, i32::from(*arm as u8)),
        EntityDataValue::DyeColor(color) => {
            if *color > 15 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(*color)));
            }
            push_varint(out, i32::from(*color));
        }
    }
    Ok(())
}

fn decode_entity_data_value(
    serializer_id: i32,
    r: &mut Reader<'_>,
) -> Result<EntityDataValue, MultiplayerPacketError> {
    match serializer_id {
        entity_data_serializer::BYTE => Ok(EntityDataValue::Byte(r.take(1, 1)?[0] as i8)),
        entity_data_serializer::INT => Ok(EntityDataValue::Int(r.varint()?)),
        entity_data_serializer::LONG => Ok(EntityDataValue::Long(read_varlong(r)?)),
        entity_data_serializer::FLOAT => Ok(EntityDataValue::Float(read_f32_be(r)?)),
        entity_data_serializer::STRING => {
            Ok(EntityDataValue::String(read_string(r, 32_767, 32_767)?))
        }
        entity_data_serializer::COMPONENT => {
            Ok(EntityDataValue::Component(decode_nbt_component(r)?))
        }
        entity_data_serializer::OPTIONAL_COMPONENT => {
            let opt = if read_bool(r)? {
                Some(decode_nbt_component(r)?)
            } else {
                None
            };
            Ok(EntityDataValue::OptionalComponent(opt))
        }
        entity_data_serializer::ITEM_STACK => Ok(EntityDataValue::ItemStack(read_via_slice(
            r,
            read_vanilla_optional_stack_from,
        )?)),
        entity_data_serializer::BOOLEAN => Ok(EntityDataValue::Boolean(read_bool(r)?)),
        entity_data_serializer::ROTATIONS => Ok(EntityDataValue::Rotations([
            read_f32_be(r)?,
            read_f32_be(r)?,
            read_f32_be(r)?,
        ])),
        entity_data_serializer::BLOCK_POS => {
            let p = packed_position::unpack(read_i64_be(r)?);
            Ok(EntityDataValue::BlockPos([p.x, p.y, p.z]))
        }
        entity_data_serializer::OPTIONAL_BLOCK_POS => {
            let opt = if read_bool(r)? {
                let p = packed_position::unpack(read_i64_be(r)?);
                Some([p.x, p.y, p.z])
            } else {
                None
            };
            Ok(EntityDataValue::OptionalBlockPos(opt))
        }
        entity_data_serializer::DIRECTION => Ok(EntityDataValue::Direction(Direction::from_i32(
            r.varint()?,
        )?)),
        entity_data_serializer::OPTIONAL_LIVING_ENTITY_REFERENCE => {
            let opt = if read_bool(r)? {
                let mut uuid = [0_u8; 16];
                uuid.copy_from_slice(r.take(16, 16)?);
                Some(uuid)
            } else {
                None
            };
            Ok(EntityDataValue::OptionalLivingEntityReference(opt))
        }
        entity_data_serializer::BLOCK_STATE => {
            let id = r.varint()?;
            if id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(EntityDataValue::BlockState(id))
        }
        entity_data_serializer::OPTIONAL_BLOCK_STATE => {
            let id = r.varint()?;
            if id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(EntityDataValue::OptionalBlockState((id > 0).then_some(id)))
        }
        entity_data_serializer::PARTICLE => Ok(EntityDataValue::Particle(decode_particle_data(r)?)),
        entity_data_serializer::PARTICLES => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut list = frame_list(len);
            for _ in 0..len {
                list.push(decode_particle_data(r)?);
            }
            Ok(EntityDataValue::Particles(list))
        }
        entity_data_serializer::VILLAGER_DATA => {
            let villager_type = r.varint()?;
            let profession = r.varint()?;
            let level = r.varint()?;
            if villager_type < 0 || profession < 0 || level < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(EntityDataValue::VillagerData(VillagerDataWire {
                villager_type,
                profession,
                level,
            }))
        }
        entity_data_serializer::OPTIONAL_UNSIGNED_INT => {
            let raw = r.varint()?;
            if raw < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(EntityDataValue::OptionalUnsignedInt(if raw == 0 {
                None
            } else {
                Some((raw - 1) as u32)
            }))
        }
        entity_data_serializer::POSE => {
            Ok(EntityDataValue::Pose(EntityPose::from_i32(r.varint()?)?))
        }
        id @ entity_data_serializer::CAT_VARIANT
            ..=entity_data_serializer::ZOMBIE_NAUTILUS_VARIANT => {
            let reg_id = r.varint()?;
            if reg_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            Ok(match id {
                entity_data_serializer::CAT_VARIANT => EntityDataValue::CatVariant(reg_id),
                entity_data_serializer::CAT_SOUND_VARIANT => {
                    EntityDataValue::CatSoundVariant(reg_id)
                }
                entity_data_serializer::COW_VARIANT => EntityDataValue::CowVariant(reg_id),
                entity_data_serializer::COW_SOUND_VARIANT => {
                    EntityDataValue::CowSoundVariant(reg_id)
                }
                entity_data_serializer::WOLF_VARIANT => EntityDataValue::WolfVariant(reg_id),
                entity_data_serializer::WOLF_SOUND_VARIANT => {
                    EntityDataValue::WolfSoundVariant(reg_id)
                }
                entity_data_serializer::FROG_VARIANT => EntityDataValue::FrogVariant(reg_id),
                entity_data_serializer::PIG_VARIANT => EntityDataValue::PigVariant(reg_id),
                entity_data_serializer::PIG_SOUND_VARIANT => {
                    EntityDataValue::PigSoundVariant(reg_id)
                }
                entity_data_serializer::CHICKEN_VARIANT => EntityDataValue::ChickenVariant(reg_id),
                entity_data_serializer::CHICKEN_SOUND_VARIANT => {
                    EntityDataValue::ChickenSoundVariant(reg_id)
                }
                _ => EntityDataValue::ZombieNautilusVariant(reg_id),
            })
        }
        entity_data_serializer::OPTIONAL_GLOBAL_POS => {
            let opt = if read_bool(r)? {
                let dimension = read_string(r, 128, 128)?;
                validate_identifier(&dimension)?;
                let p = packed_position::unpack(read_i64_be(r)?);
                Some(GlobalPosWire {
                    dimension,
                    pos: [p.x, p.y, p.z],
                })
            } else {
                None
            };
            Ok(EntityDataValue::OptionalGlobalPos(opt))
        }
        entity_data_serializer::PAINTING_VARIANT => {
            let raw = r.varint()?;
            if raw < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let holder = if raw == 0 {
                let width = r.varint()?;
                let height = r.varint()?;
                if width <= 0 || height <= 0 {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                let asset_id = read_string(r, 128, 128)?;
                validate_identifier(&asset_id)?;
                let title = if read_bool(r)? {
                    Some(decode_nbt_component(r)?)
                } else {
                    None
                };
                let author = if read_bool(r)? {
                    Some(decode_nbt_component(r)?)
                } else {
                    None
                };
                PaintingVariantHolder::Direct(PaintingVariantDirect {
                    width,
                    height,
                    asset_id,
                    title,
                    author,
                })
            } else {
                PaintingVariantHolder::Reference(raw - 1)
            };
            Ok(EntityDataValue::PaintingVariant(holder))
        }
        entity_data_serializer::SNIFFER_STATE => Ok(EntityDataValue::SnifferState(
            SnifferState::from_i32(r.varint()?)?,
        )),
        entity_data_serializer::ARMADILLO_STATE => Ok(EntityDataValue::ArmadilloState(
            ArmadilloState::from_i32(r.varint()?)?,
        )),
        entity_data_serializer::COPPER_GOLEM_STATE => Ok(EntityDataValue::CopperGolemState(
            CopperGolemState::from_i32(r.varint()?)?,
        )),
        entity_data_serializer::WEATHERING_COPPER_STATE => Ok(
            EntityDataValue::WeatheringCopperState(WeatheringCopperState::from_i32(r.varint()?)?),
        ),
        entity_data_serializer::VECTOR3 => Ok(EntityDataValue::Vector3([
            read_f32_be(r)?,
            read_f32_be(r)?,
            read_f32_be(r)?,
        ])),
        entity_data_serializer::QUATERNION => Ok(EntityDataValue::Quaternion([
            read_f32_be(r)?,
            read_f32_be(r)?,
            read_f32_be(r)?,
            read_f32_be(r)?,
        ])),
        entity_data_serializer::RESOLVABLE_PROFILE => {
            let content = if read_bool(r)? {
                let mut id = [0_u8; 16];
                id.copy_from_slice(r.take(16, 16)?);
                let name = read_string(r, 16, 16)?;
                let properties = decode_profile_properties(r)?;
                ResolvableProfileContent::Resolved {
                    id,
                    name,
                    properties,
                }
            } else {
                let name = if read_bool(r)? {
                    Some(read_string(r, 16, 16)?)
                } else {
                    None
                };
                let id = if read_bool(r)? {
                    let mut uuid = [0_u8; 16];
                    uuid.copy_from_slice(r.take(16, 16)?);
                    Some(uuid)
                } else {
                    None
                };
                let properties = decode_profile_properties(r)?;
                ResolvableProfileContent::Partial {
                    name,
                    id,
                    properties,
                }
            };
            let body = if read_bool(r)? {
                let s = read_string(r, 128, 128)?;
                validate_identifier(&s)?;
                Some(s)
            } else {
                None
            };
            let cape = if read_bool(r)? {
                let s = read_string(r, 128, 128)?;
                validate_identifier(&s)?;
                Some(s)
            } else {
                None
            };
            let elytra = if read_bool(r)? {
                let s = read_string(r, 128, 128)?;
                validate_identifier(&s)?;
                Some(s)
            } else {
                None
            };
            let model = if read_bool(r)? {
                Some(if read_bool(r)? {
                    PlayerModelKind::Slim
                } else {
                    PlayerModelKind::Wide
                })
            } else {
                None
            };
            Ok(EntityDataValue::ResolvableProfile(ResolvableProfileWire {
                content,
                skin_patch: PlayerSkinPatchWire {
                    body,
                    cape,
                    elytra,
                    model,
                },
            }))
        }
        entity_data_serializer::HUMANOID_ARM => Ok(EntityDataValue::HumanoidArm(
            HumanoidArm::from_i32(r.varint()?)?,
        )),
        entity_data_serializer::DYE_COLOR => {
            let c = r.varint()?;
            if !(0..=15).contains(&c) {
                return Err(MultiplayerPacketError::InvalidEnum(c));
            }
            Ok(EntityDataValue::DyeColor(c as u8))
        }
        other => Err(MultiplayerPacketError::InvalidEnum(other)),
    }
}

pub fn encode_entity_data_entries(
    out: &mut Vec<u8>,
    entries: &[EntityDataEntry],
) -> Result<(), MultiplayerPacketError> {
    if entries.len() > usize::from(ENTITY_DATA_EOF_MARKER) {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    for entry in entries {
        if entry.id == ENTITY_DATA_EOF_MARKER {
            return Err(MultiplayerPacketError::InvalidScalar);
        }
        out.push(entry.id);
        push_varint(out, entry.value.serializer_id());
        encode_entity_data_value(out, &entry.value)?;
    }
    out.push(ENTITY_DATA_EOF_MARKER);
    Ok(())
}

pub fn decode_entity_data_entries(
    r: &mut Reader<'_>,
) -> Result<Vec<EntityDataEntry>, MultiplayerPacketError> {
    let mut entries = Vec::new();
    loop {
        let id = r.take(1, 1)?[0];
        if id == ENTITY_DATA_EOF_MARKER {
            break;
        }
        if entries.len() >= usize::from(ENTITY_DATA_EOF_MARKER) {
            return Err(MultiplayerPacketError::CollectionLimit);
        }
        let serializer_id = r.varint()?;
        let value = decode_entity_data_value(serializer_id, r)?;
        entries.push(EntityDataEntry { id, value });
    }
    Ok(entries)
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

fn pack_chunk_pos(x: i32, z: i32) -> i64 {
    (u64::from(x as u32) | (u64::from(z as u32) << 32)) as i64
}

fn unpack_chunk_pos(raw: i64) -> (i32, i32) {
    let bits = raw as u64;
    (bits as u32 as i32, (bits >> 32) as u32 as i32)
}

fn encode_byte_array(
    out: &mut Vec<u8>,
    bytes: &[u8],
    max_len: usize,
) -> Result<(), MultiplayerPacketError> {
    if bytes.len() > max_len {
        return Err(MultiplayerPacketError::PayloadLimit);
    }
    let len = i32::try_from(bytes.len()).map_err(|_| MultiplayerPacketError::PayloadLimit)?;
    push_varint(out, len);
    out.extend_from_slice(bytes);
    Ok(())
}

fn decode_byte_array(
    r: &mut Reader<'_>,
    max_len: usize,
) -> Result<Vec<u8>, MultiplayerPacketError> {
    let len = nonneg(r.varint()?)?;
    if len > max_len {
        return Err(MultiplayerPacketError::PayloadLimit);
    }
    Ok(r.take(len, len)?.to_vec())
}

fn encode_long_array(
    out: &mut Vec<u8>,
    longs: &[i64],
    max_len: usize,
) -> Result<(), MultiplayerPacketError> {
    if longs.len() > max_len {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let len = i32::try_from(longs.len()).map_err(|_| MultiplayerPacketError::CollectionLimit)?;
    push_varint(out, len);
    for v in longs {
        out.extend_from_slice(&v.to_be_bytes());
    }
    Ok(())
}

fn decode_long_array(
    r: &mut Reader<'_>,
    max_len: usize,
) -> Result<Vec<i64>, MultiplayerPacketError> {
    let len = nonneg(r.varint()?)?;
    if len > max_len || len > r.remaining().len() / 8 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut vals = Vec::with_capacity(len);
    for _ in 0..len {
        vals.push(read_i64_be(r)?);
    }
    Ok(vals)
}

fn encode_varint_array(
    out: &mut Vec<u8>,
    vals: &[i32],
    max_len: usize,
    non_negative: bool,
) -> Result<(), MultiplayerPacketError> {
    if vals.len() > max_len {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let len = i32::try_from(vals.len()).map_err(|_| MultiplayerPacketError::CollectionLimit)?;
    push_varint(out, len);
    for &v in vals {
        if non_negative && v < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        push_varint(out, v);
    }
    Ok(())
}

fn decode_varint_array(
    r: &mut Reader<'_>,
    max_len: usize,
    non_negative: bool,
) -> Result<Vec<i32>, MultiplayerPacketError> {
    let len = nonneg(r.varint()?)?;
    if len > max_len || len > r.remaining().len() {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut vals = Vec::with_capacity(len);
    for _ in 0..len {
        let v = r.varint()?;
        if non_negative && v < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        vals.push(v);
    }
    Ok(vals)
}

fn encode_vec3_f64(out: &mut Vec<u8>, v: [f64; 3]) -> Result<(), MultiplayerPacketError> {
    check_f64_arr(&v)?;
    for c in v {
        out.extend_from_slice(&c.to_be_bytes());
    }
    Ok(())
}

fn decode_vec3_f64(r: &mut Reader<'_>) -> Result<[f64; 3], MultiplayerPacketError> {
    Ok([read_f64_be(r)?, read_f64_be(r)?, read_f64_be(r)?])
}

fn encode_vec3i_varint(out: &mut Vec<u8>, v: [i32; 3]) {
    push_varint(out, v[0]);
    push_varint(out, v[1]);
    push_varint(out, v[2]);
}

fn decode_vec3i_varint(r: &mut Reader<'_>) -> Result<[i32; 3], MultiplayerPacketError> {
    Ok([r.varint()?, r.varint()?, r.varint()?])
}

fn encode_packed_block_pos(out: &mut Vec<u8>, pos: [i32; 3]) -> Result<(), MultiplayerPacketError> {
    let packed = packed_position::pack(pos[0], pos[1], pos[2])?;
    out.extend_from_slice(&packed.to_be_bytes());
    Ok(())
}

fn decode_packed_block_pos(r: &mut Reader<'_>) -> Result<[i32; 3], MultiplayerPacketError> {
    let p = packed_position::unpack(read_i64_be(r)?);
    Ok([p.x, p.y, p.z])
}

fn encode_identifier_field(out: &mut Vec<u8>, id: &str) -> Result<(), MultiplayerPacketError> {
    validate_identifier(id)?;
    push_string(out, id, 128)
}

fn decode_identifier_field(r: &mut Reader<'_>) -> Result<String, MultiplayerPacketError> {
    let s = read_string(r, 128, 128)?;
    validate_identifier(&s)?;
    Ok(s)
}

fn encode_unnamed_nbt_bytes(
    out: &mut Vec<u8>,
    nbt: &[u8],
    require_compound: bool,
    max_bytes: usize,
) -> Result<(), MultiplayerPacketError> {
    let limits = NbtLimits {
        maximum_bytes: max_bytes,
        maximum_depth: 32,
        maximum_tags: 2048,
        maximum_collection_length: 1024,
        maximum_string_bytes: 32_767,
    };
    let parsed = parse_prefix(nbt, RootMode::UnnamedNetwork, limits)?;
    if parsed.consumed != nbt.len()
        || parsed.tag_id == 0
        || (require_compound && parsed.tag_id != 0x0a)
    {
        return Err(MultiplayerPacketError::InvalidScalar);
    }
    out.extend_from_slice(nbt);
    Ok(())
}

fn decode_unnamed_nbt_bytes(
    r: &mut Reader<'_>,
    require_compound: bool,
    max_bytes: usize,
) -> Result<Vec<u8>, MultiplayerPacketError> {
    let limits = NbtLimits {
        maximum_bytes: max_bytes,
        maximum_depth: 32,
        maximum_tags: 2048,
        maximum_collection_length: 1024,
        maximum_string_bytes: 32_767,
    };
    let rem = r.remaining();
    let slice = &rem[..rem.len().min(max_bytes)];
    let parsed = parse_prefix(slice, RootMode::UnnamedNetwork, limits)?;
    if parsed.tag_id == 0 || (require_compound && parsed.tag_id != 0x0a) {
        return Err(MultiplayerPacketError::InvalidScalar);
    }
    Ok(r.take(parsed.consumed, parsed.consumed)?.to_vec())
}

fn encode_optional_unnamed_nbt_bytes(
    out: &mut Vec<u8>,
    opt: Option<&[u8]>,
    require_compound: bool,
    max_bytes: usize,
) -> Result<(), MultiplayerPacketError> {
    match opt {
        None => {
            out.push(0x00);
            Ok(())
        }
        Some(bytes) => encode_unnamed_nbt_bytes(out, bytes, require_compound, max_bytes),
    }
}

fn decode_optional_unnamed_nbt_bytes(
    r: &mut Reader<'_>,
    require_compound: bool,
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, MultiplayerPacketError> {
    let rem = r.remaining();
    if rem.is_empty() {
        return Err(MultiplayerPacketError::Wire(WireError::Incomplete));
    }
    if rem[0] == 0x00 {
        r.take(1, 1)?;
        return Ok(None);
    }
    Ok(Some(decode_unnamed_nbt_bytes(
        r,
        require_compound,
        max_bytes,
    )?))
}

fn encode_position_move_rotation(
    out: &mut Vec<u8>,
    pmr: &PositionMoveRotationWire,
) -> Result<(), MultiplayerPacketError> {
    encode_vec3_f64(out, pmr.position)?;
    encode_vec3_f64(out, pmr.delta_movement)?;
    check_f32_arr(&[pmr.y_rot, pmr.x_rot])?;
    out.extend_from_slice(&pmr.y_rot.to_be_bytes());
    out.extend_from_slice(&pmr.x_rot.to_be_bytes());
    Ok(())
}

fn decode_position_move_rotation(
    r: &mut Reader<'_>,
) -> Result<PositionMoveRotationWire, MultiplayerPacketError> {
    let position = decode_vec3_f64(r)?;
    let delta_movement = decode_vec3_f64(r)?;
    let y_rot = read_f32_be(r)?;
    let x_rot = read_f32_be(r)?;
    Ok(PositionMoveRotationWire {
        position,
        delta_movement,
        y_rot,
        x_rot,
    })
}

fn encode_command_parser(
    out: &mut Vec<u8>,
    parser: &CommandArgumentParserWire,
) -> Result<(), MultiplayerPacketError> {
    match parser {
        CommandArgumentParserWire::Singleton(id) => {
            if !(0..=61).contains(id) || matches!(id, 1..=6 | 31 | 43..=48) {
                return Err(MultiplayerPacketError::InvalidEnum(*id));
            }
            push_varint(out, *id);
        }
        CommandArgumentParserWire::Float { min, max } => {
            push_varint(out, 1);
            let flags = u8::from(min.is_some()) | (u8::from(max.is_some()) << 1);
            out.push(flags);
            if let Some(v) = min {
                check_f32_arr(&[*v])?;
                out.extend_from_slice(&v.to_be_bytes());
            }
            if let Some(v) = max {
                check_f32_arr(&[*v])?;
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        CommandArgumentParserWire::Double { min, max } => {
            push_varint(out, 2);
            let flags = u8::from(min.is_some()) | (u8::from(max.is_some()) << 1);
            out.push(flags);
            if let Some(v) = min {
                check_f64_arr(&[*v])?;
                out.extend_from_slice(&v.to_be_bytes());
            }
            if let Some(v) = max {
                check_f64_arr(&[*v])?;
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        CommandArgumentParserWire::Integer { min, max } => {
            push_varint(out, 3);
            let flags = u8::from(min.is_some()) | (u8::from(max.is_some()) << 1);
            out.push(flags);
            if let Some(v) = min {
                out.extend_from_slice(&v.to_be_bytes());
            }
            if let Some(v) = max {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        CommandArgumentParserWire::Long { min, max } => {
            push_varint(out, 4);
            let flags = u8::from(min.is_some()) | (u8::from(max.is_some()) << 1);
            out.push(flags);
            if let Some(v) = min {
                out.extend_from_slice(&v.to_be_bytes());
            }
            if let Some(v) = max {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        CommandArgumentParserWire::String { mode } => {
            if !(0..=2).contains(mode) {
                return Err(MultiplayerPacketError::InvalidEnum(*mode));
            }
            push_varint(out, 5);
            push_varint(out, *mode);
        }
        CommandArgumentParserWire::Entity { flags } => {
            if *flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(*flags)));
            }
            push_varint(out, 6);
            out.push(*flags);
        }
        CommandArgumentParserWire::ScoreHolder { flags } => {
            if *flags > 1 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(*flags)));
            }
            push_varint(out, 31);
            out.push(*flags);
        }
        CommandArgumentParserWire::Time { min } => {
            push_varint(out, 43);
            out.extend_from_slice(&min.to_be_bytes());
        }
        CommandArgumentParserWire::Registry {
            type_id,
            registry_key,
        } => {
            if !(44..=48).contains(type_id) {
                return Err(MultiplayerPacketError::InvalidEnum(*type_id));
            }
            push_varint(out, *type_id);
            encode_identifier_field(out, registry_key)?;
        }
    }
    Ok(())
}

fn decode_command_parser(
    r: &mut Reader<'_>,
) -> Result<CommandArgumentParserWire, MultiplayerPacketError> {
    let type_id = r.varint()?;
    match type_id {
        1 => {
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            let min = if (flags & 1) != 0 {
                Some(read_f32_be(r)?)
            } else {
                None
            };
            let max = if (flags & 2) != 0 {
                Some(read_f32_be(r)?)
            } else {
                None
            };
            Ok(CommandArgumentParserWire::Float { min, max })
        }
        2 => {
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            let min = if (flags & 1) != 0 {
                Some(read_f64_be(r)?)
            } else {
                None
            };
            let max = if (flags & 2) != 0 {
                Some(read_f64_be(r)?)
            } else {
                None
            };
            Ok(CommandArgumentParserWire::Double { min, max })
        }
        3 => {
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            let min = if (flags & 1) != 0 {
                Some(read_i32_be(r)?)
            } else {
                None
            };
            let max = if (flags & 2) != 0 {
                Some(read_i32_be(r)?)
            } else {
                None
            };
            Ok(CommandArgumentParserWire::Integer { min, max })
        }
        4 => {
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            let min = if (flags & 1) != 0 {
                Some(read_i64_be(r)?)
            } else {
                None
            };
            let max = if (flags & 2) != 0 {
                Some(read_i64_be(r)?)
            } else {
                None
            };
            Ok(CommandArgumentParserWire::Long { min, max })
        }
        5 => {
            let mode = r.varint()?;
            if !(0..=2).contains(&mode) {
                return Err(MultiplayerPacketError::InvalidEnum(mode));
            }
            Ok(CommandArgumentParserWire::String { mode })
        }
        6 => {
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            Ok(CommandArgumentParserWire::Entity { flags })
        }
        31 => {
            let flags = r.take(1, 1)?[0];
            if flags > 1 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            Ok(CommandArgumentParserWire::ScoreHolder { flags })
        }
        43 => Ok(CommandArgumentParserWire::Time {
            min: read_i32_be(r)?,
        }),
        44..=48 => Ok(CommandArgumentParserWire::Registry {
            type_id,
            registry_key: decode_identifier_field(r)?,
        }),
        0 | 7..=30 | 32..=42 | 49..=61 => Ok(CommandArgumentParserWire::Singleton(type_id)),
        other => Err(MultiplayerPacketError::InvalidEnum(other)),
    }
}

fn encode_command_node_entry(
    out: &mut Vec<u8>,
    entry: &CommandNodeEntryWire,
) -> Result<(), MultiplayerPacketError> {
    out.push(entry.flags);
    encode_varint_array(out, &entry.children, MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES, true)?;
    if (entry.flags & 8) != 0 {
        let redirect = entry
            .redirect
            .ok_or(MultiplayerPacketError::InvalidScalar)?;
        if redirect < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        push_varint(out, redirect);
    } else if entry.redirect.is_some() {
        return Err(MultiplayerPacketError::InvalidScalar);
    }
    match (entry.flags & 3, &entry.stub) {
        (0, CommandNodeStubWire::Root) => {}
        (1, CommandNodeStubWire::Literal { name }) => {
            push_string(out, name, 32_767)?;
        }
        (
            2,
            CommandNodeStubWire::Argument {
                name,
                parser,
                suggestion_id,
            },
        ) => {
            push_string(out, name, 32_767)?;
            encode_command_parser(out, parser)?;
            if (entry.flags & 16) != 0 {
                let sid = suggestion_id
                    .as_deref()
                    .ok_or(MultiplayerPacketError::InvalidScalar)?;
                encode_identifier_field(out, sid)?;
            } else if suggestion_id.is_some() {
                return Err(MultiplayerPacketError::InvalidScalar);
            }
        }
        _ => {
            return Err(MultiplayerPacketError::InvalidEnum(i32::from(
                entry.flags & 3,
            )));
        }
    }
    Ok(())
}

fn decode_command_node_entry(
    r: &mut Reader<'_>,
) -> Result<CommandNodeEntryWire, MultiplayerPacketError> {
    let flags = r.take(1, 1)?[0];
    let children = decode_varint_array(r, MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES, true)?;
    let redirect = if (flags & 8) != 0 {
        let id = r.varint()?;
        if id < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        Some(id)
    } else {
        None
    };
    let stub = match flags & 3 {
        0 => CommandNodeStubWire::Root,
        1 => CommandNodeStubWire::Literal {
            name: read_string(r, 32_767, 32_767)?,
        },
        2 => {
            let name = read_string(r, 32_767, 32_767)?;
            let parser = decode_command_parser(r)?;
            let suggestion_id = if (flags & 16) != 0 {
                Some(decode_identifier_field(r)?)
            } else {
                None
            };
            CommandNodeStubWire::Argument {
                name,
                parser,
                suggestion_id,
            }
        }
        other => return Err(MultiplayerPacketError::InvalidEnum(i32::from(other))),
    };
    Ok(CommandNodeEntryWire {
        flags,
        children,
        redirect,
        stub,
    })
}

fn encode_msg_sig_packed(
    out: &mut Vec<u8>,
    sig: &MessageSignaturePackedWire,
) -> Result<(), MultiplayerPacketError> {
    match sig {
        MessageSignaturePackedWire::Full(bytes) => {
            push_varint(out, 0);
            out.extend_from_slice(bytes.as_slice());
        }
        MessageSignaturePackedWire::Indexed(id) => {
            if *id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, id.saturating_add(1));
        }
    }
    Ok(())
}

fn decode_msg_sig_packed(
    r: &mut Reader<'_>,
) -> Result<MessageSignaturePackedWire, MultiplayerPacketError> {
    let raw = r.varint()?;
    if raw < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    if raw == 0 {
        let slice = r.take(256, 256)?;
        let mut bytes = [0_u8; 256];
        bytes.copy_from_slice(slice);
        Ok(MessageSignaturePackedWire::Full(Box::new(bytes)))
    } else {
        Ok(MessageSignaturePackedWire::Indexed(raw - 1))
    }
}

fn encode_signed_msg_body(
    out: &mut Vec<u8>,
    body: &SignedMessageBodyPackedWire,
) -> Result<(), MultiplayerPacketError> {
    push_string(out, &body.content, 256)?;
    out.extend_from_slice(&body.timestamp_millis.to_be_bytes());
    out.extend_from_slice(&body.salt.to_be_bytes());
    if body.last_seen.len() > 20 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    push_varint(out, body.last_seen.len() as i32);
    for sig in &body.last_seen {
        encode_msg_sig_packed(out, sig)?;
    }
    Ok(())
}

fn decode_signed_msg_body(
    r: &mut Reader<'_>,
) -> Result<SignedMessageBodyPackedWire, MultiplayerPacketError> {
    let content = read_string(r, 256 * 3, 256)?;
    let timestamp_millis = read_i64_be(r)?;
    let salt = read_i64_be(r)?;
    let len = nonneg(r.varint()?)?;
    if len > 20 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut last_seen = Vec::with_capacity(len);
    for _ in 0..len {
        last_seen.push(decode_msg_sig_packed(r)?);
    }
    Ok(SignedMessageBodyPackedWire {
        content,
        timestamp_millis,
        salt,
        last_seen,
    })
}

fn encode_filter_mask(
    out: &mut Vec<u8>,
    mask: &FilterMaskWire,
) -> Result<(), MultiplayerPacketError> {
    match mask {
        FilterMaskWire::PassThrough => push_varint(out, 0),
        FilterMaskWire::FullyFiltered => push_varint(out, 1),
        FilterMaskWire::PartiallyFiltered(bytes) => {
            push_varint(out, 2);
            encode_byte_array(out, bytes, MAXIMUM_PAYLOAD_BYTES)?;
        }
    }
    Ok(())
}

fn decode_filter_mask(r: &mut Reader<'_>) -> Result<FilterMaskWire, MultiplayerPacketError> {
    match r.varint()? {
        0 => Ok(FilterMaskWire::PassThrough),
        1 => Ok(FilterMaskWire::FullyFiltered),
        2 => Ok(FilterMaskWire::PartiallyFiltered(decode_byte_array(
            r,
            MAXIMUM_PAYLOAD_BYTES,
        )?)),
        other => Err(MultiplayerPacketError::InvalidEnum(other)),
    }
}

fn encode_chat_type_decoration(
    out: &mut Vec<u8>,
    dec: &ChatTypeDecorationWire,
) -> Result<(), MultiplayerPacketError> {
    push_string(out, &dec.translation_key, 32_767)?;
    if dec.parameters.len() > MAXIMUM_PAYLOAD_BYTES {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    push_varint(out, dec.parameters.len() as i32);
    for param in &dec.parameters {
        push_varint(out, *param as i32);
    }
    encode_unnamed_nbt_bytes(out, &dec.style_nbt, false, 8192)
}

fn decode_chat_type_decoration(
    r: &mut Reader<'_>,
) -> Result<ChatTypeDecorationWire, MultiplayerPacketError> {
    let translation_key = read_string(r, 32_767, 32_767)?;
    let len = nonneg(r.varint()?)?;
    if len > r.remaining().len() {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut parameters = frame_list(len);
    for _ in 0..len {
        parameters.push(ChatTypeParameterWire::from_i32(r.varint()?)?);
    }
    let style_nbt = decode_unnamed_nbt_bytes(r, false, 8192)?;
    Ok(ChatTypeDecorationWire {
        translation_key,
        parameters,
        style_nbt,
    })
}

fn encode_chat_type_bound(
    out: &mut Vec<u8>,
    bound: &ChatTypeBoundWire,
) -> Result<(), MultiplayerPacketError> {
    match &bound.chat_type {
        ChatTypeHolderWire::Reference(id) => {
            if *id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, id.saturating_add(1));
        }
        ChatTypeHolderWire::Direct(ct) => {
            push_varint(out, 0);
            encode_chat_type_decoration(out, &ct.chat)?;
            encode_chat_type_decoration(out, &ct.narration)?;
        }
    }
    encode_nbt_component(out, &bound.name)?;
    out.push(u8::from(bound.target_name.is_some()));
    if let Some(target) = &bound.target_name {
        encode_nbt_component(out, target)?;
    }
    Ok(())
}

fn decode_chat_type_bound(r: &mut Reader<'_>) -> Result<ChatTypeBoundWire, MultiplayerPacketError> {
    let raw = r.varint()?;
    if raw < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let chat_type = if raw == 0 {
        let chat = decode_chat_type_decoration(r)?;
        let narration = decode_chat_type_decoration(r)?;
        ChatTypeHolderWire::Direct(ChatTypeWire { chat, narration })
    } else {
        ChatTypeHolderWire::Reference(raw - 1)
    };
    let name = decode_nbt_component(r)?;
    let target_name = if read_bool(r)? {
        Some(decode_nbt_component(r)?)
    } else {
        None
    };
    Ok(ChatTypeBoundWire {
        chat_type,
        name,
        target_name,
    })
}

fn encode_number_format(
    out: &mut Vec<u8>,
    nf: &NumberFormatWire,
) -> Result<(), MultiplayerPacketError> {
    match nf {
        NumberFormatWire::Blank => push_varint(out, 0),
        NumberFormatWire::Styled { style_nbt } => {
            push_varint(out, 1);
            encode_unnamed_nbt_bytes(out, style_nbt, false, 8192)?;
        }
        NumberFormatWire::Fixed(comp) => {
            push_varint(out, 2);
            encode_nbt_component(out, comp)?;
        }
    }
    Ok(())
}

fn decode_number_format(r: &mut Reader<'_>) -> Result<NumberFormatWire, MultiplayerPacketError> {
    match r.varint()? {
        0 => Ok(NumberFormatWire::Blank),
        1 => Ok(NumberFormatWire::Styled {
            style_nbt: decode_unnamed_nbt_bytes(r, false, 8192)?,
        }),
        2 => Ok(NumberFormatWire::Fixed(decode_nbt_component(r)?)),
        other => Err(MultiplayerPacketError::InvalidEnum(other)),
    }
}

fn encode_team_parameters(
    out: &mut Vec<u8>,
    p: &TeamParametersWire,
) -> Result<(), MultiplayerPacketError> {
    encode_nbt_component(out, &p.display_name)?;
    encode_nbt_component(out, &p.player_prefix)?;
    encode_nbt_component(out, &p.player_suffix)?;
    push_varint(out, p.name_tag_visibility as i32);
    push_varint(out, p.collision_rule as i32);
    out.push(u8::from(p.color.is_some()));
    if let Some(color) = p.color {
        if color > 15 {
            return Err(MultiplayerPacketError::InvalidEnum(i32::from(color)));
        }
        push_varint(out, i32::from(color));
    }
    out.push(p.options);
    Ok(())
}

fn decode_team_parameters(
    r: &mut Reader<'_>,
) -> Result<TeamParametersWire, MultiplayerPacketError> {
    let display_name = decode_nbt_component(r)?;
    let player_prefix = decode_nbt_component(r)?;
    let player_suffix = decode_nbt_component(r)?;
    let name_tag_visibility = TeamVisibilityWire::from_i32(r.varint()?)?;
    let collision_rule = TeamCollisionRuleWire::from_i32(r.varint()?)?;
    let color = if read_bool(r)? {
        let c = u8::try_from(r.varint()?)
            .ok()
            .filter(|&v| v <= 15)
            .ok_or(MultiplayerPacketError::InvalidEnum(-1))?;
        Some(c)
    } else {
        None
    };
    let options = r.take(1, 1)?[0];
    Ok(TeamParametersWire {
        display_name,
        player_prefix,
        player_suffix,
        name_tag_visibility,
        collision_rule,
        color,
        options,
    })
}

fn encode_recipe_display(
    out: &mut Vec<u8>,
    display: &RecipeDisplayWire,
) -> Result<(), MultiplayerPacketError> {
    match display {
        RecipeDisplayWire::CraftingShapeless {
            ingredients,
            result,
            crafting_station,
        } => {
            push_varint(out, 0);
            if ingredients.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(out, ingredients.len() as i32);
            for slot in ingredients {
                check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                encode_slot_display(out, slot, 0)?;
            }
            encode_slot_display(out, result, 0)?;
            encode_slot_display(out, crafting_station, 0)?;
        }
        RecipeDisplayWire::CraftingShaped {
            width,
            height,
            ingredients,
            result,
            crafting_station,
        } => {
            if *width < 0 || *height < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if ingredients.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(out, 1);
            push_varint(out, *width);
            push_varint(out, *height);
            push_varint(out, ingredients.len() as i32);
            for slot in ingredients {
                check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                encode_slot_display(out, slot, 0)?;
            }
            encode_slot_display(out, result, 0)?;
            encode_slot_display(out, crafting_station, 0)?;
        }
        RecipeDisplayWire::Furnace {
            ingredient,
            fuel,
            result,
            crafting_station,
            duration,
            experience,
        } => {
            check_f32_arr(&[*experience])?;
            push_varint(out, 2);
            encode_slot_display(out, ingredient, 0)?;
            encode_slot_display(out, fuel, 0)?;
            encode_slot_display(out, result, 0)?;
            encode_slot_display(out, crafting_station, 0)?;
            push_varint(out, *duration);
            out.extend_from_slice(&experience.to_be_bytes());
        }
        RecipeDisplayWire::Stonecutter {
            input,
            result,
            crafting_station,
        } => {
            push_varint(out, 3);
            encode_slot_display(out, input, 0)?;
            encode_slot_display(out, result, 0)?;
            encode_slot_display(out, crafting_station, 0)?;
        }
        RecipeDisplayWire::Smithing {
            template,
            base,
            addition,
            result,
            crafting_station,
        } => {
            push_varint(out, 4);
            encode_slot_display(out, template, 0)?;
            encode_slot_display(out, base, 0)?;
            encode_slot_display(out, addition, 0)?;
            encode_slot_display(out, result, 0)?;
            encode_slot_display(out, crafting_station, 0)?;
        }
    }
    Ok(())
}

fn decode_recipe_display(r: &mut Reader<'_>) -> Result<RecipeDisplayWire, MultiplayerPacketError> {
    let tag = r.varint()?;
    match tag {
        0 => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut ingredients = frame_list(len);
            for _ in 0..len {
                ingredients.push(decode_slot_display(r, 0)?);
            }
            let result = decode_slot_display(r, 0)?;
            let crafting_station = decode_slot_display(r, 0)?;
            Ok(RecipeDisplayWire::CraftingShapeless {
                ingredients,
                result,
                crafting_station,
            })
        }
        1 => {
            let width = r.varint()?;
            let height = r.varint()?;
            if width < 0 || height < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut ingredients = frame_list(len);
            for _ in 0..len {
                ingredients.push(decode_slot_display(r, 0)?);
            }
            let result = decode_slot_display(r, 0)?;
            let crafting_station = decode_slot_display(r, 0)?;
            Ok(RecipeDisplayWire::CraftingShaped {
                width,
                height,
                ingredients,
                result,
                crafting_station,
            })
        }
        2 => {
            let ingredient = decode_slot_display(r, 0)?;
            let fuel = decode_slot_display(r, 0)?;
            let result = decode_slot_display(r, 0)?;
            let crafting_station = decode_slot_display(r, 0)?;
            let duration = r.varint()?;
            let experience = read_f32_be(r)?;
            Ok(RecipeDisplayWire::Furnace {
                ingredient,
                fuel,
                result,
                crafting_station,
                duration,
                experience,
            })
        }
        3 => Ok(RecipeDisplayWire::Stonecutter {
            input: decode_slot_display(r, 0)?,
            result: decode_slot_display(r, 0)?,
            crafting_station: decode_slot_display(r, 0)?,
        }),
        4 => Ok(RecipeDisplayWire::Smithing {
            template: decode_slot_display(r, 0)?,
            base: decode_slot_display(r, 0)?,
            addition: decode_slot_display(r, 0)?,
            result: decode_slot_display(r, 0)?,
            crafting_station: decode_slot_display(r, 0)?,
        }),
        other => Err(MultiplayerPacketError::InvalidEnum(other)),
    }
}

fn encode_recipe_book_add_entry(
    out: &mut Vec<u8>,
    entry: &RecipeBookAddEntryWire,
) -> Result<(), MultiplayerPacketError> {
    let c = &entry.contents;
    if c.id < 0 || c.category_id < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    push_varint(out, c.id);
    encode_recipe_display(out, &c.display)?;
    push_varint(out, c.group.map_or(0, |g| g.saturating_add(1)));
    push_varint(out, c.category_id);
    out.push(u8::from(c.crafting_requirements.is_some()));
    if let Some(reqs) = &c.crafting_requirements {
        if reqs.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
            return Err(MultiplayerPacketError::CollectionLimit);
        }
        push_varint(out, reqs.len() as i32);
        for ing in reqs {
            check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
            encode_holder_set(out, ing)?;
        }
    }
    out.push(entry.flags);
    Ok(())
}

fn decode_recipe_book_add_entry(
    r: &mut Reader<'_>,
) -> Result<RecipeBookAddEntryWire, MultiplayerPacketError> {
    let id = r.varint()?;
    if id < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let display = decode_recipe_display(r)?;
    let raw_group = r.varint()?;
    if raw_group < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let group = if raw_group == 0 {
        None
    } else {
        Some(raw_group - 1)
    };
    let category_id = r.varint()?;
    if category_id < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let crafting_requirements = if read_bool(r)? {
        let len = nonneg(r.varint()?)?;
        if len > r.remaining().len() {
            return Err(MultiplayerPacketError::CollectionLimit);
        }
        let mut reqs = frame_list(len);
        for _ in 0..len {
            reqs.push(decode_holder_set(r)?);
        }
        Some(reqs)
    } else {
        None
    };
    let flags = r.take(1, 1)?[0];
    Ok(RecipeBookAddEntryWire {
        contents: RecipeDisplayEntryWire {
            id,
            display,
            group,
            category_id,
            crafting_requirements,
        },
        flags,
    })
}

fn encode_advancement_wire(
    out: &mut Vec<u8>,
    adv: &PositionedAdvancementWire,
) -> Result<(), MultiplayerPacketError> {
    encode_identifier_field(out, &adv.id)?;
    let v = &adv.value;
    out.push(u8::from(v.parent.is_some()));
    if let Some(parent) = &v.parent {
        encode_identifier_field(out, parent)?;
    }
    out.push(u8::from(v.display.is_some()));
    if let Some(d) = &v.display {
        encode_nbt_component(out, &d.title)?;
        encode_nbt_component(out, &d.description)?;
        append_vanilla_template_to(out, &d.icon)?;
        push_varint(out, d.frame as i32);
        let expected_bg = (d.flags & 1) != 0;
        if expected_bg != d.background.is_some() {
            return Err(MultiplayerPacketError::InvalidScalar);
        }
        out.extend_from_slice(&d.flags.to_be_bytes());
        if let Some(bg) = &d.background {
            encode_identifier_field(out, bg)?;
        }
    }
    if v.requirements.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    push_varint(out, v.requirements.len() as i32);
    for group in &v.requirements {
        check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
        if group.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
            return Err(MultiplayerPacketError::CollectionLimit);
        }
        push_varint(out, group.len() as i32);
        for req in group {
            check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
            push_string(out, req, 32_767)?;
        }
    }
    out.push(u8::from(v.sends_telemetry_event));
    check_f32_arr(&[adv.x, adv.y])?;
    out.extend_from_slice(&adv.x.to_be_bytes());
    out.extend_from_slice(&adv.y.to_be_bytes());
    Ok(())
}

fn decode_advancement_wire(
    r: &mut Reader<'_>,
) -> Result<PositionedAdvancementWire, MultiplayerPacketError> {
    let id = decode_identifier_field(r)?;
    let parent = if read_bool(r)? {
        Some(decode_identifier_field(r)?)
    } else {
        None
    };
    let display = if read_bool(r)? {
        let title = decode_nbt_component(r)?;
        let description = decode_nbt_component(r)?;
        let icon = read_via_slice(r, read_vanilla_template_from)?;
        let frame = AdvancementTypeWire::from_i32(r.varint()?)?;
        let flags = read_i32_be(r)?;
        let background = if (flags & 1) != 0 {
            Some(decode_identifier_field(r)?)
        } else {
            None
        };
        Some(AdvancementDisplayInfoWire {
            title,
            description,
            icon,
            frame,
            flags,
            background,
        })
    } else {
        None
    };
    let req_groups = nonneg(r.varint()?)?;
    if req_groups > r.remaining().len() {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut requirements = frame_list(req_groups);
    for _ in 0..req_groups {
        let g_len = nonneg(r.varint()?)?;
        if g_len > r.remaining().len() {
            return Err(MultiplayerPacketError::CollectionLimit);
        }
        let mut group = frame_list(g_len);
        for _ in 0..g_len {
            group.push(read_string(r, 32_767, 32_767)?);
        }
        requirements.push(group);
    }
    let sends_telemetry_event = read_bool(r)?;
    let x = read_f32_be(r)?;
    let y = read_f32_be(r)?;
    Ok(PositionedAdvancementWire {
        id,
        value: AdvancementWire {
            parent,
            display,
            requirements,
            sends_telemetry_event,
        },
        x,
        y,
    })
}

fn encode_tracked_waypoint(
    out: &mut Vec<u8>,
    wp: &TrackedWaypointWire,
) -> Result<(), MultiplayerPacketError> {
    match &wp.identifier {
        TrackedWaypointIdWire::Uuid(uuid) => {
            out.push(1);
            out.extend_from_slice(uuid);
        }
        TrackedWaypointIdWire::Name(name) => {
            out.push(0);
            push_string(out, name, 32_767)?;
        }
    }
    encode_identifier_field(out, &wp.icon.style)?;
    out.push(u8::from(wp.icon.color.is_some()));
    if let Some(rgb) = wp.icon.color {
        out.extend_from_slice(&rgb);
    }
    match wp.kind {
        TrackedWaypointKindWire::Empty => push_varint(out, 0),
        TrackedWaypointKindWire::Vec3i(v) => {
            push_varint(out, 1);
            encode_vec3i_varint(out, v);
        }
        TrackedWaypointKindWire::Chunk { x, z } => {
            push_varint(out, 2);
            push_varint(out, x);
            push_varint(out, z);
        }
        TrackedWaypointKindWire::Azimuth(angle) => {
            check_f32_arr(&[angle])?;
            push_varint(out, 3);
            out.extend_from_slice(&angle.to_be_bytes());
        }
    }
    Ok(())
}

fn decode_tracked_waypoint(
    r: &mut Reader<'_>,
) -> Result<TrackedWaypointWire, MultiplayerPacketError> {
    let identifier = if read_bool(r)? {
        let mut uuid = [0_u8; 16];
        uuid.copy_from_slice(r.take(16, 16)?);
        TrackedWaypointIdWire::Uuid(uuid)
    } else {
        TrackedWaypointIdWire::Name(read_string(r, 32_767, 32_767)?)
    };
    let style = decode_identifier_field(r)?;
    let color = if read_bool(r)? {
        let b = r.take(3, 3)?;
        Some([b[0], b[1], b[2]])
    } else {
        None
    };
    let kind = match r.varint()? {
        0 => TrackedWaypointKindWire::Empty,
        1 => TrackedWaypointKindWire::Vec3i(decode_vec3i_varint(r)?),
        2 => TrackedWaypointKindWire::Chunk {
            x: r.varint()?,
            z: r.varint()?,
        },
        3 => TrackedWaypointKindWire::Azimuth(read_f32_be(r)?),
        other => return Err(MultiplayerPacketError::InvalidEnum(other)),
    };
    Ok(TrackedWaypointWire {
        identifier,
        icon: WaypointIconWire { style, color },
        kind,
    })
}

fn encode_test_instance_data(
    out: &mut Vec<u8>,
    data: &TestInstanceDataWire,
) -> Result<(), MultiplayerPacketError> {
    out.push(u8::from(data.test.is_some()));
    if let Some(t) = &data.test {
        encode_identifier_field(out, t)?;
    }
    encode_vec3i_varint(out, data.size);
    push_varint(out, data.rotation as i32);
    out.push(u8::from(data.ignore_entities));
    push_varint(out, data.status as i32);
    out.push(u8::from(data.error_message.is_some()));
    if let Some(msg) = &data.error_message {
        encode_nbt_component(out, msg)?;
    }
    Ok(())
}

fn decode_test_instance_data(
    r: &mut Reader<'_>,
) -> Result<TestInstanceDataWire, MultiplayerPacketError> {
    let test = if read_bool(r)? {
        Some(decode_identifier_field(r)?)
    } else {
        None
    };
    let size = decode_vec3i_varint(r)?;
    let rotation = StructureRotationWire::from_i32(r.varint()?)?;
    let ignore_entities = read_bool(r)?;
    let status = TestInstanceStatusWire::from_i32(r.varint()?)?;
    let error_message = if read_bool(r)? {
        Some(decode_nbt_component(r)?)
    } else {
        None
    };
    Ok(TestInstanceDataWire {
        test,
        size,
        rotation,
        ignore_entities,
        status,
        error_message,
    })
}

fn encode_untrusted_slot_stack(
    out: &mut Vec<u8>,
    opt: Option<&UntrustedSlotStackWire>,
) -> Result<(), MultiplayerPacketError> {
    let Some(stack) = opt else {
        push_varint(out, 0);
        return Ok(());
    };
    if stack.count <= 0 || stack.item_id < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    if stack.added_components.len() > MAXIMUM_ENTRIES * 2
        || stack.removed_components.len() > MAXIMUM_ENTRIES * 2
    {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    push_varint(out, stack.count);
    push_varint(out, stack.item_id);
    push_varint(out, stack.added_components.len() as i32);
    push_varint(out, stack.removed_components.len() as i32);
    for (comp_id, payload) in &stack.added_components {
        if *comp_id < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        push_varint(out, *comp_id);
        encode_byte_array(out, payload, MAXIMUM_PAYLOAD_BYTES)?;
    }
    for &comp_id in &stack.removed_components {
        if comp_id < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        push_varint(out, comp_id);
    }
    Ok(())
}

fn decode_untrusted_slot_stack(
    r: &mut Reader<'_>,
) -> Result<Option<UntrustedSlotStackWire>, MultiplayerPacketError> {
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
    let pos_len = nonneg(r.varint()?)?;
    let neg_len = nonneg(r.varint()?)?;
    if pos_len > MAXIMUM_ENTRIES * 2 || neg_len > MAXIMUM_ENTRIES * 2 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut added_components = Vec::with_capacity(pos_len);
    for _ in 0..pos_len {
        let comp_id = r.varint()?;
        if comp_id < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        let payload = decode_byte_array(r, MAXIMUM_PAYLOAD_BYTES)?;
        added_components.push((comp_id, payload));
    }
    let mut removed_components = Vec::with_capacity(neg_len);
    for _ in 0..neg_len {
        let comp_id = r.varint()?;
        if comp_id < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        removed_components.push(comp_id);
    }
    Ok(Some(UntrustedSlotStackWire {
        item_id,
        count,
        added_components,
        removed_components,
    }))
}

fn encode_debug_path_nodes(
    out: &mut Vec<u8>,
    nodes: &[DebugPathNodeWire],
) -> Result<(), MultiplayerPacketError> {
    if nodes.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    push_varint(out, nodes.len() as i32);
    for n in nodes {
        if !(0..=26).contains(&n.path_type) {
            return Err(MultiplayerPacketError::InvalidEnum(n.path_type));
        }
        check_f32_arr(&[n.walked_distance, n.cost_malus, n.f])?;
        out.extend_from_slice(&n.x.to_be_bytes());
        out.extend_from_slice(&n.y.to_be_bytes());
        out.extend_from_slice(&n.z.to_be_bytes());
        out.extend_from_slice(&n.walked_distance.to_be_bytes());
        out.extend_from_slice(&n.cost_malus.to_be_bytes());
        out.push(u8::from(n.closed));
        push_varint(out, n.path_type);
        out.extend_from_slice(&n.f.to_be_bytes());
    }
    Ok(())
}

fn decode_debug_path_nodes(
    r: &mut Reader<'_>,
) -> Result<Vec<DebugPathNodeWire>, MultiplayerPacketError> {
    let len = nonneg(r.varint()?)?;
    if len > r.remaining().len() {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut nodes = frame_list(len);
    for _ in 0..len {
        let x = read_i32_be(r)?;
        let y = read_i32_be(r)?;
        let z = read_i32_be(r)?;
        let walked_distance = read_f32_be(r)?;
        let cost_malus = read_f32_be(r)?;
        let closed = read_bool(r)?;
        let path_type = r.varint()?;
        if !(0..=26).contains(&path_type) {
            return Err(MultiplayerPacketError::InvalidEnum(path_type));
        }
        let f = read_f32_be(r)?;
        nodes.push(DebugPathNodeWire {
            x,
            y,
            z,
            walked_distance,
            cost_malus,
            closed,
            path_type,
            f,
        });
    }
    Ok(nodes)
}

fn encode_debug_bbox(
    out: &mut Vec<u8>,
    bb: &DebugBoundingBoxWire,
) -> Result<(), MultiplayerPacketError> {
    encode_packed_block_pos(out, bb.min)?;
    encode_packed_block_pos(out, bb.max)
}

fn decode_debug_bbox(r: &mut Reader<'_>) -> Result<DebugBoundingBoxWire, MultiplayerPacketError> {
    Ok(DebugBoundingBoxWire {
        min: decode_packed_block_pos(r)?,
        max: decode_packed_block_pos(r)?,
    })
}

fn encode_debug_payload(
    out: &mut Vec<u8>,
    sub_id: i32,
    payload: &DebugSubscriptionPayloadWire,
) -> Result<(), MultiplayerPacketError> {
    match (sub_id, payload) {
        (
            1,
            DebugSubscriptionPayloadWire::Bees {
                hive_pos,
                flower_pos,
                travel_ticks,
                blacklisted_hives,
            },
        ) => {
            out.push(u8::from(hive_pos.is_some()));
            if let Some(pos) = hive_pos {
                encode_packed_block_pos(out, *pos)?;
            }
            out.push(u8::from(flower_pos.is_some()));
            if let Some(pos) = flower_pos {
                encode_packed_block_pos(out, *pos)?;
            }
            push_varint(out, *travel_ticks);
            if blacklisted_hives.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(out, blacklisted_hives.len() as i32);
            for pos in blacklisted_hives {
                check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                encode_packed_block_pos(out, *pos)?;
            }
        }
        (
            2,
            DebugSubscriptionPayloadWire::Brains {
                name,
                profession,
                xp,
                health,
                max_health,
                inventory,
                wants_golem,
                anger_level,
                activities,
                behaviors,
                memories,
                gossips,
                pois,
                potential_pois,
            },
        ) => {
            check_f32_arr(&[*health, *max_health])?;
            push_string(out, name, 32_767)?;
            push_string(out, profession, 32_767)?;
            out.extend_from_slice(&xp.to_be_bytes());
            out.extend_from_slice(&health.to_be_bytes());
            out.extend_from_slice(&max_health.to_be_bytes());
            push_string(out, inventory, 32_767)?;
            out.push(u8::from(*wants_golem));
            out.extend_from_slice(&anger_level.to_be_bytes());
            for list in [activities, behaviors, memories, gossips] {
                if list.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                push_varint(out, list.len() as i32);
                for s in list {
                    check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                    push_string(out, s, 32_767)?;
                }
            }
            for pos_list in [pois, potential_pois] {
                if pos_list.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                push_varint(out, pos_list.len() as i32);
                for pos in pos_list {
                    check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                    encode_packed_block_pos(out, *pos)?;
                }
            }
        }
        (
            3,
            DebugSubscriptionPayloadWire::Breezes {
                attack_target,
                jump_target,
            },
        ) => {
            out.push(u8::from(attack_target.is_some()));
            if let Some(id) = attack_target {
                push_varint(out, *id);
            }
            out.push(u8::from(jump_target.is_some()));
            if let Some(pos) = jump_target {
                encode_packed_block_pos(out, *pos)?;
            }
        }
        (4, DebugSubscriptionPayloadWire::GoalSelectors(goals)) => {
            if goals.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(out, goals.len() as i32);
            for g in goals {
                check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                push_varint(out, g.priority);
                out.push(u8::from(g.is_running));
                push_string(out, &g.name, 255)?;
            }
        }
        (
            5,
            DebugSubscriptionPayloadWire::EntityPaths {
                path,
                max_node_distance,
            },
        ) => {
            check_f32_arr(&[*max_node_distance])?;
            out.push(u8::from(path.reached));
            out.extend_from_slice(&path.next_node_index.to_be_bytes());
            encode_packed_block_pos(out, path.target)?;
            encode_debug_path_nodes(out, &path.nodes)?;
            encode_debug_path_nodes(out, &path.open_set)?;
            encode_debug_path_nodes(out, &path.closed_set)?;
            encode_debug_path_nodes(out, &path.target_nodes)?;
            out.extend_from_slice(&max_node_distance.to_be_bytes());
        }
        (6, DebugSubscriptionPayloadWire::EntityBlockIntersections(id)) => {
            if *id > 2 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(*id)));
            }
            push_varint(out, i32::from(*id));
        }
        (
            7,
            DebugSubscriptionPayloadWire::BeeHives {
                block_id,
                occupant_count,
                honey_level,
                sedated,
            },
        ) => {
            if *block_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, *block_id);
            push_varint(out, *occupant_count);
            push_varint(out, *honey_level);
            out.push(u8::from(*sedated));
        }
        (
            8,
            DebugSubscriptionPayloadWire::Pois {
                pos,
                poi_type_id,
                free_ticket_count,
            },
        ) => {
            if *poi_type_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            encode_packed_block_pos(out, *pos)?;
            push_varint(out, *poi_type_id);
            push_varint(out, *free_ticket_count);
        }
        (9, DebugSubscriptionPayloadWire::RedstoneWireOrientations(idx)) => {
            if *idx >= 48 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(*idx)));
            }
            push_varint(out, i32::from(*idx));
        }
        (10, DebugSubscriptionPayloadWire::VillageSections) => {}
        (11, DebugSubscriptionPayloadWire::Raids(positions)) => {
            if positions.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(out, positions.len() as i32);
            for pos in positions {
                check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                encode_packed_block_pos(out, *pos)?;
            }
        }
        (12, DebugSubscriptionPayloadWire::Structures(structures)) => {
            if structures.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(out, structures.len() as i32);
            for st in structures {
                check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                encode_debug_bbox(out, &st.bounding_box)?;
                if st.pieces.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                push_varint(out, st.pieces.len() as i32);
                for piece in &st.pieces {
                    check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
                    encode_debug_bbox(out, &piece.bounding_box)?;
                    out.push(u8::from(piece.is_start));
                }
            }
        }
        (13, DebugSubscriptionPayloadWire::GameEventListeners(radius)) => {
            push_varint(out, *radius);
        }
        (14, DebugSubscriptionPayloadWire::NeighborUpdates(pos)) => {
            encode_packed_block_pos(out, *pos)?;
        }
        (15, DebugSubscriptionPayloadWire::GameEvents { event_id, pos }) => {
            if *event_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(out, *event_id);
            encode_vec3_f64(out, *pos)?;
        }
        (other, _) => return Err(MultiplayerPacketError::InvalidEnum(other)),
    }
    Ok(())
}

fn decode_debug_payload(
    r: &mut Reader<'_>,
    sub_id: i32,
) -> Result<DebugSubscriptionPayloadWire, MultiplayerPacketError> {
    match sub_id {
        1 => {
            let hive_pos = if read_bool(r)? {
                Some(decode_packed_block_pos(r)?)
            } else {
                None
            };
            let flower_pos = if read_bool(r)? {
                Some(decode_packed_block_pos(r)?)
            } else {
                None
            };
            let travel_ticks = r.varint()?;
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() / 8 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut blacklisted_hives = frame_list(len);
            for _ in 0..len {
                blacklisted_hives.push(decode_packed_block_pos(r)?);
            }
            Ok(DebugSubscriptionPayloadWire::Bees {
                hive_pos,
                flower_pos,
                travel_ticks,
                blacklisted_hives,
            })
        }
        2 => {
            let name = read_string(r, 32_767, 32_767)?;
            let profession = read_string(r, 32_767, 32_767)?;
            let xp = read_i32_be(r)?;
            let health = read_f32_be(r)?;
            let max_health = read_f32_be(r)?;
            let inventory = read_string(r, 32_767, 32_767)?;
            let wants_golem = read_bool(r)?;
            let anger_level = read_i32_be(r)?;
            let mut str_lists: [Vec<String>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            for slot in &mut str_lists {
                let len = nonneg(r.varint()?)?;
                if len > r.remaining().len() {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let mut vec = frame_list(len);
                for _ in 0..len {
                    vec.push(read_string(r, 32_767, 32_767)?);
                }
                *slot = vec;
            }
            let [activities, behaviors, memories, gossips] = str_lists;
            let mut pos_lists: [Vec<[i32; 3]>; 2] = [Vec::new(), Vec::new()];
            for slot in &mut pos_lists {
                let len = nonneg(r.varint()?)?;
                if len > r.remaining().len() / 8 {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let mut vec = frame_list(len);
                for _ in 0..len {
                    vec.push(decode_packed_block_pos(r)?);
                }
                *slot = vec;
            }
            let [pois, potential_pois] = pos_lists;
            Ok(DebugSubscriptionPayloadWire::Brains {
                name,
                profession,
                xp,
                health,
                max_health,
                inventory,
                wants_golem,
                anger_level,
                activities,
                behaviors,
                memories,
                gossips,
                pois,
                potential_pois,
            })
        }
        3 => {
            let attack_target = if read_bool(r)? {
                Some(r.varint()?)
            } else {
                None
            };
            let jump_target = if read_bool(r)? {
                Some(decode_packed_block_pos(r)?)
            } else {
                None
            };
            Ok(DebugSubscriptionPayloadWire::Breezes {
                attack_target,
                jump_target,
            })
        }
        4 => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut goals = frame_list(len);
            for _ in 0..len {
                let priority = r.varint()?;
                let is_running = read_bool(r)?;
                let name = read_string(r, 255 * 3, 255)?;
                goals.push(DebugGoalWire {
                    priority,
                    is_running,
                    name,
                });
            }
            Ok(DebugSubscriptionPayloadWire::GoalSelectors(goals))
        }
        5 => {
            let reached = read_bool(r)?;
            let next_node_index = read_i32_be(r)?;
            let target = decode_packed_block_pos(r)?;
            let nodes = decode_debug_path_nodes(r)?;
            let open_set = decode_debug_path_nodes(r)?;
            let closed_set = decode_debug_path_nodes(r)?;
            let target_nodes = decode_debug_path_nodes(r)?;
            let max_node_distance = read_f32_be(r)?;
            Ok(DebugSubscriptionPayloadWire::EntityPaths {
                path: DebugPathWire {
                    reached,
                    next_node_index,
                    target,
                    nodes,
                    open_set,
                    closed_set,
                    target_nodes,
                },
                max_node_distance,
            })
        }
        6 => {
            let id = u8::try_from(r.varint()?)
                .ok()
                .filter(|&v| v <= 2)
                .ok_or(MultiplayerPacketError::InvalidEnum(-1))?;
            Ok(DebugSubscriptionPayloadWire::EntityBlockIntersections(id))
        }
        7 => {
            let block_id = r.varint()?;
            if block_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let occupant_count = r.varint()?;
            let honey_level = r.varint()?;
            let sedated = read_bool(r)?;
            Ok(DebugSubscriptionPayloadWire::BeeHives {
                block_id,
                occupant_count,
                honey_level,
                sedated,
            })
        }
        8 => {
            let pos = decode_packed_block_pos(r)?;
            let poi_type_id = r.varint()?;
            if poi_type_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let free_ticket_count = r.varint()?;
            Ok(DebugSubscriptionPayloadWire::Pois {
                pos,
                poi_type_id,
                free_ticket_count,
            })
        }
        9 => {
            let idx = u8::try_from(r.varint()?)
                .ok()
                .filter(|&v| v < 48)
                .ok_or(MultiplayerPacketError::InvalidEnum(-1))?;
            Ok(DebugSubscriptionPayloadWire::RedstoneWireOrientations(idx))
        }
        10 => Ok(DebugSubscriptionPayloadWire::VillageSections),
        11 => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() / 8 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut positions = frame_list(len);
            for _ in 0..len {
                positions.push(decode_packed_block_pos(r)?);
            }
            Ok(DebugSubscriptionPayloadWire::Raids(positions))
        }
        12 => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut structures = frame_list(len);
            for _ in 0..len {
                let bounding_box = decode_debug_bbox(r)?;
                let plen = nonneg(r.varint()?)?;
                if plen > r.remaining().len() {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let mut pieces = frame_list(plen);
                for _ in 0..plen {
                    pieces.push(DebugStructurePieceWire {
                        bounding_box: decode_debug_bbox(r)?,
                        is_start: read_bool(r)?,
                    });
                }
                structures.push(DebugStructureInfoWire {
                    bounding_box,
                    pieces,
                });
            }
            Ok(DebugSubscriptionPayloadWire::Structures(structures))
        }
        13 => Ok(DebugSubscriptionPayloadWire::GameEventListeners(
            r.varint()?,
        )),
        14 => Ok(DebugSubscriptionPayloadWire::NeighborUpdates(
            decode_packed_block_pos(r)?,
        )),
        15 => {
            let event_id = r.varint()?;
            if event_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let pos = decode_vec3_f64(r)?;
            Ok(DebugSubscriptionPayloadWire::GameEvents { event_id, pos })
        }
        other => Err(MultiplayerPacketError::InvalidEnum(other)),
    }
}

fn encode_debug_subscription_update(
    out: &mut Vec<u8>,
    upd: &DebugSubscriptionUpdateWire,
) -> Result<(), MultiplayerPacketError> {
    if !(1..=15).contains(&upd.subscription_id) {
        return Err(MultiplayerPacketError::InvalidEnum(upd.subscription_id));
    }
    push_varint(out, upd.subscription_id);
    out.push(u8::from(upd.value.is_some()));
    if let Some(payload) = &upd.value {
        encode_debug_payload(out, upd.subscription_id, payload)?;
    }
    Ok(())
}

fn decode_debug_subscription_update(
    r: &mut Reader<'_>,
) -> Result<DebugSubscriptionUpdateWire, MultiplayerPacketError> {
    let subscription_id = r.varint()?;
    if !(1..=15).contains(&subscription_id) {
        return Err(MultiplayerPacketError::InvalidEnum(subscription_id));
    }
    let value = if read_bool(r)? {
        Some(decode_debug_payload(r, subscription_id)?)
    } else {
        None
    };
    Ok(DebugSubscriptionUpdateWire {
        subscription_id,
        value,
    })
}

fn encode_debug_subscription_event(
    out: &mut Vec<u8>,
    ev: &DebugSubscriptionEventWire,
) -> Result<(), MultiplayerPacketError> {
    if !(1..=15).contains(&ev.subscription_id) {
        return Err(MultiplayerPacketError::InvalidEnum(ev.subscription_id));
    }
    push_varint(out, ev.subscription_id);
    encode_debug_payload(out, ev.subscription_id, &ev.value)
}

fn decode_debug_subscription_event(
    r: &mut Reader<'_>,
) -> Result<DebugSubscriptionEventWire, MultiplayerPacketError> {
    let subscription_id = r.varint()?;
    if !(1..=15).contains(&subscription_id) {
        return Err(MultiplayerPacketError::InvalidEnum(subscription_id));
    }
    let value = decode_debug_payload(r, subscription_id)?;
    Ok(DebugSubscriptionEventWire {
        subscription_id,
        value,
    })
}

fn clientbound_payload_limit(id: i32) -> usize {
    match id {
        CLIENTBOUND_LIGHT_UPDATE_ID => MAXIMUM_LIGHT_UPDATE_PAYLOAD_BYTES,
        CLIENTBOUND_CHUNKS_BIOMES_ID
        | CLIENTBOUND_COMMANDS_ID
        | CLIENTBOUND_CUSTOM_PAYLOAD_ID
        | CLIENTBOUND_LEVEL_CHUNK_WITH_LIGHT_ID
        | CLIENTBOUND_RECIPE_BOOK_ADD_ID
        | CLIENTBOUND_UPDATE_ADVANCEMENTS_ID
        | CLIENTBOUND_UPDATE_RECIPES_ID
        | CLIENTBOUND_UPDATE_TAGS_ID
        | CLIENTBOUND_SHOW_DIALOG_ID => MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES,
        _ => MAXIMUM_PAYLOAD_BYTES,
    }
}

#[allow(clippy::too_many_arguments)]
fn encode_level_chunk_with_light(
    out: &mut Vec<u8>,
    light_geometry: ChunkGeometry,
    chunk_x: i32,
    chunk_z: i32,
    heightmaps: &[HeightmapEntryWire],
    chunk_buffer: &[u8],
    block_entities: &[BlockEntityInfoWire],
    sky_y_mask: u32,
    block_y_mask: u32,
    empty_sky_y_mask: u32,
    empty_block_y_mask: u32,
    sky_updates: &[Vec<u8>],
    block_updates: &[Vec<u8>],
) -> Result<(), MultiplayerPacketError> {
    let sky_arrays = convert_light_layers(sky_updates)?;
    let block_arrays = convert_light_layers(block_updates)?;
    let light_bytes = chunk_semantics::encode_light(
        LightInput {
            masks: [
                sky_y_mask,
                block_y_mask,
                empty_sky_y_mask,
                empty_block_y_mask,
            ],
            sky: &sky_arrays,
            block: &block_arrays,
        },
        light_geometry,
        SemanticLimits {
            maximum_bytes: MAXIMUM_LIGHT_UPDATE_PAYLOAD_BYTES,
        },
    )
    .map_err(map_semantic_error)?;
    out.extend_from_slice(&chunk_x.to_be_bytes());
    out.extend_from_slice(&chunk_z.to_be_bytes());
    if heightmaps.len() > 16 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    push_varint(out, heightmaps.len() as i32);
    for hm in heightmaps {
        if hm.heightmap_type > 5 {
            return Err(MultiplayerPacketError::InvalidEnum(i32::from(
                hm.heightmap_type,
            )));
        }
        push_varint(out, i32::from(hm.heightmap_type));
        encode_long_array(out, &hm.data, 256)?;
    }
    encode_byte_array(out, chunk_buffer, 2_097_152)?;
    if block_entities.len() > MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    push_varint(out, block_entities.len() as i32);
    for be in block_entities {
        check_frame_size(out.len(), MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
        if be.block_entity_type < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        out.push(be.packed_xz);
        out.extend_from_slice(&be.y.to_be_bytes());
        push_varint(out, be.block_entity_type);
        encode_optional_unnamed_nbt_bytes(out, be.tag.as_deref(), true, 65_536)?;
    }
    out.extend_from_slice(&light_bytes);
    Ok(())
}

fn decode_level_chunk_with_light(
    r: &mut Reader<'_>,
    light_geometry: ChunkGeometry,
) -> Result<ClientboundMultiplayer, MultiplayerPacketError> {
    let chunk_x = read_i32_be(r)?;
    let chunk_z = read_i32_be(r)?;
    let hm_len = nonneg(r.varint()?)?;
    if hm_len > 16 {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut heightmaps = Vec::with_capacity(hm_len);
    for _ in 0..hm_len {
        let hm_type = u8::try_from(r.varint()?)
            .ok()
            .filter(|&v| v <= 5)
            .ok_or(MultiplayerPacketError::InvalidEnum(-1))?;
        let data = decode_long_array(r, 256)?;
        heightmaps.push(HeightmapEntryWire {
            heightmap_type: hm_type,
            data,
        });
    }
    let chunk_buffer = decode_byte_array(r, 2_097_152)?;
    let be_len = nonneg(r.varint()?)?;
    if be_len > r.remaining().len() {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut block_entities = frame_list(be_len);
    for _ in 0..be_len {
        let packed_xz = r.take(1, 1)?[0];
        let y = read_i16_be(r)?;
        let block_entity_type = r.varint()?;
        if block_entity_type < 0 {
            return Err(MultiplayerPacketError::NegativeValue);
        }
        let tag = decode_optional_unnamed_nbt_bytes(r, true, 65_536)?;
        block_entities.push(BlockEntityInfoWire {
            packed_xz,
            y,
            block_entity_type,
            tag,
        });
    }
    let remaining = r.remaining();
    let light = chunk_semantics::decode_light(
        remaining,
        light_geometry,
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
    Ok(ClientboundMultiplayer::LevelChunkWithLight {
        chunk_x,
        chunk_z,
        heightmaps,
        chunk_buffer,
        block_entities,
        sky_y_mask,
        block_y_mask,
        empty_sky_y_mask,
        empty_block_y_mask,
        sky_updates,
        block_updates,
    })
}

fn decode_login_packet(
    r: &mut Reader<'_>,
) -> Result<ClientboundMultiplayer, MultiplayerPacketError> {
    let player_id = read_i32_be(r)?;
    let hardcore = read_bool(r)?;
    let level_count = nonneg(r.varint()?)?;
    if level_count > r.remaining().len() {
        return Err(MultiplayerPacketError::CollectionLimit);
    }
    let mut levels = frame_list(level_count);
    for _ in 0..level_count {
        levels.push(decode_identifier_field(r)?);
    }
    let max_players = r.varint()?;
    let chunk_radius = r.varint()?;
    let simulation_distance = r.varint()?;
    if max_players < 0 || chunk_radius < 0 || simulation_distance < 0 {
        return Err(MultiplayerPacketError::NegativeValue);
    }
    let reduced_debug_info = read_bool(r)?;
    let show_death_screen = read_bool(r)?;
    let do_limited_crafting = read_bool(r)?;
    let common_spawn_info = decode_common_spawn_info(r)?;
    let online_mode = read_bool(r)?;
    let enforces_secure_chat = read_bool(r)?;
    Ok(ClientboundMultiplayer::Login {
        player_id,
        hardcore,
        levels,
        max_players,
        chunk_radius,
        simulation_distance,
        reduced_debug_info,
        show_death_screen,
        do_limited_crafting,
        common_spawn_info,
        online_mode,
        enforces_secure_chat,
    })
}

fn decode_map_item_data(
    r: &mut Reader<'_>,
) -> Result<ClientboundMultiplayer, MultiplayerPacketError> {
    let map_id = r.varint()?;
    let scale = r.take(1, 1)?[0] as i8;
    let locked = read_bool(r)?;
    let decorations = if read_bool(r)? {
        let len = nonneg(r.varint()?)?;
        if len > r.remaining().len() {
            return Err(MultiplayerPacketError::CollectionLimit);
        }
        let mut vec = frame_list(len);
        for _ in 0..len {
            let decoration_type_id = r.varint()?;
            if decoration_type_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let x = r.take(1, 1)?[0] as i8;
            let y = r.take(1, 1)?[0] as i8;
            let rot = r.take(1, 1)?[0] as i8;
            let name = if read_bool(r)? {
                Some(decode_nbt_component(r)?)
            } else {
                None
            };
            vec.push(MapDecorationWire {
                decoration_type_id,
                x,
                y,
                rot,
                name,
            });
        }
        Some(vec)
    } else {
        None
    };
    let width = r.take(1, 1)?[0];
    let color_patch = if width > 0 {
        let height = r.take(1, 1)?[0];
        let start_x = r.take(1, 1)?[0];
        let start_y = r.take(1, 1)?[0];
        let map_colors = decode_byte_array(r, 16_384)?;
        Some(MapPatchWire {
            start_x,
            start_y,
            width,
            height,
            map_colors,
        })
    } else {
        None
    };
    Ok(ClientboundMultiplayer::MapItemData {
        map_id,
        scale,
        locked,
        decorations,
        color_patch,
    })
}

fn decode_set_player_team(
    r: &mut Reader<'_>,
) -> Result<ClientboundMultiplayer, MultiplayerPacketError> {
    let name = read_string(r, 32_767, 32_767)?;
    let method = r.take(1, 1)?[0];
    let operation = match method {
        0 => {
            let parameters = decode_team_parameters(r)?;
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut players = frame_list(len);
            for _ in 0..len {
                players.push(read_string(r, 32_767, 32_767)?);
            }
            TeamOperationWire::Add {
                parameters,
                players,
            }
        }
        1 => TeamOperationWire::Remove,
        2 => TeamOperationWire::Change {
            parameters: decode_team_parameters(r)?,
        },
        3 | 4 => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut players = frame_list(len);
            for _ in 0..len {
                players.push(read_string(r, 32_767, 32_767)?);
            }
            if method == 3 {
                TeamOperationWire::Join { players }
            } else {
                TeamOperationWire::Leave { players }
            }
        }
        other => return Err(MultiplayerPacketError::InvalidEnum(i32::from(other))),
    };
    Ok(ClientboundMultiplayer::SetPlayerTeam { name, operation })
}

pub fn default_overworld_light_geometry() -> Result<ChunkGeometry, MultiplayerPacketError> {
    ChunkGeometry::new(-64, 384).map_err(map_semantic_error)
}

pub fn encode_clientbound(
    packet: &ClientboundMultiplayer,
) -> Result<Vec<u8>, MultiplayerPacketError> {
    encode_clientbound_with_geometry(packet, default_overworld_light_geometry()?)
}

pub fn encode_clientbound_with_geometry(
    packet: &ClientboundMultiplayer,
    light_geometry: ChunkGeometry,
) -> Result<Vec<u8>, MultiplayerPacketError> {
    let maximum_out = clientbound_payload_limit(packet.id());
    let mut out = Vec::new();
    match packet {
        ClientboundMultiplayer::PlayerInfoUpdate { actions, entries } => {
            if entries.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            out.push(*actions);
            push_varint(&mut out, entries.len() as i32);
            for entry in entries {
                check_frame_size(out.len(), maximum_out)?;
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
                    out.push(u8::from(entry.chat_session.is_some()));
                    if let Some(session) = &entry.chat_session {
                        out.extend_from_slice(&session.session_id);
                        out.extend_from_slice(&session.expires_at_ms.to_be_bytes());
                        encode_byte_array(&mut out, &session.public_key, 512)?;
                        encode_byte_array(&mut out, &session.key_signature, 4096)?;
                    }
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
            if uuids.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, uuids.len() as i32);
            for uuid in uuids {
                check_frame_size(out.len(), maximum_out)?;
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
            if ids.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, ids.len() as i32);
            for &id in ids {
                check_frame_size(out.len(), maximum_out)?;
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
        ClientboundMultiplayer::EntityPositionSyncStepped {
            entity_id,
            steps,
            yaw,
            pitch,
            on_ground,
        } => {
            if steps.is_empty() || steps.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            for step in steps {
                check_frame_size(out.len(), maximum_out)?;
                check_f64_arr(&step.position)?;
            }
            check_f32_arr(&[*yaw, *pitch])?;
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, 1); // PositionPath::Type::STEPPED
            push_varint(&mut out, steps.len() as i32);
            for step in steps {
                check_frame_size(out.len(), maximum_out)?;
                for coord in &step.position {
                    out.extend_from_slice(&coord.to_be_bytes());
                }
                push_varint(&mut out, step.tick_offset);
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
        ClientboundMultiplayer::MoveEntityPosStepped {
            entity_id,
            steps,
            on_ground,
        } => {
            if steps.is_empty() || steps.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let props = i32::from(*on_ground) | ((steps.len() as i32) << 1);
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, props);
            for step in steps {
                check_frame_size(out.len(), maximum_out)?;
                push_varint(&mut out, step.ticks);
                for d in &step.delta {
                    out.extend_from_slice(&d.to_be_bytes());
                }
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
        ClientboundMultiplayer::MoveEntityPosRotStepped {
            entity_id,
            steps,
            yaw,
            pitch,
            on_ground,
        } => {
            if steps.is_empty() || steps.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            check_f32_arr(&[*yaw, *pitch])?;
            let props = i32::from(*on_ground) | ((steps.len() as i32) << 1);
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, props);
            for step in steps {
                check_frame_size(out.len(), maximum_out)?;
                push_varint(&mut out, step.ticks);
                for d in &step.delta {
                    out.extend_from_slice(&d.to_be_bytes());
                }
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
                let vanilla = entry.to_vanilla()?;
                append_vanilla_optional_stack_to(&mut out, vanilla.as_ref())?;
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
                light_geometry,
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
        ClientboundMultiplayer::SetTimeClocks {
            game_time,
            clock_updates,
        } => {
            if clock_updates.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            out.extend_from_slice(&game_time.to_be_bytes());
            push_varint(&mut out, clock_updates.len() as i32);
            for entry in clock_updates {
                check_frame_size(out.len(), maximum_out)?;
                if entry.clock_id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                check_f32_arr(&[entry.partial_tick, entry.rate])?;
                push_varint(&mut out, entry.clock_id);
                push_varlong(&mut out, entry.total_ticks);
                out.extend_from_slice(&entry.partial_tick.to_be_bytes());
                out.extend_from_slice(&entry.rate.to_be_bytes());
            }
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
            if items.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *container_id);
            push_varint(&mut out, *state_id);
            push_varint(&mut out, items.len() as i32);
            for item in items {
                check_frame_size(out.len(), maximum_out)?;
                encode_optional_slot_stack(&mut out, item.as_ref())?;
            }
            encode_optional_slot_stack(&mut out, carried.as_ref())?;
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
            encode_optional_slot_stack(&mut out, item.as_ref())?;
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
        ClientboundMultiplayer::BlockDestruction {
            breaker_id,
            pos: [x, y, z],
            progress,
        } => {
            push_varint(&mut out, *breaker_id);
            let packed = packed_position::pack(*x, *y, *z)?;
            out.extend_from_slice(&packed.to_be_bytes());
            out.push(*progress);
        }
        ClientboundMultiplayer::BlockEntityData {
            pos: [x, y, z],
            block_entity_type,
            nbt,
        } => {
            if *block_entity_type < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let limits = NbtLimits {
                maximum_bytes: 8192,
                maximum_depth: 16,
                maximum_tags: 512,
                maximum_collection_length: 256,
                maximum_string_bytes: 1024,
            };
            let parsed = parse_prefix(nbt, RootMode::UnnamedNetwork, limits)?;
            if parsed.tag_id != 0x0a || parsed.consumed != nbt.len() {
                return Err(MultiplayerPacketError::InvalidScalar);
            }
            let packed = packed_position::pack(*x, *y, *z)?;
            out.extend_from_slice(&packed.to_be_bytes());
            push_varint(&mut out, *block_entity_type);
            out.extend_from_slice(nbt);
        }
        ClientboundMultiplayer::BlockEvent {
            pos: [x, y, z],
            action_id,
            action_param,
            block_id,
        } => {
            if *block_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let packed = packed_position::pack(*x, *y, *z)?;
            out.extend_from_slice(&packed.to_be_bytes());
            out.push(*action_id);
            out.push(*action_param);
            push_varint(&mut out, *block_id);
        }
        ClientboundMultiplayer::BossEvent { uuid, operation } => {
            out.extend_from_slice(uuid);
            match operation {
                BossEventOperation::Add {
                    name,
                    progress,
                    color,
                    overlay,
                    darken_screen,
                    play_music,
                    create_world_fog,
                } => {
                    if *color > 6 {
                        return Err(MultiplayerPacketError::InvalidEnum(i32::from(*color)));
                    }
                    if *overlay > 4 {
                        return Err(MultiplayerPacketError::InvalidEnum(i32::from(*overlay)));
                    }
                    check_f32_arr(&[*progress])?;
                    push_varint(&mut out, 0);
                    encode_nbt_component(&mut out, name)?;
                    out.extend_from_slice(&progress.to_be_bytes());
                    push_varint(&mut out, i32::from(*color));
                    push_varint(&mut out, i32::from(*overlay));
                    let flags = u8::from(*darken_screen)
                        | (u8::from(*play_music) << 1)
                        | (u8::from(*create_world_fog) << 2);
                    out.push(flags);
                }
                BossEventOperation::Remove => push_varint(&mut out, 1),
                BossEventOperation::UpdateProgress(progress) => {
                    check_f32_arr(&[*progress])?;
                    push_varint(&mut out, 2);
                    out.extend_from_slice(&progress.to_be_bytes());
                }
                BossEventOperation::UpdateName(name) => {
                    push_varint(&mut out, 3);
                    encode_nbt_component(&mut out, name)?;
                }
                BossEventOperation::UpdateStyle { color, overlay } => {
                    if *color > 6 {
                        return Err(MultiplayerPacketError::InvalidEnum(i32::from(*color)));
                    }
                    if *overlay > 4 {
                        return Err(MultiplayerPacketError::InvalidEnum(i32::from(*overlay)));
                    }
                    push_varint(&mut out, 4);
                    push_varint(&mut out, i32::from(*color));
                    push_varint(&mut out, i32::from(*overlay));
                }
                BossEventOperation::UpdateProperties {
                    darken_screen,
                    play_music,
                    create_world_fog,
                } => {
                    push_varint(&mut out, 5);
                    let flags = u8::from(*darken_screen)
                        | (u8::from(*play_music) << 1)
                        | (u8::from(*create_world_fog) << 2);
                    out.push(flags);
                }
            }
        }
        ClientboundMultiplayer::EntityEvent {
            entity_id,
            event_id,
        } => {
            out.extend_from_slice(&entity_id.to_be_bytes());
            out.push(*event_id as u8);
        }
        ClientboundMultiplayer::Explode {
            center,
            radius,
            block_count,
            player_knockback,
            explosion_particle,
            explosion_sound,
            block_particles,
            play_sound,
        } => {
            check_f64_arr(center)?;
            check_f32_arr(&[*radius])?;
            if let Some(kb) = player_knockback {
                check_f64_arr(kb)?;
            }
            if block_particles.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            for c in center {
                out.extend_from_slice(&c.to_be_bytes());
            }
            out.extend_from_slice(&radius.to_be_bytes());
            out.extend_from_slice(&block_count.to_be_bytes());
            out.push(u8::from(player_knockback.is_some()));
            if let Some(kb) = player_knockback {
                for c in kb {
                    out.extend_from_slice(&c.to_be_bytes());
                }
            }
            encode_particle_data(&mut out, explosion_particle)?;
            encode_sound_holder(&mut out, explosion_sound)?;
            push_varint(&mut out, block_particles.len() as i32);
            for entry in block_particles {
                check_frame_size(out.len(), maximum_out)?;
                check_f32_arr(&[entry.scaling, entry.speed])?;
                if entry.weight < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                encode_particle_data(&mut out, &entry.particle)?;
                out.extend_from_slice(&entry.scaling.to_be_bytes());
                out.extend_from_slice(&entry.speed.to_be_bytes());
                push_varint(&mut out, entry.weight);
            }
            out.push(u8::from(*play_sound));
        }
        ClientboundMultiplayer::GameEvent { event_id, param } => {
            check_f32_arr(&[*param])?;
            out.push(*event_id);
            out.extend_from_slice(&param.to_be_bytes());
        }
        ClientboundMultiplayer::LevelEvent {
            event_id,
            pos: [x, y, z],
            data,
            global_event,
        } => {
            out.extend_from_slice(&event_id.to_be_bytes());
            let packed = packed_position::pack(*x, *y, *z)?;
            out.extend_from_slice(&packed.to_be_bytes());
            out.extend_from_slice(&data.to_be_bytes());
            out.push(u8::from(*global_event));
        }
        ClientboundMultiplayer::LevelParticles {
            particle,
            override_limiter,
            always_show,
            position,
            offset,
            max_speed,
            count,
            randomization,
        } => {
            if *count < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            check_f64_arr(position)?;
            check_f32_arr(offset)?;
            check_f32_arr(max_speed)?;
            encode_particle_data(&mut out, particle)?;
            out.push(u8::from(*override_limiter));
            out.push(u8::from(*always_show));
            for v in position {
                out.extend_from_slice(&v.to_be_bytes());
            }
            for v in offset {
                out.extend_from_slice(&v.to_be_bytes());
            }
            for v in max_speed {
                out.extend_from_slice(&v.to_be_bytes());
            }
            push_varint(&mut out, *count);
            push_varint(&mut out, *randomization as i32);
        }
        ClientboundMultiplayer::MerchantOffers {
            container_id,
            offers,
            villager_level,
            villager_xp,
            show_progress,
            can_restock,
        } => {
            if *container_id < 0 || *villager_level < 0 || *villager_xp < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if offers.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *container_id);
            push_varint(&mut out, offers.len() as i32);
            for offer in offers {
                check_frame_size(out.len(), maximum_out)?;
                check_f32_arr(&[offer.price_multiplier])?;
                encode_merchant_cost(&mut out, &offer.base_cost_a)?;
                append_vanilla_optional_stack_to(&mut out, Some(&offer.result))?;
                out.push(u8::from(offer.cost_b.is_some()));
                if let Some(cost_b) = &offer.cost_b {
                    encode_merchant_cost(&mut out, cost_b)?;
                }
                out.push(u8::from(offer.out_of_stock));
                out.extend_from_slice(&offer.uses.to_be_bytes());
                out.extend_from_slice(&offer.max_uses.to_be_bytes());
                out.extend_from_slice(&offer.xp.to_be_bytes());
                out.extend_from_slice(&offer.special_price_diff.to_be_bytes());
                out.extend_from_slice(&offer.price_multiplier.to_be_bytes());
                out.extend_from_slice(&offer.demand.to_be_bytes());
            }
            push_varint(&mut out, *villager_level);
            push_varint(&mut out, *villager_xp);
            out.push(u8::from(*show_progress));
            out.push(u8::from(*can_restock));
        }
        ClientboundMultiplayer::MoveVehicle {
            position,
            y_rot,
            x_rot,
        } => {
            check_f64_arr(position)?;
            check_f32_arr(&[*y_rot, *x_rot])?;
            for c in position {
                out.extend_from_slice(&c.to_be_bytes());
            }
            out.extend_from_slice(&y_rot.to_be_bytes());
            out.extend_from_slice(&x_rot.to_be_bytes());
        }
        ClientboundMultiplayer::RemoveMobEffect {
            entity_id,
            effect_id,
        } => {
            if *effect_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, *effect_id);
        }
        ClientboundMultiplayer::SectionBlocksUpdate { section, changes } => {
            if changes.len() > 4096 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let packed_section = pack_section_pos(section[0], section[1], section[2])?;
            out.extend_from_slice(&packed_section.to_be_bytes());
            push_varint(&mut out, changes.len() as i32);
            for ch in changes {
                if ch.local_x >= 16 || ch.local_y >= 16 || ch.local_z >= 16 {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                if ch.block_state_id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                let local =
                    i64::from(ch.local_x) << 8 | i64::from(ch.local_z) << 4 | i64::from(ch.local_y);
                let packed = (i64::from(ch.block_state_id) << 12) | local;
                push_varlong(&mut out, packed);
            }
        }
        ClientboundMultiplayer::SetDefaultSpawnPosition {
            dimension_key,
            pos: [x, y, z],
            yaw,
            pitch,
        } => {
            validate_identifier(dimension_key)?;
            check_f32_arr(&[*yaw, *pitch])?;
            push_string(&mut out, dimension_key, 128)?;
            let packed = packed_position::pack(*x, *y, *z)?;
            out.extend_from_slice(&packed.to_be_bytes());
            out.extend_from_slice(&yaw.to_be_bytes());
            out.extend_from_slice(&pitch.to_be_bytes());
        }
        ClientboundMultiplayer::SetEntityData { entity_id, entries } => {
            push_varint(&mut out, *entity_id);
            encode_entity_data_entries(&mut out, entries)?;
        }
        ClientboundMultiplayer::SetExperience {
            progress,
            level,
            total_experience,
        } => {
            check_f32_arr(&[*progress])?;
            if *level < 0 || *total_experience < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            out.extend_from_slice(&progress.to_be_bytes());
            push_varint(&mut out, *level);
            push_varint(&mut out, *total_experience);
        }
        ClientboundMultiplayer::SetPassengers {
            vehicle_id,
            passengers,
        } => {
            if passengers.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *vehicle_id);
            push_varint(&mut out, passengers.len() as i32);
            for p in passengers {
                check_frame_size(out.len(), maximum_out)?;
                push_varint(&mut out, *p);
            }
        }
        ClientboundMultiplayer::Sound {
            sound,
            source,
            x_scaled_8,
            y_scaled_8,
            z_scaled_8,
            volume,
            pitch,
            seed,
        } => {
            check_f32_arr(&[*volume, *pitch])?;
            encode_sound_holder(&mut out, sound)?;
            push_varint(&mut out, *source as i32);
            out.extend_from_slice(&x_scaled_8.to_be_bytes());
            out.extend_from_slice(&y_scaled_8.to_be_bytes());
            out.extend_from_slice(&z_scaled_8.to_be_bytes());
            out.extend_from_slice(&volume.to_be_bytes());
            out.extend_from_slice(&pitch.to_be_bytes());
            out.extend_from_slice(&seed.to_be_bytes());
        }
        ClientboundMultiplayer::TakeItemEntity {
            item_entity_id,
            collector_id,
            amount,
        } => {
            if *amount < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *item_entity_id);
            push_varint(&mut out, *collector_id);
            push_varint(&mut out, *amount);
        }
        ClientboundMultiplayer::UpdateMobEffect {
            entity_id,
            effect_id,
            amplifier,
            duration_ticks,
            flags,
        } => {
            if *effect_id < 0 || *amplifier < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, *effect_id);
            push_varint(&mut out, *amplifier);
            push_varint(&mut out, *duration_ticks);
            out.push(*flags);
        }
        ClientboundMultiplayer::UpdateRecipes {
            item_sets,
            stonecutter_recipes,
        } => {
            if item_sets.len() > maximum_out || stonecutter_recipes.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, item_sets.len() as i32);
            for (key, items) in item_sets {
                check_frame_size(out.len(), maximum_out)?;
                validate_identifier(key)?;
                if items.len() > maximum_out {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                push_string(&mut out, key, 128)?;
                push_varint(&mut out, items.len() as i32);
                for item_id in items {
                    check_frame_size(out.len(), maximum_out)?;
                    if *item_id < 0 {
                        return Err(MultiplayerPacketError::NegativeValue);
                    }
                    push_varint(&mut out, *item_id);
                }
            }
            push_varint(&mut out, stonecutter_recipes.len() as i32);
            for (input, display) in stonecutter_recipes {
                check_frame_size(out.len(), maximum_out)?;
                encode_holder_set(&mut out, input)?;
                encode_slot_display(&mut out, display, 0)?;
            }
        }
        ClientboundMultiplayer::BundleDelimiter
        | ClientboundMultiplayer::ChunkBatchStart
        | ClientboundMultiplayer::LowDiskSpaceWarning
        | ClientboundMultiplayer::PlayerCombatEnter
        | ClientboundMultiplayer::StartConfiguration
        | ClientboundMultiplayer::ClearDialog => {}
        ClientboundMultiplayer::AwardStats { stats } => {
            if stats.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, stats.len() as i32);
            for &(stat_type, stat_value, count) in stats {
                check_frame_size(out.len(), maximum_out)?;
                if stat_type < 0 || stat_value < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                push_varint(&mut out, stat_type);
                push_varint(&mut out, stat_value);
                push_varint(&mut out, count);
            }
        }
        ClientboundMultiplayer::BlockChangedAck { sequence } => {
            if *sequence < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *sequence);
        }
        ClientboundMultiplayer::ChangeDifficulty { difficulty, locked } => {
            push_varint(&mut out, *difficulty as i32);
            out.push(u8::from(*locked));
        }
        ClientboundMultiplayer::ChunkBatchFinished { batch_size } => {
            if *batch_size < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *batch_size);
        }
        ClientboundMultiplayer::ChunksBiomes { chunks } => {
            if chunks.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, chunks.len() as i32);
            for c in chunks {
                check_frame_size(out.len(), maximum_out)?;
                out.extend_from_slice(&pack_chunk_pos(c.chunk_x, c.chunk_z).to_be_bytes());
                encode_byte_array(&mut out, &c.buffer, 2_097_152)?;
            }
        }
        ClientboundMultiplayer::ClearTitles { reset_times } => {
            out.push(u8::from(*reset_times));
        }
        ClientboundMultiplayer::CommandSuggestions {
            id,
            start,
            length,
            suggestions,
        } => {
            if suggestions.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *id);
            push_varint(&mut out, *start);
            push_varint(&mut out, *length);
            push_varint(&mut out, suggestions.len() as i32);
            for entry in suggestions {
                check_frame_size(out.len(), maximum_out)?;
                push_string(&mut out, &entry.text, 32_767)?;
                out.push(u8::from(entry.tooltip.is_some()));
                if let Some(tip) = &entry.tooltip {
                    encode_nbt_component(&mut out, tip)?;
                }
            }
        }
        ClientboundMultiplayer::Commands {
            entries,
            root_index,
        } => {
            if *root_index < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if entries.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, entries.len() as i32);
            for entry in entries {
                check_frame_size(out.len(), maximum_out)?;
                encode_command_node_entry(&mut out, entry)?;
            }
            push_varint(&mut out, *root_index);
        }
        ClientboundMultiplayer::CookieRequest { key } => {
            encode_identifier_field(&mut out, key)?;
        }
        ClientboundMultiplayer::Cooldown {
            cooldown_group,
            duration,
        } => {
            if *duration < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            encode_identifier_field(&mut out, cooldown_group)?;
            push_varint(&mut out, *duration);
        }
        ClientboundMultiplayer::CustomChatCompletions { action, entries } => {
            if entries.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *action as i32);
            push_varint(&mut out, entries.len() as i32);
            for e in entries {
                check_frame_size(out.len(), maximum_out)?;
                push_string(&mut out, e, 32_767)?;
            }
        }
        ClientboundMultiplayer::CustomPayload { channel, data } => {
            if data.len() > 1_048_576 {
                return Err(MultiplayerPacketError::PayloadLimit);
            }
            encode_identifier_field(&mut out, channel)?;
            out.extend_from_slice(data);
        }
        ClientboundMultiplayer::DebugBlockValue { pos, update } => {
            encode_packed_block_pos(&mut out, *pos)?;
            encode_debug_subscription_update(&mut out, update)?;
        }
        ClientboundMultiplayer::DebugChunkValue {
            chunk_x,
            chunk_z,
            update,
        } => {
            out.extend_from_slice(&pack_chunk_pos(*chunk_x, *chunk_z).to_be_bytes());
            encode_debug_subscription_update(&mut out, update)?;
        }
        ClientboundMultiplayer::DebugEntityValue { entity_id, update } => {
            push_varint(&mut out, *entity_id);
            encode_debug_subscription_update(&mut out, update)?;
        }
        ClientboundMultiplayer::DebugEvent { event } => {
            encode_debug_subscription_event(&mut out, event)?;
        }
        ClientboundMultiplayer::DebugSample {
            sample,
            sample_type,
        } => {
            if *sample_type != 0 {
                return Err(MultiplayerPacketError::InvalidEnum(*sample_type));
            }
            encode_long_array(&mut out, sample, maximum_out / 8)?;
            push_varint(&mut out, *sample_type);
        }
        ClientboundMultiplayer::DeleteChat { signature } => {
            encode_msg_sig_packed(&mut out, signature)?;
        }
        ClientboundMultiplayer::Disconnect { reason }
        | ClientboundMultiplayer::SetActionBarText { text: reason }
        | ClientboundMultiplayer::SetSubtitleText { text: reason }
        | ClientboundMultiplayer::SetTitleText { text: reason } => {
            encode_nbt_component(&mut out, reason)?;
        }
        ClientboundMultiplayer::DisguisedChat { message, chat_type } => {
            encode_nbt_component(&mut out, message)?;
            encode_chat_type_bound(&mut out, chat_type)?;
        }
        ClientboundMultiplayer::AddTransientBlock {
            pos,
            block_state_id,
        } => {
            if *block_state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            encode_packed_block_pos(&mut out, *pos)?;
            push_varint(&mut out, *block_state_id);
        }
        ClientboundMultiplayer::ForgetLevelChunk { chunk_x, chunk_z } => {
            out.extend_from_slice(&pack_chunk_pos(*chunk_x, *chunk_z).to_be_bytes());
        }
        ClientboundMultiplayer::GameRuleValues { values } => {
            if values.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, values.len() as i32);
            for (k, v) in values {
                check_frame_size(out.len(), maximum_out)?;
                encode_identifier_field(&mut out, k)?;
                push_string(&mut out, v, 32_767)?;
            }
        }
        ClientboundMultiplayer::GameTestHighlightPos {
            absolute_pos,
            relative_pos,
        } => {
            encode_packed_block_pos(&mut out, *absolute_pos)?;
            encode_packed_block_pos(&mut out, *relative_pos)?;
        }
        ClientboundMultiplayer::MountScreenOpen {
            container_id,
            inventory_columns,
            entity_id,
        } => {
            if *container_id < 0 || *inventory_columns < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *container_id);
            push_varint(&mut out, *inventory_columns);
            out.extend_from_slice(&entity_id.to_be_bytes());
        }
        ClientboundMultiplayer::InitializeBorder {
            center_x,
            center_z,
            old_size,
            new_size,
            lerp_time,
            new_absolute_max_size,
            warning_blocks,
            warning_time,
        } => {
            check_f64_arr(&[*center_x, *center_z, *old_size, *new_size])?;
            out.extend_from_slice(&center_x.to_be_bytes());
            out.extend_from_slice(&center_z.to_be_bytes());
            out.extend_from_slice(&old_size.to_be_bytes());
            out.extend_from_slice(&new_size.to_be_bytes());
            push_varlong(&mut out, *lerp_time);
            push_varint(&mut out, *new_absolute_max_size);
            push_varint(&mut out, *warning_blocks);
            push_varint(&mut out, *warning_time);
        }
        ClientboundMultiplayer::KeepAlive { id } => {
            out.extend_from_slice(&id.to_be_bytes());
        }
        ClientboundMultiplayer::LevelChunkWithLight {
            chunk_x,
            chunk_z,
            heightmaps,
            chunk_buffer,
            block_entities,
            sky_y_mask,
            block_y_mask,
            empty_sky_y_mask,
            empty_block_y_mask,
            sky_updates,
            block_updates,
        } => {
            encode_level_chunk_with_light(
                &mut out,
                light_geometry,
                *chunk_x,
                *chunk_z,
                heightmaps,
                chunk_buffer,
                block_entities,
                *sky_y_mask,
                *block_y_mask,
                *empty_sky_y_mask,
                *empty_block_y_mask,
                sky_updates,
                block_updates,
            )?;
        }
        ClientboundMultiplayer::Login {
            player_id,
            hardcore,
            levels,
            max_players,
            chunk_radius,
            simulation_distance,
            reduced_debug_info,
            show_death_screen,
            do_limited_crafting,
            common_spawn_info,
            online_mode,
            enforces_secure_chat,
        } => {
            if *max_players < 0 || *chunk_radius < 0 || *simulation_distance < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if levels.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            out.extend_from_slice(&player_id.to_be_bytes());
            out.push(u8::from(*hardcore));
            push_varint(&mut out, levels.len() as i32);
            for lvl in levels {
                check_frame_size(out.len(), maximum_out)?;
                encode_identifier_field(&mut out, lvl)?;
            }
            push_varint(&mut out, *max_players);
            push_varint(&mut out, *chunk_radius);
            push_varint(&mut out, *simulation_distance);
            out.push(u8::from(*reduced_debug_info));
            out.push(u8::from(*show_death_screen));
            out.push(u8::from(*do_limited_crafting));
            encode_common_spawn_info(&mut out, common_spawn_info)?;
            out.push(u8::from(*online_mode));
            out.push(u8::from(*enforces_secure_chat));
        }
        ClientboundMultiplayer::MapItemData {
            map_id,
            scale,
            locked,
            decorations,
            color_patch,
        } => {
            push_varint(&mut out, *map_id);
            out.push(*scale as u8);
            out.push(u8::from(*locked));
            out.push(u8::from(decorations.is_some()));
            if let Some(decs) = decorations {
                if decs.len() > maximum_out {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                push_varint(&mut out, decs.len() as i32);
                for d in decs {
                    check_frame_size(out.len(), maximum_out)?;
                    if d.decoration_type_id < 0 {
                        return Err(MultiplayerPacketError::NegativeValue);
                    }
                    push_varint(&mut out, d.decoration_type_id);
                    out.push(d.x as u8);
                    out.push(d.y as u8);
                    out.push(d.rot as u8);
                    out.push(u8::from(d.name.is_some()));
                    if let Some(name) = &d.name {
                        encode_nbt_component(&mut out, name)?;
                    }
                }
            }
            if let Some(patch) = color_patch {
                if patch.width == 0 {
                    return Err(MultiplayerPacketError::InvalidScalar);
                }
                out.push(patch.width);
                out.push(patch.height);
                out.push(patch.start_x);
                out.push(patch.start_y);
                encode_byte_array(&mut out, &patch.map_colors, 16_384)?;
            } else {
                out.push(0);
            }
        }
        ClientboundMultiplayer::MoveMinecartAlongTrack {
            entity_id,
            lerp_steps,
        } => {
            if lerp_steps.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, lerp_steps.len() as i32);
            for step in lerp_steps {
                check_frame_size(out.len(), maximum_out)?;
                check_f32_arr(&[step.y_rot, step.x_rot, step.weight])?;
                encode_vec3_f64(&mut out, step.position)?;
                encode_vec3_f64(&mut out, step.movement)?;
                out.push(pack_degrees(step.y_rot));
                out.push(pack_degrees(step.x_rot));
                out.extend_from_slice(&step.weight.to_be_bytes());
            }
        }
        ClientboundMultiplayer::OpenBook { hand } => {
            push_varint(&mut out, *hand as i32);
        }
        ClientboundMultiplayer::OpenSignEditor { pos, slot } => {
            encode_packed_block_pos(&mut out, *pos)?;
            push_varint(&mut out, *slot as i32);
        }
        ClientboundMultiplayer::Ping { id } => {
            out.extend_from_slice(&id.to_be_bytes());
        }
        ClientboundMultiplayer::PongResponse { time } => {
            out.extend_from_slice(&time.to_be_bytes());
        }
        ClientboundMultiplayer::PlaceGhostRecipe {
            container_id,
            recipe_display,
        } => {
            if *container_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *container_id);
            encode_recipe_display(&mut out, recipe_display)?;
        }
        ClientboundMultiplayer::PlayerAbilities {
            invulnerable,
            flying,
            can_fly,
            instabuild,
            flying_speed,
            walking_speed,
        } => {
            check_f32_arr(&[*flying_speed, *walking_speed])?;
            let bitfield = u8::from(*invulnerable)
                | (u8::from(*flying) << 1)
                | (u8::from(*can_fly) << 2)
                | (u8::from(*instabuild) << 3);
            out.push(bitfield);
            out.extend_from_slice(&flying_speed.to_be_bytes());
            out.extend_from_slice(&walking_speed.to_be_bytes());
        }
        ClientboundMultiplayer::PlayerChat {
            global_index,
            sender,
            index,
            signature,
            body,
            unsigned_content,
            filter_mask,
            chat_type,
        } => {
            if *global_index < 0 || *index < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *global_index);
            out.extend_from_slice(sender);
            push_varint(&mut out, *index);
            out.push(u8::from(signature.is_some()));
            if let Some(sig) = signature {
                out.extend_from_slice(sig.as_slice());
            }
            encode_signed_msg_body(&mut out, body)?;
            out.push(u8::from(unsigned_content.is_some()));
            if let Some(uc) = unsigned_content {
                encode_nbt_component(&mut out, uc)?;
            }
            encode_filter_mask(&mut out, filter_mask)?;
            encode_chat_type_bound(&mut out, chat_type)?;
        }
        ClientboundMultiplayer::PlayerCombatEnd { duration } => {
            if *duration < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *duration);
        }
        ClientboundMultiplayer::PlayerCombatKill { player_id, message } => {
            push_varint(&mut out, *player_id);
            encode_nbt_component(&mut out, message)?;
        }
        ClientboundMultiplayer::PlayerLookAt {
            from_anchor,
            target,
            at_entity,
        } => {
            push_varint(&mut out, *from_anchor as i32);
            encode_vec3_f64(&mut out, *target)?;
            out.push(u8::from(at_entity.is_some()));
            if let Some((entity_id, to_anchor)) = at_entity {
                push_varint(&mut out, *entity_id);
                push_varint(&mut out, *to_anchor as i32);
            }
        }
        ClientboundMultiplayer::PlayerPosition {
            id,
            change,
            relatives,
        } => {
            push_varint(&mut out, *id);
            encode_position_move_rotation(&mut out, change)?;
            out.extend_from_slice(&relatives.to_be_bytes());
        }
        ClientboundMultiplayer::PlayerRotation {
            y_rot,
            relative_y,
            x_rot,
            relative_x,
        } => {
            check_f32_arr(&[*y_rot, *x_rot])?;
            out.extend_from_slice(&y_rot.to_be_bytes());
            out.push(u8::from(*relative_y));
            out.extend_from_slice(&x_rot.to_be_bytes());
            out.push(u8::from(*relative_x));
        }
        ClientboundMultiplayer::RecipeBookAdd { entries, replace } => {
            if entries.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, entries.len() as i32);
            for entry in entries {
                check_frame_size(out.len(), maximum_out)?;
                encode_recipe_book_add_entry(&mut out, entry)?;
            }
            out.push(u8::from(*replace));
        }
        ClientboundMultiplayer::RecipeBookRemove { recipes } => {
            encode_varint_array(&mut out, recipes, maximum_out, true)?;
        }
        ClientboundMultiplayer::RecipeBookSettings(s) => {
            for ts in [s.crafting, s.furnace, s.blast_furnace, s.smoker] {
                out.push(u8::from(ts.open));
                out.push(u8::from(ts.filtering));
            }
        }
        ClientboundMultiplayer::ResetScore {
            owner,
            objective_name,
        } => {
            push_string(&mut out, owner, 32_767)?;
            out.push(u8::from(objective_name.is_some()));
            if let Some(obj) = objective_name {
                push_string(&mut out, obj, 32_767)?;
            }
        }
        ClientboundMultiplayer::ResourcePackPop { id } => {
            out.push(u8::from(id.is_some()));
            if let Some(uuid) = id {
                out.extend_from_slice(uuid);
            }
        }
        ClientboundMultiplayer::ResourcePackPush {
            id,
            url,
            hash,
            required,
            prompt,
        } => {
            out.extend_from_slice(id);
            push_string(&mut out, url, 32_767)?;
            push_string(&mut out, hash, 40)?;
            out.push(u8::from(*required));
            out.push(u8::from(prompt.is_some()));
            if let Some(p) = prompt {
                encode_nbt_component(&mut out, p)?;
            }
        }
        ClientboundMultiplayer::PostEffects { post_effects } => {
            if post_effects.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, post_effects.len() as i32);
            for id in post_effects {
                check_frame_size(out.len(), maximum_out)?;
                encode_identifier_field(&mut out, id)?;
            }
        }
        ClientboundMultiplayer::SelectAdvancementsTab { tab } => {
            out.push(u8::from(tab.is_some()));
            if let Some(id) = tab {
                encode_identifier_field(&mut out, id)?;
            }
        }
        ClientboundMultiplayer::ServerData { motd, icon_bytes } => {
            encode_nbt_component(&mut out, motd)?;
            out.push(u8::from(icon_bytes.is_some()));
            if let Some(icon) = icon_bytes {
                encode_byte_array(&mut out, icon, 65_536)?;
            }
        }
        ClientboundMultiplayer::SetBorderCenter {
            new_center_x,
            new_center_z,
        } => {
            check_f64_arr(&[*new_center_x, *new_center_z])?;
            out.extend_from_slice(&new_center_x.to_be_bytes());
            out.extend_from_slice(&new_center_z.to_be_bytes());
        }
        ClientboundMultiplayer::SetBorderLerpSize {
            old_size,
            new_size,
            lerp_time,
        } => {
            check_f64_arr(&[*old_size, *new_size])?;
            out.extend_from_slice(&old_size.to_be_bytes());
            out.extend_from_slice(&new_size.to_be_bytes());
            push_varlong(&mut out, *lerp_time);
        }
        ClientboundMultiplayer::SetBorderSize { size } => {
            check_f64_arr(&[*size])?;
            out.extend_from_slice(&size.to_be_bytes());
        }
        ClientboundMultiplayer::SetBorderWarningDelay { warning_delay } => {
            push_varint(&mut out, *warning_delay);
        }
        ClientboundMultiplayer::SetBorderWarningDistance { warning_blocks } => {
            push_varint(&mut out, *warning_blocks);
        }
        ClientboundMultiplayer::SetCamera { camera_id } => {
            push_varint(&mut out, *camera_id);
        }
        ClientboundMultiplayer::SetChunkCacheCenter { x, z } => {
            push_varint(&mut out, *x);
            push_varint(&mut out, *z);
        }
        ClientboundMultiplayer::SetChunkCacheRadius { radius } => {
            if *radius < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *radius);
        }
        ClientboundMultiplayer::SetCursorItem { contents } => {
            encode_optional_slot_stack(&mut out, contents.as_ref())?;
        }
        ClientboundMultiplayer::SetDisplayObjective {
            slot,
            objective_name,
        } => {
            if !(0..=18).contains(slot) {
                return Err(MultiplayerPacketError::InvalidEnum(*slot));
            }
            push_varint(&mut out, *slot);
            push_string(&mut out, objective_name, 32_767)?;
        }
        ClientboundMultiplayer::SetEntityLink { source_id, dest_id } => {
            out.extend_from_slice(&source_id.to_be_bytes());
            out.extend_from_slice(&dest_id.to_be_bytes());
        }
        ClientboundMultiplayer::SetHeldSlot { slot } => {
            if *slot < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *slot);
        }
        ClientboundMultiplayer::SetObjective {
            objective_name,
            operation,
        } => {
            push_string(&mut out, objective_name, 32_767)?;
            match operation {
                ObjectiveOperationWire::Add {
                    display_name,
                    render_type,
                    number_format,
                } => {
                    out.push(0);
                    encode_nbt_component(&mut out, display_name)?;
                    push_varint(&mut out, *render_type as i32);
                    out.push(u8::from(number_format.is_some()));
                    if let Some(nf) = number_format {
                        encode_number_format(&mut out, nf)?;
                    }
                }
                ObjectiveOperationWire::Remove => out.push(1),
                ObjectiveOperationWire::Change {
                    display_name,
                    render_type,
                    number_format,
                } => {
                    out.push(2);
                    encode_nbt_component(&mut out, display_name)?;
                    push_varint(&mut out, *render_type as i32);
                    out.push(u8::from(number_format.is_some()));
                    if let Some(nf) = number_format {
                        encode_number_format(&mut out, nf)?;
                    }
                }
            }
        }
        ClientboundMultiplayer::SetPlayerInventory { slot, contents } => {
            if *slot < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *slot);
            encode_optional_slot_stack(&mut out, contents.as_ref())?;
        }
        ClientboundMultiplayer::SetPlayerTeam { name, operation } => {
            push_string(&mut out, name, 32_767)?;
            match operation {
                TeamOperationWire::Add {
                    parameters,
                    players,
                } => {
                    out.push(0);
                    encode_team_parameters(&mut out, parameters)?;
                    if players.len() > maximum_out {
                        return Err(MultiplayerPacketError::CollectionLimit);
                    }
                    push_varint(&mut out, players.len() as i32);
                    for p in players {
                        check_frame_size(out.len(), maximum_out)?;
                        push_string(&mut out, p, 32_767)?;
                    }
                }
                TeamOperationWire::Remove => out.push(1),
                TeamOperationWire::Change { parameters } => {
                    out.push(2);
                    encode_team_parameters(&mut out, parameters)?;
                }
                TeamOperationWire::Join { players } | TeamOperationWire::Leave { players } => {
                    let method = if matches!(operation, TeamOperationWire::Join { .. }) {
                        3
                    } else {
                        4
                    };
                    out.push(method);
                    if players.len() > maximum_out {
                        return Err(MultiplayerPacketError::CollectionLimit);
                    }
                    push_varint(&mut out, players.len() as i32);
                    for p in players {
                        check_frame_size(out.len(), maximum_out)?;
                        push_string(&mut out, p, 32_767)?;
                    }
                }
            }
        }
        ClientboundMultiplayer::SetScore {
            owner,
            objective_name,
            score,
            display,
            number_format,
        } => {
            push_string(&mut out, owner, 32_767)?;
            push_string(&mut out, objective_name, 32_767)?;
            push_varint(&mut out, *score);
            out.push(u8::from(display.is_some()));
            if let Some(d) = display {
                encode_nbt_component(&mut out, d)?;
            }
            out.push(u8::from(number_format.is_some()));
            if let Some(nf) = number_format {
                encode_number_format(&mut out, nf)?;
            }
        }
        ClientboundMultiplayer::SetSimulationDistance {
            simulation_distance,
        } => {
            if *simulation_distance < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *simulation_distance);
        }
        ClientboundMultiplayer::SetTitlesAnimation {
            fade_in,
            stay,
            fade_out,
        } => {
            out.extend_from_slice(&fade_in.to_be_bytes());
            out.extend_from_slice(&stay.to_be_bytes());
            out.extend_from_slice(&fade_out.to_be_bytes());
        }
        ClientboundMultiplayer::SoundEntity {
            sound,
            source,
            entity_id,
            volume,
            pitch,
            seed,
        } => {
            check_f32_arr(&[*volume, *pitch])?;
            encode_sound_holder(&mut out, sound)?;
            push_varint(&mut out, *source as i32);
            push_varint(&mut out, *entity_id);
            out.extend_from_slice(&volume.to_be_bytes());
            out.extend_from_slice(&pitch.to_be_bytes());
            out.extend_from_slice(&seed.to_be_bytes());
        }
        ClientboundMultiplayer::StopSound { source, name } => {
            let flags = u8::from(source.is_some()) | (u8::from(name.is_some()) << 1);
            out.push(flags);
            if let Some(s) = source {
                push_varint(&mut out, *s as i32);
            }
            if let Some(n) = name {
                encode_identifier_field(&mut out, n)?;
            }
        }
        ClientboundMultiplayer::StoreCookie { key, payload } => {
            encode_identifier_field(&mut out, key)?;
            encode_byte_array(&mut out, payload, 5120)?;
        }
        ClientboundMultiplayer::TabList { header, footer } => {
            encode_nbt_component(&mut out, header)?;
            encode_nbt_component(&mut out, footer)?;
        }
        ClientboundMultiplayer::TagQuery {
            transaction_id,
            tag,
        } => {
            push_varint(&mut out, *transaction_id);
            encode_optional_unnamed_nbt_bytes(&mut out, tag.as_deref(), true, 65_536)?;
        }
        ClientboundMultiplayer::TeleportEntity {
            entity_id,
            change,
            relatives,
            on_ground,
        } => {
            push_varint(&mut out, *entity_id);
            encode_position_move_rotation(&mut out, change)?;
            out.extend_from_slice(&relatives.to_be_bytes());
            out.push(u8::from(*on_ground));
        }
        ClientboundMultiplayer::TestInstanceBlockStatus { status, size } => {
            encode_nbt_component(&mut out, status)?;
            out.push(u8::from(size.is_some()));
            if let Some(v) = size {
                encode_vec3i_varint(&mut out, *v);
            }
        }
        ClientboundMultiplayer::TickingState {
            tick_rate,
            is_frozen,
        } => {
            check_f32_arr(&[*tick_rate])?;
            out.extend_from_slice(&tick_rate.to_be_bytes());
            out.push(u8::from(*is_frozen));
        }
        ClientboundMultiplayer::TickingStep { tick_steps } => {
            if *tick_steps < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *tick_steps);
        }
        ClientboundMultiplayer::Transfer { host, port } => {
            push_string(&mut out, host, 32_767)?;
            push_varint(&mut out, *port);
        }
        ClientboundMultiplayer::UpdateAdvancements {
            should_reset,
            added,
            removed,
            progress,
            show_advancements,
        } => {
            if added.len() > maximum_out
                || removed.len() > maximum_out
                || progress.len() > maximum_out
            {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            out.push(u8::from(*should_reset));
            push_varint(&mut out, added.len() as i32);
            for adv in added {
                check_frame_size(out.len(), maximum_out)?;
                encode_advancement_wire(&mut out, adv)?;
            }
            push_varint(&mut out, removed.len() as i32);
            for id in removed {
                check_frame_size(out.len(), maximum_out)?;
                encode_identifier_field(&mut out, id)?;
            }
            push_varint(&mut out, progress.len() as i32);
            for (adv_id, criteria) in progress {
                check_frame_size(out.len(), maximum_out)?;
                encode_identifier_field(&mut out, adv_id)?;
                if criteria.len() > maximum_out {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                push_varint(&mut out, criteria.len() as i32);
                for (crit_id, obtained) in criteria {
                    check_frame_size(out.len(), maximum_out)?;
                    push_string(&mut out, crit_id, 32_767)?;
                    out.push(u8::from(obtained.is_some()));
                    if let Some(ms) = obtained {
                        out.extend_from_slice(&ms.to_be_bytes());
                    }
                }
            }
            out.push(u8::from(*show_advancements));
        }
        ClientboundMultiplayer::UpdateAttributes {
            entity_id,
            attributes,
        } => {
            // The outer attribute list has an explicit protocol limit. Its modifiers do not.
            if attributes.len() > 128 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, attributes.len() as i32);
            for snap in attributes {
                if snap.attribute_id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                check_f64_arr(&[snap.base])?;
                if snap.modifiers.len() > maximum_out {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                push_varint(&mut out, snap.attribute_id);
                out.extend_from_slice(&snap.base.to_be_bytes());
                push_varint(&mut out, snap.modifiers.len() as i32);
                for m in &snap.modifiers {
                    check_frame_size(out.len(), maximum_out)?;
                    if m.operation > 2 {
                        return Err(MultiplayerPacketError::InvalidEnum(i32::from(m.operation)));
                    }
                    check_f64_arr(&[m.amount])?;
                    encode_identifier_field(&mut out, &m.id)?;
                    out.extend_from_slice(&m.amount.to_be_bytes());
                    push_varint(&mut out, i32::from(m.operation));
                }
            }
        }
        ClientboundMultiplayer::UpdateTags { registries } => {
            if registries.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, registries.len() as i32);
            for (reg_id, tags) in registries {
                check_frame_size(out.len(), maximum_out)?;
                encode_identifier_field(&mut out, reg_id)?;
                if tags.len() > maximum_out {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                push_varint(&mut out, tags.len() as i32);
                for (tag_id, ids) in tags {
                    check_frame_size(out.len(), maximum_out)?;
                    encode_identifier_field(&mut out, tag_id)?;
                    encode_varint_array(&mut out, ids, MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES, true)?;
                }
            }
        }
        ClientboundMultiplayer::ProjectilePower {
            entity_id,
            acceleration_power,
        } => {
            check_f64_arr(&[*acceleration_power])?;
            push_varint(&mut out, *entity_id);
            out.extend_from_slice(&acceleration_power.to_be_bytes());
        }
        ClientboundMultiplayer::CustomReportDetails { details } => {
            if details.len() > 32 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, details.len() as i32);
            for (k, v) in details {
                push_string(&mut out, k, 128)?;
                push_string(&mut out, v, 4096)?;
            }
        }
        ClientboundMultiplayer::ServerLinks { links } => {
            if links.len() > maximum_out {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, links.len() as i32);
            for entry in links {
                check_frame_size(out.len(), maximum_out)?;
                match &entry.kind {
                    ServerLinkKindWire::BuiltIn(id) => {
                        if !(0..=9).contains(id) {
                            return Err(MultiplayerPacketError::InvalidEnum(*id));
                        }
                        out.push(1);
                        push_varint(&mut out, *id);
                    }
                    ServerLinkKindWire::Custom(comp) => {
                        out.push(0);
                        encode_nbt_component(&mut out, comp)?;
                    }
                }
                push_string(&mut out, &entry.link, 32_767)?;
            }
        }
        ClientboundMultiplayer::Waypoint {
            operation,
            waypoint,
        } => {
            push_varint(&mut out, *operation as i32);
            encode_tracked_waypoint(&mut out, waypoint)?;
        }
        ClientboundMultiplayer::ShowDialog { dialog } => match dialog {
            DialogHolderWire::Reference(id) => {
                if *id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                push_varint(&mut out, id.saturating_add(1));
            }
            DialogHolderWire::DirectNbt(nbt) => {
                push_varint(&mut out, 0);
                encode_unnamed_nbt_bytes(&mut out, nbt, true, 65_536)?;
            }
        },
    }
    check_frame_size(out.len(), maximum_out)?;
    Ok(out)
}

pub fn decode_clientbound(
    id: i32,
    payload: &[u8],
) -> Result<ClientboundMultiplayer, MultiplayerPacketError> {
    decode_clientbound_with_geometry(id, payload, default_overworld_light_geometry()?)
}

pub fn decode_clientbound_with_geometry(
    id: i32,
    payload: &[u8],
    light_geometry: ChunkGeometry,
) -> Result<ClientboundMultiplayer, MultiplayerPacketError> {
    let maximum_in = clientbound_payload_limit(id);
    if payload.len() > maximum_in {
        return Err(MultiplayerPacketError::PayloadLimit);
    }
    let mut r = Reader::new(payload);
    let packet = match id {
        CLIENTBOUND_PLAYER_INFO_UPDATE_ID => {
            let actions = r.take(1, 1)?[0];
            let count = nonneg(r.varint()?)?;
            if count > r.remaining().len() / 16 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut entries = frame_list(count);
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
                let chat_session =
                    if actions & PLAYER_INFO_INITIALIZE_CHAT != 0 && read_bool(&mut r)? {
                        let mut session_id = [0; 16];
                        session_id.copy_from_slice(r.take(16, 16)?);
                        Some(RemoteChatSession {
                            session_id,
                            expires_at_ms: read_i64_be(&mut r)?,
                            public_key: decode_byte_array(&mut r, 512)?,
                            key_signature: decode_byte_array(&mut r, 4096)?,
                        })
                    } else {
                        None
                    };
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
                    chat_session,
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
            if count > r.remaining().len() / 16 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut uuids = frame_list(count);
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
            if count > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut ids = frame_list(count);
            for _ in 0..count {
                ids.push(r.varint()?);
            }
            ClientboundMultiplayer::RemoveEntities(ids)
        }
        CLIENTBOUND_ENTITY_POSITION_SYNC_ID => {
            let entity_id = r.varint()?;
            let path_type = r.varint()?;
            match path_type {
                0 => {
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
                1 => {
                    let count = nonneg(r.varint()?)?;
                    if count == 0 || count > r.remaining().len() / 25 {
                        return Err(MultiplayerPacketError::CollectionLimit);
                    }
                    let mut steps = frame_list(count);
                    for _ in 0..count {
                        let position = [
                            read_f64_be(&mut r)?,
                            read_f64_be(&mut r)?,
                            read_f64_be(&mut r)?,
                        ];
                        let tick_offset = r.varint()?;
                        steps.push(PositionStepWire {
                            position,
                            tick_offset,
                        });
                    }
                    let yaw = read_f32_be(&mut r)?;
                    let pitch = read_f32_be(&mut r)?;
                    let on_ground = read_bool(&mut r)?;
                    ClientboundMultiplayer::EntityPositionSyncStepped {
                        entity_id,
                        steps,
                        yaw,
                        pitch,
                        on_ground,
                    }
                }
                _ => return Err(MultiplayerPacketError::InvalidEnum(path_type)),
            }
        }
        CLIENTBOUND_MOVE_ENTITY_POS_ID => {
            let entity_id = r.varint()?;
            let props = r.varint()?;
            let on_ground = (props & 1) != 0;
            let step_count = (props as u32) >> 1;
            if step_count == 0 {
                let delta = [
                    read_i16_be(&mut r)?,
                    read_i16_be(&mut r)?,
                    read_i16_be(&mut r)?,
                ];
                ClientboundMultiplayer::MoveEntityPos {
                    entity_id,
                    delta,
                    on_ground,
                }
            } else {
                let count = step_count as usize;
                if count > r.remaining().len() / 7 {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let mut steps = Vec::with_capacity(count);
                for _ in 0..count {
                    let ticks = r.varint()?;
                    let delta = [
                        read_i16_be(&mut r)?,
                        read_i16_be(&mut r)?,
                        read_i16_be(&mut r)?,
                    ];
                    steps.push(VecDeltaStepWire { delta, ticks });
                }
                ClientboundMultiplayer::MoveEntityPosStepped {
                    entity_id,
                    steps,
                    on_ground,
                }
            }
        }
        CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID => {
            let entity_id = r.varint()?;
            let props = r.varint()?;
            let on_ground = (props & 1) != 0;
            let step_count = (props as u32) >> 1;
            if step_count == 0 {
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
                    on_ground,
                }
            } else {
                let count = step_count as usize;
                if count > r.remaining().len() / 7 {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let mut steps = Vec::with_capacity(count);
                for _ in 0..count {
                    let ticks = r.varint()?;
                    let delta = [
                        read_i16_be(&mut r)?,
                        read_i16_be(&mut r)?,
                        read_i16_be(&mut r)?,
                    ];
                    steps.push(VecDeltaStepWire { delta, ticks });
                }
                let yaw = unpack_degrees(r.take(1, 1)?[0]);
                let pitch = unpack_degrees(r.take(1, 1)?[0]);
                ClientboundMultiplayer::MoveEntityPosRotStepped {
                    entity_id,
                    steps,
                    yaw,
                    pitch,
                    on_ground,
                }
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
                let stack = read_via_slice(&mut r, read_vanilla_optional_stack_from)?;
                slots.push(EquipmentEntry::from_vanilla(slot, stack.as_ref()));
                if (raw & 0x80) == 0 {
                    break;
                }
            }
            ClientboundMultiplayer::SetEquipment { entity_id, slots }
        }
        CLIENTBOUND_SET_TIME_ID => {
            let game_time = read_i64_be(&mut r)?;
            let count = nonneg(r.varint()?)?;
            if count > r.remaining().len() / 10 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut clock_updates = frame_list(count);
            for _ in 0..count {
                let clock_id = r.varint()?;
                if clock_id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                let total_ticks = read_varlong(&mut r)?;
                let partial_tick = read_f32_be(&mut r)?;
                let rate = read_f32_be(&mut r)?;
                clock_updates.push(WorldClockUpdate {
                    clock_id,
                    total_ticks,
                    partial_tick,
                    rate,
                });
            }
            if clock_updates.len() == 1 && clock_updates[0].clock_id == 0 {
                let only = clock_updates[0];
                ClientboundMultiplayer::SetTime {
                    game_time,
                    overworld_ticks: only.total_ticks,
                    partial_tick: only.partial_tick,
                    rate: only.rate,
                }
            } else {
                ClientboundMultiplayer::SetTimeClocks {
                    game_time,
                    clock_updates,
                }
            }
        }
        CLIENTBOUND_LIGHT_UPDATE_ID => {
            let chunk_x = r.varint()?;
            let chunk_z = r.varint()?;
            let remaining = r.remaining();
            let light = chunk_semantics::decode_light(
                remaining,
                light_geometry,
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
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut items = frame_list(len);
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
        CLIENTBOUND_BLOCK_DESTRUCTION_ID => {
            let breaker_id = r.varint()?;
            let p = packed_position::unpack(read_i64_be(&mut r)?);
            let progress = r.take(1, 1)?[0];
            ClientboundMultiplayer::BlockDestruction {
                breaker_id,
                pos: [p.x, p.y, p.z],
                progress,
            }
        }
        CLIENTBOUND_BLOCK_ENTITY_DATA_ID => {
            let p = packed_position::unpack(read_i64_be(&mut r)?);
            let block_entity_type = r.varint()?;
            if block_entity_type < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let limits = NbtLimits {
                maximum_bytes: 8192,
                maximum_depth: 16,
                maximum_tags: 512,
                maximum_collection_length: 256,
                maximum_string_bytes: 1024,
            };
            let rem = r.remaining();
            let parsed = parse_prefix(rem, RootMode::UnnamedNetwork, limits)?;
            if parsed.tag_id != 0x0a {
                return Err(MultiplayerPacketError::InvalidScalar);
            }
            let nbt = r.take(parsed.consumed, parsed.consumed)?.to_vec();
            ClientboundMultiplayer::BlockEntityData {
                pos: [p.x, p.y, p.z],
                block_entity_type,
                nbt,
            }
        }
        CLIENTBOUND_BLOCK_EVENT_ID => {
            let p = packed_position::unpack(read_i64_be(&mut r)?);
            let action_id = r.take(1, 1)?[0];
            let action_param = r.take(1, 1)?[0];
            let block_id = r.varint()?;
            if block_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::BlockEvent {
                pos: [p.x, p.y, p.z],
                action_id,
                action_param,
                block_id,
            }
        }
        CLIENTBOUND_BOSS_EVENT_ID => {
            let mut uuid = [0u8; 16];
            uuid.copy_from_slice(r.take(16, 16)?);
            let op_id = r.varint()?;
            let operation = match op_id {
                0 => {
                    let name = decode_nbt_component(&mut r)?;
                    let progress = read_f32_be(&mut r)?;
                    let color_raw = r.varint()?;
                    let overlay_raw = r.varint()?;
                    if !(0..=6).contains(&color_raw) {
                        return Err(MultiplayerPacketError::InvalidEnum(color_raw));
                    }
                    if !(0..=4).contains(&overlay_raw) {
                        return Err(MultiplayerPacketError::InvalidEnum(overlay_raw));
                    }
                    let flags = r.take(1, 1)?[0];
                    BossEventOperation::Add {
                        name,
                        progress,
                        color: color_raw as u8,
                        overlay: overlay_raw as u8,
                        darken_screen: (flags & 1) != 0,
                        play_music: (flags & 2) != 0,
                        create_world_fog: (flags & 4) != 0,
                    }
                }
                1 => BossEventOperation::Remove,
                2 => BossEventOperation::UpdateProgress(read_f32_be(&mut r)?),
                3 => BossEventOperation::UpdateName(decode_nbt_component(&mut r)?),
                4 => {
                    let color_raw = r.varint()?;
                    let overlay_raw = r.varint()?;
                    if !(0..=6).contains(&color_raw) {
                        return Err(MultiplayerPacketError::InvalidEnum(color_raw));
                    }
                    if !(0..=4).contains(&overlay_raw) {
                        return Err(MultiplayerPacketError::InvalidEnum(overlay_raw));
                    }
                    BossEventOperation::UpdateStyle {
                        color: color_raw as u8,
                        overlay: overlay_raw as u8,
                    }
                }
                5 => {
                    let flags = r.take(1, 1)?[0];
                    BossEventOperation::UpdateProperties {
                        darken_screen: (flags & 1) != 0,
                        play_music: (flags & 2) != 0,
                        create_world_fog: (flags & 4) != 0,
                    }
                }
                other => return Err(MultiplayerPacketError::InvalidEnum(other)),
            };
            ClientboundMultiplayer::BossEvent { uuid, operation }
        }
        CLIENTBOUND_ENTITY_EVENT_ID => ClientboundMultiplayer::EntityEvent {
            entity_id: read_i32_be(&mut r)?,
            event_id: r.take(1, 1)?[0] as i8,
        },
        CLIENTBOUND_EXPLODE_ID => {
            let center = [
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
            ];
            let radius = read_f32_be(&mut r)?;
            let block_count = read_i32_be(&mut r)?;
            let player_knockback = if read_bool(&mut r)? {
                Some([
                    read_f64_be(&mut r)?,
                    read_f64_be(&mut r)?,
                    read_f64_be(&mut r)?,
                ])
            } else {
                None
            };
            let explosion_particle = decode_particle_data(&mut r)?;
            let explosion_sound = decode_sound_holder(&mut r)?;
            let bp_len = nonneg(r.varint()?)?;
            if bp_len > r.remaining().len() / 10 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut block_particles = frame_list(bp_len);
            for _ in 0..bp_len {
                let particle = decode_particle_data(&mut r)?;
                let scaling = read_f32_be(&mut r)?;
                let speed = read_f32_be(&mut r)?;
                let weight = r.varint()?;
                if weight < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                block_particles.push(ExplosionParticleEntry {
                    particle,
                    scaling,
                    speed,
                    weight,
                });
            }
            let play_sound = read_bool(&mut r)?;
            ClientboundMultiplayer::Explode {
                center,
                radius,
                block_count,
                player_knockback,
                explosion_particle,
                explosion_sound,
                block_particles,
                play_sound,
            }
        }
        CLIENTBOUND_GAME_EVENT_ID => ClientboundMultiplayer::GameEvent {
            event_id: r.take(1, 1)?[0],
            param: read_f32_be(&mut r)?,
        },
        CLIENTBOUND_LEVEL_EVENT_ID => {
            let event_id = read_i32_be(&mut r)?;
            let p = packed_position::unpack(read_i64_be(&mut r)?);
            let data = read_i32_be(&mut r)?;
            let global_event = read_bool(&mut r)?;
            ClientboundMultiplayer::LevelEvent {
                event_id,
                pos: [p.x, p.y, p.z],
                data,
                global_event,
            }
        }
        CLIENTBOUND_LEVEL_PARTICLES_ID => {
            let particle = decode_particle_data(&mut r)?;
            let override_limiter = read_bool(&mut r)?;
            let always_show = read_bool(&mut r)?;
            let position = [
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
            ];
            let offset = [
                read_f32_be(&mut r)?,
                read_f32_be(&mut r)?,
                read_f32_be(&mut r)?,
            ];
            let max_speed = [
                read_f32_be(&mut r)?,
                read_f32_be(&mut r)?,
                read_f32_be(&mut r)?,
            ];
            let count = r.varint()?;
            if count < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let randomization = ParticleRandomization::from_i32(r.varint()?)?;
            ClientboundMultiplayer::LevelParticles {
                particle,
                override_limiter,
                always_show,
                position,
                offset,
                max_speed,
                count,
                randomization,
            }
        }
        CLIENTBOUND_MERCHANT_OFFERS_ID => {
            let container_id = r.varint()?;
            if container_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let offer_len = nonneg(r.varint()?)?;
            if offer_len > r.remaining().len() / 26 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut offers = frame_list(offer_len);
            for _ in 0..offer_len {
                let base_cost_a = decode_merchant_cost(&mut r)?;
                let result = read_via_slice(&mut r, read_vanilla_optional_stack_from)?
                    .ok_or(MultiplayerPacketError::InvalidScalar)?;
                let cost_b = if read_bool(&mut r)? {
                    Some(decode_merchant_cost(&mut r)?)
                } else {
                    None
                };
                let out_of_stock = read_bool(&mut r)?;
                let uses = read_i32_be(&mut r)?;
                let max_uses = read_i32_be(&mut r)?;
                let xp = read_i32_be(&mut r)?;
                let special_price_diff = read_i32_be(&mut r)?;
                let price_multiplier = read_f32_be(&mut r)?;
                let demand = read_i32_be(&mut r)?;
                offers.push(MerchantOfferWire {
                    base_cost_a,
                    result,
                    cost_b,
                    out_of_stock,
                    uses,
                    max_uses,
                    xp,
                    special_price_diff,
                    price_multiplier,
                    demand,
                });
            }
            let villager_level = r.varint()?;
            let villager_xp = r.varint()?;
            if villager_level < 0 || villager_xp < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let show_progress = read_bool(&mut r)?;
            let can_restock = read_bool(&mut r)?;
            ClientboundMultiplayer::MerchantOffers {
                container_id,
                offers,
                villager_level,
                villager_xp,
                show_progress,
                can_restock,
            }
        }
        CLIENTBOUND_MOVE_VEHICLE_ID => ClientboundMultiplayer::MoveVehicle {
            position: [
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
            ],
            y_rot: read_f32_be(&mut r)?,
            x_rot: read_f32_be(&mut r)?,
        },
        CLIENTBOUND_REMOVE_MOB_EFFECT_ID => {
            let entity_id = r.varint()?;
            let effect_id = r.varint()?;
            if effect_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::RemoveMobEffect {
                entity_id,
                effect_id,
            }
        }
        CLIENTBOUND_SECTION_BLOCKS_UPDATE_ID => {
            let section = unpack_section_pos(read_i64_be(&mut r)?);
            let count = nonneg(r.varint()?)?;
            if count > 4096 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut changes = Vec::with_capacity(count);
            for _ in 0..count {
                let packed = read_varlong(&mut r)? as u64;
                let local = (packed & 0x0fff) as u16;
                let block_state_id = i32::try_from(packed >> 12)
                    .map_err(|_| MultiplayerPacketError::InvalidScalar)?;
                changes.push(SectionBlockChange {
                    local_x: ((local >> 8) & 0x0f) as u8,
                    local_z: ((local >> 4) & 0x0f) as u8,
                    local_y: (local & 0x0f) as u8,
                    block_state_id,
                });
            }
            ClientboundMultiplayer::SectionBlocksUpdate { section, changes }
        }
        CLIENTBOUND_SET_DEFAULT_SPAWN_POSITION_ID => {
            let dimension_key = read_string(&mut r, 128, 128)?;
            validate_identifier(&dimension_key)?;
            let p = packed_position::unpack(read_i64_be(&mut r)?);
            let yaw = read_f32_be(&mut r)?;
            let pitch = read_f32_be(&mut r)?;
            ClientboundMultiplayer::SetDefaultSpawnPosition {
                dimension_key,
                pos: [p.x, p.y, p.z],
                yaw,
                pitch,
            }
        }
        CLIENTBOUND_SET_ENTITY_DATA_ID => {
            let entity_id = r.varint()?;
            let entries = decode_entity_data_entries(&mut r)?;
            ClientboundMultiplayer::SetEntityData { entity_id, entries }
        }
        CLIENTBOUND_SET_EXPERIENCE_ID => {
            let progress = read_f32_be(&mut r)?;
            let level = r.varint()?;
            let total_experience = r.varint()?;
            if level < 0 || total_experience < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::SetExperience {
                progress,
                level,
                total_experience,
            }
        }
        CLIENTBOUND_SET_PASSENGERS_ID => {
            let vehicle_id = r.varint()?;
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut passengers = frame_list(len);
            for _ in 0..len {
                passengers.push(r.varint()?);
            }
            ClientboundMultiplayer::SetPassengers {
                vehicle_id,
                passengers,
            }
        }
        CLIENTBOUND_SOUND_ID => {
            let sound = decode_sound_holder(&mut r)?;
            let source = SoundSource::from_i32(r.varint()?)?;
            let x_scaled_8 = read_i32_be(&mut r)?;
            let y_scaled_8 = read_i32_be(&mut r)?;
            let z_scaled_8 = read_i32_be(&mut r)?;
            let volume = read_f32_be(&mut r)?;
            let pitch = read_f32_be(&mut r)?;
            let seed = read_i64_be(&mut r)?;
            ClientboundMultiplayer::Sound {
                sound,
                source,
                x_scaled_8,
                y_scaled_8,
                z_scaled_8,
                volume,
                pitch,
                seed,
            }
        }
        CLIENTBOUND_TAKE_ITEM_ENTITY_ID => {
            let item_entity_id = r.varint()?;
            let collector_id = r.varint()?;
            let amount = r.varint()?;
            if amount < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::TakeItemEntity {
                item_entity_id,
                collector_id,
                amount,
            }
        }
        CLIENTBOUND_UPDATE_MOB_EFFECT_ID => {
            let entity_id = r.varint()?;
            let effect_id = r.varint()?;
            let amplifier = r.varint()?;
            if effect_id < 0 || amplifier < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let duration_ticks = r.varint()?;
            let flags = r.take(1, 1)?[0];
            ClientboundMultiplayer::UpdateMobEffect {
                entity_id,
                effect_id,
                amplifier,
                duration_ticks,
                flags,
            }
        }
        CLIENTBOUND_UPDATE_RECIPES_ID => {
            let set_len = nonneg(r.varint()?)?;
            if set_len > r.remaining().len() / 2 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut item_sets = frame_list(set_len);
            for _ in 0..set_len {
                let key = read_string(&mut r, 128, 128)?;
                validate_identifier(&key)?;
                let list_len = nonneg(r.varint()?)?;
                if list_len > r.remaining().len() {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let mut items = frame_list(list_len);
                for _ in 0..list_len {
                    let item_id = r.varint()?;
                    if item_id < 0 {
                        return Err(MultiplayerPacketError::NegativeValue);
                    }
                    items.push(item_id);
                }
                item_sets.push((key, items));
            }
            let stone_len = nonneg(r.varint()?)?;
            if stone_len > r.remaining().len() / 2 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut stonecutter_recipes = frame_list(stone_len);
            for _ in 0..stone_len {
                let input = decode_holder_set(&mut r)?;
                let display = decode_slot_display(&mut r, 0)?;
                stonecutter_recipes.push((input, display));
            }
            ClientboundMultiplayer::UpdateRecipes {
                item_sets,
                stonecutter_recipes,
            }
        }
        CLIENTBOUND_BUNDLE_ID => ClientboundMultiplayer::BundleDelimiter,
        CLIENTBOUND_AWARD_STATS_ID => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() / 3 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut stats = frame_list(len);
            for _ in 0..len {
                let stat_type = r.varint()?;
                let stat_value = r.varint()?;
                if stat_type < 0 || stat_value < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                let count = r.varint()?;
                stats.push((stat_type, stat_value, count));
            }
            ClientboundMultiplayer::AwardStats { stats }
        }
        CLIENTBOUND_BLOCK_CHANGED_ACK_ID => {
            let sequence = r.varint()?;
            if sequence < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::BlockChangedAck { sequence }
        }
        CLIENTBOUND_CHANGE_DIFFICULTY_ID => ClientboundMultiplayer::ChangeDifficulty {
            difficulty: DifficultyWire::from_i32(r.varint()?)?,
            locked: read_bool(&mut r)?,
        },
        CLIENTBOUND_CHUNK_BATCH_FINISHED_ID => {
            let batch_size = r.varint()?;
            if batch_size < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::ChunkBatchFinished { batch_size }
        }
        CLIENTBOUND_CHUNK_BATCH_START_ID => ClientboundMultiplayer::ChunkBatchStart,
        CLIENTBOUND_CHUNKS_BIOMES_ID => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() / 9 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut chunks = frame_list(len);
            for _ in 0..len {
                let (chunk_x, chunk_z) = unpack_chunk_pos(read_i64_be(&mut r)?);
                let buffer = decode_byte_array(&mut r, 2_097_152)?;
                chunks.push(ChunkBiomeDataWire {
                    chunk_x,
                    chunk_z,
                    buffer,
                });
            }
            ClientboundMultiplayer::ChunksBiomes { chunks }
        }
        CLIENTBOUND_CLEAR_TITLES_ID => ClientboundMultiplayer::ClearTitles {
            reset_times: read_bool(&mut r)?,
        },
        CLIENTBOUND_COMMAND_SUGGESTIONS_ID => {
            let id = r.varint()?;
            let start = r.varint()?;
            let length = r.varint()?;
            let count = nonneg(r.varint()?)?;
            if count > r.remaining().len() / 2 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut suggestions = frame_list(count);
            for _ in 0..count {
                let text = read_string(&mut r, 32_767, 32_767)?;
                let tooltip = if read_bool(&mut r)? {
                    Some(decode_nbt_component(&mut r)?)
                } else {
                    None
                };
                suggestions.push(CommandSuggestionEntryWire { text, tooltip });
            }
            ClientboundMultiplayer::CommandSuggestions {
                id,
                start,
                length,
                suggestions,
            }
        }
        CLIENTBOUND_COMMANDS_ID => {
            let count = nonneg(r.varint()?)?;
            if count > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut entries = frame_list(count);
            for _ in 0..count {
                entries.push(decode_command_node_entry(&mut r)?);
            }
            let root_index = r.varint()?;
            if root_index < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::Commands {
                entries,
                root_index,
            }
        }
        CLIENTBOUND_COOKIE_REQUEST_ID => ClientboundMultiplayer::CookieRequest {
            key: decode_identifier_field(&mut r)?,
        },
        CLIENTBOUND_COOLDOWN_ID => {
            let cooldown_group = decode_identifier_field(&mut r)?;
            let duration = r.varint()?;
            if duration < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::Cooldown {
                cooldown_group,
                duration,
            }
        }
        CLIENTBOUND_CUSTOM_CHAT_COMPLETIONS_ID => {
            let action = CustomChatCompletionAction::from_i32(r.varint()?)?;
            let count = nonneg(r.varint()?)?;
            if count > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut entries = frame_list(count);
            for _ in 0..count {
                entries.push(read_string(&mut r, 32_767, 32_767)?);
            }
            ClientboundMultiplayer::CustomChatCompletions { action, entries }
        }
        CLIENTBOUND_CUSTOM_PAYLOAD_ID => {
            let channel = decode_identifier_field(&mut r)?;
            let rem_len = r.remaining().len();
            if rem_len > 1_048_576 {
                return Err(MultiplayerPacketError::PayloadLimit);
            }
            let data = r.take(rem_len, rem_len)?.to_vec();
            ClientboundMultiplayer::CustomPayload { channel, data }
        }
        CLIENTBOUND_DEBUG_BLOCK_VALUE_ID => ClientboundMultiplayer::DebugBlockValue {
            pos: decode_packed_block_pos(&mut r)?,
            update: decode_debug_subscription_update(&mut r)?,
        },
        CLIENTBOUND_DEBUG_CHUNK_VALUE_ID => {
            let (chunk_x, chunk_z) = unpack_chunk_pos(read_i64_be(&mut r)?);
            let update = decode_debug_subscription_update(&mut r)?;
            ClientboundMultiplayer::DebugChunkValue {
                chunk_x,
                chunk_z,
                update,
            }
        }
        CLIENTBOUND_DEBUG_ENTITY_VALUE_ID => ClientboundMultiplayer::DebugEntityValue {
            entity_id: r.varint()?,
            update: decode_debug_subscription_update(&mut r)?,
        },
        CLIENTBOUND_DEBUG_EVENT_ID => ClientboundMultiplayer::DebugEvent {
            event: decode_debug_subscription_event(&mut r)?,
        },
        CLIENTBOUND_DEBUG_SAMPLE_ID => {
            let sample = decode_long_array(&mut r, MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES)?;
            let sample_type = r.varint()?;
            if sample_type != 0 {
                return Err(MultiplayerPacketError::InvalidEnum(sample_type));
            }
            ClientboundMultiplayer::DebugSample {
                sample,
                sample_type,
            }
        }
        CLIENTBOUND_DELETE_CHAT_ID => ClientboundMultiplayer::DeleteChat {
            signature: decode_msg_sig_packed(&mut r)?,
        },
        CLIENTBOUND_DISCONNECT_ID => ClientboundMultiplayer::Disconnect {
            reason: decode_nbt_component(&mut r)?,
        },
        CLIENTBOUND_DISGUISED_CHAT_ID => ClientboundMultiplayer::DisguisedChat {
            message: decode_nbt_component(&mut r)?,
            chat_type: decode_chat_type_bound(&mut r)?,
        },
        CLIENTBOUND_ADD_TRANSIENT_BLOCK_ID => {
            let pos = decode_packed_block_pos(&mut r)?;
            let block_state_id = r.varint()?;
            if block_state_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::AddTransientBlock {
                pos,
                block_state_id,
            }
        }
        CLIENTBOUND_FORGET_LEVEL_CHUNK_ID => {
            let (chunk_x, chunk_z) = unpack_chunk_pos(read_i64_be(&mut r)?);
            ClientboundMultiplayer::ForgetLevelChunk { chunk_x, chunk_z }
        }
        CLIENTBOUND_GAME_RULE_VALUES_ID => {
            let count = nonneg(r.varint()?)?;
            if count > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut values = frame_list(count);
            for _ in 0..count {
                let k = decode_identifier_field(&mut r)?;
                let v = read_string(&mut r, 32_767, 32_767)?;
                values.push((k, v));
            }
            ClientboundMultiplayer::GameRuleValues { values }
        }
        CLIENTBOUND_GAME_TEST_HIGHLIGHT_POS_ID => ClientboundMultiplayer::GameTestHighlightPos {
            absolute_pos: decode_packed_block_pos(&mut r)?,
            relative_pos: decode_packed_block_pos(&mut r)?,
        },
        CLIENTBOUND_MOUNT_SCREEN_OPEN_ID => {
            let container_id = r.varint()?;
            let inventory_columns = r.varint()?;
            if container_id < 0 || inventory_columns < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let entity_id = read_i32_be(&mut r)?;
            ClientboundMultiplayer::MountScreenOpen {
                container_id,
                inventory_columns,
                entity_id,
            }
        }
        CLIENTBOUND_INITIALIZE_BORDER_ID => ClientboundMultiplayer::InitializeBorder {
            center_x: read_f64_be(&mut r)?,
            center_z: read_f64_be(&mut r)?,
            old_size: read_f64_be(&mut r)?,
            new_size: read_f64_be(&mut r)?,
            lerp_time: read_varlong(&mut r)?,
            new_absolute_max_size: r.varint()?,
            warning_blocks: r.varint()?,
            warning_time: r.varint()?,
        },
        CLIENTBOUND_KEEP_ALIVE_ID => ClientboundMultiplayer::KeepAlive {
            id: read_i64_be(&mut r)?,
        },
        CLIENTBOUND_LEVEL_CHUNK_WITH_LIGHT_ID => {
            decode_level_chunk_with_light(&mut r, light_geometry)?
        }
        CLIENTBOUND_LOGIN_ID => decode_login_packet(&mut r)?,
        CLIENTBOUND_LOW_DISK_SPACE_WARNING_ID => ClientboundMultiplayer::LowDiskSpaceWarning,
        CLIENTBOUND_MAP_ITEM_DATA_ID => decode_map_item_data(&mut r)?,
        CLIENTBOUND_MOVE_MINECART_ALONG_TRACK_ID => {
            let entity_id = r.varint()?;
            let count = nonneg(r.varint()?)?;
            if count > r.remaining().len() / 54 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut lerp_steps = frame_list(count);
            for _ in 0..count {
                let position = decode_vec3_f64(&mut r)?;
                let movement = decode_vec3_f64(&mut r)?;
                let y_rot = unpack_degrees(r.take(1, 1)?[0]);
                let x_rot = unpack_degrees(r.take(1, 1)?[0]);
                let weight = read_f32_be(&mut r)?;
                lerp_steps.push(MinecartStepWire {
                    position,
                    movement,
                    y_rot,
                    x_rot,
                    weight,
                });
            }
            ClientboundMultiplayer::MoveMinecartAlongTrack {
                entity_id,
                lerp_steps,
            }
        }
        CLIENTBOUND_OPEN_BOOK_ID => ClientboundMultiplayer::OpenBook {
            hand: Hand::from_i32(r.varint()?)?,
        },
        CLIENTBOUND_OPEN_SIGN_EDITOR_ID => ClientboundMultiplayer::OpenSignEditor {
            pos: decode_packed_block_pos(&mut r)?,
            slot: SignTextSlotWire::from_i32(r.varint()?)?,
        },
        CLIENTBOUND_PING_ID => ClientboundMultiplayer::Ping {
            id: read_i32_be(&mut r)?,
        },
        CLIENTBOUND_PONG_RESPONSE_ID => ClientboundMultiplayer::PongResponse {
            time: read_i64_be(&mut r)?,
        },
        CLIENTBOUND_PLACE_GHOST_RECIPE_ID => {
            let container_id = r.varint()?;
            if container_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let recipe_display = decode_recipe_display(&mut r)?;
            ClientboundMultiplayer::PlaceGhostRecipe {
                container_id,
                recipe_display,
            }
        }
        CLIENTBOUND_PLAYER_ABILITIES_ID => {
            let bitfield = r.take(1, 1)?[0];
            ClientboundMultiplayer::PlayerAbilities {
                invulnerable: (bitfield & 1) != 0,
                flying: (bitfield & 2) != 0,
                can_fly: (bitfield & 4) != 0,
                instabuild: (bitfield & 8) != 0,
                flying_speed: read_f32_be(&mut r)?,
                walking_speed: read_f32_be(&mut r)?,
            }
        }
        CLIENTBOUND_PLAYER_CHAT_ID => {
            let global_index = r.varint()?;
            let mut sender = [0_u8; 16];
            sender.copy_from_slice(r.take(16, 16)?);
            let index = r.varint()?;
            if global_index < 0 || index < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let signature = if read_bool(&mut r)? {
                let mut sig = Box::new([0_u8; 256]);
                sig.copy_from_slice(r.take(256, 256)?);
                Some(sig)
            } else {
                None
            };
            let body = decode_signed_msg_body(&mut r)?;
            let unsigned_content = if read_bool(&mut r)? {
                Some(decode_nbt_component(&mut r)?)
            } else {
                None
            };
            let filter_mask = decode_filter_mask(&mut r)?;
            let chat_type = decode_chat_type_bound(&mut r)?;
            ClientboundMultiplayer::PlayerChat {
                global_index,
                sender,
                index,
                signature,
                body,
                unsigned_content,
                filter_mask,
                chat_type,
            }
        }
        CLIENTBOUND_PLAYER_COMBAT_END_ID => {
            let duration = r.varint()?;
            if duration < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::PlayerCombatEnd { duration }
        }
        CLIENTBOUND_PLAYER_COMBAT_ENTER_ID => ClientboundMultiplayer::PlayerCombatEnter,
        CLIENTBOUND_PLAYER_COMBAT_KILL_ID => ClientboundMultiplayer::PlayerCombatKill {
            player_id: r.varint()?,
            message: decode_nbt_component(&mut r)?,
        },
        CLIENTBOUND_PLAYER_LOOK_AT_ID => {
            let from_anchor = LookAnchor::from_i32(r.varint()?)?;
            let target = decode_vec3_f64(&mut r)?;
            let at_entity = if read_bool(&mut r)? {
                let entity_id = r.varint()?;
                let to_anchor = LookAnchor::from_i32(r.varint()?)?;
                Some((entity_id, to_anchor))
            } else {
                None
            };
            ClientboundMultiplayer::PlayerLookAt {
                from_anchor,
                target,
                at_entity,
            }
        }
        CLIENTBOUND_PLAYER_POSITION_ID => ClientboundMultiplayer::PlayerPosition {
            id: r.varint()?,
            change: decode_position_move_rotation(&mut r)?,
            relatives: read_u32_be(&mut r)?,
        },
        CLIENTBOUND_PLAYER_ROTATION_ID => ClientboundMultiplayer::PlayerRotation {
            y_rot: read_f32_be(&mut r)?,
            relative_y: read_bool(&mut r)?,
            x_rot: read_f32_be(&mut r)?,
            relative_x: read_bool(&mut r)?,
        },
        CLIENTBOUND_RECIPE_BOOK_ADD_ID => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut entries = frame_list(len);
            for _ in 0..len {
                entries.push(decode_recipe_book_add_entry(&mut r)?);
            }
            let replace = read_bool(&mut r)?;
            ClientboundMultiplayer::RecipeBookAdd { entries, replace }
        }
        CLIENTBOUND_RECIPE_BOOK_REMOVE_ID => ClientboundMultiplayer::RecipeBookRemove {
            recipes: decode_varint_array(&mut r, MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES, true)?,
        },
        CLIENTBOUND_RECIPE_BOOK_SETTINGS_ID => {
            let crafting = RecipeBookTypeSettingsWire {
                open: read_bool(&mut r)?,
                filtering: read_bool(&mut r)?,
            };
            let furnace = RecipeBookTypeSettingsWire {
                open: read_bool(&mut r)?,
                filtering: read_bool(&mut r)?,
            };
            let blast_furnace = RecipeBookTypeSettingsWire {
                open: read_bool(&mut r)?,
                filtering: read_bool(&mut r)?,
            };
            let smoker = RecipeBookTypeSettingsWire {
                open: read_bool(&mut r)?,
                filtering: read_bool(&mut r)?,
            };
            ClientboundMultiplayer::RecipeBookSettings(RecipeBookSettingsWire {
                crafting,
                furnace,
                blast_furnace,
                smoker,
            })
        }
        CLIENTBOUND_RESET_SCORE_ID => {
            let owner = read_string(&mut r, 32_767, 32_767)?;
            let objective_name = if read_bool(&mut r)? {
                Some(read_string(&mut r, 32_767, 32_767)?)
            } else {
                None
            };
            ClientboundMultiplayer::ResetScore {
                owner,
                objective_name,
            }
        }
        CLIENTBOUND_RESOURCE_PACK_POP_ID => {
            let id = if read_bool(&mut r)? {
                let mut uuid = [0_u8; 16];
                uuid.copy_from_slice(r.take(16, 16)?);
                Some(uuid)
            } else {
                None
            };
            ClientboundMultiplayer::ResourcePackPop { id }
        }
        CLIENTBOUND_RESOURCE_PACK_PUSH_ID => {
            let mut id = [0_u8; 16];
            id.copy_from_slice(r.take(16, 16)?);
            let url = read_string(&mut r, 32_767, 32_767)?;
            let hash = read_string(&mut r, 40 * 3, 40)?;
            let required = read_bool(&mut r)?;
            let prompt = if read_bool(&mut r)? {
                Some(decode_nbt_component(&mut r)?)
            } else {
                None
            };
            ClientboundMultiplayer::ResourcePackPush {
                id,
                url,
                hash,
                required,
                prompt,
            }
        }
        CLIENTBOUND_POST_EFFECTS_ID => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut post_effects = frame_list(len);
            for _ in 0..len {
                post_effects.push(decode_identifier_field(&mut r)?);
            }
            ClientboundMultiplayer::PostEffects { post_effects }
        }
        CLIENTBOUND_SELECT_ADVANCEMENTS_TAB_ID => ClientboundMultiplayer::SelectAdvancementsTab {
            tab: if read_bool(&mut r)? {
                Some(decode_identifier_field(&mut r)?)
            } else {
                None
            },
        },
        CLIENTBOUND_SERVER_DATA_ID => ClientboundMultiplayer::ServerData {
            motd: decode_nbt_component(&mut r)?,
            icon_bytes: if read_bool(&mut r)? {
                Some(decode_byte_array(&mut r, 65_536)?)
            } else {
                None
            },
        },
        CLIENTBOUND_SET_ACTION_BAR_TEXT_ID => ClientboundMultiplayer::SetActionBarText {
            text: decode_nbt_component(&mut r)?,
        },
        CLIENTBOUND_SET_BORDER_CENTER_ID => ClientboundMultiplayer::SetBorderCenter {
            new_center_x: read_f64_be(&mut r)?,
            new_center_z: read_f64_be(&mut r)?,
        },
        CLIENTBOUND_SET_BORDER_LERP_SIZE_ID => ClientboundMultiplayer::SetBorderLerpSize {
            old_size: read_f64_be(&mut r)?,
            new_size: read_f64_be(&mut r)?,
            lerp_time: read_varlong(&mut r)?,
        },
        CLIENTBOUND_SET_BORDER_SIZE_ID => ClientboundMultiplayer::SetBorderSize {
            size: read_f64_be(&mut r)?,
        },
        CLIENTBOUND_SET_BORDER_WARNING_DELAY_ID => ClientboundMultiplayer::SetBorderWarningDelay {
            warning_delay: r.varint()?,
        },
        CLIENTBOUND_SET_BORDER_WARNING_DISTANCE_ID => {
            ClientboundMultiplayer::SetBorderWarningDistance {
                warning_blocks: r.varint()?,
            }
        }
        CLIENTBOUND_SET_CAMERA_ID => ClientboundMultiplayer::SetCamera {
            camera_id: r.varint()?,
        },
        CLIENTBOUND_SET_CHUNK_CACHE_CENTER_ID => ClientboundMultiplayer::SetChunkCacheCenter {
            x: r.varint()?,
            z: r.varint()?,
        },
        CLIENTBOUND_SET_CHUNK_CACHE_RADIUS_ID => {
            let radius = r.varint()?;
            if radius < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::SetChunkCacheRadius { radius }
        }
        CLIENTBOUND_SET_CURSOR_ITEM_ID => ClientboundMultiplayer::SetCursorItem {
            contents: decode_optional_slot_stack(&mut r)?,
        },
        CLIENTBOUND_SET_DISPLAY_OBJECTIVE_ID => {
            let slot = r.varint()?;
            if !(0..=18).contains(&slot) {
                return Err(MultiplayerPacketError::InvalidEnum(slot));
            }
            let objective_name = read_string(&mut r, 32_767, 32_767)?;
            ClientboundMultiplayer::SetDisplayObjective {
                slot,
                objective_name,
            }
        }
        CLIENTBOUND_SET_ENTITY_LINK_ID => ClientboundMultiplayer::SetEntityLink {
            source_id: read_i32_be(&mut r)?,
            dest_id: read_i32_be(&mut r)?,
        },
        CLIENTBOUND_SET_HELD_SLOT_ID => {
            let slot = r.varint()?;
            if slot < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::SetHeldSlot { slot }
        }
        CLIENTBOUND_SET_OBJECTIVE_ID => {
            let objective_name = read_string(&mut r, 32_767, 32_767)?;
            let method = r.take(1, 1)?[0];
            let operation = match method {
                0 | 2 => {
                    let display_name = decode_nbt_component(&mut r)?;
                    let render_type = ObjectiveRenderTypeWire::from_i32(r.varint()?)?;
                    let number_format = if read_bool(&mut r)? {
                        Some(decode_number_format(&mut r)?)
                    } else {
                        None
                    };
                    if method == 0 {
                        ObjectiveOperationWire::Add {
                            display_name,
                            render_type,
                            number_format,
                        }
                    } else {
                        ObjectiveOperationWire::Change {
                            display_name,
                            render_type,
                            number_format,
                        }
                    }
                }
                1 => ObjectiveOperationWire::Remove,
                other => return Err(MultiplayerPacketError::InvalidEnum(i32::from(other))),
            };
            ClientboundMultiplayer::SetObjective {
                objective_name,
                operation,
            }
        }
        CLIENTBOUND_SET_PLAYER_INVENTORY_ID => {
            let slot = r.varint()?;
            if slot < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let contents = decode_optional_slot_stack(&mut r)?;
            ClientboundMultiplayer::SetPlayerInventory { slot, contents }
        }
        CLIENTBOUND_SET_PLAYER_TEAM_ID => decode_set_player_team(&mut r)?,
        CLIENTBOUND_SET_SCORE_ID => {
            let owner = read_string(&mut r, 32_767, 32_767)?;
            let objective_name = read_string(&mut r, 32_767, 32_767)?;
            let score = r.varint()?;
            let display = if read_bool(&mut r)? {
                Some(decode_nbt_component(&mut r)?)
            } else {
                None
            };
            let number_format = if read_bool(&mut r)? {
                Some(decode_number_format(&mut r)?)
            } else {
                None
            };
            ClientboundMultiplayer::SetScore {
                owner,
                objective_name,
                score,
                display,
                number_format,
            }
        }
        CLIENTBOUND_SET_SIMULATION_DISTANCE_ID => {
            let simulation_distance = r.varint()?;
            if simulation_distance < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::SetSimulationDistance {
                simulation_distance,
            }
        }
        CLIENTBOUND_SET_SUBTITLE_TEXT_ID => ClientboundMultiplayer::SetSubtitleText {
            text: decode_nbt_component(&mut r)?,
        },
        CLIENTBOUND_SET_TITLE_TEXT_ID => ClientboundMultiplayer::SetTitleText {
            text: decode_nbt_component(&mut r)?,
        },
        CLIENTBOUND_SET_TITLES_ANIMATION_ID => ClientboundMultiplayer::SetTitlesAnimation {
            fade_in: read_i32_be(&mut r)?,
            stay: read_i32_be(&mut r)?,
            fade_out: read_i32_be(&mut r)?,
        },
        CLIENTBOUND_SOUND_ENTITY_ID => ClientboundMultiplayer::SoundEntity {
            sound: decode_sound_holder(&mut r)?,
            source: SoundSource::from_i32(r.varint()?)?,
            entity_id: r.varint()?,
            volume: read_f32_be(&mut r)?,
            pitch: read_f32_be(&mut r)?,
            seed: read_i64_be(&mut r)?,
        },
        CLIENTBOUND_START_CONFIGURATION_ID => ClientboundMultiplayer::StartConfiguration,
        CLIENTBOUND_STOP_SOUND_ID => {
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            let source = if (flags & 1) != 0 {
                Some(SoundSource::from_i32(r.varint()?)?)
            } else {
                None
            };
            let name = if (flags & 2) != 0 {
                Some(decode_identifier_field(&mut r)?)
            } else {
                None
            };
            ClientboundMultiplayer::StopSound { source, name }
        }
        CLIENTBOUND_STORE_COOKIE_ID => ClientboundMultiplayer::StoreCookie {
            key: decode_identifier_field(&mut r)?,
            payload: decode_byte_array(&mut r, 5120)?,
        },
        CLIENTBOUND_TAB_LIST_ID => ClientboundMultiplayer::TabList {
            header: decode_nbt_component(&mut r)?,
            footer: decode_nbt_component(&mut r)?,
        },
        CLIENTBOUND_TAG_QUERY_ID => ClientboundMultiplayer::TagQuery {
            transaction_id: r.varint()?,
            tag: decode_optional_unnamed_nbt_bytes(&mut r, true, 65_536)?,
        },
        CLIENTBOUND_TELEPORT_ENTITY_ID => ClientboundMultiplayer::TeleportEntity {
            entity_id: r.varint()?,
            change: decode_position_move_rotation(&mut r)?,
            relatives: read_u32_be(&mut r)?,
            on_ground: read_bool(&mut r)?,
        },
        CLIENTBOUND_TEST_INSTANCE_BLOCK_STATUS_ID => {
            ClientboundMultiplayer::TestInstanceBlockStatus {
                status: decode_nbt_component(&mut r)?,
                size: if read_bool(&mut r)? {
                    Some(decode_vec3i_varint(&mut r)?)
                } else {
                    None
                },
            }
        }
        CLIENTBOUND_TICKING_STATE_ID => ClientboundMultiplayer::TickingState {
            tick_rate: read_f32_be(&mut r)?,
            is_frozen: read_bool(&mut r)?,
        },
        CLIENTBOUND_TICKING_STEP_ID => {
            let tick_steps = r.varint()?;
            if tick_steps < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ClientboundMultiplayer::TickingStep { tick_steps }
        }
        CLIENTBOUND_TRANSFER_ID => ClientboundMultiplayer::Transfer {
            host: read_string(&mut r, 32_767, 32_767)?,
            port: r.varint()?,
        },
        CLIENTBOUND_UPDATE_ADVANCEMENTS_ID => {
            let should_reset = read_bool(&mut r)?;
            let added_len = nonneg(r.varint()?)?;
            if added_len > r.remaining().len() / 12 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut added = frame_list(added_len);
            for _ in 0..added_len {
                added.push(decode_advancement_wire(&mut r)?);
            }
            let rem_len = nonneg(r.varint()?)?;
            if rem_len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut removed = frame_list(rem_len);
            for _ in 0..rem_len {
                removed.push(decode_identifier_field(&mut r)?);
            }
            let prog_len = nonneg(r.varint()?)?;
            if prog_len > r.remaining().len() / 2 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut progress = frame_list(prog_len);
            for _ in 0..prog_len {
                let adv_id = decode_identifier_field(&mut r)?;
                let crit_len = nonneg(r.varint()?)?;
                if crit_len > r.remaining().len() / 2 {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let mut criteria = frame_list(crit_len);
                for _ in 0..crit_len {
                    let crit_id = read_string(&mut r, 32_767, 32_767)?;
                    let obtained = if read_bool(&mut r)? {
                        Some(read_i64_be(&mut r)?)
                    } else {
                        None
                    };
                    criteria.push((crit_id, obtained));
                }
                progress.push((adv_id, criteria));
            }
            let show_advancements = read_bool(&mut r)?;
            ClientboundMultiplayer::UpdateAdvancements {
                should_reset,
                added,
                removed,
                progress,
                show_advancements,
            }
        }
        CLIENTBOUND_UPDATE_ATTRIBUTES_ID => {
            let entity_id = r.varint()?;
            let attr_len = nonneg(r.varint()?)?;
            if attr_len > 128 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut attributes = Vec::with_capacity(attr_len);
            for _ in 0..attr_len {
                let attribute_id = r.varint()?;
                if attribute_id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                let base = read_f64_be(&mut r)?;
                let mod_len = nonneg(r.varint()?)?;
                if mod_len > r.remaining().len() / 10 {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let mut modifiers = frame_list(mod_len);
                for _ in 0..mod_len {
                    let id = decode_identifier_field(&mut r)?;
                    let amount = read_f64_be(&mut r)?;
                    let operation = u8::try_from(r.varint()?)
                        .ok()
                        .filter(|&v| v <= 2)
                        .ok_or(MultiplayerPacketError::InvalidEnum(-1))?;
                    modifiers.push(AttributeModifierWire {
                        id,
                        amount,
                        operation,
                    });
                }
                attributes.push(AttributeSnapshotWire {
                    attribute_id,
                    base,
                    modifiers,
                });
            }
            ClientboundMultiplayer::UpdateAttributes {
                entity_id,
                attributes,
            }
        }
        CLIENTBOUND_UPDATE_TAGS_ID => {
            let reg_len = nonneg(r.varint()?)?;
            if reg_len > r.remaining().len() / 2 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut registries = frame_list(reg_len);
            for _ in 0..reg_len {
                let reg_id = decode_identifier_field(&mut r)?;
                let tag_len = nonneg(r.varint()?)?;
                if tag_len > r.remaining().len() / 2 {
                    return Err(MultiplayerPacketError::CollectionLimit);
                }
                let mut tags = frame_list(tag_len);
                for _ in 0..tag_len {
                    let tag_id = decode_identifier_field(&mut r)?;
                    let ids = decode_varint_array(&mut r, MAXIMUM_LARGE_PLAY_PAYLOAD_BYTES, true)?;
                    tags.push((tag_id, ids));
                }
                registries.push((reg_id, tags));
            }
            ClientboundMultiplayer::UpdateTags { registries }
        }
        CLIENTBOUND_PROJECTILE_POWER_ID => ClientboundMultiplayer::ProjectilePower {
            entity_id: r.varint()?,
            acceleration_power: read_f64_be(&mut r)?,
        },
        CLIENTBOUND_CUSTOM_REPORT_DETAILS_ID => {
            let len = nonneg(r.varint()?)?;
            if len > 32 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut details = Vec::with_capacity(len);
            for _ in 0..len {
                let k = read_string(&mut r, 128 * 3, 128)?;
                let v = read_string(&mut r, 4096 * 3, 4096)?;
                details.push((k, v));
            }
            ClientboundMultiplayer::CustomReportDetails { details }
        }
        CLIENTBOUND_SERVER_LINKS_ID => {
            let len = nonneg(r.varint()?)?;
            if len > r.remaining().len() {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut links = frame_list(len);
            for _ in 0..len {
                let kind = if read_bool(&mut r)? {
                    let id = r.varint()?;
                    if !(0..=9).contains(&id) {
                        return Err(MultiplayerPacketError::InvalidEnum(id));
                    }
                    ServerLinkKindWire::BuiltIn(id)
                } else {
                    ServerLinkKindWire::Custom(decode_nbt_component(&mut r)?)
                };
                let link = read_string(&mut r, 32_767, 32_767)?;
                links.push(ServerLinkEntryWire { kind, link });
            }
            ClientboundMultiplayer::ServerLinks { links }
        }
        CLIENTBOUND_WAYPOINT_ID => ClientboundMultiplayer::Waypoint {
            operation: TrackedWaypointOperationWire::from_i32(r.varint()?)?,
            waypoint: decode_tracked_waypoint(&mut r)?,
        },
        CLIENTBOUND_CLEAR_DIALOG_ID => ClientboundMultiplayer::ClearDialog,
        CLIENTBOUND_SHOW_DIALOG_ID => {
            let raw = r.varint()?;
            if raw < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let dialog = if raw == 0 {
                DialogHolderWire::DirectNbt(decode_unnamed_nbt_bytes(&mut r, true, 65_536)?)
            } else {
                DialogHolderWire::Reference(raw - 1)
            };
            ClientboundMultiplayer::ShowDialog { dialog }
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
        ServerboundMultiplayer::ContainerButtonClick {
            container_id,
            button_id,
        } => {
            if *container_id < 0 || *button_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *container_id);
            push_varint(&mut out, *button_id);
        }
        ServerboundMultiplayer::MoveVehicle {
            position,
            y_rot,
            x_rot,
            on_ground,
        } => {
            check_f64_arr(position)?;
            check_f32_arr(&[*y_rot, *x_rot])?;
            for c in position {
                out.extend_from_slice(&c.to_be_bytes());
            }
            out.extend_from_slice(&y_rot.to_be_bytes());
            out.extend_from_slice(&x_rot.to_be_bytes());
            out.push(u8::from(*on_ground));
        }
        ServerboundMultiplayer::PaddleBoat { left, right } => {
            out.push(u8::from(*left));
            out.push(u8::from(*right));
        }
        ServerboundMultiplayer::PlaceRecipe {
            container_id,
            recipe_display_id,
            use_max_items,
        } => {
            if *container_id < 0 || *recipe_display_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *container_id);
            push_varint(&mut out, *recipe_display_id);
            out.push(u8::from(*use_max_items));
        }
        ServerboundMultiplayer::PlayerCommand {
            entity_id,
            action,
            data,
        } => {
            push_varint(&mut out, *entity_id);
            push_varint(&mut out, *action as i32);
            push_varint(&mut out, *data);
        }
        ServerboundMultiplayer::PlayerInput(flags) => {
            let mask = u8::from(flags.forward)
                | (u8::from(flags.backward) << 1)
                | (u8::from(flags.left) << 2)
                | (u8::from(flags.right) << 3)
                | (u8::from(flags.jump) << 4)
                | (u8::from(flags.shift) << 5)
                | (u8::from(flags.sprint) << 6);
            out.push(mask);
        }
        ServerboundMultiplayer::RenameItem { name } => {
            push_string(&mut out, name, MAXIMUM_COMMAND_BYTES)?;
        }
        ServerboundMultiplayer::SelectTrade { slot } => {
            if *slot < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *slot);
        }
        ServerboundMultiplayer::SetCarriedItem { slot } => {
            out.extend_from_slice(&slot.to_be_bytes());
        }
        ServerboundMultiplayer::UseItemOn {
            hand,
            hit,
            sequence,
        } => {
            if *sequence < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            check_f32_arr(&hit.location)?;
            push_varint(&mut out, *hand as i32);
            let packed =
                packed_position::pack(hit.block_pos[0], hit.block_pos[1], hit.block_pos[2])?;
            out.extend_from_slice(&packed.to_be_bytes());
            push_varint(&mut out, hit.direction as i32);
            for coord in hit.location {
                out.extend_from_slice(&coord.to_be_bytes());
            }
            out.push(u8::from(hit.inside));
            out.push(u8::from(hit.world_border));
            push_varint(&mut out, *sequence);
        }
        ServerboundMultiplayer::AcceptTeleportation {
            id,
            x,
            y,
            z,
            y_rot,
            x_rot,
        } => {
            check_f64_arr(&[*x, *y, *z])?;
            check_f32_arr(&[*y_rot, *x_rot])?;
            push_varint(&mut out, *id);
            out.extend_from_slice(&x.to_be_bytes());
            out.extend_from_slice(&y.to_be_bytes());
            out.extend_from_slice(&z.to_be_bytes());
            out.extend_from_slice(&y_rot.to_be_bytes());
            out.extend_from_slice(&x_rot.to_be_bytes());
        }
        ServerboundMultiplayer::BlockEntityTagQuery {
            transaction_id,
            pos,
        } => {
            push_varint(&mut out, *transaction_id);
            encode_packed_block_pos(&mut out, *pos)?;
        }
        ServerboundMultiplayer::BundleItemSelected {
            slot_id,
            selected_item_index,
        } => {
            push_varint(&mut out, *slot_id);
            push_varint(&mut out, *selected_item_index);
        }
        ServerboundMultiplayer::ChangeDifficulty { difficulty } => {
            push_varint(&mut out, *difficulty as i32);
        }
        ServerboundMultiplayer::ChangeGameMode { mode } => {
            push_varint(&mut out, *mode as i32);
        }
        ServerboundMultiplayer::ChatAck { offset } => {
            if *offset < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *offset);
        }
        ServerboundMultiplayer::ChatCommandSigned {
            command,
            timestamp_ms,
            salt,
            argument_signatures,
            last_seen_offset,
            last_seen_acknowledged,
            last_seen_checksum,
        } => {
            if argument_signatures.len() > 8 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_string(&mut out, command, 32_767)?;
            out.extend_from_slice(&timestamp_ms.to_be_bytes());
            out.extend_from_slice(&salt.to_be_bytes());
            push_varint(&mut out, argument_signatures.len() as i32);
            for (name, sig) in argument_signatures {
                push_string(&mut out, name, 16)?;
                out.extend_from_slice(sig.as_slice());
            }
            push_varint(&mut out, *last_seen_offset);
            out.extend_from_slice(last_seen_acknowledged);
            out.push(*last_seen_checksum);
        }
        ServerboundMultiplayer::ChatSessionUpdate {
            session_id,
            expires_at_ms,
            public_key,
            key_signature,
        } => {
            out.extend_from_slice(session_id);
            out.extend_from_slice(&expires_at_ms.to_be_bytes());
            encode_byte_array(&mut out, public_key, 512)?;
            encode_byte_array(&mut out, key_signature, 4096)?;
        }
        ServerboundMultiplayer::ChunkBatchReceived {
            desired_chunks_per_tick,
        } => {
            check_f32_arr(&[*desired_chunks_per_tick])?;
            out.extend_from_slice(&desired_chunks_per_tick.to_be_bytes());
        }
        ServerboundMultiplayer::ClientTickEnd
        | ServerboundMultiplayer::ConfigurationAcknowledged
        | ServerboundMultiplayer::PlayerLoaded => {}
        ServerboundMultiplayer::ClientInformation {
            language,
            view_distance,
            chat_visibility,
            chat_colors,
            model_customisation,
            main_hand,
            text_filtering,
            allows_listing,
            particle_status,
        } => {
            push_string(&mut out, language, 16)?;
            out.push(*view_distance as u8);
            push_varint(&mut out, *chat_visibility as i32);
            out.push(u8::from(*chat_colors));
            out.push(*model_customisation);
            push_varint(&mut out, *main_hand as i32);
            out.push(u8::from(*text_filtering));
            out.push(u8::from(*allows_listing));
            push_varint(&mut out, *particle_status as i32);
        }
        ServerboundMultiplayer::CommandSuggestion { id, command } => {
            push_varint(&mut out, *id);
            push_string(&mut out, command, 32_500)?;
        }
        ServerboundMultiplayer::ContainerSlotStateChanged {
            slot_id,
            container_id,
            new_state,
        } => {
            push_varint(&mut out, *slot_id);
            push_varint(&mut out, *container_id);
            out.push(u8::from(*new_state));
        }
        ServerboundMultiplayer::CookieResponse { key, payload } => {
            encode_identifier_field(&mut out, key)?;
            out.push(u8::from(payload.is_some()));
            if let Some(bytes) = payload {
                encode_byte_array(&mut out, bytes, 5120)?;
            }
        }
        ServerboundMultiplayer::CustomPayload { channel, data } => {
            if data.len() > 32_767 {
                return Err(MultiplayerPacketError::PayloadLimit);
            }
            encode_identifier_field(&mut out, channel)?;
            out.extend_from_slice(data);
        }
        ServerboundMultiplayer::DebugSubscriptionRequest { subscription_ids } => {
            encode_varint_array(&mut out, subscription_ids, 32, true)?;
        }
        ServerboundMultiplayer::EditBook { slot, pages, title } => {
            if *slot < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            if pages.len() > 100 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, *slot);
            push_varint(&mut out, pages.len() as i32);
            for page in pages {
                push_string(&mut out, page, 1024)?;
            }
            out.push(u8::from(title.is_some()));
            if let Some(t) = title {
                push_string(&mut out, t, 32)?;
            }
        }
        ServerboundMultiplayer::EntityTagQuery {
            transaction_id,
            entity_id,
        } => {
            push_varint(&mut out, *transaction_id);
            push_varint(&mut out, *entity_id);
        }
        ServerboundMultiplayer::JigsawGenerate {
            pos,
            levels,
            keep_jigsaws,
        } => {
            encode_packed_block_pos(&mut out, *pos)?;
            push_varint(&mut out, *levels);
            out.push(u8::from(*keep_jigsaws));
        }
        ServerboundMultiplayer::KeepAlive { id } => {
            out.extend_from_slice(&id.to_be_bytes());
        }
        ServerboundMultiplayer::LockDifficulty { locked } => {
            out.push(u8::from(*locked));
        }
        ServerboundMultiplayer::MovePlayerPos {
            x,
            y,
            z,
            on_ground,
            horizontal_collision,
        } => {
            check_f64_arr(&[*x, *y, *z])?;
            out.extend_from_slice(&x.to_be_bytes());
            out.extend_from_slice(&y.to_be_bytes());
            out.extend_from_slice(&z.to_be_bytes());
            out.push(u8::from(*on_ground) | (u8::from(*horizontal_collision) << 1));
        }
        ServerboundMultiplayer::MovePlayerPosRot {
            x,
            y,
            z,
            y_rot,
            x_rot,
            on_ground,
            horizontal_collision,
        } => {
            check_f64_arr(&[*x, *y, *z])?;
            check_f32_arr(&[*y_rot, *x_rot])?;
            out.extend_from_slice(&x.to_be_bytes());
            out.extend_from_slice(&y.to_be_bytes());
            out.extend_from_slice(&z.to_be_bytes());
            out.extend_from_slice(&y_rot.to_be_bytes());
            out.extend_from_slice(&x_rot.to_be_bytes());
            out.push(u8::from(*on_ground) | (u8::from(*horizontal_collision) << 1));
        }
        ServerboundMultiplayer::MovePlayerRot {
            y_rot,
            x_rot,
            on_ground,
            horizontal_collision,
        } => {
            check_f32_arr(&[*y_rot, *x_rot])?;
            out.extend_from_slice(&y_rot.to_be_bytes());
            out.extend_from_slice(&x_rot.to_be_bytes());
            out.push(u8::from(*on_ground) | (u8::from(*horizontal_collision) << 1));
        }
        ServerboundMultiplayer::MovePlayerStatusOnly {
            on_ground,
            horizontal_collision,
        } => {
            out.push(u8::from(*on_ground) | (u8::from(*horizontal_collision) << 1));
        }
        ServerboundMultiplayer::PickItemFromBlock { pos, include_data } => {
            encode_packed_block_pos(&mut out, *pos)?;
            out.push(u8::from(*include_data));
        }
        ServerboundMultiplayer::PickItemFromEntity {
            entity_id,
            include_data,
        } => {
            push_varint(&mut out, *entity_id);
            out.push(u8::from(*include_data));
        }
        ServerboundMultiplayer::PingRequest { time } => {
            out.extend_from_slice(&time.to_be_bytes());
        }
        ServerboundMultiplayer::PlayerAbilities { flying } => {
            out.push(if *flying { 2 } else { 0 });
        }
        ServerboundMultiplayer::PlayerAction {
            action,
            pos,
            direction,
            sequence,
        } => {
            if !(0..=8).contains(action) {
                return Err(MultiplayerPacketError::InvalidEnum(*action));
            }
            if *sequence < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *action);
            encode_packed_block_pos(&mut out, *pos)?;
            out.push(*direction as u8);
            push_varint(&mut out, *sequence);
        }
        ServerboundMultiplayer::Pong { id } => {
            out.extend_from_slice(&id.to_be_bytes());
        }
        ServerboundMultiplayer::RecipeBookChangeSettings {
            book_type,
            open,
            filtering,
        } => {
            push_varint(&mut out, *book_type as i32);
            out.push(u8::from(*open));
            out.push(u8::from(*filtering));
        }
        ServerboundMultiplayer::RecipeBookSeenRecipe { recipe_id } => {
            if *recipe_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            push_varint(&mut out, *recipe_id);
        }
        ServerboundMultiplayer::ResourcePack { id, action } => {
            out.extend_from_slice(id);
            push_varint(&mut out, *action as i32);
        }
        ServerboundMultiplayer::SeenAdvancements { tab } => match tab {
            Some(id) => {
                push_varint(&mut out, 0);
                encode_identifier_field(&mut out, id)?;
            }
            None => push_varint(&mut out, 1),
        },
        ServerboundMultiplayer::SetBeacon {
            primary_effect_id,
            secondary_effect_id,
        } => {
            for eff in [*primary_effect_id, *secondary_effect_id] {
                out.push(u8::from(eff.is_some()));
                if let Some(id) = eff {
                    if id < 0 {
                        return Err(MultiplayerPacketError::NegativeValue);
                    }
                    push_varint(&mut out, id);
                }
            }
        }
        ServerboundMultiplayer::SetCommandBlock {
            pos,
            command,
            mode,
            track_output,
            conditional,
            automatic,
        } => {
            encode_packed_block_pos(&mut out, *pos)?;
            push_string(&mut out, command, 32_767)?;
            push_varint(&mut out, *mode as i32);
            let flags = u8::from(*track_output)
                | (u8::from(*conditional) << 1)
                | (u8::from(*automatic) << 2);
            out.push(flags);
        }
        ServerboundMultiplayer::SetCommandMinecart {
            entity_id,
            command,
            track_output,
        } => {
            push_varint(&mut out, *entity_id);
            push_string(&mut out, command, 32_767)?;
            out.push(u8::from(*track_output));
        }
        ServerboundMultiplayer::SetCreativeModeSlot { slot, item } => {
            out.extend_from_slice(&slot.to_be_bytes());
            encode_untrusted_slot_stack(&mut out, item.as_ref())?;
        }
        ServerboundMultiplayer::SetGameRule { entries } => {
            if entries.len() > MAXIMUM_ENTRIES * 4 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            push_varint(&mut out, entries.len() as i32);
            for (k, v) in entries {
                encode_identifier_field(&mut out, k)?;
                push_string(&mut out, v, 32_767)?;
            }
        }
        ServerboundMultiplayer::SetJigsawBlock {
            pos,
            name,
            target,
            pool,
            final_state,
            joint,
            selection_priority,
            placement_priority,
        } => {
            encode_packed_block_pos(&mut out, *pos)?;
            encode_identifier_field(&mut out, name)?;
            encode_identifier_field(&mut out, target)?;
            encode_identifier_field(&mut out, pool)?;
            push_string(&mut out, final_state, 32_767)?;
            push_string(&mut out, joint.as_str(), 32)?;
            push_varint(&mut out, *selection_priority);
            push_varint(&mut out, *placement_priority);
        }
        ServerboundMultiplayer::SetStructureBlock {
            pos,
            update_type,
            mode,
            name,
            offset,
            size,
            mirror,
            rotation,
            data,
            integrity,
            seed,
            ignore_entities,
            show_air,
            show_bounding_box,
            strict,
        } => {
            if offset.iter().any(|&v| !(-48..=48).contains(&v)) || size.iter().any(|&v| v > 48) {
                return Err(MultiplayerPacketError::InvalidScalar);
            }
            check_f32_arr(&[*integrity])?;
            encode_packed_block_pos(&mut out, *pos)?;
            push_varint(&mut out, *update_type as i32);
            push_varint(&mut out, *mode as i32);
            push_string(&mut out, name, 32_767)?;
            for v in offset {
                out.push(*v as u8);
            }
            out.extend_from_slice(size);
            push_varint(&mut out, *mirror as i32);
            push_varint(&mut out, *rotation as i32);
            push_string(&mut out, data, 128)?;
            out.extend_from_slice(&integrity.clamp(0.0, 1.0).to_be_bytes());
            push_varlong(&mut out, *seed);
            let flags = u8::from(*ignore_entities)
                | (u8::from(*show_air) << 1)
                | (u8::from(*show_bounding_box) << 2)
                | (u8::from(*strict) << 3);
            out.push(flags);
        }
        ServerboundMultiplayer::SetTestBlock { pos, mode, message } => {
            encode_packed_block_pos(&mut out, *pos)?;
            push_varint(&mut out, *mode as i32);
            push_string(&mut out, message, 32_767)?;
        }
        ServerboundMultiplayer::SignUpdate { pos, lines, slot } => {
            encode_packed_block_pos(&mut out, *pos)?;
            for line in lines {
                push_string(&mut out, line, 384)?;
            }
            push_varint(&mut out, *slot as i32);
        }
        ServerboundMultiplayer::SpectatorAction { spectate_entity_id } => {
            push_varint(
                &mut out,
                spectate_entity_id.map_or(0, |id| id.saturating_add(1)),
            );
        }
        ServerboundMultiplayer::TeleportToEntity { uuid } => {
            out.extend_from_slice(uuid);
        }
        ServerboundMultiplayer::TestInstanceBlockAction { pos, action, data } => {
            encode_packed_block_pos(&mut out, *pos)?;
            push_varint(&mut out, *action as i32);
            encode_test_instance_data(&mut out, data)?;
        }
        ServerboundMultiplayer::CustomClickAction { id, payload } => {
            encode_identifier_field(&mut out, id)?;
            let mut inner = Vec::new();
            encode_optional_unnamed_nbt_bytes(&mut inner, payload.as_deref(), false, 32_768)?;
            encode_byte_array(&mut out, &inner, 65_536)?;
        }
    }
    Ok(out)
}

pub fn decode_serverbound(
    id: i32,
    payload: &[u8],
) -> Result<ServerboundMultiplayer, MultiplayerPacketError> {
    let max_in = if id == SERVERBOUND_CUSTOM_CLICK_ACTION_ID {
        MAXIMUM_PAYLOAD_BYTES + 1024
    } else {
        MAXIMUM_PAYLOAD_BYTES
    };
    if payload.len() > max_in {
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
        SERVERBOUND_CONTAINER_BUTTON_CLICK_ID => {
            let container_id = r.varint()?;
            let button_id = r.varint()?;
            if container_id < 0 || button_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ServerboundMultiplayer::ContainerButtonClick {
                container_id,
                button_id,
            }
        }
        SERVERBOUND_MOVE_VEHICLE_ID => ServerboundMultiplayer::MoveVehicle {
            position: [
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
                read_f64_be(&mut r)?,
            ],
            y_rot: read_f32_be(&mut r)?,
            x_rot: read_f32_be(&mut r)?,
            on_ground: read_bool(&mut r)?,
        },
        SERVERBOUND_PADDLE_BOAT_ID => ServerboundMultiplayer::PaddleBoat {
            left: read_bool(&mut r)?,
            right: read_bool(&mut r)?,
        },
        SERVERBOUND_PLACE_RECIPE_ID => {
            let container_id = r.varint()?;
            let recipe_display_id = r.varint()?;
            if container_id < 0 || recipe_display_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ServerboundMultiplayer::PlaceRecipe {
                container_id,
                recipe_display_id,
                use_max_items: read_bool(&mut r)?,
            }
        }
        SERVERBOUND_PLAYER_COMMAND_ID => ServerboundMultiplayer::PlayerCommand {
            entity_id: r.varint()?,
            action: PlayerCommandAction::from_i32(r.varint()?)?,
            data: r.varint()?,
        },
        SERVERBOUND_PLAYER_INPUT_ID => {
            let mask = r.take(1, 1)?[0];
            ServerboundMultiplayer::PlayerInput(PlayerInputFlags {
                forward: (mask & 1) != 0,
                backward: (mask & 2) != 0,
                left: (mask & 4) != 0,
                right: (mask & 8) != 0,
                jump: (mask & 16) != 0,
                shift: (mask & 32) != 0,
                sprint: (mask & 64) != 0,
            })
        }
        SERVERBOUND_RENAME_ITEM_ID => ServerboundMultiplayer::RenameItem {
            name: read_string(&mut r, MAXIMUM_COMMAND_BYTES, MAXIMUM_COMMAND_BYTES)?,
        },
        SERVERBOUND_SELECT_TRADE_ID => {
            let slot = r.varint()?;
            if slot < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ServerboundMultiplayer::SelectTrade { slot }
        }
        SERVERBOUND_SET_CARRIED_ITEM_ID => ServerboundMultiplayer::SetCarriedItem {
            slot: read_i16_be(&mut r)?,
        },
        SERVERBOUND_USE_ITEM_ON_ID => {
            let hand = Hand::from_i32(r.varint()?)?;
            let p = packed_position::unpack(read_i64_be(&mut r)?);
            let direction = Direction::from_i32(r.varint()?)?;
            let location = [
                read_f32_be(&mut r)?,
                read_f32_be(&mut r)?,
                read_f32_be(&mut r)?,
            ];
            let inside = read_bool(&mut r)?;
            let world_border = read_bool(&mut r)?;
            let sequence = r.varint()?;
            if sequence < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ServerboundMultiplayer::UseItemOn {
                hand,
                hit: BlockHitResult {
                    block_pos: [p.x, p.y, p.z],
                    direction,
                    location,
                    inside,
                    world_border,
                },
                sequence,
            }
        }
        SERVERBOUND_ACCEPT_TELEPORTATION_ID => ServerboundMultiplayer::AcceptTeleportation {
            id: r.varint()?,
            x: read_f64_be(&mut r)?,
            y: read_f64_be(&mut r)?,
            z: read_f64_be(&mut r)?,
            y_rot: read_f32_be(&mut r)?,
            x_rot: read_f32_be(&mut r)?,
        },
        SERVERBOUND_BLOCK_ENTITY_TAG_QUERY_ID => ServerboundMultiplayer::BlockEntityTagQuery {
            transaction_id: r.varint()?,
            pos: decode_packed_block_pos(&mut r)?,
        },
        SERVERBOUND_BUNDLE_ITEM_SELECTED_ID => ServerboundMultiplayer::BundleItemSelected {
            slot_id: r.varint()?,
            selected_item_index: r.varint()?,
        },
        SERVERBOUND_CHANGE_DIFFICULTY_ID => ServerboundMultiplayer::ChangeDifficulty {
            difficulty: DifficultyWire::from_i32(r.varint()?)?,
        },
        SERVERBOUND_CHANGE_GAME_MODE_ID => ServerboundMultiplayer::ChangeGameMode {
            mode: GameModeWire::from_i32(r.varint()?)?,
        },
        SERVERBOUND_CHAT_ACK_ID => {
            let offset = r.varint()?;
            if offset < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ServerboundMultiplayer::ChatAck { offset }
        }
        SERVERBOUND_CHAT_COMMAND_SIGNED_ID => {
            let command = read_string(&mut r, 32_767, 32_767)?;
            let timestamp_ms = read_i64_be(&mut r)?;
            let salt = read_i64_be(&mut r)?;
            let sig_count = nonneg(r.varint()?)?;
            if sig_count > 8 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut argument_signatures = Vec::with_capacity(sig_count);
            for _ in 0..sig_count {
                let name = read_string(&mut r, 16 * 3, 16)?;
                let mut sig = Box::new([0_u8; 256]);
                sig.copy_from_slice(r.take(256, 256)?);
                argument_signatures.push((name, sig));
            }
            let last_seen_offset = r.varint()?;
            let ack = r.take(3, 3)?;
            let last_seen_acknowledged = [ack[0], ack[1], ack[2]];
            let last_seen_checksum = r.take(1, 1)?[0];
            ServerboundMultiplayer::ChatCommandSigned {
                command,
                timestamp_ms,
                salt,
                argument_signatures,
                last_seen_offset,
                last_seen_acknowledged,
                last_seen_checksum,
            }
        }
        SERVERBOUND_CHAT_SESSION_UPDATE_ID => {
            let mut session_id = [0_u8; 16];
            session_id.copy_from_slice(r.take(16, 16)?);
            let expires_at_ms = read_i64_be(&mut r)?;
            let public_key = decode_byte_array(&mut r, 512)?;
            let key_signature = decode_byte_array(&mut r, 4096)?;
            ServerboundMultiplayer::ChatSessionUpdate {
                session_id,
                expires_at_ms,
                public_key,
                key_signature,
            }
        }
        SERVERBOUND_CHUNK_BATCH_RECEIVED_ID => ServerboundMultiplayer::ChunkBatchReceived {
            desired_chunks_per_tick: read_f32_be(&mut r)?,
        },
        SERVERBOUND_CLIENT_TICK_END_ID => ServerboundMultiplayer::ClientTickEnd,
        SERVERBOUND_CLIENT_INFORMATION_ID => ServerboundMultiplayer::ClientInformation {
            language: read_string(&mut r, 16 * 3, 16)?,
            view_distance: r.take(1, 1)?[0] as i8,
            chat_visibility: ChatVisibilityWire::from_i32(r.varint()?)?,
            chat_colors: read_bool(&mut r)?,
            model_customisation: r.take(1, 1)?[0],
            main_hand: HumanoidArm::from_i32(r.varint()?)?,
            text_filtering: read_bool(&mut r)?,
            allows_listing: read_bool(&mut r)?,
            particle_status: ParticleStatusWire::from_i32(r.varint()?)?,
        },
        SERVERBOUND_COMMAND_SUGGESTION_ID => ServerboundMultiplayer::CommandSuggestion {
            id: r.varint()?,
            command: read_string(&mut r, 32_500 * 3, 32_500)?,
        },
        SERVERBOUND_CONFIGURATION_ACKNOWLEDGED_ID => {
            ServerboundMultiplayer::ConfigurationAcknowledged
        }
        SERVERBOUND_CONTAINER_SLOT_STATE_CHANGED_ID => {
            ServerboundMultiplayer::ContainerSlotStateChanged {
                slot_id: r.varint()?,
                container_id: r.varint()?,
                new_state: read_bool(&mut r)?,
            }
        }
        SERVERBOUND_COOKIE_RESPONSE_ID => ServerboundMultiplayer::CookieResponse {
            key: decode_identifier_field(&mut r)?,
            payload: if read_bool(&mut r)? {
                Some(decode_byte_array(&mut r, 5120)?)
            } else {
                None
            },
        },
        SERVERBOUND_CUSTOM_PAYLOAD_ID => {
            let channel = decode_identifier_field(&mut r)?;
            let rem_len = r.remaining().len();
            if rem_len > 32_767 {
                return Err(MultiplayerPacketError::PayloadLimit);
            }
            let data = r.take(rem_len, rem_len)?.to_vec();
            ServerboundMultiplayer::CustomPayload { channel, data }
        }
        SERVERBOUND_DEBUG_SUBSCRIPTION_REQUEST_ID => {
            ServerboundMultiplayer::DebugSubscriptionRequest {
                subscription_ids: decode_varint_array(&mut r, 32, true)?,
            }
        }
        SERVERBOUND_EDIT_BOOK_ID => {
            let slot = r.varint()?;
            if slot < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let page_count = nonneg(r.varint()?)?;
            if page_count > 100 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut pages = Vec::with_capacity(page_count);
            for _ in 0..page_count {
                pages.push(read_string(&mut r, 1024 * 3, 1024)?);
            }
            let title = if read_bool(&mut r)? {
                Some(read_string(&mut r, 32 * 3, 32)?)
            } else {
                None
            };
            ServerboundMultiplayer::EditBook { slot, pages, title }
        }
        SERVERBOUND_ENTITY_TAG_QUERY_ID => ServerboundMultiplayer::EntityTagQuery {
            transaction_id: r.varint()?,
            entity_id: r.varint()?,
        },
        SERVERBOUND_JIGSAW_GENERATE_ID => ServerboundMultiplayer::JigsawGenerate {
            pos: decode_packed_block_pos(&mut r)?,
            levels: r.varint()?,
            keep_jigsaws: read_bool(&mut r)?,
        },
        SERVERBOUND_KEEP_ALIVE_ID => ServerboundMultiplayer::KeepAlive {
            id: read_i64_be(&mut r)?,
        },
        SERVERBOUND_LOCK_DIFFICULTY_ID => ServerboundMultiplayer::LockDifficulty {
            locked: read_bool(&mut r)?,
        },
        SERVERBOUND_MOVE_PLAYER_POS_ID => {
            let x = read_f64_be(&mut r)?;
            let y = read_f64_be(&mut r)?;
            let z = read_f64_be(&mut r)?;
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            ServerboundMultiplayer::MovePlayerPos {
                x,
                y,
                z,
                on_ground: (flags & 1) != 0,
                horizontal_collision: (flags & 2) != 0,
            }
        }
        SERVERBOUND_MOVE_PLAYER_POS_ROT_ID => {
            let x = read_f64_be(&mut r)?;
            let y = read_f64_be(&mut r)?;
            let z = read_f64_be(&mut r)?;
            let y_rot = read_f32_be(&mut r)?;
            let x_rot = read_f32_be(&mut r)?;
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            ServerboundMultiplayer::MovePlayerPosRot {
                x,
                y,
                z,
                y_rot,
                x_rot,
                on_ground: (flags & 1) != 0,
                horizontal_collision: (flags & 2) != 0,
            }
        }
        SERVERBOUND_MOVE_PLAYER_ROT_ID => {
            let y_rot = read_f32_be(&mut r)?;
            let x_rot = read_f32_be(&mut r)?;
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            ServerboundMultiplayer::MovePlayerRot {
                y_rot,
                x_rot,
                on_ground: (flags & 1) != 0,
                horizontal_collision: (flags & 2) != 0,
            }
        }
        SERVERBOUND_MOVE_PLAYER_STATUS_ONLY_ID => {
            let flags = r.take(1, 1)?[0];
            if flags > 3 {
                return Err(MultiplayerPacketError::InvalidEnum(i32::from(flags)));
            }
            ServerboundMultiplayer::MovePlayerStatusOnly {
                on_ground: (flags & 1) != 0,
                horizontal_collision: (flags & 2) != 0,
            }
        }
        SERVERBOUND_PICK_ITEM_FROM_BLOCK_ID => ServerboundMultiplayer::PickItemFromBlock {
            pos: decode_packed_block_pos(&mut r)?,
            include_data: read_bool(&mut r)?,
        },
        SERVERBOUND_PICK_ITEM_FROM_ENTITY_ID => ServerboundMultiplayer::PickItemFromEntity {
            entity_id: r.varint()?,
            include_data: read_bool(&mut r)?,
        },
        SERVERBOUND_PING_REQUEST_ID => ServerboundMultiplayer::PingRequest {
            time: read_i64_be(&mut r)?,
        },
        SERVERBOUND_PLAYER_ABILITIES_ID => {
            let flags = r.take(1, 1)?[0];
            ServerboundMultiplayer::PlayerAbilities {
                flying: (flags & 2) != 0,
            }
        }
        SERVERBOUND_PLAYER_ACTION_ID => {
            let action = r.varint()?;
            if !(0..=8).contains(&action) {
                return Err(MultiplayerPacketError::InvalidEnum(action));
            }
            let pos = decode_packed_block_pos(&mut r)?;
            let direction = Direction::from_i32(i32::from(r.take(1, 1)?[0]))?;
            let sequence = r.varint()?;
            if sequence < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ServerboundMultiplayer::PlayerAction {
                action,
                pos,
                direction,
                sequence,
            }
        }
        SERVERBOUND_PLAYER_LOADED_ID => ServerboundMultiplayer::PlayerLoaded,
        SERVERBOUND_PONG_ID => ServerboundMultiplayer::Pong {
            id: read_i32_be(&mut r)?,
        },
        SERVERBOUND_RECIPE_BOOK_CHANGE_SETTINGS_ID => {
            ServerboundMultiplayer::RecipeBookChangeSettings {
                book_type: RecipeBookTypeWire::from_i32(r.varint()?)?,
                open: read_bool(&mut r)?,
                filtering: read_bool(&mut r)?,
            }
        }
        SERVERBOUND_RECIPE_BOOK_SEEN_RECIPE_ID => {
            let recipe_id = r.varint()?;
            if recipe_id < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            ServerboundMultiplayer::RecipeBookSeenRecipe { recipe_id }
        }
        SERVERBOUND_RESOURCE_PACK_ID => {
            let mut id = [0_u8; 16];
            id.copy_from_slice(r.take(16, 16)?);
            let action = ResourcePackResultWire::from_i32(r.varint()?)?;
            ServerboundMultiplayer::ResourcePack { id, action }
        }
        SERVERBOUND_SEEN_ADVANCEMENTS_ID => {
            let tab = match r.varint()? {
                0 => Some(decode_identifier_field(&mut r)?),
                1 => None,
                other => return Err(MultiplayerPacketError::InvalidEnum(other)),
            };
            ServerboundMultiplayer::SeenAdvancements { tab }
        }
        SERVERBOUND_SET_BEACON_ID => {
            let primary_effect_id = if read_bool(&mut r)? {
                let id = r.varint()?;
                if id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                Some(id)
            } else {
                None
            };
            let secondary_effect_id = if read_bool(&mut r)? {
                let id = r.varint()?;
                if id < 0 {
                    return Err(MultiplayerPacketError::NegativeValue);
                }
                Some(id)
            } else {
                None
            };
            ServerboundMultiplayer::SetBeacon {
                primary_effect_id,
                secondary_effect_id,
            }
        }
        SERVERBOUND_SET_COMMAND_BLOCK_ID => {
            let pos = decode_packed_block_pos(&mut r)?;
            let command = read_string(&mut r, 32_767, 32_767)?;
            let mode = CommandBlockModeWire::from_i32(r.varint()?)?;
            let flags = r.take(1, 1)?[0];
            ServerboundMultiplayer::SetCommandBlock {
                pos,
                command,
                mode,
                track_output: (flags & 1) != 0,
                conditional: (flags & 2) != 0,
                automatic: (flags & 4) != 0,
            }
        }
        SERVERBOUND_SET_COMMAND_MINECART_ID => ServerboundMultiplayer::SetCommandMinecart {
            entity_id: r.varint()?,
            command: read_string(&mut r, 32_767, 32_767)?,
            track_output: read_bool(&mut r)?,
        },
        SERVERBOUND_SET_CREATIVE_MODE_SLOT_ID => ServerboundMultiplayer::SetCreativeModeSlot {
            slot: read_i16_be(&mut r)?,
            item: decode_untrusted_slot_stack(&mut r)?,
        },
        SERVERBOUND_SET_GAME_RULE_ID => {
            let len = nonneg(r.varint()?)?;
            if len > MAXIMUM_ENTRIES * 4 {
                return Err(MultiplayerPacketError::CollectionLimit);
            }
            let mut entries = Vec::with_capacity(len);
            for _ in 0..len {
                let k = decode_identifier_field(&mut r)?;
                let v = read_string(&mut r, 32_767, 32_767)?;
                entries.push((k, v));
            }
            ServerboundMultiplayer::SetGameRule { entries }
        }
        SERVERBOUND_SET_JIGSAW_BLOCK_ID => ServerboundMultiplayer::SetJigsawBlock {
            pos: decode_packed_block_pos(&mut r)?,
            name: decode_identifier_field(&mut r)?,
            target: decode_identifier_field(&mut r)?,
            pool: decode_identifier_field(&mut r)?,
            final_state: read_string(&mut r, 32_767, 32_767)?,
            joint: JigsawJointTypeWire::from_name(&read_string(&mut r, 32, 32)?)?,
            selection_priority: r.varint()?,
            placement_priority: r.varint()?,
        },
        SERVERBOUND_SET_STRUCTURE_BLOCK_ID => {
            let pos = decode_packed_block_pos(&mut r)?;
            let update_type = StructureUpdateTypeWire::from_i32(r.varint()?)?;
            let mode = StructureModeWire::from_i32(r.varint()?)?;
            let name = read_string(&mut r, 32_767, 32_767)?;
            let off_b = r.take(3, 3)?;
            let offset = [
                (off_b[0] as i8).clamp(-48, 48),
                (off_b[1] as i8).clamp(-48, 48),
                (off_b[2] as i8).clamp(-48, 48),
            ];
            let sz_b = r.take(3, 3)?;
            let size = [sz_b[0].min(48), sz_b[1].min(48), sz_b[2].min(48)];
            let mirror = StructureMirrorWire::from_i32(r.varint()?)?;
            let rotation = StructureRotationWire::from_i32(r.varint()?)?;
            let data = read_string(&mut r, 128 * 3, 128)?;
            let integrity = read_f32_be(&mut r)?.clamp(0.0, 1.0);
            let seed = read_varlong(&mut r)?;
            let flags = r.take(1, 1)?[0];
            ServerboundMultiplayer::SetStructureBlock {
                pos,
                update_type,
                mode,
                name,
                offset,
                size,
                mirror,
                rotation,
                data,
                integrity,
                seed,
                ignore_entities: (flags & 1) != 0,
                show_air: (flags & 2) != 0,
                show_bounding_box: (flags & 4) != 0,
                strict: (flags & 8) != 0,
            }
        }
        SERVERBOUND_SET_TEST_BLOCK_ID => ServerboundMultiplayer::SetTestBlock {
            pos: decode_packed_block_pos(&mut r)?,
            mode: TestBlockModeWire::from_i32(r.varint()?)?,
            message: read_string(&mut r, 32_767, 32_767)?,
        },
        SERVERBOUND_SIGN_UPDATE_ID => {
            let pos = decode_packed_block_pos(&mut r)?;
            let lines = [
                read_string(&mut r, 384 * 3, 384)?,
                read_string(&mut r, 384 * 3, 384)?,
                read_string(&mut r, 384 * 3, 384)?,
                read_string(&mut r, 384 * 3, 384)?,
            ];
            let slot = SignTextSlotWire::from_i32(r.varint()?)?;
            ServerboundMultiplayer::SignUpdate { pos, lines, slot }
        }
        SERVERBOUND_SPECTATOR_ACTION_ID => {
            let raw = r.varint()?;
            if raw < 0 {
                return Err(MultiplayerPacketError::NegativeValue);
            }
            let spectate_entity_id = if raw == 0 { None } else { Some(raw - 1) };
            ServerboundMultiplayer::SpectatorAction { spectate_entity_id }
        }
        SERVERBOUND_TELEPORT_TO_ENTITY_ID => {
            let mut uuid = [0_u8; 16];
            uuid.copy_from_slice(r.take(16, 16)?);
            ServerboundMultiplayer::TeleportToEntity { uuid }
        }
        SERVERBOUND_TEST_INSTANCE_BLOCK_ACTION_ID => {
            ServerboundMultiplayer::TestInstanceBlockAction {
                pos: decode_packed_block_pos(&mut r)?,
                action: TestInstanceBlockActionWire::from_i32(r.varint()?)?,
                data: decode_test_instance_data(&mut r)?,
            }
        }
        SERVERBOUND_CUSTOM_CLICK_ACTION_ID => {
            let id = decode_identifier_field(&mut r)?;
            let inner = decode_byte_array(&mut r, 65_536)?;
            let mut inner_r = Reader::new(&inner);
            let payload = decode_optional_unnamed_nbt_bytes(&mut inner_r, false, 32_768)?;
            if !inner_r.remaining().is_empty() {
                return Err(MultiplayerPacketError::TrailingPayload);
            }
            ServerboundMultiplayer::CustomClickAction { id, payload }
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
    fn survival_hashed_claim_rejects_bad_values_and_duplicate_keys() {
        let mut claim = HashedItemClaim {
            item_id: 10,
            count: 1,
            added_components: vec![(3, crate::play_inventory_request::damage_hash(7))],
            removed_components: vec![4, 6],
        };
        let stack = VanillaItemStack {
            item_id: 10,
            count: 1,
            added_components: vec![ItemDataComponent::Damage(7)],
            removed_components: vec![6, 4],
        };
        assert!(claim.matches_stack(&stack));
        claim.added_components[0].1 ^= 1;
        assert!(!claim.matches_stack(&stack));
        claim.added_components[0].1 ^= 1;
        claim.count = 2;
        assert!(!claim.matches_stack(&stack));
        claim.count = 1;
        claim.removed_components[0] = 6;
        assert!(!claim.matches_stack(&stack));
    }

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
                    | PLAYER_INFO_INITIALIZE_CHAT
                    | PLAYER_INFO_UPDATE_GAME_MODE
                    | PLAYER_INFO_UPDATE_LISTED
                    | PLAYER_INFO_UPDATE_LATENCY
                    | PLAYER_INFO_UPDATE_DISPLAY_NAME
                    | PLAYER_INFO_UPDATE_HAT,
                entries: vec![PlayerInfoEntry {
                    chat_session: Some(RemoteChatSession {
                        session_id: [3; 16],
                        expires_at_ms: 5_000_000,
                        public_key: include_bytes!("signed_chat/player.bin").to_vec(),
                        key_signature: include_bytes!("signed_chat/certificate.bin").to_vec(),
                    }),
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
                    EquipmentEntry::plain(EquipmentSlot::MainHand, 1037, 1),
                    EquipmentEntry::empty(EquipmentSlot::OffHand),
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

        // Parameterized Nether/End geometry (0..256 -> 16 sections, 18 light layers) vs Overworld (-64..320 -> 26 layers).
        let nether_geom = ChunkGeometry::new(0, 256).map_err(map_semantic_error)?;
        let overworld_geom = ChunkGeometry::new(-64, 384).map_err(map_semantic_error)?;
        let nether_ok = ClientboundMultiplayer::LightUpdate {
            chunk_x: 2,
            chunk_z: -5,
            sky_y_mask: 0,
            block_y_mask: 1 << 17,
            empty_sky_y_mask: 0,
            empty_block_y_mask: 1 << 0,
            sky_updates: Vec::new(),
            block_updates: vec![vec![0x11; LIGHT_ARRAY_BYTES]],
        };
        let nether_bytes = encode_clientbound_with_geometry(&nether_ok, nether_geom)?;
        let nether_decoded = decode_clientbound_with_geometry(
            CLIENTBOUND_LIGHT_UPDATE_ID,
            &nether_bytes,
            nether_geom,
        )?;
        assert_eq!(nether_ok, nether_decoded);

        let overworld_only_layer = ClientboundMultiplayer::LightUpdate {
            chunk_x: 2,
            chunk_z: -5,
            sky_y_mask: 1 << 20,
            block_y_mask: 0,
            empty_sky_y_mask: 0,
            empty_block_y_mask: 0,
            sky_updates: vec![vec![0x22; LIGHT_ARRAY_BYTES]],
            block_updates: Vec::new(),
        };
        assert!(encode_clientbound_with_geometry(&overworld_only_layer, nether_geom).is_err());
        let overworld_bytes =
            encode_clientbound_with_geometry(&overworld_only_layer, overworld_geom)?;
        let nether_reject = decode_clientbound_with_geometry(
            CLIENTBOUND_LIGHT_UPDATE_ID,
            &overworld_bytes,
            nether_geom,
        );
        assert!(nether_reject.is_err());
        assert_eq!(
            decode_clientbound_with_geometry(
                CLIENTBOUND_LIGHT_UPDATE_ID,
                &overworld_bytes,
                overworld_geom,
            )?,
            overworld_only_layer
        );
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
                    Some(SlotItemStack::with_damage(1037, 1, Some(12))),
                    None,
                    Some(SlotItemStack::plain(55, 16)),
                ],
                carried: Some(SlotItemStack::plain(63, 4)),
            },
            ClientboundMultiplayer::ContainerSetSlot {
                container_id: 3,
                state_id: 8,
                slot: 1,
                item: Some(SlotItemStack::plain(1007, 3)),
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

    #[test]
    fn extended_vanilla_play_packets_roundtrip_and_validate() -> Result<(), MultiplayerPacketError>
    {
        let test_stack = VanillaItemStack {
            count: 3,
            item_id: 42,
            added_components: vec![
                ItemDataComponent::Damage(5),
                ItemDataComponent::RepairCost(2),
            ],
            removed_components: Vec::new(),
        };
        let client_packets = [
            ClientboundMultiplayer::BlockDestruction {
                breaker_id: 9,
                pos: [12, 64, -7],
                progress: 6,
            },
            ClientboundMultiplayer::BlockEntityData {
                pos: [12, 64, -7],
                block_entity_type: 1,
                nbt: vec![0x0a, 0x00],
            },
            ClientboundMultiplayer::BlockEvent {
                pos: [12, 64, -7],
                action_id: 1,
                action_param: 2,
                block_id: 54,
            },
            ClientboundMultiplayer::BossEvent {
                uuid: [0x11; 16],
                operation: BossEventOperation::Add {
                    name: NbtTextComponent::Plain("Ender Dragon".to_owned()),
                    progress: 0.75,
                    color: 5,
                    overlay: 2,
                    darken_screen: true,
                    play_music: true,
                    create_world_fog: false,
                },
            },
            ClientboundMultiplayer::EntityEvent {
                entity_id: 77,
                event_id: 2,
            },
            ClientboundMultiplayer::Explode {
                center: [1.5, 64.0, -3.5],
                radius: 4.0,
                block_count: 19,
                player_knockback: Some([0.2, 0.8, -0.1]),
                explosion_particle: ParticleData::Simple(0),
                explosion_sound: SoundHolder::Direct {
                    location: "minecraft:entity.generic.explode".to_owned(),
                    fixed_range: Some(16.0),
                },
                block_particles: vec![ExplosionParticleEntry {
                    particle: ParticleData::Block {
                        particle_id: 1,
                        block_state_id: 10,
                    },
                    scaling: 0.5,
                    speed: 0.25,
                    weight: 4,
                }],
                play_sound: true,
            },
            ClientboundMultiplayer::GameEvent {
                event_id: 3,
                param: 1.0,
            },
            ClientboundMultiplayer::LevelEvent {
                event_id: 2001,
                pos: [10, 64, 10],
                data: 14,
                global_event: false,
            },
            ClientboundMultiplayer::LevelParticles {
                particle: ParticleData::Item {
                    item: test_stack.clone(),
                },
                override_limiter: true,
                always_show: false,
                position: [1.0, 65.0, 2.0],
                offset: [0.1, 0.2, 0.3],
                max_speed: [0.05, 0.05, 0.05],
                count: 8,
                randomization: ParticleRandomization::AlternativeWithSpeed,
            },
            ClientboundMultiplayer::MerchantOffers {
                container_id: 3,
                offers: vec![MerchantOfferWire {
                    base_cost_a: MerchantItemCost {
                        item_id: 100,
                        count: 4,
                        components: vec![ItemDataComponent::RepairCost(1)],
                    },
                    result: test_stack.clone(),
                    cost_b: None,
                    out_of_stock: false,
                    uses: 1,
                    max_uses: 12,
                    xp: 5,
                    special_price_diff: -1,
                    price_multiplier: 0.2,
                    demand: 0,
                }],
                villager_level: 2,
                villager_xp: 25,
                show_progress: true,
                can_restock: true,
            },
            ClientboundMultiplayer::MoveVehicle {
                position: [4.0, 64.0, 8.0],
                y_rot: 45.0,
                x_rot: 0.0,
            },
            ClientboundMultiplayer::RemoveMobEffect {
                entity_id: 77,
                effect_id: 1,
            },
            ClientboundMultiplayer::SectionBlocksUpdate {
                section: [1, 4, -2],
                changes: vec![SectionBlockChange {
                    local_x: 3,
                    local_y: 7,
                    local_z: 15,
                    block_state_id: 35_000,
                }],
            },
            ClientboundMultiplayer::SetDefaultSpawnPosition {
                dimension_key: "minecraft:overworld".to_owned(),
                pos: [0, 64, 0],
                yaw: 90.0,
                pitch: 0.0,
            },
            ClientboundMultiplayer::SetExperience {
                progress: 0.5,
                level: 10,
                total_experience: 160,
            },
            ClientboundMultiplayer::SetPassengers {
                vehicle_id: 50,
                passengers: vec![1, 2],
            },
            ClientboundMultiplayer::Sound {
                sound: SoundHolder::Reference(12),
                source: SoundSource::Ui,
                x_scaled_8: 80,
                y_scaled_8: 512,
                z_scaled_8: -40,
                volume: 1.0,
                pitch: 1.0,
                seed: 42,
            },
            ClientboundMultiplayer::TakeItemEntity {
                item_entity_id: 90,
                collector_id: 1,
                amount: 16,
            },
            ClientboundMultiplayer::UpdateMobEffect {
                entity_id: 77,
                effect_id: 1,
                amplifier: 1,
                duration_ticks: 600,
                flags: 0x07,
            },
            ClientboundMultiplayer::UpdateRecipes {
                item_sets: vec![("minecraft:furnace_input".to_owned(), vec![10, 20])],
                stonecutter_recipes: vec![(
                    HolderSetWire::Tag("minecraft:stone_crafting_materials".to_owned()),
                    SlotDisplayWire::ItemStack(test_stack.clone()),
                )],
            },
        ];
        for pkt in &client_packets {
            let bytes = encode_clientbound(pkt)?;
            let decoded = decode_clientbound(pkt.id(), &bytes)?;
            assert_eq!(pkt, &decoded);
        }

        let content_bytes =
            encode_vanilla_container_set_content(1, 7, &[Some(test_stack.clone()), None], None)?;
        let decoded_content = decode_vanilla_container_set_content(&content_bytes)?;
        assert_eq!(
            (decoded_content.container_id, decoded_content.state_id),
            (1, 7)
        );
        assert_eq!(decoded_content.items, vec![Some(test_stack), None]);
        assert_eq!(decoded_content.carried, None);

        let server_packets = [
            ServerboundMultiplayer::ContainerButtonClick {
                container_id: 2,
                button_id: 1,
            },
            ServerboundMultiplayer::MoveVehicle {
                position: [1.0, 64.0, 2.0],
                y_rot: 180.0,
                x_rot: 10.0,
                on_ground: true,
            },
            ServerboundMultiplayer::PaddleBoat {
                left: true,
                right: false,
            },
            ServerboundMultiplayer::PlaceRecipe {
                container_id: 1,
                recipe_display_id: 44,
                use_max_items: true,
            },
            ServerboundMultiplayer::PlayerCommand {
                entity_id: 1,
                action: PlayerCommandAction::StartSprinting,
                data: 0,
            },
            ServerboundMultiplayer::PlayerInput(PlayerInputFlags {
                forward: true,
                backward: false,
                left: false,
                right: true,
                jump: true,
                shift: false,
                sprint: true,
            }),
            ServerboundMultiplayer::RenameItem {
                name: "Ironleaf Sword".to_owned(),
            },
            ServerboundMultiplayer::SelectTrade { slot: 2 },
            ServerboundMultiplayer::SetCarriedItem { slot: 4 },
            ServerboundMultiplayer::UseItemOn {
                hand: Hand::Main,
                hit: BlockHitResult {
                    block_pos: [5, 64, -3],
                    direction: Direction::Up,
                    location: [0.5, 1.0, 0.5],
                    inside: false,
                    world_border: false,
                },
                sequence: 12,
            },
        ];
        for pkt in &server_packets {
            let bytes = encode_serverbound(pkt)?;
            let decoded = decode_serverbound(pkt.id(), &bytes)?;
            assert_eq!(pkt, &decoded);
        }

        assert!(matches!(
            decode_clientbound(CLIENTBOUND_GAME_EVENT_ID, &[3, 0, 0, 0, 0, 99]),
            Err(MultiplayerPacketError::TrailingPayload)
        ));
        assert!(matches!(
            decode_serverbound(SERVERBOUND_SET_CARRIED_ITEM_ID, &[0]),
            Err(MultiplayerPacketError::Wire(_))
        ));
        Ok(())
    }

    #[test]
    fn all_remaining_clientbound_play_packets_roundtrip() -> Result<(), MultiplayerPacketError> {
        let icon_stack = VanillaItemStack {
            count: 1,
            item_id: 42,
            added_components: vec![ItemDataComponent::Damage(3)],
            removed_components: Vec::new(),
        };
        let slot_stack = Some(SlotItemStack::from_vanilla(&icon_stack));
        let compound_nbt = vec![0x0a, 0x00];
        let chat_bound = ChatTypeBoundWire {
            chat_type: ChatTypeHolderWire::Reference(0),
            name: NbtTextComponent::literal("Alex"),
            target_name: Some(NbtTextComponent::literal("Steve")),
        };
        let pmr = PositionMoveRotationWire {
            position: [12.5, 64.0, -8.25],
            delta_movement: [0.0, 0.1, -0.05],
            y_rot: 90.0,
            x_rot: -15.0,
        };
        let packets = vec![
            ClientboundMultiplayer::BundleDelimiter,
            ClientboundMultiplayer::AwardStats {
                stats: vec![(0, 12, 5), (8, 3, 120)],
            },
            ClientboundMultiplayer::BlockChangedAck { sequence: 19 },
            ClientboundMultiplayer::ChangeDifficulty {
                difficulty: DifficultyWire::Normal,
                locked: true,
            },
            ClientboundMultiplayer::ChunkBatchFinished { batch_size: 4 },
            ClientboundMultiplayer::ChunkBatchStart,
            ClientboundMultiplayer::ChunksBiomes {
                chunks: vec![ChunkBiomeDataWire {
                    chunk_x: -3,
                    chunk_z: 7,
                    buffer: vec![1, 2, 3, 4],
                }],
            },
            ClientboundMultiplayer::ClearTitles { reset_times: true },
            ClientboundMultiplayer::CommandSuggestions {
                id: 5,
                start: 1,
                length: 3,
                suggestions: vec![CommandSuggestionEntryWire {
                    text: "say".to_owned(),
                    tooltip: Some(NbtTextComponent::literal("Broadcast")),
                }],
            },
            ClientboundMultiplayer::Commands {
                entries: vec![
                    CommandNodeEntryWire {
                        flags: 0,
                        children: vec![1],
                        redirect: None,
                        stub: CommandNodeStubWire::Root,
                    },
                    CommandNodeEntryWire {
                        flags: 1 | 4,
                        children: vec![2],
                        redirect: None,
                        stub: CommandNodeStubWire::Literal {
                            name: "tp".to_owned(),
                        },
                    },
                    CommandNodeEntryWire {
                        flags: 2 | 4 | 16,
                        children: Vec::new(),
                        redirect: None,
                        stub: CommandNodeStubWire::Argument {
                            name: "count".to_owned(),
                            parser: CommandArgumentParserWire::Integer {
                                min: Some(1),
                                max: Some(64),
                            },
                            suggestion_id: Some("minecraft:ask_server".to_owned()),
                        },
                    },
                ],
                root_index: 0,
            },
            ClientboundMultiplayer::CookieRequest {
                key: "ironleaf:session".to_owned(),
            },
            ClientboundMultiplayer::Cooldown {
                cooldown_group: "minecraft:ender_pearl".to_owned(),
                duration: 20,
            },
            ClientboundMultiplayer::CustomChatCompletions {
                action: CustomChatCompletionAction::Add,
                entries: vec!["alpha".to_owned(), "beta".to_owned()],
            },
            ClientboundMultiplayer::CustomPayload {
                channel: "minecraft:brand".to_owned(),
                data: vec![8, b'i', b'r', b'o', b'n', b'l', b'e', b'a', b'f'],
            },
            ClientboundMultiplayer::DebugBlockValue {
                pos: [10, 64, -5],
                update: DebugSubscriptionUpdateWire {
                    subscription_id: 14,
                    value: Some(DebugSubscriptionPayloadWire::NeighborUpdates([11, 64, -5])),
                },
            },
            ClientboundMultiplayer::DebugChunkValue {
                chunk_x: 2,
                chunk_z: -1,
                update: DebugSubscriptionUpdateWire {
                    subscription_id: 12,
                    value: Some(DebugSubscriptionPayloadWire::Structures(vec![
                        DebugStructureInfoWire {
                            bounding_box: DebugBoundingBoxWire {
                                min: [0, 60, 0],
                                max: [15, 75, 15],
                            },
                            pieces: vec![DebugStructurePieceWire {
                                bounding_box: DebugBoundingBoxWire {
                                    min: [2, 62, 2],
                                    max: [6, 68, 6],
                                },
                                is_start: true,
                            }],
                        },
                    ])),
                },
            },
            ClientboundMultiplayer::DebugEntityValue {
                entity_id: 99,
                update: DebugSubscriptionUpdateWire {
                    subscription_id: 4,
                    value: Some(DebugSubscriptionPayloadWire::GoalSelectors(vec![
                        DebugGoalWire {
                            priority: 1,
                            is_running: true,
                            name: "LookAtPlayerGoal".to_owned(),
                        },
                    ])),
                },
            },
            ClientboundMultiplayer::DebugEvent {
                event: DebugSubscriptionEventWire {
                    subscription_id: 15,
                    value: DebugSubscriptionPayloadWire::GameEvents {
                        event_id: 3,
                        pos: [1.5, 64.0, -2.5],
                    },
                },
            },
            ClientboundMultiplayer::DebugSample {
                sample: vec![1_200_000, 950_000],
                sample_type: 0,
            },
            ClientboundMultiplayer::DeleteChat {
                signature: MessageSignaturePackedWire::Indexed(4),
            },
            ClientboundMultiplayer::Disconnect {
                reason: NbtTextComponent::literal("Server restarting"),
            },
            ClientboundMultiplayer::DisguisedChat {
                message: NbtTextComponent::literal("Hello world"),
                chat_type: chat_bound.clone(),
            },
            ClientboundMultiplayer::AddTransientBlock {
                pos: [4, 65, 9],
                block_state_id: 102,
            },
            ClientboundMultiplayer::ForgetLevelChunk {
                chunk_x: -4,
                chunk_z: 9,
            },
            ClientboundMultiplayer::GameRuleValues {
                values: vec![("minecraft:do_daylight_cycle".to_owned(), "true".to_owned())],
            },
            ClientboundMultiplayer::GameTestHighlightPos {
                absolute_pos: [10, 64, 10],
                relative_pos: [1, 2, 3],
            },
            ClientboundMultiplayer::MountScreenOpen {
                container_id: 4,
                inventory_columns: 5,
                entity_id: 312,
            },
            ClientboundMultiplayer::InitializeBorder {
                center_x: 0.0,
                center_z: 0.0,
                old_size: 100.0,
                new_size: 200.0,
                lerp_time: 5000,
                new_absolute_max_size: 29999984,
                warning_blocks: 5,
                warning_time: 15,
            },
            ClientboundMultiplayer::KeepAlive { id: 0x010203040506 },
            ClientboundMultiplayer::LevelChunkWithLight {
                chunk_x: 1,
                chunk_z: -2,
                heightmaps: vec![HeightmapEntryWire {
                    heightmap_type: 4,
                    data: vec![12345, 67890],
                }],
                chunk_buffer: vec![0, 1, 2, 3],
                block_entities: vec![BlockEntityInfoWire {
                    packed_xz: 0x23,
                    y: 64,
                    block_entity_type: 1,
                    tag: Some(compound_nbt.clone()),
                }],
                sky_y_mask: 1,
                block_y_mask: 0,
                empty_sky_y_mask: 0,
                empty_block_y_mask: 1,
                sky_updates: vec![vec![0x12; LIGHT_ARRAY_BYTES]],
                block_updates: Vec::new(),
            },
            ClientboundMultiplayer::Login {
                player_id: 42,
                hardcore: false,
                levels: vec![
                    "minecraft:overworld".to_owned(),
                    "minecraft:the_nether".to_owned(),
                ],
                max_players: 20,
                chunk_radius: 10,
                simulation_distance: 8,
                reduced_debug_info: false,
                show_death_screen: true,
                do_limited_crafting: false,
                common_spawn_info: RespawnInfo::overworld_from_spawn(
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
                ),
                online_mode: true,
                enforces_secure_chat: false,
            },
            ClientboundMultiplayer::LowDiskSpaceWarning,
            ClientboundMultiplayer::MapItemData {
                map_id: 7,
                scale: 2,
                locked: false,
                decorations: Some(vec![MapDecorationWire {
                    decoration_type_id: 0,
                    x: 10,
                    y: -12,
                    rot: 8,
                    name: Some(NbtTextComponent::literal("Home")),
                }]),
                color_patch: Some(MapPatchWire {
                    start_x: 0,
                    start_y: 0,
                    width: 2,
                    height: 2,
                    map_colors: vec![1, 2, 3, 4],
                }),
            },
            ClientboundMultiplayer::MoveMinecartAlongTrack {
                entity_id: 88,
                lerp_steps: vec![MinecartStepWire {
                    position: [1.0, 64.0, 2.0],
                    movement: [0.5, 0.0, 0.0],
                    y_rot: 45.0,
                    x_rot: 0.0,
                    weight: 1.0,
                }],
            },
            ClientboundMultiplayer::OpenBook { hand: Hand::Main },
            ClientboundMultiplayer::OpenSignEditor {
                pos: [1, 65, 1],
                slot: SignTextSlotWire::Front,
            },
            ClientboundMultiplayer::Ping { id: 9001 },
            ClientboundMultiplayer::PongResponse { time: 1700000000 },
            ClientboundMultiplayer::PlaceGhostRecipe {
                container_id: 2,
                recipe_display: RecipeDisplayWire::Stonecutter {
                    input: SlotDisplayWire::Item(10),
                    result: SlotDisplayWire::Item(11),
                    crafting_station: SlotDisplayWire::Empty,
                },
            },
            ClientboundMultiplayer::PlayerAbilities {
                invulnerable: true,
                flying: false,
                can_fly: true,
                instabuild: true,
                flying_speed: 0.05,
                walking_speed: 0.1,
            },
            ClientboundMultiplayer::PlayerChat {
                global_index: 1,
                sender: [0x11; 16],
                index: 0,
                signature: Some(Box::new([0xab; 256])),
                body: SignedMessageBodyPackedWire {
                    content: "hi".to_owned(),
                    timestamp_millis: 1700000000,
                    salt: 99,
                    last_seen: vec![MessageSignaturePackedWire::Indexed(0)],
                },
                unsigned_content: None,
                filter_mask: FilterMaskWire::PassThrough,
                chat_type: chat_bound,
            },
            ClientboundMultiplayer::PlayerCombatEnd { duration: 40 },
            ClientboundMultiplayer::PlayerCombatEnter,
            ClientboundMultiplayer::PlayerCombatKill {
                player_id: 42,
                message: NbtTextComponent::literal("Fell out of world"),
            },
            ClientboundMultiplayer::PlayerLookAt {
                from_anchor: LookAnchor::Eyes,
                target: [5.0, 64.0, 5.0],
                at_entity: Some((12, LookAnchor::Feet)),
            },
            ClientboundMultiplayer::PlayerPosition {
                id: 3,
                change: pmr,
                relatives: 0x07,
            },
            ClientboundMultiplayer::PlayerRotation {
                y_rot: 180.0,
                relative_y: false,
                x_rot: 0.0,
                relative_x: true,
            },
            ClientboundMultiplayer::RecipeBookAdd {
                entries: vec![RecipeBookAddEntryWire {
                    contents: RecipeDisplayEntryWire {
                        id: 1,
                        display: RecipeDisplayWire::CraftingShapeless {
                            ingredients: vec![SlotDisplayWire::Item(5)],
                            result: SlotDisplayWire::Item(6),
                            crafting_station: SlotDisplayWire::Empty,
                        },
                        group: Some(0),
                        category_id: 2,
                        crafting_requirements: Some(vec![HolderSetWire::Direct(vec![5])]),
                    },
                    flags: 3,
                }],
                replace: true,
            },
            ClientboundMultiplayer::RecipeBookRemove {
                recipes: vec![1, 2],
            },
            ClientboundMultiplayer::RecipeBookSettings(RecipeBookSettingsWire {
                crafting: RecipeBookTypeSettingsWire {
                    open: true,
                    filtering: false,
                },
                furnace: RecipeBookTypeSettingsWire {
                    open: false,
                    filtering: true,
                },
                blast_furnace: RecipeBookTypeSettingsWire {
                    open: false,
                    filtering: false,
                },
                smoker: RecipeBookTypeSettingsWire {
                    open: true,
                    filtering: true,
                },
            }),
            ClientboundMultiplayer::ResetScore {
                owner: "Steve".to_owned(),
                objective_name: Some("kills".to_owned()),
            },
            ClientboundMultiplayer::ResourcePackPop {
                id: Some([0x22; 16]),
            },
            ClientboundMultiplayer::ResourcePackPush {
                id: [0x33; 16],
                url: "https://example.invalid/pack.zip".to_owned(),
                hash: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                required: true,
                prompt: Some(NbtTextComponent::literal("Accept resource pack")),
            },
            ClientboundMultiplayer::PostEffects {
                post_effects: vec!["minecraft:creeper".to_owned()],
            },
            ClientboundMultiplayer::SelectAdvancementsTab {
                tab: Some("minecraft:story/root".to_owned()),
            },
            ClientboundMultiplayer::ServerData {
                motd: NbtTextComponent::literal("Ironleaf 26.3"),
                icon_bytes: Some(vec![0x89, 0x50, 0x4e, 0x47]),
            },
            ClientboundMultiplayer::SetActionBarText {
                text: NbtTextComponent::literal("Action"),
            },
            ClientboundMultiplayer::SetBorderCenter {
                new_center_x: 10.0,
                new_center_z: -20.0,
            },
            ClientboundMultiplayer::SetBorderLerpSize {
                old_size: 100.0,
                new_size: 500.0,
                lerp_time: 1000,
            },
            ClientboundMultiplayer::SetBorderSize { size: 500.0 },
            ClientboundMultiplayer::SetBorderWarningDelay { warning_delay: 15 },
            ClientboundMultiplayer::SetBorderWarningDistance { warning_blocks: 5 },
            ClientboundMultiplayer::SetCamera { camera_id: 42 },
            ClientboundMultiplayer::SetChunkCacheCenter { x: 0, z: 0 },
            ClientboundMultiplayer::SetChunkCacheRadius { radius: 10 },
            ClientboundMultiplayer::SetCursorItem {
                contents: slot_stack.clone(),
            },
            ClientboundMultiplayer::SetDisplayObjective {
                slot: 1,
                objective_name: "kills".to_owned(),
            },
            ClientboundMultiplayer::SetEntityLink {
                source_id: 10,
                dest_id: 20,
            },
            ClientboundMultiplayer::SetHeldSlot { slot: 3 },
            ClientboundMultiplayer::SetObjective {
                objective_name: "kills".to_owned(),
                operation: ObjectiveOperationWire::Add {
                    display_name: NbtTextComponent::literal("Kills"),
                    render_type: ObjectiveRenderTypeWire::Integer,
                    number_format: Some(NumberFormatWire::Fixed(NbtTextComponent::literal("*"))),
                },
            },
            ClientboundMultiplayer::SetPlayerInventory {
                slot: 0,
                contents: slot_stack,
            },
            ClientboundMultiplayer::SetPlayerTeam {
                name: "blue".to_owned(),
                operation: TeamOperationWire::Add {
                    parameters: TeamParametersWire {
                        display_name: NbtTextComponent::literal("Blue"),
                        player_prefix: NbtTextComponent::literal("[B] "),
                        player_suffix: NbtTextComponent::literal(""),
                        name_tag_visibility: TeamVisibilityWire::Always,
                        collision_rule: TeamCollisionRuleWire::PushOtherTeams,
                        color: Some(9),
                        options: 1,
                    },
                    players: vec!["Steve".to_owned()],
                },
            },
            ClientboundMultiplayer::SetScore {
                owner: "Steve".to_owned(),
                objective_name: "kills".to_owned(),
                score: 7,
                display: None,
                number_format: Some(NumberFormatWire::Blank),
            },
            ClientboundMultiplayer::SetSimulationDistance {
                simulation_distance: 8,
            },
            ClientboundMultiplayer::SetSubtitleText {
                text: NbtTextComponent::literal("Sub"),
            },
            ClientboundMultiplayer::SetTitleText {
                text: NbtTextComponent::literal("Title"),
            },
            ClientboundMultiplayer::SetTitlesAnimation {
                fade_in: 10,
                stay: 70,
                fade_out: 20,
            },
            ClientboundMultiplayer::SoundEntity {
                sound: SoundHolder::Reference(15),
                source: SoundSource::Players,
                entity_id: 42,
                volume: 1.0,
                pitch: 1.0,
                seed: 7,
            },
            ClientboundMultiplayer::StartConfiguration,
            ClientboundMultiplayer::StopSound {
                source: Some(SoundSource::Music),
                name: Some("minecraft:music.game".to_owned()),
            },
            ClientboundMultiplayer::StoreCookie {
                key: "ironleaf:token".to_owned(),
                payload: vec![1, 2, 3],
            },
            ClientboundMultiplayer::TabList {
                header: NbtTextComponent::literal("Header"),
                footer: NbtTextComponent::literal("Footer"),
            },
            ClientboundMultiplayer::TagQuery {
                transaction_id: 4,
                tag: Some(compound_nbt.clone()),
            },
            ClientboundMultiplayer::TeleportEntity {
                entity_id: 55,
                change: pmr,
                relatives: 0,
                on_ground: true,
            },
            ClientboundMultiplayer::TestInstanceBlockStatus {
                status: NbtTextComponent::literal("Passed"),
                size: Some([5, 5, 5]),
            },
            ClientboundMultiplayer::TickingState {
                tick_rate: 20.0,
                is_frozen: false,
            },
            ClientboundMultiplayer::TickingStep { tick_steps: 1 },
            ClientboundMultiplayer::Transfer {
                host: "play.example.invalid".to_owned(),
                port: 25565,
            },
            ClientboundMultiplayer::UpdateAdvancements {
                should_reset: false,
                added: vec![PositionedAdvancementWire {
                    id: "minecraft:story/root".to_owned(),
                    value: AdvancementWire {
                        parent: None,
                        display: Some(AdvancementDisplayInfoWire {
                            title: NbtTextComponent::literal("Minecraft"),
                            description: NbtTextComponent::literal("The Heart"),
                            icon: icon_stack,
                            frame: AdvancementTypeWire::Task,
                            flags: 1 | 2,
                            background: Some(
                                "minecraft:textures/gui/advancements/stone.png".to_owned(),
                            ),
                        }),
                        requirements: vec![vec!["crafting_table".to_owned()]],
                        sends_telemetry_event: false,
                    },
                    x: 1.0,
                    y: 2.0,
                }],
                removed: vec!["minecraft:story/old".to_owned()],
                progress: vec![(
                    "minecraft:story/root".to_owned(),
                    vec![("crafting_table".to_owned(), Some(1700000000))],
                )],
                show_advancements: true,
            },
            ClientboundMultiplayer::UpdateAttributes {
                entity_id: 42,
                attributes: vec![AttributeSnapshotWire {
                    attribute_id: 16,
                    base: 20.0,
                    modifiers: vec![AttributeModifierWire {
                        id: "minecraft:base".to_owned(),
                        amount: 4.0,
                        operation: 0,
                    }],
                }],
            },
            ClientboundMultiplayer::UpdateTags {
                registries: vec![(
                    "minecraft:block".to_owned(),
                    vec![("minecraft:logs".to_owned(), vec![10, 11, 12])],
                )],
            },
            ClientboundMultiplayer::ProjectilePower {
                entity_id: 120,
                acceleration_power: 0.1,
            },
            ClientboundMultiplayer::CustomReportDetails {
                details: vec![("build".to_owned(), "alpha-26.3".to_owned())],
            },
            ClientboundMultiplayer::ServerLinks {
                links: vec![
                    ServerLinkEntryWire {
                        kind: ServerLinkKindWire::BuiltIn(0),
                        link: "https://example.invalid/bug".to_owned(),
                    },
                    ServerLinkEntryWire {
                        kind: ServerLinkKindWire::Custom(NbtTextComponent::literal("Docs")),
                        link: "https://example.invalid/docs".to_owned(),
                    },
                ],
            },
            ClientboundMultiplayer::Waypoint {
                operation: TrackedWaypointOperationWire::Track,
                waypoint: TrackedWaypointWire {
                    identifier: TrackedWaypointIdWire::Uuid([0x44; 16]),
                    icon: WaypointIconWire {
                        style: "minecraft:default".to_owned(),
                        color: Some([255, 128, 0]),
                    },
                    kind: TrackedWaypointKindWire::Vec3i([100, 64, -200]),
                },
            },
            ClientboundMultiplayer::ClearDialog,
            ClientboundMultiplayer::ShowDialog {
                dialog: DialogHolderWire::DirectNbt(compound_nbt),
            },
        ];

        assert_eq!(packets.len(), 97);
        for pkt in &packets {
            let bytes = encode_clientbound(pkt)?;
            let decoded = decode_clientbound(pkt.id(), &bytes)?;
            assert_eq!(pkt, &decoded);
        }

        let dialog_ref = ClientboundMultiplayer::ShowDialog {
            dialog: DialogHolderWire::Reference(3),
        };
        let ref_bytes = encode_clientbound(&dialog_ref)?;
        assert_eq!(
            decode_clientbound(CLIENTBOUND_SHOW_DIALOG_ID, &ref_bytes)?,
            dialog_ref
        );

        let tag_none = ClientboundMultiplayer::TagQuery {
            transaction_id: 9,
            tag: None,
        };
        assert_eq!(
            decode_clientbound(CLIENTBOUND_TAG_QUERY_ID, &encode_clientbound(&tag_none)?)?,
            tag_none
        );

        let existing_ids: Vec<i32> = vec![
            CLIENTBOUND_ADD_ENTITY_ID,
            CLIENTBOUND_ANIMATE_ID,
            CLIENTBOUND_BLOCK_DESTRUCTION_ID,
            CLIENTBOUND_BLOCK_ENTITY_DATA_ID,
            CLIENTBOUND_BLOCK_EVENT_ID,
            CLIENTBOUND_BLOCK_UPDATE_ID,
            CLIENTBOUND_BOSS_EVENT_ID,
            CLIENTBOUND_CONTAINER_CLOSE_ID,
            CLIENTBOUND_CONTAINER_SET_CONTENT_ID,
            CLIENTBOUND_CONTAINER_SET_DATA_ID,
            CLIENTBOUND_CONTAINER_SET_SLOT_ID,
            CLIENTBOUND_DAMAGE_EVENT_ID,
            CLIENTBOUND_ENTITY_EVENT_ID,
            CLIENTBOUND_ENTITY_POSITION_SYNC_ID,
            CLIENTBOUND_EXPLODE_ID,
            CLIENTBOUND_GAME_EVENT_ID,
            CLIENTBOUND_HURT_ANIMATION_ID,
            CLIENTBOUND_LEVEL_EVENT_ID,
            CLIENTBOUND_LEVEL_PARTICLES_ID,
            CLIENTBOUND_LIGHT_UPDATE_ID,
            CLIENTBOUND_MERCHANT_OFFERS_ID,
            CLIENTBOUND_MOVE_ENTITY_POS_ID,
            CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID,
            CLIENTBOUND_MOVE_ENTITY_ROT_ID,
            CLIENTBOUND_MOVE_VEHICLE_ID,
            CLIENTBOUND_OPEN_SCREEN_ID,
            CLIENTBOUND_PLAYER_INFO_REMOVE_ID,
            CLIENTBOUND_PLAYER_INFO_UPDATE_ID,
            CLIENTBOUND_REMOVE_ENTITIES_ID,
            CLIENTBOUND_REMOVE_MOB_EFFECT_ID,
            CLIENTBOUND_RESPAWN_ID,
            CLIENTBOUND_ROTATE_HEAD_ID,
            CLIENTBOUND_SECTION_BLOCKS_UPDATE_ID,
            CLIENTBOUND_SET_DEFAULT_SPAWN_POSITION_ID,
            CLIENTBOUND_SET_ENTITY_DATA_ID,
            CLIENTBOUND_SET_ENTITY_MOTION_ID,
            CLIENTBOUND_SET_EQUIPMENT_ID,
            CLIENTBOUND_SET_EXPERIENCE_ID,
            CLIENTBOUND_SET_HEALTH_ID,
            CLIENTBOUND_SET_PASSENGERS_ID,
            CLIENTBOUND_SET_TIME_ID,
            CLIENTBOUND_SOUND_ID,
            CLIENTBOUND_SWING_ANIMATION_ID,
            CLIENTBOUND_SYSTEM_CHAT_ID,
            CLIENTBOUND_TAKE_ITEM_ENTITY_ID,
            CLIENTBOUND_UPDATE_MOB_EFFECT_ID,
            CLIENTBOUND_UPDATE_RECIPES_ID,
        ];
        let mut seen = [false; 144];
        for id in existing_ids
            .into_iter()
            .chain(packets.iter().map(ClientboundMultiplayer::id))
        {
            assert!((0..=0x8f).contains(&id), "CB id out of range: {id}");
            assert!(!seen[id as usize], "duplicate CB id: {id:#x}");
            seen[id as usize] = true;
        }
        assert!(
            seen.into_iter().all(|flag| flag),
            "missing CB Play id in 0x00..=0x8f"
        );
        assert!(matches!(
            decode_clientbound(0x90, &[]),
            Err(MultiplayerPacketError::UnknownPacketId(0x90))
        ));
        Ok(())
    }

    #[test]
    fn all_remaining_serverbound_play_packets_roundtrip() -> Result<(), MultiplayerPacketError> {
        let compound_nbt = vec![0x0a, 0x00];
        let packets = vec![
            ServerboundMultiplayer::AcceptTeleportation {
                id: 1,
                x: 10.5,
                y: 64.0,
                z: -3.5,
                y_rot: 90.0,
                x_rot: 15.0,
            },
            ServerboundMultiplayer::BlockEntityTagQuery {
                transaction_id: 2,
                pos: [1, 65, 2],
            },
            ServerboundMultiplayer::BundleItemSelected {
                slot_id: 36,
                selected_item_index: 2,
            },
            ServerboundMultiplayer::ChangeDifficulty {
                difficulty: DifficultyWire::Hard,
            },
            ServerboundMultiplayer::ChangeGameMode {
                mode: GameModeWire::Creative,
            },
            ServerboundMultiplayer::ChatAck { offset: 3 },
            ServerboundMultiplayer::ChatCommandSigned {
                command: "tell Steve hi".to_owned(),
                timestamp_ms: 1700000000,
                salt: 42,
                argument_signatures: vec![("message".to_owned(), Box::new([0x5a; 256]))],
                last_seen_offset: 1,
                last_seen_acknowledged: [1, 0, 0],
                last_seen_checksum: 7,
            },
            ServerboundMultiplayer::ChatSessionUpdate {
                session_id: [0x99; 16],
                expires_at_ms: 1800000000,
                public_key: vec![0x30, 0x81, 0x9f],
                key_signature: vec![0xaa, 0xbb, 0xcc],
            },
            ServerboundMultiplayer::ChunkBatchReceived {
                desired_chunks_per_tick: 12.5,
            },
            ServerboundMultiplayer::ClientTickEnd,
            ServerboundMultiplayer::ClientInformation {
                language: "en_us".to_owned(),
                view_distance: 12,
                chat_visibility: ChatVisibilityWire::Full,
                chat_colors: true,
                model_customisation: 0x7f,
                main_hand: HumanoidArm::Right,
                text_filtering: false,
                allows_listing: true,
                particle_status: ParticleStatusWire::All,
            },
            ServerboundMultiplayer::CommandSuggestion {
                id: 8,
                command: "/give ".to_owned(),
            },
            ServerboundMultiplayer::ConfigurationAcknowledged,
            ServerboundMultiplayer::ContainerSlotStateChanged {
                slot_id: 0,
                container_id: 3,
                new_state: true,
            },
            ServerboundMultiplayer::CookieResponse {
                key: "ironleaf:session".to_owned(),
                payload: Some(vec![4, 5, 6]),
            },
            ServerboundMultiplayer::CustomPayload {
                channel: "minecraft:brand".to_owned(),
                data: vec![7, b'v', b'a', b'n', b'i', b'l', b'l', b'a'],
            },
            ServerboundMultiplayer::DebugSubscriptionRequest {
                subscription_ids: vec![1, 4, 14],
            },
            ServerboundMultiplayer::EditBook {
                slot: 0,
                pages: vec!["Page 1".to_owned(), "Page 2".to_owned()],
                title: Some("Notes".to_owned()),
            },
            ServerboundMultiplayer::EntityTagQuery {
                transaction_id: 9,
                entity_id: 42,
            },
            ServerboundMultiplayer::JigsawGenerate {
                pos: [10, 64, 10],
                levels: 3,
                keep_jigsaws: true,
            },
            ServerboundMultiplayer::KeepAlive { id: 987654321 },
            ServerboundMultiplayer::LockDifficulty { locked: true },
            ServerboundMultiplayer::MovePlayerPos {
                x: 1.0,
                y: 64.0,
                z: 2.0,
                on_ground: true,
                horizontal_collision: false,
            },
            ServerboundMultiplayer::MovePlayerPosRot {
                x: 1.0,
                y: 64.0,
                z: 2.0,
                y_rot: 45.0,
                x_rot: 10.0,
                on_ground: false,
                horizontal_collision: true,
            },
            ServerboundMultiplayer::MovePlayerRot {
                y_rot: -90.0,
                x_rot: 0.0,
                on_ground: true,
                horizontal_collision: false,
            },
            ServerboundMultiplayer::MovePlayerStatusOnly {
                on_ground: true,
                horizontal_collision: false,
            },
            ServerboundMultiplayer::PickItemFromBlock {
                pos: [3, 64, -2],
                include_data: true,
            },
            ServerboundMultiplayer::PickItemFromEntity {
                entity_id: 77,
                include_data: false,
            },
            ServerboundMultiplayer::PingRequest { time: 123456 },
            ServerboundMultiplayer::PlayerAbilities { flying: true },
            ServerboundMultiplayer::PlayerAction {
                action: 8,
                pos: [0, 64, 0],
                direction: Direction::North,
                sequence: 4,
            },
            ServerboundMultiplayer::PlayerLoaded,
            ServerboundMultiplayer::Pong { id: 9001 },
            ServerboundMultiplayer::RecipeBookChangeSettings {
                book_type: RecipeBookTypeWire::Crafting,
                open: true,
                filtering: false,
            },
            ServerboundMultiplayer::RecipeBookSeenRecipe { recipe_id: 42 },
            ServerboundMultiplayer::ResourcePack {
                id: [0x55; 16],
                action: ResourcePackResultWire::SuccessfullyLoaded,
            },
            ServerboundMultiplayer::SeenAdvancements {
                tab: Some("minecraft:story/root".to_owned()),
            },
            ServerboundMultiplayer::SetBeacon {
                primary_effect_id: Some(1),
                secondary_effect_id: Some(10),
            },
            ServerboundMultiplayer::SetCommandBlock {
                pos: [5, 70, 5],
                command: "say ok".to_owned(),
                mode: CommandBlockModeWire::Auto,
                track_output: true,
                conditional: false,
                automatic: true,
            },
            ServerboundMultiplayer::SetCommandMinecart {
                entity_id: 14,
                command: "say cart".to_owned(),
                track_output: true,
            },
            ServerboundMultiplayer::SetCreativeModeSlot {
                slot: 36,
                item: Some(UntrustedSlotStackWire {
                    item_id: 42,
                    count: 16,
                    added_components: vec![(1, vec![0x05])],
                    removed_components: vec![2],
                }),
            },
            ServerboundMultiplayer::SetGameRule {
                entries: vec![("minecraft:keep_inventory".to_owned(), "true".to_owned())],
            },
            ServerboundMultiplayer::SetJigsawBlock {
                pos: [0, 64, 0],
                name: "minecraft:top".to_owned(),
                target: "minecraft:bottom".to_owned(),
                pool: "minecraft:village".to_owned(),
                final_state: "minecraft:air".to_owned(),
                joint: JigsawJointTypeWire::Aligned,
                selection_priority: 1,
                placement_priority: 2,
            },
            ServerboundMultiplayer::SetStructureBlock {
                pos: [0, 64, 0],
                update_type: StructureUpdateTypeWire::SaveArea,
                mode: StructureModeWire::Save,
                name: "house".to_owned(),
                offset: [-2, 1, 3],
                size: [8, 6, 8],
                mirror: StructureMirrorWire::None,
                rotation: StructureRotationWire::Clockwise90,
                data: "meta".to_owned(),
                integrity: 1.0,
                seed: 42,
                ignore_entities: true,
                show_air: false,
                show_bounding_box: true,
                strict: false,
            },
            ServerboundMultiplayer::SetTestBlock {
                pos: [1, 64, 1],
                mode: TestBlockModeWire::Start,
                message: "begin".to_owned(),
            },
            ServerboundMultiplayer::SignUpdate {
                pos: [2, 65, -4],
                lines: [
                    "Line 1".to_owned(),
                    "Line 2".to_owned(),
                    "".to_owned(),
                    "Line 4".to_owned(),
                ],
                slot: SignTextSlotWire::Front,
            },
            ServerboundMultiplayer::SpectatorAction {
                spectate_entity_id: Some(15),
            },
            ServerboundMultiplayer::TeleportToEntity { uuid: [0x77; 16] },
            ServerboundMultiplayer::TestInstanceBlockAction {
                pos: [9, 64, 9],
                action: TestInstanceBlockActionWire::Run,
                data: TestInstanceDataWire {
                    test: Some("minecraft:example".to_owned()),
                    size: [5, 5, 5],
                    rotation: StructureRotationWire::None,
                    ignore_entities: false,
                    status: TestInstanceStatusWire::Running,
                    error_message: None,
                },
            },
            ServerboundMultiplayer::CustomClickAction {
                id: "ironleaf:button".to_owned(),
                payload: Some(compound_nbt),
            },
        ];

        assert_eq!(packets.len(), 50);
        for pkt in &packets {
            let bytes = encode_serverbound(pkt)?;
            let decoded = decode_serverbound(pkt.id(), &bytes)?;
            assert_eq!(pkt, &decoded);
        }

        let closed_adv = ServerboundMultiplayer::SeenAdvancements { tab: None };
        assert_eq!(
            decode_serverbound(
                SERVERBOUND_SEEN_ADVANCEMENTS_ID,
                &encode_serverbound(&closed_adv)?
            )?,
            closed_adv
        );
        let click_empty = ServerboundMultiplayer::CustomClickAction {
            id: "ironleaf:none".to_owned(),
            payload: None,
        };
        assert_eq!(
            decode_serverbound(
                SERVERBOUND_CUSTOM_CLICK_ACTION_ID,
                &encode_serverbound(&click_empty)?
            )?,
            click_empty
        );

        let existing_ids: Vec<i32> = vec![
            SERVERBOUND_ATTACK_ID,
            SERVERBOUND_CHAT_COMMAND_ID,
            SERVERBOUND_CHAT_ID,
            SERVERBOUND_CLIENT_COMMAND_ID,
            SERVERBOUND_CONTAINER_BUTTON_CLICK_ID,
            SERVERBOUND_CONTAINER_CLICK_ID,
            SERVERBOUND_CONTAINER_CLOSE_ID,
            SERVERBOUND_INTERACT_ID,
            SERVERBOUND_MOVE_VEHICLE_ID,
            SERVERBOUND_PADDLE_BOAT_ID,
            SERVERBOUND_PLACE_RECIPE_ID,
            SERVERBOUND_PLAYER_COMMAND_ID,
            SERVERBOUND_PLAYER_INPUT_ID,
            SERVERBOUND_SWING_ID,
            SERVERBOUND_RENAME_ITEM_ID,
            SERVERBOUND_SELECT_TRADE_ID,
            SERVERBOUND_SET_CARRIED_ITEM_ID,
            SERVERBOUND_USE_ITEM_ON_ID,
            SERVERBOUND_USE_ITEM_ID,
        ];
        let mut seen = [false; 69];
        for id in existing_ids
            .into_iter()
            .chain(packets.iter().map(ServerboundMultiplayer::id))
        {
            assert!((0..=0x44).contains(&id), "SB id out of range: {id}");
            assert!(!seen[id as usize], "duplicate SB id: {id:#x}");
            seen[id as usize] = true;
        }
        assert!(
            seen.into_iter().all(|flag| flag),
            "missing SB Play id in 0x00..=0x44"
        );
        assert!(matches!(
            decode_serverbound(0x45, &[]),
            Err(MultiplayerPacketError::UnknownPacketId(0x45))
        ));
        Ok(())
    }

    #[test]
    fn nbt_text_component_mutf8_roundtrips_nul_and_astral_emoji()
    -> Result<(), MultiplayerPacketError> {
        let text = "\u{0000}\u{1f600}";
        let mut wire = Vec::new();
        encode_nbt_component(&mut wire, &NbtTextComponent::Plain(text.to_owned()))?;
        assert_eq!(
            wire,
            [
                0x08, 0x00, 0x08, 0xc0, 0x80, 0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80
            ]
        );
        let mut reader = Reader::new(&wire);
        assert_eq!(
            decode_nbt_component(&mut reader)?,
            NbtTextComponent::Plain(text.to_owned())
        );
        assert!(reader.remaining().is_empty());

        let chat = ClientboundMultiplayer::SystemChat {
            content: NbtTextComponent::translate_with(
                "chat.type.text",
                vec![
                    TextTranslationArg::String(text.to_owned()),
                    TextTranslationArg::Component(NbtTextComponent::Compound {
                        text: text.to_owned(),
                        color: Some("gold".to_owned()),
                        bold: Some(true),
                    }),
                ],
            ),
            overlay: false,
        };
        let bytes = encode_clientbound(&chat)?;
        assert_eq!(
            decode_clientbound(CLIENTBOUND_SYSTEM_CHAT_ID, &bytes)?,
            chat
        );
        Ok(())
    }

    #[test]
    fn nbt_text_component_five_extra_content_types_roundtrip() -> Result<(), MultiplayerPacketError>
    {
        let keybind = NbtTextComponent::keybind("key.jump");
        let score = NbtTextComponent::score("@p", "deaths");
        let selector = NbtTextComponent::selector("@a", Some(NbtTextComponent::literal(", ")));
        let nbt_block = NbtTextComponent::nbt(TextNbtContents {
            path: "CustomName".to_owned(),
            interpret: true,
            plain: false,
            separator: Some(Box::new(NbtTextComponent::literal(" | "))),
            source: TextNbtSource::Block("~ ~1 ~".to_owned()),
        });
        let nbt_entity = NbtTextComponent::nbt(TextNbtContents {
            path: "Health".to_owned(),
            interpret: false,
            plain: true,
            separator: None,
            source: TextNbtSource::Entity("@s".to_owned()),
        });
        let nbt_storage = NbtTextComponent::nbt(TextNbtContents {
            path: "state".to_owned(),
            interpret: false,
            plain: false,
            separator: None,
            source: TextNbtSource::Storage("minecraft:temp".to_owned()),
        });
        let object_atlas = NbtTextComponent::object(
            TextObjectInfo::Atlas {
                atlas: Some("minecraft:blocks".to_owned()),
                sprite: "minecraft:block/stone".to_owned(),
            },
            Some(NbtTextComponent::literal("[stone]")),
        );
        let object_player_name = NbtTextComponent::object(
            TextObjectInfo::Player {
                player: TextObjectPlayer::Name("Steve".to_owned()),
                hat: Some(true),
            },
            None,
        );
        let object_player_profile = NbtTextComponent::object(
            TextObjectInfo::Player {
                player: TextObjectPlayer::Profile {
                    name: Some("Alex".to_owned()),
                    id: Some([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]),
                    properties: vec![TextObjectProperty {
                        name: "textures".to_owned(),
                        value: "e30=".to_owned(),
                        signature: Some("sig".to_owned()),
                    }],
                    texture: Some("minecraft:entity/player/slim/alex".to_owned()),
                    cape: None,
                    elytra: None,
                    model: Some("slim".to_owned()),
                },
                hat: Some(false),
            },
            Some(NbtTextComponent::literal("[Alex]")),
        );

        for comp in [
            keybind,
            score,
            selector,
            nbt_block,
            nbt_entity,
            nbt_storage,
            object_atlas,
            object_player_name,
            object_player_profile,
        ] {
            let pkt = ClientboundMultiplayer::SystemChat {
                content: comp,
                overlay: false,
            };
            let bytes = encode_clientbound(&pkt)?;
            assert_eq!(decode_clientbound(CLIENTBOUND_SYSTEM_CHAT_ID, &bytes)?, pkt);
        }
        Ok(())
    }

    #[test]
    fn stepped_position_vec_delta_set_time_clocks_and_show_dialog_compound()
    -> Result<(), MultiplayerPacketError> {
        let stepped_sync = ClientboundMultiplayer::EntityPositionSyncStepped {
            entity_id: 7,
            steps: vec![
                PositionStepWire {
                    position: [1.0, 64.0, -2.0],
                    tick_offset: 1,
                },
                PositionStepWire {
                    position: [2.5, 65.0, -1.5],
                    tick_offset: 3,
                },
            ],
            yaw: 90.0,
            pitch: -15.0,
            on_ground: true,
        };
        let sync_bytes = encode_clientbound(&stepped_sync)?;
        assert_eq!(
            decode_clientbound(CLIENTBOUND_ENTITY_POSITION_SYNC_ID, &sync_bytes)?,
            stepped_sync
        );

        let stepped_pos = ClientboundMultiplayer::MoveEntityPosStepped {
            entity_id: 9,
            steps: vec![
                VecDeltaStepWire {
                    delta: [100, -50, 25],
                    ticks: 1,
                },
                VecDeltaStepWire {
                    delta: [200, 0, -25],
                    ticks: 2,
                },
            ],
            on_ground: false,
        };
        let pos_bytes = encode_clientbound(&stepped_pos)?;
        assert_eq!(
            decode_clientbound(CLIENTBOUND_MOVE_ENTITY_POS_ID, &pos_bytes)?,
            stepped_pos
        );

        let stepped_pos_rot = ClientboundMultiplayer::MoveEntityPosRotStepped {
            entity_id: 11,
            steps: vec![VecDeltaStepWire {
                delta: [-16, 32, 64],
                ticks: 2,
            }],
            yaw: 45.0,
            pitch: 11.25,
            on_ground: true,
        };
        let pos_rot_bytes = encode_clientbound(&stepped_pos_rot)?;
        assert_eq!(
            decode_clientbound(CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID, &pos_rot_bytes)?,
            stepped_pos_rot
        );

        let multi_clock = ClientboundMultiplayer::SetTimeClocks {
            game_time: 12345,
            clock_updates: vec![
                WorldClockUpdate {
                    clock_id: 0,
                    total_ticks: 6000,
                    partial_tick: 0.25,
                    rate: 1.0,
                },
                WorldClockUpdate {
                    clock_id: 1,
                    total_ticks: 900,
                    partial_tick: 0.5,
                    rate: 0.0,
                },
            ],
        };
        let clock_bytes = encode_clientbound(&multi_clock)?;
        assert_eq!(
            decode_clientbound(CLIENTBOUND_SET_TIME_ID, &clock_bytes)?,
            multi_clock
        );

        let empty_clock = ClientboundMultiplayer::SetTimeClocks {
            game_time: 500,
            clock_updates: Vec::new(),
        };
        let empty_bytes = encode_clientbound(&empty_clock)?;
        assert_eq!(
            decode_clientbound(CLIENTBOUND_SET_TIME_ID, &empty_bytes)?,
            empty_clock
        );

        // CB 0x8f ShowDialog must enforce TAG_Compound (0x0a) root.
        let non_compound_dialog = ClientboundMultiplayer::ShowDialog {
            dialog: DialogHolderWire::DirectNbt(vec![0x08, 0x00, 0x02, b'h', b'i']),
        };
        assert!(encode_clientbound(&non_compound_dialog).is_err());
        assert!(
            decode_clientbound(CLIENTBOUND_SHOW_DIALOG_ID, &[0x00, 0x08, 0x00, 0x01, b'x'])
                .is_err()
        );
        Ok(())
    }
}
