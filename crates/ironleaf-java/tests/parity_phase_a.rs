#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ironleaf_java::configuration_exchange::{
    ConfigurationExchange, ExchangeLimits, ExchangePhase, multiplayer_extra_damage_type_id,
    vanilla_banner_pattern_wire_id, vanilla_biome_wire_id, vanilla_dimension_type_wire_id,
    vanilla_enchantment_wire_id, vanilla_trim_pattern_wire_id,
};
use ironleaf_java::configuration_nested::{
    self, ClientboundNested, NbtValue,
    builder::{RegistryEntryInput, RegistryInput, encode_registry_data},
};
use ironleaf_java::gameplay_inventory::{
    ArmorTrimData, BannerPatternLayerData, ContainerContent, DATA_COMPONENT_BANNER_PATTERNS,
    DATA_COMPONENT_CHARGED_PROJECTILES, DATA_COMPONENT_CONTAINER, DATA_COMPONENT_CUSTOM_NAME,
    DATA_COMPONENT_DAMAGE, DATA_COMPONENT_DYED_COLOR, DATA_COMPONENT_ENCHANTMENTS,
    DATA_COMPONENT_LORE, DATA_COMPONENT_POTION_CONTENTS, DATA_COMPONENT_REPAIR_COST,
    DATA_COMPONENT_STORED_ENCHANTMENTS, DATA_COMPONENT_TRIM, HashedItemStack, InventoryLimits,
    InventoryPayload, InventoryStack, ItemDataComponent, MobEffectDetails, MobEffectInstanceWire,
    PotionContentsData, RegistryOrDirect, TextComponentNbt, VanillaContainerContent,
    VanillaContainerSlot, VanillaItemStack, decode_hashed_stack, decode_inventory_payload,
    decode_vanilla_container_content, decode_vanilla_container_slot, decode_vanilla_optional_stack,
    encode_hashed_stack, encode_inventory_payload, encode_vanilla_container_content,
    encode_vanilla_container_slot, encode_vanilla_optional_stack,
};
use ironleaf_java::multiplayer_packets::{
    BlockHitResult, BossEventOperation, CLIENTBOUND_ADD_ENTITY_ID,
    CLIENTBOUND_ADD_TRANSIENT_BLOCK_ID, CLIENTBOUND_ANIMATE_ID, CLIENTBOUND_AWARD_STATS_ID,
    CLIENTBOUND_BLOCK_CHANGED_ACK_ID, CLIENTBOUND_BLOCK_DESTRUCTION_ID,
    CLIENTBOUND_BLOCK_ENTITY_DATA_ID, CLIENTBOUND_BLOCK_EVENT_ID, CLIENTBOUND_BLOCK_UPDATE_ID,
    CLIENTBOUND_BOSS_EVENT_ID, CLIENTBOUND_BUNDLE_ID, CLIENTBOUND_CHANGE_DIFFICULTY_ID,
    CLIENTBOUND_CHUNK_BATCH_FINISHED_ID, CLIENTBOUND_CHUNK_BATCH_START_ID,
    CLIENTBOUND_CHUNKS_BIOMES_ID, CLIENTBOUND_CLEAR_DIALOG_ID, CLIENTBOUND_CLEAR_TITLES_ID,
    CLIENTBOUND_COMMAND_SUGGESTIONS_ID, CLIENTBOUND_COMMANDS_ID, CLIENTBOUND_CONTAINER_CLOSE_ID,
    CLIENTBOUND_CONTAINER_SET_CONTENT_ID, CLIENTBOUND_CONTAINER_SET_DATA_ID,
    CLIENTBOUND_CONTAINER_SET_SLOT_ID, CLIENTBOUND_COOKIE_REQUEST_ID, CLIENTBOUND_COOLDOWN_ID,
    CLIENTBOUND_CUSTOM_CHAT_COMPLETIONS_ID, CLIENTBOUND_CUSTOM_PAYLOAD_ID,
    CLIENTBOUND_CUSTOM_REPORT_DETAILS_ID, CLIENTBOUND_DAMAGE_EVENT_ID,
    CLIENTBOUND_DEBUG_BLOCK_VALUE_ID, CLIENTBOUND_DEBUG_CHUNK_VALUE_ID,
    CLIENTBOUND_DEBUG_ENTITY_VALUE_ID, CLIENTBOUND_DEBUG_EVENT_ID, CLIENTBOUND_DEBUG_SAMPLE_ID,
    CLIENTBOUND_DELETE_CHAT_ID, CLIENTBOUND_DISCONNECT_ID, CLIENTBOUND_DISGUISED_CHAT_ID,
    CLIENTBOUND_ENTITY_EVENT_ID, CLIENTBOUND_ENTITY_POSITION_SYNC_ID, CLIENTBOUND_EXPLODE_ID,
    CLIENTBOUND_FORGET_LEVEL_CHUNK_ID, CLIENTBOUND_GAME_EVENT_ID, CLIENTBOUND_GAME_RULE_VALUES_ID,
    CLIENTBOUND_GAME_TEST_HIGHLIGHT_POS_ID, CLIENTBOUND_HURT_ANIMATION_ID,
    CLIENTBOUND_INITIALIZE_BORDER_ID, CLIENTBOUND_KEEP_ALIVE_ID,
    CLIENTBOUND_LEVEL_CHUNK_WITH_LIGHT_ID, CLIENTBOUND_LEVEL_EVENT_ID,
    CLIENTBOUND_LEVEL_PARTICLES_ID, CLIENTBOUND_LIGHT_UPDATE_ID, CLIENTBOUND_LOGIN_ID,
    CLIENTBOUND_LOW_DISK_SPACE_WARNING_ID, CLIENTBOUND_MAP_ITEM_DATA_ID,
    CLIENTBOUND_MERCHANT_OFFERS_ID, CLIENTBOUND_MOUNT_SCREEN_OPEN_ID,
    CLIENTBOUND_MOVE_ENTITY_POS_ID, CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID,
    CLIENTBOUND_MOVE_ENTITY_ROT_ID, CLIENTBOUND_MOVE_MINECART_ALONG_TRACK_ID,
    CLIENTBOUND_MOVE_VEHICLE_ID, CLIENTBOUND_OPEN_BOOK_ID, CLIENTBOUND_OPEN_SCREEN_ID,
    CLIENTBOUND_OPEN_SIGN_EDITOR_ID, CLIENTBOUND_PING_ID, CLIENTBOUND_PLACE_GHOST_RECIPE_ID,
    CLIENTBOUND_PLAYER_ABILITIES_ID, CLIENTBOUND_PLAYER_CHAT_ID, CLIENTBOUND_PLAYER_COMBAT_END_ID,
    CLIENTBOUND_PLAYER_COMBAT_ENTER_ID, CLIENTBOUND_PLAYER_COMBAT_KILL_ID,
    CLIENTBOUND_PLAYER_INFO_REMOVE_ID, CLIENTBOUND_PLAYER_INFO_UPDATE_ID,
    CLIENTBOUND_PLAYER_LOOK_AT_ID, CLIENTBOUND_PLAYER_POSITION_ID, CLIENTBOUND_PLAYER_ROTATION_ID,
    CLIENTBOUND_PONG_RESPONSE_ID, CLIENTBOUND_POST_EFFECTS_ID, CLIENTBOUND_PROJECTILE_POWER_ID,
    CLIENTBOUND_RECIPE_BOOK_ADD_ID, CLIENTBOUND_RECIPE_BOOK_REMOVE_ID,
    CLIENTBOUND_RECIPE_BOOK_SETTINGS_ID, CLIENTBOUND_REMOVE_ENTITIES_ID,
    CLIENTBOUND_REMOVE_MOB_EFFECT_ID, CLIENTBOUND_RESET_SCORE_ID, CLIENTBOUND_RESOURCE_PACK_POP_ID,
    CLIENTBOUND_RESOURCE_PACK_PUSH_ID, CLIENTBOUND_RESPAWN_ID, CLIENTBOUND_ROTATE_HEAD_ID,
    CLIENTBOUND_SECTION_BLOCKS_UPDATE_ID, CLIENTBOUND_SELECT_ADVANCEMENTS_TAB_ID,
    CLIENTBOUND_SERVER_DATA_ID, CLIENTBOUND_SERVER_LINKS_ID, CLIENTBOUND_SET_ACTION_BAR_TEXT_ID,
    CLIENTBOUND_SET_BORDER_CENTER_ID, CLIENTBOUND_SET_BORDER_LERP_SIZE_ID,
    CLIENTBOUND_SET_BORDER_SIZE_ID, CLIENTBOUND_SET_BORDER_WARNING_DELAY_ID,
    CLIENTBOUND_SET_BORDER_WARNING_DISTANCE_ID, CLIENTBOUND_SET_CAMERA_ID,
    CLIENTBOUND_SET_CHUNK_CACHE_CENTER_ID, CLIENTBOUND_SET_CHUNK_CACHE_RADIUS_ID,
    CLIENTBOUND_SET_CURSOR_ITEM_ID, CLIENTBOUND_SET_DEFAULT_SPAWN_POSITION_ID,
    CLIENTBOUND_SET_DISPLAY_OBJECTIVE_ID, CLIENTBOUND_SET_ENTITY_DATA_ID,
    CLIENTBOUND_SET_ENTITY_LINK_ID, CLIENTBOUND_SET_ENTITY_MOTION_ID, CLIENTBOUND_SET_EQUIPMENT_ID,
    CLIENTBOUND_SET_EXPERIENCE_ID, CLIENTBOUND_SET_HEALTH_ID, CLIENTBOUND_SET_HELD_SLOT_ID,
    CLIENTBOUND_SET_OBJECTIVE_ID, CLIENTBOUND_SET_PASSENGERS_ID,
    CLIENTBOUND_SET_PLAYER_INVENTORY_ID, CLIENTBOUND_SET_PLAYER_TEAM_ID, CLIENTBOUND_SET_SCORE_ID,
    CLIENTBOUND_SET_SIMULATION_DISTANCE_ID, CLIENTBOUND_SET_SUBTITLE_TEXT_ID,
    CLIENTBOUND_SET_TIME_ID, CLIENTBOUND_SET_TITLE_TEXT_ID, CLIENTBOUND_SET_TITLES_ANIMATION_ID,
    CLIENTBOUND_SHOW_DIALOG_ID, CLIENTBOUND_SOUND_ENTITY_ID, CLIENTBOUND_SOUND_ID,
    CLIENTBOUND_START_CONFIGURATION_ID, CLIENTBOUND_STOP_SOUND_ID, CLIENTBOUND_STORE_COOKIE_ID,
    CLIENTBOUND_SWING_ANIMATION_ID, CLIENTBOUND_SYSTEM_CHAT_ID, CLIENTBOUND_TAB_LIST_ID,
    CLIENTBOUND_TAG_QUERY_ID, CLIENTBOUND_TAKE_ITEM_ENTITY_ID, CLIENTBOUND_TELEPORT_ENTITY_ID,
    CLIENTBOUND_TEST_INSTANCE_BLOCK_STATUS_ID, CLIENTBOUND_TICKING_STATE_ID,
    CLIENTBOUND_TICKING_STEP_ID, CLIENTBOUND_TRANSFER_ID, CLIENTBOUND_UPDATE_ADVANCEMENTS_ID,
    CLIENTBOUND_UPDATE_ATTRIBUTES_ID, CLIENTBOUND_UPDATE_MOB_EFFECT_ID,
    CLIENTBOUND_UPDATE_RECIPES_ID, CLIENTBOUND_UPDATE_TAGS_ID, CLIENTBOUND_WAYPOINT_ID,
    ClientboundMultiplayer, Direction, EntityDataEntry, EntityDataValue, EntityPose,
    ExplosionParticleEntry, Hand, HolderSetWire, MerchantItemCost, MerchantOfferWire,
    MultiplayerPacketError, NbtTextComponent, ParticleData, ParticleRandomization,
    PlayerCommandAction, PlayerInputFlags, RespawnInfo, SERVERBOUND_ACCEPT_TELEPORTATION_ID,
    SERVERBOUND_ATTACK_ID, SERVERBOUND_BLOCK_ENTITY_TAG_QUERY_ID,
    SERVERBOUND_BUNDLE_ITEM_SELECTED_ID, SERVERBOUND_CHANGE_DIFFICULTY_ID,
    SERVERBOUND_CHANGE_GAME_MODE_ID, SERVERBOUND_CHAT_ACK_ID, SERVERBOUND_CHAT_COMMAND_ID,
    SERVERBOUND_CHAT_COMMAND_SIGNED_ID, SERVERBOUND_CHAT_ID, SERVERBOUND_CHAT_SESSION_UPDATE_ID,
    SERVERBOUND_CHUNK_BATCH_RECEIVED_ID, SERVERBOUND_CLIENT_COMMAND_ID,
    SERVERBOUND_CLIENT_INFORMATION_ID, SERVERBOUND_CLIENT_TICK_END_ID,
    SERVERBOUND_COMMAND_SUGGESTION_ID, SERVERBOUND_CONFIGURATION_ACKNOWLEDGED_ID,
    SERVERBOUND_CONTAINER_BUTTON_CLICK_ID, SERVERBOUND_CONTAINER_CLICK_ID,
    SERVERBOUND_CONTAINER_CLOSE_ID, SERVERBOUND_CONTAINER_SLOT_STATE_CHANGED_ID,
    SERVERBOUND_COOKIE_RESPONSE_ID, SERVERBOUND_CUSTOM_CLICK_ACTION_ID,
    SERVERBOUND_CUSTOM_PAYLOAD_ID, SERVERBOUND_DEBUG_SUBSCRIPTION_REQUEST_ID,
    SERVERBOUND_EDIT_BOOK_ID, SERVERBOUND_ENTITY_TAG_QUERY_ID, SERVERBOUND_INTERACT_ID,
    SERVERBOUND_JIGSAW_GENERATE_ID, SERVERBOUND_KEEP_ALIVE_ID, SERVERBOUND_LOCK_DIFFICULTY_ID,
    SERVERBOUND_MOVE_PLAYER_POS_ID, SERVERBOUND_MOVE_PLAYER_POS_ROT_ID,
    SERVERBOUND_MOVE_PLAYER_ROT_ID, SERVERBOUND_MOVE_PLAYER_STATUS_ONLY_ID,
    SERVERBOUND_MOVE_VEHICLE_ID, SERVERBOUND_PADDLE_BOAT_ID, SERVERBOUND_PICK_ITEM_FROM_BLOCK_ID,
    SERVERBOUND_PICK_ITEM_FROM_ENTITY_ID, SERVERBOUND_PING_REQUEST_ID, SERVERBOUND_PLACE_RECIPE_ID,
    SERVERBOUND_PLAYER_ABILITIES_ID, SERVERBOUND_PLAYER_ACTION_ID, SERVERBOUND_PLAYER_COMMAND_ID,
    SERVERBOUND_PLAYER_INPUT_ID, SERVERBOUND_PLAYER_LOADED_ID, SERVERBOUND_PONG_ID,
    SERVERBOUND_RECIPE_BOOK_CHANGE_SETTINGS_ID, SERVERBOUND_RECIPE_BOOK_SEEN_RECIPE_ID,
    SERVERBOUND_RENAME_ITEM_ID, SERVERBOUND_RESOURCE_PACK_ID, SERVERBOUND_SEEN_ADVANCEMENTS_ID,
    SERVERBOUND_SELECT_TRADE_ID, SERVERBOUND_SET_BEACON_ID, SERVERBOUND_SET_CARRIED_ITEM_ID,
    SERVERBOUND_SET_COMMAND_BLOCK_ID, SERVERBOUND_SET_COMMAND_MINECART_ID,
    SERVERBOUND_SET_CREATIVE_MODE_SLOT_ID, SERVERBOUND_SET_GAME_RULE_ID,
    SERVERBOUND_SET_JIGSAW_BLOCK_ID, SERVERBOUND_SET_STRUCTURE_BLOCK_ID,
    SERVERBOUND_SET_TEST_BLOCK_ID, SERVERBOUND_SIGN_UPDATE_ID, SERVERBOUND_SPECTATOR_ACTION_ID,
    SERVERBOUND_SWING_ID, SERVERBOUND_TELEPORT_TO_ENTITY_ID,
    SERVERBOUND_TEST_INSTANCE_BLOCK_ACTION_ID, SERVERBOUND_USE_ITEM_ID, SERVERBOUND_USE_ITEM_ON_ID,
    ServerboundMultiplayer, SlotDisplayWire, SoundHolder, SoundSource, TrimPatternHolder,
    decode_clientbound, decode_serverbound, encode_clientbound, encode_serverbound,
};
use ironleaf_java::section_wire::{
    BIOME_CELLS, BLOCK_CELLS, DIRECT_BIOME_BITS, DIRECT_BLOCK_BITS, FiniteBlockCatalogue,
    MAX_VANILLA_BIOME_ID, MAX_VANILLA_STATE_ID, MAXIMUM_FINITE_SECTION_BYTES,
    MAXIMUM_FINITE_STATES, MAXIMUM_VANILLA_SECTION_BYTES, SectionInput, SectionLimits,
    decode_section_with_catalogue, decode_vanilla_section, encode_section_with_catalogue,
    encode_vanilla_section,
};
use ironleaf_nbt::views::{RootView, ValueView, view_reader};
use ironleaf_nbt::{NbtLimits, RootMode};
use ironleaf_wire::frame::{decode_uncompressed, encode_uncompressed};
use ironleaf_wire::primitive::{Reader, StringLimits};

const REF_COMMIT: &str = "2b0e90a6";

fn dbg_err<E: core::fmt::Debug>(err: E) -> String {
    format!("{err:?}")
}

fn repo_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot resolve workspace root from CARGO_MANIFEST_DIR".to_owned())
}

fn git_ls_tree(prefix: &str) -> Result<Vec<String>, String> {
    let root = repo_root()?;
    let out = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["ls-tree", "-r", "--name-only", REF_COMMIT, prefix])
        .output()
        .map_err(|e| format!("failed to run git ls-tree for {prefix}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-tree failed for {REF_COMMIT}:{prefix}: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let stdout = String::from_utf8(out.stdout)
        .map_err(|e| format!("non-utf8 git ls-tree output for {prefix}: {e}"))?;
    Ok(stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

fn git_cat_batch(paths: &[&str]) -> Result<Vec<Vec<u8>>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let root = repo_root()?;
    let mut child = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn git cat-file --batch: {e}"))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "git cat-file missing stdin".to_owned())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "git cat-file missing stdout".to_owned())?;

    let (write_res, read_res) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || -> Result<(), String> {
            for path in paths {
                writeln!(stdin, "{REF_COMMIT}:{path}")
                    .map_err(|e| format!("failed writing path {path} to git cat-file: {e}"))?;
            }
            drop(stdin);
            Ok(())
        });

        let read_result = (|| -> Result<Vec<Vec<u8>>, String> {
            let mut reader = BufReader::new(stdout);
            let mut results = Vec::with_capacity(paths.len());
            for path in paths {
                let mut header = String::new();
                let n = reader
                    .read_line(&mut header)
                    .map_err(|e| format!("failed reading git cat-file header for {path}: {e}"))?;
                if n == 0 {
                    return Err(format!("unexpected EOF from git cat-file for {path}"));
                }
                let header_trim = header.trim_end_matches(['\r', '\n']);
                if header_trim.ends_with(" missing") {
                    return Err(format!("missing git object {REF_COMMIT}:{path}"));
                }
                let mut parts = header_trim.split_whitespace();
                let _oid = parts.next();
                let _kind = parts.next();
                let size_str = parts.next().ok_or_else(|| {
                    format!("malformed git cat-file header '{header_trim}' for {path}")
                })?;
                let size: usize = size_str
                    .parse()
                    .map_err(|e| format!("invalid object size '{size_str}' for {path}: {e}"))?;
                let mut buf = vec![0_u8; size];
                reader
                    .read_exact(&mut buf)
                    .map_err(|e| format!("failed reading {size} bytes for {path}: {e}"))?;
                let mut lf = [0_u8; 1];
                reader
                    .read_exact(&mut lf)
                    .map_err(|e| format!("failed reading trailing LF for {path}: {e}"))?;
                results.push(buf);
            }
            Ok(results)
        })();

        let write_result = match writer.join() {
            Ok(res) => res,
            Err(_) => Err("git cat-file writer thread panicked".to_owned()),
        };
        (write_result, read_result)
    });

    let status = child
        .wait()
        .map_err(|e| format!("failed waiting on git cat-file: {e}"))?;
    write_res?;
    let results = read_res?;
    if !status.success() {
        return Err(format!("git cat-file exited with status {status}"));
    }
    Ok(results)
}

#[derive(Debug, Clone)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn as_obj(&self) -> Result<&[(String, Json)], String> {
        match self {
            Self::Obj(entries) => Ok(entries),
            _ => Err("expected JSON object".to_owned()),
        }
    }

    fn as_arr(&self) -> Result<&[Json], String> {
        match self {
            Self::Arr(items) => Ok(items),
            _ => Err("expected JSON array".to_owned()),
        }
    }

    fn as_str(&self) -> Result<&str, String> {
        match self {
            Self::Str(s) => Ok(s),
            _ => Err("expected JSON string".to_owned()),
        }
    }

    fn as_bool(&self) -> Result<bool, String> {
        match self {
            Self::Bool(b) => Ok(*b),
            _ => Err("expected JSON bool".to_owned()),
        }
    }

    fn as_i64(&self) -> Result<i64, String> {
        match self {
            Self::Num(n) => Ok(*n as i64),
            _ => Err("expected JSON number".to_owned()),
        }
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), String> {
        self.skip_ws();
        match self.bytes.get(self.pos).copied() {
            Some(b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            other => Err(format!(
                "expected '{}' at byte {}, found {:?}",
                expected as char, self.pos, other
            )),
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > 64 {
            return Err("JSON nesting depth exceeded 64".to_owned());
        }
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string().map(Json::Str),
            Some(b't') => self.expect_lit(b"true", Json::Bool(true)),
            Some(b'f') => self.expect_lit(b"false", Json::Bool(false)),
            Some(b'n') => self.expect_lit(b"null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            other => Err(format!(
                "unexpected JSON token {:?} at byte {}",
                other, self.pos
            )),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid JSON literal at byte {}", self.pos))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect_byte(b'"')?;
        let start = self.pos;
        let mut fast_end = start;
        while let Some(&b) = self.bytes.get(fast_end) {
            if b == b'"' {
                let s = core::str::from_utf8(&self.bytes[start..fast_end])
                    .map_err(|e| format!("invalid utf8 in json string: {e}"))?;
                self.pos = fast_end + 1;
                return Ok(s.to_owned());
            }
            if b == b'\\' || b < 0x20 {
                break;
            }
            fast_end += 1;
        }
        let mut out = String::from_utf8(self.bytes[start..fast_end].to_vec())
            .map_err(|e| format!("invalid utf8 in json string: {e}"))?;
        self.pos = fast_end;
        loop {
            let b = self
                .bytes
                .get(self.pos)
                .copied()
                .ok_or_else(|| "unterminated JSON string".to_owned())?;
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self
                        .bytes
                        .get(self.pos)
                        .copied()
                        .ok_or_else(|| "unterminated JSON escape".to_owned())?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\x08'),
                        b'f' => out.push('\x0c'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self
                                .bytes
                                .get(self.pos..self.pos + 4)
                                .ok_or_else(|| "truncated \\u escape".to_owned())?;
                            self.pos += 4;
                            let hex_str = core::str::from_utf8(hex)
                                .map_err(|e| format!("invalid utf8 in \\u escape: {e}"))?;
                            let code = u16::from_str_radix(hex_str, 16)
                                .map_err(|e| format!("invalid hex in \\u escape: {e}"))?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err("missing low surrogate in JSON string".to_owned());
                                }
                                self.pos += 2;
                                let hex2 = self
                                    .bytes
                                    .get(self.pos..self.pos + 4)
                                    .ok_or_else(|| "truncated low surrogate".to_owned())?;
                                self.pos += 4;
                                let hex2_str = core::str::from_utf8(hex2)
                                    .map_err(|e| format!("invalid utf8 in surrogate: {e}"))?;
                                let low = u16::from_str_radix(hex2_str, 16)
                                    .map_err(|e| format!("invalid hex in surrogate: {e}"))?;
                                let combined = 0x10000
                                    + ((u32::from(code) - 0xD800) << 10)
                                    + (u32::from(low) - 0xDC00);
                                let ch = char::from_u32(combined)
                                    .ok_or_else(|| "invalid unicode scalar".to_owned())?;
                                out.push(ch);
                            } else {
                                let ch = char::from_u32(u32::from(code))
                                    .ok_or_else(|| "invalid unicode scalar".to_owned())?;
                                out.push(ch);
                            }
                        }
                        other => return Err(format!("invalid JSON escape \\{}", other as char)),
                    }
                }
                other => {
                    self.pos -= 1;
                    let rest = core::str::from_utf8(&self.bytes[self.pos..])
                        .map_err(|e| format!("invalid utf8 in json string: {e}"))?;
                    let ch = rest
                        .chars()
                        .next()
                        .ok_or_else(|| "unexpected end of string".to_owned())?;
                    let _ = other;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let slice = core::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|e| format!("invalid utf8 in number: {e}"))?;
        let val: f64 = slice
            .parse()
            .map_err(|e| format!("invalid number '{slice}': {e}"))?;
        Ok(Json::Num(val))
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json, String> {
        self.expect_byte(b'[')?;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                other => {
                    return Err(format!(
                        "expected ',' or ']' at byte {}, got {:?}",
                        self.pos, other
                    ));
                }
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json, String> {
        self.expect_byte(b'{')?;
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Obj(entries));
        }
        loop {
            let key = self.parse_string()?;
            self.expect_byte(b':')?;
            let val = self.parse_value(depth)?;
            entries.push((key, val));
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(entries));
                }
                other => {
                    return Err(format!(
                        "expected ',' or '}}' at byte {}, got {:?}",
                        self.pos, other
                    ));
                }
            }
        }
    }
}

fn parse_json(bytes: &[u8]) -> Result<Json, String> {
    let s = core::str::from_utf8(bytes).map_err(|e| format!("non-utf8 JSON: {e}"))?;
    let mut parser = JsonParser::new(s);
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("trailing JSON bytes at {}", parser.pos));
    }
    Ok(value)
}

#[test]
fn phase_a_2b0e90a6_registries_and_section_wire_full_sweep() -> Result<(), String> {
    let raw = git_cat_batch(&[
        "assets/blocks.json",
        "assets/items.json",
        "assets/fluids.json",
        "assets/properties.json",
        "assets/packets.json",
    ])?;

    let blocks_json = parse_json(&raw[0])?;
    let items_json = parse_json(&raw[1])?;
    let fluids_json = parse_json(&raw[2])?;
    let props_json = parse_json(&raw[3])?;
    let packets_json = parse_json(&raw[4])?;

    // 1. Blocks (1,286 blocks, 0..=1285), states (35,723 states, 0..=35722), block entities (49).
    let be_types = blocks_json
        .get("block_entity_types")
        .ok_or_else(|| "missing block_entity_types".to_owned())?
        .as_arr()?;
    assert_eq!(be_types.len(), 49);
    assert_eq!(be_types[0].as_str()?, "furnace");

    let blocks_arr = blocks_json
        .get("blocks")
        .ok_or_else(|| "missing blocks".to_owned())?
        .as_arr()?;
    assert_eq!(blocks_arr.len(), 1_286);

    let mut seen_state_ids = BTreeSet::new();
    for (idx, block) in blocks_arr.iter().enumerate() {
        let bid = block
            .get("id")
            .ok_or_else(|| "missing block id".to_owned())?
            .as_i64()?;
        assert_eq!(bid, idx as i64);
        let states = block
            .get("states")
            .ok_or_else(|| "missing block states".to_owned())?
            .as_arr()?;
        for st in states {
            let sid = st
                .get("id")
                .ok_or_else(|| "missing state id".to_owned())?
                .as_i64()?;
            if !seen_state_ids.insert(sid) {
                return Err(format!("duplicate state id {sid} in blocks.json"));
            }
        }
    }
    assert_eq!(seen_state_ids.len(), 35_723);
    assert_eq!(seen_state_ids.first().copied(), Some(0));
    assert_eq!(
        seen_state_ids.last().copied(),
        Some(i64::from(MAX_VANILLA_STATE_ID))
    );

    // 2. Properties (124), Fluids (5), Items (1,658, 0..=1657).
    let props_arr = props_json.as_arr()?;
    assert_eq!(props_arr.len(), 124);

    let fluids_arr = fluids_json.as_arr()?;
    assert_eq!(fluids_arr.len(), 5);
    for (idx, fluid) in fluids_arr.iter().enumerate() {
        let fid = fluid
            .get("id")
            .ok_or_else(|| "missing fluid id".to_owned())?
            .as_i64()?;
        assert_eq!(fid, idx as i64);
        let states = fluid
            .get("states")
            .ok_or_else(|| "missing fluid states".to_owned())?
            .as_arr()?;
        let _ = states[0]
            .get("is_empty")
            .ok_or_else(|| "missing is_empty".to_owned())?
            .as_bool()?;
    }

    let items_obj = items_json.as_obj()?;
    assert_eq!(items_obj.len(), 1_658);
    let mut item_ids = BTreeSet::new();
    for (_, val) in items_obj {
        let iid = val
            .get("id")
            .ok_or_else(|| "missing item id".to_owned())?
            .as_i64()?;
        if !item_ids.insert(iid) {
            return Err(format!("duplicate item id {iid}"));
        }
    }
    assert_eq!(item_ids.len(), 1_658);
    assert_eq!(item_ids.first().copied(), Some(0));
    assert_eq!(item_ids.last().copied(), Some(1_657));

    // 3. Packets.json play IDs vs multiplayer_packets constants.
    let sb_play = packets_json
        .get("serverbound")
        .and_then(|v| v.get("play"))
        .ok_or_else(|| "missing serverbound.play".to_owned())?;
    let cb_play = packets_json
        .get("clientbound")
        .and_then(|v| v.get("play"))
        .ok_or_else(|| "missing clientbound.play".to_owned())?;

    let sb_checks = [
        ("chat_command", SERVERBOUND_CHAT_COMMAND_ID),
        ("chat", SERVERBOUND_CHAT_ID),
        (
            "container_button_click",
            SERVERBOUND_CONTAINER_BUTTON_CLICK_ID,
        ),
        ("move_vehicle", SERVERBOUND_MOVE_VEHICLE_ID),
        ("paddle_boat", SERVERBOUND_PADDLE_BOAT_ID),
        ("place_recipe", SERVERBOUND_PLACE_RECIPE_ID),
        ("player_command", SERVERBOUND_PLAYER_COMMAND_ID),
        ("player_input", SERVERBOUND_PLAYER_INPUT_ID),
        ("rename_item", SERVERBOUND_RENAME_ITEM_ID),
        ("select_trade", SERVERBOUND_SELECT_TRADE_ID),
        ("set_carried_item", SERVERBOUND_SET_CARRIED_ITEM_ID),
        ("use_item_on", SERVERBOUND_USE_ITEM_ON_ID),
        ("use_item", SERVERBOUND_USE_ITEM_ID),
    ];
    for (name, constant) in sb_checks {
        let json_id = sb_play
            .get(name)
            .ok_or_else(|| format!("missing sb play packet {name}"))?
            .as_i64()?;
        assert_eq!(json_id, i64::from(constant), "sb packet {name}");
    }

    let cb_checks = [
        ("block_entity_data", CLIENTBOUND_BLOCK_ENTITY_DATA_ID),
        ("block_event", CLIENTBOUND_BLOCK_EVENT_ID),
        ("boss_event", CLIENTBOUND_BOSS_EVENT_ID),
        ("container_close", CLIENTBOUND_CONTAINER_CLOSE_ID),
        ("entity_event", CLIENTBOUND_ENTITY_EVENT_ID),
        ("entity_position_sync", CLIENTBOUND_ENTITY_POSITION_SYNC_ID),
        ("explode", CLIENTBOUND_EXPLODE_ID),
        ("game_event", CLIENTBOUND_GAME_EVENT_ID),
        ("light_update", CLIENTBOUND_LIGHT_UPDATE_ID),
        ("merchant_offers", CLIENTBOUND_MERCHANT_OFFERS_ID),
        ("move_vehicle", CLIENTBOUND_MOVE_VEHICLE_ID),
        ("remove_mob_effect", CLIENTBOUND_REMOVE_MOB_EFFECT_ID),
        ("respawn", CLIENTBOUND_RESPAWN_ID),
        ("set_experience", CLIENTBOUND_SET_EXPERIENCE_ID),
        ("set_passengers", CLIENTBOUND_SET_PASSENGERS_ID),
        ("update_mob_effect", CLIENTBOUND_UPDATE_MOB_EFFECT_ID),
        ("update_recipes", CLIENTBOUND_UPDATE_RECIPES_ID),
    ];
    for (name, constant) in cb_checks {
        let json_id = cb_play
            .get(name)
            .ok_or_else(|| format!("missing cb play packet {name}"))?
            .as_i64()?;
        assert_eq!(json_id, i64::from(constant), "cb packet {name}");
    }

    // 4. Section wire round-trip:
    //    - 0-bit SingleValue (air 0 and max state 35722)
    //    - 4..=8-bit Indirect (14 states, 200 states)
    //    - 16-bit Direct blocks (>256: 300 and 500 unique states) + 7-bit Direct biomes (67 biomes)
    //    - Complete sweep of all 35,723 block state IDs across 9 sections!
    let uniform_max = [MAX_VANILLA_STATE_ID; BLOCK_CELLS];
    let enc_single = encode_vanilla_section(
        SectionInput {
            blocks: &uniform_max,
            biomes: &[MAX_VANILLA_BIOME_ID; BIOME_CELLS],
        },
        4096,
        0,
    )
    .map_err(dbg_err)?;
    assert_eq!(enc_single[4], 0);
    let dec_single = decode_vanilla_section(&enc_single).map_err(dbg_err)?;
    assert_eq!(dec_single.blocks, uniform_max);
    assert_eq!(dec_single.biomes, [MAX_VANILLA_BIOME_ID; BIOME_CELLS]);

    for distinct_states in [14_usize, 32, 64, 128, 256] {
        let blocks = core::array::from_fn(|i| ((i % distinct_states) * 101) as i32);
        let biomes = core::array::from_fn(|i| (i % 8) as i32);
        let enc = encode_vanilla_section(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes,
            },
            4096,
            0,
        )
        .map_err(dbg_err)?;
        assert!((4..=8).contains(&enc[4]));
        let dec = decode_vanilla_section(&enc).map_err(dbg_err)?;
        assert_eq!(dec.blocks, blocks);
        assert_eq!(dec.biomes, biomes);
    }

    for distinct_states in [300_usize, 500_usize] {
        let blocks = core::array::from_fn(|i| ((i % distinct_states) * 71) as i32);
        let biomes = core::array::from_fn(|i| (i % 67) as i32);
        let enc = encode_vanilla_section(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes,
            },
            4096,
            16,
        )
        .map_err(dbg_err)?;
        assert_eq!(enc[4], DIRECT_BLOCK_BITS);
        assert_eq!(enc[8197], DIRECT_BIOME_BITS);
        assert!(enc.len() <= MAXIMUM_VANILLA_SECTION_BYTES);
        assert_eq!(enc.len(), MAXIMUM_VANILLA_SECTION_BYTES);
        let dec = decode_vanilla_section(&enc).map_err(dbg_err)?;
        assert_eq!(dec.blocks, blocks);
        assert_eq!(dec.biomes, biomes);
        assert_eq!(dec.fluid_count, 16);
    }

    // Sweep every single state ID 0..=35722 from blocks.json through encode_vanilla_section/decode_vanilla_section.
    let all_states: Vec<i32> = seen_state_ids.iter().map(|&v| v as i32).collect();
    for chunk in all_states.chunks(BLOCK_CELLS) {
        let blocks = core::array::from_fn(|i| chunk.get(i).copied().unwrap_or(0));
        let biomes = core::array::from_fn(|i| (i % 67) as i32);
        let nonair = blocks.iter().filter(|&&b| b != 0).count() as u16;
        let enc = encode_vanilla_section(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes,
            },
            nonair,
            0,
        )
        .map_err(dbg_err)?;
        assert!(enc.len() <= MAXIMUM_VANILLA_SECTION_BYTES);
        let dec = decode_vanilla_section(&enc).map_err(dbg_err)?;
        assert_eq!(dec.blocks, blocks);
        assert_eq!(dec.biomes, biomes);
        assert_eq!(dec.nonair_count, nonair);
    }

    // 5. Finite section wire backward compatibility.
    assert_eq!(MAXIMUM_FINITE_STATES, 256);
    assert_eq!(MAXIMUM_FINITE_SECTION_BYTES, 5456);
    let catalogue = FiniteBlockCatalogue::new(0, &[0, 1, 14]).map_err(dbg_err)?;
    let fblocks = core::array::from_fn(|i| [0, 1, 14][i % 3]);
    let fbiomes = [0_i32; BIOME_CELLS];
    let flimits = SectionLimits {
        maximum_bytes: MAXIMUM_FINITE_SECTION_BYTES,
        maximum_cells: 4160,
        maximum_comparisons: 3 * 4096 * 256 + 2 * 64 * 8 + 256 * 256 + 64,
    };
    let fenc = encode_section_with_catalogue(
        SectionInput {
            blocks: &fblocks,
            biomes: &fbiomes,
        },
        &catalogue,
        flimits,
    )
    .map_err(dbg_err)?;
    let fdec = decode_section_with_catalogue(&fenc, &catalogue, flimits).map_err(dbg_err)?;
    assert_eq!(fdec.blocks, fblocks);

    Ok(())
}

fn validate_nbt_value_structure(
    val: ValueView<'_>,
    context: &str,
    depth: usize,
) -> Result<usize, String> {
    if depth > 16 {
        return Err(format!("excessive NBT depth in {context}"));
    }
    match val {
        ValueView::Byte(_)
        | ValueView::Short(_)
        | ValueView::Int(_)
        | ValueView::Long(_)
        | ValueView::FloatBits(_)
        | ValueView::DoubleBits(_)
        | ValueView::ByteArray(_) => Ok(1),
        ValueView::String(bytes) => {
            core::str::from_utf8(bytes)
                .map_err(|e| format!("non-UTF8 NBT string in {context}: {e}"))?;
            Ok(1)
        }
        ValueView::IntArray(arr) => {
            let mut count = 0_usize;
            for item in arr.iter() {
                let _ = item.map_err(|e| format!("bad IntArray item in {context}: {e:?}"))?;
                count += 1;
            }
            assert_eq!(count, arr.len(), "IntArray len mismatch in {context}");
            Ok(1)
        }
        ValueView::LongArray(arr) => {
            let mut count = 0_usize;
            for item in arr.iter() {
                let _ = item.map_err(|e| format!("bad LongArray item in {context}: {e:?}"))?;
                count += 1;
            }
            assert_eq!(count, arr.len(), "LongArray len mismatch in {context}");
            Ok(1)
        }
        ValueView::List(list) => {
            if list.is_empty() {
                assert!(
                    list.element_tag() <= 12,
                    "invalid empty list element tag in {context}"
                );
            } else {
                assert!(
                    (1..=12).contains(&list.element_tag()),
                    "invalid list element tag {} in {context}",
                    list.element_tag()
                );
            }
            let mut count = 0_usize;
            let mut nodes = 1_usize;
            for elem in list.iter() {
                let elem = elem.map_err(|e| format!("bad list element in {context}: {e:?}"))?;
                nodes += validate_nbt_value_structure(elem, context, depth + 1)?;
                count += 1;
            }
            assert_eq!(count, list.len(), "List length mismatch in {context}");
            Ok(nodes)
        }
        ValueView::Compound(compound) => {
            let mut seen_names = BTreeSet::new();
            let mut nodes = 1_usize;
            for entry in compound.entries() {
                let entry = entry.map_err(|e| format!("bad compound entry in {context}: {e:?}"))?;
                let key = core::str::from_utf8(entry.name)
                    .map_err(|e| format!("non-UTF8 NBT key in {context}: {e}"))?;
                assert!(!key.is_empty(), "empty NBT compound key in {context}");
                assert!(
                    seen_names.insert(key.to_owned()),
                    "duplicate NBT key '{key}' in {context}"
                );
                nodes += validate_nbt_value_structure(entry.value, context, depth + 1)?;
            }
            Ok(nodes)
        }
    }
}

fn validate_registry_nbt_root(
    root: &RootView<'_>,
    reg_id: &str,
    entry_name: &str,
) -> Result<(), String> {
    let context = format!("{reg_id}::{entry_name}");
    assert!(
        root.tag_count >= 1,
        "expected non-zero NBT tag_count for {context}"
    );
    let ValueView::Compound(compound) = root.value else {
        return Err(format!("expected root TAG_Compound for {context}"));
    };
    let field_count = compound
        .entries()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("failed reading root compound fields for {context}: {e:?}"))?
        .len();
    assert!(
        field_count >= 1,
        "expected non-empty NBT compound fields for {context}"
    );
    let total_nodes = validate_nbt_value_structure(root.value, &context, 0)?;
    assert_eq!(
        total_nodes, root.tag_count,
        "validated NBT node count mismatch for {context}"
    );
    Ok(())
}

fn datapack_names(dir_prefix: &str) -> Result<BTreeSet<String>, String> {
    let files = git_ls_tree(dir_prefix)?;
    let mut names = BTreeSet::new();
    let strip_prefix = format!("{dir_prefix}/");
    for f in files {
        if let Some(rest) = f.strip_prefix(&strip_prefix)
            && let Some(stem) = rest.strip_suffix(".json")
        {
            names.insert(format!("minecraft:{stem}"));
        }
    }
    Ok(names)
}

fn resolve_tag_member_ids(
    tag_name: &str,
    raw_tags: &BTreeMap<String, Vec<String>>,
    id_map: &BTreeMap<String, i32>,
    visiting: &mut BTreeSet<String>,
) -> Result<BTreeSet<i32>, String> {
    if !visiting.insert(tag_name.to_owned()) {
        return Err(format!("cycle detected in tag resolution at {tag_name}"));
    }
    let values = raw_tags
        .get(tag_name)
        .ok_or_else(|| format!("referenced tag {tag_name} missing in 2b0e90a6"))?;
    let mut out = BTreeSet::new();
    for v in values {
        if let Some(nested) = v.strip_prefix('#') {
            let nested_ids = resolve_tag_member_ids(nested, raw_tags, id_map, visiting)?;
            out.extend(nested_ids);
        } else {
            let id = id_map
                .get(v)
                .copied()
                .ok_or_else(|| format!("tag {tag_name} member {v} missing from registry"))?;
            out.insert(id);
        }
    }
    visiting.remove(tag_name);
    Ok(out)
}

#[test]
fn phase_a_configuration_exchange_full_vanilla_registries_and_tags() -> Result<(), String> {
    let dim_types = datapack_names("assets/datapack/data/minecraft/dimension_type")?;
    let biomes = datapack_names("assets/datapack/data/minecraft/worldgen/biome")?;
    let enchantments = datapack_names("assets/datapack/data/minecraft/enchantment")?;
    let damage_types = datapack_names("assets/datapack/data/minecraft/damage_type")?;
    let banner_patterns = datapack_names("assets/datapack/data/minecraft/banner_pattern")?;
    let trim_patterns = datapack_names("assets/datapack/data/minecraft/trim_pattern")?;
    let trim_materials = datapack_names("assets/datapack/data/minecraft/trim_material")?;
    let painting_variants = datapack_names("assets/datapack/data/minecraft/painting_variant")?;
    let chat_types = datapack_names("assets/datapack/data/minecraft/chat_type")?;
    let jukebox_songs = datapack_names("assets/datapack/data/minecraft/jukebox_song")?;
    let instruments = datapack_names("assets/datapack/data/minecraft/instrument")?;
    let pot_patterns = datapack_names("assets/datapack/data/minecraft/decorated_pot_pattern")?;
    let world_clocks = datapack_names("assets/datapack/data/minecraft/world_clock")?;
    let timelines = datapack_names("assets/datapack/data/minecraft/timeline")?;

    assert_eq!(dim_types.len(), 4);
    assert_eq!(biomes.len(), 67);
    assert_eq!(enchantments.len(), 43);
    assert_eq!(damage_types.len(), 51);
    assert_eq!(banner_patterns.len(), 43);
    assert_eq!(trim_patterns.len(), 18);
    assert_eq!(trim_materials.len(), 11);
    assert_eq!(painting_variants.len(), 51);
    assert_eq!(chat_types.len(), 7);
    assert_eq!(jukebox_songs.len(), 22);
    assert_eq!(instruments.len(), 8);
    assert_eq!(pot_patterns.len(), 23);
    assert_eq!(world_clocks.len(), 2);
    assert_eq!(timelines.len(), 4);

    // Verify wire ID resolvers cover all 2b0e90a6 entries 1:1.
    for d in &dim_types {
        assert!(
            vanilla_dimension_type_wire_id(d).is_some(),
            "missing dimension_type wire id for {d}"
        );
    }
    for b in &biomes {
        assert!(
            vanilla_biome_wire_id(b).is_some(),
            "missing biome wire id for {b}"
        );
    }
    for e in &enchantments {
        assert!(
            vanilla_enchantment_wire_id(e).is_some(),
            "missing enchantment wire id for {e}"
        );
    }
    for bp in &banner_patterns {
        assert!(
            vanilla_banner_pattern_wire_id(bp).is_some(),
            "missing banner_pattern wire id for {bp}"
        );
    }
    for tp in &trim_patterns {
        assert!(
            vanilla_trim_pattern_wire_id(tp).is_some(),
            "missing trim_pattern wire id for {tp}"
        );
    }
    assert_eq!(
        multiplayer_extra_damage_type_id("minecraft:player_attack"),
        Some(26)
    );
    assert_eq!(
        multiplayer_extra_damage_type_id("minecraft:mace_smash"),
        Some(50)
    );

    let limits = ExchangeLimits::vanilla_full();
    let mut exchange = ConfigurationExchange::new_core_profile(limits)
        .map_err(dbg_err)?
        .with_full_vanilla_runtime_additions()
        .map_err(dbg_err)?;
    assert_eq!(exchange.phase(), ExchangePhase::SendingOffer);

    let offer_len = exchange
        .peek_output()
        .ok_or_else(|| "missing offer".to_owned())?
        .len();
    exchange.consume_written(offer_len).map_err(dbg_err)?;
    assert_eq!(exchange.phase(), ExchangePhase::AwaitKnownPacks);

    // Core pack acknowledgement: 1 known pack (minecraft:core:26.3).
    let mut known_payload = Vec::new();
    known_payload.push(1);
    for s in ["minecraft", "core", "26.3"] {
        known_payload.push(s.len() as u8);
        known_payload.extend_from_slice(s.as_bytes());
    }
    let reply = encode_uncompressed(7, &known_payload, limits.frame).map_err(dbg_err)?;
    assert_eq!(
        exchange.receive_consumed(&reply).map_err(dbg_err)?,
        Some(reply.len())
    );
    assert_eq!(exchange.phase(), ExchangePhase::SendingDataAndFinish);

    let data = exchange
        .peek_output()
        .ok_or_else(|| "missing configuration data".to_owned())?
        .to_vec();

    let mut registries = BTreeMap::<String, usize>::new();
    let mut registry_entry_ids = BTreeMap::<String, BTreeMap<String, i32>>::new();
    let mut tag_groups = BTreeMap::<String, Vec<String>>::new();
    let mut decoded_tag_members = BTreeMap::<String, BTreeMap<String, BTreeSet<i32>>>::new();
    let mut offset = 0_usize;
    let str_lim = StringLimits {
        maximum_bytes: 256,
        maximum_utf16_units: 256,
    };
    let nbt_lim = NbtLimits {
        maximum_bytes: 65_536,
        maximum_depth: 16,
        maximum_tags: 4_096,
        maximum_collection_length: 1_024,
        maximum_string_bytes: 4_096,
    };

    while offset < data.len() {
        let pkt = decode_uncompressed(&data[offset..], limits.frame)
            .map_err(dbg_err)?
            .ok_or_else(|| "truncated configuration frame".to_owned())?;
        let mut r = Reader::new(pkt.payload);
        match pkt.id {
            0x07 => {
                let reg_id = r.string_utf8(str_lim).map_err(dbg_err)?.to_owned();
                let count = r.varint().map_err(dbg_err)? as usize;
                let mut entry_ids = BTreeMap::new();
                for idx in 0..count {
                    let entry_name = r.string_utf8(str_lim).map_err(dbg_err)?.to_owned();
                    let has_nbt = r.take(1, 1).map_err(dbg_err)?[0];
                    if has_nbt != 0 {
                        let parsed_nbt = view_reader(&mut r, RootMode::UnnamedNetwork, nbt_lim)
                            .map_err(dbg_err)?;
                        validate_registry_nbt_root(&parsed_nbt, &reg_id, &entry_name)?;
                    }
                    entry_ids.insert(entry_name, idx as i32);
                }
                assert!(
                    r.remaining().is_empty(),
                    "trailing bytes in 0x07 registry_data for {reg_id}"
                );
                registries.insert(reg_id.clone(), count);
                registry_entry_ids.insert(reg_id, entry_ids);
            }
            0x0e => {
                let group_count = r.varint().map_err(dbg_err)? as usize;
                for _ in 0..group_count {
                    let group_name = r.string_utf8(str_lim).map_err(dbg_err)?.to_owned();
                    let tag_count = r.varint().map_err(dbg_err)? as usize;
                    let mut tags = Vec::with_capacity(tag_count);
                    let mut tag_member_map = BTreeMap::new();
                    for _ in 0..tag_count {
                        let tag_name = r.string_utf8(str_lim).map_err(dbg_err)?.to_owned();
                        let member_count = r.varint().map_err(dbg_err)? as usize;
                        let mut member_ids = BTreeSet::new();
                        for _ in 0..member_count {
                            member_ids.insert(r.varint().map_err(dbg_err)?);
                        }
                        tags.push(tag_name.clone());
                        tag_member_map.insert(tag_name, member_ids);
                    }
                    tag_groups.insert(group_name.clone(), tags);
                    decoded_tag_members.insert(group_name, tag_member_map);
                }
                assert!(
                    r.remaining().is_empty(),
                    "trailing bytes in 0x0e update_tags"
                );
            }
            _ => {}
        }
        offset += pkt.consumed;
    }

    assert_eq!(registries.get("minecraft:dimension_type"), Some(&4));
    assert_eq!(registries.get("minecraft:worldgen/biome"), Some(&67));
    assert_eq!(registries.get("minecraft:enchantment"), Some(&43));
    assert_eq!(registries.get("minecraft:damage_type"), Some(&51));
    assert_eq!(registries.get("minecraft:banner_pattern"), Some(&43));
    assert_eq!(registries.get("minecraft:trim_pattern"), Some(&18));
    assert_eq!(registries.get("minecraft:trim_material"), Some(&11));
    assert_eq!(registries.get("minecraft:painting_variant"), Some(&51));
    assert_eq!(registries.get("minecraft:chat_type"), Some(&7));
    assert_eq!(registries.get("minecraft:jukebox_song"), Some(&22));
    assert_eq!(registries.get("minecraft:instrument"), Some(&8));
    assert_eq!(registries.get("minecraft:decorated_pot_pattern"), Some(&23));
    assert_eq!(registries.get("minecraft:world_clock"), Some(&2));
    assert_eq!(registries.get("minecraft:timeline"), Some(&4));
    assert_eq!(registries.get("minecraft:test_environment"), Some(&1));
    assert_eq!(registries.get("minecraft:test_instance"), Some(&1));

    assert_eq!(tag_groups.len(), 15);
    for expected_group in [
        "minecraft:block",
        "minecraft:item",
        "minecraft:fluid",
        "minecraft:entity_type",
        "minecraft:damage_type",
        "minecraft:enchantment",
        "minecraft:worldgen/biome",
        "minecraft:instrument",
        "minecraft:timeline",
        "minecraft:banner_pattern",
        "minecraft:painting_variant",
        "minecraft:potion",
        "minecraft:game_event",
        "minecraft:dialog",
        "minecraft:point_of_interest_type",
    ] {
        assert!(
            tag_groups.contains_key(expected_group),
            "missing tag group {expected_group}"
        );
    }

    // Verify actual tag member IDs 1:1 against 2b0e90a6 datapack tags for ALL 14/14 groups.
    let static_raw = git_cat_batch(&[
        "assets/blocks.json",
        "assets/items.json",
        "assets/fluids.json",
        "assets/entities.json",
        "assets/potion.json",
        "assets/game_event.json",
    ])?;
    let blocks_json = parse_json(&static_raw[0])?;
    let items_json = parse_json(&static_raw[1])?;
    let fluids_json = parse_json(&static_raw[2])?;
    let entities_json = parse_json(&static_raw[3])?;
    let potion_json = parse_json(&static_raw[4])?;
    let game_event_json = parse_json(&static_raw[5])?;

    let mut block_ids = BTreeMap::new();
    for block in blocks_json
        .get("blocks")
        .ok_or_else(|| "missing blocks".to_owned())?
        .as_arr()?
    {
        let name = block
            .get("name")
            .ok_or_else(|| "missing block name".to_owned())?
            .as_str()?;
        let id = block
            .get("id")
            .ok_or_else(|| "missing block id".to_owned())?
            .as_i64()? as i32;
        block_ids.insert(format!("minecraft:{name}"), id);
    }

    let mut item_ids = BTreeMap::new();
    for (name, val) in items_json.as_obj()? {
        let id = val
            .get("id")
            .ok_or_else(|| format!("missing id for item {name}"))?
            .as_i64()? as i32;
        item_ids.insert(format!("minecraft:{name}"), id);
    }

    let mut fluid_ids = BTreeMap::new();
    for fluid in fluids_json.as_arr()? {
        let name = fluid
            .get("name")
            .ok_or_else(|| "missing fluid name".to_owned())?
            .as_str()?;
        let id = fluid
            .get("id")
            .ok_or_else(|| format!("missing fluid id for {name}"))?
            .as_i64()? as i32;
        fluid_ids.insert(format!("minecraft:{name}"), id);
    }

    let mut entity_ids = BTreeMap::new();
    for (name, val) in entities_json.as_obj()? {
        let id = val
            .get("id")
            .ok_or_else(|| format!("missing id for entity {name}"))?
            .as_i64()? as i32;
        entity_ids.insert(format!("minecraft:{name}"), id);
    }

    let mut potion_ids = BTreeMap::new();
    for (name, val) in potion_json.as_obj()? {
        let id = val
            .get("id")
            .ok_or_else(|| format!("missing id for potion {name}"))?
            .as_i64()? as i32;
        potion_ids.insert(format!("minecraft:{name}"), id);
    }

    let mut game_event_ids = BTreeMap::new();
    for (idx, val) in game_event_json.as_arr()?.iter().enumerate() {
        let name = val.as_str()?;
        game_event_ids.insert(format!("minecraft:{name}"), idx as i32);
    }

    let empty_ids = BTreeMap::new();
    let poi_ids: BTreeMap<String, i32> = [
        "minecraft:armorer",
        "minecraft:butcher",
        "minecraft:cartographer",
        "minecraft:cleric",
        "minecraft:farmer",
        "minecraft:fisherman",
        "minecraft:fletcher",
        "minecraft:leatherworker",
        "minecraft:librarian",
        "minecraft:mason",
        "minecraft:shepherd",
        "minecraft:toolsmith",
        "minecraft:weaponsmith",
        "minecraft:home",
        "minecraft:meeting",
        "minecraft:beehive",
        "minecraft:bee_nest",
        "minecraft:nether_portal",
        "minecraft:lodestone",
        "minecraft:test_instance",
        "minecraft:lightning_rod",
    ]
    .into_iter()
    .enumerate()
    .map(|(id, name)| (name.to_owned(), id as i32))
    .collect();

    let mut all_tag_paths = Vec::<(String, String, String)>::new();
    let tag_group_specs = [
        ("minecraft:block", "block"),
        ("minecraft:item", "item"),
        ("minecraft:entity_type", "entity_type"),
        ("minecraft:fluid", "fluid"),
        ("minecraft:damage_type", "damage_type"),
        ("minecraft:worldgen/biome", "worldgen/biome"),
        ("minecraft:enchantment", "enchantment"),
        ("minecraft:instrument", "instrument"),
        ("minecraft:timeline", "timeline"),
        ("minecraft:banner_pattern", "banner_pattern"),
        ("minecraft:painting_variant", "painting_variant"),
        ("minecraft:potion", "potion"),
        ("minecraft:game_event", "game_event"),
        ("minecraft:dialog", "dialog"),
        ("minecraft:point_of_interest_type", "point_of_interest_type"),
    ];
    for (reg_key, dir_name) in tag_group_specs {
        let prefix = format!("assets/datapack/data/minecraft/tags/{dir_name}");
        let strip_prefix = format!("{prefix}/");
        for path in git_ls_tree(&prefix)? {
            if let Some(rest) = path.strip_prefix(&strip_prefix)
                && let Some(stem) = rest.strip_suffix(".json")
            {
                all_tag_paths.push((reg_key.to_owned(), format!("minecraft:{stem}"), path));
            }
        }
    }
    let path_refs: Vec<&str> = all_tag_paths.iter().map(|(_, _, p)| p.as_str()).collect();
    let tag_blobs = git_cat_batch(&path_refs)?;

    let mut grouped_raw_tags = BTreeMap::<String, BTreeMap<String, Vec<String>>>::new();
    for ((reg_key, tag_name, path), blob) in all_tag_paths.into_iter().zip(tag_blobs) {
        let parsed = parse_json(&blob)?;
        let values_arr = parsed
            .get("values")
            .ok_or_else(|| format!("missing values in {path}"))?
            .as_arr()?;
        let mut values = Vec::with_capacity(values_arr.len());
        for entry in values_arr {
            values.push(entry.as_str()?.to_owned());
        }
        grouped_raw_tags
            .entry(reg_key)
            .or_default()
            .insert(tag_name, values);
    }

    for (reg_key, _) in tag_group_specs {
        let id_map = match reg_key {
            "minecraft:block" => &block_ids,
            "minecraft:item" => &item_ids,
            "minecraft:fluid" => &fluid_ids,
            "minecraft:entity_type" => &entity_ids,
            "minecraft:potion" => &potion_ids,
            "minecraft:game_event" => &game_event_ids,
            "minecraft:dialog" => &empty_ids,
            "minecraft:point_of_interest_type" => &poi_ids,
            _ => registry_entry_ids
                .get(reg_key)
                .ok_or_else(|| format!("missing 0x07 registry entry map for {reg_key}"))?,
        };
        let raw_tags = grouped_raw_tags
            .get(reg_key)
            .ok_or_else(|| format!("missing 2b0e90a6 raw tags for {reg_key}"))?;
        let wire_tags = decoded_tag_members
            .get(reg_key)
            .ok_or_else(|| format!("missing 0x0e decoded tags for {reg_key}"))?;
        assert_eq!(
            wire_tags.len(),
            raw_tags.len(),
            "tag count mismatch for {reg_key}"
        );

        let mut visiting = BTreeSet::new();
        for tag_name in raw_tags.keys() {
            let expected_ids = resolve_tag_member_ids(tag_name, raw_tags, id_map, &mut visiting)?;
            let wire_ids = wire_tags
                .get(tag_name)
                .ok_or_else(|| format!("missing wire tag {tag_name} in {reg_key}"))?;
            assert_eq!(
                wire_ids, &expected_ids,
                "tag member ID mismatch for {reg_key} {tag_name}"
            );
        }
    }

    // Also validate real parsed 0x07 RegistryData NBT compound/list structure & fields (not discarded!).
    let mut dim_nbt = Vec::new();
    let push_str_bytes = |out: &mut Vec<u8>, s: &str| {
        out.extend_from_slice(&(s.len() as u16).to_be_bytes());
        out.extend_from_slice(s.as_bytes());
    };
    dim_nbt.push(10); // TAG_Compound root
    dim_nbt.push(3); // TAG_Int min_y
    push_str_bytes(&mut dim_nbt, "min_y");
    dim_nbt.extend_from_slice(&(-64_i32).to_be_bytes());
    dim_nbt.push(3); // TAG_Int height
    push_str_bytes(&mut dim_nbt, "height");
    dim_nbt.extend_from_slice(&384_i32.to_be_bytes());
    dim_nbt.push(10); // TAG_Compound attributes
    push_str_bytes(&mut dim_nbt, "attributes");
    dim_nbt.push(1); // TAG_Byte has_skylight
    push_str_bytes(&mut dim_nbt, "has_skylight");
    dim_nbt.push(1);
    dim_nbt.push(0); // TAG_End attributes
    dim_nbt.push(9); // TAG_List tags
    push_str_bytes(&mut dim_nbt, "timelines");
    dim_nbt.push(8); // TAG_String elements
    dim_nbt.extend_from_slice(&2_i32.to_be_bytes());
    push_str_bytes(&mut dim_nbt, "minecraft:day");
    push_str_bytes(&mut dim_nbt, "minecraft:moon");
    dim_nbt.push(0); // TAG_End root

    let nbt_val = NbtValue::from_encoded(&dim_nbt, limits.nested).map_err(dbg_err)?;
    let reg_payload = encode_registry_data(
        RegistryInput {
            registry: "minecraft:dimension_type",
            entries: &[RegistryEntryInput {
                name: "minecraft:overworld",
                value: nbt_val,
            }],
        },
        limits.nested,
    )
    .map_err(dbg_err)?;
    let decoded_reg = configuration_nested::decode_clientbound(0x07, &reg_payload, limits.nested)
        .map_err(dbg_err)?;
    let ClientboundNested::RegistryData { registry, entries } = decoded_reg else {
        return Err("expected ClientboundNested::RegistryData for 0x07".to_owned());
    };
    assert_eq!(registry, "minecraft:dimension_type");
    assert_eq!(entries.len(), 1);
    let mut reg_r = Reader::new(&reg_payload);
    let decoded_reg_id = reg_r.string_utf8(str_lim).map_err(dbg_err)?;
    assert_eq!(decoded_reg_id, "minecraft:dimension_type");
    assert_eq!(reg_r.varint().map_err(dbg_err)?, 1);
    let decoded_entry_name = reg_r.string_utf8(str_lim).map_err(dbg_err)?;
    assert_eq!(decoded_entry_name, "minecraft:overworld");
    assert_eq!(reg_r.take(1, 1).map_err(dbg_err)?[0], 1);
    let parsed_dim_nbt =
        view_reader(&mut reg_r, RootMode::UnnamedNetwork, nbt_lim).map_err(dbg_err)?;
    assert!(reg_r.remaining().is_empty());
    validate_registry_nbt_root(&parsed_dim_nbt, decoded_reg_id, decoded_entry_name)?;
    let ValueView::Compound(dim_comp) = parsed_dim_nbt.value else {
        return Err("expected dimension_type root compound".to_owned());
    };
    assert_eq!(
        dim_comp.find_unique(b"min_y").map_err(dbg_err)?,
        Some(ValueView::Int(-64))
    );
    assert_eq!(
        dim_comp.find_unique(b"height").map_err(dbg_err)?,
        Some(ValueView::Int(384))
    );
    let Some(ValueView::Compound(attr_comp)) =
        dim_comp.find_unique(b"attributes").map_err(dbg_err)?
    else {
        return Err("missing attributes compound".to_owned());
    };
    assert_eq!(
        attr_comp.find_unique(b"has_skylight").map_err(dbg_err)?,
        Some(ValueView::Byte(1))
    );
    let Some(ValueView::List(tl_list)) = dim_comp.find_unique(b"timelines").map_err(dbg_err)?
    else {
        return Err("missing timelines list".to_owned());
    };
    assert_eq!(tl_list.len(), 2);
    let tl_items: Vec<&[u8]> = tl_list
        .iter()
        .map(|item| match item.map_err(dbg_err)? {
            ValueView::String(s) => Ok(s),
            other => Err(format!("expected string in timelines list, got {other:?}")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        tl_items,
        vec![b"minecraft:day".as_slice(), b"minecraft:moon".as_slice()]
    );

    Ok(())
}

#[test]
fn phase_a_extended_item_components_and_play_packets_roundtrip() -> Result<(), String> {
    let items_raw = git_cat_batch(&["assets/items.json"])?;
    let items_json = parse_json(&items_raw[0])?;
    let item_id = |name: &str| -> Result<i32, String> {
        let v = items_json
            .get(name)
            .and_then(|obj| obj.get("id"))
            .ok_or_else(|| format!("missing item {name} in items.json"))?
            .as_i64()?;
        Ok(v as i32)
    };

    let diamond_sword = item_id("diamond_sword")?;
    let enchanted_book = item_id("enchanted_book")?;
    let potion_item = item_id("potion")?;
    let crossbow = item_id("crossbow")?;
    let arrow = item_id("arrow")?;
    let shulker_box = item_id("shulker_box")?;
    let white_banner = item_id("white_banner")?;
    let stone = item_id("stone")?;

    // 1. Legacy finite_default() compatibility.
    let legacy_limits = InventoryLimits::finite_default();
    let legacy_payload = InventoryPayload::Content(ContainerContent {
        state_id: 7,
        slots: core::array::from_fn(|i| {
            if i == 0 {
                Some(InventoryStack {
                    count: 1,
                    item_id: diamond_sword,
                    damage: Some(12),
                })
            } else {
                None
            }
        }),
        carried: None,
    });
    let legacy_bytes = encode_inventory_payload(&legacy_payload, legacy_limits).map_err(dbg_err)?;
    let legacy_decoded =
        decode_inventory_payload(legacy_payload.id(), &legacy_bytes, legacy_limits)
            .map_err(dbg_err)?;
    assert_eq!(legacy_decoded, legacy_payload);

    // 2. Vanilla extended components (all 12 components across real 2b0e90a6 items).
    let ext_limits = InventoryLimits::vanilla_extended();
    let rich_sword = VanillaItemStack {
        count: 1,
        item_id: diamond_sword,
        added_components: vec![
            ItemDataComponent::Damage(42),
            ItemDataComponent::CustomName(TextComponentNbt::Compound {
                text: "Sunblade".to_owned(),
                color: Some("gold".to_owned()),
                bold: Some(true),
            }),
            ItemDataComponent::Lore(vec![TextComponentNbt::Plain("Forged in 26.3".to_owned())]),
            ItemDataComponent::Enchantments(vec![(16, 5), (20, 2)]),
            ItemDataComponent::RepairCost(7),
            ItemDataComponent::DyedColor(0x11_22_33),
            ItemDataComponent::Trim(ArmorTrimData {
                material: RegistryOrDirect::Reference(3),
                pattern: RegistryOrDirect::Reference(8),
            }),
        ],
        removed_components: vec![DATA_COMPONENT_ENCHANTMENTS],
    };
    let book_stack = VanillaItemStack {
        count: 1,
        item_id: enchanted_book,
        added_components: vec![ItemDataComponent::StoredEnchantments(vec![(33, 1)])],
        removed_components: Vec::new(),
    };
    let potion_stack = VanillaItemStack {
        count: 1,
        item_id: potion_item,
        added_components: vec![ItemDataComponent::PotionContents(PotionContentsData {
            potion_id: Some(34),
            custom_color: Some(0xAA_33_FF),
            custom_effects: vec![MobEffectInstanceWire {
                effect_id: 4,
                details: MobEffectDetails {
                    amplifier: 1,
                    duration: 1200,
                    ambient: false,
                    show_particles: true,
                    show_icon: true,
                    hidden_effect: None,
                },
            }],
            custom_name: Some("strength_ii".to_owned()),
        })],
        removed_components: Vec::new(),
    };
    let loaded_crossbow = VanillaItemStack {
        count: 1,
        item_id: crossbow,
        added_components: vec![ItemDataComponent::ChargedProjectiles(vec![
            VanillaItemStack {
                count: 1,
                item_id: arrow,
                added_components: Vec::new(),
                removed_components: Vec::new(),
            },
        ])],
        removed_components: Vec::new(),
    };
    let banner_stack = VanillaItemStack {
        count: 1,
        item_id: white_banner,
        added_components: vec![ItemDataComponent::BannerPatterns(vec![
            BannerPatternLayerData {
                pattern: RegistryOrDirect::Reference(4),
                color: 11,
            },
        ])],
        removed_components: Vec::new(),
    };
    let shulker_stack = VanillaItemStack {
        count: 1,
        item_id: shulker_box,
        added_components: vec![ItemDataComponent::Container(vec![
            Some(VanillaItemStack {
                count: 64,
                item_id: stone,
                added_components: Vec::new(),
                removed_components: Vec::new(),
            }),
            None,
        ])],
        removed_components: Vec::new(),
    };

    for st in [
        &rich_sword,
        &book_stack,
        &potion_stack,
        &loaded_crossbow,
        &banner_stack,
        &shulker_stack,
    ] {
        let enc = encode_vanilla_optional_stack(Some(st), ext_limits).map_err(dbg_err)?;
        let dec = decode_vanilla_optional_stack(&enc, ext_limits).map_err(dbg_err)?;
        assert_eq!(dec.as_ref(), Some(st));
    }

    let vcontent = VanillaContainerContent {
        container_id: 3,
        state_id: 19,
        slots: vec![
            Some(rich_sword.clone()),
            Some(book_stack),
            Some(potion_stack),
            Some(loaded_crossbow),
            Some(banner_stack),
            Some(shulker_stack),
            None,
        ],
        carried: None,
    };
    let vc_bytes = encode_vanilla_container_content(&vcontent, ext_limits).map_err(dbg_err)?;
    assert_eq!(
        decode_vanilla_container_content(&vc_bytes, ext_limits).map_err(dbg_err)?,
        vcontent
    );

    let vslot = VanillaContainerSlot {
        container_id: 3,
        state_id: 20,
        slot: 0,
        stack: Some(rich_sword),
    };
    let vs_bytes = encode_vanilla_container_slot(&vslot, ext_limits).map_err(dbg_err)?;
    assert_eq!(
        decode_vanilla_container_slot(&vs_bytes, ext_limits).map_err(dbg_err)?,
        vslot
    );

    let hashed = HashedItemStack {
        item_id: diamond_sword,
        count: 1,
        added_components: vec![
            (DATA_COMPONENT_DAMAGE, 42),
            (DATA_COMPONENT_CUSTOM_NAME, 1),
            (DATA_COMPONENT_LORE, 2),
            (DATA_COMPONENT_ENCHANTMENTS, 3),
            (DATA_COMPONENT_REPAIR_COST, 4),
            (DATA_COMPONENT_STORED_ENCHANTMENTS, 5),
            (DATA_COMPONENT_DYED_COLOR, 6),
            (DATA_COMPONENT_CHARGED_PROJECTILES, 7),
            (DATA_COMPONENT_POTION_CONTENTS, 8),
            (DATA_COMPONENT_TRIM, 9),
            (DATA_COMPONENT_BANNER_PATTERNS, 10),
            (DATA_COMPONENT_CONTAINER, 11),
        ],
        removed_components: vec![DATA_COMPONENT_REPAIR_COST],
    };
    let h_bytes = encode_hashed_stack(Some(&hashed), ext_limits).map_err(dbg_err)?;
    assert_eq!(
        decode_hashed_stack(&h_bytes, ext_limits).map_err(dbg_err)?,
        Some(hashed)
    );

    // 3. Play packet round-trips across all required Phase A/C/D/E serverbound & clientbound IDs.
    let serverbound_packets = vec![
        ServerboundMultiplayer::ContainerButtonClick {
            container_id: 2,
            button_id: 1,
        },
        ServerboundMultiplayer::MoveVehicle {
            position: [12.5, 64.0, -3.25],
            y_rot: 90.0,
            x_rot: 0.0,
            on_ground: true,
        },
        ServerboundMultiplayer::PaddleBoat {
            left: true,
            right: false,
        },
        ServerboundMultiplayer::PlaceRecipe {
            container_id: 1,
            recipe_display_id: 42,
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
            name: "Renamed Blade".to_owned(),
        },
        ServerboundMultiplayer::SelectTrade { slot: 3 },
        ServerboundMultiplayer::SetCarriedItem { slot: 4 },
        ServerboundMultiplayer::UseItemOn {
            hand: Hand::Main,
            hit: BlockHitResult {
                block_pos: [10, 64, -5],
                direction: Direction::Up,
                location: [0.5, 1.0, 0.5],
                inside: false,
                world_border: false,
            },
            sequence: 7,
        },
        ServerboundMultiplayer::UseItem {
            hand: Hand::Off,
            sequence: 8,
            y_rot: 45.0,
            x_rot: -15.0,
        },
        ServerboundMultiplayer::ChatCommand {
            command: "time set day".to_owned(),
        },
        ServerboundMultiplayer::Chat {
            message: "hello ironleaf".to_owned(),
            timestamp_ms: 1_700_000_000_000,
            salt: 99,
            signature: None,
            last_seen_offset: 0,
            last_seen_acknowledged: [0; 3],
            last_seen_checksum: 0,
        },
    ];
    for pkt in &serverbound_packets {
        let encoded = encode_serverbound(pkt)
            .map_err(|e| format!("encode_serverbound 0x{:02x}: {e:?}", pkt.id()))?;
        let decoded = decode_serverbound(pkt.id(), &encoded)
            .map_err(|e| format!("decode_serverbound 0x{:02x}: {e:?}", pkt.id()))?;
        assert_eq!(&decoded, pkt, "serverbound id 0x{:02x}", pkt.id());
    }

    let clientbound_packets = vec![
        ClientboundMultiplayer::ContainerClose { container_id: 2 },
        ClientboundMultiplayer::EntityEvent {
            entity_id: 15,
            event_id: 2,
        },
        ClientboundMultiplayer::EntityPositionSync {
            entity_id: 15,
            position: [1.5, 65.0, 2.5],
            yaw: 180.0,
            pitch: 10.0,
            on_ground: true,
        },
        ClientboundMultiplayer::GameEvent {
            event_id: 13,
            param: 0.0,
        },
        ClientboundMultiplayer::HurtAnimation {
            entity_id: 15,
            yaw: 45.0,
        },
        ClientboundMultiplayer::LightUpdate {
            chunk_x: 0,
            chunk_z: -1,
            sky_y_mask: 0b11,
            block_y_mask: 0b01,
            empty_sky_y_mask: 0,
            empty_block_y_mask: 0,
            sky_updates: vec![vec![0xFF; 2048], vec![0xAA; 2048]],
            block_updates: vec![vec![0x11; 2048]],
        },
        ClientboundMultiplayer::BlockEntityData {
            pos: [3, 64, -2],
            block_entity_type: 1,
            nbt: vec![0x0a, 0x00],
        },
        ClientboundMultiplayer::BlockEvent {
            pos: [3, 64, -2],
            action_id: 1,
            action_param: 1,
            block_id: 137,
        },
        ClientboundMultiplayer::BossEvent {
            uuid: [7_u8; 16],
            operation: BossEventOperation::Add {
                name: NbtTextComponent::Plain("Ender Dragon".to_owned()),
                progress: 0.75,
                color: 5,
                overlay: 0,
                darken_screen: false,
                play_music: true,
                create_world_fog: false,
            },
        },
        ClientboundMultiplayer::Explode {
            center: [10.0, 64.0, 10.0],
            radius: 4.0,
            block_count: 12,
            player_knockback: Some([0.2, 0.5, -0.1]),
            explosion_particle: ParticleData::Simple(0),
            explosion_sound: SoundHolder::Reference(0),
            block_particles: vec![ExplosionParticleEntry {
                particle: ParticleData::Block {
                    particle_id: 1,
                    block_state_id: 1,
                },
                scaling: 1.0,
                speed: 0.5,
                weight: 1,
            }],
            play_sound: true,
        },
        ClientboundMultiplayer::MerchantOffers {
            container_id: 4,
            offers: vec![MerchantOfferWire {
                base_cost_a: MerchantItemCost {
                    item_id: diamond_sword,
                    count: 1,
                    components: Vec::new(),
                },
                result: VanillaItemStack {
                    count: 1,
                    item_id: stone,
                    added_components: Vec::new(),
                    removed_components: Vec::new(),
                },
                cost_b: None,
                out_of_stock: false,
                uses: 0,
                max_uses: 12,
                xp: 2,
                special_price_diff: 0,
                price_multiplier: 0.05,
                demand: 0,
            }],
            villager_level: 1,
            villager_xp: 0,
            show_progress: true,
            can_restock: true,
        },
        ClientboundMultiplayer::MoveVehicle {
            position: [5.0, 63.0, 5.0],
            y_rot: 45.0,
            x_rot: 0.0,
        },
        ClientboundMultiplayer::RemoveMobEffect {
            entity_id: 1,
            effect_id: 0,
        },
        ClientboundMultiplayer::Respawn(RespawnInfo {
            dimension_type: 2,
            dimension_key: "minecraft:the_nether".to_owned(),
            seed: 123456,
            game_type: 0,
            previous_game_type: Some(0),
            is_debug: false,
            is_flat: false,
            last_death_location: None,
            portal_cooldown: 300,
            sea_level: 32,
            data_to_keep: 0x03,
        }),
        ClientboundMultiplayer::SetExperience {
            progress: 0.5,
            level: 30,
            total_experience: 1395,
        },
        ClientboundMultiplayer::SetPassengers {
            vehicle_id: 100,
            passengers: vec![1, 2],
        },
        ClientboundMultiplayer::UpdateMobEffect {
            entity_id: 1,
            effect_id: 4,
            amplifier: 1,
            duration_ticks: 600,
            flags: 0x07,
        },
        ClientboundMultiplayer::UpdateRecipes {
            item_sets: vec![("minecraft:stonecutter".to_owned(), vec![stone])],
            stonecutter_recipes: vec![(
                HolderSetWire::Direct(vec![stone]),
                SlotDisplayWire::SmithingTrim {
                    base: Box::new(SlotDisplayWire::Item(diamond_sword)),
                    material: Box::new(SlotDisplayWire::Item(stone)),
                    trim_pattern: TrimPatternHolder::Reference(0),
                },
            )],
        },
    ];

    for pkt in &clientbound_packets {
        let encoded = encode_clientbound(pkt)
            .map_err(|e| format!("encode_clientbound 0x{:02x}: {e:?}", pkt.id()))?;
        let decoded = decode_clientbound(pkt.id(), &encoded)
            .map_err(|e| format!("decode_clientbound 0x{:02x}: {e:?}", pkt.id()))?;
        assert_eq!(&decoded, pkt, "clientbound id 0x{:02x}", pkt.id());
    }

    let _ = ParticleRandomization::Default;
    let _ = SoundSource::Master;

    Ok(())
}

#[test]
fn phase_a_full_mc26_3_play_packet_id_coverage_and_set_entity_data() -> Result<(), String> {
    let raw = git_cat_batch(&["assets/packets.json"])?;
    let packets_json = parse_json(&raw[0])?;
    assert_eq!(
        packets_json
            .get("version")
            .ok_or_else(|| "missing protocol version".to_owned())?
            .as_i64()?,
        777
    );

    let cb_play = packets_json
        .get("clientbound")
        .and_then(|c| c.get("play"))
        .ok_or_else(|| "missing clientbound.play".to_owned())?
        .as_obj()?;
    let sb_play = packets_json
        .get("serverbound")
        .and_then(|s| s.get("play"))
        .ok_or_else(|| "missing serverbound.play".to_owned())?
        .as_obj()?;

    assert_eq!(cb_play.len(), 144);
    assert_eq!(sb_play.len(), 69);

    let cb_expected: [(&str, i32); 144] = [
        ("bundle_delimiter", CLIENTBOUND_BUNDLE_ID),
        ("add_entity", CLIENTBOUND_ADD_ENTITY_ID),
        ("animate", CLIENTBOUND_ANIMATE_ID),
        ("award_stats", CLIENTBOUND_AWARD_STATS_ID),
        ("block_changed_ack", CLIENTBOUND_BLOCK_CHANGED_ACK_ID),
        ("block_destruction", CLIENTBOUND_BLOCK_DESTRUCTION_ID),
        ("block_entity_data", CLIENTBOUND_BLOCK_ENTITY_DATA_ID),
        ("block_event", CLIENTBOUND_BLOCK_EVENT_ID),
        ("block_update", CLIENTBOUND_BLOCK_UPDATE_ID),
        ("boss_event", CLIENTBOUND_BOSS_EVENT_ID),
        ("change_difficulty", CLIENTBOUND_CHANGE_DIFFICULTY_ID),
        ("chunk_batch_finished", CLIENTBOUND_CHUNK_BATCH_FINISHED_ID),
        ("chunk_batch_start", CLIENTBOUND_CHUNK_BATCH_START_ID),
        ("chunks_biomes", CLIENTBOUND_CHUNKS_BIOMES_ID),
        ("clear_titles", CLIENTBOUND_CLEAR_TITLES_ID),
        ("command_suggestions", CLIENTBOUND_COMMAND_SUGGESTIONS_ID),
        ("commands", CLIENTBOUND_COMMANDS_ID),
        ("container_close", CLIENTBOUND_CONTAINER_CLOSE_ID),
        (
            "container_set_content",
            CLIENTBOUND_CONTAINER_SET_CONTENT_ID,
        ),
        ("container_set_data", CLIENTBOUND_CONTAINER_SET_DATA_ID),
        ("container_set_slot", CLIENTBOUND_CONTAINER_SET_SLOT_ID),
        ("cookie_request", CLIENTBOUND_COOKIE_REQUEST_ID),
        ("cooldown", CLIENTBOUND_COOLDOWN_ID),
        (
            "custom_chat_completions",
            CLIENTBOUND_CUSTOM_CHAT_COMPLETIONS_ID,
        ),
        ("custom_payload", CLIENTBOUND_CUSTOM_PAYLOAD_ID),
        ("damage_event", CLIENTBOUND_DAMAGE_EVENT_ID),
        ("debug/block_value", CLIENTBOUND_DEBUG_BLOCK_VALUE_ID),
        ("debug/chunk_value", CLIENTBOUND_DEBUG_CHUNK_VALUE_ID),
        ("debug/entity_value", CLIENTBOUND_DEBUG_ENTITY_VALUE_ID),
        ("debug/event", CLIENTBOUND_DEBUG_EVENT_ID),
        ("debug_sample", CLIENTBOUND_DEBUG_SAMPLE_ID),
        ("delete_chat", CLIENTBOUND_DELETE_CHAT_ID),
        ("disconnect", CLIENTBOUND_DISCONNECT_ID),
        ("disguised_chat", CLIENTBOUND_DISGUISED_CHAT_ID),
        ("entity_event", CLIENTBOUND_ENTITY_EVENT_ID),
        ("entity_position_sync", CLIENTBOUND_ENTITY_POSITION_SYNC_ID),
        ("explode", CLIENTBOUND_EXPLODE_ID),
        ("add_transient_block", CLIENTBOUND_ADD_TRANSIENT_BLOCK_ID),
        ("forget_level_chunk", CLIENTBOUND_FORGET_LEVEL_CHUNK_ID),
        ("game_event", CLIENTBOUND_GAME_EVENT_ID),
        ("game_rule_values", CLIENTBOUND_GAME_RULE_VALUES_ID),
        (
            "game_test_highlight_pos",
            CLIENTBOUND_GAME_TEST_HIGHLIGHT_POS_ID,
        ),
        ("mount_screen_open", CLIENTBOUND_MOUNT_SCREEN_OPEN_ID),
        ("hurt_animation", CLIENTBOUND_HURT_ANIMATION_ID),
        ("initialize_border", CLIENTBOUND_INITIALIZE_BORDER_ID),
        ("keep_alive", CLIENTBOUND_KEEP_ALIVE_ID),
        (
            "level_chunk_with_light",
            CLIENTBOUND_LEVEL_CHUNK_WITH_LIGHT_ID,
        ),
        ("level_event", CLIENTBOUND_LEVEL_EVENT_ID),
        ("level_particles", CLIENTBOUND_LEVEL_PARTICLES_ID),
        ("light_update", CLIENTBOUND_LIGHT_UPDATE_ID),
        ("login", CLIENTBOUND_LOGIN_ID),
        (
            "low_disk_space_warning",
            CLIENTBOUND_LOW_DISK_SPACE_WARNING_ID,
        ),
        ("map_item_data", CLIENTBOUND_MAP_ITEM_DATA_ID),
        ("merchant_offers", CLIENTBOUND_MERCHANT_OFFERS_ID),
        ("move_entity_pos", CLIENTBOUND_MOVE_ENTITY_POS_ID),
        ("move_entity_pos_rot", CLIENTBOUND_MOVE_ENTITY_POS_ROT_ID),
        (
            "move_minecart_along_track",
            CLIENTBOUND_MOVE_MINECART_ALONG_TRACK_ID,
        ),
        ("move_entity_rot", CLIENTBOUND_MOVE_ENTITY_ROT_ID),
        ("move_vehicle", CLIENTBOUND_MOVE_VEHICLE_ID),
        ("open_book", CLIENTBOUND_OPEN_BOOK_ID),
        ("open_screen", CLIENTBOUND_OPEN_SCREEN_ID),
        ("open_sign_editor", CLIENTBOUND_OPEN_SIGN_EDITOR_ID),
        ("ping", CLIENTBOUND_PING_ID),
        ("pong_response", CLIENTBOUND_PONG_RESPONSE_ID),
        ("place_ghost_recipe", CLIENTBOUND_PLACE_GHOST_RECIPE_ID),
        ("player_abilities", CLIENTBOUND_PLAYER_ABILITIES_ID),
        ("player_chat", CLIENTBOUND_PLAYER_CHAT_ID),
        ("player_combat_end", CLIENTBOUND_PLAYER_COMBAT_END_ID),
        ("player_combat_enter", CLIENTBOUND_PLAYER_COMBAT_ENTER_ID),
        ("player_combat_kill", CLIENTBOUND_PLAYER_COMBAT_KILL_ID),
        ("player_info_remove", CLIENTBOUND_PLAYER_INFO_REMOVE_ID),
        ("player_info_update", CLIENTBOUND_PLAYER_INFO_UPDATE_ID),
        ("player_look_at", CLIENTBOUND_PLAYER_LOOK_AT_ID),
        ("player_position", CLIENTBOUND_PLAYER_POSITION_ID),
        ("player_rotation", CLIENTBOUND_PLAYER_ROTATION_ID),
        ("recipe_book_add", CLIENTBOUND_RECIPE_BOOK_ADD_ID),
        ("recipe_book_remove", CLIENTBOUND_RECIPE_BOOK_REMOVE_ID),
        ("recipe_book_settings", CLIENTBOUND_RECIPE_BOOK_SETTINGS_ID),
        ("remove_entities", CLIENTBOUND_REMOVE_ENTITIES_ID),
        ("remove_mob_effect", CLIENTBOUND_REMOVE_MOB_EFFECT_ID),
        ("reset_score", CLIENTBOUND_RESET_SCORE_ID),
        ("resource_pack_pop", CLIENTBOUND_RESOURCE_PACK_POP_ID),
        ("resource_pack_push", CLIENTBOUND_RESOURCE_PACK_PUSH_ID),
        ("post_effects", CLIENTBOUND_POST_EFFECTS_ID),
        ("respawn", CLIENTBOUND_RESPAWN_ID),
        ("rotate_head", CLIENTBOUND_ROTATE_HEAD_ID),
        (
            "section_blocks_update",
            CLIENTBOUND_SECTION_BLOCKS_UPDATE_ID,
        ),
        (
            "select_advancements_tab",
            CLIENTBOUND_SELECT_ADVANCEMENTS_TAB_ID,
        ),
        ("server_data", CLIENTBOUND_SERVER_DATA_ID),
        ("set_action_bar_text", CLIENTBOUND_SET_ACTION_BAR_TEXT_ID),
        ("set_border_center", CLIENTBOUND_SET_BORDER_CENTER_ID),
        ("set_border_lerp_size", CLIENTBOUND_SET_BORDER_LERP_SIZE_ID),
        ("set_border_size", CLIENTBOUND_SET_BORDER_SIZE_ID),
        (
            "set_border_warning_delay",
            CLIENTBOUND_SET_BORDER_WARNING_DELAY_ID,
        ),
        (
            "set_border_warning_distance",
            CLIENTBOUND_SET_BORDER_WARNING_DISTANCE_ID,
        ),
        ("set_camera", CLIENTBOUND_SET_CAMERA_ID),
        (
            "set_chunk_cache_center",
            CLIENTBOUND_SET_CHUNK_CACHE_CENTER_ID,
        ),
        (
            "set_chunk_cache_radius",
            CLIENTBOUND_SET_CHUNK_CACHE_RADIUS_ID,
        ),
        ("set_cursor_item", CLIENTBOUND_SET_CURSOR_ITEM_ID),
        (
            "set_default_spawn_position",
            CLIENTBOUND_SET_DEFAULT_SPAWN_POSITION_ID,
        ),
        (
            "set_display_objective",
            CLIENTBOUND_SET_DISPLAY_OBJECTIVE_ID,
        ),
        ("set_entity_data", CLIENTBOUND_SET_ENTITY_DATA_ID),
        ("set_entity_link", CLIENTBOUND_SET_ENTITY_LINK_ID),
        ("set_entity_motion", CLIENTBOUND_SET_ENTITY_MOTION_ID),
        ("set_equipment", CLIENTBOUND_SET_EQUIPMENT_ID),
        ("set_experience", CLIENTBOUND_SET_EXPERIENCE_ID),
        ("set_health", CLIENTBOUND_SET_HEALTH_ID),
        ("set_held_slot", CLIENTBOUND_SET_HELD_SLOT_ID),
        ("set_objective", CLIENTBOUND_SET_OBJECTIVE_ID),
        ("set_passengers", CLIENTBOUND_SET_PASSENGERS_ID),
        ("set_player_inventory", CLIENTBOUND_SET_PLAYER_INVENTORY_ID),
        ("set_player_team", CLIENTBOUND_SET_PLAYER_TEAM_ID),
        ("set_score", CLIENTBOUND_SET_SCORE_ID),
        (
            "set_simulation_distance",
            CLIENTBOUND_SET_SIMULATION_DISTANCE_ID,
        ),
        ("set_subtitle_text", CLIENTBOUND_SET_SUBTITLE_TEXT_ID),
        ("set_time", CLIENTBOUND_SET_TIME_ID),
        ("set_title_text", CLIENTBOUND_SET_TITLE_TEXT_ID),
        ("set_titles_animation", CLIENTBOUND_SET_TITLES_ANIMATION_ID),
        ("sound_entity", CLIENTBOUND_SOUND_ENTITY_ID),
        ("sound", CLIENTBOUND_SOUND_ID),
        ("start_configuration", CLIENTBOUND_START_CONFIGURATION_ID),
        ("stop_sound", CLIENTBOUND_STOP_SOUND_ID),
        ("store_cookie", CLIENTBOUND_STORE_COOKIE_ID),
        ("swing_animation", CLIENTBOUND_SWING_ANIMATION_ID),
        ("system_chat", CLIENTBOUND_SYSTEM_CHAT_ID),
        ("tab_list", CLIENTBOUND_TAB_LIST_ID),
        ("tag_query", CLIENTBOUND_TAG_QUERY_ID),
        ("take_item_entity", CLIENTBOUND_TAKE_ITEM_ENTITY_ID),
        ("teleport_entity", CLIENTBOUND_TELEPORT_ENTITY_ID),
        (
            "test_instance_block_status",
            CLIENTBOUND_TEST_INSTANCE_BLOCK_STATUS_ID,
        ),
        ("ticking_state", CLIENTBOUND_TICKING_STATE_ID),
        ("ticking_step", CLIENTBOUND_TICKING_STEP_ID),
        ("transfer", CLIENTBOUND_TRANSFER_ID),
        ("update_advancements", CLIENTBOUND_UPDATE_ADVANCEMENTS_ID),
        ("update_attributes", CLIENTBOUND_UPDATE_ATTRIBUTES_ID),
        ("update_mob_effect", CLIENTBOUND_UPDATE_MOB_EFFECT_ID),
        ("update_recipes", CLIENTBOUND_UPDATE_RECIPES_ID),
        ("update_tags", CLIENTBOUND_UPDATE_TAGS_ID),
        ("projectile_power", CLIENTBOUND_PROJECTILE_POWER_ID),
        (
            "custom_report_details",
            CLIENTBOUND_CUSTOM_REPORT_DETAILS_ID,
        ),
        ("server_links", CLIENTBOUND_SERVER_LINKS_ID),
        ("waypoint", CLIENTBOUND_WAYPOINT_ID),
        ("clear_dialog", CLIENTBOUND_CLEAR_DIALOG_ID),
        ("show_dialog", CLIENTBOUND_SHOW_DIALOG_ID),
    ];
    let mut cb_seen = [false; 144];
    for (idx, (name, val)) in cb_play.iter().enumerate() {
        let wire_id = val.as_i64()? as i32;
        assert_eq!(wire_id, idx as i32, "CB play id order mismatch for {name}");
        assert_eq!(cb_expected[idx].0, name, "CB play name mismatch at {idx}");
        assert_eq!(
            cb_expected[idx].1, wire_id,
            "CB constant mismatch for {name}"
        );
        cb_seen[wire_id as usize] = true;
    }
    assert!(cb_seen.into_iter().all(|b| b));
    assert_eq!(CLIENTBOUND_SET_ENTITY_DATA_ID, 0x65);
    assert_eq!(CLIENTBOUND_SHOW_DIALOG_ID, 0x8f);
    assert_eq!(
        decode_clientbound(0x90, &[]),
        Err(MultiplayerPacketError::UnknownPacketId(0x90))
    );

    let sb_expected: [(&str, i32); 69] = [
        ("accept_teleportation", SERVERBOUND_ACCEPT_TELEPORTATION_ID),
        ("attack", SERVERBOUND_ATTACK_ID),
        (
            "block_entity_tag_query",
            SERVERBOUND_BLOCK_ENTITY_TAG_QUERY_ID,
        ),
        ("bundle_item_selected", SERVERBOUND_BUNDLE_ITEM_SELECTED_ID),
        ("change_difficulty", SERVERBOUND_CHANGE_DIFFICULTY_ID),
        ("change_game_mode", SERVERBOUND_CHANGE_GAME_MODE_ID),
        ("chat_ack", SERVERBOUND_CHAT_ACK_ID),
        ("chat_command", SERVERBOUND_CHAT_COMMAND_ID),
        ("chat_command_signed", SERVERBOUND_CHAT_COMMAND_SIGNED_ID),
        ("chat", SERVERBOUND_CHAT_ID),
        ("chat_session_update", SERVERBOUND_CHAT_SESSION_UPDATE_ID),
        ("chunk_batch_received", SERVERBOUND_CHUNK_BATCH_RECEIVED_ID),
        ("client_command", SERVERBOUND_CLIENT_COMMAND_ID),
        ("client_tick_end", SERVERBOUND_CLIENT_TICK_END_ID),
        ("client_information", SERVERBOUND_CLIENT_INFORMATION_ID),
        ("command_suggestion", SERVERBOUND_COMMAND_SUGGESTION_ID),
        (
            "configuration_acknowledged",
            SERVERBOUND_CONFIGURATION_ACKNOWLEDGED_ID,
        ),
        (
            "container_button_click",
            SERVERBOUND_CONTAINER_BUTTON_CLICK_ID,
        ),
        ("container_click", SERVERBOUND_CONTAINER_CLICK_ID),
        ("container_close", SERVERBOUND_CONTAINER_CLOSE_ID),
        (
            "container_slot_state_changed",
            SERVERBOUND_CONTAINER_SLOT_STATE_CHANGED_ID,
        ),
        ("cookie_response", SERVERBOUND_COOKIE_RESPONSE_ID),
        ("custom_payload", SERVERBOUND_CUSTOM_PAYLOAD_ID),
        (
            "debug_subscription_request",
            SERVERBOUND_DEBUG_SUBSCRIPTION_REQUEST_ID,
        ),
        ("edit_book", SERVERBOUND_EDIT_BOOK_ID),
        ("entity_tag_query", SERVERBOUND_ENTITY_TAG_QUERY_ID),
        ("interact", SERVERBOUND_INTERACT_ID),
        ("jigsaw_generate", SERVERBOUND_JIGSAW_GENERATE_ID),
        ("keep_alive", SERVERBOUND_KEEP_ALIVE_ID),
        ("lock_difficulty", SERVERBOUND_LOCK_DIFFICULTY_ID),
        ("move_player_pos", SERVERBOUND_MOVE_PLAYER_POS_ID),
        ("move_player_pos_rot", SERVERBOUND_MOVE_PLAYER_POS_ROT_ID),
        ("move_player_rot", SERVERBOUND_MOVE_PLAYER_ROT_ID),
        (
            "move_player_status_only",
            SERVERBOUND_MOVE_PLAYER_STATUS_ONLY_ID,
        ),
        ("move_vehicle", SERVERBOUND_MOVE_VEHICLE_ID),
        ("paddle_boat", SERVERBOUND_PADDLE_BOAT_ID),
        ("pick_item_from_block", SERVERBOUND_PICK_ITEM_FROM_BLOCK_ID),
        (
            "pick_item_from_entity",
            SERVERBOUND_PICK_ITEM_FROM_ENTITY_ID,
        ),
        ("ping_request", SERVERBOUND_PING_REQUEST_ID),
        ("place_recipe", SERVERBOUND_PLACE_RECIPE_ID),
        ("player_abilities", SERVERBOUND_PLAYER_ABILITIES_ID),
        ("player_action", SERVERBOUND_PLAYER_ACTION_ID),
        ("player_command", SERVERBOUND_PLAYER_COMMAND_ID),
        ("player_input", SERVERBOUND_PLAYER_INPUT_ID),
        ("player_loaded", SERVERBOUND_PLAYER_LOADED_ID),
        ("pong", SERVERBOUND_PONG_ID),
        ("punch", SERVERBOUND_SWING_ID),
        (
            "recipe_book_change_settings",
            SERVERBOUND_RECIPE_BOOK_CHANGE_SETTINGS_ID,
        ),
        (
            "recipe_book_seen_recipe",
            SERVERBOUND_RECIPE_BOOK_SEEN_RECIPE_ID,
        ),
        ("rename_item", SERVERBOUND_RENAME_ITEM_ID),
        ("resource_pack", SERVERBOUND_RESOURCE_PACK_ID),
        ("seen_advancements", SERVERBOUND_SEEN_ADVANCEMENTS_ID),
        ("select_trade", SERVERBOUND_SELECT_TRADE_ID),
        ("set_beacon", SERVERBOUND_SET_BEACON_ID),
        ("set_carried_item", SERVERBOUND_SET_CARRIED_ITEM_ID),
        ("set_command_block", SERVERBOUND_SET_COMMAND_BLOCK_ID),
        ("set_command_minecart", SERVERBOUND_SET_COMMAND_MINECART_ID),
        (
            "set_creative_mode_slot",
            SERVERBOUND_SET_CREATIVE_MODE_SLOT_ID,
        ),
        ("set_game_rule", SERVERBOUND_SET_GAME_RULE_ID),
        ("set_jigsaw_block", SERVERBOUND_SET_JIGSAW_BLOCK_ID),
        ("set_structure_block", SERVERBOUND_SET_STRUCTURE_BLOCK_ID),
        ("set_test_block", SERVERBOUND_SET_TEST_BLOCK_ID),
        ("sign_update", SERVERBOUND_SIGN_UPDATE_ID),
        ("spectator_action", SERVERBOUND_SPECTATOR_ACTION_ID),
        ("teleport_to_entity", SERVERBOUND_TELEPORT_TO_ENTITY_ID),
        (
            "test_instance_block_action",
            SERVERBOUND_TEST_INSTANCE_BLOCK_ACTION_ID,
        ),
        ("use_item_on", SERVERBOUND_USE_ITEM_ON_ID),
        ("use_item", SERVERBOUND_USE_ITEM_ID),
        ("custom_click_action", SERVERBOUND_CUSTOM_CLICK_ACTION_ID),
    ];
    let mut sb_seen = [false; 69];
    for (idx, (name, val)) in sb_play.iter().enumerate() {
        let wire_id = val.as_i64()? as i32;
        assert_eq!(wire_id, idx as i32, "SB play id order mismatch for {name}");
        assert_eq!(sb_expected[idx].0, name, "SB play name mismatch at {idx}");
        assert_eq!(
            sb_expected[idx].1, wire_id,
            "SB constant mismatch for {name}"
        );
        sb_seen[wire_id as usize] = true;
    }
    assert!(sb_seen.into_iter().all(|b| b));
    assert_eq!(SERVERBOUND_USE_ITEM_ON_ID, 0x42);
    assert_eq!(SERVERBOUND_CUSTOM_CLICK_ACTION_ID, 0x44);
    assert_eq!(
        decode_serverbound(0x45, &[]),
        Err(MultiplayerPacketError::UnknownPacketId(0x45))
    );

    // Explicitly round-trip SetEntityData (0x65) across multiple serializer types + EOF marker.
    let set_entity_data = ClientboundMultiplayer::SetEntityData {
        entity_id: 77,
        entries: vec![
            EntityDataEntry::entity_flags(true, false, true, false, false, true, false),
            EntityDataEntry::new(1, EntityDataValue::Int(300)),
            EntityDataEntry::new(
                2,
                EntityDataValue::OptionalComponent(Some(NbtTextComponent::literal("Guardian"))),
            ),
            EntityDataEntry::new(5, EntityDataValue::Boolean(true)),
            EntityDataEntry::new(6, EntityDataValue::Pose(EntityPose::Crouching)),
            EntityDataEntry::new(9, EntityDataValue::Float(18.5)),
        ],
    };
    assert_eq!(set_entity_data.id(), 0x65);
    let sed_bytes = encode_clientbound(&set_entity_data).map_err(dbg_err)?;
    assert_eq!(sed_bytes.last().copied(), Some(0xff));
    assert_eq!(
        decode_clientbound(CLIENTBOUND_SET_ENTITY_DATA_ID, &sed_bytes).map_err(dbg_err)?,
        set_entity_data
    );

    // Also round-trip boundary packets (0x00 BundleDelimiter, 0x8f ShowDialog, SB 0x00 & 0x44).
    for pkt in [
        ClientboundMultiplayer::BundleDelimiter,
        ClientboundMultiplayer::ClearDialog,
    ] {
        let bytes = encode_clientbound(&pkt).map_err(dbg_err)?;
        assert_eq!(decode_clientbound(pkt.id(), &bytes).map_err(dbg_err)?, pkt);
    }
    for pkt in [
        ServerboundMultiplayer::AcceptTeleportation {
            id: 5,
            x: 1.0,
            y: 64.0,
            z: -2.0,
            y_rot: 0.0,
            x_rot: 0.0,
        },
        ServerboundMultiplayer::CustomClickAction {
            id: "ironleaf:ping".to_owned(),
            payload: Some(vec![0x0a, 0x00]),
        },
    ] {
        let bytes = encode_serverbound(&pkt).map_err(dbg_err)?;
        assert_eq!(decode_serverbound(pkt.id(), &bytes).map_err(dbg_err)?, pkt);
    }

    Ok(())
}
