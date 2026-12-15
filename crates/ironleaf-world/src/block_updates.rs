//! Deterministic neighbor block-state update propagation matching MC 26.3
//! `CollectingNeighborUpdater` (`WEST, EAST, DOWN, UP, NORTH, SOUTH` depth-first stack +
//! `addedThisLayer`, default `MAX_NEIGHBOR_UPDATES = 1_000_000`).

use std::collections::{BTreeSet, VecDeque};

use ironleaf_model::{
    BlockId, BlockPos, BlockState, BlockWorld, FluidId, VanillaBlockState, WorldAccess, WorldError,
    blocks::{
        self, FLAG_SOLID_BLOCKING, block_meta, blocks_motion, collision_shapes,
        default_state_by_name, fluid_at, get_property, is_air, is_replaceable, is_solid,
        is_waterlogged, shape_box, state_flags, state_to_block, with_property,
    },
};

use crate::ChunkStore;
use crate::vanilla_features::{BlockTagId, block_in_tag};
use ironleaf_model::tags::has_block_tag as tagged;
mod support;
pub use support::tick_support;

pub const MAX_NEIGHBOR_UPDATES: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    West,
    East,
    Down,
    Up,
    North,
    South,
}

impl Direction {
    /// Vanilla MC `NeighborUpdater.UPDATE_ORDER`.
    pub const UPDATE_ORDER: [Self; 6] = [
        Self::West,
        Self::East,
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
    ];

    pub const HORIZONTAL: [Self; 4] = [Self::North, Self::South, Self::West, Self::East];

    #[inline]
    pub const fn offset(self, pos: BlockPos) -> BlockPos {
        match self {
            Self::West => BlockPos {
                x: pos.x - 1,
                y: pos.y,
                z: pos.z,
            },
            Self::East => BlockPos {
                x: pos.x + 1,
                y: pos.y,
                z: pos.z,
            },
            Self::Down => BlockPos {
                x: pos.x,
                y: pos.y - 1,
                z: pos.z,
            },
            Self::Up => BlockPos {
                x: pos.x,
                y: pos.y + 1,
                z: pos.z,
            },
            Self::North => BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z - 1,
            },
            Self::South => BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z + 1,
            },
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::West => Self::East,
            Self::East => Self::West,
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
        }
    }

    #[inline]
    pub const fn clock_wise(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
            other => other,
        }
    }

    #[inline]
    pub const fn counter_clock_wise(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
            Self::East => Self::North,
            other => other,
        }
    }

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::West => "west",
            Self::East => "east",
            Self::Down => "down",
            Self::Up => "up",
            Self::North => "north",
            Self::South => "south",
        }
    }

    #[inline]
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "west" => Some(Self::West),
            "east" => Some(Self::East),
            "down" => Some(Self::Down),
            "up" => Some(Self::Up),
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            _ => None,
        }
    }

    #[inline]
    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::North | Self::South | Self::West | Self::East)
    }

    #[inline]
    const fn side_flag_bit(self) -> u8 {
        match self {
            Self::Down => 0x01,
            Self::Up => 0x02,
            Self::North => 0x04,
            Self::South => 0x08,
            Self::West => 0x10,
            Self::East => 0x20,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateSummary {
    pub processed: usize,
    pub mutated: Vec<(BlockPos, VanillaBlockState, VanillaBlockState)>,
    pub dropped: Vec<(BlockPos, VanillaBlockState)>,
    pub block_ticks: Vec<(BlockPos, u32)>,
    pub fluid_ticks: Vec<BlockPos>,
    pub falling_triggers: Vec<BlockPos>,
    pub truncated: bool,
}

trait UpdateBackend {
    fn time(&self) -> u64 {
        0
    }
    fn get(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError>;
    fn set(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError>;
    fn schedule_block_tick(&mut self, _pos: BlockPos, _delay: u32, _priority: i8) {}
    fn schedule_fluid_tick(&mut self, _pos: BlockPos, _delay: u32, _priority: i8) {}
}

struct WorldAccessBackend<'a>(&'a mut dyn WorldAccess);

impl UpdateBackend for WorldAccessBackend<'_> {
    fn time(&self) -> u64 {
        self.0.world_tick()
    }
    fn get(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
        self.0.get_block(pos)
    }

    fn set(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError> {
        self.0.set_block(pos, state)
    }

    fn schedule_block_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        self.0.schedule_block_tick(pos, delay, priority);
    }

    fn schedule_fluid_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        self.0.schedule_fluid_tick(pos, delay, priority);
    }
}

struct ChunkStoreBackend<'a>(&'a mut ChunkStore);

impl UpdateBackend for ChunkStoreBackend<'_> {
    fn get(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
        self.0.block(pos).map(|b| VanillaBlockState(b.0))
    }

    fn set(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError> {
        self.0
            .set_block(pos, BlockState(state.0))
            .map(|b| VanillaBlockState(b.0))
    }
}

/// Propagates deterministic neighbor updates starting from `origin` (plus `origin` itself
/// if `include_origin` is true) over a `WorldAccess` implementation.
pub fn propagate_neighbor_updates(
    world: &mut dyn WorldAccess,
    origin: BlockPos,
    include_origin: bool,
) -> UpdateSummary {
    propagate_neighbor_updates_with_limit(world, origin, include_origin, Some(MAX_NEIGHBOR_UPDATES))
}

/// Propagates neighbor updates over `WorldAccess` with an optional chained update limit
/// (`None` = unlimited, matching MC `maxChainedNeighborUpdates < 0`).
pub fn propagate_neighbor_updates_with_limit(
    world: &mut dyn WorldAccess,
    origin: BlockPos,
    include_origin: bool,
    max_updates: Option<usize>,
) -> UpdateSummary {
    let mut backend = WorldAccessBackend(world);
    run_propagation(&mut backend, origin, include_origin, max_updates)
}

/// Propagates deterministic neighbor updates over a `ChunkStore` storing canonical `VanillaBlockState` IDs.
pub fn propagate_neighbor_updates_in_store(
    store: &mut ChunkStore,
    origin: BlockPos,
    include_origin: bool,
) -> UpdateSummary {
    propagate_neighbor_updates_in_store_with_limit(
        store,
        origin,
        include_origin,
        Some(MAX_NEIGHBOR_UPDATES),
    )
}

/// Propagates neighbor updates over `ChunkStore` with an optional chained update limit
/// (`None` = unlimited, matching MC `maxChainedNeighborUpdates < 0`).
pub fn propagate_neighbor_updates_in_store_with_limit(
    store: &mut ChunkStore,
    origin: BlockPos,
    include_origin: bool,
    max_updates: Option<usize>,
) -> UpdateSummary {
    let mut backend = ChunkStoreBackend(store);
    run_propagation(&mut backend, origin, include_origin, max_updates)
}

#[derive(Debug, Clone, Copy)]
enum NeighborUpdate {
    Single { pos: BlockPos },
    Multi { source_pos: BlockPos, idx: usize },
}

/// Depth-first `CollectingNeighborUpdater` (`CollectingNeighborUpdater.java:17-216`).
struct CollectingNeighborUpdater {
    stack: Vec<NeighborUpdate>,
    added_this_layer: Vec<NeighborUpdate>,
    count: usize,
    max_chained: Option<usize>,
}

impl CollectingNeighborUpdater {
    fn new(max_chained: Option<usize>) -> Self {
        Self {
            stack: Vec::new(),
            added_this_layer: Vec::new(),
            count: 0,
            max_chained,
        }
    }

    fn enqueue(&mut self, update: NeighborUpdate, summary: &mut UpdateSummary) {
        let too_many = self.max_chained.is_some_and(|max| self.count >= max);
        self.count += 1;
        if !too_many {
            self.added_this_layer.push(update);
        } else if Some(self.count - 1) == self.max_chained {
            summary.truncated = true;
        }
    }
}

fn run_propagation(
    backend: &mut dyn UpdateBackend,
    origin: BlockPos,
    include_origin: bool,
    max_updates: Option<usize>,
) -> UpdateSummary {
    let mut summary = UpdateSummary::default();
    let mut updater = CollectingNeighborUpdater::new(max_updates);
    let mut recorded_fluids: BTreeSet<BlockPos> = BTreeSet::new();
    let mut recorded_falling: BTreeSet<BlockPos> = BTreeSet::new();

    if include_origin {
        updater.enqueue(NeighborUpdate::Single { pos: origin }, &mut summary);
    }
    updater.enqueue(
        NeighborUpdate::Multi {
            source_pos: origin,
            idx: 0,
        },
        &mut summary,
    );

    while !updater.stack.is_empty() || !updater.added_this_layer.is_empty() {
        for update in updater.added_this_layer.drain(..).rev() {
            updater.stack.push(update);
        }
        while updater.added_this_layer.is_empty() {
            let Some(top) = updater.stack.last_mut() else {
                break;
            };
            let (pos, keep_on_stack) = match top {
                NeighborUpdate::Single { pos } => (*pos, false),
                NeighborUpdate::Multi { source_pos, idx } => {
                    let dir = Direction::UPDATE_ORDER[*idx];
                    let np = dir.offset(*source_pos);
                    *idx += 1;
                    (np, *idx < Direction::UPDATE_ORDER.len())
                }
            };
            if !keep_on_stack {
                updater.stack.pop();
            }
            process_neighbor_pos(
                backend,
                pos,
                &mut updater,
                &mut summary,
                &mut recorded_fluids,
                &mut recorded_falling,
            );
            if !keep_on_stack {
                break;
            }
        }
    }

    summary
}

fn process_neighbor_pos(
    backend: &mut dyn UpdateBackend,
    pos: BlockPos,
    updater: &mut CollectingNeighborUpdater,
    summary: &mut UpdateSummary,
    recorded_fluids: &mut BTreeSet<BlockPos>,
    recorded_falling: &mut BTreeSet<BlockPos>,
) {
    summary.processed += 1;

    let Ok(current) = backend.get(pos) else {
        return;
    };
    let prev_name = block_name_of(current);
    let mut mutated_here = false;
    let mut after = current;

    if let Some(next) = support::neighbor_state(backend, pos, current, summary)
        && next != current
        && let Ok(prev) = backend.set(pos, next)
    {
        mutated_here = true;
        after = next;
        if (is_air(next) || (block_name_of(next) == Some("water") && is_waterlogged(prev)))
            && !is_air(prev)
        {
            summary.dropped.push((pos, prev));
        }
        summary.mutated.push((pos, prev, next));
        updater.enqueue(
            NeighborUpdate::Multi {
                source_pos: pos,
                idx: 0,
            },
            summary,
        );
        if prev_name == Some("redstone_wire") || block_name_of(next) == Some("redstone_wire") {
            enqueue_indirect_wire_neighbors(pos, updater, summary);
        }
    }

    if (fluid_at(current).is_some() || is_waterlogged(current) || is_waterlogged(after))
        && recorded_fluids.insert(pos)
    {
        summary.fluid_ticks.push(pos);
        if is_waterlogged(current) || is_waterlogged(after) {
            backend.schedule_fluid_tick(pos, 5, 0);
        }
    }

    if block_name_of(after) == Some("redstone_wire") {
        recompute_wire_network_power(backend, pos, summary, updater);
    } else if mutated_here {
        // Notify any adjacent wires if a signal source or conductor changed shape/state.
        for dir in Direction::UPDATE_ORDER {
            let np = dir.offset(pos);
            if backend
                .get(np)
                .is_ok_and(|s| block_name_of(s) == Some("redstone_wire"))
            {
                updater.enqueue(NeighborUpdate::Single { pos: np }, summary);
            }
        }
    }

    if let Ok(final_state) = backend.get(pos)
        && is_gravity_block_state(final_state)
        && should_gravity_fall(backend, pos, final_state)
        && recorded_falling.insert(pos)
    {
        summary.falling_triggers.push(pos);
        backend.schedule_block_tick(pos, 2, 0);
    }
}

fn enqueue_indirect_wire_neighbors(
    pos: BlockPos,
    updater: &mut CollectingNeighborUpdater,
    summary: &mut UpdateSummary,
) {
    for dir in Direction::HORIZONTAL {
        let side = dir.offset(pos);
        updater.enqueue(
            NeighborUpdate::Single {
                pos: Direction::Up.offset(side),
            },
            summary,
        );
        updater.enqueue(
            NeighborUpdate::Single {
                pos: Direction::Down.offset(side),
            },
            summary,
        );
    }
}

fn block_name_of(state: VanillaBlockState) -> Option<&'static str> {
    state_to_block(state).and_then(block_meta).map(|m| m.name)
}

fn has_sturdy_support(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    dir_from_support: Direction,
) -> bool {
    let Ok(st) = backend.get(pos) else {
        return false;
    };
    if is_air(st)
        || fluid_at(st).is_some_and(|(fid, _, _)| {
            fid == FluidId::WATER
                || fid == FluidId::FLOWING_WATER
                || fid == FluidId::LAVA
                || fid == FluidId::FLOWING_LAVA
        }) && !is_waterlogged(st)
    {
        return false;
    }
    is_face_sturdy(st, dir_from_support)
}

fn is_full_sturdy_face(state: VanillaBlockState) -> bool {
    !is_air(state) && blocks::side_flags(state) & 0x3f == 0x3f && is_solid(state)
}

#[inline]
pub fn is_face_sturdy(state: VanillaBlockState, dir: Direction) -> bool {
    !is_air(state) && (blocks::side_flags(state) & dir.side_flag_bit()) != 0
}

#[inline]
fn is_redstone_conductor(state: VanillaBlockState) -> bool {
    (state_flags(state) & FLAG_SOLID_BLOCKING) != 0
}

fn replacement_for_broken(state: VanillaBlockState) -> VanillaBlockState {
    if is_waterlogged(state) {
        blocks::fluid_to_block_state(FluidId::WATER, 8, false)
    } else {
        VanillaBlockState::AIR
    }
}

fn compute_updated_state(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let bid = state_to_block(state)?;
    let name = block_meta(bid)?.name;

    if tagged(state, "stairs") {
        return update_stairs(backend, pos, state);
    }
    if tagged(state, "fences") {
        return update_fence(backend, pos, state, name);
    }
    if tagged(state, "fence_gates") {
        return update_fence_gate(backend, pos, state);
    }
    if tagged(state, "walls") {
        return update_wall(backend, pos, state);
    }
    if is_pane_or_bars(state) {
        return update_pane_or_bars(backend, pos, state);
    }
    if matches!(name, "chest" | "trapped_chest") || tagged(state, "copper_chests") {
        return update_chest(backend, pos, state, bid);
    }
    if tagged(state, "doors") {
        return update_door(backend, pos, state, bid);
    }
    if tagged(state, "trapdoors") {
        return update_trapdoor(backend, pos, state);
    }
    if is_tall_plant(name) {
        return update_tall_plant(backend, pos, state, bid, name);
    }
    if tagged(state, "beds") {
        return update_bed(backend, pos, state, bid);
    }
    if name == "scaffolding" {
        return update_scaffolding(backend, pos, state);
    }
    if matches!(name, "farmland" | "dirt_path") {
        return update_farmland(backend, pos, state);
    }
    if tagged(state, "concrete_powders") {
        return update_concrete_powder(backend, pos, state, name);
    }
    if name == "pointed_dripstone" {
        return update_pointed_dripstone(backend, pos, state);
    }
    if is_rail_name(name) {
        return update_rail(backend, pos, state, name);
    }
    if name == "redstone_wire" {
        return update_redstone_wire(backend, pos, state);
    }
    if name == "repeater" {
        return update_repeater(backend, pos, state);
    }
    if name == "redstone_lamp" {
        return update_redstone_lamp(backend, pos, state);
    }
    if name == "hopper" {
        return update_hopper(backend, pos, state);
    }
    if name == "piston_head" {
        return update_piston_head(backend, pos, state);
    }
    if name == "vine" {
        return update_vine(backend, pos, state);
    }
    if matches!(name, "glow_lichen" | "sculk_vein" | "resin_clump") {
        return update_multiface_growth(backend, pos, state);
    }
    if matches!(name, "attached_pumpkin_stem" | "attached_melon_stem") {
        return update_attached_stem(backend, pos, state, name);
    }
    if block_in_tag(state, BlockTagId::Leaves) {
        return support::leaves(backend, pos, state);
    }
    if name == "bell" {
        return support::bell(backend, pos, state);
    }
    if tagged(state, "candles")
        || tagged(state, "candle_cakes")
        || matches!(name, "frogspawn" | "cake")
        || block_in_tag(state, BlockTagId::FlowerPots)
    {
        let below = Direction::Down.offset(pos);
        let ok = match name {
            "frogspawn" => backend
                .get(below)
                .is_ok_and(|s| fluid_at(s).is_some_and(|(f, _, _)| f.is_water())),
            "cake" => backend.get(below).is_ok_and(is_solid),
            _ => support::center(backend, below, Direction::Up),
        };
        return (!ok).then(|| replacement_for_broken(state));
    }
    if name == "ladder" || name == "tripwire_hook" {
        let dir = Direction::from_name(get_property(state, "facing")?)?;
        return (!has_sturdy_support(backend, dir.opposite().offset(pos), dir))
            .then(|| replacement_for_broken(state));
    }
    if name == "big_dripleaf"
        && backend
            .get(Direction::Up.offset(pos))
            .ok()
            .and_then(block_name_of)
            == Some("big_dripleaf")
    {
        let stem = default_state_by_name("big_dripleaf_stem")?;
        return with_property(
            with_property(stem, "facing", get_property(state, "facing")?)?,
            "waterlogged",
            get_property(state, "waterlogged")?,
        );
    }
    if needs_support_check(state, name) {
        if let Some(broken) = check_support(backend, pos, state, name) {
            return Some(broken);
        }
        if name == "chorus_plant" {
            let mut next = state;
            for d in Direction::UPDATE_ORDER {
                let n = backend.get(d.offset(pos)).ok().and_then(block_name_of);
                let connected = matches!(n, Some("chorus_plant" | "chorus_flower"))
                    || (d == Direction::Down && n == Some("end_stone"));
                next = with_property(next, d.as_str(), if connected { "true" } else { "false" })?;
            }
            return Some(next);
        }
        return support::growing(backend, pos, state, name);
    }

    None
}

// ---------------------------------------------------------------------------
// 1. Stairs Shape
// ---------------------------------------------------------------------------

fn is_stairs(state: VanillaBlockState) -> bool {
    tagged(state, "stairs")
}

fn can_take_stairs_shape(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    facing: Direction,
    half: &str,
) -> bool {
    let Ok(other) = backend.get(pos) else {
        return true;
    };
    if !is_stairs(other) {
        return true;
    }
    get_property(other, "facing") != Some(facing.as_str())
        || get_property(other, "half") != Some(half)
}

fn update_stairs(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let facing = Direction::from_name(get_property(state, "facing")?)?;
    let half = get_property(state, "half")?;

    let front_pos = facing.offset(pos);
    let mut new_shape = "straight";
    if let Ok(front) = backend.get(front_pos)
        && is_stairs(front)
        && get_property(front, "half") == Some(half)
        && let Some(front_facing) = get_property(front, "facing").and_then(Direction::from_name)
        && front_facing != facing
        && front_facing != facing.opposite()
        && can_take_stairs_shape(backend, front_facing.opposite().offset(pos), facing, half)
    {
        new_shape = if front_facing == facing.counter_clock_wise() {
            "outer_left"
        } else {
            "outer_right"
        };
    }

    if new_shape == "straight" {
        let back_pos = facing.opposite().offset(pos);
        if let Ok(back) = backend.get(back_pos)
            && is_stairs(back)
            && get_property(back, "half") == Some(half)
            && let Some(back_facing) = get_property(back, "facing").and_then(Direction::from_name)
            && back_facing != facing
            && back_facing != facing.opposite()
            && can_take_stairs_shape(backend, back_facing.offset(pos), facing, half)
        {
            new_shape = if back_facing == facing.counter_clock_wise() {
                "inner_left"
            } else {
                "inner_right"
            };
        }
    }

    with_property(state, "shape", new_shape)
}

// ---------------------------------------------------------------------------
// 2. Fences, Walls, Panes & Bars
// ---------------------------------------------------------------------------

pub(crate) fn fence_connects_to(
    neighbor: VanillaBlockState,
    dir: Direction,
    self_name: &str,
) -> bool {
    let Some(n_name) = block_name_of(neighbor) else {
        return false;
    };
    if tagged(neighbor, "fences") {
        let self_is_nether = self_name == "nether_brick_fence";
        let other_is_nether = n_name == "nether_brick_fence";
        return self_is_nether == other_is_nether;
    }
    if tagged(neighbor, "fence_gates")
        && let Some(gate_facing) = get_property(neighbor, "facing").and_then(Direction::from_name)
    {
        return gate_facing != dir && gate_facing != dir.opposite();
    }
    is_full_sturdy_face(neighbor)
}

fn update_fence(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    self_name: &str,
) -> Option<VanillaBlockState> {
    let mut updated = state;
    for dir in Direction::HORIZONTAL {
        let conn = backend
            .get(dir.offset(pos))
            .is_ok_and(|n| fence_connects_to(n, dir, self_name));
        updated = with_property(updated, dir.as_str(), if conn { "true" } else { "false" })?;
    }
    Some(updated)
}

fn is_wall_connectable(neighbor: VanillaBlockState, dir: Direction) -> bool {
    if tagged(neighbor, "walls") || is_pane_or_bars(neighbor) {
        return true;
    }
    if tagged(neighbor, "fence_gates")
        && let Some(gate_facing) = get_property(neighbor, "facing").and_then(Direction::from_name)
    {
        return gate_facing != dir && gate_facing != dir.opposite();
    }
    is_full_sturdy_face(neighbor)
}

fn is_wall_post_override(state: VanillaBlockState) -> bool {
    tagged(state, "wall_post_override")
}

fn is_above_covering_box(above: VanillaBlockState, target_xz: [f32; 4]) -> bool {
    if is_air(above) {
        return false;
    }
    collision_shapes(above).iter().any(|&idx| {
        shape_box(idx).is_some_and(|b| {
            b.min[1] <= 0.001
                && b.min[0] <= target_xz[0] + 0.001
                && b.max[0] >= target_xz[2] - 0.001
                && b.min[2] <= target_xz[1] + 0.001
                && b.max[2] >= target_xz[3] - 0.001
        })
    })
}

fn wall_test_box(dir: Direction) -> [f32; 4] {
    match dir {
        Direction::North => [0.4375, 0.0, 0.5625, 0.5625],
        Direction::South => [0.4375, 0.4375, 0.5625, 1.0],
        Direction::West => [0.0, 0.4375, 0.5625, 0.5625],
        Direction::East => [0.4375, 0.4375, 1.0, 0.5625],
        _ => [0.4375, 0.4375, 0.5625, 0.5625],
    }
}

fn update_wall(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let above = backend
        .get(Direction::Up.offset(pos))
        .unwrap_or(VanillaBlockState::AIR);
    let above_full = is_full_sturdy_face(above);
    let above_is_wall = tagged(above, "walls");

    let mut updated = state;
    let mut side_vals = ["none"; 4]; // N, S, W, E
    for (idx, dir) in Direction::HORIZONTAL.iter().enumerate() {
        let conn = backend
            .get(dir.offset(pos))
            .is_ok_and(|n| is_wall_connectable(n, *dir));
        let side_val = if !conn {
            "none"
        } else if above_full
            || (above_is_wall && get_property(above, dir.as_str()).is_some_and(|v| v != "none"))
            || is_above_covering_box(above, wall_test_box(*dir))
        {
            "tall"
        } else {
            "low"
        };
        side_vals[idx] = side_val;
        updated = with_property(updated, dir.as_str(), side_val)?;
    }

    // MC 26.3 `WallBlock.shouldRaisePost`:
    // 1. Wall above has `up=true` -> true.
    // 2. Standalone pillar or corner/T-junction/dead-end -> true.
    // 3. Straight or 4-way wall with opposite `tall` sides -> false.
    // 4. Otherwise raise post if above is in `WALL_POST_OVERRIDE` or covers center `[7/16..9/16]^2`.
    let above_has_post = above_is_wall && get_property(above, "up") == Some("true");
    let has_up = if above_has_post {
        true
    } else {
        let n_none = side_vals[0] == "none";
        let s_none = side_vals[1] == "none";
        let w_none = side_vals[2] == "none";
        let e_none = side_vals[3] == "none";
        let has_corner =
            (n_none && s_none && w_none && e_none) || (n_none != s_none) || (w_none != e_none);
        if has_corner {
            true
        } else {
            let has_high_wall = (side_vals[0] == "tall" && side_vals[1] == "tall")
                || (side_vals[2] == "tall" && side_vals[3] == "tall");
            if has_high_wall {
                false
            } else {
                is_wall_post_override(above)
                    || is_above_covering_box(above, [0.4375, 0.4375, 0.5625, 0.5625])
            }
        }
    };
    with_property(updated, "up", if has_up { "true" } else { "false" })
}

fn update_fence_gate(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let facing = Direction::from_name(get_property(state, "facing")?)?;
    let cw = facing.clock_wise();
    let ccw = facing.counter_clock_wise();
    let is_wall_at = |dir: Direction| {
        backend
            .get(dir.offset(pos))
            .is_ok_and(|s| tagged(s, "walls"))
    };
    let in_wall = is_wall_at(cw) || is_wall_at(ccw);
    let mut updated = with_property(state, "in_wall", if in_wall { "true" } else { "false" })?;
    let signal = has_neighbor_signal(backend, pos);
    let powered = get_property(updated, "powered") == Some("true");
    if signal != powered {
        let flag = if signal { "true" } else { "false" };
        updated = with_property(updated, "powered", flag)?;
        updated = with_property(updated, "open", flag)?;
    }
    Some(updated)
}

// The block registry has a bars tag but no glass pane tag.
fn is_pane_or_bars(state: VanillaBlockState) -> bool {
    tagged(state, "bars")
        || matches!(
            block_name_of(state),
            Some(
                "glass_pane"
                    | "white_stained_glass_pane"
                    | "orange_stained_glass_pane"
                    | "magenta_stained_glass_pane"
                    | "light_blue_stained_glass_pane"
                    | "yellow_stained_glass_pane"
                    | "lime_stained_glass_pane"
                    | "pink_stained_glass_pane"
                    | "gray_stained_glass_pane"
                    | "light_gray_stained_glass_pane"
                    | "cyan_stained_glass_pane"
                    | "purple_stained_glass_pane"
                    | "blue_stained_glass_pane"
                    | "brown_stained_glass_pane"
                    | "green_stained_glass_pane"
                    | "red_stained_glass_pane"
                    | "black_stained_glass_pane"
            )
        )
}

fn update_pane_or_bars(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let mut updated = state;
    for dir in Direction::HORIZONTAL {
        let conn = backend.get(dir.offset(pos)).is_ok_and(|n| {
            is_pane_or_bars(n) || tagged(n, "walls") || is_face_sturdy(n, dir.opposite())
        });
        updated = with_property(updated, dir.as_str(), if conn { "true" } else { "false" })?;
    }
    Some(updated)
}

// ---------------------------------------------------------------------------
// 3. Chest Pairing (single / left / right)
// ---------------------------------------------------------------------------

fn update_chest(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    bid: BlockId,
) -> Option<VanillaBlockState> {
    let facing = Direction::from_name(get_property(state, "facing")?)?;
    let current_type = get_property(state, "type")?;
    let left_dir = facing.clock_wise();
    let right_dir = facing.counter_clock_wise();

    let partner_type_at = |dir: Direction| -> Option<&'static str> {
        let other = backend.get(dir.offset(pos)).ok()?;
        if state_to_block(other) == Some(bid)
            && get_property(other, "facing") == Some(facing.as_str())
        {
            get_property(other, "type")
        } else {
            None
        }
    };

    // Preserve an existing pair's direction unless that partner disappeared or paired elsewhere,
    // preventing a 3rd adjacent chest from hijacking one half of a double chest.
    let new_type = match current_type {
        "left" => match partner_type_at(left_dir) {
            Some("right" | "single") => "left",
            _ => "single",
        },
        "right" => match partner_type_at(right_dir) {
            Some("left" | "single") => "right",
            _ => "single",
        },
        _ => {
            if partner_type_at(left_dir) == Some("right") {
                "left"
            } else if partner_type_at(right_dir) == Some("left") {
                "right"
            } else if partner_type_at(left_dir) == Some("single") {
                "left"
            } else if partner_type_at(right_dir) == Some("single") {
                "right"
            } else {
                "single"
            }
        }
    };
    with_property(state, "type", new_type)
}

// ---------------------------------------------------------------------------
// 4. Paired Halves (Doors, Trapdoors, Tall Plants, Beds)
// ---------------------------------------------------------------------------

fn update_door(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    bid: BlockId,
) -> Option<VanillaBlockState> {
    let half = get_property(state, "half")?;
    let other_pos = if half == "lower" {
        let above_pos = Direction::Up.offset(pos);
        let above_ok = backend.get(above_pos).is_ok_and(|up| {
            state_to_block(up) == Some(bid) && get_property(up, "half") == Some("upper")
        });
        let below_ok = has_sturdy_support(backend, Direction::Down.offset(pos), Direction::Up);
        if !above_ok || !below_ok {
            return Some(replacement_for_broken(state));
        }
        above_pos
    } else {
        let below_pos = Direction::Down.offset(pos);
        let below_ok = backend.get(below_pos).is_ok_and(|dn| {
            state_to_block(dn) == Some(bid) && get_property(dn, "half") == Some("lower")
        });
        if !below_ok {
            return Some(replacement_for_broken(state));
        }
        below_pos
    };

    let signal = has_neighbor_signal(backend, pos) || has_neighbor_signal(backend, other_pos);
    let powered = get_property(state, "powered") == Some("true");
    if signal != powered {
        let flag = if signal { "true" } else { "false" };
        let updated = with_property(state, "powered", flag)?;
        return with_property(updated, "open", flag);
    }
    None
}

fn update_trapdoor(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let signal = has_neighbor_signal(backend, pos);
    let powered = get_property(state, "powered") == Some("true");
    if signal != powered {
        let flag = if signal { "true" } else { "false" };
        let updated = with_property(state, "powered", flag)?;
        return with_property(updated, "open", flag);
    }
    None
}

fn is_tall_plant(name: &str) -> bool {
    matches!(
        name,
        "tall_grass"
            | "large_fern"
            | "sunflower"
            | "lilac"
            | "rose_bush"
            | "peony"
            | "pitcher_plant"
            | "tall_seagrass"
            | "small_dripleaf"
    )
}

fn update_tall_plant(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    bid: BlockId,
    name: &str,
) -> Option<VanillaBlockState> {
    let half = get_property(state, "half")?;
    let broken = if name == "tall_seagrass" {
        blocks::fluid_to_block_state(FluidId::WATER, 8, false)
    } else {
        replacement_for_broken(state)
    };
    if half == "lower" {
        let above_ok = backend.get(Direction::Up.offset(pos)).is_ok_and(|up| {
            state_to_block(up) == Some(bid) && get_property(up, "half") == Some("upper")
        });
        let below_ok = backend.get(Direction::Down.offset(pos)).is_ok_and(|dn| {
            if name == "tall_seagrass" {
                has_sturdy_support(backend, Direction::Down.offset(pos), Direction::Up)
                    && !tagged(dn, "cannot_support_seagrass")
            } else if name == "small_dripleaf" {
                tagged(dn, "supports_small_dripleaf")
                    || (is_waterlogged(state) && tagged(dn, "supports_big_dripleaf"))
            } else {
                tagged(dn, "supports_vegetation")
            }
        });
        if !above_ok || !below_ok {
            return Some(broken);
        }
    } else {
        let below_ok = backend.get(Direction::Down.offset(pos)).is_ok_and(|dn| {
            state_to_block(dn) == Some(bid) && get_property(dn, "half") == Some("lower")
        });
        if !below_ok {
            return Some(broken);
        }
    }
    None
}

fn update_bed(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    bid: BlockId,
) -> Option<VanillaBlockState> {
    let facing = Direction::from_name(get_property(state, "facing")?)?;
    let part = get_property(state, "part")?;
    let (partner_pos, expected_part) = if part == "foot" {
        (facing.offset(pos), "head")
    } else {
        (facing.opposite().offset(pos), "foot")
    };
    let ok = backend.get(partner_pos).is_ok_and(|other| {
        state_to_block(other) == Some(bid)
            && get_property(other, "part") == Some(expected_part)
            && get_property(other, "facing") == Some(facing.as_str())
    });
    if !ok {
        return Some(replacement_for_broken(state));
    }
    None
}

// ---------------------------------------------------------------------------
// 5. Gravity, Farmland, Rails & Redstone
// ---------------------------------------------------------------------------

fn is_gravity_block_state(state: VanillaBlockState) -> bool {
    block_name_of(state).is_some_and(|name| {
        matches!(
            name,
            "sand"
                | "red_sand"
                | "gravel"
                | "suspicious_sand"
                | "suspicious_gravel"
                | "anvil"
                | "chipped_anvil"
                | "damaged_anvil"
                | "dragon_egg"
                | "pointed_dripstone"
        ) || tagged(state, "concrete_powders")
    })
}

fn is_falling_free(state: VanillaBlockState) -> bool {
    if is_air(state) {
        return true;
    }
    if is_waterlogged(state) {
        return false;
    }
    fluid_at(state).is_some()
        || is_replaceable(state)
        || matches!(block_name_of(state), Some("fire" | "soul_fire"))
}

fn should_gravity_fall(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> bool {
    if block_name_of(state) == Some("pointed_dripstone") {
        if get_property(state, "vertical_direction") != Some("down") {
            return false;
        }
        let up_pos = Direction::Up.offset(pos);
        let Ok(above) = backend.get(up_pos) else {
            return false;
        };
        if block_name_of(above) == Some("pointed_dripstone")
            && get_property(above, "vertical_direction") == Some("down")
        {
            return false;
        }
        return !has_sturdy_support(backend, up_pos, Direction::Down);
    }
    backend
        .get(Direction::Down.offset(pos))
        .is_ok_and(is_falling_free)
}

fn concrete_from_powder_name(powder_name: &str) -> Option<&'static str> {
    match powder_name {
        "white_concrete_powder" => Some("white_concrete"),
        "orange_concrete_powder" => Some("orange_concrete"),
        "magenta_concrete_powder" => Some("magenta_concrete"),
        "light_blue_concrete_powder" => Some("light_blue_concrete"),
        "yellow_concrete_powder" => Some("yellow_concrete"),
        "lime_concrete_powder" => Some("lime_concrete"),
        "pink_concrete_powder" => Some("pink_concrete"),
        "gray_concrete_powder" => Some("gray_concrete"),
        "light_gray_concrete_powder" => Some("light_gray_concrete"),
        "cyan_concrete_powder" => Some("cyan_concrete"),
        "purple_concrete_powder" => Some("purple_concrete"),
        "blue_concrete_powder" => Some("blue_concrete"),
        "brown_concrete_powder" => Some("brown_concrete"),
        "green_concrete_powder" => Some("green_concrete"),
        "red_concrete_powder" => Some("red_concrete"),
        "black_concrete_powder" => Some("black_concrete"),
        _ => None,
    }
}

fn update_concrete_powder(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    _state: VanillaBlockState,
    name: &str,
) -> Option<VanillaBlockState> {
    let touches_water = [
        Direction::Up,
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ]
    .into_iter()
    .any(|dir| {
        backend.get(dir.offset(pos)).is_ok_and(|n| {
            fluid_at(n).is_some_and(|(fid, _, _)| fid.is_water())
                && !is_face_sturdy(n, dir.opposite())
        })
    });
    if touches_water {
        let concrete_name = concrete_from_powder_name(name)?;
        return default_state_by_name(concrete_name);
    }
    None
}

fn update_pointed_dripstone(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let tip_dir = Direction::from_name(get_property(state, "vertical_direction")?)?;
    let attach_dir = tip_dir.opposite();
    let attach_pos = attach_dir.offset(pos);
    let attach_state = backend.get(attach_pos).unwrap_or(VanillaBlockState::AIR);
    let attach_same = block_name_of(attach_state) == Some("pointed_dripstone")
        && get_property(attach_state, "vertical_direction") == Some(tip_dir.as_str());
    let supported = attach_same || has_sturdy_support(backend, attach_pos, tip_dir);

    if tip_dir == Direction::Up && !supported {
        return Some(replacement_for_broken(state));
    }
    if tip_dir == Direction::Down && !supported {
        // Stalactite falls on scheduled tick rather than popping instantly.
        return None;
    }

    // Update `thickness` per `SpeleothemBlock.calculateSpeleothemThickness`.
    let forward_pos = tip_dir.offset(pos);
    let forward = backend.get(forward_pos).unwrap_or(VanillaBlockState::AIR);
    let new_thickness = if block_name_of(forward) == Some("pointed_dripstone")
        && get_property(forward, "vertical_direction") == Some(attach_dir.as_str())
    {
        "tip_merge"
    } else if block_name_of(forward) != Some("pointed_dripstone")
        || get_property(forward, "vertical_direction") != Some(tip_dir.as_str())
    {
        "tip"
    } else {
        let forward_thickness = get_property(forward, "thickness").unwrap_or("tip");
        if matches!(forward_thickness, "tip" | "tip_merge") {
            "frustum"
        } else if !attach_same {
            "base"
        } else {
            "middle"
        }
    };
    with_property(state, "thickness", new_thickness)
}

fn update_farmland(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    _state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let above = backend
        .get(Direction::Up.offset(pos))
        .unwrap_or(VanillaBlockState::AIR);
    if is_solid(above)
        && !tagged(above, "maintains_farmland")
        && !tagged(above, "fence_gates")
        && block_name_of(above) != Some("moving_piston")
    {
        return default_state_by_name("dirt");
    }
    None
}

fn is_rail_name(name: &str) -> bool {
    matches!(
        name,
        "rail" | "powered_rail" | "detector_rail" | "activator_rail"
    )
}

fn is_rail_state(state: VanillaBlockState) -> bool {
    block_name_of(state).is_some_and(is_rail_name)
}

fn rail_shape_connects_dir(shape: &str, dir: Direction) -> bool {
    match shape {
        "north_south" => matches!(dir, Direction::North | Direction::South),
        "east_west" => matches!(dir, Direction::West | Direction::East),
        "ascending_east" | "ascending_west" => matches!(dir, Direction::West | Direction::East),
        "ascending_north" | "ascending_south" => matches!(dir, Direction::North | Direction::South),
        "south_east" => matches!(dir, Direction::South | Direction::East),
        "south_west" => matches!(dir, Direction::South | Direction::West),
        "north_west" => matches!(dir, Direction::North | Direction::West),
        "north_east" => matches!(dir, Direction::North | Direction::East),
        _ => false,
    }
}

fn find_rail_at_column(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
) -> Option<(BlockPos, VanillaBlockState)> {
    for cand in [pos, Direction::Up.offset(pos), Direction::Down.offset(pos)] {
        if let Ok(st) = backend.get(cand)
            && is_rail_state(st)
        {
            return Some((cand, st));
        }
    }
    None
}

fn neighbor_rail_can_connect_to(
    backend: &dyn UpdateBackend,
    self_pos: BlockPos,
    dir: Direction,
) -> bool {
    let Some((npos, nstate)) = find_rail_at_column(backend, dir.offset(self_pos)) else {
        return false;
    };
    let Some(nshape) = get_property(nstate, "shape") else {
        return false;
    };
    if rail_shape_connects_dir(nshape, dir.opposite()) {
        return true;
    }
    // Count how many existing connections the neighbor rail already has to other rails.
    let mut existing = 0_usize;
    for ndir in Direction::HORIZONTAL {
        if ndir == dir.opposite() {
            continue;
        }
        if rail_shape_connects_dir(nshape, ndir)
            && find_rail_at_column(backend, ndir.offset(npos)).is_some()
        {
            existing += 1;
        }
    }
    existing < 2
}

fn is_same_rail_with_power(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    bid: BlockId,
    forward: bool,
    depth: u8,
    axis_ew: bool,
) -> bool {
    let Ok(state) = backend.get(pos) else {
        return false;
    };
    if state_to_block(state) != Some(bid) {
        return false;
    }
    let Some(shape) = get_property(state, "shape") else {
        return false;
    };
    let my_ew = matches!(shape, "east_west" | "ascending_east" | "ascending_west");
    if my_ew != axis_ew {
        return false;
    }
    if get_property(state, "powered") != Some("true") {
        return false;
    }
    has_neighbor_signal(backend, pos)
        || find_powered_rail_signal(backend, pos, state, bid, forward, depth + 1)
}

fn find_powered_rail_signal(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    bid: BlockId,
    forward: bool,
    depth: u8,
) -> bool {
    if depth >= 8 {
        return false;
    }
    let Some(shape) = get_property(state, "shape") else {
        return false;
    };
    let (mut nx, mut ny, mut nz) = (pos.x, pos.y, pos.z);
    let mut check_below = true;
    let axis_ew = match shape {
        "north_south" => {
            nz += if forward { 1 } else { -1 };
            false
        }
        "east_west" => {
            nx += if forward { -1 } else { 1 };
            true
        }
        "ascending_east" => {
            if forward {
                nx -= 1;
            } else {
                nx += 1;
                ny += 1;
                check_below = false;
            }
            true
        }
        "ascending_west" => {
            if forward {
                nx -= 1;
                ny += 1;
                check_below = false;
            } else {
                nx += 1;
            }
            true
        }
        "ascending_north" => {
            if forward {
                nz += 1;
            } else {
                nz -= 1;
                ny += 1;
                check_below = false;
            }
            false
        }
        "ascending_south" => {
            if forward {
                nz += 1;
                ny += 1;
                check_below = false;
            } else {
                nz -= 1;
            }
            false
        }
        _ => return false,
    };
    let next_pos = BlockPos {
        x: nx,
        y: ny,
        z: nz,
    };
    is_same_rail_with_power(backend, next_pos, bid, forward, depth, axis_ew)
        || (check_below
            && is_same_rail_with_power(
                backend,
                Direction::Down.offset(next_pos),
                bid,
                forward,
                depth,
                axis_ew,
            ))
}

fn update_rail(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    name: &str,
) -> Option<VanillaBlockState> {
    let shape = get_property(state, "shape")?;
    let below_ok = has_sturdy_support(backend, Direction::Down.offset(pos), Direction::Up);
    let asc_ok = match shape {
        "ascending_east" => has_sturdy_support(backend, Direction::East.offset(pos), Direction::Up),
        "ascending_west" => has_sturdy_support(backend, Direction::West.offset(pos), Direction::Up),
        "ascending_north" => {
            has_sturdy_support(backend, Direction::North.offset(pos), Direction::Up)
        }
        "ascending_south" => {
            has_sturdy_support(backend, Direction::South.offset(pos), Direction::Up)
        }
        _ => true,
    };
    if !below_ok || !asc_ok {
        return Some(replacement_for_broken(state));
    }

    let is_straight = name != "rail";
    let n = neighbor_rail_can_connect_to(backend, pos, Direction::North);
    let s = neighbor_rail_can_connect_to(backend, pos, Direction::South);
    let w = neighbor_rail_can_connect_to(backend, pos, Direction::West);
    let e = neighbor_rail_can_connect_to(backend, pos, Direction::East);

    let ns = n || s;
    let we = w || e;
    let conn_count = usize::from(n) + usize::from(s) + usize::from(w) + usize::from(e);

    let mut new_shape = shape;
    if conn_count == 1 || (conn_count == 2 && (ns ^ we)) {
        new_shape = if ns { "north_south" } else { "east_west" };
    } else if !is_straight && conn_count == 2 {
        new_shape = match (n, s, w, e) {
            (false, true, false, true) => "south_east",
            (false, true, true, false) => "south_west",
            (true, false, true, false) => "north_west",
            (true, false, false, true) => "north_east",
            _ => shape,
        };
    }

    if new_shape == "north_south" {
        if backend
            .get(Direction::Up.offset(Direction::North.offset(pos)))
            .is_ok_and(is_rail_state)
        {
            new_shape = "ascending_north";
        } else if backend
            .get(Direction::Up.offset(Direction::South.offset(pos)))
            .is_ok_and(is_rail_state)
        {
            new_shape = "ascending_south";
        }
    } else if new_shape == "east_west" {
        if backend
            .get(Direction::Up.offset(Direction::East.offset(pos)))
            .is_ok_and(is_rail_state)
        {
            new_shape = "ascending_east";
        } else if backend
            .get(Direction::Up.offset(Direction::West.offset(pos)))
            .is_ok_and(is_rail_state)
        {
            new_shape = "ascending_west";
        }
    }

    let mut updated = with_property(state, "shape", new_shape)?;
    if matches!(name, "powered_rail" | "activator_rail")
        && let Some(bid) = state_to_block(updated)
    {
        let should_power = has_neighbor_signal(backend, pos)
            || find_powered_rail_signal(backend, pos, updated, bid, true, 0)
            || find_powered_rail_signal(backend, pos, updated, bid, false, 0);
        updated = with_property(
            updated,
            "powered",
            if should_power { "true" } else { "false" },
        )?;
    }
    Some(updated)
}

fn update_scaffolding(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let scaf_id = blocks::block_from_name("scaffolding")?;
    let below = backend
        .get(Direction::Down.offset(pos))
        .unwrap_or(VanillaBlockState::AIR);
    let below_is_scaf = state_to_block(below) == Some(scaf_id);
    let below_sturdy =
        !below_is_scaf && has_sturdy_support(backend, Direction::Down.offset(pos), Direction::Up);

    let mut dist: u8 = if below_sturdy {
        0
    } else if below_is_scaf {
        get_property(below, "distance")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(7)
    } else {
        7
    };

    for dir in Direction::HORIZONTAL {
        if let Ok(neigh) = backend.get(dir.offset(pos))
            && state_to_block(neigh) == Some(scaf_id)
            && let Some(nd) = get_property(neigh, "distance").and_then(|s| s.parse::<u8>().ok())
        {
            dist = dist.min(nd.saturating_add(1)).min(7);
        }
    }

    if dist >= 7 {
        return Some(replacement_for_broken(state));
    }
    let bottom = !below_is_scaf && !below_sturdy && dist > 0;
    let dist_str = match dist {
        0 => "0",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        _ => "7",
    };
    let s1 = with_property(state, "distance", dist_str)?;
    with_property(s1, "bottom", if bottom { "true" } else { "false" })
}

fn is_redstone_connectable(state: VanillaBlockState, dir: Direction) -> bool {
    let Some(name) = block_name_of(state) else {
        return false;
    };
    if matches!(
        name,
        "redstone_wire"
            | "redstone_torch"
            | "redstone_wall_torch"
            | "redstone_block"
            | "lever"
            | "target"
            | "daylight_detector"
            | "trapped_chest"
            | "detector_rail"
            | "lectern"
            | "lightning_rod"
            | "tripwire_hook"
            | "sculk_sensor"
            | "calibrated_sculk_sensor"
    ) || tagged(state, "buttons")
        || tagged(state, "pressure_plates")
    {
        return true;
    }
    if name == "observer"
        && let Some(f) = get_property(state, "facing").and_then(Direction::from_name)
    {
        return f == dir;
    }
    if (name == "repeater" || name == "comparator")
        && let Some(f) = get_property(state, "facing").and_then(Direction::from_name)
    {
        return f == dir || f == dir.opposite();
    }
    false
}

fn can_wire_survive_on(backend: &dyn UpdateBackend, pos: BlockPos) -> bool {
    has_sturdy_support(backend, pos, Direction::Up)
        || backend
            .get(pos)
            .ok()
            .and_then(block_name_of)
            .is_some_and(|n| n == "hopper")
}

fn face_attached_signal_dir(state: VanillaBlockState) -> Option<Direction> {
    match get_property(state, "face")? {
        "ceiling" => Some(Direction::Down),
        "floor" => Some(Direction::Up),
        _ => get_property(state, "facing").and_then(Direction::from_name),
    }
}

fn pressure_plate_power(state: VanillaBlockState, name: &str) -> u8 {
    if matches!(
        name,
        "light_weighted_pressure_plate" | "heavy_weighted_pressure_plate"
    ) {
        return get_property(state, "power")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0)
            .min(15);
    }
    if get_property(state, "powered") == Some("true") {
        15
    } else {
        0
    }
}

fn get_direct_signal_at(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    dir: Direction,
    suppress_wire: bool,
) -> u8 {
    let Ok(state) = backend.get(pos) else {
        return 0;
    };
    let Some(name) = block_name_of(state) else {
        return 0;
    };
    match name {
        "sculk_sensor" | "calibrated_sculk_sensor" if dir == Direction::Up => {
            get_property(state, "power")
                .and_then(|n| n.parse().ok())
                .unwrap_or(0)
        }
        "redstone_wire" => {
            if suppress_wire {
                0
            } else {
                get_signal_at(backend, pos, dir, false)
            }
        }
        "redstone_torch" | "redstone_wall_torch" => {
            if dir == Direction::Down && get_property(state, "lit") == Some("true") {
                15
            } else {
                0
            }
        }
        "repeater" | "comparator" | "observer" | "tripwire_hook" => {
            if get_property(state, "powered") == Some("true")
                && get_property(state, "facing").and_then(Direction::from_name) == Some(dir)
            {
                15
            } else {
                0
            }
        }
        "lever" => {
            if get_property(state, "powered") == Some("true")
                && face_attached_signal_dir(state) == Some(dir)
            {
                15
            } else {
                0
            }
        }
        "detector_rail" | "lectern" => {
            if dir == Direction::Up && get_property(state, "powered") == Some("true") {
                15
            } else {
                0
            }
        }
        "lightning_rod" => {
            if get_property(state, "powered") == Some("true") {
                15
            } else {
                0
            }
        }
        _ if tagged(state, "buttons") => {
            if get_property(state, "powered") == Some("true")
                && face_attached_signal_dir(state) == Some(dir)
            {
                15
            } else {
                0
            }
        }
        _ if tagged(state, "pressure_plates") && dir == Direction::Up => {
            pressure_plate_power(state, name)
        }
        _ => 0,
    }
}

fn get_direct_signal_to(backend: &dyn UpdateBackend, pos: BlockPos, suppress_wire: bool) -> u8 {
    let mut best = 0_u8;
    for dir in Direction::UPDATE_ORDER {
        let sig = get_direct_signal_at(backend, dir.offset(pos), dir, suppress_wire);
        if sig >= 15 {
            return 15;
        }
        best = best.max(sig);
    }
    best
}

fn get_own_signal_at(
    backend: &dyn UpdateBackend,
    _pos: BlockPos,
    state: VanillaBlockState,
    dir: Direction,
    suppress_wire: bool,
) -> u8 {
    let Some(name) = block_name_of(state) else {
        return 0;
    };
    match name {
        "sculk_sensor" | "calibrated_sculk_sensor"
            if name == "sculk_sensor"
                || get_property(state, "facing") != Some(dir.opposite().as_str()) =>
        {
            get_property(state, "power")
                .and_then(|n| n.parse().ok())
                .unwrap_or(0)
        }
        "redstone_wire" => {
            if suppress_wire || dir == Direction::Down {
                return 0;
            }
            let power = get_property(state, "power")
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(0)
                .min(15);
            if power == 0 {
                return 0;
            }
            if dir == Direction::Up || get_property(state, dir.opposite().as_str()) != Some("none")
            {
                power
            } else {
                0
            }
        }
        "redstone_block" => 15,
        "redstone_torch" => {
            if dir != Direction::Up && get_property(state, "lit") == Some("true") {
                15
            } else {
                0
            }
        }
        "redstone_wall_torch" => {
            if get_property(state, "lit") == Some("true")
                && get_property(state, "facing").and_then(Direction::from_name) != Some(dir)
            {
                15
            } else {
                0
            }
        }
        "repeater" | "comparator" | "observer" | "tripwire_hook" => {
            if get_property(state, "powered") == Some("true")
                && get_property(state, "facing").and_then(Direction::from_name) == Some(dir)
            {
                15
            } else {
                0
            }
        }
        "lever" => {
            if get_property(state, "powered") == Some("true") {
                15
            } else {
                0
            }
        }
        _ if tagged(state, "buttons") => {
            if get_property(state, "powered") == Some("true") {
                15
            } else {
                0
            }
        }
        _ if tagged(state, "pressure_plates") => pressure_plate_power(state, name),
        "detector_rail" | "lectern" | "lightning_rod" => {
            if get_property(state, "powered") == Some("true") {
                15
            } else {
                0
            }
        }
        "target" | "daylight_detector" => get_property(state, "power")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0)
            .min(15),
        _ => {
            let _ = backend;
            0
        }
    }
}

fn get_signal_at(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    dir: Direction,
    suppress_wire: bool,
) -> u8 {
    let Ok(state) = backend.get(pos) else {
        return 0;
    };
    let own = get_own_signal_at(backend, pos, state, dir, suppress_wire);
    if is_redstone_conductor(state) {
        own.max(get_direct_signal_to(backend, pos, suppress_wire))
    } else {
        own
    }
}

fn get_best_neighbor_signal(backend: &dyn UpdateBackend, pos: BlockPos, suppress_wire: bool) -> u8 {
    let mut best = 0_u8;
    for dir in Direction::UPDATE_ORDER {
        let sig = get_signal_at(backend, dir.offset(pos), dir, suppress_wire);
        if sig >= 15 {
            return 15;
        }
        best = best.max(sig);
    }
    best
}

fn has_neighbor_signal(backend: &dyn UpdateBackend, pos: BlockPos) -> bool {
    get_best_neighbor_signal(backend, pos, false) > 0
}

fn update_redstone_wire(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    if !can_wire_survive_on(backend, Direction::Down.offset(pos)) {
        return Some(VanillaBlockState::AIR);
    }
    let above_state = backend
        .get(Direction::Up.offset(pos))
        .unwrap_or(VanillaBlockState::AIR);
    let can_connect_up = !is_redstone_conductor(above_state);
    let wire_id = blocks::block_from_name("redstone_wire");
    let was_dot = ["north", "south", "east", "west"]
        .into_iter()
        .all(|p| get_property(state, p) == Some("none"));

    let mut conns = ["none"; 4]; // N, S, W, E
    for (idx, dir) in Direction::HORIZONTAL.iter().enumerate() {
        let side_pos = dir.offset(pos);
        let side_state = backend.get(side_pos).unwrap_or(VanillaBlockState::AIR);
        let is_placeable_above =
            tagged(side_state, "trapdoors") || can_wire_survive_on(backend, side_pos);
        let conn = if can_connect_up
            && is_placeable_above
            && backend
                .get(Direction::Up.offset(side_pos))
                .is_ok_and(|u| state_to_block(u) == wire_id)
        {
            if is_face_sturdy(side_state, dir.opposite()) {
                "up"
            } else {
                "side"
            }
        } else if is_redstone_connectable(side_state, *dir)
            || (!is_redstone_conductor(side_state)
                && backend
                    .get(Direction::Down.offset(side_pos))
                    .is_ok_and(|d| state_to_block(d) == wire_id))
        {
            "side"
        } else {
            "none"
        };
        conns[idx] = conn;
    }

    let now_dot = conns.iter().all(|&c| c == "none");
    if !(was_dot && now_dot) {
        let ns_empty = conns[0] == "none" && conns[1] == "none";
        let we_empty = conns[2] == "none" && conns[3] == "none";
        if ns_empty && conns[2] == "none" {
            conns[2] = "side";
        }
        if ns_empty && conns[3] == "none" {
            conns[3] = "side";
        }
        if we_empty && conns[0] == "none" {
            conns[0] = "side";
        }
        if we_empty && conns[1] == "none" {
            conns[1] = "side";
        }
    }

    let mut updated = state;
    for (idx, dir) in Direction::HORIZONTAL.iter().enumerate() {
        updated = with_property(updated, dir.as_str(), conns[idx])?;
    }
    Some(updated)
}

fn power_str(power: u8) -> &'static str {
    match power {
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
        _ => "15",
    }
}

fn recompute_wire_network_power(
    backend: &mut dyn UpdateBackend,
    seed_pos: BlockPos,
    summary: &mut UpdateSummary,
    updater: &mut CollectingNeighborUpdater,
) {
    const MAX_WIRE_NETWORK: usize = 512;
    let Some(wire_id) = blocks::block_from_name("redstone_wire") else {
        return;
    };
    let mut visited = BTreeSet::new();
    let mut bfs = VecDeque::new();
    let mut wires: Vec<(BlockPos, VanillaBlockState)> = Vec::new();

    if let Ok(st) = backend.get(seed_pos)
        && state_to_block(st) == Some(wire_id)
    {
        visited.insert(seed_pos);
        bfs.push_back(seed_pos);
        wires.push((seed_pos, st));
    } else {
        return;
    }

    while let Some(u) = bfs.pop_front() {
        if wires.len() >= MAX_WIRE_NETWORK {
            break;
        }
        let u_above = backend
            .get(Direction::Up.offset(u))
            .unwrap_or(VanillaBlockState::AIR);
        let u_open_above = !is_redstone_conductor(u_above);
        for dir in Direction::HORIZONTAL {
            let side = dir.offset(u);
            let side_st = backend.get(side).unwrap_or(VanillaBlockState::AIR);
            if state_to_block(side_st) == Some(wire_id) {
                if visited.insert(side) {
                    bfs.push_back(side);
                    wires.push((side, side_st));
                }
            } else {
                if u_open_above {
                    let up = Direction::Up.offset(side);
                    if let Ok(up_st) = backend.get(up)
                        && state_to_block(up_st) == Some(wire_id)
                        && visited.insert(up)
                    {
                        bfs.push_back(up);
                        wires.push((up, up_st));
                    }
                }
                if !is_redstone_conductor(side_st) {
                    let dn = Direction::Down.offset(side);
                    if let Ok(dn_st) = backend.get(dn)
                        && state_to_block(dn_st) == Some(wire_id)
                        && visited.insert(dn)
                    {
                        bfs.push_back(dn);
                        wires.push((dn, dn_st));
                    }
                }
            }
        }
    }

    let mut powers = vec![0_u8; wires.len()];
    let mut buckets: [Vec<usize>; 16] = Default::default();
    let mut index_by_pos: std::collections::BTreeMap<BlockPos, usize> =
        std::collections::BTreeMap::new();
    for (idx, &(wpos, _)) in wires.iter().enumerate() {
        index_by_pos.insert(wpos, idx);
        let direct = get_best_neighbor_signal(backend, wpos, true).min(15);
        powers[idx] = direct;
        if direct > 0 {
            buckets[usize::from(direct)].push(idx);
        }
    }

    for lvl in (2..=15_usize).rev() {
        let next_lvl = (lvl - 1) as u8;
        let mut cursor = 0_usize;
        while cursor < buckets[lvl].len() {
            let idx = buckets[lvl][cursor];
            cursor += 1;
            if powers[idx] != lvl as u8 {
                continue;
            }
            let wpos = wires[idx].0;
            let u_above = backend
                .get(Direction::Up.offset(wpos))
                .unwrap_or(VanillaBlockState::AIR);
            let u_open_above = !is_redstone_conductor(u_above);
            for dir in Direction::HORIZONTAL {
                let side = dir.offset(wpos);
                let side_st = backend.get(side).unwrap_or(VanillaBlockState::AIR);
                let mut candidates = [None; 2];
                if let Some(&ni) = index_by_pos.get(&side) {
                    candidates[0] = Some(ni);
                } else {
                    if u_open_above {
                        candidates[0] = index_by_pos.get(&Direction::Up.offset(side)).copied();
                    }
                    if !is_redstone_conductor(side_st) {
                        candidates[1] = index_by_pos.get(&Direction::Down.offset(side)).copied();
                    }
                }
                for ni in candidates.into_iter().flatten() {
                    if next_lvl > powers[ni] {
                        powers[ni] = next_lvl;
                        if next_lvl > 1 {
                            buckets[usize::from(next_lvl)].push(ni);
                        }
                    }
                }
            }
        }
    }

    for (idx, &(wpos, old_st)) in wires.iter().enumerate() {
        let new_power = powers[idx];
        let old_power = get_property(old_st, "power")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0);
        if new_power != old_power
            && let Some(new_st) = with_property(old_st, "power", power_str(new_power))
            && let Ok(prev) = backend.set(wpos, new_st)
        {
            summary.mutated.push((wpos, prev, new_st));
            updater.enqueue(
                NeighborUpdate::Multi {
                    source_pos: wpos,
                    idx: 0,
                },
                summary,
            );
        }
    }
}

fn update_repeater(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    if !has_sturdy_support(backend, Direction::Down.offset(pos), Direction::Up) {
        return Some(replacement_for_broken(state));
    }
    let facing = Direction::from_name(get_property(state, "facing")?)?;
    let is_diode_powering = |dir: Direction| -> bool {
        let Ok(n) = backend.get(dir.offset(pos)) else {
            return false;
        };
        matches!(block_name_of(n), Some("repeater" | "comparator"))
            && get_property(n, "powered") == Some("true")
            && get_property(n, "facing").and_then(Direction::from_name) == Some(dir)
    };
    let locked =
        is_diode_powering(facing.clock_wise()) || is_diode_powering(facing.counter_clock_wise());
    with_property(state, "locked", if locked { "true" } else { "false" })
}

fn update_redstone_lamp(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let lit = has_neighbor_signal(backend, pos);
    with_property(state, "lit", if lit { "true" } else { "false" })
}

fn update_hopper(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let enabled = !has_neighbor_signal(backend, pos);
    with_property(state, "enabled", if enabled { "true" } else { "false" })
}

fn update_piston_head(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let facing = Direction::from_name(get_property(state, "facing")?)?;
    let base_pos = facing.opposite().offset(pos);
    let Ok(base) = backend.get(base_pos) else {
        return Some(VanillaBlockState::AIR);
    };
    let valid = match block_name_of(base) {
        Some("piston" | "sticky_piston") => {
            get_property(base, "extended") == Some("true")
                && get_property(base, "facing").and_then(Direction::from_name) == Some(facing)
        }
        Some("moving_piston") => true,
        _ => false,
    };
    if !valid {
        return Some(VanillaBlockState::AIR);
    }
    None
}

// ---------------------------------------------------------------------------
// 6. Vines, Multiface Growths & Support-Dependent Blocks
// ---------------------------------------------------------------------------

fn update_vine(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let up_pos = Direction::Up.offset(pos);
    let above = backend.get(up_pos).unwrap_or(VanillaBlockState::AIR);
    let above_is_vine = block_name_of(above) == Some("vine");

    let mut updated = state;
    let mut face_count = 0_usize;

    if get_property(updated, "up") == Some("true") {
        let up_ok = has_sturdy_support(backend, up_pos, Direction::Down);
        updated = with_property(updated, "up", if up_ok { "true" } else { "false" })?;
        if up_ok {
            face_count += 1;
        }
    }

    for dir in Direction::HORIZONTAL {
        if get_property(updated, dir.as_str()) == Some("true") {
            let side_ok = has_sturdy_support(backend, dir.offset(pos), dir.opposite())
                || (above_is_vine && get_property(above, dir.as_str()) == Some("true"));
            updated = with_property(
                updated,
                dir.as_str(),
                if side_ok { "true" } else { "false" },
            )?;
            if side_ok {
                face_count += 1;
            }
        }
    }

    if face_count == 0 {
        return Some(VanillaBlockState::AIR);
    }
    Some(updated)
}

fn update_multiface_growth(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let mut updated = state;
    let mut face_count = 0_usize;
    for dir in Direction::UPDATE_ORDER {
        if get_property(updated, dir.as_str()) == Some("true") {
            let ok = has_sturdy_support(backend, dir.offset(pos), dir.opposite());
            updated = with_property(updated, dir.as_str(), if ok { "true" } else { "false" })?;
            if ok {
                face_count += 1;
            }
        }
    }
    if face_count == 0 {
        return Some(replacement_for_broken(state));
    }
    Some(updated)
}

fn update_attached_stem(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    name: &str,
) -> Option<VanillaBlockState> {
    let below = backend
        .get(Direction::Down.offset(pos))
        .unwrap_or(VanillaBlockState::AIR);
    if !tagged(below, "supports_crops") {
        return Some(VanillaBlockState::AIR);
    }
    let facing = Direction::from_name(get_property(state, "facing")?)?;
    let expected_fruit = if name == "attached_pumpkin_stem" {
        "pumpkin"
    } else {
        "melon"
    };
    let fruit_ok =
        backend.get(facing.offset(pos)).ok().and_then(block_name_of) == Some(expected_fruit);
    if !fruit_ok {
        let stem_name = if name == "attached_pumpkin_stem" {
            "pumpkin_stem"
        } else {
            "melon_stem"
        };
        let stem = default_state_by_name(stem_name)?;
        return with_property(stem, "age", "7");
    }
    None
}

fn needs_support_check(state: VanillaBlockState, name: &str) -> bool {
    matches!(
        name,
        "torch"
            | "soul_torch"
            | "redstone_torch"
            | "copper_torch"
            | "wall_torch"
            | "soul_wall_torch"
            | "redstone_wall_torch"
            | "copper_wall_torch"
            | "lantern"
            | "soul_lantern"
            | "snow"
            | "lever"
            | "comparator"
            | "cactus"
            | "cactus_flower"
            | "sugar_cane"
            | "wheat"
            | "carrots"
            | "potatoes"
            | "beetroots"
            | "torchflower_crop"
            | "pitcher_crop"
            | "pumpkin_stem"
            | "melon_stem"
            | "short_grass"
            | "fern"
            | "short_dry_grass"
            | "tall_dry_grass"
            | "bush"
            | "firefly_bush"
            | "azalea"
            | "flowering_azalea"
            | "sweet_berry_bush"
            | "leaf_litter"
            | "dead_bush"
            | "dandelion"
            | "poppy"
            | "blue_orchid"
            | "allium"
            | "azure_bluet"
            | "red_tulip"
            | "orange_tulip"
            | "white_tulip"
            | "pink_tulip"
            | "oxeye_daisy"
            | "cornflower"
            | "lily_of_the_valley"
            | "wither_rose"
            | "torchflower"
            | "open_eyeblossom"
            | "closed_eyeblossom"
            | "pink_petals"
            | "wildflowers"
            | "red_mushroom"
            | "brown_mushroom"
            | "crimson_fungus"
            | "warped_fungus"
            | "crimson_roots"
            | "warped_roots"
            | "nether_sprouts"
            | "nether_wart"
            | "lily_pad"
            | "weeping_vines"
            | "weeping_vines_plant"
            | "cave_vines"
            | "cave_vines_plant"
            | "twisting_vines"
            | "twisting_vines_plant"
            | "pale_hanging_moss"
            | "spore_blossom"
            | "hanging_roots"
            | "kelp"
            | "kelp_plant"
            | "seagrass"
            | "sea_pickle"
            | "bamboo"
            | "bamboo_sapling"
            | "big_dripleaf"
            | "big_dripleaf_stem"
            | "mangrove_propagule"
            | "cocoa"
            | "chorus_flower"
            | "chorus_plant"
            | "amethyst_cluster"
            | "large_amethyst_bud"
            | "medium_amethyst_bud"
            | "small_amethyst_bud"
    ) || [
        "lanterns",
        "wool_carpets",
        "buttons",
        "pressure_plates",
        "saplings",
        "all_signs",
        "banners",
        "corals",
        "wall_corals",
    ]
    .into_iter()
    .any(|tag| tagged(state, tag))
        || matches!(name, "moss_carpet" | "pale_moss_carpet")
        || dead_coral(name)
}

fn dead_coral(name: &str) -> bool {
    name.strip_prefix("dead_")
        .and_then(default_state_by_name)
        .is_some_and(|live| tagged(live, "corals") || tagged(live, "wall_corals"))
}

fn is_ceiling_hanging_sign_support(backend: &dyn UpdateBackend, up_pos: BlockPos) -> bool {
    support::center(backend, up_pos, Direction::Down)
        || backend.get(up_pos).is_ok_and(|s| {
            tagged(s, "all_hanging_signs")
                || tagged(s, "chains")
                || tagged(s, "fences")
                || tagged(s, "walls")
        })
}

fn can_wall_hanging_sign_survive(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    facing: Direction,
) -> bool {
    let cw = facing.clock_wise();
    let ccw = facing.counter_clock_wise();
    [cw, ccw].into_iter().any(|side_dir| {
        let attach_pos = side_dir.offset(pos);
        let Ok(attach_state) = backend.get(attach_pos) else {
            return false;
        };
        if tagged(attach_state, "wall_hanging_signs") {
            return get_property(attach_state, "facing")
                .and_then(Direction::from_name)
                .is_some_and(|other_facing| {
                    other_facing == facing || other_facing == facing.opposite()
                });
        }
        has_sturdy_support(backend, attach_pos, side_dir.opposite())
    })
}

fn check_support(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    name: &str,
) -> Option<VanillaBlockState> {
    let broken = replacement_for_broken(state);
    match name {
        "wall_torch" | "soul_wall_torch" | "redstone_wall_torch" | "copper_wall_torch" => {
            let facing = Direction::from_name(get_property(state, "facing")?)?;
            if !has_sturdy_support(backend, facing.opposite().offset(pos), facing) {
                return Some(broken);
            }
        }
        "torch" | "soul_torch" | "redstone_torch" | "copper_torch" | "comparator"
        | "leaf_litter" => {
            if !support::center(backend, Direction::Down.offset(pos), Direction::Up) {
                return Some(broken);
            }
        }
        "sea_pickle" => {
            let below = backend.get(Direction::Down.offset(pos)).ok()?;
            if !is_face_sturdy(below, Direction::Up)
                && !collision_shapes(below)
                    .iter()
                    .filter_map(|&id| shape_box(id))
                    .any(|b| b.max[1] >= 1. && b.min[1] < 1.)
            {
                return Some(broken);
            }
        }
        "snow" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if tagged(below, "cannot_support_snow_layer")
                || !(tagged(below, "support_override_snow_layer")
                    || is_face_sturdy(below, Direction::Up)
                    || get_property(below, "layers") == Some("8"))
            {
                return Some(broken);
            }
        }
        "lever" => {
            let face = get_property(state, "face")?;
            let support_dir = match face {
                "floor" => Direction::Down,
                "ceiling" => Direction::Up,
                _ => Direction::from_name(get_property(state, "facing")?)?.opposite(),
            };
            if !has_sturdy_support(backend, support_dir.offset(pos), support_dir.opposite()) {
                return Some(broken);
            }
        }
        "cactus" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let below_ok =
                tagged(below, "supports_cactus") || block_name_of(below) == Some("cactus");
            let side_blocked = Direction::HORIZONTAL.iter().any(|dir| {
                backend.get(dir.offset(pos)).is_ok_and(|n| {
                    blocks_motion(n) || fluid_at(n).is_some_and(|(fid, _, _)| fid.is_lava())
                })
            });
            if !below_ok || side_blocked {
                return Some(broken);
            }
        }
        "cactus_flower" => {
            let down_pos = Direction::Down.offset(pos);
            let below = backend.get(down_pos).unwrap_or(VanillaBlockState::AIR);
            let ok = tagged(below, "support_override_cactus_flower")
                || has_sturdy_support(backend, down_pos, Direction::Up);
            if !ok {
                return Some(broken);
            }
        }
        "sugar_cane" => {
            let below_pos = Direction::Down.offset(pos);
            let below = backend.get(below_pos).unwrap_or(VanillaBlockState::AIR);
            let below_name = block_name_of(below).unwrap_or("air");
            if below_name != "sugar_cane" {
                let soil_ok = tagged(below, "supports_sugar_cane");
                let water_adj = Direction::HORIZONTAL.iter().any(|dir| {
                    backend.get(dir.offset(below_pos)).is_ok_and(|n| {
                        tagged(n, "supports_sugar_cane_adjacently")
                            || fluid_at(n).is_some_and(|(fid, _, _)| fid.is_water())
                    })
                });
                if !soil_ok || !water_adj {
                    return Some(broken);
                }
            }
        }
        "wheat" | "carrots" | "potatoes" | "beetroots" | "torchflower_crop" | "pitcher_crop"
        | "pumpkin_stem" | "melon_stem" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !tagged(below, "supports_crops") {
                return Some(broken);
            }
        }
        "short_grass" | "fern" | "bush" | "firefly_bush" | "sweet_berry_bush" | "dandelion"
        | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "red_tulip" | "orange_tulip"
        | "white_tulip" | "pink_tulip" | "oxeye_daisy" | "cornflower" | "lily_of_the_valley"
        | "wither_rose" | "torchflower" | "open_eyeblossom" | "closed_eyeblossom"
        | "pink_petals" | "wildflowers" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !tagged(
                below,
                if name == "wither_rose" {
                    "supports_wither_rose"
                } else {
                    "supports_vegetation"
                },
            ) {
                return Some(broken);
            }
        }
        "azalea" | "flowering_azalea" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !tagged(below, "supports_azalea") {
                return Some(broken);
            }
        }
        "dead_bush" | "short_dry_grass" | "tall_dry_grass" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let ok = tagged(below, "supports_dry_vegetation");
            if !ok {
                return Some(broken);
            }
        }
        "red_mushroom" | "brown_mushroom" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !is_full_sturdy_face(below) {
                return Some(broken);
            }
        }
        "crimson_fungus" | "warped_fungus" | "crimson_roots" | "warped_roots"
        | "nether_sprouts" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let tag = match name {
                "crimson_fungus" => "supports_crimson_fungus",
                "warped_fungus" => "supports_warped_fungus",
                "crimson_roots" => "supports_crimson_roots",
                "warped_roots" => "supports_warped_roots",
                _ => "supports_nether_sprouts",
            };
            if !tagged(below, tag) {
                return Some(broken);
            }
        }
        "nether_wart" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !tagged(below, "supports_nether_wart") {
                return Some(broken);
            }
        }
        "lily_pad" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let ok = fluid_at(below).is_some_and(|(fid, _, _)| fid.is_water())
                || tagged(below, "supports_lily_pad");
            if !ok {
                return Some(broken);
            }
        }
        "weeping_vines" | "weeping_vines_plant" => {
            let up_pos = Direction::Up.offset(pos);
            let above = backend.get(up_pos).unwrap_or(VanillaBlockState::AIR);
            let ok = matches!(
                block_name_of(above),
                Some("weeping_vines" | "weeping_vines_plant")
            ) || has_sturdy_support(backend, up_pos, Direction::Down);
            if !ok {
                return Some(broken);
            }
        }
        "cave_vines" | "cave_vines_plant" => {
            let up_pos = Direction::Up.offset(pos);
            let above = backend.get(up_pos).unwrap_or(VanillaBlockState::AIR);
            let ok = matches!(
                block_name_of(above),
                Some("cave_vines" | "cave_vines_plant")
            ) || has_sturdy_support(backend, up_pos, Direction::Down);
            if !ok {
                return Some(broken);
            }
        }
        "pale_hanging_moss" => {
            let up_pos = Direction::Up.offset(pos);
            let above = backend.get(up_pos).unwrap_or(VanillaBlockState::AIR);
            let ok = block_name_of(above) == Some("pale_hanging_moss")
                || tagged(above, "leaves")
                || has_sturdy_support(backend, up_pos, Direction::Down);
            if !ok {
                return Some(broken);
            }
        }
        "spore_blossom" | "hanging_roots" => {
            if !has_sturdy_support(backend, Direction::Up.offset(pos), Direction::Down) {
                return Some(broken);
            }
        }
        "twisting_vines" | "twisting_vines_plant" => {
            let down_pos = Direction::Down.offset(pos);
            let below = backend.get(down_pos).unwrap_or(VanillaBlockState::AIR);
            let ok = matches!(
                block_name_of(below),
                Some("twisting_vines" | "twisting_vines_plant")
            ) || has_sturdy_support(backend, down_pos, Direction::Up);
            if !ok {
                return Some(broken);
            }
        }
        "kelp" | "kelp_plant" => {
            let down_pos = Direction::Down.offset(pos);
            let below = backend.get(down_pos).unwrap_or(VanillaBlockState::AIR);
            let below_name = block_name_of(below);
            let ok = matches!(below_name, Some("kelp" | "kelp_plant"))
                || (has_sturdy_support(backend, down_pos, Direction::Up)
                    && !tagged(below, "cannot_support_kelp"));
            if !ok {
                return Some(blocks::fluid_to_block_state(FluidId::WATER, 8, false));
            }
        }
        "seagrass" => {
            let down_pos = Direction::Down.offset(pos);
            let below = backend.get(down_pos).unwrap_or(VanillaBlockState::AIR);
            let ok = has_sturdy_support(backend, down_pos, Direction::Up)
                && !tagged(below, "cannot_support_seagrass");
            if !ok {
                return Some(blocks::fluid_to_block_state(FluidId::WATER, 8, false));
            }
        }
        "bamboo" | "bamboo_sapling" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let ok = tagged(below, "supports_bamboo");
            if !ok {
                return Some(broken);
            }
        }
        "big_dripleaf" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let ok = tagged(below, "supports_big_dripleaf")
                || block_name_of(below) == Some("big_dripleaf_stem");
            if !ok {
                return Some(broken);
            }
        }
        "big_dripleaf_stem" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let above = backend
                .get(Direction::Up.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let below_ok = tagged(below, "supports_big_dripleaf")
                || block_name_of(below) == Some("big_dripleaf_stem");
            let above_ok = matches!(
                block_name_of(above),
                Some("big_dripleaf_stem" | "big_dripleaf")
            );
            if !below_ok || !above_ok {
                return Some(broken);
            }
        }
        "mangrove_propagule" => {
            if get_property(state, "hanging") == Some("true") {
                let above = backend
                    .get(Direction::Up.offset(pos))
                    .unwrap_or(VanillaBlockState::AIR);
                if !tagged(above, "supports_hanging_mangrove_propagule") {
                    return Some(broken);
                }
            } else {
                let below = backend
                    .get(Direction::Down.offset(pos))
                    .unwrap_or(VanillaBlockState::AIR);
                if !tagged(below, "supports_mangrove_propagule") {
                    return Some(broken);
                }
            }
        }
        "cocoa" => {
            let facing = Direction::from_name(get_property(state, "facing")?)?;
            let log = backend
                .get(facing.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !tagged(log, "supports_cocoa") {
                return Some(broken);
            }
        }
        "chorus_flower" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let below_ok = block_name_of(below) == Some("chorus_plant")
                || tagged(below, "supports_chorus_flower");
            if !below_ok {
                let mut adj_plants = 0_usize;
                let mut obstructed = false;
                for dir in Direction::HORIZONTAL {
                    let np = dir.offset(pos);
                    if backend.get(np).ok().and_then(block_name_of) == Some("chorus_plant") {
                        adj_plants += 1;
                    } else if !backend.get(np).is_ok_and(is_air) {
                        obstructed = true;
                    }
                }
                if !(is_air(below) && adj_plants == 1 && !obstructed) {
                    return Some(broken);
                }
            }
        }
        "chorus_plant" => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            let below_ok = block_name_of(below) == Some("chorus_plant")
                || tagged(below, "supports_chorus_plant");
            if !below_ok {
                let horiz_supported = Direction::HORIZONTAL.iter().any(|dir| {
                    let np = dir.offset(pos);
                    backend.get(np).ok().and_then(block_name_of) == Some("chorus_plant")
                        && backend
                            .get(Direction::Down.offset(np))
                            .ok()
                            .and_then(block_name_of)
                            .is_some_and(|n| matches!(n, "chorus_plant" | "end_stone"))
                });
                if !horiz_supported {
                    return Some(broken);
                }
            }
        }
        "amethyst_cluster"
        | "large_amethyst_bud"
        | "medium_amethyst_bud"
        | "small_amethyst_bud" => {
            let facing = Direction::from_name(get_property(state, "facing")?)?;
            if !has_sturdy_support(backend, facing.opposite().offset(pos), facing) {
                return Some(broken);
            }
        }
        _ if tagged(state, "lanterns") => {
            let hanging = get_property(state, "hanging") == Some("true");
            let support_dir = if hanging {
                Direction::Up
            } else {
                Direction::Down
            };
            if !support::center(backend, support_dir.offset(pos), support_dir.opposite()) {
                return Some(broken);
            }
        }
        _ if tagged(state, "wool_carpets")
            || matches!(name, "moss_carpet" | "pale_moss_carpet") =>
        {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if is_air(below) {
                return Some(broken);
            }
        }
        _ if tagged(state, "buttons") => {
            let face = get_property(state, "face")?;
            let support_dir = match face {
                "floor" => Direction::Down,
                "ceiling" => Direction::Up,
                _ => Direction::from_name(get_property(state, "facing")?)?.opposite(),
            };
            if !has_sturdy_support(backend, support_dir.offset(pos), support_dir.opposite()) {
                return Some(broken);
            }
        }
        _ if tagged(state, "pressure_plates") => {
            if !has_sturdy_support(backend, Direction::Down.offset(pos), Direction::Up) {
                return Some(broken);
            }
        }
        _ if tagged(state, "saplings") => {
            let below = backend
                .get(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !tagged(below, "supports_vegetation") {
                return Some(broken);
            }
        }
        _ if tagged(state, "wall_corals")
            || (dead_coral(name) && get_property(state, "facing").is_some()) =>
        {
            let facing = Direction::from_name(get_property(state, "facing")?)?;
            if !has_sturdy_support(backend, facing.opposite().offset(pos), facing) {
                return Some(broken);
            }
        }
        _ if tagged(state, "corals") || dead_coral(name) => {
            if !has_sturdy_support(backend, Direction::Down.offset(pos), Direction::Up) {
                return Some(broken);
            }
        }
        _ if tagged(state, "wall_hanging_signs") => {
            let facing = Direction::from_name(get_property(state, "facing")?)?;
            if !can_wall_hanging_sign_survive(backend, pos, facing) {
                return Some(broken);
            }
        }
        _ if tagged(state, "ceiling_hanging_signs") => {
            if !is_ceiling_hanging_sign_support(backend, Direction::Up.offset(pos)) {
                return Some(broken);
            }
        }
        _ if tagged(state, "wall_signs")
            || (tagged(state, "banners") && get_property(state, "facing").is_some()) =>
        {
            let facing = Direction::from_name(get_property(state, "facing")?)?;
            if !has_sturdy_support(backend, facing.opposite().offset(pos), facing) {
                return Some(broken);
            }
        }
        _ if (tagged(state, "standing_signs") || tagged(state, "banners"))
            && !has_sturdy_support(backend, Direction::Down.offset(pos), Direction::Up) =>
        {
            return Some(broken);
        }
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::{
        ChunkPos,
        blocks::{block_from_name, default_state, get_property, with_property},
    };

    fn state_of(name: &str) -> Result<BlockState, WorldError> {
        let bid = block_from_name(name).ok_or(WorldError::Unavailable)?;
        let st = default_state(bid).ok_or(WorldError::Unavailable)?;
        Ok(BlockState(st.0))
    }

    fn set_vanilla(
        store: &mut ChunkStore,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<(), WorldError> {
        store.set_block(pos, BlockState(state.0))?;
        Ok(())
    }

    fn get_vanilla(store: &ChunkStore, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
        store.block(pos).map(|s| VanillaBlockState(s.0))
    }

    #[test]
    fn stairs_and_fence_and_wall_and_pane_connections_update() -> Result<(), WorldError> {
        let mut store = ChunkStore::new(BlockState(0), 2, 1000);
        store.load_chunk(ChunkPos { x: 0, z: 0 })?;

        let oak_stairs = block_from_name("oak_stairs").ok_or(WorldError::Unavailable)?;
        let s_def = default_state(oak_stairs).ok_or(WorldError::Unavailable)?; // facing=north, shape=straight
        let s_east = with_property(s_def, "facing", "east").ok_or(WorldError::Unavailable)?;

        // Place main stairs at (5, 10, 5) facing north, and front neighbor at (5, 10, 4) facing east -> outer_right
        set_vanilla(&mut store, BlockPos { x: 5, y: 10, z: 5 }, s_def)?;
        set_vanilla(&mut store, BlockPos { x: 5, y: 10, z: 4 }, s_east)?;
        let summary =
            propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 5, y: 10, z: 4 }, true);
        assert!(summary.processed > 0);
        let updated_stairs = get_vanilla(&store, BlockPos { x: 5, y: 10, z: 5 })?;
        assert_eq!(get_property(updated_stairs, "shape"), Some("outer_right"));

        // Fence connects to stone and other oak_fence, not to nether_brick_fence
        let stone = state_of("stone")?;
        let fence = default_state(block_from_name("oak_fence").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        set_vanilla(&mut store, BlockPos { x: 2, y: 10, z: 2 }, fence)?;
        store.set_block(BlockPos { x: 3, y: 10, z: 2 }, stone)?; // east
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 3, y: 10, z: 2 }, false);
        let f_after = get_vanilla(&store, BlockPos { x: 2, y: 10, z: 2 })?;
        assert_eq!(get_property(f_after, "east"), Some("true"));
        assert_eq!(get_property(f_after, "west"), Some("false"));

        // Glass pane connects to stone
        let pane = default_state(block_from_name("glass_pane").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        set_vanilla(&mut store, BlockPos { x: 8, y: 10, z: 8 }, pane)?;
        store.set_block(BlockPos { x: 8, y: 10, z: 7 }, stone)?; // north
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 8, y: 10, z: 7 }, false);
        let p_after = get_vanilla(&store, BlockPos { x: 8, y: 10, z: 8 })?;
        assert_eq!(get_property(p_after, "north"), Some("true"));
        assert_eq!(get_property(p_after, "south"), Some("false"));
        Ok(())
    }

    #[test]
    fn chest_pairing_and_door_and_torch_support_breaking() -> Result<(), WorldError> {
        let mut store = ChunkStore::new(BlockState(0), 2, 1000);
        store.load_chunk(ChunkPos { x: 0, z: 0 })?;
        let stone = state_of("stone")?;
        let chest = default_state(block_from_name("chest").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?; // facing=north, type=single

        // Place two north-facing chests side-by-side at x=4 and x=5
        set_vanilla(&mut store, BlockPos { x: 4, y: 10, z: 4 }, chest)?;
        set_vanilla(&mut store, BlockPos { x: 5, y: 10, z: 4 }, chest)?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 5, y: 10, z: 4 }, true);
        assert_eq!(
            get_property(get_vanilla(&store, BlockPos { x: 4, y: 10, z: 4 })?, "type"),
            Some("left")
        );
        assert_eq!(
            get_property(get_vanilla(&store, BlockPos { x: 5, y: 10, z: 4 })?, "type"),
            Some("right")
        );

        // Break right chest -> left chest reverts to single
        set_vanilla(
            &mut store,
            BlockPos { x: 5, y: 10, z: 4 },
            VanillaBlockState::AIR,
        )?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 5, y: 10, z: 4 }, false);
        assert_eq!(
            get_property(get_vanilla(&store, BlockPos { x: 4, y: 10, z: 4 })?, "type"),
            Some("single")
        );

        // Torch breaks when support stone beneath is removed
        let torch = default_state(block_from_name("torch").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        store.set_block(BlockPos { x: 1, y: 10, z: 1 }, stone)?;
        set_vanilla(&mut store, BlockPos { x: 1, y: 11, z: 1 }, torch)?;
        store.set_block(BlockPos { x: 1, y: 10, z: 1 }, BlockState(0))?;
        let summary =
            propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 1, y: 10, z: 1 }, false);
        assert_eq!(
            get_vanilla(&store, BlockPos { x: 1, y: 11, z: 1 })?,
            VanillaBlockState::AIR
        );
        assert!(
            summary
                .dropped
                .iter()
                .any(|&(p, _)| p == BlockPos { x: 1, y: 11, z: 1 })
        );

        // Door upper half breaks when lower half is broken
        let door_bid = block_from_name("oak_door").ok_or(WorldError::Unavailable)?;
        let door_lower = default_state(door_bid).ok_or(WorldError::Unavailable)?;
        let door_upper =
            with_property(door_lower, "half", "upper").ok_or(WorldError::Unavailable)?;
        store.set_block(
            BlockPos {
                x: 10,
                y: 10,
                z: 10,
            },
            stone,
        )?;
        set_vanilla(
            &mut store,
            BlockPos {
                x: 10,
                y: 11,
                z: 10,
            },
            door_lower,
        )?;
        set_vanilla(
            &mut store,
            BlockPos {
                x: 10,
                y: 12,
                z: 10,
            },
            door_upper,
        )?;
        set_vanilla(
            &mut store,
            BlockPos {
                x: 10,
                y: 11,
                z: 10,
            },
            VanillaBlockState::AIR,
        )?;
        propagate_neighbor_updates_in_store(
            &mut store,
            BlockPos {
                x: 10,
                y: 11,
                z: 10,
            },
            false,
        );
        assert_eq!(
            get_vanilla(
                &store,
                BlockPos {
                    x: 10,
                    y: 12,
                    z: 10
                }
            )?,
            VanillaBlockState::AIR
        );
        Ok(())
    }

    #[test]
    fn waterlogged_broken_support_leaves_water_and_redstone_wire_updates() -> Result<(), WorldError>
    {
        let mut store = ChunkStore::new(BlockState(0), 2, 1000);
        store.load_chunk(ChunkPos { x: 0, z: 0 })?;
        let stone = state_of("stone")?;

        // Waterlogged lantern on top of stone -> breaking stone leaves water!
        let lantern = default_state(block_from_name("lantern").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        let wl_lantern =
            with_property(lantern, "waterlogged", "true").ok_or(WorldError::Unavailable)?;
        store.set_block(BlockPos { x: 3, y: 10, z: 3 }, stone)?;
        set_vanilla(&mut store, BlockPos { x: 3, y: 11, z: 3 }, wl_lantern)?;
        store.set_block(BlockPos { x: 3, y: 10, z: 3 }, BlockState(0))?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 3, y: 10, z: 3 }, false);
        assert_eq!(
            get_vanilla(&store, BlockPos { x: 3, y: 11, z: 3 })?,
            VanillaBlockState(89)
        );

        // Redstone wire connects to adjacent lever on stone
        let wire = default_state(block_from_name("redstone_wire").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        let lever_def = default_state(block_from_name("lever").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        let lever = with_property(lever_def, "face", "floor").ok_or(WorldError::Unavailable)?;
        store.set_block(BlockPos { x: 6, y: 10, z: 6 }, stone)?;
        store.set_block(BlockPos { x: 7, y: 10, z: 6 }, stone)?;
        set_vanilla(&mut store, BlockPos { x: 6, y: 11, z: 6 }, wire)?;
        set_vanilla(&mut store, BlockPos { x: 7, y: 11, z: 6 }, lever)?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 7, y: 11, z: 6 }, false);
        let w_after = get_vanilla(&store, BlockPos { x: 6, y: 11, z: 6 })?;
        assert_eq!(get_property(w_after, "east"), Some("side"));
        Ok(())
    }

    #[test]
    fn hanging_sign_attachment_and_double_chest_three_way_and_wall_up() -> Result<(), WorldError> {
        let mut store = ChunkStore::new(BlockState(0), 2, 1000);
        store.load_chunk(ChunkPos { x: 0, z: 0 })?;
        let stone = state_of("stone")?;

        // 1. Ceiling hanging sign attaches UP (stays with air below, pops when stone above breaks)
        let hanging_sign =
            default_state(block_from_name("oak_hanging_sign").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        store.set_block(BlockPos { x: 2, y: 12, z: 2 }, stone)?;
        set_vanilla(&mut store, BlockPos { x: 2, y: 11, z: 2 }, hanging_sign)?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 2, y: 11, z: 2 }, true);
        assert_eq!(
            get_vanilla(&store, BlockPos { x: 2, y: 11, z: 2 })?,
            hanging_sign
        );
        store.set_block(BlockPos { x: 2, y: 12, z: 2 }, BlockState(0))?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 2, y: 12, z: 2 }, false);
        assert_eq!(
            get_vanilla(&store, BlockPos { x: 2, y: 11, z: 2 })?,
            VanillaBlockState::AIR
        );

        // 2. Wall hanging sign attaches to perpendicular side (east/west when facing north)
        let wall_hs =
            default_state(block_from_name("oak_wall_hanging_sign").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        store.set_block(BlockPos { x: 4, y: 11, z: 2 }, stone)?;
        set_vanilla(&mut store, BlockPos { x: 5, y: 11, z: 2 }, wall_hs)?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 5, y: 11, z: 2 }, true);
        assert_eq!(
            get_vanilla(&store, BlockPos { x: 5, y: 11, z: 2 })?,
            wall_hs
        );
        store.set_block(BlockPos { x: 4, y: 11, z: 2 }, BlockState(0))?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 4, y: 11, z: 2 }, false);
        assert_eq!(
            get_vanilla(&store, BlockPos { x: 5, y: 11, z: 2 })?,
            VanillaBlockState::AIR
        );

        // 3. Three adjacent chests never create an invalid double-chest state
        let chest = default_state(block_from_name("chest").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        set_vanilla(&mut store, BlockPos { x: 4, y: 10, z: 4 }, chest)?;
        set_vanilla(&mut store, BlockPos { x: 5, y: 10, z: 4 }, chest)?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 5, y: 10, z: 4 }, true);
        set_vanilla(&mut store, BlockPos { x: 6, y: 10, z: 4 }, chest)?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 6, y: 10, z: 4 }, true);
        assert_eq!(
            get_property(get_vanilla(&store, BlockPos { x: 4, y: 10, z: 4 })?, "type"),
            Some("left")
        );
        assert_eq!(
            get_property(get_vanilla(&store, BlockPos { x: 5, y: 10, z: 4 })?, "type"),
            Some("right")
        );
        assert_eq!(
            get_property(get_vanilla(&store, BlockPos { x: 6, y: 10, z: 4 })?, "type"),
            Some("single")
        );

        // 4. Wall `up` property matches WallBlock.shouldRaisePost
        let wall =
            default_state(block_from_name("cobblestone_wall").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        let torch = default_state(block_from_name("torch").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        set_vanilla(&mut store, BlockPos { x: 10, y: 10, z: 9 }, wall)?;
        set_vanilla(
            &mut store,
            BlockPos {
                x: 10,
                y: 10,
                z: 10,
            },
            wall,
        )?;
        set_vanilla(
            &mut store,
            BlockPos {
                x: 10,
                y: 10,
                z: 11,
            },
            wall,
        )?;
        propagate_neighbor_updates_in_store(
            &mut store,
            BlockPos {
                x: 10,
                y: 10,
                z: 10,
            },
            true,
        );
        let mid_wall = get_vanilla(
            &store,
            BlockPos {
                x: 10,
                y: 10,
                z: 10,
            },
        )?;
        assert_eq!(get_property(mid_wall, "north"), Some("low"));
        assert_eq!(get_property(mid_wall, "south"), Some("low"));
        assert_eq!(get_property(mid_wall, "up"), Some("false"));

        // Torch on straight wall raises post (`up=true`)
        set_vanilla(
            &mut store,
            BlockPos {
                x: 10,
                y: 11,
                z: 10,
            },
            torch,
        )?;
        propagate_neighbor_updates_in_store(
            &mut store,
            BlockPos {
                x: 10,
                y: 11,
                z: 10,
            },
            false,
        );
        assert_eq!(
            get_property(
                get_vanilla(
                    &store,
                    BlockPos {
                        x: 10,
                        y: 10,
                        z: 10
                    }
                )?,
                "up"
            ),
            Some("true")
        );

        // Full stone above straight wall makes sides `tall` and `up=false`!
        store.set_block(
            BlockPos {
                x: 10,
                y: 11,
                z: 10,
            },
            stone,
        )?;
        propagate_neighbor_updates_in_store(
            &mut store,
            BlockPos {
                x: 10,
                y: 11,
                z: 10,
            },
            false,
        );
        let covered_wall = get_vanilla(
            &store,
            BlockPos {
                x: 10,
                y: 10,
                z: 10,
            },
        )?;
        assert_eq!(get_property(covered_wall, "north"), Some("tall"));
        assert_eq!(get_property(covered_wall, "south"), Some("tall"));
        assert_eq!(get_property(covered_wall, "up"), Some("false"));
        Ok(())
    }

    #[test]
    fn gravity_rails_trapdoor_fence_gate_farmland_redstone_and_vines() -> Result<(), WorldError> {
        let mut store = ChunkStore::new(BlockState(0), 2, 1000);
        store.load_chunk(ChunkPos { x: 0, z: 0 })?;
        let stone = state_of("stone")?;

        // 1. Gravity triggers + concrete powder solidification
        let sand = default_state(block_from_name("sand").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        store.set_block(BlockPos { x: 1, y: 10, z: 1 }, stone)?;
        set_vanilla(&mut store, BlockPos { x: 1, y: 11, z: 1 }, sand)?;
        store.set_block(BlockPos { x: 1, y: 10, z: 1 }, BlockState(0))?;
        let grav =
            propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 1, y: 10, z: 1 }, false);
        assert!(
            grav.falling_triggers
                .contains(&BlockPos { x: 1, y: 11, z: 1 })
        );

        let red_powder =
            default_state(block_from_name("red_concrete_powder").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        let red_concrete =
            default_state(block_from_name("red_concrete").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        set_vanilla(&mut store, BlockPos { x: 2, y: 10, z: 1 }, red_powder)?;
        set_vanilla(
            &mut store,
            BlockPos { x: 3, y: 10, z: 1 },
            blocks::fluid_to_block_state(FluidId::WATER, 8, false),
        )?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 3, y: 10, z: 1 }, false);
        assert_eq!(
            get_vanilla(&store, BlockPos { x: 2, y: 10, z: 1 })?,
            red_concrete
        );

        // 2. Ascending rail pops when back support breaks + regular rail curves
        let rail = default_state(block_from_name("rail").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        let asc_east =
            with_property(rail, "shape", "ascending_east").ok_or(WorldError::Unavailable)?;
        store.set_block(BlockPos { x: 4, y: 9, z: 4 }, stone)?;
        store.set_block(BlockPos { x: 5, y: 10, z: 4 }, stone)?;
        set_vanilla(&mut store, BlockPos { x: 4, y: 10, z: 4 }, asc_east)?;
        store.set_block(BlockPos { x: 5, y: 10, z: 4 }, BlockState(0))?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 5, y: 10, z: 4 }, false);
        assert_eq!(
            get_vanilla(&store, BlockPos { x: 4, y: 10, z: 4 })?,
            VanillaBlockState::AIR
        );

        // 3. Trapdoor opens on redstone block and fence_gate updates `in_wall`
        let trapdoor =
            default_state(block_from_name("oak_trapdoor").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        let rs_block =
            default_state(block_from_name("redstone_block").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        set_vanilla(&mut store, BlockPos { x: 7, y: 10, z: 7 }, trapdoor)?;
        set_vanilla(&mut store, BlockPos { x: 8, y: 10, z: 7 }, rs_block)?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 8, y: 10, z: 7 }, false);
        let td_after = get_vanilla(&store, BlockPos { x: 7, y: 10, z: 7 })?;
        assert_eq!(get_property(td_after, "powered"), Some("true"));
        assert_eq!(get_property(td_after, "open"), Some("true"));

        let gate = default_state(block_from_name("oak_fence_gate").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?; // facing=north -> cw/ccw = east/west
        let wall =
            default_state(block_from_name("cobblestone_wall").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        set_vanilla(&mut store, BlockPos { x: 10, y: 10, z: 2 }, gate)?;
        set_vanilla(&mut store, BlockPos { x: 11, y: 10, z: 2 }, wall)?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 11, y: 10, z: 2 }, false);
        assert_eq!(
            get_property(
                get_vanilla(&store, BlockPos { x: 10, y: 10, z: 2 })?,
                "in_wall"
            ),
            Some("true")
        );

        // 4. Farmland reverts to dirt when solid block placed above
        let farmland = default_state(block_from_name("farmland").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        set_vanilla(
            &mut store,
            BlockPos {
                x: 12,
                y: 10,
                z: 12,
            },
            farmland,
        )?;
        store.set_block(
            BlockPos {
                x: 12,
                y: 11,
                z: 12,
            },
            stone,
        )?;
        let summary = propagate_neighbor_updates_in_store(
            &mut store,
            BlockPos {
                x: 12,
                y: 11,
                z: 12,
            },
            false,
        );
        assert_eq!(
            summary.block_ticks,
            vec![(
                BlockPos {
                    x: 12,
                    y: 10,
                    z: 12
                },
                1
            )]
        );
        assert_eq!(
            get_vanilla(
                &store,
                BlockPos {
                    x: 12,
                    y: 10,
                    z: 12
                }
            )?,
            farmland
        );

        // 5. Redstone wire power propagation and lamp activation
        let wire = default_state(block_from_name("redstone_wire").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        let lamp = default_state(block_from_name("redstone_lamp").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        store.set_block(BlockPos { x: 2, y: 20, z: 2 }, stone)?;
        store.set_block(BlockPos { x: 3, y: 20, z: 2 }, stone)?;
        set_vanilla(&mut store, BlockPos { x: 2, y: 21, z: 2 }, wire)?;
        set_vanilla(&mut store, BlockPos { x: 3, y: 21, z: 2 }, wire)?;
        set_vanilla(&mut store, BlockPos { x: 4, y: 21, z: 2 }, lamp)?;
        set_vanilla(&mut store, BlockPos { x: 1, y: 21, z: 2 }, rs_block)?;
        propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 1, y: 21, z: 2 }, false);
        assert_eq!(
            get_property(
                get_vanilla(&store, BlockPos { x: 2, y: 21, z: 2 })?,
                "power"
            ),
            Some("15")
        );
        assert_eq!(
            get_property(
                get_vanilla(&store, BlockPos { x: 3, y: 21, z: 2 })?,
                "power"
            ),
            Some("14")
        );
        assert_eq!(
            get_property(get_vanilla(&store, BlockPos { x: 4, y: 21, z: 2 })?, "lit"),
            Some("true")
        );

        // 6. Vines pop off when support breaks
        let vine_def = default_state(block_from_name("vine").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;
        let vine_east = with_property(vine_def, "east", "true").ok_or(WorldError::Unavailable)?;
        store.set_block(
            BlockPos {
                x: 14,
                y: 15,
                z: 14,
            },
            stone,
        )?;
        set_vanilla(
            &mut store,
            BlockPos {
                x: 13,
                y: 15,
                z: 14,
            },
            vine_east,
        )?;
        store.set_block(
            BlockPos {
                x: 14,
                y: 15,
                z: 14,
            },
            BlockState(0),
        )?;
        propagate_neighbor_updates_in_store(
            &mut store,
            BlockPos {
                x: 14,
                y: 15,
                z: 14,
            },
            false,
        );
        assert_eq!(
            get_vanilla(
                &store,
                BlockPos {
                    x: 13,
                    y: 15,
                    z: 14
                }
            )?,
            VanillaBlockState::AIR
        );
        Ok(())
    }

    #[test]
    fn collecting_neighbor_updater_is_depth_first_and_waterlogged_trapdoor_schedules_fluid_tick()
    -> Result<(), WorldError> {
        // 1. Depth-first verification:
        // Torch chain along WEST from origin (x=10) at x=9 and x=8, plus a torch at EAST (x=11).
        // Under CollectingNeighborUpdater: origin's Multi visits WEST (x=9) first; breaking x=9
        // suspends origin's Multi BEFORE EAST (x=11), breaking x=8 first, and only then returning to x=11.
        let mut store = ChunkStore::new(BlockState(0), 2, 1000);
        store.load_chunk(ChunkPos { x: 0, z: 0 })?;
        let stone = state_of("stone")?;
        let wall_torch =
            default_state(block_from_name("wall_torch").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        let torch_west =
            with_property(wall_torch, "facing", "west").ok_or(WorldError::Unavailable)?;
        let torch_east =
            with_property(wall_torch, "facing", "east").ok_or(WorldError::Unavailable)?;
        let torch_floor = default_state(block_from_name("torch").ok_or(WorldError::Unavailable)?)
            .ok_or(WorldError::Unavailable)?;

        // Break origin stone at (10,10,5); west wall_torch at (9,10,5) supports a floor torch on top?
        // Use horizontal chain: (10,10,5) supports west wall_torch (9,10,5) and east wall_torch (11,10,5);
        // (9,10,5) supports a standing torch? No, torch can't sit on wall_torch. Use a redstone_torch on top or
        // break (10,10,5) supporting (9,10,5) west wall_torch, and (10,10,5) also has (10,11,5) torch and (11,10,5) east wall_torch,
        // wait: let's use a 2-high cactus/scaffolding/bamboo or door chain at WEST vs EAST!
        // At WEST (9,10,5): lower oak_door; (9,11,5): upper oak_door. Wait: breaking stone at (10,10,5) wouldn't break (9,10,5) door unless (10,10,5) is below!
        // Put stone at (10,10,5) = origin.
        // WEST of origin is (9,10,5) = wall_torch(facing=west) -- breaks? Wait: a wall_torch at (9,10,5) has nothing else depending on it unless we put a repeater or lantern!
        // Let's put a hanging lantern at (9,9,5) under... wait: lantern needs sturdy support above; wall_torch is not sturdy!
        // What HAS sturdy support or breaks in a 2-step chain?
        // - Standing torch at (9,11,5)? No, torch needs stone below.
        // - Oak door! Lower half at (10,11,5) (UP of origin (10,10,5)!) and upper half at (10,12,5)!
        // Let's trace:
        // origin = (10, 10, 5) (stone, broken to air).
        // UPDATE_ORDER = [WEST, EAST, DOWN, UP, NORTH, SOUTH].
        // Wait: to have child run BEFORE a later direction in UPDATE_ORDER:
        // Put a redstone_wire on (9,11,5) (on stone (9,10,5)) and a redstone_block at (10,10,5)? No, let's use a door at (9,10,5) supported by...
        // Actually: breaking (10,10,5) updates WEST=(9,10,5), EAST=(11,10,5), DOWN=(10,9,5), UP=(10,11,5).
        // Put lower_door at UP=(10,11,5), upper_door at (10,12,5), AND a wall_torch at SOUTH=(10,10,6) facing south!
        // In UPDATE_ORDER: UP is index 3, SOUTH is index 5!
        // When origin=(10,10,5) breaks:
        // - FIFO (old): visits WEST, EAST, DOWN, UP=(10,11,5) [breaks, pushes its 6 neighbors to BACK], NORTH, SOUTH=(10,10,6) [breaks BEFORE (10,12,5)!]
        // - Depth-first (CollectingNeighborUpdater): visits WEST, EAST, DOWN, UP=(10,11,5) [breaks, suspends origin Multi!], then runs (10,11,5)'s Multi -> breaks (10,12,5) FIRST, and ONLY AFTER breaks SOUTH=(10,10,6)!
        let door_bid = block_from_name("oak_door").ok_or(WorldError::Unavailable)?;
        let door_lower = default_state(door_bid).ok_or(WorldError::Unavailable)?;
        let door_upper =
            with_property(door_lower, "half", "upper").ok_or(WorldError::Unavailable)?;
        store.set_block(BlockPos { x: 10, y: 10, z: 5 }, stone)?;
        set_vanilla(&mut store, BlockPos { x: 10, y: 11, z: 5 }, door_lower)?;
        set_vanilla(&mut store, BlockPos { x: 10, y: 12, z: 5 }, door_upper)?;
        set_vanilla(&mut store, BlockPos { x: 10, y: 10, z: 6 }, torch_floor)?; // wait: torch_south!
        set_vanilla(
            &mut store,
            BlockPos { x: 10, y: 10, z: 6 },
            with_property(wall_torch, "facing", "south").ok_or(WorldError::Unavailable)?,
        )?;
        let _ = torch_east;
        let _ = torch_west;
        store.set_block(BlockPos { x: 10, y: 10, z: 5 }, BlockState(0))?;
        let dfs_summary =
            propagate_neighbor_updates_in_store(&mut store, BlockPos { x: 10, y: 10, z: 5 }, false);
        let dropped_positions: Vec<BlockPos> =
            dfs_summary.dropped.iter().map(|&(p, _)| p).collect();
        let idx_upper = dropped_positions
            .iter()
            .position(|&p| p == BlockPos { x: 10, y: 12, z: 5 })
            .ok_or(WorldError::Unavailable)?;
        let idx_south = dropped_positions
            .iter()
            .position(|&p| p == BlockPos { x: 10, y: 10, z: 6 })
            .ok_or(WorldError::Unavailable)?;
        assert!(
            idx_upper < idx_south,
            "depth-first CollectingNeighborUpdater must drop (10,12,5) before resuming parent SOUTH (10,10,6); got {dropped_positions:?}"
        );

        // 2. Waterlogged trapdoor schedules Fluids.WATER tick (delay=5) via WorldAccess
        let mut rec = RecordingWorld {
            store: ChunkStore::new(BlockState(0), 2, 1000),
            fluid_ticks: Vec::new(),
        };
        rec.store.load_chunk(ChunkPos { x: 0, z: 0 })?;
        let trapdoor =
            default_state(block_from_name("oak_trapdoor").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        let wl_trapdoor =
            with_property(trapdoor, "waterlogged", "true").ok_or(WorldError::Unavailable)?;
        let rs_block =
            default_state(block_from_name("redstone_block").ok_or(WorldError::Unavailable)?)
                .ok_or(WorldError::Unavailable)?;
        let td_pos = BlockPos { x: 4, y: 10, z: 4 };
        let rs_pos = BlockPos { x: 5, y: 10, z: 4 };
        rec.set_block(td_pos, wl_trapdoor)?;
        rec.set_block(rs_pos, rs_block)?;
        let wl_summary = propagate_neighbor_updates(&mut rec, rs_pos, false);
        assert!(wl_summary.fluid_ticks.contains(&td_pos));
        assert!(rec.fluid_ticks.contains(&(td_pos, 5, 0)));
        let td_after = rec.get_block(td_pos)?;
        assert_eq!(get_property(td_after, "open"), Some("true"));
        assert_eq!(get_property(td_after, "powered"), Some("true"));

        // 3. Default limit is 1_000_000 and custom limit truncates cleanly
        assert_eq!(MAX_NEIGHBOR_UPDATES, 1_000_000);
        let trunc_summary =
            propagate_neighbor_updates_in_store_with_limit(&mut rec.store, td_pos, true, Some(1));
        assert!(trunc_summary.truncated);

        Ok(())
    }
    struct RecordingWorld {
        store: ChunkStore,
        fluid_ticks: Vec<(BlockPos, u32, i8)>,
    }
    impl WorldAccess for RecordingWorld {
        fn dimension(&self) -> ironleaf_model::DimensionId {
            ironleaf_model::DimensionId::Overworld
        }
        fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
            self.store.block(pos).map(|b| VanillaBlockState(b.0))
        }
        fn set_block(
            &mut self,
            pos: BlockPos,
            state: VanillaBlockState,
        ) -> Result<VanillaBlockState, WorldError> {
            self.store
                .set_block(pos, BlockState(state.0))
                .map(|b| VanillaBlockState(b.0))
        }
        fn get_block_entity(&self, _pos: BlockPos) -> Option<&ironleaf_model::BlockEntityRecord> {
            None
        }
        fn set_block_entity(
            &mut self,
            _record: ironleaf_model::BlockEntityRecord,
        ) -> Result<(), WorldError> {
            Ok(())
        }
        fn remove_block_entity(
            &mut self,
            _pos: BlockPos,
        ) -> Option<ironleaf_model::BlockEntityRecord> {
            None
        }
        fn schedule_fluid_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
            self.fluid_ticks.push((pos, delay, priority));
        }
    }

    fn test_world() -> Result<RecordingWorld, WorldError> {
        let mut rec = RecordingWorld {
            store: ChunkStore::new(BlockState(0), 2, 8192),
            fluid_ticks: Vec::new(),
        };
        rec.store.load_chunk(ChunkPos { x: 0, z: 0 })?;
        Ok(rec)
    }

    #[test]
    fn delayed_support_rechecks_all_families() -> Result<(), WorldError> {
        let mut world = test_world()?;
        let pos = BlockPos { x: 8, y: 10, z: 8 };
        let below = Direction::Down.offset(pos);
        for name in [
            "scaffolding",
            "bamboo",
            "twisting_vines",
            "big_dripleaf",
            "kelp",
        ] {
            let state = default_state_by_name(name).ok_or(WorldError::Unavailable)?;
            world.set_block(pos, state)?;
            let updates = propagate_neighbor_updates(&mut world, below, false);
            assert!(updates.block_ticks.contains(&(pos, 1)), "{name}");
            assert_eq!(world.get_block(pos)?, state);
            assert_eq!(tick_support(&mut world, pos)?, Some(state), "{name}");
        }
        let leaves = default_state_by_name("oak_leaves").ok_or(WorldError::Unavailable)?;
        world.set_block(pos, leaves)?;
        world.set_block(
            below,
            default_state_by_name("oak_log").ok_or(WorldError::Unavailable)?,
        )?;
        assert!(
            propagate_neighbor_updates(&mut world, below, false)
                .block_ticks
                .contains(&(pos, 1))
        );
        assert_eq!(world.get_block(pos)?, leaves);
        tick_support(&mut world, pos)?;
        assert_eq!(get_property(world.get_block(pos)?, "distance"), Some("1"));
        world.set_block(
            pos,
            default_state_by_name("farmland").ok_or(WorldError::Unavailable)?,
        )?;
        let above = Direction::Up.offset(pos);
        world.set_block(
            above,
            default_state_by_name("stone").ok_or(WorldError::Unavailable)?,
        )?;
        assert!(
            propagate_neighbor_updates(&mut world, above, false)
                .block_ticks
                .contains(&(pos, 1))
        );
        tick_support(&mut world, pos)?;
        assert_eq!(block_name_of(world.get_block(pos)?), Some("dirt"));
        Ok(())
    }

    #[test]
    fn saplings_use_configured_trees_and_preserve_failed_attempts() -> Result<(), WorldError> {
        let mut world = test_world()?;
        let pos = BlockPos { x: 8, y: 10, z: 8 };
        world.set_block(
            Direction::Down.offset(pos),
            default_state_by_name("dirt").ok_or(WorldError::Unavailable)?,
        )?;
        for (name, grown) in [("dark_oak_sapling", false), ("oak_sapling", true)] {
            let state = default_state_by_name(name).ok_or(WorldError::Unavailable)?;
            world.set_block(pos, state)?;
            assert_eq!(
                crate::vanilla_features::grow_sapling(
                    &mut world,
                    pos,
                    state_to_block(state).ok_or(WorldError::Unavailable)?,
                    42
                )?,
                grown
            );
            if grown {
                assert_eq!(block_name_of(world.get_block(pos)?), Some("oak_log"));
            } else {
                assert_eq!(world.get_block(pos)?, state);
            }
        }
        Ok(())
    }

    #[test]
    fn support_tags_waterlogging_and_timed_neighbors() -> Result<(), WorldError> {
        let pos = BlockPos { x: 8, y: 10, z: 8 };
        let below = Direction::Down.offset(pos);
        let mut world = test_world()?;
        let state = |name: &str| default_state_by_name(name).ok_or(WorldError::Unavailable);
        for name in [
            "bell",
            "candle",
            "amethyst_cluster",
            "hanging_roots",
            "lantern",
            "mangrove_propagule",
            "sea_pickle",
            "oak_sign",
            "oak_wall_sign",
            "tube_coral",
            "tube_coral_wall_fan",
        ] {
            let s = state(name)?;
            world.set_block(pos, s)?;
            let summary = propagate_neighbor_updates(&mut world, pos, true);
            assert!(summary.dropped.contains(&(pos, s)), "{name}");
            assert_eq!(world.get_block(pos)?, replacement_for_broken(s), "{name}");
        }
        let conduit = with_property(state("conduit")?, "waterlogged", "true")
            .ok_or(WorldError::Unavailable)?;
        world.set_block(pos, conduit)?;
        assert!(
            propagate_neighbor_updates(&mut world, pos, true)
                .fluid_ticks
                .contains(&pos)
        );
        assert_eq!(world.get_block(pos)?, conduit);
        world.set_block(pos, state("water")?)?;
        world.set_block(below, state("soul_sand")?)?;
        assert!(
            propagate_neighbor_updates(&mut world, below, false)
                .block_ticks
                .contains(&(pos, 20))
        );
        world.set_block(pos, state("tube_coral_block")?)?;
        assert!(
            propagate_neighbor_updates(&mut world, pos, true)
                .block_ticks
                .iter()
                .any(|&(p, d)| p == pos && (60..100).contains(&d))
        );
        tick_support(&mut world, pos)?;
        assert_eq!(world.get_block(pos)?, state("dead_tube_coral_block")?);
        Ok(())
    }
}
