#![forbid(unsafe_code)]

use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ironleaf_model::{
    BlockEntityRecord, BlockEntityTypeId, BlockId, BlockPos, DimensionId, EntityWorldAccess,
    FluidId, LightLookup, VanillaBlockState, VanillaItemId, WorldAccess, WorldError, blocks, items,
};
use ironleaf_sim::combat_effects::{
    AnvilItem, AttackerState, BedUseOutcome, DefenderState, EFFECT_COUNT, EFFECTS, EffectId,
    EffectSet, POTION_COUNT, POTIONS, PotionId, SHIELD_AXE_DISABLE_TICKS, TargetKind,
    TridentOutcome, anvil_combine, apply_potion, block_break_ticks, block_break_ticks_with_armor,
    bow_shot, calculate_epf, crossbow_shot, damage_after_armor, damage_after_magic_absorb,
    enchant_table_options, enchantment_from_name, is_correct_tool_for_drops, is_critical_hit,
    is_shield_blocking_frontal, is_sleep_time, level_from_total_xp, melee_attack,
    total_xp_for_level, trident_action, try_use_bed, xp_for_next_level,
};
use ironleaf_sim::entities::villager_trades::{
    VILLAGER_TRADE_COUNT, VILLAGER_TRADES, VillagerBiomeType, VillagerProfession, trade_by_key,
};
use ironleaf_sim::entities::{
    ENTITIES, ENTITY_TYPE_COUNT, EntityKindState, EntityShardManager, EntityTypeId,
    entity_from_name, entity_meta,
};
use ironleaf_sim::fluids::{
    CardinalDirection, FlowingFluidSimulator, FluidFamily, FluidRuleConfig, FluidState,
    FluidTickOutcome, FluidTickQueue, use_bucket,
};
use ironleaf_sim::loot_tables::{
    LOOT_TABLE_COUNT, LootContext, SplitMixLootRng, evaluate_loot_table_by_name, loot_table_by_name,
};
use ironleaf_sim::mob_behaviors::{
    RiderVehicleInput, apply_paddle_boat, claim_workstation, execute_villager_trade,
    generate_level_trades, interact_mount, record_gossip, restock_villager, shear_sheep,
    step_mount_control, tame_wolf, tick_shard_entities, toggle_pet_sitting, try_spawn_iron_golem,
};
use ironleaf_sim::redstone::{
    ContainerState, Direction as RedstoneDir, DispenserAction, HOPPER_TRANSFER_COOLDOWN,
    PISTON_PUSH_LIMIT, PistonStructureResolver, RedstoneEngine, RedstoneEvent,
    TORCH_BURNOUT_MAX_TOGGLES,
};
use ironleaf_sim::vanilla_recipes::{
    BREWING_DURATION_TICKS, BrewingBottle, BrewingStandState, CraftingGrid, CraftingSlotItem,
    RECIPE_COUNT, find_blasting, find_brewing_recipe, find_campfire_cooking, find_crafting_recipe,
    find_smelting, find_smithing_transform, find_smithing_trim, find_smoking, recipe_by_name,
    stonecutter_craft, stonecutter_options,
};
use ironleaf_sim::world_ticks::{
    FallingBlockManager, RandomTickEngine, RandomTickSummary, TickRng, WeatherState,
    copper_next_oxidation_state, strike_lightning,
};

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

fn git_cat_batch(paths: &[String]) -> Result<Vec<Vec<u8>>, String> {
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

    let results = std::thread::scope(|scope| -> Result<Vec<Vec<u8>>, String> {
        let writer = scope.spawn(move || -> Result<(), String> {
            for path in paths {
                writeln!(stdin, "{REF_COMMIT}:{path}")
                    .map_err(|e| format!("failed writing path {path} to git cat-file: {e}"))?;
            }
            drop(stdin);
            Ok(())
        });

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

        match writer.join() {
            Ok(res) => res?,
            Err(_) => return Err("git cat-file writer thread failed".to_owned()),
        }
        Ok(results)
    })?;

    let status = child
        .wait()
        .map_err(|e| format!("failed waiting on git cat-file: {e}"))?;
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

    fn as_bool(&self) -> Result<bool, String> {
        match self {
            Self::Bool(b) => Ok(*b),
            _ => Err("expected JSON bool".to_owned()),
        }
    }

    fn as_f64(&self) -> Result<f64, String> {
        match self {
            Self::Num(n) => Ok(*n),
            _ => Err("expected JSON number".to_owned()),
        }
    }

    fn as_i64(&self) -> Result<i64, String> {
        match self {
            Self::Num(n) => Ok(*n as i64),
            _ => Err("expected JSON number".to_owned()),
        }
    }

    fn as_str(&self) -> Result<&str, String> {
        match self {
            Self::Str(s) => Ok(s),
            _ => Err("expected JSON string".to_owned()),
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
                _ => {
                    self.pos -= 1;
                    let rest = core::str::from_utf8(&self.bytes[self.pos..])
                        .map_err(|e| format!("invalid utf8 in json string: {e}"))?;
                    let ch = rest
                        .chars()
                        .next()
                        .ok_or_else(|| "unexpected end of string".to_owned())?;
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

// ---------------------------------------------------------------------------
// Minimal In-Memory WorldAccess / LightLookup / EntityWorldAccess Harness
// ---------------------------------------------------------------------------

struct SimWorld {
    dim: DimensionId,
    blocks: HashMap<BlockPos, VanillaBlockState>,
    block_entities: HashMap<BlockPos, BlockEntityRecord>,
    scheduled_blocks: Vec<(BlockPos, u32, i8)>,
    scheduled_fluids: Vec<(BlockPos, u32, i8)>,
    world_tick: u64,
    day_time: u64,
    raining: bool,
    thundering: bool,
    sky_darkness: u8,
}

impl SimWorld {
    fn new(dim: DimensionId) -> Self {
        Self {
            dim,
            blocks: HashMap::new(),
            block_entities: HashMap::new(),
            scheduled_blocks: Vec::new(),
            scheduled_fluids: Vec::new(),
            world_tick: 0,
            day_time: 6000,
            raining: false,
            thundering: false,
            sky_darkness: 0,
        }
    }

    fn fill_floor(&mut self, y: i32, state: VanillaBlockState) {
        for x in -16..=16 {
            for z in -16..=16 {
                self.blocks.insert(BlockPos { x, y, z }, state);
            }
        }
    }
}

impl WorldAccess for SimWorld {
    fn dimension(&self) -> DimensionId {
        self.dim
    }

    fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
        if !self.geometry().contains_y(pos.y) {
            return Err(WorldError::Unavailable);
        }
        Ok(self
            .blocks
            .get(&pos)
            .copied()
            .unwrap_or(VanillaBlockState::AIR))
    }

    fn set_block(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError> {
        if !self.geometry().contains_y(pos.y) {
            return Err(WorldError::Unavailable);
        }
        let prev = self.get_block(pos)?;
        if state == VanillaBlockState::AIR {
            self.blocks.remove(&pos);
        } else {
            self.blocks.insert(pos, state);
        }
        Ok(prev)
    }

    fn get_block_entity(&self, pos: BlockPos) -> Option<&BlockEntityRecord> {
        self.block_entities.get(&pos)
    }

    fn set_block_entity(&mut self, record: BlockEntityRecord) -> Result<(), WorldError> {
        self.block_entities.insert(record.pos, record);
        Ok(())
    }

    fn remove_block_entity(&mut self, pos: BlockPos) -> Option<BlockEntityRecord> {
        self.block_entities.remove(&pos)
    }

    fn schedule_block_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        self.scheduled_blocks.push((pos, delay, priority));
    }

    fn schedule_fluid_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        self.scheduled_fluids.push((pos, delay, priority));
    }

    fn world_tick(&self) -> u64 {
        self.world_tick
    }

    fn day_time(&self) -> u64 {
        self.day_time
    }

    fn is_raining(&self) -> bool {
        self.raining
    }

    fn is_thundering(&self) -> bool {
        self.thundering
    }

    fn sky_darkness(&self) -> u8 {
        self.sky_darkness
    }
}

struct FixedLight(u8, u8);

impl LightLookup for FixedLight {
    fn sky_light(&self, _pos: BlockPos) -> u8 {
        self.0
    }

    fn block_light(&self, _pos: BlockPos) -> u8 {
        self.1
    }
}

#[derive(Default)]
struct SimEvents {
    items: Vec<(VanillaItemId, u8)>,
    xp: Vec<u32>,
    explosions: Vec<([f64; 3], f32, bool, bool)>,
    block_events: Vec<(BlockPos, u8, u8)>,
    sounds: Vec<u16>,
    level_events: Vec<u32>,
}

impl EntityWorldAccess for SimEvents {
    fn spawn_item(
        &mut self,
        _pos: [f64; 3],
        item: VanillaItemId,
        count: u8,
    ) -> Result<u64, WorldError> {
        self.items.push((item, count));
        Ok(self.items.len() as u64)
    }

    fn spawn_xp_orb(&mut self, _pos: [f64; 3], amount: u32) -> Result<u64, WorldError> {
        self.xp.push(amount);
        Ok(self.xp.len() as u64)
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

    fn emit_block_event(&mut self, pos: BlockPos, event_id: u8, param: u8) {
        self.block_events.push((pos, event_id, param));
    }

    fn emit_sound(&mut self, _pos: [f64; 3], sound_id: u16, _volume: f32, _pitch: f32) {
        self.sounds.push(sound_id);
    }

    fn emit_level_event(&mut self, _pos: BlockPos, event_id: u32, _data: i32) {
        self.level_events.push(event_id);
    }
}

fn block_state(name: &str) -> Result<VanillaBlockState, String> {
    blocks::default_state_by_name(name).ok_or_else(|| format!("missing block {name}"))
}

fn item_id(name: &str) -> Result<VanillaItemId, String> {
    items::item_from_name(name).ok_or_else(|| format!("missing item {name}"))
}

#[test]
fn phase_cd_blocks_items_entities_effects_potions_recipes_loot_trades_2b0e90a6()
-> Result<(), String> {
    let recipe_files = git_ls_tree("assets/datapack/data/minecraft/recipe")?;
    let loot_files = git_ls_tree("assets/datapack/data/minecraft/loot_table")?;
    let trade_files = git_ls_tree("assets/datapack/data/minecraft/villager_trade")?;

    assert_eq!(recipe_files.len(), RECIPE_COUNT);
    assert_eq!(loot_files.len(), LOOT_TABLE_COUNT);
    assert_eq!(trade_files.len(), VILLAGER_TRADE_COUNT);

    let mut paths = vec![
        "assets/blocks.json".to_owned(),
        "assets/items.json".to_owned(),
        "assets/entities.json".to_owned(),
        "assets/effect.json".to_owned(),
        "assets/potion.json".to_owned(),
        "assets/villager_data.json".to_owned(),
    ];
    let r_start = paths.len();
    paths.extend(recipe_files.iter().cloned());
    let _l_start = paths.len();
    paths.extend(loot_files.iter().cloned());
    let _t_start = paths.len();
    paths.extend(trade_files.iter().cloned());

    let blobs = git_cat_batch(&paths)?;

    // 1. All 1,286 blocks & 35,723 states against ironleaf_model::blocks.
    let blocks_json = parse_json(&blobs[0])?;
    let blocks_arr = blocks_json
        .get("blocks")
        .ok_or_else(|| "missing blocks array".to_owned())?
        .as_arr()?;
    assert_eq!(blocks_arr.len(), 1_286);
    let mut total_states = 0_usize;
    for b in blocks_arr {
        let bid = BlockId(b.get("id").ok_or_else(|| "block id".to_owned())?.as_i64()? as u16);
        let name = b
            .get("name")
            .ok_or_else(|| "block name".to_owned())?
            .as_str()?;
        let default_sid = b
            .get("default_state_id")
            .ok_or_else(|| "default_state_id".to_owned())?
            .as_i64()? as u32;
        let meta =
            blocks::block_meta(bid).ok_or_else(|| format!("missing block_meta for {bid:?}"))?;
        assert_eq!(meta.name, name);
        assert_eq!(meta.default_state.0, default_sid);
        assert_eq!(blocks::block_from_name(name), Some(bid));
        let states = b
            .get("states")
            .ok_or_else(|| "states".to_owned())?
            .as_arr()?;
        assert_eq!(usize::from(meta.state_count), states.len());
        for st in states {
            let sid = VanillaBlockState(
                st.get("id")
                    .ok_or_else(|| "state id".to_owned())?
                    .as_i64()? as u32,
            );
            assert_eq!(blocks::state_to_block(sid), Some(bid));
            let lum = st
                .get("luminance")
                .ok_or_else(|| "luminance".to_owned())?
                .as_i64()? as u8;
            let op = st
                .get("opacity")
                .ok_or_else(|| "opacity".to_owned())?
                .as_i64()? as u8;
            assert_eq!(blocks::luminance(sid), lum, "luminance for {name} {sid:?}");
            assert_eq!(blocks::opacity(sid), op, "opacity for {name} {sid:?}");
            total_states += 1;
        }
    }
    assert_eq!(total_states, 35_723);

    // 2. All 1,658 items against ironleaf_model::items.
    let items_json = parse_json(&blobs[1])?;
    let items_obj = items_json.as_obj()?;
    assert_eq!(items_obj.len(), 1_658);
    for (name, val) in items_obj {
        let iid = VanillaItemId(
            val.get("id")
                .ok_or_else(|| format!("item id for {name}"))?
                .as_i64()? as u32,
        );
        assert_eq!(
            items::item_from_name(name),
            Some(iid),
            "item_from_name {name}"
        );
        assert_eq!(items::item_name(iid), Some(name.as_str()));
        let comps = val
            .get("components")
            .ok_or_else(|| format!("components for {name}"))?;
        if let Some(ms) = comps.get("minecraft:max_stack_size") {
            assert_eq!(
                items::max_stack_size(iid),
                ms.as_i64()? as u8,
                "max_stack_size for {name}"
            );
        }
        if let Some(md) = comps.get("minecraft:max_damage") {
            assert_eq!(
                items::max_damage(iid),
                md.as_i64()? as u16,
                "max_damage for {name}"
            );
        }
    }

    // 3. All 161 entity types against ironleaf_sim::entities.
    let entities_json = parse_json(&blobs[2])?;
    let entities_obj = entities_json.as_obj()?;
    assert_eq!(entities_obj.len(), ENTITY_TYPE_COUNT);
    assert_eq!(ENTITIES.len(), 161);
    for (name, val) in entities_obj {
        let eid = EntityTypeId(
            val.get("id")
                .ok_or_else(|| format!("entity id for {name}"))?
                .as_i64()? as u16,
        );
        assert_eq!(entity_from_name(name), Some(eid));
        let meta = entity_meta(eid).ok_or_else(|| format!("missing entity_meta for {name}"))?;
        assert_eq!(meta.name, name);
        if let Some(mob_v) = val.get("mob") {
            assert_eq!(meta.mob, mob_v.as_bool()?, "mob flag for {name}");
        }
        if let Some(fi_v) = val.get("fire_immune") {
            assert_eq!(meta.fire_immune, fi_v.as_bool()?, "fire_immune for {name}");
        }
        let dims = val
            .get("dimension")
            .ok_or_else(|| format!("dimension for {name}"))?
            .as_arr()?;
        assert!((f64::from(meta.width) - dims[0].as_f64()?).abs() < 1e-4);
        assert!((f64::from(meta.height) - dims[1].as_f64()?).abs() < 1e-4);
    }

    // 4. All 40 effects & 46 potions & villager_data.
    let effect_json = parse_json(&blobs[3])?;
    let eff_obj = effect_json.as_obj()?;
    assert_eq!(eff_obj.len(), EFFECT_COUNT);
    assert_eq!(EFFECTS.len(), 40);
    for (name, val) in eff_obj {
        let eid = EffectId(
            val.get("id")
                .ok_or_else(|| "effect id".to_owned())?
                .as_i64()? as u8,
        );
        assert_eq!(EffectId::from_name(name), Some(eid));
    }

    let potion_json = parse_json(&blobs[4])?;
    let pot_obj = potion_json.as_obj()?;
    assert_eq!(pot_obj.len(), POTION_COUNT);
    assert_eq!(POTIONS.len(), 46);
    for (name, val) in pot_obj {
        let pid = PotionId(
            val.get("id")
                .ok_or_else(|| "potion id".to_owned())?
                .as_i64()? as u8,
        );
        assert_eq!(PotionId::from_name(name), Some(pid));
    }

    let villager_json = parse_json(&blobs[5])?;
    let profs = villager_json
        .get("professions")
        .ok_or_else(|| "missing professions".to_owned())?
        .as_obj()?;
    assert_eq!(profs.len(), 15); // none, nitwit + 13 professions

    // 5. All 2,042 recipes across 22 recipe types.
    let mut recipe_types = BTreeSet::new();
    for idx in 0..recipe_files.len() {
        let path = &recipe_files[idx];
        let stem = path
            .strip_prefix("assets/datapack/data/minecraft/recipe/")
            .and_then(|s| s.strip_suffix(".json"))
            .ok_or_else(|| format!("bad recipe path {path}"))?;
        assert!(
            recipe_by_name(stem).is_some(),
            "missing recipe_by_name({stem})"
        );
        let j = parse_json(&blobs[r_start + idx])?;
        let rtype = j
            .get("type")
            .ok_or_else(|| format!("missing type in recipe {stem}"))?
            .as_str()?;
        recipe_types.insert(rtype.to_owned());
    }
    assert_eq!(recipe_types.len(), 22);

    // 6. All 1,447 loot tables.
    for path in &loot_files {
        let stem = path
            .strip_prefix("assets/datapack/data/minecraft/loot_table/")
            .and_then(|s| s.strip_suffix(".json"))
            .ok_or_else(|| format!("bad loot_table path {path}"))?;
        assert!(
            loot_table_by_name(stem).is_some(),
            "missing loot_table_by_name({stem})"
        );
    }

    // 7. All 391 villager trades.
    assert_eq!(VILLAGER_TRADES.len(), 391);
    for path in &trade_files {
        let stem = path
            .strip_prefix("assets/datapack/data/minecraft/villager_trade/")
            .and_then(|s| s.strip_suffix(".json"))
            .ok_or_else(|| format!("bad villager_trade path {path}"))?;
        assert!(trade_by_key(stem).is_some(), "missing trade_by_key({stem})");
    }

    Ok(())
}

#[test]
fn phase_cd_properties_block_entities_fluids_and_placed_blocks_2b0e90a6() -> Result<(), String> {
    let blobs = git_cat_batch(&[
        "assets/blocks.json".to_owned(),
        "assets/properties.json".to_owned(),
        "assets/fluids.json".to_owned(),
        "assets/items.json".to_owned(),
    ])?;

    let blocks_json = parse_json(&blobs[0])?;
    let props_json = parse_json(&blobs[1])?;
    let fluids_json = parse_json(&blobs[2])?;
    let items_json = parse_json(&blobs[3])?;

    // 1. All 124 PROPERTIES schemas against assets/properties.json.
    let props_arr = props_json.as_arr()?;
    assert_eq!(props_arr.len(), 124);
    assert_eq!(blocks::PROPERTIES.len(), 124);
    let mut prop_id_by_hash = HashMap::with_capacity(124);
    for p in props_arr {
        let hash_key = p
            .get("hash_key")
            .ok_or_else(|| "missing hash_key".to_owned())?
            .as_i64()? as i32;
        let enum_name = p
            .get("enum_name")
            .ok_or_else(|| "missing enum_name".to_owned())?
            .as_str()?;
        let serialized_name = p
            .get("serialized_name")
            .ok_or_else(|| "missing serialized_name".to_owned())?
            .as_str()?;
        let ptype = p
            .get("type")
            .ok_or_else(|| "missing type".to_owned())?
            .as_str()?;

        let pid = blocks::property_by_hash(hash_key)
            .ok_or_else(|| format!("missing property_by_hash({hash_key}) for {enum_name}"))?;
        assert_eq!(
            blocks::property_by_enum_name(enum_name),
            Some(pid),
            "property_by_enum_name({enum_name})"
        );
        let schema = blocks::property_schema(pid)
            .ok_or_else(|| format!("missing property_schema for {enum_name}"))?;
        assert_eq!(schema.id, pid);
        assert_eq!(schema.hash_key, hash_key);
        assert_eq!(schema.enum_name, enum_name);
        assert_eq!(schema.serialized_name, serialized_name);

        match (ptype, &schema.kind) {
            ("boolean", blocks::PropertyKind::Boolean) => {}
            ("int", blocks::PropertyKind::Int { min, max }) => {
                let jmin = p
                    .get("min")
                    .ok_or_else(|| format!("missing min for {enum_name}"))?
                    .as_i64()?;
                let jmax = p
                    .get("max")
                    .ok_or_else(|| format!("missing max for {enum_name}"))?
                    .as_i64()?;
                assert_eq!(i64::from(*min), jmin, "min for {enum_name}");
                assert_eq!(i64::from(*max), jmax, "max for {enum_name}");
            }
            ("enum", blocks::PropertyKind::Enum(vals)) => {
                let jvals = p
                    .get("values")
                    .ok_or_else(|| format!("missing values for {enum_name}"))?
                    .as_arr()?;
                assert_eq!(vals.len(), jvals.len(), "enum values len for {enum_name}");
                for (sv, jv) in vals.iter().zip(jvals.iter()) {
                    assert_eq!(*sv, jv.as_str()?, "enum value for {enum_name}");
                }
            }
            _ => {
                return Err(format!(
                    "property kind mismatch for {enum_name}: json={ptype}, rust={:?}",
                    schema.kind
                ));
            }
        }
        prop_id_by_hash.insert(hash_key, pid);
    }
    assert_eq!(prop_id_by_hash.len(), 124);

    // 2. All 1,286 BLOCK_PROPS & pack_properties/unpack_properties across all 35,723 states.
    let blocks_arr = blocks_json
        .get("blocks")
        .ok_or_else(|| "missing blocks array".to_owned())?
        .as_arr()?;
    assert_eq!(blocks_arr.len(), 1_286);
    let mut item_to_blocks: HashMap<i64, Vec<(u16, String)>> = HashMap::new();
    let mut state_count = 0_usize;
    for b in blocks_arr {
        let bid = BlockId(b.get("id").ok_or_else(|| "block id".to_owned())?.as_i64()? as u16);
        let bname = b
            .get("name")
            .ok_or_else(|| "block name".to_owned())?
            .as_str()?;
        let j_props = b
            .get("properties")
            .ok_or_else(|| format!("missing properties for {bname}"))?
            .as_arr()?;
        let r_props = blocks::block_properties(bid);
        assert_eq!(
            r_props.len(),
            j_props.len(),
            "block_properties len for {bname}"
        );
        for (jp, &rp) in j_props.iter().zip(r_props.iter()) {
            let hk = jp.as_i64()? as i32;
            assert_eq!(
                prop_id_by_hash.get(&hk).copied(),
                Some(rp),
                "property hash {hk} mismatch for {bname}"
            );
        }

        let item_id_val = b
            .get("item_id")
            .ok_or_else(|| format!("missing item_id for {bname}"))?
            .as_i64()?;
        item_to_blocks
            .entry(item_id_val)
            .or_default()
            .push((bid.0, bname.to_owned()));

        let states = b
            .get("states")
            .ok_or_else(|| format!("missing states for {bname}"))?
            .as_arr()?;
        for st in states {
            let sid = VanillaBlockState(
                st.get("id")
                    .ok_or_else(|| "state id".to_owned())?
                    .as_i64()? as u32,
            );
            let unpacked = blocks::unpack_properties(sid)
                .ok_or_else(|| format!("unpack_properties failed for {bname} {sid:?}"))?;
            assert_eq!(unpacked.len(), r_props.len());
            let repacked = blocks::pack_properties(bid, &unpacked)
                .ok_or_else(|| format!("pack_properties failed for {bname} {sid:?}"))?;
            assert_eq!(
                repacked, sid,
                "pack/unpack roundtrip mismatch for {bname} {sid:?}"
            );
            state_count += 1;
        }
    }
    assert_eq!(state_count, 35_723);

    // 3. All 49 BLOCK_ENTITY_TYPES.
    let be_types = blocks_json
        .get("block_entity_types")
        .ok_or_else(|| "missing block_entity_types".to_owned())?
        .as_arr()?;
    assert_eq!(be_types.len(), 49);
    assert_eq!(blocks::BLOCK_ENTITY_TYPES.len(), 49);
    for (idx, jbe) in be_types.iter().enumerate() {
        let name = jbe.as_str()?;
        let id = BlockEntityTypeId(idx as u16);
        assert_eq!(blocks::block_entity_type_name(id), Some(name));
        assert_eq!(blocks::block_entity_type_from_name(name), Some(id));
        assert_eq!(
            blocks::block_entity_type_from_name(&format!("minecraft:{name}")),
            Some(id)
        );
    }

    // 4. All 5 fluids via fluid_at & fluid_to_block_state + waterlogged block state.
    let fluids_arr = fluids_json.as_arr()?;
    assert_eq!(fluids_arr.len(), 5);
    for (idx, fl) in fluids_arr.iter().enumerate() {
        let fid = FluidId(
            fl.get("id")
                .ok_or_else(|| "missing fluid id".to_owned())?
                .as_i64()? as u8,
        );
        assert_eq!(usize::from(fid.0), idx);
        let fname = fl
            .get("name")
            .ok_or_else(|| "missing fluid name".to_owned())?
            .as_str()?;
        assert_eq!(fid.name(), fname);
        let states = fl
            .get("states")
            .ok_or_else(|| format!("missing states for fluid {fname}"))?
            .as_arr()?;
        for st in states {
            let is_empty = st
                .get("is_empty")
                .ok_or_else(|| "missing is_empty".to_owned())?
                .as_bool()?;
            let is_still = st
                .get("is_still")
                .ok_or_else(|| "missing is_still".to_owned())?
                .as_bool()?;
            let level = st
                .get("level")
                .ok_or_else(|| "missing level".to_owned())?
                .as_i64()? as u8;
            let bs_id = st
                .get("block_state_id")
                .ok_or_else(|| "missing block_state_id".to_owned())?
                .as_i64()? as u32;
            let sid = VanillaBlockState(bs_id);
            if is_empty {
                assert_eq!(blocks::fluid_at(sid), None);
                assert_eq!(blocks::fluid_to_block_state(fid, level, false), sid);
            } else {
                let (got_fid, got_lvl, got_falling) = blocks::fluid_at(sid)
                    .ok_or_else(|| format!("fluid_at({bs_id}) returned None for {fname}"))?;
                assert_eq!(got_lvl, level, "fluid level mismatch for {fname} {bs_id}");
                if is_still
                    || (fid == FluidId::FLOWING_WATER && bs_id == 89)
                    || (fid == FluidId::FLOWING_LAVA && bs_id == 105)
                {
                    assert!(!got_falling);
                    let expected_still = if fid.is_water() {
                        FluidId::WATER
                    } else {
                        FluidId::LAVA
                    };
                    assert_eq!(got_fid, expected_still);
                } else {
                    assert_eq!(got_fid, fid, "fluid id mismatch for {fname} {bs_id}");
                }
                assert_eq!(
                    blocks::fluid_to_block_state(got_fid, got_lvl, got_falling),
                    sid,
                    "fluid_to_block_state roundtrip for {fname} {bs_id}"
                );
            }
        }
    }
    let oak_stairs = block_state("oak_stairs")?;
    let wl_stairs = blocks::with_waterlogged(oak_stairs, true)
        .ok_or_else(|| "oak_stairs should be waterloggable".to_owned())?;
    assert_eq!(
        blocks::fluid_at(wl_stairs),
        Some((FluidId::WATER, 8, false))
    );

    // 5. All 1,658 items placed_block parity.
    let items_obj = items_json.as_obj()?;
    assert_eq!(items_obj.len(), 1_658);
    for (name, val) in items_obj {
        let iid_i64 = val
            .get("id")
            .ok_or_else(|| format!("item id for {name}"))?
            .as_i64()?;
        let iid = VanillaItemId(iid_i64 as u32);
        let got = items::placed_block(iid);
        match item_to_blocks.get(&iid_i64) {
            None => assert_eq!(got, None, "unexpected placed_block for {name}"),
            Some(_) if iid_i64 == 0 => {
                assert_eq!(got, Some(BlockId::AIR), "placed_block for air item");
            }
            Some(cands) if cands.len() == 1 => {
                assert_eq!(
                    got,
                    Some(BlockId(cands[0].0)),
                    "placed_block for single-block item {name}"
                );
            }
            Some(cands) => {
                let expected_bid = match cands.iter().find(|(_, bname)| bname == name) {
                    Some((bid, _)) => *bid,
                    None => cands[0].0,
                };
                assert_eq!(
                    got,
                    Some(BlockId(expected_bid)),
                    "placed_block for multi-block item {name}"
                );
            }
        }
    }

    Ok(())
}

#[test]
fn phase_cd_fluids_buckets_falling_random_ticks_and_weather() -> Result<(), String> {
    let stone = block_state("stone")?;
    let water = block_state("water")?;
    let lava = block_state("lava")?;
    let cobblestone = block_state("cobblestone")?;
    let obsidian = block_state("obsidian")?;
    let sand = block_state("sand")?;
    let oak_stairs = block_state("oak_stairs")?;
    let wheat = block_state("wheat")?;
    let farmland = block_state("farmland")?;
    let copper_block = block_state("copper_block")?;
    let lightning_rod = block_state("lightning_rod")?;

    // 1. Flowing water spread + infinite water source + waterlogging + buckets.
    let mut world = SimWorld::new(DimensionId::Overworld);
    let mut events = SimEvents::default();
    let mut queue = FluidTickQueue::new();
    world.fill_floor(63, stone);

    // Waterlogged stairs roundtrip via model helper.
    let wl_stairs = blocks::with_waterlogged(oak_stairs, true)
        .ok_or_else(|| "oak_stairs should be waterloggable".to_owned())?;
    assert!(blocks::is_waterlogged(wl_stairs));

    // Bucket empty & fill.
    let water_bucket = item_id("water_bucket")?;
    let empty_bucket = item_id("bucket")?;
    let place_pos = BlockPos { x: 0, y: 64, z: 0 };
    let b_out = use_bucket(
        &mut world,
        &mut events,
        &mut queue,
        water_bucket,
        BlockPos { x: 0, y: 63, z: 0 },
        CardinalDirection::Up,
        false,
        0,
    )
    .map_err(dbg_err)?;
    assert!(b_out.success);
    assert_eq!(b_out.result_item, empty_bucket);
    assert_eq!(world.get_block(place_pos).map_err(dbg_err)?, water);

    // Advance fluid ticks: water spreads laterally across the stone floor.
    for tick in 1..=20_u64 {
        world.world_tick = tick;
        let _ = FlowingFluidSimulator::step_fluid_ticks(
            &mut world,
            &mut events,
            &mut queue,
            tick,
            FluidRuleConfig::default(),
        );
    }
    let spread = world
        .get_block(BlockPos { x: 1, y: 64, z: 0 })
        .map_err(dbg_err)?;
    assert!(
        blocks::fluid_at(spread).is_some_and(|(f, _, _)| f.is_water()),
        "water should spread to (1,64,0)"
    );

    // Infinite water source: two adjacent sources at (4,64,4) and (6,64,4) form source at (5,64,4).
    let mut inf_world = SimWorld::new(DimensionId::Overworld);
    let mut inf_events = SimEvents::default();
    inf_world.fill_floor(63, stone);
    let s1 = BlockPos { x: 4, y: 64, z: 4 };
    let s2 = BlockPos { x: 6, y: 64, z: 4 };
    let mid = BlockPos { x: 5, y: 64, z: 4 };
    inf_world.set_block(s1, water).map_err(dbg_err)?;
    inf_world.set_block(s2, water).map_err(dbg_err)?;
    let fs = FlowingFluidSimulator::get_new_liquid(
        &inf_world,
        mid,
        VanillaBlockState::AIR,
        FluidFamily::Water,
        FluidRuleConfig::default(),
    );
    assert!(
        fs.is_source(),
        "2 water source neighbors should produce source"
    );

    // Lava + water -> obsidian (source lava) & cobblestone (flowing lava).
    let mut lav_world = SimWorld::new(DimensionId::Overworld);
    lav_world.fill_floor(63, stone);
    let lav_pos = BlockPos { x: 0, y: 64, z: 0 };
    lav_world.set_block(lav_pos, lava).map_err(dbg_err)?;
    lav_world
        .set_block(BlockPos { x: 1, y: 64, z: 0 }, water)
        .map_err(dbg_err)?;
    let mut fluid_outcome = FluidTickOutcome::default();
    FlowingFluidSimulator::check_neighbor_interactions(
        &mut lav_world,
        &mut inf_events,
        lav_pos,
        &mut fluid_outcome,
    );
    assert_eq!(lav_world.get_block(lav_pos).map_err(dbg_err)?, obsidian);

    let flow_lava = FluidState::flowing(FluidFamily::Lava, 4, false).to_block_state();
    let flow_pos = BlockPos { x: 3, y: 64, z: 0 };
    lav_world.set_block(flow_pos, flow_lava).map_err(dbg_err)?;
    lav_world
        .set_block(BlockPos { x: 4, y: 64, z: 0 }, water)
        .map_err(dbg_err)?;
    FlowingFluidSimulator::check_neighbor_interactions(
        &mut lav_world,
        &mut inf_events,
        flow_pos,
        &mut fluid_outcome,
    );
    assert_eq!(lav_world.get_block(flow_pos).map_err(dbg_err)?, cobblestone);

    // 2. Falling blocks: sand falls from y=70 onto y=63 stone floor and lands at y=64.
    let mut fall_mgr = FallingBlockManager::new();
    let mut fall_world = SimWorld::new(DimensionId::Overworld);
    fall_world.fill_floor(63, stone);
    let sand_start = BlockPos { x: 2, y: 70, z: 2 };
    fall_world.set_block(sand_start, sand).map_err(dbg_err)?;
    let spawned = fall_mgr
        .spawn_falling(&mut fall_world, sand_start, sand)
        .map_err(dbg_err)?;
    assert!(spawned.is_some());
    let mut rng = TickRng::new(1234);
    let mut landed = false;
    for _ in 0..80 {
        let evs = fall_mgr.tick_all(&mut fall_world, &mut events, &mut rng);
        if !evs.is_empty() {
            landed = true;
            break;
        }
    }
    assert!(landed, "falling sand should land");
    assert_eq!(
        fall_world
            .get_block(BlockPos { x: 2, y: 64, z: 2 })
            .map_err(dbg_err)?,
        sand
    );

    // 3. Random ticks: wheat growth + copper oxidation.
    let mut rt_world = SimWorld::new(DimensionId::Overworld);
    rt_world
        .blocks
        .insert(BlockPos { x: 0, y: 63, z: 0 }, farmland);
    rt_world
        .blocks
        .insert(BlockPos { x: 0, y: 64, z: 0 }, wheat);
    let mut summary = RandomTickSummary::default();
    let rt_light = FixedLight(15, 0);
    for s in 0..200_u64 {
        let mut r = TickRng::new(s + 1);
        let st = rt_world
            .get_block(BlockPos { x: 0, y: 64, z: 0 })
            .map_err(dbg_err)?;
        RandomTickEngine::random_tick_block(
            &mut rt_world,
            &rt_light,
            &mut events,
            BlockPos { x: 0, y: 64, z: 0 },
            st,
            &mut r,
            &mut summary,
        );
    }
    let wheat_after = rt_world
        .get_block(BlockPos { x: 0, y: 64, z: 0 })
        .map_err(dbg_err)?;
    assert_ne!(
        blocks::get_property(wheat_after, "age"),
        Some("0"),
        "wheat should grow under random ticks"
    );
    assert!(copper_next_oxidation_state(copper_block).is_some());

    // 4. Weather & Lightning rod attraction + deoxidation.
    let mut weather = WeatherState::new();
    weather.set_thunder(6000);
    for _ in 0..100 {
        let _ = weather.tick_weather(&mut rng, true);
    }
    assert!(weather.is_raining());
    assert!(weather.is_thundering());

    let mut bolt_world = SimWorld::new(DimensionId::Overworld);
    bolt_world.fill_floor(63, copper_block);
    let rod_pos = BlockPos { x: 2, y: 64, z: 2 };
    bolt_world
        .set_block(rod_pos, lightning_rod)
        .map_err(dbg_err)?;
    let strike = strike_lightning(
        &mut bolt_world,
        &mut events,
        BlockPos { x: 0, y: 64, z: 0 },
        32,
        true,
        false,
        &mut rng,
    );
    assert!(strike.attracted_to_rod);
    assert_eq!(strike.struck_pos, BlockPos { x: 2, y: 65, z: 2 });

    Ok(())
}

#[test]
fn phase_cd_recipes_loot_combat_enchanting_xp_and_beds() -> Result<(), String> {
    let oak_planks = item_id("oak_planks")?;
    let stick = item_id("stick")?;
    let diamond = item_id("diamond")?;
    let diamond_pick = item_id("diamond_pickaxe")?;
    let diamond_sword = item_id("diamond_sword")?;
    let diamond_axe = item_id("diamond_axe")?;
    let copper_pick = item_id("copper_pickaxe")?;
    let iron_pick = item_id("iron_pickaxe")?;
    let netherite_ingot = item_id("netherite_ingot")?;
    let netherite_upgrade = item_id("netherite_upgrade_smithing_template")?;
    let netherite_pick = item_id("netherite_pickaxe")?;
    let raw_iron = item_id("raw_iron")?;
    let iron_ingot = item_id("iron_ingot")?;
    let beef = item_id("beef")?;
    let cooked_beef = item_id("cooked_beef")?;
    let stone_item = item_id("stone")?;
    let blaze_powder = item_id("blaze_powder")?;
    let nether_wart = item_id("nether_wart")?;
    let glass_bottle = item_id("potion")?;

    // 1. Crafting (3x3 diamond pickaxe & 2x2 sticks), Smelting/Blasting/Smoking/Campfire, Stonecutter, Smithing, Brewing.
    let pick_grid = CraftingGrid::new_3x3([
        Some(CraftingSlotItem::simple(diamond)),
        Some(CraftingSlotItem::simple(diamond)),
        Some(CraftingSlotItem::simple(diamond)),
        None,
        Some(CraftingSlotItem::simple(stick)),
        None,
        None,
        Some(CraftingSlotItem::simple(stick)),
        None,
    ]);
    let pick_out = find_crafting_recipe(&pick_grid)
        .ok_or_else(|| "missing diamond_pickaxe recipe".to_owned())?;
    assert_eq!(pick_out.item, diamond_pick);
    assert_eq!(pick_out.count, 1);

    let stick_grid = CraftingGrid::new_2x2([
        Some(CraftingSlotItem::simple(oak_planks)),
        None,
        Some(CraftingSlotItem::simple(oak_planks)),
        None,
    ]);
    let stick_out =
        find_crafting_recipe(&stick_grid).ok_or_else(|| "missing stick recipe".to_owned())?;
    assert_eq!(stick_out.item, stick);
    assert_eq!(stick_out.count, 4);

    let smelting_iron =
        find_smelting(raw_iron).ok_or_else(|| "missing smelting raw_iron".to_owned())?;
    assert_eq!(
        VanillaItemId(u32::from(smelting_iron.result_item)),
        iron_ingot
    );
    assert_eq!(smelting_iron.effective_cooking_time(), 200);

    // Blast furnace (2x speed: 100 ticks) & Smoker (2x speed: 100 ticks vs 600 campfire).
    let blast_iron =
        find_blasting(raw_iron).ok_or_else(|| "missing blasting raw_iron".to_owned())?;
    assert_eq!(VanillaItemId(u32::from(blast_iron.result_item)), iron_ingot);
    assert_eq!(blast_iron.cooking_time, 200);
    assert_eq!(blast_iron.effective_cooking_time(), 100);

    let smoke_beef = find_smoking(beef).ok_or_else(|| "missing smoking beef".to_owned())?;
    assert_eq!(
        VanillaItemId(u32::from(smoke_beef.result_item)),
        cooked_beef
    );
    assert_eq!(smoke_beef.cooking_time, 200);
    assert_eq!(smoke_beef.effective_cooking_time(), 100);

    let camp_beef =
        find_campfire_cooking(beef).ok_or_else(|| "missing campfire beef".to_owned())?;
    assert_eq!(VanillaItemId(u32::from(camp_beef.result_item)), cooked_beef);
    assert_eq!(camp_beef.effective_cooking_time(), 600);

    // Stonecutter: assert exact expected result item + count and mismatch rejection.
    let sc_opts = stonecutter_options(stone_item);
    assert!(sc_opts.len() >= 8);
    let (first_idx, first_recipe) = sc_opts[0];
    assert_eq!(
        stonecutter_craft(stone_item, first_idx),
        Some((
            VanillaItemId(u32::from(first_recipe.result_item)),
            first_recipe.result_count
        ))
    );
    assert_eq!(stonecutter_craft(beef, first_idx), None);

    assert_eq!(
        find_smithing_transform(netherite_upgrade, diamond_pick, netherite_ingot)
            .map(|r| VanillaItemId(u32::from(r.result_item))),
        Some(netherite_pick)
    );
    assert!(
        find_smithing_trim(
            item_id("coast_armor_trim_smithing_template")?,
            item_id("diamond_chestplate")?,
            diamond
        )
        .is_some()
    );

    // Brewing stand full 400-tick cycle: water -> awkward (nether_wart) -> strength (blaze_powder).
    let brewed = find_brewing_recipe(glass_bottle, PotionId::WATER, nether_wart)
        .ok_or_else(|| "missing awkward brewing recipe".to_owned())?;
    assert_eq!(brewed.output_potion, PotionId::AWKWARD.0);
    let mut stand = BrewingStandState::new();
    assert_eq!(stand.fuel_points, 0);
    stand.add_blaze_powder();
    assert_eq!(stand.fuel_points, 20);
    stand.bottles[0] = Some(BrewingBottle {
        item: glass_bottle,
        potion: PotionId::WATER,
    });
    stand.reagent = Some(nether_wart);
    for tick in 0..BREWING_DURATION_TICKS {
        let completed = stand.tick();
        assert_eq!(completed, tick + 1 == BREWING_DURATION_TICKS);
    }
    assert_eq!(stand.bottles[0].map(|b| b.potion), Some(PotionId::AWKWARD));
    assert_eq!(stand.reagent, None);
    assert_eq!(stand.fuel_points, 19);
    stand.reagent = Some(blaze_powder);
    for _ in 0..BREWING_DURATION_TICKS {
        stand.tick();
    }
    assert_eq!(stand.bottles[0].map(|b| b.potion), Some(PotionId::STRENGTH));
    assert_eq!(stand.fuel_points, 18);

    // 2. Loot table evaluation (`blocks/diamond_ore`: base diamond, Fortune III >= 2, SilkTouch -> diamond_ore).
    let diamond_ore_item = item_id("diamond_ore")?;
    let mut loot_rng = SplitMixLootRng::new(42);
    let base_ctx = LootContext {
        tool: Some(iron_pick),
        ..LootContext::default()
    };
    let base_drops = evaluate_loot_table_by_name("blocks/diamond_ore", &base_ctx, &mut loot_rng)
        .ok_or_else(|| "missing blocks/diamond_ore loot".to_owned())?;
    assert_eq!(base_drops.len(), 1);
    assert_eq!(base_drops[0].item, diamond);
    assert_eq!(base_drops[0].count, 1);

    let fortune = enchantment_from_name("fortune").ok_or_else(|| "fortune".to_owned())?;
    let fortune_ctx = LootContext {
        tool: Some(diamond_pick),
        tool_enchantments: vec![(fortune, 3)],
        ..LootContext::default()
    };
    let mut max_fortune_diamonds = 0_u8;
    for seed in 0..50_u64 {
        let mut r = SplitMixLootRng::new(seed);
        let drops = evaluate_loot_table_by_name("blocks/diamond_ore", &fortune_ctx, &mut r)
            .ok_or_else(|| "missing blocks/diamond_ore fortune loot".to_owned())?;
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].item, diamond);
        max_fortune_diamonds = max_fortune_diamonds.max(drops[0].count);
    }
    assert!(
        max_fortune_diamonds >= 2,
        "Fortune III on blocks/diamond_ore must yield >= 2 diamonds, got {max_fortune_diamonds}"
    );

    let silk_touch = enchantment_from_name("silk_touch").ok_or_else(|| "silk_touch".to_owned())?;
    let aqua_affinity =
        enchantment_from_name("aqua_affinity").ok_or_else(|| "aqua_affinity".to_owned())?;
    let silk_ctx = LootContext {
        tool: Some(iron_pick),
        tool_enchantments: vec![(silk_touch, 1)],
        ..LootContext::default()
    };
    let silk_drops = evaluate_loot_table_by_name("blocks/diamond_ore", &silk_ctx, &mut loot_rng)
        .ok_or_else(|| "missing blocks/diamond_ore silk touch loot".to_owned())?;
    assert_eq!(silk_drops.len(), 1);
    assert_eq!(silk_drops[0].item, diamond_ore_item);
    assert_eq!(silk_drops[0].count, 1);

    // 3. Tools/Armor (Wood-to-Netherite including Copper), Break Ticks, Combat, Crits, Shield Disable, Bow/Crossbow/Trident.
    let diamond_ore =
        blocks::block_from_name("diamond_ore").ok_or_else(|| "diamond_ore".to_owned())?;
    assert!(!is_correct_tool_for_drops(diamond_ore, Some(copper_pick)));
    assert!(is_correct_tool_for_drops(diamond_ore, Some(iron_pick)));
    assert!(is_correct_tool_for_drops(diamond_ore, Some(netherite_pick)));
    let eff = EffectSet::new();
    let stone_st = block_state("stone")?;
    let bedrock_st = block_state("bedrock")?;
    // Stone (hardness=1.5) with netherite_pick (speed=9.0): 1.5 * 30 / 9.0 = 5 ticks.
    assert_eq!(
        block_break_ticks(stone_st, Some(netherite_pick), 0, &eff, false, true),
        Some(5)
    );
    // Stone (hardness=1.5) with netherite_pick + Eff V (speed=35.0): ceil(1.5 * 30 / 35.0) = 2 ticks.
    assert_eq!(
        block_break_ticks(stone_st, Some(netherite_pick), 5, &eff, false, true),
        Some(2)
    );
    // In water without Aqua Affinity: 5x slower -> 25 ticks; with Aqua Affinity: 5 ticks.
    assert_eq!(
        block_break_ticks(stone_st, Some(netherite_pick), 0, &eff, true, true),
        Some(25)
    );
    assert_eq!(
        block_break_ticks_with_armor(
            stone_st,
            Some(netherite_pick),
            0,
            &[(aqua_affinity, 1)],
            &eff,
            true,
            true
        ),
        Some(5)
    );
    assert_eq!(
        block_break_ticks(bedrock_st, Some(netherite_pick), 5, &eff, false, true),
        None
    );

    let dmg = damage_after_armor(10.0, 20.0, 8.0, 0);
    assert!((dmg - 3.0).abs() < 1e-5);
    let breach_dmg = damage_after_armor(10.0, 20.0, 8.0, 4);
    assert!((breach_dmg - 9.0).abs() < 1e-5);
    let protection = enchantment_from_name("protection").ok_or_else(|| "protection".to_owned())?;
    let epf = calculate_epf(
        &[&[(protection, 4)], &[(protection, 4)]],
        ironleaf_sim::combat_effects::DamageKind::Generic,
    );
    assert_eq!(epf, 8);
    assert!(damage_after_magic_absorb(10.0, epf) < 10.0);

    let crit_attacker = AttackerState {
        on_ground: false,
        fall_distance: 0.5,
        is_climbing: false,
        in_water: false,
        is_sprinting: false,
        has_vehicle: false,
        look_dir: [1.0, 0.0, 0.0],
        pos: [0.0, 64.5, 0.0],
        effects: EffectSet::new(),
    };
    assert!(is_critical_hit(&crit_attacker, 1.0));
    let defender_shield = DefenderState {
        kind: TargetKind::Normal,
        shield_blocking: true,
        look_dir: [-1.0, 0.0, 0.0],
        pos: [1.0, 64.0, 0.0],
        ..DefenderState::default()
    };
    assert!(is_shield_blocking_frontal(
        defender_shield.look_dir,
        defender_shield.pos,
        crit_attacker.pos
    ));
    let axe_vs_shield = melee_attack(
        &crit_attacker,
        &defender_shield,
        &[],
        Some(diamond_axe),
        &[],
        20,
    );
    assert!(axe_vs_shield.blocked_by_shield);
    assert_eq!(
        axe_vs_shield.shield_disabled_ticks,
        SHIELD_AXE_DISABLE_TICKS
    );

    let power = enchantment_from_name("power").ok_or_else(|| "power".to_owned())?;
    let bshot = bow_shot(20, &[(power, 5)]).ok_or_else(|| "bow_shot".to_owned())?;
    assert!(bshot.crit);
    assert!(bshot.base_damage > 2.0);
    let multishot = enchantment_from_name("multishot").ok_or_else(|| "multishot".to_owned())?;
    let cshot = crossbow_shot(25, &[(multishot, 1)]);
    assert_eq!(cshot.projectile_count, 3);
    let riptide = enchantment_from_name("riptide").ok_or_else(|| "riptide".to_owned())?;
    let loyalty = enchantment_from_name("loyalty").ok_or_else(|| "loyalty".to_owned())?;
    let channeling = enchantment_from_name("channeling").ok_or_else(|| "channeling".to_owned())?;
    let impaling = enchantment_from_name("impaling").ok_or_else(|| "impaling".to_owned())?;
    assert_eq!(
        trident_action(9, true, false, &[(riptide, 3)]),
        TridentOutcome::NotReady
    );
    assert_eq!(
        trident_action(15, false, false, &[(riptide, 3)]),
        TridentOutcome::RiptideRequiresWater
    );
    assert_eq!(
        trident_action(15, true, false, &[(riptide, 3)]),
        TridentOutcome::RiptideLaunch {
            speed: 3.0,
            riptide_ticks: 20,
        }
    );
    assert_eq!(
        trident_action(
            15,
            false,
            true,
            &[(loyalty, 3), (channeling, 1), (impaling, 5)],
        ),
        TridentOutcome::Throw {
            base_damage: 8.0,
            loyalty_level: 3,
            channeling: true,
            impaling_level: 5,
        }
    );

    // 4. Effects, Potions, XP, Enchanting Table, Anvil, Beds.
    let mut eff_set = EffectSet::new();
    let (healed, _) = apply_potion(&mut eff_set, PotionId::STRONG_HEALING, 1.0, false);
    assert_eq!(healed, 8.0);
    assert_eq!(xp_for_next_level(0), 7);
    assert_eq!(total_xp_for_level(30), 1395);
    assert_eq!(level_from_total_xp(1395), (30, 0.0));

    let opts = enchant_table_options(12345, 15, diamond_sword);
    assert!(opts[2].cost <= 30 && opts[2].cost > 0);
    let sharpness = enchantment_from_name("sharpness").ok_or_else(|| "sharpness".to_owned())?;
    let anvil_res = anvil_combine(
        &AnvilItem {
            item: diamond_sword,
            count: 1,
            damage: 0,
            repair_cost: 0,
            custom_name: None,
            enchantments: vec![(sharpness, 4)],
        },
        Some(&AnvilItem {
            item: diamond_sword,
            count: 1,
            damage: 0,
            repair_cost: 0,
            custom_name: None,
            enchantments: vec![(sharpness, 4)],
        }),
        Some("Excalibur"),
        false,
    )
    .map_err(dbg_err)?;
    assert_eq!(anvil_res.result.enchantments, vec![(sharpness, 5)]);

    assert!(is_sleep_time(14_000, false));
    assert!(!is_sleep_time(6_000, false));
    assert!(matches!(
        try_use_bed(
            DimensionId::Overworld,
            14_000,
            false,
            BlockPos { x: 0, y: 64, z: 0 },
            false,
            false
        ),
        BedUseOutcome::Sleeping { .. }
    ));
    assert!(matches!(
        try_use_bed(
            DimensionId::Nether,
            14_000,
            false,
            BlockPos { x: 0, y: 64, z: 0 },
            false,
            false
        ),
        BedUseOutcome::Explode { .. }
    ));

    Ok(())
}

#[test]
fn phase_cd_redstone_and_mobs_villagers_golems_mounts_boats() -> Result<(), String> {
    let stone = block_state("stone")?;
    let lever = block_state("lever")?;
    let redstone_wire = block_state("redstone_wire")?;
    let repeater = block_state("repeater")?;
    let comparator = block_state("comparator")?;
    let chest = block_state("chest")?;
    let redstone_torch = block_state("redstone_torch")?;
    let piston = block_state("piston")?;
    let slime_block = block_state("slime_block")?;
    let observer = block_state("observer")?;
    let hopper = block_state("hopper")?;
    let tnt = block_state("tnt")?;
    let lectern = block_state("lectern")?;
    let grass_block = block_state("grass_block")?;

    // 1. Redstone: wire attenuation, lever, repeater delay, comparator container signal, torch burnout,
    //    piston 12-block push limit + slime, observer, hopper 8-tick transfer, TNT fuse.
    let mut rs_world = SimWorld::new(DimensionId::Overworld);
    let mut rs_events = SimEvents::default();
    let mut engine = RedstoneEngine::new();
    rs_world.fill_floor(63, stone);

    let floor_lever = blocks::with_property(lever, "face", "floor")
        .ok_or_else(|| "lever floor face".to_owned())?;
    let lever_pos = BlockPos { x: 0, y: 64, z: 0 };
    let prev = rs_world
        .set_block(lever_pos, floor_lever)
        .map_err(dbg_err)?;
    let _ = engine
        .on_block_placed(&mut rs_world, &mut rs_events, lever_pos, prev)
        .map_err(dbg_err)?;
    for dx in 1..=16_i32 {
        let p = BlockPos { x: dx, y: 64, z: 0 };
        let old = rs_world.set_block(p, redstone_wire).map_err(dbg_err)?;
        let _ = engine
            .on_block_placed(&mut rs_world, &mut rs_events, p, old)
            .map_err(dbg_err)?;
    }
    assert!(
        engine
            .toggle_lever(&mut rs_world, &mut rs_events, lever_pos)
            .map_err(dbg_err)?
    );
    for _ in 0..4 {
        let _ = engine
            .tick(&mut rs_world, &mut rs_events)
            .map_err(dbg_err)?;
    }
    let p1 = rs_world
        .get_block(BlockPos { x: 1, y: 64, z: 0 })
        .map_err(dbg_err)?;
    let p15 = rs_world
        .get_block(BlockPos { x: 15, y: 64, z: 0 })
        .map_err(dbg_err)?;
    let p16 = rs_world
        .get_block(BlockPos { x: 16, y: 64, z: 0 })
        .map_err(dbg_err)?;
    assert_eq!(blocks::get_property(p1, "power"), Some("15"));
    assert_eq!(blocks::get_property(p15, "power"), Some("1"));
    assert_eq!(blocks::get_property(p16, "power"), Some("0"));

    // Comparator reading chest.
    let chest_pos = BlockPos { x: 0, y: 64, z: 4 };
    let comp_pos = BlockPos { x: 1, y: 64, z: 4 };
    rs_world.set_block(chest_pos, chest).map_err(dbg_err)?;
    let mut cstate = ContainerState::with_size(27);
    let diamond = item_id("diamond")?;
    cstate.slots.fill(Some((diamond, 64)));
    engine.set_container(chest_pos, cstate);
    let cmp_east = blocks::with_property(comparator, "facing", "west")
        .ok_or_else(|| "comparator facing".to_owned())?;
    rs_world.set_block(comp_pos, cmp_east).map_err(dbg_err)?;
    let _ = engine
        .on_block_placed(
            &mut rs_world,
            &mut rs_events,
            comp_pos,
            VanillaBlockState::AIR,
        )
        .map_err(dbg_err)?;
    for _ in 0..4 {
        let _ = engine
            .tick(&mut rs_world, &mut rs_events)
            .map_err(dbg_err)?;
    }
    assert_eq!(engine.get_comparator_signal(comp_pos), 15);

    // Piston 12-block limit + slime.
    assert_eq!(PISTON_PUSH_LIMIT, 12);
    let mut p_world = SimWorld::new(DimensionId::Overworld);
    let pis_pos = BlockPos { x: 0, y: 64, z: 0 };
    p_world.set_block(pis_pos, piston).map_err(dbg_err)?;
    p_world
        .set_block(BlockPos { x: 1, y: 64, z: 0 }, slime_block)
        .map_err(dbg_err)?;
    for x in 2..=12_i32 {
        p_world
            .set_block(BlockPos { x, y: 64, z: 0 }, stone)
            .map_err(dbg_err)?;
    }
    assert!(
        PistonStructureResolver::resolve(&p_world, pis_pos, RedstoneDir::East, true).is_some(),
        "12 blocks should push"
    );
    p_world
        .set_block(BlockPos { x: 13, y: 64, z: 0 }, stone)
        .map_err(dbg_err)?;
    assert!(
        PistonStructureResolver::resolve(&p_world, pis_pos, RedstoneDir::East, true).is_none(),
        "13 blocks must exceed 12-block limit"
    );

    // TNT ignite & fuse countdown (80 ticks -> explosion).
    let tnt_pos = BlockPos {
        x: -5,
        y: 64,
        z: -5,
    };
    rs_world.set_block(tnt_pos, tnt).map_err(dbg_err)?;
    assert!(
        engine
            .ignite_tnt(&mut rs_world, &mut rs_events, tnt_pos, false)
            .map_err(dbg_err)?
    );
    for _ in 0..85 {
        let _ = engine
            .tick(&mut rs_world, &mut rs_events)
            .map_err(dbg_err)?;
    }
    assert!(
        !rs_events.explosions.is_empty(),
        "TNT should explode after 80 ticks"
    );

    // Repeater delay + side-lock, Redstone Torch inversion + 8-in-60 burnout, Observer 2t pulse,
    // Hopper 8-tick cooldown + deterministic chain order, Dropper transfer/drop, Piston quasi-connectivity,
    // and comparator signals across BlastFurnace, Smoker, Barrel, ShulkerBox, and Grindstone workstation/loot.
    let sticky_piston = block_state("sticky_piston")?;
    let redstone_block = block_state("redstone_block")?;
    let dropper = block_state("dropper")?;
    let barrel = block_state("barrel")?;
    let shulker_box = block_state("shulker_box")?;
    let blast_furnace = block_state("blast_furnace")?;
    let smoker = block_state("smoker")?;
    let grindstone = block_state("grindstone")?;
    let raw_iron = item_id("raw_iron")?;
    let beef = item_id("beef")?;
    let iron_pick = item_id("iron_pickaxe")?;
    let grindstone_item = item_id("grindstone")?;

    // A. Repeater 2-tick delay + side-locking.
    let rep_south = blocks::with_property(
        blocks::with_property(repeater, "facing", "south").ok_or("rep facing")?,
        "delay",
        "2",
    )
    .ok_or("rep delay")?;
    let rep_lock_src = blocks::with_property(
        blocks::with_property(repeater, "facing", "east").ok_or("lock rep facing")?,
        "delay",
        "1",
    )
    .ok_or("lock rep delay")?;
    let mut rep_world = SimWorld::new(DimensionId::Overworld);
    let mut rep_ev = SimEvents::default();
    let mut rep_eng = RedstoneEngine::new();
    rep_world.fill_floor(63, stone);
    let r_pos = BlockPos { x: 0, y: 64, z: 0 };
    let r_src = BlockPos { x: 0, y: 64, z: 1 };
    let r_lock = BlockPos { x: 1, y: 64, z: 0 };
    let r_lock_lever = BlockPos { x: 2, y: 64, z: 0 };
    for (p, st) in [
        (r_src, redstone_block),
        (r_pos, rep_south),
        (r_lock, rep_lock_src),
        (r_lock_lever, floor_lever),
    ] {
        let old = rep_world.set_block(p, st).map_err(dbg_err)?;
        let _ = rep_eng
            .on_block_placed(&mut rep_world, &mut rep_ev, p, old)
            .map_err(dbg_err)?;
    }
    for _ in 0..4 {
        let _ = rep_eng.tick(&mut rep_world, &mut rep_ev).map_err(dbg_err)?;
    }
    assert_eq!(
        blocks::get_property(rep_world.get_block(r_pos).map_err(dbg_err)?, "powered"),
        Some("true")
    );
    assert!(
        rep_eng
            .toggle_lever(&mut rep_world, &mut rep_ev, r_lock_lever)
            .map_err(dbg_err)?
    );
    for _ in 0..4 {
        let _ = rep_eng.tick(&mut rep_world, &mut rep_ev).map_err(dbg_err)?;
    }
    assert_eq!(
        blocks::get_property(rep_world.get_block(r_pos).map_err(dbg_err)?, "locked"),
        Some("true")
    );
    let old_rb = rep_world
        .set_block(r_src, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    let _ = rep_eng
        .on_block_removed(&mut rep_world, &mut rep_ev, r_src, old_rb)
        .map_err(dbg_err)?;
    for _ in 0..5 {
        let _ = rep_eng.tick(&mut rep_world, &mut rep_ev).map_err(dbg_err)?;
    }
    assert_eq!(
        blocks::get_property(rep_world.get_block(r_pos).map_err(dbg_err)?, "powered"),
        Some("true"),
        "locked repeater must preserve powered=true after rear input removed"
    );

    // B. Redstone torch burnout (TORCH_BURNOUT_MAX_TOGGLES == 8).
    assert_eq!(TORCH_BURNOUT_MAX_TOGGLES, 8);
    let mut torch_world = SimWorld::new(DimensionId::Overworld);
    let mut torch_ev = SimEvents::default();
    let mut torch_eng = RedstoneEngine::new();
    torch_world.fill_floor(63, stone);
    let wall_torch = blocks::with_property(block_state("redstone_wall_torch")?, "facing", "east")
        .ok_or("wall torch facing")?;
    for (p, st) in [
        (BlockPos { x: 0, y: 64, z: 0 }, stone),
        (BlockPos { x: 1, y: 64, z: 0 }, wall_torch),
        (BlockPos { x: 1, y: 65, z: 0 }, stone),
        (BlockPos { x: 0, y: 65, z: 0 }, redstone_wire),
        (BlockPos { x: 5, y: 64, z: 0 }, redstone_torch),
    ] {
        let old = torch_world.set_block(p, st).map_err(dbg_err)?;
        let _ = torch_eng
            .on_block_placed(&mut torch_world, &mut torch_ev, p, old)
            .map_err(dbg_err)?;
    }
    assert_eq!(
        blocks::get_property(
            torch_world
                .get_block(BlockPos { x: 5, y: 64, z: 0 })
                .map_err(dbg_err)?,
            "lit"
        ),
        Some("true")
    );
    let mut saw_burnout = false;
    for _ in 0..80 {
        let _ = torch_eng
            .tick(&mut torch_world, &mut torch_ev)
            .map_err(dbg_err)?;
        if torch_eng.take_events().iter().any(|e| {
            matches!(
                e,
                RedstoneEvent::TorchBurnout {
                    pos: BlockPos { x: 1, y: 64, z: 0 }
                }
            )
        }) {
            saw_burnout = true;
            break;
        }
    }
    assert!(
        saw_burnout,
        "self-feedback redstone torch must emit TorchBurnout after {TORCH_BURNOUT_MAX_TOGGLES} toggles"
    );

    // C. Observer 2-tick pulse + Piston quasi-connectivity (y+2 power + BUD update).
    let mut obs_world = SimWorld::new(DimensionId::Overworld);
    let mut obs_ev = SimEvents::default();
    let mut obs_eng = RedstoneEngine::new();
    let obs_west = blocks::with_property(observer, "facing", "west").ok_or("observer west")?;
    let obs_pos = BlockPos { x: 1, y: 64, z: 0 };
    let old_obs = obs_world.set_block(obs_pos, obs_west).map_err(dbg_err)?;
    let _ = obs_eng
        .on_block_placed(&mut obs_world, &mut obs_ev, obs_pos, old_obs)
        .map_err(dbg_err)?;
    let old_trig = obs_world
        .set_block(BlockPos { x: 0, y: 64, z: 0 }, stone)
        .map_err(dbg_err)?;
    let _ = obs_eng
        .on_block_placed(
            &mut obs_world,
            &mut obs_ev,
            BlockPos { x: 0, y: 64, z: 0 },
            old_trig,
        )
        .map_err(dbg_err)?;
    let _ = obs_eng.tick(&mut obs_world, &mut obs_ev).map_err(dbg_err)?;
    assert_eq!(
        blocks::get_property(obs_world.get_block(obs_pos).map_err(dbg_err)?, "powered"),
        Some("false")
    );
    let _ = obs_eng.tick(&mut obs_world, &mut obs_ev).map_err(dbg_err)?;
    assert_eq!(
        blocks::get_property(obs_world.get_block(obs_pos).map_err(dbg_err)?, "powered"),
        Some("true")
    );
    let _ = obs_eng.tick(&mut obs_world, &mut obs_ev).map_err(dbg_err)?;
    let _ = obs_eng.tick(&mut obs_world, &mut obs_ev).map_err(dbg_err)?;
    assert_eq!(
        blocks::get_property(obs_world.get_block(obs_pos).map_err(dbg_err)?, "powered"),
        Some("false")
    );

    let sticky_east =
        blocks::with_property(sticky_piston, "facing", "east").ok_or("sticky east")?;
    let qc_pis = BlockPos { x: 10, y: 64, z: 0 };
    let qc_slime = BlockPos { x: 11, y: 64, z: 0 };
    let qc_rb = BlockPos { x: 10, y: 66, z: 0 };
    let old_sp = obs_world.set_block(qc_pis, sticky_east).map_err(dbg_err)?;
    let _ = obs_eng
        .on_block_placed(&mut obs_world, &mut obs_ev, qc_pis, old_sp)
        .map_err(dbg_err)?;
    obs_world
        .set_block(qc_slime, slime_block)
        .map_err(dbg_err)?;
    let old_qcrb = obs_world
        .set_block(qc_rb, redstone_block)
        .map_err(dbg_err)?;
    let _ = obs_eng
        .on_block_placed(&mut obs_world, &mut obs_ev, qc_rb, old_qcrb)
        .map_err(dbg_err)?;
    assert!(obs_eng.has_quasi_connectivity_signal(&obs_world, qc_pis));
    let _ = obs_eng
        .notify_neighbors_at(&mut obs_world, &mut obs_ev, BlockPos { x: 10, y: 65, z: 0 })
        .map_err(dbg_err)?;
    let _ = obs_eng.tick(&mut obs_world, &mut obs_ev).map_err(dbg_err)?;
    let _ = obs_eng.tick(&mut obs_world, &mut obs_ev).map_err(dbg_err)?;
    assert_eq!(
        obs_world
            .get_block(BlockPos { x: 12, y: 64, z: 0 })
            .map_err(dbg_err)?,
        slime_block,
        "piston quasi-connectivity at y+2 must extend and push slime_block"
    );
    let old_qcrb_rm = obs_world
        .set_block(qc_rb, VanillaBlockState::AIR)
        .map_err(dbg_err)?;
    let _ = obs_eng
        .on_block_removed(&mut obs_world, &mut obs_ev, qc_rb, old_qcrb_rm)
        .map_err(dbg_err)?;
    let _ = obs_eng
        .notify_neighbors_at(&mut obs_world, &mut obs_ev, BlockPos { x: 10, y: 65, z: 0 })
        .map_err(dbg_err)?;
    let _ = obs_eng.tick(&mut obs_world, &mut obs_ev).map_err(dbg_err)?;
    let _ = obs_eng.tick(&mut obs_world, &mut obs_ev).map_err(dbg_err)?;
    assert_eq!(
        obs_world.get_block(qc_slime).map_err(dbg_err)?,
        slime_block,
        "removing quasi-connectivity power must retract slime_block"
    );

    // D. Hopper 8-tick cooldown & deterministic chain order (no 1-tick multi-hopper teleport),
    //    plus Dropper into Barrel, ShulkerBox, BlastFurnace, Smoker, and Grindstone.
    assert_eq!(HOPPER_TRANSFER_COOLDOWN, 8);
    let mut hop_world = SimWorld::new(DimensionId::Overworld);
    let mut hop_ev = SimEvents::default();
    let mut hop_eng = RedstoneEngine::new();
    let h_top_src = BlockPos { x: 0, y: 67, z: 0 };
    let h1 = BlockPos { x: 0, y: 66, z: 0 };
    let h2 = BlockPos { x: 0, y: 65, z: 0 };
    let h_dst_barrel = BlockPos { x: 0, y: 64, z: 0 };
    let mut src_c = ContainerState::with_size(27);
    src_c.slots[0] = Some((diamond, 2));
    hop_eng.set_container(h_top_src, src_c);
    hop_eng.set_container(h1, ContainerState::with_size(5));
    hop_eng.set_container(h2, ContainerState::with_size(5));
    hop_eng.set_container(h_dst_barrel, ContainerState::with_size(27));
    for (p, st) in [
        (h_top_src, shulker_box),
        (h1, hopper),
        (h2, hopper),
        (h_dst_barrel, barrel),
    ] {
        let old = hop_world.set_block(p, st).map_err(dbg_err)?;
        let _ = hop_eng
            .on_block_placed(&mut hop_world, &mut hop_ev, p, old)
            .map_err(dbg_err)?;
    }
    // Tick 1: h2 has nothing above except h1 (empty), h1 pulls 1 diamond from shulker_box (cooldown=8).
    let _ = hop_eng.tick(&mut hop_world, &mut hop_ev).map_err(dbg_err)?;
    assert_eq!(
        hop_eng.get_container(h_top_src).and_then(|c| c.slots[0]),
        Some((diamond, 1))
    );
    assert_eq!(
        hop_eng.get_container(h1).and_then(|c| c.slots[0]),
        Some((diamond, 1))
    );
    assert_eq!(hop_eng.get_container(h2).and_then(|c| c.slots[0]), None);
    assert_eq!(hop_eng.hopper_cooldown(h1), 8);

    // Ticks 2..8: h1 is on cooldown -> item remains in h1.
    for _ in 0..7 {
        let _ = hop_eng.tick(&mut hop_world, &mut hop_ev).map_err(dbg_err)?;
    }
    assert_eq!(
        hop_eng.get_container(h_dst_barrel).and_then(|c| c.slots[0]),
        None
    );
    // Tick 9: h1 pushes 1 diamond to h2 (and pulls 2nd from shulker_box), h2 gets cooldown and MUST NOT
    // re-push into barrel on the same tick!
    let _ = hop_eng.tick(&mut hop_world, &mut hop_ev).map_err(dbg_err)?;
    assert_eq!(
        hop_eng.get_container(h2).and_then(|c| c.slots[0]),
        Some((diamond, 1))
    );
    assert_eq!(
        hop_eng.get_container(h_dst_barrel).and_then(|c| c.slots[0]),
        None,
        "hopper chain must enforce 8t cooldown and never teleport across 2 hoppers in 1 tick"
    );
    for _ in 0..8 {
        let _ = hop_eng.tick(&mut hop_world, &mut hop_ev).map_err(dbg_err)?;
    }
    assert_eq!(
        hop_eng.get_container(h_dst_barrel).and_then(|c| c.slots[0]),
        Some((diamond, 1))
    );

    // Dropper transferring into BlastFurnace/Smoker/Barrel + comparator readout, and dropping into air.
    let drop_pos = BlockPos { x: 4, y: 64, z: 0 };
    let drop_target = BlockPos { x: 5, y: 64, z: 0 };
    let drop_lever = BlockPos { x: 3, y: 64, z: 0 };
    let drop_east = blocks::with_property(dropper, "facing", "east").ok_or("dropper east")?;
    let mut drop_inv = ContainerState::with_size(9);
    drop_inv.slots[0] = Some((raw_iron, 2));
    hop_eng.set_container(drop_pos, drop_inv);
    hop_eng.set_container(drop_target, ContainerState::with_size(3));
    for (p, st) in [
        (drop_pos, drop_east),
        (drop_target, blast_furnace),
        (drop_lever, floor_lever),
    ] {
        let old = hop_world.set_block(p, st).map_err(dbg_err)?;
        let _ = hop_eng
            .on_block_placed(&mut hop_world, &mut hop_ev, p, old)
            .map_err(dbg_err)?;
    }
    assert!(
        hop_eng
            .toggle_lever(&mut hop_world, &mut hop_ev, drop_lever)
            .map_err(dbg_err)?
    );
    for _ in 0..4 {
        let _ = hop_eng.tick(&mut hop_world, &mut hop_ev).map_err(dbg_err)?;
    }
    // The horizontal face exposes fuel only. Raw iron must remain in the
    // dropper, with neither an item ejection nor a successful transfer.
    assert_eq!(
        hop_eng.get_container(drop_pos).and_then(|c| c.slots[0]),
        Some((raw_iron, 2))
    );
    assert!(
        hop_eng
            .get_container(drop_target)
            .is_some_and(ContainerState::is_empty)
    );
    assert!(
        !hop_eng
            .take_dispenser_actions()
            .iter()
            .any(|action| matches!(action,
        DispenserAction::ItemTransferred{from,..} if *from==drop_pos))
    );
    assert!(
        !hop_eng
            .toggle_lever(&mut hop_world, &mut hop_ev, drop_lever)
            .map_err(dbg_err)?
    );
    let coal = item_id("coal")?;
    hop_eng.get_container_mut(drop_pos).ok_or("dropper")?.slots[0] = Some((coal, 2));
    assert!(
        hop_eng
            .toggle_lever(&mut hop_world, &mut hop_ev, drop_lever)
            .map_err(dbg_err)?
    );
    for _ in 0..4 {
        hop_eng.tick(&mut hop_world, &mut hop_ev).map_err(dbg_err)?;
    }
    assert_eq!(
        hop_eng.get_container(drop_pos).and_then(|c| c.slots[0]),
        Some((coal, 1))
    );
    assert!(
        hop_eng
            .take_dispenser_actions()
            .iter()
            .any(|a| matches!(a, DispenserAction::ItemTransferred { from, to, .. } if *from == drop_pos && *to == drop_target)),
        "dropper must transfer item into facing blast_furnace"
    );
    assert_eq!(
        hop_eng.get_container(drop_target).and_then(|c| c.slots[0]),
        None
    );
    assert_eq!(
        hop_eng.get_container(drop_target).and_then(|c| c.slots[1]),
        Some((coal, 1))
    );

    // Also verify dropper ejecting into air spawns item entity + DispenserAction::ItemDropped.
    let drop_air_pos = BlockPos { x: 4, y: 64, z: 5 };
    let drop_air_lever = BlockPos { x: 3, y: 64, z: 5 };
    let mut drop_air_inv = ContainerState::with_size(9);
    drop_air_inv.slots[0] = Some((diamond, 1));
    hop_eng.set_container(drop_air_pos, drop_air_inv);
    for (p, st) in [(drop_air_pos, drop_east), (drop_air_lever, floor_lever)] {
        let old = hop_world.set_block(p, st).map_err(dbg_err)?;
        let _ = hop_eng
            .on_block_placed(&mut hop_world, &mut hop_ev, p, old)
            .map_err(dbg_err)?;
    }
    let items_before_drop = hop_ev.items.len();
    assert!(
        hop_eng
            .toggle_lever(&mut hop_world, &mut hop_ev, drop_air_lever)
            .map_err(dbg_err)?
    );
    for _ in 0..4 {
        let _ = hop_eng.tick(&mut hop_world, &mut hop_ev).map_err(dbg_err)?;
    }
    assert_eq!(hop_ev.items.len(), items_before_drop + 1);
    assert_eq!(hop_ev.items[items_before_drop], (diamond, 1));
    assert!(
        hop_eng
            .take_dispenser_actions()
            .iter()
            .any(|a| matches!(a, DispenserAction::ItemDropped { pos, item, count: 1 } if *pos == drop_air_pos && *item == diamond)),
        "dropper facing air must emit DispenserAction::ItemDropped"
    );

    // Comparator reading Smoker (3 slots), Barrel (27 slots), and ShulkerBox (27 slots).
    let cmp_smoker_pos = BlockPos { x: 8, y: 64, z: 0 };
    let smoker_pos = BlockPos { x: 9, y: 64, z: 0 };
    let mut smk_inv = ContainerState::with_size(3);
    smk_inv.slots.fill(Some((beef, 64)));
    hop_eng.set_container(smoker_pos, smk_inv);
    let cmp_east_facing = blocks::with_property(comparator, "facing", "east").ok_or("cmp east")?;
    let old_smk = hop_world.set_block(smoker_pos, smoker).map_err(dbg_err)?;
    let _ = hop_eng
        .on_block_placed(&mut hop_world, &mut hop_ev, smoker_pos, old_smk)
        .map_err(dbg_err)?;
    let old_cmps = hop_world
        .set_block(cmp_smoker_pos, cmp_east_facing)
        .map_err(dbg_err)?;
    let _ = hop_eng
        .on_block_placed(&mut hop_world, &mut hop_ev, cmp_smoker_pos, old_cmps)
        .map_err(dbg_err)?;
    for _ in 0..4 {
        let _ = hop_eng.tick(&mut hop_world, &mut hop_ev).map_err(dbg_err)?;
    }
    assert_eq!(hop_eng.get_comparator_signal(cmp_smoker_pos), 15);
    let mut shulker_full = ContainerState::with_size(27);
    shulker_full.slots.fill(Some((diamond, 64)));
    assert_eq!(shulker_full.comparator_signal(), 15);

    // Grindstone loot table & Weaponsmith workstation validation.
    let grindstone_drops = evaluate_loot_table_by_name(
        "blocks/grindstone",
        &LootContext {
            tool: Some(iron_pick),
            ..LootContext::default()
        },
        &mut SplitMixLootRng::new(1),
    )
    .ok_or_else(|| "missing blocks/grindstone loot table".to_owned())?;
    assert_eq!(grindstone_drops.len(), 1);
    assert_eq!(grindstone_drops[0].item, grindstone_item);

    // 2. Entities, Mob AI, Sheep/Wolf/Horse/Boat, Villager 13 professions / leveling / restock / Iron Golem.
    let mut mob_world = SimWorld::new(DimensionId::Overworld);
    mob_world.fill_floor(63, grass_block);
    let mut mob_events = SimEvents::default();
    let mut shard = EntityShardManager::new();
    let player_uuid = [0x11_u8; 16];
    let _pid = shard.spawn_player(player_uuid, DimensionId::Overworld, [0.0, 64.0, 0.0]);

    let zombie_id = shard
        .spawn_entity(
            EntityTypeId::ZOMBIE,
            DimensionId::Overworld,
            [6.0, 64.0, 0.0],
        )
        .map_err(dbg_err)?;
    let _cow_id = shard
        .spawn_entity(EntityTypeId::COW, DimensionId::Overworld, [-4.0, 64.0, 0.0])
        .map_err(dbg_err)?;
    let sheep_id = shard
        .spawn_entity(
            EntityTypeId::SHEEP,
            DimensionId::Overworld,
            [-6.0, 64.0, 2.0],
        )
        .map_err(dbg_err)?;
    let wolf_id = shard
        .spawn_entity(EntityTypeId::WOLF, DimensionId::Overworld, [2.0, 64.0, 2.0])
        .map_err(dbg_err)?;
    let horse_id = shard
        .spawn_entity(
            EntityTypeId::HORSE,
            DimensionId::Overworld,
            [2.0, 64.0, -4.0],
        )
        .map_err(dbg_err)?;
    let boat_id = shard
        .spawn_entity(
            EntityTypeId::OAK_BOAT,
            DimensionId::Overworld,
            [8.0, 64.0, 8.0],
        )
        .map_err(dbg_err)?;
    let _cod_id = shard
        .spawn_entity(
            EntityTypeId::COD,
            DimensionId::Overworld,
            [10.0, 64.0, 10.0],
        )
        .map_err(dbg_err)?;

    // Shear sheep -> verifies sheared=true, matching wool item dropped (1..=3), and repeat shear returns false.
    let shears = item_id("shears")?;
    let white_wool = item_id("white_wool")?;
    if let Some(sheep) = shard.get_mut(sheep_id) {
        let before_items = mob_events.items.len();
        assert!(shear_sheep(sheep, shears, &mut mob_events, 7));
        assert!(
            matches!(sheep.kind, EntityKindState::Mob(ref b) if b.sheared),
            "sheared sheep brain must mark sheared=true"
        );
        let dropped = &mob_events.items[before_items..];
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].0, white_wool);
        assert!((1..=3).contains(&dropped[0].1));
        assert!(!shear_sheep(sheep, shears, &mut mob_events, 7));
    }

    // Tame wolf & toggle sit -> verifies owner, sitting=true, max_health=40, and toggle_pet_sitting flips sit.
    let bone = item_id("bone")?;
    if let Some(wolf) = shard.get_mut(wolf_id) {
        let tamed = (0..32_u64).any(|s| tame_wolf(wolf, player_uuid, bone, s));
        assert!(tamed);
        assert_eq!(wolf.max_health, 40.0);
        assert_eq!(wolf.health, 40.0);
        assert!(matches!(
            wolf.kind,
            EntityKindState::Mob(ref b) if b.tamed_owner == Some(player_uuid) && b.sitting
        ));
        assert!(!toggle_pet_sitting(wolf, [0x99_u8; 16]));
        assert!(toggle_pet_sitting(wolf, player_uuid));
        assert!(matches!(
            wolf.kind,
            EntityKindState::Mob(ref b) if !b.sitting
        ));
    }

    // Mount horse & paddle boat -> verify tamed/saddled flags, velocity/jump deltas, and boat rotation/motion.
    let saddle = item_id("saddle")?;
    if let Some(horse) = shard.get_mut(horse_id) {
        let horse_tamed = (0..32_u64).any(|s| interact_mount(horse, player_uuid, None, s));
        assert!(horse_tamed);
        assert!(matches!(
            horse.kind,
            EntityKindState::Mount(ref m) if m.tamed && m.owner_uuid == Some(player_uuid) && !m.saddled
        ));
        assert!(interact_mount(horse, player_uuid, Some(saddle), 1));
        assert!(matches!(
            horse.kind,
            EntityKindState::Mount(ref m) if m.saddled
        ));
        horse.on_ground = true;
        let prev_vel = horse.vel;
        assert!(step_mount_control(
            horse,
            RiderVehicleInput {
                forward: true,
                backward: false,
                left: false,
                right: false,
                jump: true,
                jump_charge: 90,
            },
        ));
        assert!(horse.vel[0].hypot(horse.vel[2]) > prev_vel[0].hypot(prev_vel[2]));
        assert!(horse.vel[1] > 0.0);
        assert!(!horse.on_ground);
    }
    if let Some(boat) = shard.get_mut(boat_id) {
        let yaw_before = boat.yaw;
        assert!(apply_paddle_boat(boat, true, false));
        assert!(matches!(
            boat.kind,
            EntityKindState::Boat(ref b) if b.paddle_left && !b.paddle_right && b.delta_rotation < 0.0
        ));
        assert_ne!(boat.yaw, yaw_before);
        let speed_before = boat.vel[0].hypot(boat.vel[2]);
        assert!(apply_paddle_boat(boat, true, true));
        assert!(boat.vel[0].hypot(boat.vel[2]) > speed_before);
    }

    // Grindstone workstation claim -> Weaponsmith profession.
    let smith_vid = shard
        .spawn_entity(
            EntityTypeId::VILLAGER,
            DimensionId::Overworld,
            [3.0, 64.0, 6.0],
        )
        .map_err(dbg_err)?;
    if let Some(sv) = shard.get_mut(smith_vid) {
        assert_eq!(
            claim_workstation(sv, BlockPos { x: 3, y: 64, z: 7 }, grindstone, 77),
            Some(VillagerProfession::Weaponsmith)
        );
    }

    // Villager workstation claiming, 391-trade generation, execution, leveling, restock, gossip & Iron Golem spawn.
    let mut vil_ids = Vec::new();
    for i in 0..3_i32 {
        let vid = shard
            .spawn_entity(
                EntityTypeId::VILLAGER,
                DimensionId::Overworld,
                [f64::from(i), 64.0, 6.0],
            )
            .map_err(dbg_err)?;
        vil_ids.push(vid);
    }
    let primary_vid = vil_ids[0];
    if let Some(v) = shard.get_mut(primary_vid) {
        let prof = claim_workstation(v, BlockPos { x: 0, y: 64, z: 7 }, lectern, 99)
            .ok_or_else(|| "villager should claim lectern".to_owned())?;
        assert_eq!(prof, VillagerProfession::Librarian);
        let trade_res = execute_villager_trade(v, 0, player_uuid, 101).map_err(dbg_err)?;
        assert!(trade_res.villager_xp_gained > 0);
        if let ironleaf_sim::entities::EntityKindState::Mob(ref mut brain) = v.kind
            && let Some(ref mut vil) = brain.villager
        {
            vil.biome_type = VillagerBiomeType::Plains;
            let added = generate_level_trades(vil, 2, 55);
            assert!(added > 0);
            vil.workstation_pos = Some(BlockPos { x: 0, y: 64, z: 7 });
            assert!(restock_villager(vil, 1));
            record_gossip(
                vil,
                player_uuid,
                ironleaf_sim::entities::GossipKind::MajorPositive,
                25,
            );
        }
    }
    for &vid in &vil_ids {
        if let Some(v) = shard.get_mut(vid)
            && let ironleaf_sim::entities::EntityKindState::Mob(ref mut brain) = v.kind
            && let Some(ref mut vil) = brain.villager
        {
            vil.bed_pos = Some(BlockPos { x: 0, y: 64, z: 8 });
            vil.last_gossip_tick = 1;
        }
    }
    let golem_id = try_spawn_iron_golem(&mut shard, primary_vid, 100)
        .map_err(dbg_err)?
        .ok_or_else(|| "3 villagers with beds/workstations should spawn Iron Golem".to_owned())?;

    // Place a Zombie within Iron Golem reach and step AI ticks to verify targeting + fling.
    let close_zombie_id = shard
        .spawn_entity(
            EntityTypeId::ZOMBIE,
            DimensionId::Overworld,
            [2.0, 64.0, 6.0],
        )
        .map_err(dbg_err)?;
    let mut golem_hit = false;
    for t in 0..20_u64 {
        mob_world.world_tick = t;
        let ai_reports = tick_shard_entities(&mut shard, &mut mob_world, &mut mob_events);
        if ai_reports
            .iter()
            .any(|r| r.entity_id == golem_id && r.attacked_target_id == Some(close_zombie_id))
        {
            golem_hit = true;
            break;
        }
    }
    assert!(golem_hit, "Iron Golem should target and hit nearby Zombie");
    let _ = zombie_id;

    Ok(())
}
