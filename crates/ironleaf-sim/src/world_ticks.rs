//! Clean-room MC 26.3 scheduled block ticks, falling blocks, random ticks, and weather.

mod environment;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};

use ironleaf_model::{
    BiomeId, BiomeLookup, BlockId, BlockPos, ChunkPos, DimensionId, EntityWorldAccess, FluidId,
    LightLookup, VanillaBlockState, VanillaItemId, WorldAccess, WorldError,
    blocks::{
        block_from_name, block_meta, block_to_item, collision_shapes, default_state, fluid_at,
        fluid_to_block_state, get_property, is_air, is_randomly_ticking, is_replaceable, is_solid,
        is_waterlogged, opacity, shape_box, side_flags, state_to_block, unpack_properties,
        with_property, with_waterlogged,
    },
    items::item_from_name,
};

/// Vanilla `ServerLevel.MAX_SCHEDULED_TICKS_PER_TICK`.
pub const MAX_SCHEDULED_TICKS_PER_TICK: usize = 65_536;

/// Vanilla `FallingBlockEntity` limits and physics constants.
pub const MAX_ACTIVE_FALLING_BLOCKS: usize = 256;
pub const FALLING_GRAVITY: f64 = 0.04;
pub const FALLING_DRAG: f64 = 0.98;
pub const MAX_FALL_TIME_TICKS: u32 = 600;

/// Vanilla `GameRules.RANDOM_TICK_SPEED` default.
pub const RANDOM_TICK_SPEED: u32 = 3;
/// Hard operational cap on random-tick samples per 16x16x16 section per tick.
pub const MAX_RANDOM_TICK_SPEED: u32 = 4_096;

/// Vanilla `ServerLevel` weather duration/delay bounds (in ticks).
pub const RAIN_DELAY_MIN: u32 = 12_000;
pub const RAIN_DELAY_MAX: u32 = 180_000;
pub const RAIN_DURATION_MIN: u32 = 12_000;
pub const RAIN_DURATION_MAX: u32 = 24_000;
pub const THUNDER_DELAY_MIN: u32 = 12_000;
pub const THUNDER_DELAY_MAX: u32 = 180_000;
pub const THUNDER_DURATION_MIN: u32 = 3_600;
pub const THUNDER_DURATION_MAX: u32 = 15_600;

/// Vanilla MC 26.3 level event and sound IDs (`2b0e90a6`).
pub const LEVEL_EVENT_ANVIL_DESTROY: u32 = 1029;
pub const LEVEL_EVENT_ANVIL_LAND: u32 = 1031;
pub const LEVEL_EVENT_POINTED_DRIPSTONE_LAND: u32 = 1045;
pub const SOUND_LIGHTNING_BOLT_IMPACT: u16 = 940;
pub const SOUND_LIGHTNING_BOLT_THUNDER: u16 = 941;

// ---------------------------------------------------------------------------
// Deterministic PRNG (`TickRng`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickRng(ironleaf_model::xoroshiro::Xoroshiro128PlusPlus);

impl TickRng {
    pub fn state(&self) -> [u64; 2] {
        self.0.state()
    }
    pub fn from_state([low, high]: [u64; 2]) -> Self {
        Self(ironleaf_model::xoroshiro::Xoroshiro128PlusPlus::from_state(
            low, high,
        ))
    }

    pub fn new(seed: u64) -> Self {
        Self(ironleaf_model::xoroshiro::Xoroshiro128PlusPlus::from_seed(
            seed as i64,
        ))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0.next_u64()
    }
    pub fn next_u32(&mut self) -> u32 {
        self.0.next_i32() as u32
    }
    pub fn next_float(&mut self) -> f32 {
        self.0.next_float()
    }
    pub fn next_double(&mut self) -> f64 {
        self.0.next_double()
    }
    pub fn next_bool(&mut self) -> bool {
        self.0.next_boolean()
    }

    pub fn next_int(&mut self, bound: u32) -> u32 {
        if bound == 0 {
            return 0;
        }
        // Unsigned multiply-high with rejection, including bounds above i32::MAX.
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let product = u64::from(self.next_u32()) * u64::from(bound);
            if product as u32 >= threshold {
                return (product >> 32) as u32;
            }
        }
    }

    pub fn next_int_inclusive(&mut self, min: i32, max: i32) -> i32 {
        if min >= max {
            return min;
        }
        let span = (i64::from(max) - i64::from(min) + 1) as u32;
        if span == 0 {
            return self.next_u32() as i32;
        }
        min.wrapping_add_unsigned(self.next_int(span))
    }
}

impl crate::loot_tables::LootRng for TickRng {
    fn next_u64(&mut self) -> u64 {
        self.0.next_u64()
    }
}

// ---------------------------------------------------------------------------
// 1. Scheduled Block Ticks (`ScheduledTickQueue`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TickKind {
    Block,
    Fluid(FluidId),
    FallingBlock,
    Redstone,
    Fire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduledTickEntry {
    pub trigger_tick: u64,
    pub priority: i8,
    pub sequence: u64,
    pub pos: BlockPos,
    pub kind: TickKind,
}

impl Ord for ScheduledTickEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        // BinaryHeap is a max-heap, so reverse ordering yields earliest tick / lowest priority / FIFO.
        other
            .trigger_tick
            .cmp(&self.trigger_tick)
            .then_with(|| other.priority.cmp(&self.priority))
            .then_with(|| other.sequence.cmp(&self.sequence))
    }
}

impl PartialOrd for ScheduledTickEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Bounded priority-ordered scheduled tick queue (`MAX_SCHEDULED_TICKS_PER_TICK = 65_536`).
#[derive(Debug, Default)]
pub struct ScheduledTickQueue {
    heap: BinaryHeap<ScheduledTickEntry>,
    dedup: HashSet<(BlockPos, TickKind, u64)>,
    next_seq: u64,
}

impl ScheduledTickQueue {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.heap.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    pub fn clear(&mut self) {
        self.heap.clear();
        self.dedup.clear();
    }

    /// Invalidate a pending callback if its block has been replaced.
    pub fn cancel(&mut self, pos: BlockPos, kind: TickKind, deadline: u64) {
        if self.dedup.remove(&(pos, kind, deadline)) {
            self.heap.retain(|entry| {
                (entry.pos, entry.kind, entry.trigger_tick) != (pos, kind, deadline)
            });
        }
    }

    pub fn schedule(
        &mut self,
        pos: BlockPos,
        kind: TickKind,
        delay: u32,
        current_tick: u64,
        priority: i8,
    ) -> bool {
        if self.heap.len() >= MAX_SCHEDULED_TICKS_PER_TICK {
            return false;
        }
        let trigger_tick = current_tick.saturating_add(u64::from(delay));
        if !self.dedup.insert((pos, kind, trigger_tick)) {
            return false;
        }
        let sequence = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        self.heap.push(ScheduledTickEntry {
            trigger_tick,
            priority,
            sequence,
            pos,
            kind,
        });
        true
    }

    pub fn drain_due_ticks(&mut self, current_tick: u64, limit: usize) -> Vec<ScheduledTickEntry> {
        let cap = limit.min(MAX_SCHEDULED_TICKS_PER_TICK);
        let mut out = Vec::new();
        while out.len() < cap {
            let Some(&top) = self.heap.peek() else {
                break;
            };
            if top.trigger_tick > current_tick {
                break;
            }
            if let Some(entry) = self.heap.pop() {
                self.dedup
                    .remove(&(entry.pos, entry.kind, entry.trigger_tick));
                out.push(entry);
            }
        }
        out
    }

    /// Executes a scheduled `TickKind::Fire` tick at `pos` (`FireBlock.tick` / `BaseFireBlock`).
    pub fn execute_fire_tick(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        current_tick: u64,
        rng: &mut TickRng,
    ) -> ScheduledTickOutcome {
        let mut outcome = ScheduledTickOutcome::default();
        let Ok(state) = world.get_block(pos) else {
            return outcome;
        };
        let Some(name) = block_name(state) else {
            return outcome;
        };
        if name == "soul_fire" {
            outcome.ticks_executed = 1;
            outcome.fire_ticks_executed = 1;
            let below = BlockPos {
                x: pos.x,
                y: pos.y - 1,
                z: pos.z,
            };
            let valid = world
                .get_block(below)
                .is_ok_and(|s| matches!(block_name(s), Some("soul_sand" | "soul_soil")));
            if !valid && world.set_block(pos, VanillaBlockState::AIR).is_ok() {
                outcome.blocks_mutated += 1;
            }
            return outcome;
        }
        if name != "fire" {
            return outcome;
        }
        outcome.ticks_executed = 1;
        outcome.fire_ticks_executed = 1;
        let mut summary = RandomTickSummary::default();
        let new_fire_positions =
            RandomTickEngine::tick_fire_with_spread(world, pos, state, rng, &mut summary);
        outcome.blocks_mutated += summary.blocks_mutated;
        outcome
            .primed_tnt_positions
            .extend(summary.primed_tnt_positions);
        if world
            .get_block(pos)
            .is_ok_and(|s| block_name(s) == Some("fire"))
        {
            let delay = 30 + rng.next_int(10);
            self.schedule(pos, TickKind::Fire, delay, current_tick, 0);
        }
        for fp in new_fire_positions {
            let delay = 30 + rng.next_int(10);
            self.schedule(fp, TickKind::Fire, delay, current_tick, 0);
        }
        outcome
    }

    /// Executes a scheduled `TickKind::Block` tick at `pos`.
    pub fn execute_block_tick(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        falling: &mut FallingBlockManager,
        pos: BlockPos,
        current_tick: u64,
        rng: &mut TickRng,
    ) -> ScheduledTickOutcome {
        let mut outcome = ScheduledTickOutcome::default();
        let Ok(state) = world.get_block(pos) else {
            return outcome;
        };
        let Some(name) = block_name(state) else {
            return outcome;
        };

        if matches!(name, "fire" | "soul_fire") {
            let mut fire_out = self.execute_fire_tick(world, pos, current_tick, rng);
            fire_out.block_ticks_executed = 1;
            return fire_out;
        }

        outcome.ticks_executed = 1;
        outcome.block_ticks_executed = 1;

        if is_falling_block(state) {
            if matches!(name, "pointed_dripstone")
                && !falling_block_can_survive_at(world, pos, state)
            {
                if falling
                    .spawn_falling(world, pos, state)
                    .ok()
                    .flatten()
                    .is_some()
                {
                    outcome.falling_blocks_spawned += 1;
                    outcome.blocks_mutated += 1;
                }
                return outcome;
            }
            if falling
                .spawn_if_unsupported(world, pos)
                .ok()
                .flatten()
                .is_some()
            {
                outcome.falling_blocks_spawned += 1;
                outcome.blocks_mutated += 1;
            }
            return outcome;
        }

        match name {
            "frosted_ice" => {
                let age: u8 = get_property(state, "age")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                if age < 3 {
                    if let Some(next) = with_property(state, "age", int_str(age + 1))
                        && world.set_block(pos, next).is_ok()
                    {
                        outcome.blocks_mutated += 1;
                    }
                    let delay = 20 + rng.next_int(20);
                    self.schedule(pos, TickKind::Block, delay, current_tick, 0);
                } else if world
                    .set_block(pos, fluid_to_block_state(FluidId::WATER, 8, false))
                    .is_ok()
                {
                    outcome.blocks_mutated += 1;
                }
            }
            "composter" => {
                if get_property(state, "level") == Some("7")
                    && let Some(ready) = with_property(state, "level", "8")
                    && world.set_block(pos, ready).is_ok()
                {
                    outcome.blocks_mutated += 1;
                }
            }
            "big_dripleaf" => {
                if get_property(state, "tilt").is_some_and(|t| t != "none")
                    && let Some(reset) = with_property(state, "tilt", "none")
                    && world.set_block(pos, reset).is_ok()
                {
                    outcome.blocks_mutated += 1;
                }
            }
            "dried_ghast" => environment::hydrate(world, pos, state, &mut outcome),
            "closed_eyeblossom" | "open_eyeblossom" => {
                outcome.blocks_mutated +=
                    usize::from(RandomTickEngine::blossom(world, pos, state, rng))
            }
            "bubble_column" | "water" | "soul_sand" | "magma_block" => {
                let base = matches!(name, "soul_sand" | "magma_block");
                let below = if base {
                    pos
                } else {
                    BlockPos {
                        y: pos.y - 1,
                        ..pos
                    }
                };
                let Ok(support) = world.get_block(below) else {
                    return outcome;
                };
                let drag = match block_name(support) {
                    Some("soul_sand") => Some("false"),
                    Some("magma_block") => Some("true"),
                    Some("bubble_column") => get_property(support, "drag"),
                    _ => None,
                };
                let target = drag
                    .and_then(|v| with_property(state_by_name("bubble_column")?, "drag", v))
                    .unwrap_or_else(|| fluid_to_block_state(FluidId::WATER, 8, false));
                for y in below.y + 1..world.geometry().max_y() {
                    let p = BlockPos { y, ..pos };
                    let Ok(old) = world.get_block(p) else {
                        break;
                    };
                    if !(block_name(old) == Some("bubble_column")
                        || (drag.is_some()
                            && block_name(old) == Some("water")
                            && get_property(old, "level") == Some("0")))
                    {
                        break;
                    }
                    if old != target {
                        if world.set_block(p, target).is_err() {
                            break;
                        }
                        outcome.blocks_mutated += 1;
                    }
                }
            }
            "tnt" => {
                if world.set_block(pos, VanillaBlockState::AIR).is_ok() {
                    outcome.blocks_mutated += 1;
                    outcome.primed_tnt_positions.push(pos);
                }
            }
            "cactus" | "sugar_cane" | "bamboo" | "bamboo_sapling" => {
                let below = BlockPos {
                    x: pos.x,
                    y: pos.y - 1,
                    z: pos.z,
                };
                let below_ok = world.get_block(below).is_ok_and(|b| {
                    use ironleaf_model::tags::has_block_tag;
                    match name {
                        "cactus" => {
                            block_name(b) == Some("cactus") || has_block_tag(b, "supports_cactus")
                        }
                        "sugar_cane" => {
                            block_name(b) == Some("sugar_cane")
                                || has_block_tag(b, "supports_sugar_cane")
                        }
                        "bamboo" | "bamboo_sapling" => has_block_tag(b, "supports_bamboo"),
                        _ => true,
                    }
                });
                if !below_ok && world.set_block(pos, VanillaBlockState::AIR).is_ok() {
                    outcome.blocks_mutated += 1;
                    if world.block_drops_enabled()
                        && let Some(item) = state_to_block(state)
                            .and_then(block_to_item)
                            .filter(|i| i.0 != 0)
                    {
                        let _ = entities.spawn_item(
                            [
                                f64::from(pos.x) + 0.5,
                                f64::from(pos.y) + 0.5,
                                f64::from(pos.z) + 0.5,
                            ],
                            item,
                            1,
                        );
                    }
                }
            }
            _ if ironleaf_model::tags::has_block_tag(state, "leaves") => {
                if let Ok(updated) = recompute_leaf_distance(world, pos)
                    && updated != state
                {
                    outcome.blocks_mutated += 1;
                }
            }
            _ => {}
        }

        outcome
    }

    /// Drains up to `limit` due scheduled ticks at `current_tick` and executes `Block`, `Fire`,
    /// and `FallingBlock` ticks.
    pub fn step_due_ticks(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        falling: &mut FallingBlockManager,
        current_tick: u64,
        limit: usize,
        rng: &mut TickRng,
    ) -> ScheduledTickOutcome {
        let mut combined = ScheduledTickOutcome::default();
        let due = self.drain_due_ticks(current_tick, limit);
        for entry in due {
            match entry.kind {
                TickKind::Block => {
                    let step = self.execute_block_tick(
                        world,
                        entities,
                        falling,
                        entry.pos,
                        current_tick,
                        rng,
                    );
                    combined.merge(step);
                }
                TickKind::Fire => {
                    let step = self.execute_fire_tick(world, entry.pos, current_tick, rng);
                    combined.merge(step);
                }
                TickKind::FallingBlock => {
                    combined.ticks_executed += 1;
                    if falling
                        .spawn_if_unsupported(world, entry.pos)
                        .ok()
                        .flatten()
                        .is_some()
                    {
                        combined.falling_blocks_spawned += 1;
                        combined.blocks_mutated += 1;
                    }
                }
                TickKind::Fluid(_) | TickKind::Redstone => {}
            }
        }
        combined
    }
}

/// Summary of executed scheduled ticks from [`ScheduledTickQueue::step_due_ticks`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScheduledTickOutcome {
    pub ticks_executed: usize,
    pub block_ticks_executed: usize,
    pub fire_ticks_executed: usize,
    pub falling_blocks_spawned: usize,
    pub blocks_mutated: usize,
    pub hatchlings: Vec<(BlockPos, crate::entities::EntityTypeId, u8)>,
    pub primed_tnt_positions: Vec<BlockPos>,
}

impl ScheduledTickOutcome {
    fn merge(&mut self, other: Self) {
        self.ticks_executed += other.ticks_executed;
        self.block_ticks_executed += other.block_ticks_executed;
        self.fire_ticks_executed += other.fire_ticks_executed;
        self.falling_blocks_spawned += other.falling_blocks_spawned;
        self.blocks_mutated += other.blocks_mutated;
        self.hatchlings.extend(other.hatchlings);
        self.primed_tnt_positions.extend(other.primed_tnt_positions);
    }
}

// ---------------------------------------------------------------------------
// 2. Falling Blocks (`FallingBlockManager`, max 256/shard)
// ---------------------------------------------------------------------------

#[inline]
fn block_name(state: VanillaBlockState) -> Option<&'static str> {
    state_to_block(state).and_then(block_meta).map(|m| m.name)
}

#[inline]
fn state_by_name(name: &str) -> Option<VanillaBlockState> {
    block_from_name(name).and_then(default_state)
}

#[inline]
fn int_str(v: u8) -> &'static str {
    match v {
        0 => "0",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        7 => "7",
        8 => "8",
        9 => "9",
        10 => "10",
        11 => "11",
        12 => "12",
        13 => "13",
        14 => "14",
        15 => "15",
        16 => "16",
        17 => "17",
        18 => "18",
        19 => "19",
        20 => "20",
        21 => "21",
        22 => "22",
        23 => "23",
        24 => "24",
        _ => "25",
    }
}

pub fn is_falling_block(state: VanillaBlockState) -> bool {
    let Some(name) = block_name(state) else {
        return false;
    };
    matches!(
        name,
        "sand"
            | "red_sand"
            | "gravel"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "suspicious_sand"
            | "suspicious_gravel"
            | "pointed_dripstone"
            | "dragon_egg"
    ) || name.ends_with("_concrete_powder")
}

pub fn is_anvil(state: VanillaBlockState) -> bool {
    matches!(
        block_name(state),
        Some("anvil" | "chipped_anvil" | "damaged_anvil")
    )
}

pub fn is_concrete_powder(state: VanillaBlockState) -> bool {
    block_name(state).is_some_and(|n| n.ends_with("_concrete_powder"))
}

pub fn concrete_powder_to_concrete(state: VanillaBlockState) -> Option<VanillaBlockState> {
    let name = block_name(state)?;
    let prefix = name.strip_suffix("_concrete_powder")?;
    let concrete_name = format!("{prefix}_concrete");
    state_by_name(&concrete_name)
}

pub fn damage_anvil_state(state: VanillaBlockState) -> Option<VanillaBlockState> {
    let name = block_name(state)?;
    let facing = get_property(state, "facing").unwrap_or("north");
    let next_name = match name {
        "anvil" => "chipped_anvil",
        "chipped_anvil" => "damaged_anvil",
        _ => return None,
    };
    let next_def = state_by_name(next_name)?;
    with_property(next_def, "facing", facing).or(Some(next_def))
}

/// Matches `FallingBlock.isFree(BlockState)`.
pub fn can_fall_through(state: VanillaBlockState) -> bool {
    if is_air(state) {
        return true;
    }
    if is_waterlogged(state) {
        return false;
    }
    if fluid_at(state).is_some() {
        return true;
    }
    is_replaceable(state) || matches!(block_name(state), Some("fire" | "soul_fire"))
}

fn collision_surface_top(state: VanillaBlockState) -> Option<f64> {
    let shapes = collision_shapes(state);
    if shapes.is_empty() {
        return None;
    }
    let mut max_y = 0.0_f64;
    for &idx in shapes {
        if let Some(b) = shape_box(idx) {
            max_y = max_y.max(f64::from(b.max[1]));
        }
    }
    if max_y > 0.0 { Some(max_y) } else { None }
}

fn falling_block_can_survive_at(
    world: &dyn WorldAccess,
    pos: BlockPos,
    state: VanillaBlockState,
) -> bool {
    let name = block_name(state).unwrap_or("");
    if name == "pointed_dripstone" {
        let dir = get_property(state, "vertical_direction").unwrap_or("down");
        let support_pos = if dir == "up" {
            BlockPos {
                x: pos.x,
                y: pos.y - 1,
                z: pos.z,
            }
        } else {
            BlockPos {
                x: pos.x,
                y: pos.y + 1,
                z: pos.z,
            }
        };
        return world
            .get_block(support_pos)
            .is_ok_and(|s| is_solid(s) || block_name(s) == Some("pointed_dripstone"));
    }
    let Ok(below) = world.get_block(BlockPos {
        x: pos.x,
        y: pos.y - 1,
        z: pos.z,
    }) else {
        return false;
    };
    !can_fall_through(below)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FallingBlockInstance {
    pub id: u64,
    pub start_pos: BlockPos,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub state: VanillaBlockState,
    pub time: u32,
    pub drop_item: bool,
    pub hurt_entities: bool,
    pub fall_damage_per_block: f32,
    pub fall_damage_max: u32,
    pub highest_y: f64,
    pub cancel_drop: bool,
}

impl FallingBlockInstance {
    pub fn aabb(&self) -> ([f64; 3], [f64; 3]) {
        (
            [self.pos[0] - 0.49, self.pos[1], self.pos[2] - 0.49],
            [self.pos[0] + 0.49, self.pos[1] + 0.98, self.pos[2] + 0.49],
        )
    }

    pub fn compute_fall_damage(&self) -> f32 {
        if !self.hurt_entities {
            return 0.0;
        }
        let fall_dist = (self.highest_y - self.pos[1]).max(0.0);
        let dist_int = (fall_dist - 1.0).ceil() as i32;
        if dist_int <= 0 {
            return 0.0;
        }
        let raw = ((dist_int as f32) * self.fall_damage_per_block).floor();
        raw.min(self.fall_damage_max as f32)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FallingBlockLandingEvent {
    pub entity_id: u64,
    pub pos: BlockPos,
    pub placed_state: Option<VanillaBlockState>,
    pub hardened_to_concrete: bool,
    pub dropped_item: Option<VanillaItemId>,
    pub fall_damage: f32,
    pub aabb_min: [f64; 3],
    pub aabb_max: [f64; 3],
}

#[derive(Debug, Default)]
pub struct FallingBlockManager {
    active: Vec<FallingBlockInstance>,
    next_id: u64,
}

impl FallingBlockManager {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn active(&self) -> &[FallingBlockInstance] {
        &self.active
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.active.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub fn spawn_if_unsupported(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
    ) -> Result<Option<u64>, WorldError> {
        let state = world.get_block(pos)?;
        if !is_falling_block(state) {
            return Ok(None);
        }
        let below = BlockPos {
            x: pos.x,
            y: pos.y - 1,
            z: pos.z,
        };
        let below_state = world.get_block(below)?;
        if !can_fall_through(below_state) {
            return Ok(None);
        }
        self.spawn_falling(world, pos, state)
    }

    pub fn spawn_falling(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<Option<u64>, WorldError> {
        if self.active.len() >= MAX_ACTIVE_FALLING_BLOCKS {
            return Ok(None);
        }
        // Preserve fluid if the falling block was waterlogged
        let replace_with = if is_waterlogged(state) {
            fluid_to_block_state(FluidId::WATER, 8, false)
        } else {
            VanillaBlockState::AIR
        };
        let clean_state = if is_waterlogged(state) {
            with_waterlogged(state, false).unwrap_or(state)
        } else {
            state
        };

        world.set_block(pos, replace_with)?;
        self.next_id += 1;
        let id = self.next_id;
        let name = block_name(clean_state).unwrap_or("");
        let (hurt_entities, per_block, max_dmg, drop_item) =
            if is_anvil(clean_state) || name == "pointed_dripstone" {
                (true, 2.0, 40, true)
            } else if matches!(name, "suspicious_sand" | "suspicious_gravel") {
                (false, 0.0, 40, false)
            } else {
                (false, 0.0, 40, true)
            };
        let y = f64::from(pos.y);
        self.active.push(FallingBlockInstance {
            id,
            start_pos: pos,
            pos: [f64::from(pos.x) + 0.5, y, f64::from(pos.z) + 0.5],
            vel: [0.0, 0.0, 0.0],
            state: clean_state,
            time: 0,
            drop_item,
            hurt_entities,
            fall_damage_per_block: per_block,
            fall_damage_max: max_dmg,
            highest_y: y,
            cancel_drop: false,
        });
        Ok(Some(id))
    }

    fn concrete_touches_water(world: &dyn WorldAccess, pos: BlockPos) -> bool {
        let offsets = [
            BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z,
            },
            BlockPos {
                x: pos.x + 1,
                y: pos.y,
                z: pos.z,
            },
            BlockPos {
                x: pos.x - 1,
                y: pos.y,
                z: pos.z,
            },
            BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z + 1,
            },
            BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z - 1,
            },
            BlockPos {
                x: pos.x,
                y: pos.y - 1,
                z: pos.z,
            },
            BlockPos {
                x: pos.x,
                y: pos.y + 1,
                z: pos.z,
            },
        ];
        offsets.into_iter().any(|p| {
            world
                .get_block(p)
                .is_ok_and(|s| fluid_at(s).is_some_and(|(fid, _, _)| fid.is_water()))
        })
    }

    pub fn tick_all(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        rng: &mut TickRng,
    ) -> Vec<FallingBlockLandingEvent> {
        let mut events = Vec::new();
        let mut remaining = Vec::with_capacity(self.active.len());
        let min_y = world.geometry().min_y;
        let max_y = world.geometry().max_y();

        for mut inst in self.active.drain(..) {
            let prev_y = inst.pos[1];
            inst.time += 1;
            inst.vel[1] -= FALLING_GRAVITY;
            inst.pos[0] += inst.vel[0];
            inst.pos[1] += inst.vel[1];
            inst.pos[2] += inst.vel[2];
            if inst.pos[1] > inst.highest_y {
                inst.highest_y = inst.pos[1];
            }

            let cur_x = inst.pos[0].floor() as i32;
            let cur_z = inst.pos[2].floor() as i32;
            let new_y = inst.pos[1];

            // Collide only against blocks with non-empty collision shapes (`FallingBlockEntity.move`)
            // so falling blocks pass through torches, plants, rails, and fluids until hitting support.
            let top_check_y = prev_y.floor() as i32;
            let bot_check_y = (new_y - 0.05).floor() as i32;
            let mut hit_surface: Option<f64> = None;
            for cy in (bot_check_y..=top_check_y).rev() {
                let cp = BlockPos {
                    x: cur_x,
                    y: cy,
                    z: cur_z,
                };
                if let Ok(st) = world.get_block(cp)
                    && let Some(local_top) = collision_surface_top(st)
                {
                    let surface_y = f64::from(cy) + local_top;
                    if prev_y >= surface_y - 1e-6 && new_y <= surface_y + 0.05 {
                        hit_surface = Some(surface_y);
                        break;
                    }
                }
            }

            let on_ground = if let Some(surface_y) = hit_surface {
                inst.pos[1] = surface_y;
                true
            } else {
                false
            };

            let cur_pos = BlockPos {
                x: cur_x,
                y: inst.pos[1].floor() as i32,
                z: cur_z,
            };

            // Concrete powder hardening in water (`FallingBlockEntity.tick` + `ConcretePowderBlock.onLand`)
            let in_water = world
                .get_block(cur_pos)
                .is_ok_and(|s| fluid_at(s).is_some_and(|(fid, _, _)| fid.is_water()));
            let is_concrete = is_concrete_powder(inst.state);
            let stuck_in_water = is_concrete && in_water;

            let landing_pos = cur_pos;

            if !on_ground && !stuck_in_water {
                if (inst.time > 100 && (cur_pos.y <= min_y || cur_pos.y > max_y))
                    || inst.time > MAX_FALL_TIME_TICKS
                {
                    let drop = if world.block_drops_enabled() && inst.drop_item {
                        state_to_block(inst.state)
                            .and_then(block_to_item)
                            .filter(|i| i.0 != 0)
                    } else {
                        None
                    };
                    if let Some(item) = drop {
                        let _ = entities.spawn_item(inst.pos, item, 1);
                    }
                    let (aabb_min, aabb_max) = inst.aabb();
                    events.push(FallingBlockLandingEvent {
                        entity_id: inst.id,
                        pos: cur_pos,
                        placed_state: None,
                        hardened_to_concrete: false,
                        dropped_item: drop,
                        fall_damage: 0.0,
                        aabb_min,
                        aabb_max,
                    });
                    continue;
                }
                inst.vel[0] *= FALLING_DRAG;
                inst.vel[1] *= FALLING_DRAG;
                inst.vel[2] *= FALLING_DRAG;
                remaining.push(inst);
                continue;
            }

            // Landing!
            let fall_damage = inst.compute_fall_damage();
            let (aabb_min, aabb_max) = inst.aabb();

            if is_anvil(inst.state) && fall_damage > 0.0 {
                let fall_dist_int = ((inst.highest_y - inst.pos[1]).max(0.0) - 1.0)
                    .ceil()
                    .max(0.0) as f32;
                let break_chance = 0.05 + fall_dist_int * 0.05;
                if rng.next_float() < break_chance {
                    if let Some(damaged) = damage_anvil_state(inst.state) {
                        inst.state = damaged;
                    } else {
                        inst.cancel_drop = true;
                    }
                }
            }

            if inst.cancel_drop {
                if is_anvil(inst.state) {
                    entities.emit_level_event(landing_pos, LEVEL_EVENT_ANVIL_DESTROY, 0);
                }
                events.push(FallingBlockLandingEvent {
                    entity_id: inst.id,
                    pos: landing_pos,
                    placed_state: None,
                    hardened_to_concrete: false,
                    dropped_item: None,
                    fall_damage,
                    aabb_min,
                    aabb_max,
                });
                continue;
            }

            let target_existing = world
                .get_block(landing_pos)
                .unwrap_or(VanillaBlockState::AIR);
            let may_replace = can_fall_through(target_existing)
                && block_name(target_existing) != Some("moving_piston");
            let survives =
                stuck_in_water || falling_block_can_survive_at(world, landing_pos, inst.state);

            if may_replace && survives {
                let mut hardened = false;
                let mut final_state = inst.state;
                if is_concrete
                    && (stuck_in_water || Self::concrete_touches_water(world, landing_pos))
                    && let Some(concrete) = concrete_powder_to_concrete(inst.state)
                {
                    final_state = concrete;
                    hardened = true;
                } else if get_property(final_state, "waterlogged").is_some()
                    && fluid_at(target_existing).is_some_and(|(fid, _, _)| fid == FluidId::WATER)
                {
                    final_state = with_waterlogged(final_state, true).unwrap_or(final_state);
                }

                if world.set_block(landing_pos, final_state).is_ok() {
                    if is_anvil(final_state) {
                        entities.emit_level_event(landing_pos, LEVEL_EVENT_ANVIL_LAND, 0);
                    } else if block_name(final_state) == Some("pointed_dripstone") {
                        entities.emit_level_event(
                            landing_pos,
                            LEVEL_EVENT_POINTED_DRIPSTONE_LAND,
                            0,
                        );
                    }
                    events.push(FallingBlockLandingEvent {
                        entity_id: inst.id,
                        pos: landing_pos,
                        placed_state: Some(final_state),
                        hardened_to_concrete: hardened,
                        dropped_item: None,
                        fall_damage,
                        aabb_min,
                        aabb_max,
                    });
                    continue;
                }
            }

            // Failed to land cleanly (e.g. landed on torch or bottom slab) -> drop item
            if is_anvil(inst.state) {
                entities.emit_level_event(landing_pos, LEVEL_EVENT_ANVIL_DESTROY, 0);
            }
            let drop = if world.block_drops_enabled() && inst.drop_item {
                state_to_block(inst.state)
                    .and_then(block_to_item)
                    .filter(|i| i.0 != 0)
            } else {
                None
            };
            if let Some(item) = drop {
                let drop_pos = [
                    f64::from(landing_pos.x) + 0.5,
                    f64::from(landing_pos.y) + 0.5,
                    f64::from(landing_pos.z) + 0.5,
                ];
                let _ = entities.spawn_item(drop_pos, item, 1);
            }
            events.push(FallingBlockLandingEvent {
                entity_id: inst.id,
                pos: landing_pos,
                placed_state: None,
                hardened_to_concrete: false,
                dropped_item: drop,
                fall_damage,
                aabb_min,
                aabb_max,
            });
        }

        self.active = remaining;
        events
    }
}

// ---------------------------------------------------------------------------
// 3. Random Ticks (`RandomTickEngine`, `RANDOM_TICK_SPEED = 3`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeGrowEvent {
    pub pos: BlockPos,
    pub sapling: BlockId,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RandomTickSummary {
    pub blocks_ticked: usize,
    pub blocks_mutated: usize,
    pub tree_growths: Vec<TreeGrowEvent>,
    pub hatchlings: Vec<(BlockPos, crate::entities::EntityTypeId, u8)>,
    pub primed_tnt_positions: Vec<BlockPos>,
    pub dropped_items: Vec<(BlockPos, VanillaItemId, u8)>,
}

/// Computes `CropBlock.getGrowthSpeed`.
pub fn crop_growth_speed(world: &dyn WorldAccess, pos: BlockPos, crop_bid: BlockId) -> f32 {
    let mut speed = 1.0_f32;
    let below = BlockPos {
        x: pos.x,
        y: pos.y - 1,
        z: pos.z,
    };

    for dx in -1..=1 {
        for dz in -1..=1 {
            let mut block_speed = 0.0_f32;
            let p = BlockPos {
                x: below.x + dx,
                y: below.y,
                z: below.z + dz,
            };
            if let Ok(bs) = world.get_block(p)
                && block_name(bs) == Some("farmland")
            {
                let moisture: u8 = get_property(bs, "moisture")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                block_speed = if moisture > 0 { 3.0 } else { 1.0 };
            }
            if dx != 0 || dz != 0 {
                block_speed /= 4.0;
            }
            speed += block_speed;
        }
    }

    let same_at = |dx: i32, dz: i32| -> bool {
        world
            .get_block(BlockPos {
                x: pos.x + dx,
                y: pos.y,
                z: pos.z + dz,
            })
            .ok()
            .and_then(state_to_block)
            == Some(crop_bid)
    };
    let horizontal = same_at(-1, 0) || same_at(1, 0);
    let vertical = same_at(0, -1) || same_at(0, 1);
    if (horizontal && vertical)
        || same_at(-1, -1)
        || same_at(1, -1)
        || same_at(1, 1)
        || same_at(-1, 1)
    {
        speed /= 2.0;
    }

    speed
}

/// Tramples farmland to `dirt` (`FarmlandBlock.turnToBaseBlock`).
pub fn trample_farmland(world: &mut dyn WorldAccess, pos: BlockPos) -> Result<bool, WorldError> {
    let cur = world.get_block(pos)?;
    if block_name(cur) != Some("farmland") {
        return Ok(false);
    }
    let Some(dirt) = state_by_name("dirt") else {
        return Ok(false);
    };
    world.set_block(pos, dirt)?;
    Ok(true)
}

/// Recomputes `LeavesBlock` `distance` (`1..=7`) from adjacent logs/wood (`#prevent_leaf_decay`) or
/// neighboring leaves.
pub fn recompute_leaf_distance(
    world: &mut dyn WorldAccess,
    pos: BlockPos,
) -> Result<VanillaBlockState, WorldError> {
    let state = world.get_block(pos)?;
    if !ironleaf_model::tags::has_block_tag(state, "leaves") {
        return Ok(state);
    }
    let mut best: u8 = 7;
    let offsets = [
        BlockPos {
            x: pos.x - 1,
            y: pos.y,
            z: pos.z,
        },
        BlockPos {
            x: pos.x + 1,
            y: pos.y,
            z: pos.z,
        },
        BlockPos {
            x: pos.x,
            y: pos.y - 1,
            z: pos.z,
        },
        BlockPos {
            x: pos.x,
            y: pos.y + 1,
            z: pos.z,
        },
        BlockPos {
            x: pos.x,
            y: pos.y,
            z: pos.z - 1,
        },
        BlockPos {
            x: pos.x,
            y: pos.y,
            z: pos.z + 1,
        },
    ];
    for np in offsets {
        let Ok(ns) = world.get_block(np) else {
            continue;
        };
        let dist_at = if ironleaf_model::tags::has_block_tag(ns, "logs") {
            0
        } else if ironleaf_model::tags::has_block_tag(ns, "leaves") {
            get_property(ns, "distance")
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(7)
        } else {
            7
        };
        best = best.min(dist_at.saturating_add(1)).min(7);
        if best == 1 {
            break;
        }
    }
    let updated = with_property(state, "distance", int_str(best)).unwrap_or(state);
    if updated != state {
        world.set_block(pos, updated)?;
    }
    Ok(updated)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopperOxidationStage {
    Unaffected = 0,
    Exposed = 1,
    Weathered = 2,
    Oxidized = 3,
}

impl CopperOxidationStage {
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Unaffected => Some(Self::Exposed),
            Self::Exposed => Some(Self::Weathered),
            Self::Weathered => Some(Self::Oxidized),
            Self::Oxidized => None,
        }
    }
}

const COPPER_OXIDATION_FAMILIES: [[&str; 4]; 15] = [
    [
        "copper_block",
        "exposed_copper",
        "weathered_copper",
        "oxidized_copper",
    ],
    [
        "cut_copper",
        "exposed_cut_copper",
        "weathered_cut_copper",
        "oxidized_cut_copper",
    ],
    [
        "chiseled_copper",
        "exposed_chiseled_copper",
        "weathered_chiseled_copper",
        "oxidized_chiseled_copper",
    ],
    [
        "cut_copper_stairs",
        "exposed_cut_copper_stairs",
        "weathered_cut_copper_stairs",
        "oxidized_cut_copper_stairs",
    ],
    [
        "cut_copper_slab",
        "exposed_cut_copper_slab",
        "weathered_cut_copper_slab",
        "oxidized_cut_copper_slab",
    ],
    [
        "copper_door",
        "exposed_copper_door",
        "weathered_copper_door",
        "oxidized_copper_door",
    ],
    [
        "copper_trapdoor",
        "exposed_copper_trapdoor",
        "weathered_copper_trapdoor",
        "oxidized_copper_trapdoor",
    ],
    [
        "copper_bars",
        "exposed_copper_bars",
        "weathered_copper_bars",
        "oxidized_copper_bars",
    ],
    [
        "copper_grate",
        "exposed_copper_grate",
        "weathered_copper_grate",
        "oxidized_copper_grate",
    ],
    [
        "copper_bulb",
        "exposed_copper_bulb",
        "weathered_copper_bulb",
        "oxidized_copper_bulb",
    ],
    [
        "copper_lantern",
        "exposed_copper_lantern",
        "weathered_copper_lantern",
        "oxidized_copper_lantern",
    ],
    [
        "copper_chest",
        "exposed_copper_chest",
        "weathered_copper_chest",
        "oxidized_copper_chest",
    ],
    [
        "copper_golem_statue",
        "exposed_copper_golem_statue",
        "weathered_copper_golem_statue",
        "oxidized_copper_golem_statue",
    ],
    [
        "lightning_rod",
        "exposed_lightning_rod",
        "weathered_lightning_rod",
        "oxidized_lightning_rod",
    ],
    [
        "copper_chain",
        "exposed_copper_chain",
        "weathered_copper_chain",
        "oxidized_copper_chain",
    ],
];

pub fn copper_oxidation_info(name: &str) -> Option<(usize, CopperOxidationStage)> {
    for (family_idx, stages) in COPPER_OXIDATION_FAMILIES.iter().enumerate() {
        if name == stages[0] {
            return Some((family_idx, CopperOxidationStage::Unaffected));
        }
        if name == stages[1] {
            return Some((family_idx, CopperOxidationStage::Exposed));
        }
        if name == stages[2] {
            return Some((family_idx, CopperOxidationStage::Weathered));
        }
        if name == stages[3] {
            return Some((family_idx, CopperOxidationStage::Oxidized));
        }
    }
    None
}

fn copy_matching_properties(source: VanillaBlockState, target_block: BlockId) -> VanillaBlockState {
    let Some(mut out) = default_state(target_block) else {
        return VanillaBlockState::AIR;
    };
    if let Some(props) = unpack_properties(source) {
        for (k, v) in props {
            if let Some(updated) = with_property(out, k, v) {
                out = updated;
            }
        }
    }
    out
}

pub fn copper_next_oxidation_state(state: VanillaBlockState) -> Option<VanillaBlockState> {
    let name = block_name(state)?;
    let (fam, stage) = copper_oxidation_info(name)?;
    let next_stage = stage.next()?;
    let next_name = COPPER_OXIDATION_FAMILIES[fam][next_stage as usize];
    let next_bid = block_from_name(next_name)?;
    Some(copy_matching_properties(state, next_bid))
}

pub fn copper_first_oxidation_state(state: VanillaBlockState) -> Option<VanillaBlockState> {
    let name = block_name(state)?;
    let (fam, stage) = copper_oxidation_info(name)?;
    if stage == CopperOxidationStage::Unaffected {
        return None;
    }
    let first_name = COPPER_OXIDATION_FAMILIES[fam][0];
    let first_bid = block_from_name(first_name)?;
    Some(copy_matching_properties(state, first_bid))
}

/// Clean-room MC 26.3 random tick engine (`randomTickSpeed = 3` per 16x16x16 section).
pub struct RandomTickEngine;

impl RandomTickEngine {
    pub fn tick_section(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        entities: &mut dyn EntityWorldAccess,
        chunk: ChunkPos,
        section_y: i32,
        random_tick_speed: u32,
        rng: &mut TickRng,
    ) -> RandomTickSummary {
        let mut summary = RandomTickSummary::default();
        let clamped_speed = random_tick_speed.min(MAX_RANDOM_TICK_SPEED);
        if clamped_speed == 0 {
            return summary;
        }
        let min_x = chunk.x * 16;
        let min_y = section_y * 16;
        let min_z = chunk.z * 16;

        for _ in 0..clamped_speed {
            let lx = rng.next_int(16) as i32;
            let ly = rng.next_int(16) as i32;
            let lz = rng.next_int(16) as i32;
            let pos = BlockPos {
                x: min_x + lx,
                y: min_y + ly,
                z: min_z + lz,
            };
            let Ok(state) = world.get_block(pos) else {
                continue;
            };
            if Self::should_random_tick(state) {
                Self::random_tick_block(world, light, entities, pos, state, rng, &mut summary);
            }
        }

        summary
    }

    #[inline]
    pub fn should_random_tick(state: VanillaBlockState) -> bool {
        // Block names, tags and copper families are fixed by the registry.
        // Resolve them once per block, retaining state-specific flags. The
        // immutable table has exactly one byte per valid state (35,723).
        static ACTIVE: std::sync::OnceLock<Box<[bool]>> = std::sync::OnceLock::new();
        let flags = ACTIVE.get_or_init(|| {
            let mut flags = vec![false; ironleaf_model::MAX_VANILLA_BLOCK_STATE as usize + 1];
            for block in &ironleaf_model::blocks::BLOCKS {
                let always = Self::ticks_by_block(block.default_state);
                let start = block.state_start as usize;
                let end = start + usize::from(block.state_count);
                for (slot, id) in flags[start..end].iter_mut().zip(start..) {
                    *slot = always || is_randomly_ticking(VanillaBlockState(id as u32));
                }
            }
            flags.into_boxed_slice()
        });
        flags.get(state.0 as usize).copied().unwrap_or(false)
    }

    fn ticks_by_block(state: VanillaBlockState) -> bool {
        let Some(name) = block_name(state) else {
            return false;
        };
        matches!(
            name,
            "lava"
                | "budding_amethyst"
                | "turtle_egg"
                | "crimson_nylium"
                | "warped_nylium"
                | "open_eyeblossom"
                | "closed_eyeblossom"
                | "mangrove_propagule"
                | "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "melon_stem"
                | "pumpkin_stem"
                | "nether_wart"
                | "sweet_berry_bush"
                | "cocoa"
                | "torchflower_crop"
                | "pitcher_crop"
                | "farmland"
                | "grass_block"
                | "mycelium"
                | "fire"
                | "ice"
                | "snow"
                | "cactus"
                | "sugar_cane"
                | "bamboo"
                | "bamboo_sapling"
                | "kelp"
                | "vine"
                | "pointed_dripstone"
        ) || ironleaf_model::tags::has_block_tag(state, "saplings")
            || ironleaf_model::tags::has_block_tag(state, "leaves")
            || copper_oxidation_info(name).is_some()
    }

    pub fn random_tick_block(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        summary.blocks_ticked += 1;
        let Some(bid) = state_to_block(state) else {
            return;
        };
        let Some(name) = block_meta(bid).map(|m| m.name) else {
            return;
        };

        match name {
            "lava" => Self::lava(world, pos, rng, summary),
            "turtle_egg" => Self::egg(world, pos, state, rng, summary),
            "budding_amethyst" => Self::amethyst(world, pos, rng, summary),
            "open_eyeblossom" | "closed_eyeblossom" => {
                summary.blocks_mutated += usize::from(Self::blossom(world, pos, state, rng))
            }
            "crimson_nylium" | "warped_nylium" => {
                if world
                    .get_block(BlockPos {
                        y: pos.y + 1,
                        ..pos
                    })
                    .is_ok_and(|s| opacity(s) >= 15 || side_flags(s) & 1 != 0)
                    && let Some(next) = state_by_name("netherrack")
                    && world.set_block(pos, next).is_ok()
                {
                    summary.blocks_mutated += 1;
                }
            }
            "mangrove_propagule" if get_property(state, "hanging") == Some("true") => {
                if let Some(age) = get_property(state, "age").and_then(|a| a.parse::<u8>().ok())
                    && age < 4
                    && let Some(next) = with_property(state, "age", int_str(age + 1))
                    && world.set_block(pos, next).is_ok()
                {
                    summary.blocks_mutated += 1;
                }
            }
            "wheat" | "carrots" | "potatoes" => {
                Self::tick_standard_crop(world, light, pos, state, bid, 7, false, rng, summary);
            }
            "beetroots" => {
                Self::tick_standard_crop(world, light, pos, state, bid, 3, true, rng, summary);
            }
            "torchflower_crop" => {
                Self::tick_torchflower_crop(world, light, pos, state, rng, summary);
            }
            "pitcher_crop" => {
                Self::tick_pitcher_crop(world, light, pos, state, rng, summary);
            }
            "melon_stem" | "pumpkin_stem" => {
                Self::tick_stem(world, light, pos, state, bid, name, rng, summary);
            }
            "nether_wart" => {
                let age: u8 = get_property(state, "age")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                if age < 3
                    && rng.next_int(10) == 0
                    && let Some(next) = with_property(state, "age", int_str(age + 1))
                    && world.set_block(pos, next).is_ok()
                {
                    summary.blocks_mutated += 1;
                }
            }
            "sweet_berry_bush" => {
                let age: u8 = get_property(state, "age")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                let above = BlockPos {
                    x: pos.x,
                    y: pos.y + 1,
                    z: pos.z,
                };
                if age < 3
                    && rng.next_int(5) == 0
                    && light.raw_brightness(above, 0) >= 9
                    && let Some(next) = with_property(state, "age", int_str(age + 1))
                    && world.set_block(pos, next).is_ok()
                {
                    summary.blocks_mutated += 1;
                }
            }
            "cocoa" => {
                if rng.next_int(5) == 0 {
                    let age: u8 = get_property(state, "age")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    if age < 2
                        && let Some(next) = with_property(state, "age", int_str(age + 1))
                        && world.set_block(pos, next).is_ok()
                    {
                        summary.blocks_mutated += 1;
                    }
                }
            }
            "farmland" => {
                Self::tick_farmland(world, pos, state, summary);
            }
            "grass_block" | "mycelium" => {
                Self::tick_spreading_dirt(world, light, pos, bid, rng, summary);
            }
            "fire" => {
                Self::tick_fire(world, pos, state, rng, summary);
            }
            "ice" => {
                Self::tick_ice(world, light, pos, state, summary);
            }
            "snow" => {
                Self::tick_snow_layer(world, light, pos, summary);
            }
            "cactus" => {
                Self::tick_cactus(world, pos, state, bid, rng, summary);
            }
            "sugar_cane" => {
                Self::tick_sugar_cane(world, pos, state, bid, summary);
            }
            "bamboo" | "bamboo_sapling" => {
                Self::tick_bamboo(world, light, pos, state, name, rng, summary);
            }
            "kelp" => {
                Self::tick_kelp(world, pos, state, rng, summary);
            }
            "vine" => {
                Self::tick_vine(world, pos, state, rng, summary);
            }
            "pointed_dripstone" => {
                Self::tick_pointed_dripstone(world, pos, state, rng, summary);
            }
            _ if ironleaf_model::tags::has_block_tag(state, "saplings")
                || matches!(name, "azalea" | "flowering_azalea" | "mangrove_propagule") =>
            {
                Self::tick_sapling(world, light, pos, state, bid, rng, summary);
            }
            _ if ironleaf_model::tags::has_block_tag(state, "leaves") => {
                Self::tick_leaves(world, entities, pos, state, name, rng, summary);
            }
            _ => {
                if copper_oxidation_info(name).is_some() {
                    Self::tick_copper(world, pos, state, rng, summary);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_standard_crop(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
        max_age: u8,
        one_third_skip: bool,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        if one_third_skip && rng.next_int(3) == 0 {
            return;
        }
        if light.raw_brightness(pos, 0) < 9 {
            return;
        }
        let age: u8 = get_property(state, "age")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if age >= max_age {
            return;
        }
        let speed = crop_growth_speed(world, pos, bid);
        let bound = ((25.0_f32 / speed) as u32) + 1;
        if rng.next_int(bound) == 0
            && let Some(next) = with_property(state, "age", int_str(age + 1))
            && world.set_block(pos, next).is_ok()
        {
            summary.blocks_mutated += 1;
        }
    }

    fn tick_torchflower_crop(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        if rng.next_int(3) == 0 || light.raw_brightness(pos, 0) < 9 {
            return;
        }
        let Some(bid) = state_to_block(state) else {
            return;
        };
        let speed = crop_growth_speed(world, pos, bid);
        let bound = ((25.0_f32 / speed) as u32) + 1;
        if rng.next_int(bound) != 0 {
            return;
        }
        let age: u8 = get_property(state, "age")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let next = if age == 0 {
            with_property(state, "age", "1")
        } else {
            state_by_name("torchflower")
        };
        if let Some(ns) = next
            && world.set_block(pos, ns).is_ok()
        {
            summary.blocks_mutated += 1;
        }
    }

    fn tick_pitcher_crop(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        if get_property(state, "half") == Some("upper") {
            return;
        }
        if light.raw_brightness(pos, 0) < 9 {
            return;
        }
        let Some(bid) = state_to_block(state) else {
            return;
        };
        let age: u8 = get_property(state, "age")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if age >= 4 {
            return;
        }
        let speed = crop_growth_speed(world, pos, bid);
        let bound = ((25.0_f32 / speed) as u32) + 1;
        if rng.next_int(bound) != 0 {
            return;
        }
        let next_age = age + 1;
        if next_age >= 3 {
            let above = BlockPos {
                x: pos.x,
                y: pos.y + 1,
                z: pos.z,
            };
            let above_ok = world
                .get_block(above)
                .is_ok_and(|s| is_air(s) || state_to_block(s) == Some(bid));
            if !above_ok {
                return;
            }
            if let Some(lower) = with_property(state, "age", int_str(next_age))
                .and_then(|s| with_property(s, "half", "lower"))
                && let Some(upper) = with_property(lower, "half", "upper")
                && world.set_block(pos, lower).is_ok()
                && world.set_block(above, upper).is_ok()
            {
                summary.blocks_mutated += 2;
            }
        } else if let Some(next) = with_property(state, "age", int_str(next_age))
            && world.set_block(pos, next).is_ok()
        {
            summary.blocks_mutated += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_stem(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
        name: &str,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        if light.raw_brightness(pos, 0) < 9 {
            return;
        }
        let speed = crop_growth_speed(world, pos, bid);
        let bound = ((25.0_f32 / speed) as u32) + 1;
        if rng.next_int(bound) != 0 {
            return;
        }
        let age: u8 = get_property(state, "age")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if age < 7 {
            if let Some(next) = with_property(state, "age", int_str(age + 1))
                && world.set_block(pos, next).is_ok()
            {
                summary.blocks_mutated += 1;
            }
        } else {
            let dirs = [
                ("north", 0, -1),
                ("south", 0, 1),
                ("west", -1, 0),
                ("east", 1, 0),
            ];
            let (dir_name, dx, dz) = dirs[rng.next_int(4) as usize];
            let target = BlockPos {
                x: pos.x + dx,
                y: pos.y,
                z: pos.z + dz,
            };
            let target_below = BlockPos {
                x: target.x,
                y: target.y - 1,
                z: target.z,
            };
            let can_place = world.get_block(target).is_ok_and(is_air)
                && world.get_block(target_below).is_ok_and(|b| {
                    matches!(
                        block_name(b),
                        Some(
                            "farmland"
                                | "dirt"
                                | "grass_block"
                                | "coarse_dirt"
                                | "podzol"
                                | "mycelium"
                                | "moss_block"
                                | "mud"
                        )
                    )
                });
            if !can_place {
                return;
            }
            let (fruit_name, attached_name) = if name == "melon_stem" {
                ("melon", "attached_melon_stem")
            } else {
                ("pumpkin", "attached_pumpkin_stem")
            };
            if let Some(fruit) = state_by_name(fruit_name)
                && let Some(attached) =
                    state_by_name(attached_name).and_then(|s| with_property(s, "facing", dir_name))
                && world.set_block(target, fruit).is_ok()
                && world.set_block(pos, attached).is_ok()
            {
                summary.blocks_mutated += 2;
            }
        }
    }

    fn tick_farmland(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        summary: &mut RandomTickSummary,
    ) {
        let moisture: u8 = get_property(state, "moisture")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let mut near_water = false;
        'outer: for dy in 0..=1 {
            for dx in -4..=4 {
                for dz in -4..=4 {
                    let check = BlockPos {
                        x: pos.x + dx,
                        y: pos.y + dy,
                        z: pos.z + dz,
                    };
                    if world
                        .get_block(check)
                        .is_ok_and(|s| fluid_at(s).is_some_and(|(fid, _, _)| fid.is_water()))
                    {
                        near_water = true;
                        break 'outer;
                    }
                }
            }
        }

        if near_water || world.is_raining() {
            if moisture < 7
                && let Some(next) = with_property(state, "moisture", "7")
                && world.set_block(pos, next).is_ok()
            {
                summary.blocks_mutated += 1;
            }
        } else if moisture > 0 {
            if let Some(next) = with_property(state, "moisture", int_str(moisture - 1))
                && world.set_block(pos, next).is_ok()
            {
                summary.blocks_mutated += 1;
            }
        } else {
            let above = world
                .get_block(BlockPos {
                    x: pos.x,
                    y: pos.y + 1,
                    z: pos.z,
                })
                .unwrap_or(VanillaBlockState::AIR);
            let maintained = matches!(
                block_name(above),
                Some(
                    "wheat"
                        | "carrots"
                        | "potatoes"
                        | "beetroots"
                        | "melon_stem"
                        | "pumpkin_stem"
                        | "attached_melon_stem"
                        | "attached_pumpkin_stem"
                        | "torchflower_crop"
                        | "pitcher_crop"
                )
            );
            if !maintained
                && let Some(dirt) = state_by_name("dirt")
                && world.set_block(pos, dirt).is_ok()
            {
                summary.blocks_mutated += 1;
            }
        }
    }

    fn can_grass_stay_alive(world: &dyn WorldAccess, pos: BlockPos) -> bool {
        let above_pos = BlockPos {
            x: pos.x,
            y: pos.y + 1,
            z: pos.z,
        };
        let Ok(above) = world.get_block(above_pos) else {
            return true;
        };
        if block_name(above) == Some("snow") && get_property(above, "layers") == Some("1") {
            return true;
        }
        if fluid_at(above).is_some_and(|(_, lvl, falling)| lvl == 8 && !falling) {
            return false;
        }
        opacity(above) < 15
    }

    fn tick_spreading_dirt(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        pos: BlockPos,
        bid: BlockId,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        let Some(dirt) = state_by_name("dirt") else {
            return;
        };
        if !Self::can_grass_stay_alive(world, pos) {
            if world.set_block(pos, dirt).is_ok() {
                summary.blocks_mutated += 1;
            }
            return;
        }

        let above = BlockPos {
            x: pos.x,
            y: pos.y + 1,
            z: pos.z,
        };
        if light.raw_brightness(above, world.sky_darkness()) < 9 {
            return;
        }

        let Some(spread_default) = default_state(bid) else {
            return;
        };
        for _ in 0..4 {
            let test_pos = BlockPos {
                x: pos.x + rng.next_int_inclusive(-1, 1),
                y: pos.y + rng.next_int_inclusive(-3, 1),
                z: pos.z + rng.next_int_inclusive(-1, 1),
            };
            if world.get_block(test_pos).ok() != Some(dirt) {
                continue;
            }
            let test_above = BlockPos {
                x: test_pos.x,
                y: test_pos.y + 1,
                z: test_pos.z,
            };
            let above_state = world
                .get_block(test_above)
                .unwrap_or(VanillaBlockState::AIR);
            let water_above = fluid_at(above_state).is_some_and(|(fid, _, _)| fid.is_water());
            if !water_above && Self::can_grass_stay_alive(world, test_pos) {
                let snowy = matches!(block_name(above_state), Some("snow" | "snow_block"));
                let next = with_property(
                    spread_default,
                    "snowy",
                    if snowy { "true" } else { "false" },
                )
                .unwrap_or(spread_default);
                if world.set_block(test_pos, next).is_ok() {
                    summary.blocks_mutated += 1;
                }
            }
        }
    }

    fn tick_sapling(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        let above = BlockPos {
            x: pos.x,
            y: pos.y + 1,
            z: pos.z,
        };
        if light.raw_brightness(above, world.sky_darkness()) < 9 || rng.next_int(7) != 0 {
            return;
        }
        let stage = get_property(state, "stage").unwrap_or("0");
        if stage == "0" && get_property(state, "stage").is_some() {
            if let Some(next) = with_property(state, "stage", "1")
                && world.set_block(pos, next).is_ok()
            {
                summary.blocks_mutated += 1;
            }
        } else {
            summary
                .tree_growths
                .push(TreeGrowEvent { pos, sapling: bid });
        }
    }

    fn tick_leaves(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        name: &str,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        let persistent = get_property(state, "persistent") == Some("true");
        let dist: u8 = get_property(state, "distance")
            .and_then(|s| s.parse().ok())
            .unwrap_or(7);
        if persistent || dist < 7 {
            return;
        }
        let replacement = if is_waterlogged(state) {
            fluid_to_block_state(FluidId::WATER, 8, false)
        } else {
            VanillaBlockState::AIR
        };
        if world.set_block(pos, replacement).is_err() {
            return;
        }
        summary.blocks_mutated += 1;
        if !world.block_drops_enabled() {
            return;
        }

        let drop_pos = [
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        ];
        // Sapling drop chance: 1/40 for jungle_leaves, 1/20 for others
        let sapling_denom = if name == "jungle_leaves" { 40 } else { 20 };
        let sapling_name = match name {
            "oak_leaves" => Some("oak_sapling"),
            "spruce_leaves" => Some("spruce_sapling"),
            "birch_leaves" => Some("birch_sapling"),
            "jungle_leaves" => Some("jungle_sapling"),
            "acacia_leaves" => Some("acacia_sapling"),
            "dark_oak_leaves" => Some("dark_oak_sapling"),
            "cherry_leaves" => Some("cherry_sapling"),
            "pale_oak_leaves" => Some("pale_oak_sapling"),
            "azalea_leaves" => Some("azalea"),
            "flowering_azalea_leaves" => Some("flowering_azalea"),
            "mangrove_leaves" => Some("mangrove_propagule"),
            "red_poplar_leaves" | "orange_poplar_leaves" | "yellow_poplar_leaves" => {
                Some("poplar_sapling")
            }
            _ => None,
        };
        if let Some(sname) = sapling_name
            && rng.next_int(sapling_denom) == 0
            && let Some(item) = item_from_name(sname)
            && entities.spawn_item(drop_pos, item, 1).is_ok()
        {
            summary.dropped_items.push((pos, item, 1));
        }

        if rng.next_int(50) == 0
            && let Some(stick) = item_from_name("stick")
            && entities.spawn_item(drop_pos, stick, 1).is_ok()
        {
            summary.dropped_items.push((pos, stick, 1));
        }

        if matches!(name, "oak_leaves" | "dark_oak_leaves")
            && rng.next_int(200) == 0
            && let Some(apple) = item_from_name("apple")
            && entities.spawn_item(drop_pos, apple, 1).is_ok()
        {
            summary.dropped_items.push((pos, apple, 1));
        }
    }

    fn is_infiniburn(dim: DimensionId, below_state: VanillaBlockState) -> bool {
        let Some(name) = block_name(below_state) else {
            return false;
        };
        match dim {
            DimensionId::End => matches!(name, "netherrack" | "magma_block" | "bedrock"),
            DimensionId::Overworld | DimensionId::Nether => {
                matches!(name, "netherrack" | "magma_block")
            }
        }
    }

    fn flammable_odds(state: VanillaBlockState) -> (u32, u32) {
        if is_waterlogged(state) {
            return (0, 0);
        }
        let Some(bid) = state_to_block(state) else {
            return (0, 0);
        };
        let Some(meta) = block_meta(bid) else {
            return (0, 0);
        };
        if let Some((ignite, burn)) = meta.flammable {
            return (u32::from(ignite), u32::from(burn));
        }
        // Fallback for tnt / logs / planks / leaves / wool if flammable is populated or not
        let name = meta.name;
        if name == "tnt" {
            (15, 100)
        } else if ironleaf_model::tags::has_block_tag(state, "leaves") {
            (30, 60)
        } else if name.ends_with("_planks")
            || name.ends_with("_log")
            || name.ends_with("_wood")
            || name.ends_with("_wool")
        {
            (5, 20)
        } else {
            (0, 0)
        }
    }

    fn can_fire_survive(world: &dyn WorldAccess, pos: BlockPos) -> bool {
        let below = BlockPos {
            x: pos.x,
            y: pos.y - 1,
            z: pos.z,
        };
        if world
            .get_block(below)
            .is_ok_and(|s| is_solid(s) && (side_flags(s) & 0x02) != 0)
        {
            return true;
        }
        let neighbors = [
            BlockPos {
                x: pos.x - 1,
                y: pos.y,
                z: pos.z,
            },
            BlockPos {
                x: pos.x + 1,
                y: pos.y,
                z: pos.z,
            },
            BlockPos {
                x: pos.x,
                y: pos.y - 1,
                z: pos.z,
            },
            BlockPos {
                x: pos.x,
                y: pos.y + 1,
                z: pos.z,
            },
            BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z - 1,
            },
            BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z + 1,
            },
        ];
        neighbors.into_iter().any(|p| {
            world
                .get_block(p)
                .is_ok_and(|s| Self::flammable_odds(s).0 > 0)
        })
    }

    fn is_exposed_to_rain(world: &dyn WorldAccess, pos: BlockPos) -> bool {
        if !world.is_raining() || world.dimension() != DimensionId::Overworld {
            return false;
        }
        let max_y = world.geometry().max_y();
        let columns = [
            (pos.x, pos.z),
            (pos.x - 1, pos.z),
            (pos.x + 1, pos.z),
            (pos.x, pos.z - 1),
            (pos.x, pos.z + 1),
        ];
        columns.into_iter().any(|(cx, cz)| {
            for y in (pos.y + 1)..max_y {
                if let Ok(st) = world.get_block(BlockPos { x: cx, y, z: cz })
                    && !is_air(st)
                    && is_solid(st)
                {
                    return false;
                }
            }
            true
        })
    }

    fn tick_fire(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        let _ = Self::tick_fire_with_spread(world, pos, state, rng, summary);
    }

    fn tick_fire_with_spread(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        mut state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) -> Vec<BlockPos> {
        let mut new_fire_positions = Vec::new();
        if !Self::can_fire_survive(world, pos) {
            if world.set_block(pos, VanillaBlockState::AIR).is_ok() {
                summary.blocks_mutated += 1;
            }
            return new_fire_positions;
        }
        let below = world
            .get_block(BlockPos {
                x: pos.x,
                y: pos.y - 1,
                z: pos.z,
            })
            .unwrap_or(VanillaBlockState::AIR);
        let infiniburn = Self::is_infiniburn(world.dimension(), below);
        let age: u8 = get_property(state, "age")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        if !infiniburn
            && Self::is_exposed_to_rain(world, pos)
            && rng.next_float() < 0.2 + f32::from(age) * 0.03
        {
            if world.set_block(pos, VanillaBlockState::AIR).is_ok() {
                summary.blocks_mutated += 1;
            }
            return new_fire_positions;
        }

        let new_age = (age + (rng.next_int(3) / 2) as u8).min(15);
        if new_age != age
            && let Some(updated) = with_property(state, "age", int_str(new_age))
            && world.set_block(pos, updated).is_ok()
        {
            state = updated;
            summary.blocks_mutated += 1;
        }

        if !infiniburn {
            let valid_adj = Self::can_fire_survive(world, pos);
            if !valid_adj
                || (age == 15 && rng.next_int(4) == 0 && Self::flammable_odds(below).0 == 0)
            {
                if world.set_block(pos, VanillaBlockState::AIR).is_ok() {
                    summary.blocks_mutated += 1;
                }
                return new_fire_positions;
            }
        }

        // Burn out adjacent flammable blocks
        let burn_checks = [
            (
                BlockPos {
                    x: pos.x + 1,
                    y: pos.y,
                    z: pos.z,
                },
                300,
            ),
            (
                BlockPos {
                    x: pos.x - 1,
                    y: pos.y,
                    z: pos.z,
                },
                300,
            ),
            (
                BlockPos {
                    x: pos.x,
                    y: pos.y - 1,
                    z: pos.z,
                },
                250,
            ),
            (
                BlockPos {
                    x: pos.x,
                    y: pos.y + 1,
                    z: pos.z,
                },
                250,
            ),
            (
                BlockPos {
                    x: pos.x,
                    y: pos.y,
                    z: pos.z + 1,
                },
                300,
            ),
            (
                BlockPos {
                    x: pos.x,
                    y: pos.y,
                    z: pos.z - 1,
                },
                300,
            ),
        ];
        let fire_default = state_by_name("fire").unwrap_or(state);
        for (bp, chance) in burn_checks {
            let Ok(old_bs) = world.get_block(bp) else {
                continue;
            };
            let (_, burn_odds) = Self::flammable_odds(old_bs);
            if burn_odds > 0 && rng.next_int(chance) < burn_odds {
                if block_name(old_bs) == Some("tnt") {
                    summary.primed_tnt_positions.push(bp);
                }
                if rng.next_int(u32::from(age) + 10) < 5 && !Self::is_exposed_to_rain(world, bp) {
                    let spread_age = (age + (rng.next_int(5) / 4) as u8).min(15);
                    let f = with_property(fire_default, "age", int_str(spread_age))
                        .unwrap_or(fire_default);
                    if world.set_block(bp, f).is_ok() {
                        summary.blocks_mutated += 1;
                        new_fire_positions.push(bp);
                    }
                } else if world.set_block(bp, VanillaBlockState::AIR).is_ok() {
                    summary.blocks_mutated += 1;
                }
            }
        }

        // Fire spread within [-1..=1, -1..=4, -1..=1]
        for dx in -1..=1 {
            for dz in -1..=1 {
                for dy in -1..=4 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let rate: u32 = if dy > 1 {
                        100 + ((dy - 1) as u32) * 100
                    } else {
                        100
                    };
                    let tp = BlockPos {
                        x: pos.x + dx,
                        y: pos.y + dy,
                        z: pos.z + dz,
                    };
                    if world.get_block(tp).ok().is_none_or(|s| !is_air(s)) {
                        continue;
                    }
                    let mut ignite_odds = 0u32;
                    for (ax, ay, az) in [
                        (-1, 0, 0),
                        (1, 0, 0),
                        (0, -1, 0),
                        (0, 1, 0),
                        (0, 0, -1),
                        (0, 0, 1),
                    ] {
                        let ap = BlockPos {
                            x: tp.x + ax,
                            y: tp.y + ay,
                            z: tp.z + az,
                        };
                        if let Ok(as_state) = world.get_block(ap) {
                            ignite_odds = ignite_odds.max(Self::flammable_odds(as_state).0);
                        }
                    }
                    if ignite_odds > 0 {
                        let odds = (ignite_odds + 40 + 14) / (u32::from(age) + 30);
                        if odds > 0
                            && rng.next_int(rate) <= odds
                            && !Self::is_exposed_to_rain(world, tp)
                        {
                            let spread_age = (age + (rng.next_int(5) / 4) as u8).min(15);
                            let f = with_property(fire_default, "age", int_str(spread_age))
                                .unwrap_or(fire_default);
                            if world.set_block(tp, f).is_ok() {
                                summary.blocks_mutated += 1;
                                new_fire_positions.push(tp);
                            }
                        }
                    }
                }
            }
        }
        new_fire_positions
    }

    fn tick_ice(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        pos: BlockPos,
        state: VanillaBlockState,
        summary: &mut RandomTickSummary,
    ) {
        let block_light = light.block_light(pos);
        let threshold = 11_u8.saturating_sub(opacity(state));
        if block_light > threshold || block_light >= 12 {
            let replacement = if world.dimension() == DimensionId::Nether {
                VanillaBlockState::AIR
            } else {
                fluid_to_block_state(FluidId::WATER, 8, false)
            };
            if world.set_block(pos, replacement).is_ok() {
                summary.blocks_mutated += 1;
            }
        }
    }

    fn tick_snow_layer(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        pos: BlockPos,
        summary: &mut RandomTickSummary,
    ) {
        if light.block_light(pos) > 11 && world.set_block(pos, VanillaBlockState::AIR).is_ok() {
            summary.blocks_mutated += 1;
        }
    }

    fn tick_cactus(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        let above = BlockPos {
            x: pos.x,
            y: pos.y + 1,
            z: pos.z,
        };
        if !world.get_block(above).is_ok_and(is_air) {
            return;
        }
        let mut height = 1;
        let age: u8 = get_property(state, "age")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        while world
            .get_block(BlockPos {
                x: pos.x,
                y: pos.y - height,
                z: pos.z,
            })
            .ok()
            .and_then(state_to_block)
            == Some(bid)
        {
            height += 1;
            if height == 3 && age == 15 {
                return;
            }
        }

        if age == 8 {
            let chance = if height >= 3 { 0.25 } else { 0.1 };
            if rng.next_double() <= chance
                && let Some(flower) = state_by_name("cactus_flower")
                && world.set_block(above, flower).is_ok()
            {
                summary.blocks_mutated += 1;
            }
        } else if age == 15
            && height < 3
            && let Some(def) = default_state(bid)
            && world.set_block(above, def).is_ok()
        {
            summary.blocks_mutated += 1;
            if let Some(reset) = with_property(state, "age", "0")
                && world.set_block(pos, reset).is_ok()
            {
                summary.blocks_mutated += 1;
            }
            return;
        }

        if age < 15
            && let Some(next) = with_property(state, "age", int_str(age + 1))
            && world.set_block(pos, next).is_ok()
        {
            summary.blocks_mutated += 1;
        }
    }

    fn tick_sugar_cane(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
        summary: &mut RandomTickSummary,
    ) {
        let above = BlockPos {
            x: pos.x,
            y: pos.y + 1,
            z: pos.z,
        };
        if !world.get_block(above).is_ok_and(is_air) {
            return;
        }
        let mut height = 1;
        while world
            .get_block(BlockPos {
                x: pos.x,
                y: pos.y - height,
                z: pos.z,
            })
            .ok()
            .and_then(state_to_block)
            == Some(bid)
        {
            height += 1;
        }
        if height >= 3 {
            return;
        }
        let age: u8 = get_property(state, "age")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if age == 15 {
            if let Some(def) = default_state(bid)
                && world.set_block(above, def).is_ok()
            {
                summary.blocks_mutated += 1;
            }
            if let Some(reset) = with_property(state, "age", "0")
                && world.set_block(pos, reset).is_ok()
            {
                summary.blocks_mutated += 1;
            }
        } else if let Some(next) = with_property(state, "age", int_str(age + 1))
            && world.set_block(pos, next).is_ok()
        {
            summary.blocks_mutated += 1;
        }
    }

    fn tick_bamboo(
        world: &mut dyn WorldAccess,
        light: &dyn LightLookup,
        pos: BlockPos,
        state: VanillaBlockState,
        name: &str,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        let above = BlockPos {
            x: pos.x,
            y: pos.y + 1,
            z: pos.z,
        };
        if !world.get_block(above).is_ok_and(is_air) || light.raw_brightness(above, 0) < 9 {
            return;
        }
        if rng.next_int(3) != 0 {
            return;
        }
        let Some(bamboo_def) = state_by_name("bamboo") else {
            return;
        };
        if name == "bamboo_sapling" {
            let grown = with_property(bamboo_def, "leaves", "small").unwrap_or(bamboo_def);
            if world.set_block(above, grown).is_ok() {
                summary.blocks_mutated += 1;
            }
            return;
        }
        if get_property(state, "stage") == Some("1") {
            return;
        }
        let mut height = 1;
        while height < 16
            && world
                .get_block(BlockPos {
                    x: pos.x,
                    y: pos.y - height,
                    z: pos.z,
                })
                .is_ok_and(|s| block_name(s) == Some("bamboo"))
        {
            height += 1;
        }
        if height >= 16 {
            return;
        }

        let below_pos = BlockPos {
            x: pos.x,
            y: pos.y - 1,
            z: pos.z,
        };
        let two_below_pos = BlockPos {
            x: pos.x,
            y: pos.y - 2,
            z: pos.z,
        };
        let below_state = world.get_block(below_pos).unwrap_or(VanillaBlockState::AIR);
        let two_below_state = world
            .get_block(two_below_pos)
            .unwrap_or(VanillaBlockState::AIR);

        let leaves = if block_name(below_state) == Some("bamboo")
            && get_property(below_state, "leaves").is_some_and(|l| l != "none")
        {
            if block_name(two_below_state) == Some("bamboo") {
                if let Some(b1) = with_property(below_state, "leaves", "small") {
                    let _ = world.set_block(below_pos, b1);
                }
                if let Some(b2) = with_property(two_below_state, "leaves", "none") {
                    let _ = world.set_block(two_below_pos, b2);
                }
            }
            "large"
        } else {
            "small"
        };

        let age = if get_property(state, "age") == Some("1") || height >= 4 {
            "1"
        } else {
            "0"
        };
        let stage = if (height >= 11 && rng.next_float() < 0.25) || height == 15 {
            "1"
        } else {
            "0"
        };

        let next_above = with_property(bamboo_def, "age", age)
            .and_then(|s| with_property(s, "leaves", leaves))
            .and_then(|s| with_property(s, "stage", stage))
            .unwrap_or(bamboo_def);
        if world.set_block(above, next_above).is_ok() {
            summary.blocks_mutated += 1;
        }
    }

    fn tick_kelp(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        let age: u8 = get_property(state, "age")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if age >= 25 || rng.next_double() >= 0.14 {
            return;
        }
        let above = BlockPos {
            x: pos.x,
            y: pos.y + 1,
            z: pos.z,
        };
        let Ok(above_state) = world.get_block(above) else {
            return;
        };
        if block_name(above_state) != Some("water")
            || !fluid_at(above_state).is_some_and(|(fid, _, _)| fid == FluidId::WATER)
        {
            return;
        }
        if let Some(kelp_plant) = state_by_name("kelp_plant")
            && let Some(next_head) = with_property(state, "age", int_str(age + 1))
            && world.set_block(pos, kelp_plant).is_ok()
            && world.set_block(above, next_head).is_ok()
        {
            summary.blocks_mutated += 2;
        }
    }

    fn tick_vine(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        if rng.next_int(4) != 0 {
            return;
        }
        let below = BlockPos {
            x: pos.x,
            y: pos.y - 1,
            z: pos.z,
        };
        if world.get_block(below).is_ok_and(is_air)
            && let Some(mut below_vine) = state_by_name("vine")
        {
            let mut any_face = false;
            for face in ["north", "south", "west", "east"] {
                if get_property(state, face) == Some("true")
                    && rng.next_bool()
                    && let Some(updated) = with_property(below_vine, face, "true")
                {
                    below_vine = updated;
                    any_face = true;
                }
            }
            if any_face && world.set_block(below, below_vine).is_ok() {
                summary.blocks_mutated += 1;
            }
        }
    }

    fn tick_pointed_dripstone(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        // Growth only occurs from stalactite tip with water source 2 blocks above base
        if get_property(state, "vertical_direction") != Some("down")
            || get_property(state, "thickness") != Some("tip")
        {
            return;
        }
        if rng.next_float() >= 0.011_377_778 {
            return;
        }
        let two_above = BlockPos {
            x: pos.x,
            y: pos.y + 2,
            z: pos.z,
        };
        let has_water = world
            .get_block(two_above)
            .is_ok_and(|s| fluid_at(s).is_some_and(|(fid, _, _)| fid == FluidId::WATER));
        if !has_water {
            return;
        }
        let below = BlockPos {
            x: pos.x,
            y: pos.y - 1,
            z: pos.z,
        };
        if world.get_block(below).is_ok_and(is_air)
            && let Some(def) = state_by_name("pointed_dripstone")
            && let Some(frustum) = with_property(state, "thickness", "frustum")
            && let Some(new_tip) = with_property(def, "vertical_direction", "down")
                .and_then(|s| with_property(s, "thickness", "tip"))
            && world.set_block(pos, frustum).is_ok()
            && world.set_block(below, new_tip).is_ok()
        {
            summary.blocks_mutated += 2;
        }
    }

    fn tick_copper(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        const DAILY_CHANCE: f32 = 0.056_888_89;

        let Some(name) = block_name(state) else {
            return;
        };
        let Some((_, own_stage)) = copper_oxidation_info(name) else {
            return;
        };
        if own_stage == CopperOxidationStage::Oxidized || rng.next_float() >= DAILY_CHANCE {
            return;
        }
        let own_age = own_stage as u8;
        let mut same_age = 0u32;
        let mut older = 0u32;

        // Manhattan radius 4 scan (`ChangeOverTimeBlock.SCAN_DISTANCE = 4`)
        for dx in -4..=4_i32 {
            for dy in -4..=4_i32 {
                for dz in -4..=4_i32 {
                    if (dx == 0 && dy == 0 && dz == 0) || dx.abs() + dy.abs() + dz.abs() > 4 {
                        continue;
                    }
                    let np = BlockPos {
                        x: pos.x + dx,
                        y: pos.y + dy,
                        z: pos.z + dz,
                    };
                    if let Ok(ns) = world.get_block(np)
                        && let Some(nname) = block_name(ns)
                        && let Some((_, nstage)) = copper_oxidation_info(nname)
                    {
                        let found_age = nstage as u8;
                        if found_age < own_age {
                            return;
                        } else if found_age > own_age {
                            older += 1;
                        } else {
                            same_age += 1;
                        }
                    }
                }
            }
        }

        let ratio = (older + 1) as f32 / (older + same_age + 1) as f32;
        let modifier = if own_stage == CopperOxidationStage::Unaffected {
            0.75
        } else {
            1.0
        };
        let chance = ratio * ratio * modifier;
        if rng.next_float() < chance
            && let Some(next_state) = copper_next_oxidation_state(state)
            && world.set_block(pos, next_state).is_ok()
        {
            summary.blocks_mutated += 1;
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Weather & Lightning (`WeatherState`, `strike_lightning`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrecipitationKind {
    None,
    Rain,
    Snow,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WeatherEvent {
    StartRaining,
    StopRaining,
    RainLevelChanged(f32),
    ThunderLevelChanged(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeatherState {
    pub clear_weather_time: u32,
    pub rain_time: u32,
    pub thunder_time: u32,
    pub raining: bool,
    pub thundering: bool,
    pub rain_level: f32,
    pub prev_rain_level: f32,
    pub thunder_level: f32,
    pub prev_thunder_level: f32,
}

impl Default for WeatherState {
    fn default() -> Self {
        Self::new()
    }
}

impl WeatherState {
    pub const fn new() -> Self {
        Self {
            clear_weather_time: 0,
            rain_time: RAIN_DELAY_MIN,
            thunder_time: THUNDER_DELAY_MIN,
            raining: false,
            thundering: false,
            rain_level: 0.0,
            prev_rain_level: 0.0,
            thunder_level: 0.0,
            prev_thunder_level: 0.0,
        }
    }

    pub fn set_clear(&mut self, duration_ticks: u32) {
        self.clear_weather_time = duration_ticks;
        self.rain_time = 0;
        self.thunder_time = 0;
        self.raining = false;
        self.thundering = false;
    }

    pub fn set_rain(&mut self, duration_ticks: u32) {
        self.clear_weather_time = 0;
        self.rain_time = duration_ticks;
        self.thunder_time = 0;
        self.raining = true;
        self.thundering = false;
    }

    pub fn set_thunder(&mut self, duration_ticks: u32) {
        self.clear_weather_time = 0;
        self.rain_time = duration_ticks;
        self.thunder_time = duration_ticks;
        self.raining = true;
        self.thundering = true;
    }

    #[inline]
    pub const fn is_raining(&self) -> bool {
        self.rain_level > 0.2
    }

    #[inline]
    pub const fn is_thundering(&self) -> bool {
        self.thunder_level > 0.9
    }

    /// Advances weather timers and rain/thunder levels by 1 tick (`ServerLevel.advanceWeatherCycle`).
    pub fn tick_weather(&mut self, rng: &mut TickRng, advance_weather: bool) -> Vec<WeatherEvent> {
        let mut events = Vec::new();
        let was_raining = self.is_raining();

        if advance_weather {
            if self.clear_weather_time > 0 {
                self.clear_weather_time -= 1;
                self.thunder_time = if self.thundering { 0 } else { 1 };
                self.rain_time = if self.raining { 0 } else { 1 };
                self.thundering = false;
                self.raining = false;
            } else {
                if self.thunder_time > 0 {
                    self.thunder_time -= 1;
                    if self.thunder_time == 0 {
                        self.thundering = !self.thundering;
                    }
                } else if self.thundering {
                    self.thunder_time = rng.next_int_inclusive(
                        THUNDER_DURATION_MIN as i32,
                        THUNDER_DURATION_MAX as i32,
                    ) as u32;
                } else {
                    self.thunder_time = rng
                        .next_int_inclusive(THUNDER_DELAY_MIN as i32, THUNDER_DELAY_MAX as i32)
                        as u32;
                }

                if self.rain_time > 0 {
                    self.rain_time -= 1;
                    if self.rain_time == 0 {
                        self.raining = !self.raining;
                    }
                } else if self.raining {
                    self.rain_time = rng
                        .next_int_inclusive(RAIN_DURATION_MIN as i32, RAIN_DURATION_MAX as i32)
                        as u32;
                } else {
                    self.rain_time =
                        rng.next_int_inclusive(RAIN_DELAY_MIN as i32, RAIN_DELAY_MAX as i32) as u32;
                }
            }
        }

        self.prev_thunder_level = self.thunder_level;
        if self.thundering {
            self.thunder_level = (self.thunder_level + 0.01).min(1.0);
        } else {
            self.thunder_level = (self.thunder_level - 0.01).max(0.0);
        }

        self.prev_rain_level = self.rain_level;
        if self.raining {
            self.rain_level = (self.rain_level + 0.01).min(1.0);
        } else {
            self.rain_level = (self.rain_level - 0.01).max(0.0);
        }

        if (self.prev_rain_level - self.rain_level).abs() > f32::EPSILON {
            events.push(WeatherEvent::RainLevelChanged(self.rain_level));
        }
        if (self.prev_thunder_level - self.thunder_level).abs() > f32::EPSILON {
            events.push(WeatherEvent::ThunderLevelChanged(self.thunder_level));
        }
        let now_raining = self.is_raining();
        if was_raining != now_raining {
            events.push(if now_raining {
                WeatherEvent::StartRaining
            } else {
                WeatherEvent::StopRaining
            });
        }

        events
    }
}

/// Canonical MC 26.3 biome precipitation & base temperature metadata for all 67 biomes (`0..=66`).
pub fn biome_climate_info(biome: BiomeId) -> (bool, f32) {
    // Index order matches `configuration_exchange.rs` (`0=plains`, `1..=55=MULTIPLAYER_EXTRA_BIOMES`,
    // `56..=66=VANILLA_EXTRA_NETHER_END_BIOMES`).
    match biome.0 {
        0 => (true, 0.8),   // plains
        1 => (true, 0.8),   // sunflower_plains
        2 => (true, 0.0),   // snowy_plains
        3 => (true, 0.0),   // ice_spikes
        4 => (false, 2.0),  // desert
        5 => (true, 0.8),   // swamp
        6 => (true, 0.8),   // mangrove_swamp
        7 => (true, 0.7),   // forest
        8 => (true, 0.7),   // flower_forest
        9 => (true, 0.6),   // birch_forest
        10 => (true, 0.6),  // dappled_forest
        11 => (true, 0.7),  // dark_forest
        12 => (true, 0.7),  // pale_garden
        13 => (true, 0.6),  // old_growth_birch_forest
        14 => (true, 0.3),  // old_growth_pine_taiga
        15 => (true, 0.25), // old_growth_spruce_taiga
        16 => (true, 0.25), // taiga
        17 => (true, -0.5), // snowy_taiga
        18 => (false, 2.0), // savanna
        19 => (false, 2.0), // savanna_plateau
        20 => (true, 0.2),  // windswept_hills
        21 => (true, 0.2),  // windswept_gravelly_hills
        22 => (true, 0.2),  // windswept_forest
        23 => (false, 2.0), // windswept_savanna
        24 => (true, 0.95), // jungle
        25 => (true, 0.95), // sparse_jungle
        26 => (true, 0.95), // bamboo_jungle
        27 => (false, 2.0), // badlands
        28 => (false, 2.0), // eroded_badlands
        29 => (false, 2.0), // wooded_badlands
        30 => (true, 0.5),  // meadow
        31 => (true, 0.5),  // cherry_grove
        32 => (true, -0.2), // grove
        33 => (true, -0.3), // snowy_slopes
        34 => (true, -0.7), // frozen_peaks
        35 => (true, -0.7), // jagged_peaks
        36 => (true, 1.0),  // stony_peaks
        37 => (true, 0.5),  // river
        38 => (true, 0.0),  // frozen_river
        39 => (true, 0.8),  // beach
        40 => (true, 0.05), // snowy_beach
        41 => (true, 0.2),  // stony_shore
        42 => (true, 0.5),  // warm_ocean
        43 => (true, 0.5),  // lukewarm_ocean
        44 => (true, 0.5),  // deep_lukewarm_ocean
        45 => (true, 0.5),  // ocean
        46 => (true, 0.5),  // deep_ocean
        47 => (true, 0.5),  // cold_ocean
        48 => (true, 0.5),  // deep_cold_ocean
        49 => (true, 0.0),  // frozen_ocean
        50 => (true, 0.5),  // deep_frozen_ocean
        51 => (true, 0.9),  // mushroom_fields
        52 => (true, 0.8),  // dripstone_caves
        53 => (true, 0.5),  // lush_caves
        54 => (true, 0.8),  // deep_dark
        55 => (true, 0.8),  // sulfur_caves
        _ => (false, 2.0),  // Nether / End / Void (`56..=66`)
    }
}

pub fn biome_precipitation(biome: BiomeId, y: i32) -> PrecipitationKind {
    let (has_precip, base_temp) = biome_climate_info(biome);
    if !has_precip {
        return PrecipitationKind::None;
    }
    let adjusted_temp = if y > 80 {
        base_temp - (f32::from((y - 80) as i16) * 0.00125)
    } else {
        base_temp
    };
    if adjusted_temp < 0.15 {
        PrecipitationKind::Snow
    } else {
        PrecipitationKind::Rain
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrecipitationTickOutcome {
    pub froze_water: bool,
    pub placed_snow: bool,
}

/// Executes freezing / snow accumulation at `top_pos` (`ServerLevel.tickPrecipitation`).
pub fn tick_precipitation_at(
    world: &mut dyn WorldAccess,
    biomes: &dyn BiomeLookup,
    light: &dyn LightLookup,
    top_pos: BlockPos,
    max_snow_height: u8,
    weather: &WeatherState,
) -> PrecipitationTickOutcome {
    let mut outcome = PrecipitationTickOutcome::default();
    let Some(biome) = biomes.biome_at(top_pos) else {
        return outcome;
    };
    let precip = biome_precipitation(biome, top_pos.y);
    if precip == PrecipitationKind::None {
        return outcome;
    }

    let below_pos = BlockPos {
        x: top_pos.x,
        y: top_pos.y - 1,
        z: top_pos.z,
    };

    if precip == PrecipitationKind::Snow && light.block_light(below_pos) < 10 {
        let below = world.get_block(below_pos).unwrap_or(VanillaBlockState::AIR);
        if block_name(below) == Some("water")
            && fluid_at(below).is_some_and(|(fid, _, _)| fid == FluidId::WATER)
            && let Some(ice) = state_by_name("ice")
            && world.set_block(below_pos, ice).is_ok()
        {
            outcome.froze_water = true;
        }
    }

    if weather.is_raining()
        && precip == PrecipitationKind::Snow
        && max_snow_height > 0
        && light.block_light(top_pos) < 10
    {
        let cur = world.get_block(top_pos).unwrap_or(VanillaBlockState::AIR);
        let below = world.get_block(below_pos).unwrap_or(VanillaBlockState::AIR);
        let below_name = block_name(below).unwrap_or("");
        let can_support_snow = if matches!(below_name, "ice" | "packed_ice" | "barrier") {
            false
        } else if matches!(below_name, "honey_block" | "soul_sand" | "mud")
            || (below_name == "snow" && get_property(below, "layers") == Some("8"))
        {
            true
        } else {
            is_solid(below) && side_flags(below) == 0xff
        };
        if block_name(cur) == Some("snow") {
            let layers: u8 = get_property(cur, "layers")
                .and_then(|s| s.parse().ok())
                .unwrap_or(1);
            if layers < max_snow_height.min(8)
                && let Some(next) = with_property(cur, "layers", int_str(layers + 1))
                && world.set_block(top_pos, next).is_ok()
            {
                outcome.placed_snow = true;
            }
        } else if is_air(cur)
            && can_support_snow
            && let Some(snow) = state_by_name("snow")
            && world.set_block(top_pos, snow).is_ok()
        {
            outcome.placed_snow = true;
        }
    }

    outcome
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LightningOutcome {
    pub struck_pos: BlockPos,
    pub attracted_to_rod: bool,
    pub rod_pos: Option<BlockPos>,
    pub fire_positions: Vec<BlockPos>,
    pub cleaned_copper_positions: Vec<BlockPos>,
    pub mob_transform_center: BlockPos,
}

impl Default for LightningOutcome {
    fn default() -> Self {
        let origin = BlockPos { x: 0, y: 0, z: 0 };
        Self {
            struck_pos: origin,
            attracted_to_rod: false,
            rod_pos: None,
            fire_positions: Vec::new(),
            cleaned_copper_positions: Vec::new(),
            mob_transform_center: origin,
        }
    }
}

fn is_lightning_rod(state: VanillaBlockState) -> bool {
    block_name(state).is_some_and(|n| n.ends_with("lightning_rod"))
}

/// Finds the closest sky-exposed `lightning_rod` within horizontal `search_radius` (up to 128).
pub fn find_lightning_rod_target(
    world: &dyn WorldAccess,
    center: BlockPos,
    search_radius: i32,
) -> Option<BlockPos> {
    let r = search_radius.clamp(0, 128);
    let mut best: Option<(i64, BlockPos)> = None;
    let min_y = world.geometry().min_y;
    let max_y = world.geometry().max_y() - 1;

    for dx in -r..=r {
        for dz in -r..=r {
            let x = center.x + dx;
            let z = center.z + dz;
            for y in (min_y..=max_y).rev() {
                let p = BlockPos { x, y, z };
                let Ok(st) = world.get_block(p) else {
                    continue;
                };
                if is_air(st) {
                    continue;
                }
                if is_lightning_rod(st) {
                    let dist2 = i64::from(dx) * i64::from(dx) + i64::from(dz) * i64::from(dz);
                    let replace = best.is_none_or(|(b, _)| dist2 < b);
                    if replace {
                        best = Some((dist2, BlockPos { x, y: y + 1, z }));
                    }
                }
                break;
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Executes a MC 26.3 `LightningBolt` strike (`LightningBolt.tick` + `spawnFire` +
/// `clearCopperOnLightningStrike` + `powerLightningRod`).
pub fn strike_lightning(
    world: &mut dyn WorldAccess,
    entities: &mut dyn EntityWorldAccess,
    pos: BlockPos,
    rod_search_radius: i32,
    normal_or_hard_difficulty: bool,
    visual_only: bool,
    rng: &mut TickRng,
) -> LightningOutcome {
    let rod_strike = if rod_search_radius > 0 {
        find_lightning_rod_target(world, pos, rod_search_radius)
    } else {
        None
    };
    let struck_pos = rod_strike.unwrap_or(pos);
    let mut outcome = LightningOutcome {
        struck_pos,
        attracted_to_rod: rod_strike.is_some(),
        rod_pos: None,
        fire_positions: Vec::new(),
        cleaned_copper_positions: Vec::new(),
        mob_transform_center: struck_pos,
    };

    let sound_pos = [
        f64::from(struck_pos.x) + 0.5,
        f64::from(struck_pos.y) + 0.5,
        f64::from(struck_pos.z) + 0.5,
    ];
    entities.emit_sound(
        sound_pos,
        SOUND_LIGHTNING_BOLT_THUNDER,
        10_000.0,
        0.8 + rng.next_float() * 0.2,
    );
    entities.emit_sound(
        sound_pos,
        SOUND_LIGHTNING_BOLT_IMPACT,
        2.0,
        0.5 + rng.next_float() * 0.2,
    );

    if visual_only {
        return outcome;
    }

    let below_strike = BlockPos {
        x: struck_pos.x,
        y: struck_pos.y - 1,
        z: struck_pos.z,
    };
    if let Ok(below_state) = world.get_block(below_strike)
        && is_lightning_rod(below_state)
        && let Some(powered_rod) = with_property(below_state, "powered", "true")
        && world.set_block(below_strike, powered_rod).is_ok()
    {
        outcome.rod_pos = Some(below_strike);
    }

    // Deoxidize struck copper (`clearCopperOnLightningStrike`)
    if let Ok(below_state) = world.get_block(below_strike)
        && block_name(below_state).is_some_and(|n| copper_oxidation_info(n).is_some())
    {
        if let Some(first) = copper_first_oxidation_state(below_state)
            && world.set_block(below_strike, first).is_ok()
        {
            outcome.cleaned_copper_positions.push(below_strike);
        }
        let strikes = rng.next_int(3) + 3;
        for _ in 0..strikes {
            let steps = rng.next_int(8) + 1;
            let mut work = below_strike;
            for _ in 0..steps {
                let mut stepped = None;
                for _ in 0..10 {
                    let cand = BlockPos {
                        x: work.x + rng.next_int_inclusive(-1, 1),
                        y: work.y + rng.next_int_inclusive(-1, 1),
                        z: work.z + rng.next_int_inclusive(-1, 1),
                    };
                    if let Ok(cs) = world.get_block(cand)
                        && let Some(prev) = copper_previous_oxidation_state(cs)
                    {
                        let _ = world.set_block(cand, prev);
                        outcome.cleaned_copper_positions.push(cand);
                        stepped = Some(cand);
                        break;
                    }
                }
                let Some(next_pos) = stepped else {
                    break;
                };
                work = next_pos;
            }
        }
    }

    // Place fire on Normal / Hard difficulty (`LightningBolt.spawnFire(4)`)
    if normal_or_hard_difficulty && let Some(fire) = state_by_name("fire") {
        let mut try_fire = |fp: BlockPos| {
            if world.get_block(fp).is_ok_and(is_air)
                && RandomTickEngine::can_fire_survive(world, fp)
                && world.set_block(fp, fire).is_ok()
            {
                outcome.fire_positions.push(fp);
            }
        };
        try_fire(struck_pos);
        for _ in 0..4 {
            let nearby = BlockPos {
                x: struck_pos.x + rng.next_int_inclusive(-1, 1),
                y: struck_pos.y + rng.next_int_inclusive(-1, 1),
                z: struck_pos.z + rng.next_int_inclusive(-1, 1),
            };
            try_fire(nearby);
        }
    }

    outcome
}

fn copper_previous_oxidation_state(state: VanillaBlockState) -> Option<VanillaBlockState> {
    let name = block_name(state)?;
    let (fam, stage) = copper_oxidation_info(name)?;
    let prev_idx = match stage {
        CopperOxidationStage::Unaffected => return None,
        CopperOxidationStage::Exposed => 0,
        CopperOxidationStage::Weathered => 1,
        CopperOxidationStage::Oxidized => 2,
    };
    let prev_bid = block_from_name(COPPER_OXIDATION_FAMILIES[fam][prev_idx])?;
    Some(copy_matching_properties(state, prev_bid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::BlockEntityRecord;
    use std::collections::HashMap;

    struct TestWorld {
        dim: DimensionId,
        blocks: HashMap<BlockPos, VanillaBlockState>,
        raining: bool,
        sky_darkness: u8,
        tick: u64,
    }

    impl TestWorld {
        fn new(dim: DimensionId) -> Self {
            Self {
                dim,
                blocks: HashMap::new(),
                raining: false,
                sky_darkness: 0,
                tick: 0,
            }
        }
    }

    #[derive(Default)]
    struct TestEnv {
        biomes: HashMap<BlockPos, BiomeId>,
        sky_light: HashMap<BlockPos, u8>,
        block_light: HashMap<BlockPos, u8>,
    }

    impl WorldAccess for TestWorld {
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

        fn get_block_entity(&self, _pos: BlockPos) -> Option<&BlockEntityRecord> {
            None
        }

        fn set_block_entity(&mut self, _record: BlockEntityRecord) -> Result<(), WorldError> {
            Ok(())
        }

        fn remove_block_entity(&mut self, _pos: BlockPos) -> Option<BlockEntityRecord> {
            None
        }

        fn world_tick(&self) -> u64 {
            self.tick
        }
        fn day_time(&self) -> u64 {
            self.tick
        }

        fn is_raining(&self) -> bool {
            self.raining
        }

        fn sky_darkness(&self) -> u8 {
            self.sky_darkness
        }
    }

    impl BiomeLookup for TestEnv {
        fn biome_at(&self, pos: BlockPos) -> Option<BiomeId> {
            Some(self.biomes.get(&pos).copied().unwrap_or(BiomeId(0)))
        }
    }

    impl LightLookup for TestEnv {
        fn sky_light(&self, pos: BlockPos) -> u8 {
            self.sky_light.get(&pos).copied().unwrap_or(15)
        }

        fn block_light(&self, pos: BlockPos) -> u8 {
            self.block_light.get(&pos).copied().unwrap_or(0)
        }
    }

    #[derive(Default)]
    struct TestEntities {
        items: Vec<([f64; 3], VanillaItemId, u8)>,
        level_events: Vec<(BlockPos, u32, i32)>,
        sounds: Vec<([f64; 3], u16, f32, f32)>,
        next_id: u64,
    }

    impl EntityWorldAccess for TestEntities {
        fn spawn_item(
            &mut self,
            pos: [f64; 3],
            item: VanillaItemId,
            count: u8,
        ) -> Result<u64, WorldError> {
            self.next_id += 1;
            self.items.push((pos, item, count));
            Ok(self.next_id)
        }

        fn spawn_xp_orb(&mut self, _pos: [f64; 3], _amount: u32) -> Result<u64, WorldError> {
            self.next_id += 1;
            Ok(self.next_id)
        }

        fn spawn_falling_block(
            &mut self,
            _pos: BlockPos,
            _state: VanillaBlockState,
        ) -> Result<u64, WorldError> {
            self.next_id += 1;
            Ok(self.next_id)
        }

        fn trigger_explosion(
            &mut self,
            _pos: [f64; 3],
            _power: f32,
            _fire: bool,
            _break_blocks: bool,
        ) -> Result<(), WorldError> {
            Ok(())
        }

        fn emit_block_event(&mut self, _pos: BlockPos, _event_id: u8, _param: u8) {}

        fn emit_sound(&mut self, pos: [f64; 3], sound_id: u16, volume: f32, pitch: f32) {
            self.sounds.push((pos, sound_id, volume, pitch));
        }

        fn emit_level_event(&mut self, pos: BlockPos, event_id: u32, data: i32) {
            self.level_events.push((pos, event_id, data));
        }
    }

    fn state_named(name: &str) -> Result<VanillaBlockState, String> {
        state_by_name(name).ok_or_else(|| format!("missing block {name}"))
    }

    #[test]
    fn scheduled_tick_queue_orders_by_tick_priority_and_bounds() {
        let mut q = ScheduledTickQueue::new();
        let p1 = BlockPos { x: 1, y: 64, z: 0 };
        let p2 = BlockPos { x: 2, y: 64, z: 0 };
        let p3 = BlockPos { x: 3, y: 64, z: 0 };
        assert!(q.schedule(p1, TickKind::Block, 5, 10, 1));
        assert!(q.schedule(p2, TickKind::Redstone, 5, 10, -2));
        assert!(q.schedule(p3, TickKind::Block, 3, 10, 0));
        // Duplicate at same tick/kind/pos is ignored
        assert!(!q.schedule(p2, TickKind::Redstone, 5, 10, -2));

        let due13 = q.drain_due_ticks(13, MAX_SCHEDULED_TICKS_PER_TICK);
        assert_eq!(due13.len(), 1);
        assert_eq!(due13[0].pos, p3);

        let due15 = q.drain_due_ticks(15, MAX_SCHEDULED_TICKS_PER_TICK);
        assert_eq!(due15.len(), 2);
        assert_eq!(due15[0].pos, p2); // priority -2 before priority 1
        assert_eq!(due15[1].pos, p1);
    }

    #[test]
    fn falling_blocks_land_harden_drop_on_torch_and_anvil_damages() -> Result<(), String> {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut entities = TestEntities::default();
        let mut rng = TickRng::new(42);
        let mut mgr = FallingBlockManager::new();

        let stone = state_named("stone")?;
        let sand = state_named("sand")?;
        let torch = state_named("torch")?;
        let red_powder = state_named("red_concrete_powder")?;
        let red_concrete = state_named("red_concrete")?;
        let anvil = state_named("anvil")?;

        // 1. Sand falls onto stone
        world
            .set_block(BlockPos { x: 0, y: 60, z: 0 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 0, y: 64, z: 0 }, sand)
            .map_err(|e| format!("{e:?}"))?;
        mgr.spawn_if_unsupported(&mut world, BlockPos { x: 0, y: 64, z: 0 })
            .map_err(|e| format!("{e:?}"))?;

        // 2. Concrete powder falls into water -> hardens to concrete!
        world
            .set_block(BlockPos { x: 3, y: 60, z: 0 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(
                BlockPos { x: 3, y: 61, z: 0 },
                fluid_to_block_state(FluidId::WATER, 8, false),
            )
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 3, y: 64, z: 0 }, red_powder)
            .map_err(|e| format!("{e:?}"))?;
        mgr.spawn_if_unsupported(&mut world, BlockPos { x: 3, y: 64, z: 0 })
            .map_err(|e| format!("{e:?}"))?;

        // 3. Gravel falls onto torch -> breaks into dropped item!
        world
            .set_block(BlockPos { x: 6, y: 60, z: 0 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 6, y: 61, z: 0 }, torch)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 6, y: 64, z: 0 }, state_named("gravel")?)
            .map_err(|e| format!("{e:?}"))?;
        mgr.spawn_if_unsupported(&mut world, BlockPos { x: 6, y: 64, z: 0 })
            .map_err(|e| format!("{e:?}"))?;

        // 4. Anvil falls 10 blocks -> computes fall damage (> 0) and emits land event
        world
            .set_block(BlockPos { x: 9, y: 60, z: 0 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 9, y: 70, z: 0 }, anvil)
            .map_err(|e| format!("{e:?}"))?;
        mgr.spawn_if_unsupported(&mut world, BlockPos { x: 9, y: 70, z: 0 })
            .map_err(|e| format!("{e:?}"))?;

        let mut landed = Vec::new();
        for _ in 0..80 {
            landed.extend(mgr.tick_all(&mut world, &mut entities, &mut rng));
            if mgr.is_empty() {
                break;
            }
        }
        assert!(mgr.is_empty());
        assert_eq!(
            world
                .get_block(BlockPos { x: 0, y: 61, z: 0 })
                .map_err(|e| format!("{e:?}"))?,
            sand
        );
        assert_eq!(
            world
                .get_block(BlockPos { x: 3, y: 61, z: 0 })
                .map_err(|e| format!("{e:?}"))?,
            red_concrete
        );
        let gravel_item = item_from_name("gravel").ok_or("missing gravel item")?;
        assert!(entities.items.iter().any(|&(_, id, _)| id == gravel_item));
        assert!(
            landed
                .iter()
                .any(|ev| ev.pos.x == 9 && ev.fall_damage > 0.0)
        );
        Ok(())
    }

    #[test]
    fn random_tick_lookup_matches_every_state_and_tag() {
        for id in (0..=ironleaf_model::MAX_VANILLA_BLOCK_STATE + 1).chain([u32::MAX]) {
            let state = VanillaBlockState(id);
            assert_eq!(
                RandomTickEngine::should_random_tick(state),
                is_randomly_ticking(state) || RandomTickEngine::ticks_by_block(state),
                "state {id}"
            );
        }
    }

    #[test]
    fn random_ticks_cover_crops_farmland_grass_leaves_ice_and_copper() -> Result<(), String> {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut env = TestEnv::default();
        let mut entities = TestEntities::default();
        let mut rng = TickRng::new(12345);
        let mut summary = RandomTickSummary::default();

        // Farmland hydrates near water
        let farm_pos = BlockPos { x: 0, y: 63, z: 0 };
        world
            .set_block(farm_pos, state_named("farmland")?)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(
                BlockPos { x: 2, y: 63, z: 0 },
                fluid_to_block_state(FluidId::WATER, 8, false),
            )
            .map_err(|e| format!("{e:?}"))?;
        RandomTickEngine::random_tick_block(
            &mut world,
            &env,
            &mut entities,
            farm_pos,
            state_named("farmland")?,
            &mut rng,
            &mut summary,
        );
        let hydrated = world.get_block(farm_pos).map_err(|e| format!("{e:?}"))?;
        assert_eq!(get_property(hydrated, "moisture"), Some("7"));

        // Wheat grows when light >= 9
        let wheat_pos = BlockPos { x: 0, y: 64, z: 0 };
        let wheat0 = state_named("wheat")?;
        world
            .set_block(wheat_pos, wheat0)
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..80 {
            let cur = world.get_block(wheat_pos).map_err(|e| format!("{e:?}"))?;
            RandomTickEngine::random_tick_block(
                &mut world,
                &env,
                &mut entities,
                wheat_pos,
                cur,
                &mut rng,
                &mut summary,
            );
        }
        let wheat_after = world.get_block(wheat_pos).map_err(|e| format!("{e:?}"))?;
        assert_ne!(get_property(wheat_after, "age"), Some("0"));

        // Grass dies under stone, spreads to dirt
        let dead_grass_pos = BlockPos { x: 10, y: 63, z: 0 };
        world
            .set_block(dead_grass_pos, state_named("grass_block")?)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 10, y: 64, z: 0 }, state_named("stone")?)
            .map_err(|e| format!("{e:?}"))?;
        RandomTickEngine::random_tick_block(
            &mut world,
            &env,
            &mut entities,
            dead_grass_pos,
            state_named("grass_block")?,
            &mut rng,
            &mut summary,
        );
        assert_eq!(
            world
                .get_block(dead_grass_pos)
                .map_err(|e| format!("{e:?}"))?,
            state_named("dirt")?
        );

        // Non-persistent leaves at distance=7 decay
        let leaf_pos = BlockPos { x: 15, y: 66, z: 0 };
        let leaf = state_named("oak_leaves")?;
        world
            .set_block(leaf_pos, leaf)
            .map_err(|e| format!("{e:?}"))?;
        RandomTickEngine::random_tick_block(
            &mut world,
            &env,
            &mut entities,
            leaf_pos,
            leaf,
            &mut rng,
            &mut summary,
        );
        assert_eq!(
            world.get_block(leaf_pos).map_err(|e| format!("{e:?}"))?,
            VanillaBlockState::AIR
        );

        // Ice melts when block_light >= 12
        let ice_pos = BlockPos { x: 20, y: 64, z: 0 };
        world
            .set_block(ice_pos, state_named("ice")?)
            .map_err(|e| format!("{e:?}"))?;
        env.block_light.insert(ice_pos, 12);
        RandomTickEngine::random_tick_block(
            &mut world,
            &env,
            &mut entities,
            ice_pos,
            state_named("ice")?,
            &mut rng,
            &mut summary,
        );
        assert_eq!(
            world.get_block(ice_pos).map_err(|e| format!("{e:?}"))?,
            fluid_to_block_state(FluidId::WATER, 8, false)
        );

        // Copper oxidizes over repeated ticks
        let copper_pos = BlockPos { x: 25, y: 64, z: 0 };
        let copper = state_named("copper_block")?;
        world
            .set_block(copper_pos, copper)
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..300 {
            let cur = world.get_block(copper_pos).map_err(|e| format!("{e:?}"))?;
            RandomTickEngine::random_tick_block(
                &mut world,
                &env,
                &mut entities,
                copper_pos,
                cur,
                &mut rng,
                &mut summary,
            );
        }
        let oxidized = world.get_block(copper_pos).map_err(|e| format!("{e:?}"))?;
        assert_ne!(oxidized, copper);
        Ok(())
    }

    #[test]
    fn weather_snow_freezing_and_lightning_deoxidize_copper() -> Result<(), String> {
        let mut weather = WeatherState::new();
        let mut rng = TickRng::new(999);
        weather.set_rain(200);
        for _ in 0..25 {
            weather.tick_weather(&mut rng, true);
        }
        assert!(weather.is_raining());
        assert!(!weather.is_thundering());

        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut env = TestEnv::default();
        let mut entities = TestEntities::default();
        let pos = BlockPos { x: 0, y: 64, z: 0 };
        let below = BlockPos { x: 0, y: 63, z: 0 };
        // Snowy plains (`BiomeId(2)`) freezes water (and ice does not support snow)
        env.biomes.insert(pos, BiomeId(2));
        world
            .set_block(below, fluid_to_block_state(FluidId::WATER, 8, false))
            .map_err(|e| format!("{e:?}"))?;
        let p1 = tick_precipitation_at(&mut world, &env, &env, pos, 8, &weather);
        assert!(p1.froze_water);
        assert!(!p1.placed_snow);
        assert_eq!(
            world.get_block(below).map_err(|e| format!("{e:?}"))?,
            state_named("ice")?
        );

        // Snowy plains accumulates snow layers over solid stone
        let snow_pos = BlockPos { x: 1, y: 64, z: 0 };
        let stone_below = BlockPos { x: 1, y: 63, z: 0 };
        env.biomes.insert(snow_pos, BiomeId(2));
        world
            .set_block(stone_below, state_named("stone")?)
            .map_err(|e| format!("{e:?}"))?;
        let p2 = tick_precipitation_at(&mut world, &env, &env, snow_pos, 8, &weather);
        assert!(p2.placed_snow);
        assert_eq!(
            world.get_block(snow_pos).map_err(|e| format!("{e:?}"))?,
            state_named("snow")?
        );
        let p3 = tick_precipitation_at(&mut world, &env, &env, snow_pos, 8, &weather);
        assert!(p3.placed_snow);
        assert_eq!(
            get_property(
                world.get_block(snow_pos).map_err(|e| format!("{e:?}"))?,
                "layers"
            ),
            Some("2")
        );

        // Lightning rod attracts lightning, deoxidizes copper, and places fire
        let rod_pos = BlockPos { x: 5, y: 65, z: 5 };
        let ox_copper_pos = BlockPos { x: 5, y: 64, z: 5 };
        world
            .set_block(ox_copper_pos, state_named("oxidized_copper")?)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(rod_pos, state_named("lightning_rod")?)
            .map_err(|e| format!("{e:?}"))?;
        let strike = strike_lightning(
            &mut world,
            &mut entities,
            BlockPos { x: 2, y: 64, z: 2 },
            10,
            true,
            false,
            &mut rng,
        );
        assert!(strike.attracted_to_rod);
        assert_eq!(strike.struck_pos, BlockPos { x: 5, y: 66, z: 5 });
        let rod_after = world.get_block(rod_pos).map_err(|e| format!("{e:?}"))?;
        assert_eq!(get_property(rod_after, "powered"), Some("true"));

        // Direct strike on oxidized copper cleans it back to copper_block
        let direct_pos = BlockPos {
            x: 10,
            y: 65,
            z: 10,
        };
        let direct_copper = BlockPos {
            x: 10,
            y: 64,
            z: 10,
        };
        world
            .set_block(direct_copper, state_named("oxidized_copper")?)
            .map_err(|e| format!("{e:?}"))?;
        let direct = strike_lightning(
            &mut world,
            &mut entities,
            direct_pos,
            0,
            true,
            false,
            &mut rng,
        );
        assert!(direct.cleaned_copper_positions.contains(&direct_copper));
        assert_eq!(
            world
                .get_block(direct_copper)
                .map_err(|e| format!("{e:?}"))?,
            state_named("copper_block")?
        );
        assert!(!direct.fire_positions.is_empty());
        Ok(())
    }

    #[test]
    fn anvil_dropped_above_torch_passes_through_to_torch_y_and_emits_1029() -> Result<(), String> {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut entities = TestEntities::default();
        let mut rng = TickRng::new(77);
        let mut mgr = FallingBlockManager::new();

        let stone = state_named("stone")?;
        let torch = state_named("torch")?;
        let anvil = state_named("anvil")?;

        let torch_pos = BlockPos { x: 0, y: 64, z: 0 };
        let anvil_start = BlockPos { x: 0, y: 67, z: 0 };
        world
            .set_block(BlockPos { x: 0, y: 63, z: 0 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(torch_pos, torch)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(anvil_start, anvil)
            .map_err(|e| format!("{e:?}"))?;

        mgr.spawn_if_unsupported(&mut world, anvil_start)
            .map_err(|e| format!("{e:?}"))?;

        let mut landed = Vec::new();
        for _ in 0..80 {
            landed.extend(mgr.tick_all(&mut world, &mut entities, &mut rng));
            if mgr.is_empty() {
                break;
            }
        }
        assert!(mgr.is_empty());
        assert_eq!(landed.len(), 1);
        assert_eq!(landed[0].pos, torch_pos);
        assert_eq!(landed[0].placed_state, None);
        let anvil_item = item_from_name("anvil").ok_or("missing anvil item")?;
        let chipped_item = item_from_name("chipped_anvil").ok_or("missing chipped_anvil item")?;
        assert!(
            landed[0].dropped_item == Some(anvil_item)
                || landed[0].dropped_item == Some(chipped_item)
        );
        assert!(
            entities
                .level_events
                .iter()
                .any(|&(p, ev, _)| p == torch_pos && ev == LEVEL_EVENT_ANVIL_DESTROY)
        );
        assert_eq!(
            world
                .get_block(BlockPos { x: 0, y: 65, z: 0 })
                .map_err(|e| format!("{e:?}"))?,
            VanillaBlockState::AIR
        );
        Ok(())
    }

    #[test]
    fn scheduled_block_and_fire_ticks_execute_spread_rain_and_block_updates() -> Result<(), String>
    {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut entities = TestEntities::default();
        let mut falling = FallingBlockManager::new();
        let mut queue = ScheduledTickQueue::new();
        let mut rng = TickRng::new(777);

        let planks = state_named("oak_planks")?;
        let fire = state_named("fire")?;
        let frosted = state_named("frosted_ice")?;

        // 1. Scheduled Block tick on frosted_ice advances age / melts to water
        let ice_pos = BlockPos {
            x: 10,
            y: 64,
            z: 10,
        };
        world
            .set_block(
                ice_pos,
                with_property(frosted, "age", "3").ok_or("frosted age")?,
            )
            .map_err(|e| format!("{e:?}"))?;
        queue.schedule(ice_pos, TickKind::Block, 1, 0, 0);

        // 2. Scheduled Fire tick spreads onto adjacent planks and reschedules itself
        let floor_pos = BlockPos { x: 0, y: 63, z: 0 };
        let fire_pos = BlockPos { x: 0, y: 64, z: 0 };
        world
            .set_block(floor_pos, planks)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 1, y: 63, z: 0 }, planks)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(fire_pos, fire)
            .map_err(|e| format!("{e:?}"))?;
        queue.schedule(fire_pos, TickKind::Fire, 1, 0, 0);

        let out = queue.step_due_ticks(
            &mut world,
            &mut entities,
            &mut falling,
            1,
            MAX_SCHEDULED_TICKS_PER_TICK,
            &mut rng,
        );
        assert_eq!(out.block_ticks_executed, 1);
        assert_eq!(out.fire_ticks_executed, 1);
        assert_eq!(
            world.get_block(ice_pos).map_err(|e| format!("{e:?}"))?,
            fluid_to_block_state(FluidId::WATER, 8, false)
        );
        assert!(!queue.is_empty());

        // 3. Rain extinguishes exposed fire over multiple fire ticks
        world.raining = true;
        let mut extinguished = false;
        for t in 2..=600 {
            let _ = queue.step_due_ticks(
                &mut world,
                &mut entities,
                &mut falling,
                t,
                MAX_SCHEDULED_TICKS_PER_TICK,
                &mut rng,
            );
            if world.get_block(fire_pos).map_err(|e| format!("{e:?}"))? == VanillaBlockState::AIR {
                extinguished = true;
                break;
            }
        }
        assert!(extinguished);
        Ok(())
    }

    #[test]
    fn random_tick_section_clamps_extreme_speed_to_bound() -> Result<(), String> {
        let mut world_clamped = TestWorld::new(DimensionId::Overworld);
        let mut world_exact = TestWorld::new(DimensionId::Overworld);
        let env = TestEnv::default();
        let mut entities_clamped = TestEntities::default();
        let mut entities_exact = TestEntities::default();
        let grass = state_named("grass_block")?;
        let chunk = ChunkPos { x: 0, z: 0 };
        for y in 64..80 {
            for z in 0..16 {
                for x in 0..16 {
                    let pos = BlockPos { x, y, z };
                    world_clamped
                        .set_block(pos, grass)
                        .map_err(|e| format!("{e:?}"))?;
                    world_exact
                        .set_block(pos, grass)
                        .map_err(|e| format!("{e:?}"))?;
                }
            }
        }
        let mut rng_clamped = TickRng::new(12345);
        let mut rng_exact = TickRng::new(12345);
        let sum_clamped = RandomTickEngine::tick_section(
            &mut world_clamped,
            &env,
            &mut entities_clamped,
            chunk,
            4,
            u32::MAX,
            &mut rng_clamped,
        );
        let sum_exact = RandomTickEngine::tick_section(
            &mut world_exact,
            &env,
            &mut entities_exact,
            chunk,
            4,
            MAX_RANDOM_TICK_SPEED,
            &mut rng_exact,
        );
        assert!(
            sum_clamped.blocks_ticked > 0
                && sum_clamped.blocks_ticked <= MAX_RANDOM_TICK_SPEED as usize
        );
        assert_eq!(sum_clamped.blocks_ticked, sum_exact.blocks_ticked);
        assert_eq!(sum_clamped.blocks_mutated, sum_exact.blocks_mutated);
        assert_eq!(rng_clamped.next_int(1000), rng_exact.next_int(1000));
        Ok(())
    }
    #[test]
    fn tick_random_stream_and_environment_transitions() -> Result<(), String> {
        let mut rng = TickRng::new(123);
        let mut reference = ironleaf_model::xoroshiro::Xoroshiro128PlusPlus::from_seed(123);
        for n in [1, 3, 17, 12345, i32::MAX] {
            assert_eq!(
                rng.next_int(n as u32),
                reference
                    .next_int(n, 64)
                    .map_err(|e| format!("{e:?}"))?
                    .value as u32
            );
        }
        let pos = BlockPos { x: 0, y: 65, z: 0 };
        let below = BlockPos { y: 64, ..pos };
        let above = BlockPos { y: 66, ..pos };
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut entities = TestEntities::default();
        let mut q = ScheduledTickQueue::new();
        let mut falling = FallingBlockManager::default();
        world
            .blocks
            .insert(below, state_by_name("soul_sand").ok_or("sand")?);
        world
            .blocks
            .insert(pos, state_by_name("water").ok_or("water")?);
        world.blocks.insert(
            above,
            fluid_to_block_state(FluidId::FLOWING_WATER, 5, false),
        );
        q.execute_block_tick(&mut world, &mut entities, &mut falling, pos, 1, &mut rng);
        assert_eq!(block_name(world.blocks[&pos]), Some("bubble_column"));
        assert_eq!(block_name(world.blocks[&above]), Some("water"));
        world.blocks.insert(
            pos,
            with_waterlogged(state_by_name("dried_ghast").ok_or("ghast")?, true)
                .ok_or("waterlogged")?,
        );
        for i in 1..=4 {
            let step = q.execute_block_tick(
                &mut world,
                &mut entities,
                &mut falling,
                pos,
                i * 6000,
                &mut rng,
            );
            if i == 4 {
                assert_eq!(step.hatchlings.len(), 1);
            }
        }
        let env = TestEnv::default();
        let mut summary = RandomTickSummary::default();
        let nylium = state_by_name("warped_nylium").ok_or("nylium")?;
        world.blocks.insert(pos, nylium);
        world
            .blocks
            .insert(above, state_by_name("stone").ok_or("stone")?);
        RandomTickEngine::random_tick_block(
            &mut world,
            &env,
            &mut entities,
            pos,
            nylium,
            &mut rng,
            &mut summary,
        );
        assert_eq!(block_name(world.blocks[&pos]), Some("netherrack"));
        let budding = state_by_name("budding_amethyst").ok_or("budding")?;
        world.blocks.insert(pos, budding);
        for _ in 0..500 {
            RandomTickEngine::random_tick_block(
                &mut world,
                &env,
                &mut entities,
                pos,
                budding,
                &mut rng,
                &mut summary,
            );
        }
        assert!(
            world
                .blocks
                .values()
                .any(|&s| block_name(s) == Some("amethyst_cluster"))
        );
        Ok(())
    }

    #[test]
    fn lava_ignition_turtle_hatch_and_eyeblossom_cycle() -> Result<(), String> {
        let mut w = TestWorld::new(DimensionId::Overworld);
        let mut rng = TickRng::new(44);
        let mut ev = TestEntities::default();
        let env = TestEnv::default();
        let mut summary = RandomTickSummary::default();
        let p = BlockPos { x: 0, y: 66, z: 0 };
        let mut tick = |world: &mut TestWorld, state, summary: &mut RandomTickSummary| {
            world.blocks.insert(p, state);
            RandomTickEngine::random_tick_block(world, &env, &mut ev, p, state, &mut rng, summary);
        };
        for x in -1..=1 {
            for z in -1..=1 {
                w.blocks
                    .insert(BlockPos { x, z, ..p }, state_named("oak_planks")?);
            }
        }
        for _ in 0..20 {
            tick(&mut w, state_named("lava")?, &mut summary);
        }
        assert!(
            w.blocks
                .values()
                .any(|&state| block_name(state) == Some("fire"))
        );
        w.blocks.clear();
        w.tick = 21500;
        w.blocks
            .insert(BlockPos { y: 65, ..p }, state_named("sand")?);
        let egg = with_property(state_named("turtle_egg")?, "eggs", "3").ok_or("eggs")?;
        tick(
            &mut w,
            with_property(egg, "hatch", "2").ok_or("hatch")?,
            &mut summary,
        );
        assert!(is_air(w.get_block(p).map_err(|e| format!("{e:?}"))?));
        assert_eq!(
            summary.hatchlings,
            [(p, crate::entities::EntityTypeId::TURTLE, 3)]
        );
        tick(&mut w, state_named("closed_eyeblossom")?, &mut summary);
        assert_eq!(block_name(w.blocks[&p]), Some("open_eyeblossom"));
        w.tick = 6000;
        tick(&mut w, state_named("open_eyeblossom")?, &mut summary);
        assert_eq!(block_name(w.blocks[&p]), Some("closed_eyeblossom"));
        Ok(())
    }
}
